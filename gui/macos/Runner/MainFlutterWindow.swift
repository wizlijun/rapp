import Cocoa
import FlutterMacOS

class MainFlutterWindow: NSWindow {
  /// The system's text size, read once by Dart at start.
  private var systemChannel: FlutterMethodChannel?
  /// The app lock's `away` calls ({why, on}): the window out of sight, the screen locked, the session switched away,
  /// the display asleep. Dart counts away from the first to the last.
  private var lockChannel: FlutterMethodChannel?
  private var lockObservers = [NSObjectProtocol]()
  /// 「圆桌骑士」 (rt-mac-pack spec §4): opens the round table's window, or brings it to the front.
  private var knightsChannel: FlutterMethodChannel?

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
    LanguagePlugin.register(messenger: flutterViewController.engine.binaryMessenger)
    UnlockPlugin.register(with: flutterViewController.registrar(forPlugin: "RappUnlock"))
    SessionPlugin.register(with: flutterViewController.registrar(forPlugin: "RappSession"))
    SecureInputPlugin.register(with: flutterViewController.registrar(forPlugin: "RappSecureInput"), window: self)

    SpeechPlugin.register(with: flutterViewController.registrar(forPlugin: "RappSpeech"), window: self)

    ComposerPlugin.register(with: flutterViewController.registrar(forPlugin: "RappComposer"))
    PosPlugin.register(with: flutterViewController.registrar(forPlugin: "RappPos"))
    if !SingleInstance.isConnectionManager {
      CanvasPlugin.register(with: flutterViewController.registrar(forPlugin: "RappCanvas"), window: self)
      ReaderPlugin.register(with: flutterViewController.registrar(forPlugin: "RappReader"))
      DictationPlugin.register(with: flutterViewController.registrar(forPlugin: "RappDictation"), window: self)
      AttachPlugin.register(with: flutterViewController.registrar(forPlugin: "RappAttach"), view: flutterViewController.view)
      DockMenu.register(messenger: flutterViewController.engine.binaryMessenger)
      knightsChannel = KnightsWindow.register(messenger: flutterViewController.engine.binaryMessenger)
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

/// 「圆桌骑士」 on the Mac (rt-mac-pack spec §4). `open` {bundleId, paths, env}: always through LaunchServices
/// (NSWorkspace.openApplication), so a copy already running gets a reopen and a minimized window comes back too.
/// Running already (whichever copy): that copy, `focused`; else the first of `paths` that is there, started with
/// `env` added, `opened`; none there → `missing`; LaunchServices refused → `failed` with its words. Which paths, in
/// which order, is Dart's (knights_window.dart).
enum KnightsWindow {
  static func register(messenger: FlutterBinaryMessenger) -> FlutterMethodChannel {
    let channel = FlutterMethodChannel(name: "rapp/knights", binaryMessenger: messenger)
    channel.setMethodCallHandler { call, result in
      guard call.method == "open", let args = call.arguments as? [String: Any],
            let id = args["bundleId"] as? String, let paths = args["paths"] as? [String] else {
        result(FlutterMethodNotImplemented)
        return
      }
      let running = NSRunningApplication.runningApplications(withBundleIdentifier: id).first?.bundleURL?.path
      guard let path = running ?? paths.first(where: { FileManager.default.fileExists(atPath: $0) }) else {
        result(["how": "missing"])
        return
      }
      let config = NSWorkspace.OpenConfiguration()
      config.activates = true
      config.environment = args["env"] as? [String: String] ?? [:]
      NSWorkspace.shared.openApplication(at: URL(fileURLWithPath: path), configuration: config) { _, error in
        DispatchQueue.main.async {
          if let error {
            result(["how": "failed", "why": error.localizedDescription])
          } else {
            result(running != nil ? ["how": "focused"] : ["how": "opened", "path": path])
          }
        }
      }
    }
    return channel
  }
}
