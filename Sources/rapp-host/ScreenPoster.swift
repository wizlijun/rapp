import AppKit
import CoreGraphics
import IOKit
import RappCore

// Where this process's keys, clicks and pastes go (follow-the-screen spec §5). Normally into this login session.
// With `serve --relay-input` they leave as `post` events on stdout, and `rapp-host screen` (a process in the
// account that holds the screen) posts them onto whatever screen is showing, if it is the one they were meant for.

/// Where `postHere` sends an event. Set once, before the first session starts.
var eventPoster: (CGEvent) -> Void = { $0.post(tap: .cgSessionEventTap) }

/// Whether input is relayed: a host that only captures. It types no unlock password and holds nothing awake.
private(set) var relaying = false

/// Relay mode: each event is written on stdout as base64 of `CGEvent.data`, never logged.
func relayEventsTo(_ output: WorkerOutput) {
    relaying = true
    eventPoster = { event in
        guard let data = event.data as Data? else { return }
        output.result(WorkerEvent.post(data: data.base64EncodedString()).jsonLine)
    }
}

/// The kernel's own list of login sessions (IOConsoleUsers), empty when it gives no answer.
func consoleUsers() -> [[String: Any]] {
    let root = IORegistryGetRootEntry(kIOMainPortDefault)
    defer { IOObjectRelease(root) }
    return IORegistryEntryCreateCFProperty(root, "IOConsoleUsers" as CFString, kCFAllocatorDefault, 0)?
        .takeRetainedValue() as? [[String: Any]] ?? []
}

func currentScreenOwner() -> ScreenOwner { screenOwner(consoleUsers: consoleUsers()) }

/// What an event is, for the gate. Text arrives as key events with a unicode string (virtual key 0); a newline in
/// it counts as Return. Modifier changes count as a key-up, so they never start or extend a hold.
func gateEvent(_ e: CGEvent) -> GateEvent {
    switch e.type {
    case .keyDown, .keyUp:
        let down = e.type == .keyDown
        let code = UInt16(truncatingIfNeeded: e.getIntegerValueField(.keyboardEventKeycode))
        var chars = [UniChar](repeating: 0, count: 8)
        var length = 0
        e.keyboardGetUnicodeString(maxStringLength: chars.count, actualStringLength: &length, unicodeString: &chars)
        let typed = code == 0 && length > 0
        let text = String(utf16CodeUnits: chars, count: min(length, chars.count))
        if typed && (text.contains("\n") || text.contains("\r")) { return down ? .keyDown(36) : .keyUp(36) }
        if typed { return down ? .text : .keyUp(0) }
        return down ? .keyDown(code) : .keyUp(code)
    case .flagsChanged: return .keyUp(UInt16(truncatingIfNeeded: e.getIntegerValueField(.keyboardEventKeycode)))
    case .leftMouseDown, .rightMouseDown, .otherMouseDown: return .mouseDown
    case .leftMouseUp, .rightMouseUp, .otherMouseUp: return .mouseUp
    case .scrollWheel: return .scroll
    default: return .mouseMove
    }
}

/// What an event presses or lets go of, for the down tracker.
func inputEdge(_ e: CGEvent) -> InputEdge {
    let button = { Int(e.getIntegerValueField(.mouseEventButtonNumber)) }
    let code = { UInt16(truncatingIfNeeded: e.getIntegerValueField(.keyboardEventKeycode)) }
    switch e.type {
    case .keyDown: return .keyDown(code())
    case .keyUp: return .keyUp(code())
    case .flagsChanged: return .modifiers(e.flags.rawValue)
    case .leftMouseDown, .rightMouseDown, .otherMouseDown: return .buttonDown(button())
    case .leftMouseUp, .rightMouseUp, .otherMouseUp: return .buttonUp(button())
    default: return .other
    }
}

/// `rapp-host screen`: tells who is on the screen, posts relayed events there, and hands the screen over.
final class ScreenPoster {
    private let output: WorkerOutput
    private let queue = DispatchQueue(label: "rapp.screen")
    private var gate = HoldGate()
    private var downs = DownTracker()
    private var owner = ScreenOwner.unclear
    private var drops = ["held": 0, "not_on_screen": 0, "rapp": 0]
    /// rApp never works itself (SF-261213-08).
    private let selfGuard = SelfInputGuard(ownPid: ProcessInfo.processInfo.processIdentifier, isRapp: InputInjector.isRapp)
    private var lastDropLine = -Double.infinity

