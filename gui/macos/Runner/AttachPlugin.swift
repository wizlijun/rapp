import Cocoa
import FlutterMacOS
import RappCore
import RappSession

/// Attachments to a text terminal's writing panel (session-resources spec §15): the clipboard, the open panel, and the
/// files dragged over the main window. Dart knows where the terminals are and copies the files.
///
/// Channel `rapp/attach`. Dart calls `clipboard` (a SessionCopy map, or nil for nothing that can be pasted) and `pick`
/// (paths, none when it was cancelled). Native sends `drag` {x, y} and `drop` {x, y, paths} in Flutter's logical
/// coordinates, both answered with whether a terminal takes the files there, and `drag_end`.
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
    dropView = FileDropView(channel: channel)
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
    switch pasteDecision(types: board.types, text: board.string) {
    case .files:
      result(["kind": "files", "files": board.fileURLs().map(\.path)])
    case .image:
      // The board itself is still read on main; what is not PNG yet is converted here.
      DispatchQueue.global(qos: .userInitiated).async {
        let copy = board.imagePNG().map { image -> [String: Any] in
          ["kind": "image", "bytes": FlutterStandardTypedData(bytes: Data(image.png))]
        }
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

/// Takes the files dragged over the window. Only file URLs: a promise of a file (Photos, Mail) is no file yet.
final class FileDropView: NSView {
  private let channel: FlutterMethodChannel

  /// Whether a terminal takes the files where they were last. Dart's answer comes after AppKit wants one; it asks again
  /// all the while they are held.
  private var takes = false
  private var inside = false

  init(channel: FlutterMethodChannel) {
    self.channel = channel
    super.init(frame: .zero)
    registerForDraggedTypes([.fileURL])
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError("not from a nib") }

  override var isFlipped: Bool { true }

  /// Never the mouse's. AppKit does not ask this for a drag.
  override func hitTest(_ point: NSPoint) -> NSView? { nil }

  private func place(_ sender: NSDraggingInfo) -> [String: Any] {
    let at = convert(sender.draggingLocation, from: nil)
    return ["x": Double(at.x), "y": Double(at.y)]
  }

  override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
    takes = false
    return draggingUpdated(sender)
  }

  override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
    inside = true
    channel.invokeMethod("drag", arguments: place(sender)) { [weak self] answer in
      guard let self, self.inside else { return }
      self.takes = answer as? Bool == true
    }
    return takes ? .copy : []
  }

  override func draggingExited(_ sender: NSDraggingInfo?) { end() }

  private func end() {
    inside = false
    takes = false
    channel.invokeMethod("drag_end", arguments: nil)
  }

  override func prepareForDragOperation(_ sender: NSDraggingInfo) -> Bool { true }

  override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
    let paths = LocalPasteboard(board: sender.draggingPasteboard).fileURLs().map(\.path)
    end()
    guard !paths.isEmpty else { return false }
    channel.invokeMethod("drop", arguments: place(sender).merging(["paths": paths]) { $1 })
    return true
  }
}
