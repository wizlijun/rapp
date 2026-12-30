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

/// 「圆桌骑士」 on the Mac (rt-mac-pack spec §4, rt-update): the steps; which copy to open, and when to ask, is Dart's
/// (knights_window.dart).
/// - `running` {bundleId}: the copies running now, [{pid, path, version}]. path is the app the program runs from now
///   (proc_pidpath follows a rename, so an old copy that an update moved aside shows where it went; "" when it is gone);
///   version is that app's CFBundleShortVersionString read from disk now (absent when unreadable).
/// - `version` {path}: the app's CFBundleShortVersionString, or nil.
/// - `open` {path, env}: always through LaunchServices (NSWorkspace.openApplication), so a copy already running there
///   gets a reopen and a minimized window comes back too. {how: opened} or {how: failed, why}.
/// - `front` {pid}: unhide and activate (a copy whose app is gone or set aside). {how: focused} or {how: failed}.
/// - `quit` {bundleId}: asks every running copy to quit, as ⌘Q does, and waits up to 5 s. {ok}.
enum KnightsWindow {
  static func register(messenger: FlutterBinaryMessenger) -> FlutterMethodChannel {
    let channel = FlutterMethodChannel(name: "rapp/knights", binaryMessenger: messenger)
    channel.setMethodCallHandler { call, result in
      let args = call.arguments as? [String: Any] ?? [:]
      switch call.method {
      case "running":
        guard let id = args["bundleId"] as? String else { return result(FlutterMethodNotImplemented) }
        result(NSRunningApplication.runningApplications(withBundleIdentifier: id).map { app -> [String: Any] in
          let path = appPath(pid: app.processIdentifier)
          var one: [String: Any] = ["pid": Int(app.processIdentifier), "path": path]
          if !path.isEmpty, let v = version(path) { one["version"] = v }
          return one
        })
      case "version":
        guard let path = args["path"] as? String else { return result(FlutterMethodNotImplemented) }
        result(version(path))
      case "open":
        guard let path = args["path"] as? String else { return result(FlutterMethodNotImplemented) }
        let config = NSWorkspace.OpenConfiguration()
        config.activates = true
        config.environment = args["env"] as? [String: String] ?? [:]
        NSWorkspace.shared.openApplication(at: URL(fileURLWithPath: path), configuration: config) { _, error in
          DispatchQueue.main.async {
            result(error.map { ["how": "failed", "why": $0.localizedDescription] } ?? ["how": "opened"])
          }
        }
      case "front":
        guard let pid = args["pid"] as? Int, let app = NSRunningApplication(processIdentifier: pid_t(pid)) else {
          return result(["how": "failed"])
        }
        app.unhide()
        result(app.activate(options: [.activateAllWindows]) ? ["how": "focused"] : ["how": "failed"])
      case "quit":
        guard let id = args["bundleId"] as? String else { return result(FlutterMethodNotImplemented) }
        let pids = NSRunningApplication.runningApplications(withBundleIdentifier: id).map { app -> pid_t in
          app.terminate()
          return app.processIdentifier
        }
        DispatchQueue.global().async {
          let gone = { pids.allSatisfy { kill($0, 0) != 0 && errno == ESRCH } }
          let deadline = Date().addingTimeInterval(5)
          while !gone() && Date() < deadline { usleep(100_000) }
          let ok = gone()
          DispatchQueue.main.async { result(["ok": ok]) }
        }
      default:
        result(FlutterMethodNotImplemented)
      }
    }
    return channel
  }

  /// The .app the process runs from now, or "".
  static func appPath(pid: pid_t) -> String {
    var buf = [CChar](repeating: 0, count: 4 * Int(MAXPATHLEN))
    guard proc_pidpath(pid, &buf, UInt32(buf.count)) > 0 else { return "" }
    let exe = String(cString: buf)
    guard let r = exe.range(of: "/Contents/MacOS/", options: .backwards) else { return "" }
    return String(exe[..<r.lowerBound])
  }

  /// Read from disk each time (Bundle caches what it read once, and an update replaces the app under the same path).
  static func version(_ app: String) -> String? {
    let info = NSDictionary(contentsOfFile: app + "/Contents/Info.plist")
    return info?["CFBundleShortVersionString"] as? String
  }
}
