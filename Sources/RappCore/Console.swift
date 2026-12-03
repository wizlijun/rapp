import Foundation

// Several macOS accounts on one Mac (multi-account spec §4, §5): only the login session on the screen may
// type, click, paste, unlock or lock. A session in the background still shows its picture, view only.
// macOS only: host-core does not follow (a Windows host has `SessionDisconnected`).

/// `kCGSessionOnConsoleKey`'s value, spelled out so RappCore builds where CoreGraphics has no sessions.
let sessionOnConsoleKey = "kCGSSessionOnConsoleKey"

/// The `inputBlocked` reason while another account has the screen (a reserved word, as Windows' `elevated`).
public let otherUserBy = "other user"

/// What B is told when its paste is refused for it; the controller shows the same words over the picture.
public let otherUserNotice = "别的用户正在用这台电脑的屏幕，现在只能看"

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
