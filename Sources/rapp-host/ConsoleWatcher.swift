import AppKit
import CoreGraphics
import RappCore

/// This login session's place on the screen (multi-account spec §4.1, §5). Several macOS accounts can each run
/// rApp; only the one on the screen may act on it. Read again right where input is about to go out.
enum Console {
    /// Whether this login session is the one on the screen now.
    static func here() -> Bool { onConsole(session()) }

    /// Behind the lock screen, and on the screen: the only lock screen this session may wait on or type at.
    static func lockedHere() -> Bool { RappCore.lockedHere(session()) }

    private static func session() -> [String: Any]? { CGSessionCopyCurrentDictionary() as? [String: Any] }
}

/// Posts B's key, click or paste into this login session only (`.cgSessionEventTap`, not the machine-wide HID
/// tap that reaches whoever is on the screen), and only while this session is on the screen (multi-account §5).
func postHere(_ event: CGEvent) {
    guard Console.here() else { return }
    event.post(tap: .cgSessionEventTap)
}

/// Follows whether this login session is on the screen: the session switch notifications at once, and a look
/// every second as a backstop. `onLook` gets the answer on `queue` after every look, changed or not.
final class ConsoleWatcher {
    private let queue: DispatchQueue
    private let onLook: (Bool) -> Void
    private var observers: [NSObjectProtocol] = []
    private var timer: DispatchSourceTimer?

    init(queue: DispatchQueue, onLook: @escaping (Bool) -> Void) {
        self.queue = queue
        self.onLook = onLook
    }

    /// On `queue`: looks once now, then on every switch and every second.
    func start() {
        let center = NSWorkspace.shared.notificationCenter
        let switches = [(NSWorkspace.sessionDidResignActiveNotification, false),
                        (NSWorkspace.sessionDidBecomeActiveNotification, true)]
        for (name, here) in switches {
            observers.append(center.addObserver(forName: name, object: nil, queue: nil) { [weak self] _ in
                self?.queue.async { self?.report(here) }
            })
        }
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now() + 1, repeating: 1.0)
        timer.setEventHandler { [weak self] in self?.report(Console.here()) }
        timer.resume()
        self.timer = timer
        report(Console.here())
    }

    /// On `queue`: nothing is reported after this.
    func stop() {
        timer?.cancel()
        timer = nil
        for observer in observers { NSWorkspace.shared.notificationCenter.removeObserver(observer) }
        observers = []
    }

    private func report(_ here: Bool) {
        guard timer != nil else { return }
        onLook(here)
    }
}