    init(output: WorkerOutput) { self.output = output }

    /// Never returns: ends when stdin closes.
    func run() -> Never {
        queue.async { self.look(force: true) }
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now() + 0.1, repeating: 0.1)
        timer.setEventHandler { [self] in
            look(force: false)
            flushDrops(force: false)
        }
        timer.resume()
        output.readScreenCommands(onCommand: { [self] command in queue.async { self.handle(command) } },
                                  onEOF: { exit(ExitCode.ok) })
        dispatchMain()
    }

    private func now() -> Double { ProcessInfo.processInfo.systemUptime }

    /// A line when the owner differs from the last one printed (or always with `force`, the first time).
    private func look(force: Bool) {
        let seen = currentScreenOwner()
        guard force || seen != owner else { return }
        owner = seen
        var name: String?
        if case let .user(uid) = seen, let entry = getpwuid(uid) { name = String(cString: entry.pointee.pw_name) }
        output.emit(.screen(seen, name: name))
    }

    private func handle(_ command: ScreenCommand) {
        switch command {
        case let .post(target, data):
            // The owner is read again now: the last look may be 100 ms old, and a key sent to the wrong account is worse.
            let on = currentScreenOwner()
            guard let event = CGEvent(withDataAllocator: nil, data: data as CFData) else { return }
            let edge = inputEdge(event)
            // The gate sees every event (a click's up may start a hold); an up for something that went down on this
            // screen is posted even when the gate drops it, so nothing stays held down.
            let verdict = gate.admit(gateEvent(event), on: on, expected: target, now: now())
            // rApp never works itself (SF-261213-08): a press, scroll or key down onto rApp's own window goes nowhere.
            if verdict == .post, ontoRapp(event) {
                drops["rapp", default: 0] += 1
            } else if verdict == .post || downs.releases(edge, on: on, expected: target) {
                event.post(tap: .cghidEventTap)
                downs.posted(edge, on: on)
            } else {
                drops[verdict == .held ? "held" : "not_on_screen", default: 0] += 1
            }
            flushDrops(force: false)
        case .handOver:
            handOver()
        }
    }

    /// A press or scroll whose top window at its point is rApp's, or a key down while rApp is in front.
    private func ontoRapp(_ event: CGEvent) -> Bool {
        switch event.type {
        case .leftMouseDown, .rightMouseDown, .otherMouseDown, .scrollWheel:
            return selfGuard.dropsPointer(owner: InputInjector.topOwner(at: event.location).pid)
        case .keyDown:
            return selfGuard.dropsKeys(front: NSWorkspace.shared.frontmostApplication?.processIdentifier)
        default:
            return false
        }
    }

    /// At most one line a second for each reason; the count is the drops since the last line.
    private func flushDrops(force: Bool) {
        guard force || now() - lastDropLine >= 1, drops.values.contains(where: { $0 > 0 }) else { return }
        for reason in ["held", "not_on_screen"] where drops[reason, default: 0] > 0 {
            output.emit(.dropped(reason: reason, count: drops[reason, default: 0]))
            drops[reason] = 0
        }
        lastDropLine = now()
    }

    /// Gives the screen back to the login window, only while it is this process's account that has it.
    private func handOver() {
        guard currentScreenOwner() == .user(uid: getuid()) else {
            output.emit(.handedOver(result: -1, error: "this account is not on the screen"))
            return
        }
        typealias Create = @convention(c) (UnsafeMutablePointer<Int32>?) -> Int32
        guard let handle = dlopen(nil, RTLD_NOW), let symbol = dlsym(handle, "CGSCreateLoginSession") else {
            output.emit(.handedOver(result: -1, error: "CGSCreateLoginSession not found"))
            return
        }
        var session: Int32 = 0
        output.emit(.handedOver(result: unsafeBitCast(symbol, to: Create.self)(&session), error: nil))
    }
}
