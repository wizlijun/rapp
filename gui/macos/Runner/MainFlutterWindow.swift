import Cocoa
import FlutterMacOS
import RappCore

class MainFlutterWindow: NSWindow {
  /// The system's text size, read once by Dart at start.
  private var systemChannel: FlutterMethodChannel?
  /// The app lock's `away` calls ({why, on}): the window out of sight, the screen locked, the session switched away,
  /// the display asleep. Dart counts away from the first to the last.
  private var lockChannel: FlutterMethodChannel?
  private var lockObservers = [NSObjectProtocol]()

  override func awakeFromNib() {
    // Before Flutter starts: a second main instance only hands off and quits.
    if !SingleInstance.isConnectionManager && !SingleInstance.claim() {
      SingleInstance.handOff()
      exit(0)
    }
    // The connection manager stays out of sight while the main window is on screen: its overview lists the same
    // sessions.
    if SingleInstance.isConnectionManager && SingleInstance.mainIsShowing() {
      exit(0)
    }
    // Forward process arguments (minus argv[0]) to Dart's main(args), e.g. `--cm`.
    let project = FlutterDartProject()
    project.dartEntrypointArguments = Array(CommandLine.arguments.dropFirst())
    let flutterViewController = RappFlutterViewController(project: project)
    let windowFrame = self.frame
    self.contentViewController = flutterViewController
    self.setFrame(windowFrame, display: true)

    RegisterGeneratedPlugins(registry: flutterViewController)
    UnlockPlugin.register(with: flutterViewController.registrar(forPlugin: "RappUnlock"))
    SessionPlugin.register(with: flutterViewController.registrar(forPlugin: "RappSession"))
    SecureInputPlugin.register(with: flutterViewController.registrar(forPlugin: "RappSecureInput"), window: self)

    SpeechPlugin.register(with: flutterViewController.registrar(forPlugin: "RappSpeech"), window: self)

    ComposerPlugin.register(with: flutterViewController.registrar(forPlugin: "RappComposer"))
    PosPlugin.register(with: flutterViewController.registrar(forPlugin: "RappPos"))
    if !SingleInstance.isConnectionManager {
      CanvasPlugin.register(with: flutterViewController.registrar(forPlugin: "RappCanvas"), window: self)
      DictationPlugin.register(with: flutterViewController.registrar(forPlugin: "RappDictation"), window: self)
      AttachPlugin.register(with: flutterViewController.registrar(forPlugin: "RappAttach"), view: flutterViewController.view)
      DockMenu.register(messenger: flutterViewController.engine.binaryMessenger)
    }

    let system = FlutterMethodChannel(name: "rapp/system", binaryMessenger: flutterViewController.engine.binaryMessenger)
    system.setMethodCallHandler { call, result in
      if call.method == "fontSize" {
        result(Double(NSFont.systemFontSize))
      } else {
        result(FlutterMethodNotImplemented)
      }
    }
    systemChannel = system
    // Minimized, hidden, fully covered or on another Space: Dart pauses the stage's picture (v15).
    NotificationCenter.default.addObserver(forName: NSWindow.didChangeOcclusionStateNotification, object: self,
                                           queue: .main) { [weak self] _ in
      guard let self else { return }
      let visible = self.occlusionState.contains(.visible)
      if !SingleInstance.isConnectionManager { SingleInstance.setMainVisible(visible) }
      self.systemChannel?.invokeMethod("visible", arguments: visible)
      // Only minimized or hidden is away for the lock: covered by another window is not.
      self.lockChannel?.invokeMethod("away", arguments: ["why": "window",
                                                          "on": !self.isVisible || self.isMiniaturized || NSApp.isHidden])
    }
    if !SingleInstance.isConnectionManager { watchAway(flutterViewController.engine.binaryMessenger) }
    InputOriginMonitor.shared.register(flutterViewController.engine.binaryMessenger)

    super.awakeFromNib()
  }

