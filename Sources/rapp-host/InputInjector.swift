import AppKit
import CoreGraphics
import RappCore

/// Turns input messages into system-wide events. These are the same events a
/// real mouse and keyboard produce, so the target app needs no cooperation;
/// the price is that the Mac's real pointer and focus are used. Every event goes out
/// through `postHere`: into this login session only, on the screen or in the
/// background (multi-account spec §5, phase 2).
///
/// `app == nil` is a desktop session: the input goes to whatever is under the
/// pointer or frontmost, with no activation and no top-window check.
final class InputInjector {
    private let app: NSRunningApplication?
    /// The canvas display in global points.
    private let display: CGRect
    private let log: (String) -> Void
    /// The combined state (as RustDesk does): events carry no stale modifier
    /// from the real keyboard, and flags are set explicitly on every event.
    private let source = CGEventSource(stateID: .combinedSessionState)
    /// Buttons whose down was dropped by the top-window check: their drags and
    /// up are dropped too, so the app never sees half a click.
    private var droppedButtons = Set<MouseButton>()
    /// Keys and buttons posted down and not yet up, released on teardown.
    private var held = HeldInput()
    private var lastPoint = CGPoint.zero
    /// A covered scroll burst must not wait for activation on every packet.
    private var scrollRaiseAfter: TimeInterval = 0
    /// A press or scroll was dropped under another process's window (not the lock screen): its pid,
    /// its owner name and the input point in global points. Called on the caller's queue.
    var onCovered: ((pid_t, String, CGPoint) -> Void)?
    /// Input was dropped because it would land on rApp's own window (SF-261213-08). Called on the caller's queue.
    var onRapp: (() -> Void)?
    /// rApp never works itself: no press, scroll, key down or text reaches its windows.
    private let selfGuard = SelfInputGuard(ownPid: ProcessInfo.processInfo.processIdentifier, isRapp: InputInjector.isRapp)
    /// The last answer for a scroll's point: a burst of wheel packets asks the window list once in a while.
    private var scrollOwner: (point: CGPoint, at: TimeInterval, drop: Bool)?

    init(app: NSRunningApplication?, display: CGRect, log: @escaping (String) -> Void) {
        self.app = app
        self.display = display
        self.log = log
    }

    /// Handles text, key, mouse and scroll messages against the window table
    /// last sent (spec §3.4); ignores everything else. Input naming a window
    /// that is not in the table is dropped.
    func handle(_ message: Message, table: [WindowInfo]) {
        switch message {
        case let .mouse(kind, button, window, x, y, clickCount):
            guard let target = table.first(where: { $0.id == window }) else { return }
            let point = globalPoint(target, x, y)
            mouse(kind: kind, button: button, at: point, window: target, table: table, clickCount: clickCount)

        case let .scroll(window, x, y, dx, dy):
            guard let target = table.first(where: { $0.id == window }) else { return }
            let point = globalPoint(target, x, y)
            guard !onRappWindow(point, scrolling: true) else { return }
            guard clearToPointerInput(at: point, window: target, scrolling: true) else { return }
            post(.mouseMoved, at: point, button: .left)
            let clamp: (Float) -> Int32 = { Int32(max(-10_000, min(10_000, $0.rounded()))) }
            guard let event = CGEvent(scrollWheelEvent2Source: source, units: .pixel, wheelCount: 2,
                                      wheel1: clamp(dy), wheel2: clamp(dx), wheel3: 0) else { return }
            event.flags = []
            // Posting mouseMoved is asynchronous: the system pointer may still
            // be elsewhere when this event is created. Address the wheel event
            // explicitly, instead of inheriting that stale pointer position.
            event.location = point
            postHere(event)

        case let .text(text):
            activateIfNeeded(table: table)
            guard !rappInFront() else { return }
            for chunk in chunkUTF16(text) {
                for keyDown in [true, false] {
                    guard let event = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: keyDown) else { continue }
                    event.flags = []
                    chunk.withUnsafeBufferPointer {
                        event.keyboardSetUnicodeString(stringLength: $0.count, unicodeString: $0.baseAddress)
                    }
                    postHere(event)
                }
                usleep(5_000)
            }

        case let .key(keyCode, modifiers, down):
            activateIfNeeded(table: table)
            if down, rappInFront() { return }
            guard let event = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(keyCode), keyDown: down) else { return }
            event.flags = CGEventFlags(rawValue: modifiers)
            postHere(event)
            if down { held.pressKey(keyCode) } else { held.releaseKey(keyCode) }

