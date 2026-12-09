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

/// A key, button or modifier change, as the down tracker sees it. `modifiers`: the held modifier bits after a
/// modifier change (`DownTracker.modifierMask` of the event's flags).
public enum InputEdge: Equatable, Sendable {
    case keyDown(UInt16), keyUp(UInt16), buttonDown(Int), buttonUp(Int), modifiers(UInt64), other
}

/// What was posted down and is not up yet, and on which screen. The gate drops events while it holds, and the screen
/// may change under a held key: either would leave a key, a button or a modifier down. So an up that releases
/// something this session saw go down is posted even when the gate holds it (an up types nothing). It is never posted
/// to another session: once a different owner is on the screen, the downs are forgotten (that session never saw them).
public struct DownTracker {
    /// Shift, Control, Option, Command and Fn (Caps Lock is a toggle, not held).
    public static let modifierMask: UInt64 = 0x02_0000 | 0x04_0000 | 0x08_0000 | 0x10_0000 | 0x80_0000

    private var keys: Set<UInt16> = []
    private var buttons: Set<Int> = []
    private var mods: UInt64 = 0
    /// Where the downs went.
    private var session: ScreenOwner?

    public init() {}

    /// Nothing is down.
    public var isEmpty: Bool { keys.isEmpty && buttons.isEmpty && mods == 0 }

    /// Whether `e`, meant for `expected` while `on` has the screen, lets go of something that went down on that same
    /// screen: post it whatever the gate says.
    public func releases(_ e: InputEdge, on: ScreenOwner, expected: ScreenOwner) -> Bool {
        guard on != .unclear, on == expected, on == session else { return false }
        switch e {
        case .keyUp(let code): return keys.contains(code)
        case .buttonUp(let n): return buttons.contains(n)
        case .modifiers(let now):
            let m = now & Self.modifierMask
            return mods & ~m != 0 && m & ~mods == 0
        default: return false
        }
    }

    /// `e` was posted while `on` had the screen.
    public mutating func posted(_ e: InputEdge, on: ScreenOwner) {
        if session != on {
            self = DownTracker()
            session = on
        }
        switch e {
        case .keyDown(let code): keys.insert(code)
        case .keyUp(let code): keys.remove(code)
        case .buttonDown(let n): buttons.insert(n)
        case .buttonUp(let n): buttons.remove(n)
        case .modifiers(let now): mods = now & Self.modifierMask
        case .other: break
        }
    }
}
