import Cocoa
import FlutterMacOS

class MainFlutterWindow: NSWindow {
  /// The system's text size, read once by Dart at start.
  private var systemChannel: FlutterMethodChannel?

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
    if !SingleInstance.isConnectionManager {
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
    }

    super.awakeFromNib()
  }
}
