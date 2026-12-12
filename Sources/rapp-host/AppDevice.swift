import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import RappCore

// `rapp-host app`：一条请求从标准输入进来，一行结果出去。发的话和回复不写进任何日志。

/// 命令行进程里 NSWorkspace 的运行中列表和前台 app 会过期，先跑一下 run loop 再问。
private func refreshWorkspace() {
    _ = NSApplication.shared
    RunLoop.current.run(until: Date().addingTimeInterval(0.4))
}

private func runningApp(_ bundleId: String) -> NSRunningApplication? {
    refreshWorkspace()
    return NSRunningApplication.runningApplications(withBundleIdentifier: bundleId)
        .first { !$0.isTerminated && $0.processIdentifier > 0 }
}

/// 自己投过的按键记在哪。往进程投事件会把系统空闲时间清零，下一条命令要靠它认出是自己。
private final class PostLog {
    private let url: URL
    private var record: PostRecord?

    init(directory: URL) {
        url = directory.appendingPathComponent("app-posts.json")
    }

    /// 内存里的和盘上的（别的进程可能刚投过），取新的那份。
    private func latest() -> PostRecord? {
        let stored = (try? Data(contentsOf: url)).flatMap { try? JSONDecoder().decode(PostRecord.self, from: $0) }
        return [record, stored].compactMap { $0 }.max { $0.lastAt < $1.lastAt }
    }

    private var systemIdle: Double {
        CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!)
    }

    func humanIdleSeconds() -> Double {
        humanIdle(systemIdle: systemIdle, record: latest(), now: ProcessInfo.processInfo.systemUptime)
    }

    /// 投一批事件。`body` 拿到的 `post` 在每个事件前后都记一次，记录边投边落盘。
    /// 整批拿着全局锁，两批不会把记录写串；拿不到锁就一个键都不投。
    func batch(_ body: (_ post: (CGEvent?, pid_t, useconds_t) -> Void) -> Void) {
        try? FileLock.exclusive(at: url.deletingPathExtension().appendingPathExtension("lock")) {
            let batch = PostBatch(record: latest(), systemIdle: { self.systemIdle },
                                  now: { ProcessInfo.processInfo.systemUptime }, save: save)
            body { event, pid, gap in
                guard let event else { return }
                batch.mark()
                event.postToPid(pid)
                usleep(gap)
                batch.mark()
            }
            batch.finish()
        }
    }

    private func save(_ record: PostRecord) {
        self.record = record
        guard let data = try? JSONEncoder().encode(record) else { return }
        try? data.write(to: url, options: .atomic)
    }
}

private enum Key {
    static let a: CGKeyCode = 0, returnKey: CGKeyCode = 36, delete: CGKeyCode = 51
}

/// 一下按键的按下和抬起。
private func keyPair(_ code: CGKeyCode, _ flags: CGEventFlags = [], text: String? = nil) -> [CGEvent?] {
    [true, false].map { down in
        let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
        event?.flags = flags
        if let text {
            let units = Array(text.utf16)
            event?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
        }
        return event
    }
}

private final class AXAppDriver: AppDriver {
    private let app: NSRunningApplication
    private let element: AXUIElement
    private let posts: PostLog
    /// 最近一次 `window()` 的「路径 → 元素」。
    private var elements: [[Int]: AXUIElement] = [:]

    init(app: NSRunningApplication, posts: PostLog) {
        self.app = app
        self.posts = posts
        element = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(element, 1)
        // Electron 的 app 要先说一声才给出完整的树。
        AXUIElementSetAttributeValue(element, "AXManualAccessibility" as CFString, kCFBooleanTrue)
        usleep(300_000)
    }

    func window() -> UINode? {
        guard let window = axMainWindow(element) else {
            elements = [:]
            return nil
        }
        let tree = axTree(window)
        elements = tree.elements
        return tree.root
    }

    var isMinimized: Bool {
        axMainWindow(element).flatMap { axAttribute($0, kAXMinimizedAttribute as String) as? Bool } ?? false
    }

    func restore() { setMinimized(false) }

    func minimize() { setMinimized(true) }

    private func setMinimized(_ minimized: Bool) {
        guard let window = axMainWindow(element) else { return }
        AXUIElementSetAttributeValue(window, kAXMinimizedAttribute as CFString,
                                     minimized ? kCFBooleanTrue : kCFBooleanFalse)
    }

    func activateAndReturn() {
        refreshWorkspace()
        let previous = NSWorkspace.shared.frontmostApplication
        activate(app, then: 0.6)
        if let previous, previous.processIdentifier != app.processIdentifier { returnTo(previous) }
    }

    /// 切回原来的前台。`open -b` 会带一个重新打开事件，Finder 这类没有窗口的 app 会多开一个窗口，
    /// 所以先直接激活，没到前台才用它。
    private func returnTo(_ previous: NSRunningApplication) {
        guard !previous.isTerminated else { return }
        previous.activate(options: [])
        refreshWorkspace()
        if NSWorkspace.shared.frontmostApplication?.processIdentifier == previous.processIdentifier { return }
        activate(previous, then: 0.3)
    }

    /// `open -b` 会启动没在运行的 app，所以已经退出的不去碰。
    private func activate(_ target: NSRunningApplication, then wait: Double) {
        refreshWorkspace()
        guard !target.isTerminated, let bundleId = target.bundleIdentifier else { return }
        let open = Process()
        open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
        open.arguments = ["-b", bundleId]
        guard (try? open.run()) != nil else { return }
        open.waitUntilExit()
        pause(wait)
    }

    func humanUsingApp() -> Bool {
        refreshWorkspace()
        return NSWorkspace.shared.frontmostApplication?.processIdentifier == app.processIdentifier
            && humanIdleSeconds() < 60
    }

