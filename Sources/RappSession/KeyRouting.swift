import Foundation
#if canImport(AppKit)
import AppKit
#endif

/// Modifier keys held with a key event. The bits match `NSEvent.ModifierFlags` and `CGEventFlags`
/// (and the wire's `modifiers`); the device-dependent low bits are kept in `rawValue`.
public struct KeyFlags: OptionSet, Sendable {
    public let rawValue: UInt64
    public init(rawValue: UInt64) { self.rawValue = rawValue }

    public static let capsLock = KeyFlags(rawValue: 1 << 16)
    public static let shift = KeyFlags(rawValue: 1 << 17)
    public static let control = KeyFlags(rawValue: 1 << 18)
    public static let option = KeyFlags(rawValue: 1 << 19)
    public static let command = KeyFlags(rawValue: 1 << 20)
    public static let numericPad = KeyFlags(rawValue: 1 << 21)
    public static let function = KeyFlags(rawValue: 1 << 23)
}

#if canImport(AppKit)
extension KeyFlags {
    public init(_ f: NSEvent.ModifierFlags) { self.init(rawValue: UInt64(f.rawValue)) }
}
#endif

/// Where a key event from the embedded picture goes: to rApp itself (Flutter) or to A.
public enum KeyRoute: Equatable {
    case local
    case remote
}

/// The writing panel's shortcut (gui.json's `composer_hotkey`, the Dart twin is `composer_hotkey.dart`): a key with
/// exactly these modifiers. ⌃↩ unless the user recorded another; ↩ and the keypad's enter are one key here.
public struct ComposerHotkey: Equatable, Sendable {
    public let keyCode: UInt16
    public let flags: KeyFlags

    public init(keyCode: UInt16, flags: KeyFlags) {
        self.keyCode = keyCode
        self.flags = flags.intersection([.control, .option, .shift, .command])
    }

    /// ⌃↩.
    public static let standard = ComposerHotkey(keyCode: 36, flags: .control)

    /// Parses `{"key_code":36,"modifiers":262144}`. A missing or bad value, a modifier key, Esc or Tab, or no ⌃ ⌥ ⌘
    /// gives `.standard` (Dart checks the rest before it sends one).
    public init(json: Any?) {
        guard let d = json as? [String: Any], let raw = d["key_code"] as? Int, let code = UInt16(exactly: raw),
              let rawMods = d["modifiers"] as? Int, rawMods >= 0
        else { self = .standard; return }
        let mods = KeyFlags(rawValue: UInt64(rawMods)).intersection([.control, .option, .shift, .command])
        if (54...63).contains(code) || code == 53 || code == 48 || mods.intersection([.control, .option, .command]).isEmpty {
            self = .standard
            return
        }
        self.init(keyCode: code, flags: mods)
    }

    /// A press of `keyCode` with `flags` is this shortcut.
    public func matches(keyCode code: UInt16, flags: KeyFlags) -> Bool {
        let enters: Set<UInt16> = [36, 76]
        let same = code == keyCode || (enters.contains(code) && enters.contains(keyCode))
        return same && flags.intersection([.control, .option, .shift, .command]) == self.flags
    }
}

/// While the picture has focus every key goes to A except ⌃⌘ chords (rApp's own shortcuts),
/// the writing panel's (`composer`, ⌃↩ unless changed) and plain ⌘Q (quit rApp); without focus every key stays with
/// rApp.
public func routeKey(keyCode: UInt16, flags: KeyFlags, pictureFocused: Bool,
                     composer: ComposerHotkey = .standard) -> KeyRoute {
    let mods = flags.intersection([.command, .control, .option, .shift])
    if mods.contains([.control, .command]) { return .local }
    if mods == [.command] && keyCode == 12 { return .local }
    if composer.matches(keyCode: keyCode, flags: mods) { return .local }
    return pictureFocused ? .remote : .local
}

/// Synthetic key events (VNC, Screen Sharing, CGEvent-based paste) often carry device-independent
/// modifier bits (.command, .shift, .option, .control) without the left/right device bits that
/// Flutter's macOS key responder requires to synthesize modifier presses. Fill in the left device
/// bit whenever a modifier bit is set with neither side bit present.
public func withSidedModifierBits(_ flags: KeyFlags) -> KeyFlags {
    var raw = flags.rawValue
    let pairs: [(KeyFlags, UInt64, UInt64)] = [
        (.command, 0x8, 0x8 | 0x10),
        (.shift, 0x2, 0x2 | 0x4),
        (.option, 0x20, 0x20 | 0x40),
        (.control, 0x1, 0x1 | 0x2000),
    ]
    for (bit, left, pair) in pairs where flags.contains(bit) && (raw & pair) == 0 {
        raw |= left
    }
    return KeyFlags(rawValue: raw)
}

