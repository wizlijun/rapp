import Flutter
import UIKit

/// The canvas page on iOS (project canvas spec §10, plan C C5): the view `rapp/canvas` and the channel `rapp/canvas`. Each
/// view holds one [CanvasWeb], known by the id Dart gave it; what it says goes to Dart as `event {id, what, url?}`. The
/// canvas has no window of its own here: `detach`, `attach`, `raise`, `showMain` are not implemented.
final class CanvasPlugin: NSObject, FlutterPlatformViewFactory {
  private let channel: FlutterMethodChannel
  /// The canvas pages that are up, by id, until Dart closes them, each with what knows when the person last touched it.
  private var webs = [String: (canvas: CanvasWeb, taps: Taps)]()

  private init(channel: FlutterMethodChannel) { self.channel = channel }

  static func register(with registrar: FlutterPluginRegistrar) {
    let channel = FlutterMethodChannel(name: "rapp/canvas", binaryMessenger: registrar.messenger())
    let plugin = CanvasPlugin(channel: channel)
    channel.setMethodCallHandler { [weak plugin] call, result in
      guard let plugin else { return result(nil) }
      plugin.handle(call, result: result)
    }
    registrar.register(plugin, withId: "rapp/canvas")
  }

  /// Flutter's copy of gui/assets/pages/canvas in the app.
  static var bundled: URL? {
    let key = FlutterDartProject.lookupKey(forAsset: "assets/pages/canvas/index.html")
    return Bundle.main.url(forResource: key, withExtension: nil)?.deletingLastPathComponent()
  }

  func createArgsCodec() -> FlutterMessageCodec & NSObjectProtocol { FlutterStandardMessageCodec.sharedInstance() }

  /// `id`: the pane's. A view made again for the same id takes the same page, which is not loaded again.
  func create(withFrame frame: CGRect, viewIdentifier viewId: Int64, arguments args: Any?) -> FlutterPlatformView {
    let id = (args as? [String: Any])?["id"] as? String ?? ""
    if let up = webs[id] { return CanvasView(up.canvas.web, up.taps) }
    let taps = Taps()
    let tell: ([String: Any]) -> Void = { [weak self] more in
      self?.channel.invokeMethod("event", arguments: more.merging(["id": id]) { a, _ in a })
    }
    let canvas = CanvasWeb(
      id: id, root: Self.bundled,
      // VoiceOver taps without a touch.
      tapped: { taps.justNow || UIAccessibility.isVoiceOverRunning },
      // Only a real finger on the page, and never under VoiceOver: its double-tap-and-hold is no press of the page's
      // seat, and a tap (open) does everything a hold does there (round-table spec §19 #10).
      holding: { taps.holding && !UIAccessibility.isVoiceOverRunning },
      tookHold: { taps.tookHold() },
      tell: tell)
    // The end of a press a hold was taken from (the web view fills the view the recognizer is on: the same points).
    taps.ended = { at, cancelled in
      if cancelled { return tell(["what": "up", "cancel": true]) }
      var up: [String: Any] = ["what": "up"]
      if let at {
        up["x"] = Double(at.x)
        up["y"] = Double(at.y)
      }
      tell(up)
    }
    if !id.isEmpty { webs[id] = (canvas, taps) }
    return CanvasView(canvas.web, taps)
  }

  private func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any] ?? [:]
    let id = args["id"] as? String ?? ""
    switch call.method {
    case "set", "patch", "theme", "fit", "select":
      webs[id]?.canvas.call(call.method, args)
      result(nil)
    case "close":
      if let web = webs.removeValue(forKey: id)?.canvas.web {
        web.stopLoading()
        web.removeFromSuperview()
      }
      result(nil)
    default:
      result(FlutterMethodNotImplemented)
    }
  }
}

/// The view Flutter places: the canvas's web view inside, and the [Taps] that knows when the person last touched it.
final class CanvasView: NSObject, FlutterPlatformView {
  private let box = UIView()

  /// Takes [web] and [taps] from a view made before for the same page, if any.
  init(_ web: UIView, _ taps: Taps) {
    super.init()
    web.removeFromSuperview()
    web.frame = box.bounds
    web.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    box.addSubview(web)
    box.addGestureRecognizer(taps)
  }

  func view() -> UIView { box }
}
