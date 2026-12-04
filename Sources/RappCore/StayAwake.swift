/// What a session holds besides keeping the machine itself awake (multi-account phase 2).
public struct AwakeParts: Equatable {
    /// Keep the display from idling to sleep.
    public let display: Bool
    /// Declare user activity now and then, so the screen saver and its lock do not start.
    public let userActivity: Bool

    public init(display: Bool, userActivity: Bool) {
        self.display = display
        self.userActivity = userActivity
    }
}

/// Power management is the whole machine's: a session in the background holding the display or declaring activity
/// would keep whoever is on the screen from idling into the screen saver and the lock. Off the screen a session keeps
/// only the machine awake (its network stays up); on the screen it holds everything, as before.
public func awakeParts(onConsole: Bool) -> AwakeParts {
    AwakeParts(display: onConsole, userActivity: onConsole)
}

/// Keeps A awake while one session is open: one hold per session, released
/// exactly once. The platform calls are injected so the bookkeeping is
/// testable; rapp-host passes IOKit power assertions.
public final class StayAwake {
    private let hold: () -> UInt32?
    private let release: (UInt32) -> Void
    private var held: UInt32?
    private var begun = false

    /// `hold` returns an id to release later, or nil if the system refused.
    public init(hold: @escaping () -> UInt32?, release: @escaping (UInt32) -> Void) {
        self.hold = hold
        self.release = release
    }

    /// True when a hold is in place after the call.
    @discardableResult
    public func begin() -> Bool {
        guard !begun else { return held != nil }
        begun = true
        held = hold()
        return held != nil
    }

    public func end() {
        guard begun else { return }
        begun = false
        if let id = held { release(id) }
        held = nil
    }
}
