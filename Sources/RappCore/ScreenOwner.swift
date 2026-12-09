import Foundation

// Who is on the Mac's physical screen, from the kernel's list of login sessions (IOConsoleUsers). Pure: the caller
// reads the registry (macOS only), so this file builds for iOS too. Rules ported from scripts/probe-login-entry.

/// Who the screen belongs to right now.
public enum ScreenOwner: Equatable, Sendable {
    case loginWindow
    case user(uid: UInt32)
    case unclear
}

/// Exactly one session on the screen. Root (uid 0) with its login not done is the login window; a user (uid >= 1)
/// with login done is that user. Anything else, or no answer, is `.unclear`.
public func screenOwner(consoleUsers: [[String: Any]]) -> ScreenOwner {
    let shown = consoleUsers.filter { $0["kCGSSessionOnConsoleKey"] as? Bool == true }
    guard shown.count == 1, let uid = shown[0]["kCGSSessionUserIDKey"] as? Int, uid >= 0 else { return .unclear }
    let done = shown[0]["kCGSessionLoginDoneKey"] as? Bool == true
    if uid == 0 { return done ? .unclear : .loginWindow }
    return done ? .user(uid: UInt32(uid)) : .unclear
}