/// For a modifier key's `flagsChanged` event: whether the key is now down. Left and right keys
/// are told apart by the device-dependent bits in `rawValue` (IOKit's NX_DEVICE*KEYMASK), so
/// releasing one of two held shifts reads as a release; fn and caps lock use their own bit. If
/// an event carries no device bits for the pair, the device-independent bit decides. Nil for key
/// codes that are not modifier keys (54–63).
public func modifierKeyIsDown(keyCode: UInt16, flags: KeyFlags) -> Bool? {
    let bit: KeyFlags
    let device: (mine: UInt64, pair: UInt64)?
    switch keyCode {
    case 55: (bit, device) = (.command, (0x8, 0x8 | 0x10))
    case 54: (bit, device) = (.command, (0x10, 0x8 | 0x10))
    case 56: (bit, device) = (.shift, (0x2, 0x2 | 0x4))
    case 60: (bit, device) = (.shift, (0x4, 0x2 | 0x4))
    case 58: (bit, device) = (.option, (0x20, 0x20 | 0x40))
    case 61: (bit, device) = (.option, (0x40, 0x20 | 0x40))
    case 59: (bit, device) = (.control, (0x1, 0x1 | 0x2000))
    case 62: (bit, device) = (.control, (0x2000, 0x1 | 0x2000))
    case 57: (bit, device) = (.capsLock, nil)
    case 63: (bit, device) = (.function, nil)
    default: return nil
    }
    guard flags.contains(bit) else { return false }
    guard let device, flags.rawValue & device.pair != 0 else { return true }
    return flags.rawValue & device.mine != 0
}

/// Caps lock's `flagsChanged` reports the lock toggling, not a key held: it is never tracked.
private let capsLockKey: UInt16 = 57

/// What to do with one key event: where it goes, and the keys A holds that must be released
/// first (sent to A before the event goes on).
public struct KeyDecision: Equatable {
    public var route: KeyRoute
    public var release: [UInt16]

    public init(_ route: KeyRoute, release: [UInt16] = []) {
        self.route = route
        self.release = release
    }
}

/// The keys A has been sent a press for and not yet a release, so none stays stuck on A when
/// the picture loses focus.
public struct KeyTracker {
    private var held = Set<UInt16>()

    /// The writing panel's shortcut, kept from A (`set_composer_hotkey`).
    public var composer = ComposerHotkey.standard

    public init() {}

    public mutating func down(_ code: UInt16) {
        guard code != capsLockKey else { return }
        held.insert(code)
    }

    public mutating func up(_ code: UInt16) { held.remove(code) }

    public func isDown(_ code: UInt16) -> Bool { held.contains(code) }

    /// The held keys, ascending, and forgets them: the caller sends A a release for each.
    public mutating func releaseAll() -> [UInt16] {
        defer { held.removeAll() }
        return held.sorted()
    }

    /// Routes one press or release and keeps track of what A holds. A release goes to A exactly
    /// when A got the press, so both A and rApp always see matched pairs. A press that stays
    /// local while the picture has focus is a reserved chord (⌃⌘…, ⌘Q): whatever A holds (the
    /// chord's first modifiers) is released on A first, so nothing stays held there.
    public mutating func route(keyCode: UInt16, down isDown: Bool, flags: KeyFlags,
                               pictureFocused: Bool) -> KeyDecision {
        route(keyCode: keyCode, down: isDown,
              to: routeKey(keyCode: keyCode, flags: flags, pictureFocused: pictureFocused, composer: composer),
              focused: pictureFocused)
    }

    /// The pairing rule for a press or release that `to` routes; `focused`: A's window has the keys
    /// (a local press then releases what A holds).
    mutating func route(keyCode: UInt16, down isDown: Bool, to: KeyRoute, focused: Bool) -> KeyDecision {
        if keyCode == capsLockKey { return KeyDecision(to) }
        if !isDown {
            guard held.contains(keyCode) else { return KeyDecision(.local) }
            up(keyCode)
            return KeyDecision(.remote)
        }
        guard to == .remote else { return KeyDecision(.local, release: focused ? releaseAll() : []) }
        down(keyCode)
        return KeyDecision(.remote)
    }
}

/// Whether a key press on the picture opens the writing panel (type-to-compose): a first press
/// (not a repeat) without ⌘ ⌃ ⌥ or Fn/Globe whose characters, under the current layout, are
/// exactly one letter. Shift and caps lock are fine; judged by character, not key position.
public func isComposeKey(characters: String?, flags: KeyFlags, isRepeat: Bool) -> Bool {
    guard !isRepeat, flags.intersection([.command, .control, .option, .function]).isEmpty,
          let chars = characters, chars.count == 1, let c = chars.first else { return false }
    return c.isLetter
}