  /// The system side of the app lock's away (spec §5): the screen locked, the session switched to another user, the
  /// display asleep. The window's own part goes with its occlusion above.
  private func watchAway(_ messenger: FlutterBinaryMessenger) {
    let channel = FlutterMethodChannel(name: "rapp/system_lock", binaryMessenger: messenger)
    lockChannel = channel
    func away(_ why: String, _ on: Bool) -> (Notification) -> Void {
      { _ in channel.invokeMethod("away", arguments: ["why": why, "on": on]) }
    }
    let workspace = NSWorkspace.shared.notificationCenter
    let pairs: [(NotificationCenter, Notification.Name, String, Bool)] = [
      (workspace, NSWorkspace.screensDidSleepNotification, "sleep", true),
      (workspace, NSWorkspace.screensDidWakeNotification, "sleep", false),
      (workspace, NSWorkspace.sessionDidResignActiveNotification, "session", true),
      (workspace, NSWorkspace.sessionDidBecomeActiveNotification, "session", false),
      (DistributedNotificationCenter.default(), Notification.Name("com.apple.screenIsLocked"), "screen", true),
      (DistributedNotificationCenter.default(), Notification.Name("com.apple.screenIsUnlocked"), "screen", false),
    ]
    lockObservers = pairs.map { center, name, why, on in
      center.addObserver(forName: name, object: nil, queue: .main, using: away(why, on))
    }
  }
}

/// Whether the last mouse button events in this app came from a mouse or trackpad, or were posted by a program
/// (SF-261213-08): 「批准」「允许这一次」「放行」 ask before they act (`gui/lib/human_press.dart`). Every mouse button
/// down or up that reaches the app (a local monitor sees only this app's) is noted with its source: a posted event
/// carries its poster's pid (`InputOrigin.isSynthetic`). An accessibility press (AXPress) makes no event at all.
final class InputOriginMonitor {
  static let shared = InputOriginMonitor()
  private var monitor: Any?
  private var lastReal: TimeInterval?
  private var lastSynthetic: TimeInterval?
  private lazy var windowServer: Int32? = InputOriginMonitor.windowServerPid()

  /// `rapp/input_origin` `recent`: {realAgo, syntheticAgo} in seconds, null for never.
  func register(_ messenger: FlutterBinaryMessenger) {
    start()
    let channel = FlutterMethodChannel(name: "rapp/input_origin", binaryMessenger: messenger)
    channel.setMethodCallHandler { [weak self] call, result in
      guard call.method == "recent", let self else { return result(FlutterMethodNotImplemented) }
      let now = ProcessInfo.processInfo.systemUptime
      result(["realAgo": self.lastReal.map { now - $0 } as Any? ?? NSNull(),
              "syntheticAgo": self.lastSynthetic.map { now - $0 } as Any? ?? NSNull()])
    }
  }

  private func start() {
    guard monitor == nil else { return }
    // Mouse buttons only: a guarded button takes no key (`gui/lib/human_press.dart`).
    let kinds: NSEvent.EventTypeMask = [.leftMouseDown, .leftMouseUp, .rightMouseDown, .rightMouseUp,
                                        .otherMouseDown, .otherMouseUp]
    monitor = NSEvent.addLocalMonitorForEvents(matching: kinds) { [weak self] event in
      self?.note(event)
      return event
    }
  }

  private func note(_ event: NSEvent) {
    let now = ProcessInfo.processInfo.systemUptime
    // An event made inside the app has no system event behind it: not a person's.
    guard let cg = event.cgEvent else {
      lastSynthetic = now
      return
    }
    let pid = cg.getIntegerValueField(.eventSourceUnixProcessID)
    if InputOrigin.isSynthetic(sourcePid: pid, windowServerPid: windowServer) {
      lastSynthetic = now
    } else {
      lastReal = now
    }
  }

  /// The window server's pid, found once by name among all processes.
  private static func windowServerPid() -> Int32? {
    let count = proc_listallpids(nil, 0)
    guard count > 0 else { return nil }
    var pids = [Int32](repeating: 0, count: Int(count) + 64)
    let got = proc_listallpids(&pids, Int32(pids.count * MemoryLayout<Int32>.size))
    for pid in pids.prefix(Int(max(got, 0))) where pid > 0 {
      var name = [CChar](repeating: 0, count: 64)
      if proc_name(pid, &name, UInt32(name.count)) > 0, String(cString: name) == "WindowServer" { return pid }
    }
    return nil
  }
}
