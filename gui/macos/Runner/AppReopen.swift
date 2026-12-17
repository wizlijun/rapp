import Foundation

/// What opening rApp (Dock icon, `open -a rapp`, Finder, Spotlight, the Dock menu's 打开 rApp) does in this
/// process. Launch Services hands a reopen to whichever rapp instance is running, and that may be a connection
/// manager (`rapp --cm`, started by the service when a device connects) while no main window runs at all.
enum ReopenAction: Equatable {
  /// This is the main process: bring its own main window forward.
  case showOwnWindow
  /// A connection manager while a main process runs: ask that one to show its window (`SingleInstance.handOff`).
  case showRunningMain
  /// A connection manager and no main process: start one, a new instance without `--cm`.
  case launchMain
  /// A connection manager that just started a main process which has not taken its lock yet: nothing more.
  case wait
}

enum ReopenPolicy {
  /// How long a started main process has to take its lock before another open starts one again.
  static let launchGrace: TimeInterval = 5

  /// `sinceLaunch`: seconds since this process last started a main one (nil: never). The connection manager's own
  /// window is left as it is in every case.
  static func action(isConnectionManager: Bool, mainRunning: Bool, sinceLaunch: TimeInterval?) -> ReopenAction {
    if !isConnectionManager { return .showOwnWindow }
    if mainRunning { return .showRunningMain }
    if let since = sinceLaunch, since >= 0, since < launchGrace { return .wait }
    return .launchMain
  }
}

/// The main instance's lock file (`flock`): the kernel drops it when the holder exits or crashes.
enum GuiLock {
  /// Takes the lock at `path` for this process and writes its pid. The fd to keep open while it is held,
  /// -1 when the file cannot be opened (startup never blocks over it), nil when another process holds it.
  static func claim(at path: String) -> Int32? {
    let fd = open(path, O_RDWR | O_CREAT, 0o600)
    if fd < 0 { return -1 }
    if flock(fd, LOCK_EX | LOCK_NB) != 0 {
      close(fd)
      return nil
    }
    ftruncate(fd, 0)
    let pid = "\(getpid())"
    _ = pid.withCString { write(fd, $0, strlen($0)) }
    return fd
  }

  /// Whether some process holds the lock at `path` now. Only a lock that is surely taken counts: with no file
  /// (none since boot) or any other error it is free, and starting a main instance is safe then because a second
  /// one hands off and quits. The probe holds the lock only for an instant.
  static func isHeld(at path: String) -> Bool {
    let fd = open(path, O_RDWR)
    if fd < 0 { return false }
    defer { close(fd) }
    if flock(fd, LOCK_EX | LOCK_NB) != 0 { return errno == EWOULDBLOCK }
    flock(fd, LOCK_UN)
    return false
  }
}
