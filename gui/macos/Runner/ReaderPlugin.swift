import Cocoa
import FlutterMacOS
import UniformTypeIdentifiers
import WebKit

/// The reader on macOS (SF-261228-01): the page a phone's reader is (gui/assets/pages/reader, as iOS's ReaderPane shows it),
/// in a WKWebView that Flutter places as the view `rapp/reader`. Dart gives it the document, the app's colours, the card and
/// the outline over the channel `rapp/reader` with the calls iOS takes over `rapp/ios` (readerBeside, readerUpdate, …); the
/// page tells `readerOpen` (a file of the directory), `pageUrl` (an address), `readerPicked` (an item of the menu over a
/// selection) and `readerFailed`. It loads nothing from the network ([WebOffline]), reads only the pictures of the
/// document's directory ([ReaderPictures]), leaves nothing behind, and no script message handler leads into the app.
final class ReaderPlugin: NSObject, FlutterPlatformViewFactory {
  private let channel: FlutterMethodChannel
  private var panes = [String: DeskReaderPane]()
  private var monitor: Any?
  /// When the person last clicked in a reader, or pressed Return or Space in its window (system uptime), by its id.
  private var touched = [String: TimeInterval]()

  private init(channel: FlutterMethodChannel) { self.channel = channel }

  static func register(with registrar: FlutterPluginRegistrar) {
    let channel = FlutterMethodChannel(name: "rapp/reader", binaryMessenger: registrar.messenger)
    let plugin = ReaderPlugin(channel: channel)
    channel.setMethodCallHandler { [weak plugin] call, result in
      guard let plugin else { return result(nil) }
      plugin.handle(call, result: result)
    }
    registrar.register(plugin, withId: "rapp/reader")
  }

  func createArgsCodec() -> (NSObjectProtocol & FlutterMessageCodec)? { FlutterStandardMessageCodec.sharedInstance() }

  /// `id`, `path` (the copy), `doc` and `theme` (JSON for `rapp.show`), or `compare` in place of `doc` (JSON for
  /// `rapp.compare`). One that cannot be says `readerFailed` and is an empty view.
  func create(withViewIdentifier viewId: Int64, arguments args: Any?) -> NSView {
    let args = args as? [String: Any] ?? [:]
    guard let id = args["id"] as? String else { return NSView() }
    let compare = args["compare"] as? String
    guard let doc = args["doc"] as? String ?? compare.map({ _ in "{}" }), let theme = args["theme"] as? String,
      let path = args["path"] as? String, let file = ReaderPictures.resolved(path)
    else {
      DispatchQueue.main.async { [weak self] in self?.channel.invokeMethod("readerFailed", arguments: ["id": id]) }
      return NSView()
    }
    panes.removeValue(forKey: id)?.close()
    let pane = DeskReaderPane(URL(fileURLWithPath: file), doc: doc, theme: theme, compare: compare)
    pane.told = { [weak self] method, more in
      self?.channel.invokeMethod(method, arguments: more.merging(["id": id]) { a, _ in a })
    }
    pane.tapped = { [weak self] in
      guard let at = self?.touched[id] else { return false }
      return ProcessInfo.processInfo.systemUptime - at < 1
    }
    panes[id] = pane
    watch()
    return pane.web
  }

