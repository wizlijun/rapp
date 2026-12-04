import Foundation

// Several macOS accounts on one Mac (multi-account spec §4, §5; phase 2, 2026-12-04): a session in the background
// is worked remotely like one on the screen, its input posted into this session only. Two things still wait for the
// screen, as they would reach whoever is on it: typing the unlock password and locking the screen.
// macOS only: host-core does not follow (a Windows host has `SessionDisconnected`).

/// `kCGSessionOnConsoleKey`'s value, spelled out so RappCore builds where CoreGraphics has no sessions.
let sessionOnConsoleKey = "kCGSSessionOnConsoleKey"

/// Whether this login session is the one on the screen, from `CGSessionCopyCurrentDictionary()`.
/// Nothing to read counts as on the screen, so a Mac with one account behaves as it always did.
public func onConsole(_ session: [String: Any]?) -> Bool {
    session?[sessionOnConsoleKey] as? Bool ?? true
}

/// Behind the lock screen, and on the screen: only then is there a lock screen to wait on or type at.
/// A session in the background can report itself locked as well; it has no lock screen of its own to show.
public func lockedHere(_ session: [String: Any]?) -> Bool {
    screenLocked(session) && onConsole(session)
}