        default:
            break
        }
    }

    private func mouse(kind: MouseKind, button: MouseButton, at point: CGPoint, window: WindowInfo,
                       table: [WindowInfo], clickCount: UInt8) {
        let cgButton: CGMouseButton = button == .left ? .left : .right
        let type: CGEventType
        switch (kind, button) {
        case (.move, _):
            post(.mouseMoved, at: point, button: cgButton)
            return
        case (.down, .left): type = .leftMouseDown
        case (.up, .left): type = .leftMouseUp
        case (.drag, .left): type = .leftMouseDragged
        case (.down, .right): type = .rightMouseDown
        case (.up, .right): type = .rightMouseUp
        case (.drag, .right): type = .rightMouseDragged
        }
        switch kind {
        case .down:
            guard !onRappWindow(point), clearToPointerInput(at: point, window: window) else {
                droppedButtons.insert(button)
                return
            }
            droppedButtons.remove(button)
            // Put the pointer there first so hover-dependent controls are ready.
            post(.mouseMoved, at: point, button: cgButton)
        case .up:
            if droppedButtons.remove(button) != nil { return }
        default:
            if droppedButtons.contains(button) { return }
        }
        guard let event = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: point,
                                  mouseButton: cgButton) else { return }
        event.setIntegerValueField(.mouseEventClickState, value: Int64(max(1, clickCount)))
        event.flags = []
        postHere(event)
        lastPoint = point
        if kind == .down { held.pressButton(button) } else if kind == .up { held.releaseButton(button) }
    }

    /// Posts an up for every key and button still held, so a torn-down session
    /// leaves A with nothing stuck. Safe to call more than once.
    func releaseAll() {
        let (keys, buttons) = held.drain()
        for code in keys {
            guard let event = CGEvent(keyboardEventSource: source, virtualKey: CGKeyCode(code), keyDown: false) else { continue }
            event.flags = []
            postHere(event)
        }
        for button in buttons {
            post(button == .left ? .leftMouseUp : .rightMouseUp, at: lastPoint, button: button == .left ? .left : .right)
        }
    }

    /// The top-window check before a press or scroll: the window on top at
    /// `point` must be the app's. If not, brings the app and the window to
    /// the front and checks until ready (at most 50 ms); still covered drops the
    /// input. Input already targeting the active app never sleeps. Polling avoids an unconditional
    /// 50 ms delay when activation completes sooner.
    private func clearToPointerInput(at point: CGPoint, window: WindowInfo, scrolling: Bool = false) -> Bool {
        guard let app else { return true }
        // A wheel event does not activate an otherwise visible inactive app
        // the way a mouse press does.
        let ready: ((pid: pid_t, name: String)) -> Bool = {
            $0.pid == app.processIdentifier && (!scrolling || app.isActive)
        }
        if ready(topOwner(at: point)) {
            scrollRaiseAfter = 0
            return true
        }
        if scrolling && ProcessInfo.processInfo.systemUptime < scrollRaiseAfter { return false }
        // Only decorated windows are raised (a popup has no AX window).
        WindowResizer.bringToFront(pid: app.processIdentifier,
                                   frame: window.kind.isDecorated ? window.globalFrame(display: display) : nil)
        let deadline = ProcessInfo.processInfo.systemUptime + 0.05
        var top = topOwner(at: point)
        while !ready(top) && ProcessInfo.processInfo.systemUptime < deadline {
            usleep(5_000)
            top = topOwner(at: point)
        }
        if ready(top) {
            scrollRaiseAfter = 0
            return true
        }
        if scrolling { scrollRaiseAfter = ProcessInfo.processInfo.systemUptime + 0.15 }
        let input = scrolling ? "scroll" : "click"
        if screenLocked(CGSessionCopyCurrentDictionary() as? [String: Any]) {
            log("\(input) dropped: A is locked")
        } else if top.pid == app.processIdentifier {
            log("\(input) dropped: target app is not active yet")
        } else {
            log("\(input) dropped: covered by \(top.name)")
            if top.pid != 0 { onCovered?(top.pid, top.name, point) }
        }
        return false
    }

    /// The window on top at `point` is rApp's (SF-261213-08): the press or scroll is dropped and B is told.
    private func onRappWindow(_ point: CGPoint, scrolling: Bool = false) -> Bool {
        let now = ProcessInfo.processInfo.systemUptime
        let drop: Bool
        if scrolling, let last = scrollOwner, last.point == point || now - last.at < 0.2 {
            drop = last.drop
        } else {
            drop = selfGuard.dropsPointer(owner: topOwner(at: point).pid)
        }
        if scrolling { scrollOwner = (point, now, drop) }
        if drop {
            log(scrolling ? "scroll dropped: rApp's own window" : "click dropped: rApp's own window")
            onRapp?()
        }
        return drop
    }

    /// rApp is the frontmost app: a key down or text is dropped and B is told.
    private func rappInFront() -> Bool {
        guard selfGuard.dropsKeys(front: NSWorkspace.shared.frontmostApplication?.processIdentifier) else { return false }
        log("key dropped: rApp is in front")
        onRapp?()
        return true
    }

    /// The bundle rapp-host runs from (rApp's own, in a package; nil in a build tree).
    private static let ownBundle = RappSelf.ownBundle(
        executable: Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments[0]))

    /// The process `pid` is rApp: by bundle id, or by what its bundle holds.
    static func isRapp(_ pid: Int32) -> Bool {
        guard let app = NSRunningApplication(processIdentifier: pid) else { return false }
        return RappSelf.isRapp(bundleId: app.bundleIdentifier, bundlePath: app.bundleURL, own: ownBundle)
            || RappSelf.isRapp(executable: app.executableURL)
    }

    /// The owner of the frontmost on-screen window containing `point` (global points); see `topWindowOwner`.
    private func topOwner(at point: CGPoint) -> (pid: pid_t, name: String) { Self.topOwner(at: point) }

    static func topOwner(at point: CGPoint) -> (pid: pid_t, name: String) {
        let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
            as? [[String: Any]] ?? []
        let windows = list.compactMap { entry -> ScreenWindow? in
            guard let bounds = entry[kCGWindowBounds as String] as? [String: Any],
                  let frame = CGRect(dictionaryRepresentation: bounds as CFDictionary) else { return nil }
            let pid = (entry[kCGWindowOwnerPID as String] as? Int).map(pid_t.init) ?? 0
            return ScreenWindow(pid: pid, name: entry[kCGWindowOwnerName as String] as? String ?? "pid \(pid)",
                                layer: entry[kCGWindowLayer as String] as? Int ?? 0,
                                alpha: entry[kCGWindowAlpha as String] as? Double ?? 1, frame: frame)
        }
        let dock = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.dock").first?.processIdentifier
        return topWindowOwner(at: point, windows: windows, dockPID: dock, displays: Self.displayBounds()) {
            var element: AXUIElement?
            guard AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(point.x), Float(point.y),
                                                   &element) == .success, let element else { return nil }
            var pid: pid_t = 0
            return AXUIElementGetPid(element, &pid) == .success ? pid : nil
        }
    }

    /// Every active display in global points, top-left origin (as CGWindowList's bounds).
    private static func displayBounds() -> [CGRect] {
        var count: UInt32 = 0
        guard CGGetActiveDisplayList(0, nil, &count) == .success, count > 0 else { return [] }
        var ids = [CGDirectDisplayID](repeating: 0, count: Int(count))
        guard CGGetActiveDisplayList(count, &ids, &count) == .success else { return [] }
        return ids.prefix(Int(count)).map(CGDisplayBounds)
    }

    private func activateIfNeeded(table: [WindowInfo]) {
        guard let app else { return }
        // Every window was hidden or minimized on A meanwhile (the table is empty): bring one
        // back first, so the keys land in a window B can see.
        if table.isEmpty, WindowCapture.restoreWindows(of: app) {
            app.activate()
            usleep(300_000)
            return
        }
        guard !app.isActive else { return }
        app.activate()
        usleep(50_000)
    }

    private func post(_ type: CGEventType, at point: CGPoint, button: CGMouseButton) {
        guard let event = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: point,
                                  mouseButton: button) else { return }
        event.flags = []
        postHere(event)
    }

    /// Where a mouse message for `window` at (x, y) lands, in global points: the same point `handle` posts at.
    /// nil when the window is not in the table (then the press is dropped).
    func globalPoint(window: UInt32, x: Float, y: Float, table: [WindowInfo]) -> CGPoint? {
        table.first(where: { $0.id == window }).map { globalPoint($0, x, y) }
    }

    /// Display origin + window top-left + (x, y), kept on the display (spec §3.4).
    private func globalPoint(_ window: WindowInfo, _ x: Float, _ y: Float) -> CGPoint {
        let px = display.minX + CGFloat(window.rect.x) + CGFloat(x)
        let py = display.minY + CGFloat(window.rect.y) + CGFloat(y)
        return CGPoint(x: min(max(px, display.minX), display.maxX - 1), y: min(max(py, display.minY), display.maxY - 1))
    }
}