  private func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any] ?? [:]
    let pane = (args["id"] as? String).flatMap { panes[$0] }
    switch call.method {
    case "readerAvailable":
      result(true)
    case "readerBeside":
      if let state = args["state"] as? String { pane?.beside(state) }
      result(true)
    case "readerUpdate":
      if let doc = args["doc"] as? String, let words = args["words"] as? String { pane?.update(doc, words: words) }
      result(true)
    case "readerMenu":
      let items = (args["items"] as? [[String: Any]] ?? []).compactMap { item -> (act: String, label: String)? in
        guard let act = item["act"] as? String, let label = item["label"] as? String else { return nil }
        return (act, label)
      }
      pane?.web.items = items
      result(true)
    case "readerNotes":
      if let notes = args["notes"] as? String, let words = args["words"] as? String { pane?.notes(notes, words: words) }
      result(true)
    case "readerGoTo":
      guard let pane, let key = args["key"] as? String else { return result(false) }
      pane.goTo(key) { result($0) }
    case "readerSection":
      guard let pane else { return result(nil) }
      pane.section(whole: args["whole"] as? Bool ?? false) { result($0) }
    case "readerPanel":
      pane?.panel(args["panel"] as? String)
      result(true)
    case "readerClose":
      if let id = args["id"] as? String {
        panes.removeValue(forKey: id)?.close()
        touched.removeValue(forKey: id)
      }
      if panes.isEmpty { unwatch() }
      result(true)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  // MARK: Clicked just now

  /// Notes a left button let go over a reader's web view, or Return or Space pressed in its window; the event goes on. A
  /// link is followed only right after (a page's script cannot go anywhere by itself).
  private func watch() {
    guard monitor == nil else { return }
    monitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseUp, .keyDown]) { [weak self] event in
      self?.note(event)
      return event
    }
  }

  private func unwatch() {
    if let monitor { NSEvent.removeMonitor(monitor) }
    monitor = nil
  }

  private func note(_ event: NSEvent) {
    let now = ProcessInfo.processInfo.systemUptime
    for (id, pane) in panes {
      let web = pane.web
      guard let window = web.window, event.window === window, !web.isHiddenOrHasHiddenAncestor else { continue }
      switch event.type {
      case .leftMouseUp:
        if web.bounds.contains(web.convert(event.locationInWindow, from: nil)) { touched[id] = now }
      case .keyDown:
        // Return, keypad Enter, Space, with the page's focus.
        if [36, 76, 49].contains(event.keyCode), window.firstResponder is NSView,
          (window.firstResponder as? NSView)?.isDescendant(of: web) == true
        {
          touched[id] = now
        }
      default:
        break
      }
    }
  }
}

/// Answers `rapp-app://reader/<name>` with the reader's own files (Flutter's copy of gui/assets/pages/reader), and nothing
/// else: iOS's AppPages, for the Mac.
final class ReaderPages: NSObject, WKURLSchemeHandler {
  static let scheme = "rapp-app"
  private static let host = "reader"
  static let page = URL(string: "rapp-app://reader/index.html")!

  /// Where the reader's files are: Flutter's copy in the app; a harness puts gui/assets/pages/reader in.
  static var root: URL? = bundled

  /// Flutter's copy of gui/assets/pages/reader in the app.
  static var bundled: URL? {
    Bundle.main.privateFrameworksURL?
      .appendingPathComponent("App.framework/Resources/flutter_assets/assets/pages/reader", isDirectory: true)
  }

  /// Whether [url] is the reader itself, which alone a navigation may go to (with a #fragment or not).
  static func isPage(_ url: URL) -> Bool {
    url.scheme?.lowercased() == scheme && url.host == host && url.path == "/index.html" && url.query == nil
  }

  /// The file [url] means, in [root] once links are resolved.
  static func file(_ url: URL, in root: URL) -> URL? {
    guard url.scheme?.lowercased() == scheme, url.host == host else { return nil }
    let parts = url.path.split(separator: "/").map(String.init)
    guard !parts.isEmpty, !parts.contains(where: { $0 == ".." || $0 == "." }) else { return nil }
    return ReaderPictures.inside(root.path + "/" + parts.joined(separator: "/"), root.path).map { URL(fileURLWithPath: $0) }
  }

  static func type(of file: URL) -> String {
    switch file.pathExtension.lowercased() {
    case "html": return "text/html; charset=utf-8"
    case "js": return "text/javascript; charset=utf-8"
    case "css": return "text/css; charset=utf-8"
    case "woff2": return "font/woff2"
    default: return "application/octet-stream"
    }
  }

  func webView(_ web: WKWebView, start task: WKURLSchemeTask) {
    guard let url = task.request.url else { return task.didFailWithError(URLError(.badURL)) }
    guard let root = Self.root, let file = Self.file(url, in: root), let data = try? Data(contentsOf: file) else {
      task.didReceive(HTTPURLResponse(url: url, statusCode: 404, httpVersion: "HTTP/1.1", headerFields: [:])!)
      return task.didFinish()
    }
    let headers = ["Content-Type": Self.type(of: file), "Content-Length": "\(data.count)"]
    task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: headers)!)
    task.didReceive(data)
    task.didFinish()
  }

  func webView(_ web: WKWebView, stop task: WKURLSchemeTask) {}
}

