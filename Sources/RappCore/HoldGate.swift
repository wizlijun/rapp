import Foundation

// Input meant for one screen must not reach another. Checking the screen before each event is not enough: a key sent
// 637 ms after Return reached the account that was logging in. So nothing is posted for `holdSeconds` after anything
// that may log in (Return, Enter, or a click after typing); held events are dropped, not kept.

public enum GateEvent: Equatable, Sendable {
    case keyDown(UInt16), keyUp(UInt16), text, mouseDown, mouseUp, mouseMove, scroll
}

public enum GateVerdict: Equatable, Sendable {
    case post, held, notOnScreen
}

public struct HoldGate {
    public let holdSeconds: Double
    private var holdUntil = -Double.infinity
    private var submitKey: UInt16?
    /// Typed since the last hold: a click may then be on the arrow beside the password.
    private var typed = false

    public init(holdSeconds: Double = 3) { self.holdSeconds = holdSeconds }

    public mutating func admit(_ e: GateEvent, on: ScreenOwner, expected: ScreenOwner, now: Double) -> GateVerdict {
        guard on == expected, on != .unclear else { return .notOnScreen }
        // The key-up of the Return that started the hold still passes, so the key is not left down.
        if case .keyUp(let code) = e, code == submitKey, now < holdUntil { return .post }
        if now < holdUntil { return .held }
        switch e {
        case .keyDown(let code) where code == 36 || code == 76:
            holdUntil = now + holdSeconds
            submitKey = code
            typed = false
        case .keyDown, .text:
            typed = true
        case .mouseUp:
            if typed {
                holdUntil = now + holdSeconds
                submitKey = nil
                typed = false
            }
        default:
            break
        }
        return .post
    }
}