    func humanIdleSeconds() -> Double { posts.humanIdleSeconds() }

    func setValue(_ text: String, at path: [Int]) {
        guard let target = elements[path] else { return }
        AXUIElementSetAttributeValue(target, kAXValueAttribute as CFString, text as CFString)
    }

    /// 把焦点放到 `path` 上再投键。确认不了焦点在它身上就一个键都不投，不然会打到别处；读回核对自然过不去。
    private func postKeys(at path: [Int], _ body: (_ post: (CGEvent?, pid_t, useconds_t) -> Void) -> Void) {
        guard let target = elements[path], focus(target) else { return }
        posts.batch(body)
    }

    /// 设焦点，读回确认；app 慢一点的话最多等半秒。
    private func focus(_ target: AXUIElement) -> Bool {
        AXUIElementSetAttributeValue(target, kAXFocusedAttribute as CFString, kCFBooleanTrue)
        for attempt in 0..<5 {
            if attempt > 0 { pause(0.1) }
            if axAttribute(target, kAXFocusedAttribute as String) as? Bool == true { return true }
            if let focused = axAttribute(element, kAXFocusedUIElementAttribute as String), CFEqual(focused, target) {
                return true
            }
        }
        return false
    }

    func type(_ text: String, at path: [Int]) {
        postKeys(at: path) { post in
            for character in text {
                // 直接投换行字符会被丢掉，按 Shift+回车投。
                let events = character.isNewline
                    ? keyPair(Key.returnKey, .maskShift)
                    : keyPair(0, text: String(character))
                for event in events { post(event, app.processIdentifier, 8_000) }
            }
        }
    }

    func press(at path: [Int]) {
        guard let target = elements[path] else { return }
        AXUIElementPerformAction(target, kAXPressAction as CFString)
    }

    func clear(at path: [Int]) {
        // 还原过、没激活过的窗口收不到按键，先直接置空；置空不起作用的 app（Antigravity）靠后面的按键。
        setValue("", at: path)
        postKeys(at: path) { post in
            for event in keyPair(Key.a, .maskCommand) + keyPair(Key.delete) {
                post(event, app.processIdentifier, 20_000)
            }
        }
    }

    func pause(_ seconds: Double) { Thread.sleep(forTimeInterval: seconds) }
}

private final class MacAppDevice: AppDevice {
    /// 锁和按键记录放这里。
    private let local: URL
    private let posts: PostLog

    init(local: URL) {
        self.local = local
        posts = PostLog(directory: local)
    }

    var trusted: Bool { AXIsProcessTrusted() }

    var screenLocked: Bool {
        let session = CGSessionCopyCurrentDictionary() as? [String: Any]
        return session?["CGSSessionScreenIsLocked"] as? Bool == true
    }

    func status(_ profile: AppProfile) -> AppStatus {
        guard let app = runningApp(profile.bundleId) else { return AppStatus(running: false, version: nil) }
        let info = app.bundleURL.flatMap { Bundle(url: $0) }?.infoDictionary
        return AppStatus(running: true, version: info?["CFBundleShortVersionString"] as? String)
    }

    func driver(_ profile: AppProfile) -> AppDriver? {
        runningApp(profile.bundleId).map { AXAppDriver(app: $0, posts: posts) }
    }

    func now() -> TimeInterval { ProcessInfo.processInfo.systemUptime }

    func exclusive<T>(_ profile: AppProfile, _ body: () -> T) -> T {
        do {
            return try FileLock.exclusive(at: local.appendingPathComponent("app-\(profile.id).lock")) { body() }
        } catch {
            // 拿不到锁就不动手。`body` 不抛错，所以到这里的只会是锁本身。
            finishApp(failure("permission", "数据目录里建不了锁文件，什么都没做", exit: ExitCode.permission))
        }
    }
}

private func failure(_ error: String, _ detail: String, exit: Int32) -> AppReply {
    AppReply(fields: ["ok": false, "error": error, "detail": detail], exit: exit)
}

private func finishApp(_ reply: AppReply) -> Never {
    FileHandle.standardOutput.write(Data((reply.line + "\n").utf8))
    exit(reply.exit)
}

/// `--actions` 指定的，或者包里可执行文件旁的 `../Resources/app_actions.json`。
private func loadProfiles(_ actions: String?) -> [AppProfile]? {
    let url: URL
    if let actions {
        url = URL(fileURLWithPath: actions)
    } else {
        guard let executable = Bundle.main.executableURL?.resolvingSymlinksInPath() else { return nil }
        url = executable.deletingLastPathComponent().appendingPathComponent("../Resources/app_actions.json")
            .standardizedFileURL
    }
    return (try? Data(contentsOf: url)).flatMap { try? AppProfile.decodeAll($0) }
}

func runApp(actions: String?) -> Never {
    let input = FileHandle.standardInput.readDataToEndOfFile()
    guard let request = try? JSONDecoder().decode(AppRequest.self, from: input) else {
        finishApp(failure("usage", "读不懂这条请求", exit: ExitCode.usage))
    }
    guard let profiles = loadProfiles(actions) else {
        finishApp(failure("permission", "缺数据文件 app_actions.json，或者它读不出来", exit: ExitCode.permission))
    }
    // 一个卡住的 app 不能把每次读树拖上默认的 6 秒。
    AXUIElementSetMessagingTimeout(AXUIElementCreateSystemWide(), 1)
    let local = DataPaths.root(env: ProcessInfo.processInfo.environment,
                               home: FileManager.default.homeDirectoryForCurrentUser)
        .appendingPathComponent("local", isDirectory: true)
    finishApp(runAppRequest(request, profiles: profiles, device: MacAppDevice(local: local)))
}