/// Answers `rapp-copy://page/<path>` with a picture at that path in the document's directory or below it, links resolved,
/// and nothing else of it (iOS's PageFiles with imagesOnly, for the Mac).
final class ReaderPictures: NSObject, WKURLSchemeHandler {
  static let scheme = "rapp-copy"
  private static let host = "page"
  static let base = "rapp-copy://page/"
  static let images: Set<String> = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"]

  private let dir: URL

  init(_ dir: URL) { self.dir = dir }

  /// [path] with its links resolved; nil when there is nothing there, or it is a folder.
  static func resolved(_ path: String) -> String? {
    guard let real = realpath(path, nil) else { return nil }
    defer { free(real) }
    let file = String(cString: real)
    var folder: ObjCBool = false
    guard FileManager.default.fileExists(atPath: file, isDirectory: &folder), !folder.boolValue else { return nil }
    return file
  }

  /// [path] resolved, when it is a file in or below [dir] (resolved too).
  static func inside(_ path: String, _ dir: String) -> String? {
    guard let real = realpath(dir, nil) else { return nil }
    defer { free(real) }
    let top = String(cString: real)
    guard let file = resolved(path), file.hasPrefix(top + "/") else { return nil }
    return file
  }

  /// The path [url] means in the directory. A % that begins no escape is one of the name's.
  static func path(_ url: URL) -> String? {
    guard url.scheme?.lowercased() == scheme, url.host == host else { return nil }
    let path = url.path(percentEncoded: true)
      .replacingOccurrences(of: "%(?![0-9A-Fa-f]{2})", with: "%25", options: .regularExpression).removingPercentEncoding
    // WebKit has resolved the .. of a link; what is left is hidden in an escape.
    return path.flatMap { $0.split(separator: "/").contains("..") ? nil : $0 }
  }

  /// The picture [url] means, when it is one in or below [dir].
  static func picture(_ url: URL, in dir: URL) -> URL? {
    guard let path = path(url), let file = inside(dir.path + path, dir.path) else { return nil }
    let ext = (file as NSString).pathExtension.lowercased()
    return images.contains(ext) ? URL(fileURLWithPath: file) : nil
  }

  func webView(_ web: WKWebView, start task: WKURLSchemeTask) {
    guard let url = task.request.url else { return task.didFailWithError(URLError(.badURL)) }
    guard let file = Self.picture(url, in: dir), let data = try? Data(contentsOf: file) else {
      task.didReceive(HTTPURLResponse(url: url, statusCode: 404, httpVersion: "HTTP/1.1", headerFields: [:])!)
      return task.didFinish()
    }
    let type = UTType(filenameExtension: file.pathExtension.lowercased())?.preferredMIMEType ?? "application/octet-stream"
    let headers = ["Content-Type": type, "Content-Length": "\(data.count)"]
    task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: headers)!)
    task.didReceive(data)
    task.didFinish()
  }

  func webView(_ web: WKWebView, stop task: WKURLSchemeTask) {}
}

/// What becomes of a navigation of the reader (built-in browser spec §4.4, as iOS's WebPreview.decide for `.reader`).
enum ReaderNav: Equatable {
  case allow, cancel
  /// An address, for the app (on a computer the system's browser).
  case web(URL)
  /// Another file of the directory, for the app to open: its path from there, as in a URL.
  case open(rel: String)

  /// [tapped]: the person clicked, or pressed Return or Space, just now.
  static func decide(_ url: URL, mainFrame: Bool, tapped: Bool) -> ReaderNav {
    guard mainFrame else { return .cancel }
    let scheme = url.scheme?.lowercased()
    if scheme == "https" || scheme == "http" { return tapped ? .web(url) : .cancel }
    switch scheme {
    case ReaderPages.scheme: return ReaderPages.isPage(url) ? .allow : .cancel
    case ReaderPictures.scheme:
      guard tapped, url.host == "page", let path = ReaderPictures.path(url), !path.isEmpty, path != "/" else { return .cancel }
      return .open(rel: String(url.path(percentEncoded: true).dropFirst()))
    default: return .cancel
    }
  }
}

/// One reader: the page, and what Dart has given it, so that a page loaded again gets it all again (iOS's ReaderPane).
final class DeskReaderPane: NSObject {
  let web: DeskReaderWeb
  /// JSON for `rapp.show`: the document as it is by now (a page that is loaded again gets this one), the app's colours.
  private var doc: String
  private let theme: String
  /// JSON `{parts, who, words}` for `rapp.compare` (live documents step 3 spec §9.2), in place of [doc].
  private let compare: String?
  private var besideState: String?
  private var given = false
  private var panelWanted: String?
  private var notesState: (notes: String, words: String)?
  private var reloaded = false
  /// Tells the app: `readerOpen` (rel), `pageUrl` (url), `readerPicked` (act, picked), `readerFailed`.
  var told: (String, [String: Any]) -> Void = { _, _ in }
  var tapped: () -> Bool = { false }

