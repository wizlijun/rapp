import Flutter
import UIKit
import UserNotifications
import rapp_rime

@main
@objc class AppDelegate: FlutterAppDelegate, FlutterImplicitEngineDelegate {
  override func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    // Before launching ends, or the tap on a push that starts the app is not told (push spec §9). Asks for nothing.
    UNUserNotificationCenter.current().delegate = PushCenter.shared
    return super.application(application, didFinishLaunchingWithOptions: launchOptions)
  }

  func didInitializeImplicitFlutterEngine(_ engineBridge: FlutterImplicitEngineBridge) {
    GeneratedPluginRegistrant.register(with: engineBridge.pluginRegistry)
    if let registrar = engineBridge.pluginRegistry.registrar(forPlugin: "RappLanguage") {
      LanguagePlugin.register(messenger: registrar.messenger())
    }
    if let registrar = engineBridge.pluginRegistry.registrar(forPlugin: "IosPlugin") {
      IosPlugin.register(with: registrar)
    }
    // The same plugins (and names) as the macOS runner's MainFlutterWindow.
    if let registrar = engineBridge.pluginRegistry.registrar(forPlugin: "RappUnlock") {
      UnlockPlugin.register(with: registrar)
    }
    if let registrar = engineBridge.pluginRegistry.registrar(forPlugin: "RappSession") {
      SessionPlugin.register(with: registrar)
    }
    if let registrar = engineBridge.pluginRegistry.registrar(forPlugin: "RappSpeech") {
      SpeechPlugin.register(with: registrar)
    }
    if let registrar = engineBridge.pluginRegistry.registrar(forPlugin: "RappPos") {
      PosPlugin.register(with: registrar)
    }
    // Type-to-compose's held keys go through the built-in input method first; what it declines is typed as text.
    SessionPlugin.replayHook = { p in
      RappRimePlugin.shared?.replay(hid: p.hid, characters: p.characters, modifiers: p.modifiers) ?? false
    }
  }
}
