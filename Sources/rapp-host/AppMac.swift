import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import RappCore

/// Runs the run loop (so NSWorkspace sees what changed) for `seconds`; sleeps when it has nothing to run.
func spinRunLoop(_ seconds: Double) {
    let end = Date(timeIntervalSinceNow: seconds)
    while end.timeIntervalSinceNow > 0 {
        if !RunLoop.current.run(mode: .default, before: end) {
            Thread.sleep(forTimeInterval: min(0.05, max(0, end.timeIntervalSinceNow)))
        }
    }
}

/// The frontmost app, after the run loop ran briefly so NSWorkspace has heard of the latest switch.
private func frontmostApp() -> NSRunningApplication? {
    spinRunLoop(0.15)
    return NSWorkspace.shared.frontmostApplication
}

/// `open -b <id>`, waited for; nothing it prints is shown.
private func openBundle(_ id: String) {
    let p = Process()
    p.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    p.arguments = ["-b", id]
    p.standardInput = FileHandle.nullDevice
    p.standardOutput = FileHandle.nullDevice
    p.standardError = FileHandle.nullDevice
    guard (try? p.run()) != nil else { return }
    p.waitUntilExit()
}

/// The steps of `rapp app` on one running app, through its accessibility tree and keys posted to its process.
/// Acts only on elements of the last `snapshot()`.
final class MacAppDriver: AppDriver {
    private let bundleId: String
    private let target: NSRunningApplication
    private let pid: pid_t
    private let ax: AppAX

    init(app: NSRunningApplication, bundleId: String) {
        self.bundleId = bundleId
        target = app
        pid = app.processIdentifier
        ax = AppAX(pid: pid)
    }

    func snapshot() -> UINode? { ax.snapshot() }

    var isMinimized: Bool {
        guard let w = ax.largestWindow() else { return false }
        return boolAttribute(w, kAXMinimizedAttribute) ?? false
    }

    var isFrontmost: Bool { frontmostApp()?.bundleIdentifier == bundleId }

    /// Keys posted to a process do not reset this one; a person's input does.
    func humanIdleSeconds() -> Double {
        CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!)
    }

    func restore() { setMinimized(false) }

    func minimize() { setMinimized(true) }

    private func setMinimized(_ on: Bool) {
        guard let w = ax.largestWindow() else { return }
        AXUIElementSetAttributeValue(w, kAXMinimizedAttribute as CFString, (on ? kCFBooleanTrue : kCFBooleanFalse)!)
    }

    /// The target to the front with `open -b`, then the app that was in front back with `activate()`; `open -b`
    /// for it only when that did not work (it sends a reopen event: Finder opens a window). Gone meanwhile: left.
    /// The target quit: nothing is done.
    func activateAndReturn() {
        guard !target.isTerminated else { return }
        let previous = frontmostApp()
        openBundle(bundleId)
        spinRunLoop(0.6)
        guard let previous, previous.bundleIdentifier != bundleId, !previous.isTerminated else { return }
        previous.activate()
        spinRunLoop(0.4)
        guard !previous.isTerminated,
              frontmostApp()?.processIdentifier != previous.processIdentifier,
              let id = previous.bundleIdentifier else { return }
        openBundle(id)
    }

    func setValue(_ text: String, at path: [Int]) -> Bool {
        guard let e = ax.element(at: path) else { return false }
        return AXUIElementSetAttributeValue(e, kAXValueAttribute as CFString, text as CFString) == .success
    }

    /// Up to 3 tries, 0.2 s apart: set the focus, then read it back from the element or the app.
    func focus(_ path: [Int]) -> Bool {
        guard let e = ax.element(at: path) else { return false }
        for _ in 0..<3 {
            AXUIElementSetAttributeValue(e, kAXFocusedAttribute as CFString, kCFBooleanTrue)
            pause(0.2)
            if isFocused(path) { return true }
        }
        return false
    }

    /// One key down and up per character, carrying it as text; a line break is Shift+Return. 8 ms apart.
    func type(_ text: String) {
        for ch in text {
            if ch == "\n" || ch == "\r" || ch == "\r\n" {
                key(36, flags: .maskShift)
                continue
            }
            let units = Array(String(ch).utf16)
            for down in [true, false] {
                guard let event = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down) else { continue }
                event.flags = []
                units.withUnsafeBufferPointer {
                    event.keyboardSetUnicodeString(stringLength: $0.count, unicodeString: $0.baseAddress)
                }
                post(event)
            }
        }
    }

    func backspace(_ count: Int) {
        for _ in 0..<max(0, count) { key(51, flags: []) }
    }

    /// Delete, Return or Esc, down and up, posted to the app's process like every other key.
    func pressKey(_ key: BoxKey) {
        switch key {
        case .delete: self.key(51, flags: [])
        case .enter: self.key(36, flags: [])
        case .esc: self.key(53, flags: [])
        }
    }

    /// Escape, posted to the app's process like the other keys: closes a completion menu that holds the focus.
    func dismissPopup() { pressKey(.esc) }

    func press(_ path: [Int]) -> Bool {
        guard let e = ax.element(at: path) else { return false }
        return AXUIElementPerformAction(e, kAXPressAction as CFString) == .success
    }

    func pause(_ seconds: Double) { spinRunLoop(seconds) }

    func now() -> TimeInterval { ProcessInfo.processInfo.systemUptime }

    /// The element reads as focused, or the app's focused element is it.
    func isFocused(_ path: [Int]) -> Bool {
        guard let e = ax.element(at: path) else { return false }
        if boolAttribute(e, kAXFocusedAttribute) == true { return true }
        guard let focused = elementAttribute(ax.app, kAXFocusedUIElementAttribute) else { return false }
        return CFEqual(focused, e)
    }

    private func key(_ code: CGKeyCode, flags: CGEventFlags) {
        for down in [true, false] {
            guard let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down) else { continue }
            event.flags = flags
            post(event)
        }
    }

    /// Keys go to the app's process only, never to the frontmost app. No event source, as the probe that
    /// measured it: such keys do not reset `humanIdleSeconds`.
    private func post(_ event: CGEvent) {
        event.postToPid(pid)
        usleep(8_000)
    }
}