  /// [file] has its links resolved.
  init(_ file: URL, doc: String, theme: String, compare: String?) {
    self.doc = doc
    self.theme = theme
    self.compare = compare
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.setURLSchemeHandler(ReaderPictures(file.deletingLastPathComponent()), forURLScheme: ReaderPictures.scheme)
    config.setURLSchemeHandler(ReaderPages(), forURLScheme: ReaderPages.scheme)
    WebMedia.plays(config)
    web = DeskReaderWeb(frame: .zero, configuration: config)
    super.init()
    web.chosen = { [weak self] in self?.pick($0) }
    web.navigationDelegate = self
    web.uiDelegate = self
    web.allowsMagnification = true
    // Flutter's page shows through until the document is in: no white flash on a dark app; the scroll bars are the theme's.
    web.setValue(false, forKey: "drawsBackground")
    web.appearance = NSAppearance(named: Self.light(theme) ? .aqua : .darkAqua)
    WebOffline.rules { [weak self] rules in
      guard let self else { return }
      if let rules { self.web.configuration.userContentController.add(rules) }
      self.web.load(URLRequest(url: ReaderPages.page))
    }
  }

  /// Whether the app's colours [theme] (JSON) are for a light page.
  static func light(_ theme: String) -> Bool {
    let all = (try? JSONSerialization.jsonObject(with: Data(theme.utf8))) as? [String: Any]
    return all?["scheme"] as? String == "light"
  }

  func close() {
    web.stopLoading()
    web.navigationDelegate = nil
    web.uiDelegate = nil
    web.chosen = { _ in }
  }

  func beside(_ state: String) {
    besideState = state
    if given { run("rapp.beside(JSON.parse(s))", ["s": state]) }
  }

  func panel(_ name: String?) {
    if given { run("rapp.panel(p)", ["p": name ?? NSNull()]) } else { panelWanted = name }
  }

  func update(_ doc: String, words: String) {
    self.doc = doc
    guard given else { return }
    web.callAsyncJavaScript(
      "rapp.update(JSON.parse(d), JSON.parse(w))", arguments: ["d": doc, "w": words], in: nil, in: .page
    ) { [weak self] result in
      if case .failure(let error) = result, (error as? WKError)?.code == .javaScriptExceptionOccurred {
        self?.told("readerFailed", [:])
      }
    }
  }

  func notes(_ notes: String, words: String) {
    notesState = (notes, words)
    if given { giveNotes() }
  }

  private func giveNotes() {
    if let notesState { run("rapp.notes(JSON.parse(n), JSON.parse(w))", ["n": notesState.notes, "w": notesState.words]) }
  }

  func goTo(_ key: String, _ done: @escaping (Bool) -> Void) {
    guard given else { return done(false) }
    web.callAsyncJavaScript("return rapp.goTo(k)", arguments: ["k": key], in: nil, in: .page) { result in
      if case .success(let there) = result { done(there as? Bool ?? false) } else { done(false) }
    }
  }

  func section(whole: Bool, _ done: @escaping (String?) -> Void) {
    guard given else { return done(nil) }
    web.callAsyncJavaScript("return JSON.stringify(rapp.section(w))", arguments: ["w": whole], in: nil, in: .page) { result in
      if case .success(let json) = result { done(Self.section(json)) } else { done(nil) }
    }
  }

