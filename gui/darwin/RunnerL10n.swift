import Foundation
#if os(macOS)
import FlutterMacOS
#else
import Flutter
#endif
import RappCore

/// The words the macOS and iOS runners draw or hand over themselves (i18n spec §2.2): `Localizable.xcstrings` next
/// to this file, in the app's language, not the system's. RappCore's and RappSession's words follow the same
/// `L10n.language`.
enum RunnerWords {
  /// [key]'s words in `L10n.language`; English when the language's table is missing, the key when the word is.
  static func text(_ key: String) -> String {
    let main = Bundle.main
    let wanted = L10n.language == .zh ? "zh-Hans" : L10n.language.rawValue
    for name in [wanted, "en"] {
      if let path = main.path(forResource: name, ofType: "lproj"), let bundle = Bundle(path: path) {
        return bundle.localizedString(forKey: key, value: key, table: "Localizable")
      }
    }
    return main.localizedString(forKey: key, value: key, table: "Localizable")
  }
}

/// `rapp/language`: Dart says which language the app shows (`setLanguage`, "en" / "zh" / "ja"; anything else or
/// nothing is the system's). Until it does, the system's first preferred language decides, as on the Dart side.
enum LanguagePlugin {
  static func register(messenger: FlutterBinaryMessenger) {
    L10n.language = L10n.language(ofSystem: Locale.preferredLanguages)
    let channel = FlutterMethodChannel(name: "rapp/language", binaryMessenger: messenger)
    channel.setMethodCallHandler { call, result in
      guard call.method == "setLanguage" else { return result(FlutterMethodNotImplemented) }
      L10n.language = L10n.language(code: call.arguments as? String)
        ?? L10n.language(ofSystem: Locale.preferredLanguages)
      result(nil)
    }
  }
}