/// This Mac for `handleAppRequest`: which apps run, their drivers, the lock per app.
final class MacAppHost: AppHost {
    private var refreshed = false
    private var drivers: [String: MacAppDriver] = [:]

    var axTrusted: Bool { AXIsProcessTrusted() }

    var screenLocked: Bool { RappCore.screenLocked(CGSessionCopyCurrentDictionary() as? [String: Any]) }

    func running(_ profile: AppProfile) -> AppRunning? {
        guard let app = runningApp(profile) else { return nil }
        let info = app.bundleURL.flatMap { Bundle(url: $0) }?.infoDictionary
        return AppRunning(version: info?["CFBundleShortVersionString"] as? String ?? "")
    }

    func driver(_ profile: AppProfile) -> AppDriver? {
        if let d = drivers[profile.id] { return d }
        guard let app = runningApp(profile) else { return nil }
        let d = MacAppDriver(app: app, bundleId: profile.bundleId)
        drivers[profile.id] = d
        return d
    }

    func now() -> TimeInterval { ProcessInfo.processInfo.systemUptime }

    /// Waits up to `appLockWaitSeconds` for the lock file; nil when it stays taken or cannot be opened.
    func exclusive<T>(_ profile: AppProfile, _ body: () -> T) -> T? {
        let root = DataPaths.root(env: ProcessInfo.processInfo.environment,
                                  home: FileManager.default.homeDirectoryForCurrentUser)
        let file = root.appendingPathComponent("local/app-\(profile.id).lock")
        return try? FileLock.exclusive(at: file, waitingAtMost: appLockWaitSeconds) { body() }
    }

    /// The running copy is rApp: its bundle holds rapp-host, or it is the bundle this rapp-host runs from.
    func isRapp(_ profile: AppProfile) -> Bool {
        guard let app = runningApp(profile) else { return false }
        let me = Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments[0])
        return RappSelf.isRapp(bundleId: app.bundleIdentifier, bundlePath: app.bundleURL, own: RappSelf.ownBundle(executable: me))
            || RappSelf.isRapp(executable: app.executableURL)
    }

    /// The first copy not quitting. The run loop runs once per request first, so the list is current.
    private func runningApp(_ profile: AppProfile) -> NSRunningApplication? {
        if !refreshed {
            refreshed = true
            spinRunLoop(0.4)
        }
        return NSRunningApplication.runningApplications(withBundleIdentifier: profile.bundleId).first { !$0.isTerminated }
    }
}

/// `rapp-host app`: one request from stdin, one JSON line on stdout, the reply's exit code. Nothing on stderr.
func runApp(actions: String?) -> Never {
    func finish(_ reply: AppReply) -> Never {
        FileHandle.standardOutput.write(Data((reply.line + "\n").utf8))
        exit(reply.exit)
    }
    // NSWorkspace keeps the frontmost app current only once the app object exists (as in appprobe).
    _ = NSApplication.shared
    let input = FileHandle.standardInput.readDataToEndOfFile()
    guard let request = try? JSONDecoder().decode(AppRequest.self, from: input) else {
        finish(.failure(error: "usage", detail: "看不懂这条请求", exit: 2))
    }
    #if DEBUG
    let debugBuild = true
    #else
    let debugBuild = false
    #endif
    let me = Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments[0])
    let file: URL
    switch appActionsFile(flag: actions, debugBuild: debugBuild, executable: me) {
    case .file(let f): file = f
    case .refused(let reply): finish(reply)
    }
    guard let data = try? Data(contentsOf: file), let profiles = try? AppProfile.decodeAll(data) else {
        finish(.failure(error: "no_actions", detail: "缺少各个应用的操作数据，或者数据坏了，重装 rApp 试试", exit: 3))
    }
    finish(handleAppRequest(request, profiles: profiles, host: MacAppHost()))
}
