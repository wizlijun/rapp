import Cocoa
import FlutterMacOS

@main
class AppDelegate: FlutterAppDelegate {
  override func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
    // Closing the window only hides it; quitting goes through the tray menu.
    return false
  }

  // Clicking the Dock icon (or opening rapp.app again) brings the main window back, also when the system hands the
  // click to a connection manager (`--cm`) instead of the main process.
  override func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
    openApp()
  }

  /// When the connection manager last started a main process (`ReopenPolicy.launchGrace`).
  private var launchedMainAt: Date?

  /// Opening rApp: the main window, wherever it runs. True when AppKit should go on with its own reopen handling
  /// (this process's windows); a connection manager leaves its own window as it is.
  @discardableResult
  func openApp() -> Bool {
    let cm = SingleInstance.isConnectionManager
    let action = ReopenPolicy.action(
      isConnectionManager: cm, mainRunning: cm && SingleInstance.mainIsRunning(),
      sinceLaunch: launchedMainAt.map { Date().timeIntervalSince($0) })
    switch action {
    case .showOwnWindow:
      showMainWindow()
      return true
    case .showRunningMain:
      SingleInstance.handOff()
    case .launchMain:
      launchedMainAt = Date()
      SingleInstance.launchMain()
    case .wait:
      break
    }
    return false
  }

  @objc private func openAppFromDock(_ sender: NSMenuItem) {
    openApp()
  }

  override func applicationWillFinishLaunching(_ notification: Notification) {
    super.applicationWillFinishLaunching(notification)
    if !SingleInstance.isConnectionManager {
      DistributedNotificationCenter.default().addObserver(
        forName: SingleInstance.showMain, object: nil, queue: .main
      ) { [weak self] _ in self?.showMainWindow() }
    }
  }

  override func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
    if SingleInstance.isConnectionManager {
      // The connection manager's Dock icon is rApp's too: a way to the main window from it.
      let menu = NSMenu()
      let item = NSMenuItem(title: RunnerWords.text("dock.openApp"), action: #selector(openAppFromDock(_:)), keyEquivalent: "")
      item.target = self
      menu.addItem(item)
      return menu
    }
    return DockMenu.shared?.menu()
  }

  /// ⌘Q and the Dock's 退出 ask Dart first (remote windows open → a confirmation). Straight through:
  /// the connection manager, before Dart has spoken, once Dart confirmed, and log out / restart / shut down.
  override func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
    guard let dock = DockMenu.shared, dock.dartReady, !dock.quitConfirmed,
          !SingleInstance.isConnectionManager else { return .terminateNow }
    // The system's quit Apple Event carries a reason (log out, restart, shut down); ⌘Q and the Dock do not.
    let event = NSAppleEventManager.shared().currentAppleEvent
    if event?.attributeDescriptor(forKeyword: AEKeyword(kAEQuitReason)) != nil { return .terminateNow }
    dock.requestQuit()
    return .terminateCancel
  }

  func showMainWindow() {
    for window in NSApp.windows where window is MainFlutterWindow {
      window.makeKeyAndOrderFront(nil)
    }
    NSApp.activate(ignoringOtherApps: true)
  }

  override func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool {
    return true
  }
}

/// One main rapp window per user. `rapp --cm` (A's connection manager) is the same
/// binary and is exempt. A second launch tells the first to show its main window, then exits.
enum SingleInstance {
  static let showMain = Notification.Name("com.rapp.rapp.showMain")
  static let isConnectionManager = CommandLine.arguments.contains("--cm")
  private static var lockFD: Int32 = -1
  static var lockPath: String {
    (NSTemporaryDirectory() as NSString).appendingPathComponent("com.rapp.rapp.gui.lock")
  }

  /// True when this process now holds the lock (kept until exit; the kernel drops it on crash).
  static func claim() -> Bool {
    guard let fd = GuiLock.claim(at: lockPath) else { return false }
    lockFD = fd  // -1 when it cannot lock: never block startup over it
    return true
  }

  /// Whether a main process runs now (holds the lock). The connection manager asks when rApp is opened.
  static func mainIsRunning() -> Bool {
    GuiLock.isHeld(at: lockPath)
  }

  /// Starts a main process: a new instance of this app without `--cm`. A second one that loses the race for the
  /// lock hands off and quits, so a stray extra start does no harm.
  static func launchMain() {
    let config = NSWorkspace.OpenConfiguration()
    config.createsNewApplicationInstance = true
    config.arguments = []
    config.activates = true
    NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: config) { _, error in
      if let error { NSLog("rapp: could not start the main window: %@", error.localizedDescription) }
    }
  }

  /// Held by the main process only while its window is on screen; the kernel drops it on crash.
  private static var visibleFD: Int32 = -1
  private static var visiblePath: String {
    (NSTemporaryDirectory() as NSString).appendingPathComponent("com.rapp.rapp.gui.visible.lock")
  }

  /// The main window came on screen (true) or went away: minimized, closed to the Dock, hidden, covered,
  /// another Space. A blocking lock: a connection manager's probe holds it only for an instant.
  static func setMainVisible(_ on: Bool) {
    if on {
      if visibleFD >= 0 { return }
      let fd = open(visiblePath, O_RDWR | O_CREAT, 0o600)
      if fd < 0 { return }
      if flock(fd, LOCK_EX) != 0 {
        close(fd)
        return
      }
      visibleFD = fd
    } else if visibleFD >= 0 {
      flock(visibleFD, LOCK_UN)
      close(visibleFD)
      visibleFD = -1
    }
  }

  /// Whether the main window is on screen now. The connection manager asks: then the overview already lists who is
  /// in (正在被接入), so the service's automatic `--cm` shows nothing. A main window out of sight still lets it pop up.
  static func mainIsShowing() -> Bool {
    let fd = open(visiblePath, O_RDWR)
    if fd < 0 { return false }  // no lock file: no main window has been on screen since boot
    defer { close(fd) }
    if flock(fd, LOCK_EX | LOCK_NB) != 0 { return true }
    flock(fd, LOCK_UN)
    return false
  }

  /// Ask the running instance (pid in the lock file) to show its main window and give it focus.
  static func handOff() {
    DistributedNotificationCenter.default().postNotificationName(
      showMain, object: nil, userInfo: nil, deliverImmediately: true)
    let text = (try? String(contentsOfFile: lockPath, encoding: .utf8)) ?? ""
    guard let pid = pid_t(text.trimmingCharacters(in: .whitespacesAndNewlines)),
          let other = NSRunningApplication(processIdentifier: pid) else { return }
    if #available(macOS 14.0, *) { NSApp.yieldActivation(to: other) }
    other.activate(options: [])
  }
}
