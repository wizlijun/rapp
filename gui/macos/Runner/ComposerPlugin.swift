import Cocoa
import FlutterMacOS

/// AppKitView lets Flutter compose its menus above the editor and move/clip it with the panel.
final class ComposerPlugin: NSObject, FlutterPlatformViewFactory {
  private let messenger: FlutterBinaryMessenger

  init(messenger: FlutterBinaryMessenger) { self.messenger = messenger }

  static func register(with registrar: FlutterPluginRegistrar) {
    registrar.register(ComposerPlugin(messenger: registrar.messenger), withId: "rapp/composer")
  }

  func createArgsCodec() -> (FlutterMessageCodec & NSObjectProtocol)? { FlutterStandardMessageCodec.sharedInstance() }

  func create(withViewIdentifier viewId: Int64, arguments args: Any?) -> NSView {
    let view = RappComposerView(frame: .zero)
    let editorId = (args as? [String: Any])?["editorId"] as? Int64 ?? viewId
    let channel = FlutterMethodChannel(name: "rapp/composer/editor-\(editorId)", binaryMessenger: messenger)
    if let style = args as? [String: Any] {
      view.configure(style)
      if style["passFiles"] as? Bool == true { view.fileDrop = AttachPlugin.drops }
    }
    // Retain the editor through the final read on detach, even after AppKitView leaves the tree.
    channel.setMethodCallHandler { call, result in
      if call.method == "dispose" {
        view.close()
        view.event = nil
        channel.setMethodCallHandler(nil)
        result(nil)
      } else if call.method == "style", let style = call.arguments as? [String: Any] {
        view.configure(style)
        result(nil)
      } else if call.method == "chips" {
        // At once: Dart sends them in line before the set/insert that brings their marks in.
        var labels: [NSNumber: String] = [:]
        for (k, v) in call.arguments as? [AnyHashable: Any] ?? [:] {
          if let k = k as? NSNumber, let v = v as? String { labels[k] = v }
        }
        view.setChips(labels)
        result(nil)
      } else if ["focus", "unfocus", "set", "insert", "replaceAll", "removeMark", "read", "take"].contains(call.method) {
        view.perform(call.method, text: call.arguments as? String, reply: result)
      } else {
        result(FlutterMethodNotImplemented)
      }
    }
    view.event = { method, args, reply in channel.invokeMethod(method, arguments: args, result: reply) }
    channel.invokeMethod("ready", arguments: nil)
    return view
  }
}