  /// [json], what the page says of a section, when it is that: an object of what the app reads.
  static func section(_ json: Any?) -> String? {
    guard let text = json as? String,
      let all = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any],
      ["heading", "old", "before", "after"].allSatisfy({ all[$0] is String })
    else { return nil }
    return text
  }

  private func pick(_ act: String) {
    guard given else { return }
    web.callAsyncJavaScript("return JSON.stringify(rapp.picked())", arguments: [:], in: nil, in: .page) { [weak self] result in
      var picked: String?
      if case .success(let json) = result { picked = Self.picked(json) }
      self?.told("readerPicked", ["act": act, "picked": picked ?? "null"])
    }
  }

  /// [json], what the page says is selected, when it is that: an object of what the app reads, no more than 48 KB.
  static func picked(_ json: Any?) -> String? {
    guard let text = json as? String, text.utf8.count <= 48 * 1024,
      let all = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any],
      let para = all["para"] as? [String: Any],
      ["quote", "heading", "before", "after"].allSatisfy({ all[$0] is String }),
      ["old", "before", "after"].allSatisfy({ para[$0] is String })
    else { return nil }
    return text
  }

  private func give() {
    guard !given else { return }
    given = true
    let base = ReaderPictures.base
    if let compare {
      run("const c = JSON.parse(x); rapp.compare(c.parts, c.who, c.words, JSON.parse(t), b)", ["x": compare, "b": base, "t": theme])
    } else {
      run("rapp.show(JSON.parse(d), b, JSON.parse(t))", ["d": doc, "b": base, "t": theme])
    }
    if let besideState { run("rapp.beside(JSON.parse(s))", ["s": besideState]) }
    giveNotes()
    if let panelWanted { run("rapp.panel(p)", ["p": panelWanted]) }
    panelWanted = nil
  }

  private func run(_ body: String, _ arguments: [String: Any]) {
    web.callAsyncJavaScript(body, arguments: arguments, in: nil, in: .page) { _ in }
  }
}

extension DeskReaderPane: WKNavigationDelegate, WKUIDelegate {
  func webView(
    _ web: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    guard let url = action.request.url else { return decisionHandler(.cancel) }
    switch ReaderNav.decide(url, mainFrame: action.targetFrame?.isMainFrame ?? true, tapped: tapped()) {
    case .allow: decisionHandler(action.targetFrame == nil ? .cancel : .allow)
    case .cancel: decisionHandler(.cancel)
    case .web(let url):
      told("pageUrl", ["url": url.absoluteString])
      decisionHandler(.cancel)
    case .open(let rel):
      told("readerOpen", ["rel": rel])
      decisionHandler(.cancel)
    }
  }

  func webView(_ web: WKWebView, didCommit navigation: WKNavigation!) { given = false }

  /// The reader's script has run by now (it is deferred): the document goes in.
  func webView(_ web: WKWebView, didFinish navigation: WKNavigation!) { give() }

  /// A new window is never made.
  func webView(
    _ web: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
    windowFeatures: WKWindowFeatures
  ) -> WKWebView? {
    if let url = action.request.url, case .web(let to) = ReaderNav.decide(url, mainFrame: true, tapped: tapped()) {
      told("pageUrl", ["url": to.absoluteString])
    }
    return nil
  }

  /// The microphone and the camera are the app's, not the page's.
  func webView(
    _ web: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo,
    type: WKMediaCaptureType, decisionHandler: @escaping (WKPermissionDecision) -> Void
  ) {
    decisionHandler(.deny)
  }

  /// The page's process ended: loaded again once; when it ends again the app shows the document its own way.
  func webViewWebContentProcessDidTerminate(_ web: WKWebView) {
    given = false
    if reloaded { told("readerFailed", [:]) } else { web.reload() }
    reloaded = true
  }
}

/// The reader's web view: the menu of a right click has what the app put there too (记一笔, 高亮, 改这段), and a click on it
/// goes to the app, not to the page.
final class DeskReaderWeb: WKWebView {
  var items = [(act: String, label: String)]()
  var chosen: (String) -> Void = { _ in }

  override func willOpenMenu(_ menu: NSMenu, with event: NSEvent) {
    super.willOpenMenu(menu, with: event)
    // What WebKit adds that the reader has no use for: it is the app's own page, not one to reload or look into.
    for item in menu.items where ["WKMenuItemIdentifierReload", "WKMenuItemIdentifierInspectElement"].contains(item.identifier?.rawValue ?? "") {
      menu.removeItem(item)
    }
    guard !items.isEmpty else { return }
    menu.addItem(.separator())
    for item in items {
      let entry = NSMenuItem(title: item.label, action: #selector(choose(_:)), keyEquivalent: "")
      entry.target = self
      entry.representedObject = item.act
      entry.identifier = NSUserInterfaceItemIdentifier("rapp.\(item.act)")
      menu.addItem(entry)
    }
  }

  @objc private func choose(_ sender: NSMenuItem) {
    if let act = sender.representedObject as? String { chosen(act) }
  }
}
