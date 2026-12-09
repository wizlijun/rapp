import Cocoa
import FlutterMacOS
import RappCore
import RappSession

/// Attachments to a text terminal's writing panel (session-resources spec §15): the clipboard, the open panel, and the
/// files dragged over the main window. Dart knows where the terminals are and copies the files.
///
/// Channel `rapp/attach`. Dart calls `clipboard` (a SessionCopy map, an image with the text beside it as `text`, or nil
/// for nothing that can be pasted) and `pick` (paths, none when it was cancelled). Native sends `drag` {x, y} and
/// `drop` {x, y, paths} in Flutter's logical coordinates, both answered with whether a terminal takes the files there,
/// and `drag_end`.
final class AttachPlugin {
  private static var shared: AttachPlugin?

  /// Who takes the files dragged onto a terminal's editor, a view of its own in front of Flutter's.
  static var drops: NSDraggingDestination? { shared?.dropView }

  private let dropView: FileDropView
  private var panel: NSOpenPanel?

  /// `view`: the Flutter view controller's.
  static func register(with registrar: FlutterPluginRegistrar, view: NSView) {
    let channel = FlutterMethodChannel(name: "rapp/attach", binaryMessenger: registrar.messenger)
    let plugin = AttachPlugin(channel: channel)
    plugin.dropView.frame = view.bounds
    plugin.dropView.autoresizingMask = [.width, .height]
    // Behind: a drag that a view in front takes (text into the editor) never comes here.
    view.addSubview(plugin.dropView, positioned: .below, relativeTo: nil)
    shared = plugin
  }

  private init(channel: FlutterMethodChannel) {
    func at(_ p: NSPoint) -> [String: Any] { ["x": Double(p.x), "y": Double(p.y)] }
    dropView = FileDropView(
      drag: { p, answer in channel.invokeMethod("drag", arguments: at(p)) { answer($0 as? Bool == true) } },
      ended: { channel.invokeMethod("drag_end", arguments: nil) },
      dropped: { p, paths in channel.invokeMethod("drop", arguments: at(p).merging(["paths": paths]) { $1 }) })
    channel.setMethodCallHandler { [weak self] call, result in
      switch call.method {
      case "clipboard": self?.clipboard(result)
      case "pick": self?.pick(result)
      default: result(FlutterMethodNotImplemented)
      }
    }
  }

  private func clipboard(_ result: @escaping FlutterResult) {
    let board = LocalPasteboard()
    let text = board.string
    switch pasteDecision(types: board.types, text: text) {
    case .files:
      result(["kind": "files", "files": board.fileURLs().map(\.path)])
    case .image:
      // The board itself is still read on main; what is not PNG yet is converted here.
      DispatchQueue.global(qos: .userInitiated).async {
        var copy: [String: Any] = ["kind": "image"]
        if let image = board.imagePNG() { copy["bytes"] = FlutterStandardTypedData(bytes: Data(image.png)) }
        copy["text"] = text
        DispatchQueue.main.async { result(copy) }
      }
    case let .inlineText(text), let .textChunk(text):
      result(["kind": "text", "text": text])
    case .data, .nothing:
      result(nil)
    }
  }

  private func pick(_ result: @escaping FlutterResult) {
    if let panel {
      panel.makeKeyAndOrderFront(nil)
      result([String]())
      return
    }
    let panel = NSOpenPanel()
    self.panel = panel
    panel.canChooseFiles = true
    panel.canChooseDirectories = false
    panel.allowsMultipleSelection = true
    panel.begin { [weak self] response in
      self?.panel = nil
      result(response == .OK ? panel.urls.map(\.path) : [])
    }
  }
}