/// The session whose writing panel a main-window key opens (type-to-compose), or nil when the key
/// goes on as usual: a key-down on the focused picture, compose on for it, and a compose letter.
/// `remoteSecure`: A's focus is in a password field (v13 `secureFocus`): keys go straight to A, so a
/// password is never shown in the panel or kept in the input record.
public func composeStart(keyDown: Bool, composeOn: Bool, targetSid: Int64?, characters: String?,
                         flags: KeyFlags, isRepeat: Bool, remoteSecure: Bool = false) -> Int64? {
    guard keyDown, composeOn, !remoteSecure, let sid = targetSid,
          isComposeKey(characters: characters, flags: flags, isRepeat: isRepeat) else { return nil }
    return sid
}

/// One printable character that starts writing in the inline bar: not a space (with nothing composed a space is a
/// space: a pager's page key, a game's jump), not a control character, not AppKit's function-key private codes.
public func opensInlineBar(_ characters: String?) -> Bool {
    guard let s = characters, s.unicodeScalars.count == 1, let u = s.unicodeScalars.first?.value else { return false }
    if u <= 0x20 || u == 0x7f { return false }
    if u >= 0x80 && u < 0xa0 { return false }
    if u >= 0xF700 && u <= 0xF8FF { return false }
    return true
}

/// Whether a key on the focused picture or text terminal opens the inline writing bar (inline-ime spec 2026-12-13
/// §4.3, rule 6; the Dart twin is `keyWay` in inline_bar.dart): a first press (not a repeat) of one printable
/// character (`opensInlineBar`) with neither ⌘ nor ⌃ nor Fn — nor ⌥ on a text terminal, whose Alt-letter is a key —
/// while the local input source is not ASCII. Never with A's focus in a password field (`remoteSecure`), never the
/// voice or writing-panel hotkey's own key (`reserved`). `localASCII` is asked last, only when the rest holds.
// INLINE-BAR: 就地写作条第一期，随时可能撤下来（见 gui/lib/embed/inline_bar.dart 开头）。只在 Dart 要条时才用到。
public func inlineBarStart(keyDown: Bool, barOn: Bool, characters: String?, flags: KeyFlags, isRepeat: Bool,
                           terminal: Bool = false, remoteSecure: Bool = false, reserved: Bool = false,
                           localASCII: () -> Bool) -> Bool {
    guard keyDown, barOn, !isRepeat, !remoteSecure, !reserved else { return false }
    var chords: KeyFlags = [.command, .control, .function]
    if terminal { chords.insert(.option) }
    guard flags.intersection(chords).isEmpty, opensInlineBar(characters) else { return false }
    return !localASCII()
}

/// What `ComposeHold.add` did with an event.
public enum HoldAdd: Equatable {
    /// Queued behind the letter.
    case held
    /// Nothing is held: route the event as usual.
    case notHolding
    /// The hold was too old or too long and is gone, unreplayed: route the event as usual, and let
    /// go of what A holds (a release that sat in the hold is gone with it).
    case dropped
}

/// The compose letter and every main-window key event after it, held until Dart has moved the
/// caret into the writing panel and asks for them back (so fast typing stays in order and none
/// reaches A). A hold older than `expiry` or longer than `cap` is dropped, never replayed late.
public struct ComposeHold<Event> {
    private let expiry: TimeInterval
    private let cap: Int
    private var sid: Int64?
    private var started: TimeInterval = 0
    private var events: [Event] = []

    // 1.5 s, not one frame: the first panel open can be slow, and its letters must not be lost.
    public init(expiry: TimeInterval = 1.5, cap: Int = 32) {
        self.expiry = expiry
        self.cap = cap
    }

    public var holding: Bool { sid != nil }

    public mutating func start(sid: Int64, _ e: Event, now: TimeInterval) {
        self.sid = sid
        started = now
        events = [e]
    }

    /// Queues `e` behind the held ones, or says why not (see `HoldAdd`).
    public mutating func add(_ e: Event, now: TimeInterval) -> HoldAdd {
        guard sid != nil else { return .notHolding }
        guard now - started <= expiry, events.count < cap else {
            clear()
            return .dropped
        }
        events.append(e)
        return .held
    }

    /// Picture focus moved to `sid`: a hold for another picture, or for one whose compose just went
    /// off (the panel will not open), is dropped. nil is the panel's own blur before the replay, so
    /// the hold stays.
    public mutating func focus(_ sid: Int64?, compose: Bool = true) {
        if let sid, let held = self.sid, held != sid || !compose { clear() }
    }

    /// The held events in arrival order when the hold is `sid`'s and still fresh; always clears.
    public mutating func take(sid: Int64, now: TimeInterval) -> [Event] {
        defer { clear() }
        guard self.sid == sid, now - started <= expiry else { return [] }
        return events
    }

    private mutating func clear() {
        sid = nil
        events = []
    }
}
