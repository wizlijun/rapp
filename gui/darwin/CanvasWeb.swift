import Foundation
import WebKit

// The canvas page's shell that the iOS and macOS Runners share (project canvas spec §10, plan C C4): where its navigations
// may go ([CanvasDecide]), its own files ([CanvasPages]), the web view that shows it ([CanvasWeb]) and how often it comes
// back after its process ended ([CanvasRebuild]); with them the rule that keeps the app's own pages off the network
// ([WebOffline]), which iOS's reader takes too. Only Foundation and WebKit: each Runner adds its own view and channel
// around it.

/// What becomes of a navigation of the canvas page.
enum CanvasNav: Equatable {
  case allow, cancel
  /// An action the person asked for (`rapp-do:open`, `rapp-do:place`), for the app.
  case act(URL)
}

/// The canvas page's table (spec §10, plan B's contract): the page itself; `open` and `place` right after a tap or a drag;
/// nothing else, not even the web (the page has no link out, B1).
enum CanvasDecide {
  /// `open` or `place` when [url] is `rapp-do:open…` or `rapp-do:place…` (up to the `?`); nil for anything else.
  static func action(_ url: URL) -> String? {
    guard url.scheme?.lowercased() == "rapp-do" else { return nil }
    let rest = url.absoluteString.dropFirst("rapp-do:".count)
    let name = String(rest.prefix { $0 != "?" })
    return name == "open" || name == "place" ? name : nil
  }

  /// [tapped]: the person tapped, clicked or dragged just now.
  static func decide(_ url: URL, mainFrame: Bool, tapped: Bool) -> CanvasNav {
    guard mainFrame else { return .cancel }
    if CanvasPages.isPage(url) { return .allow }
    if action(url) != nil && tapped { return .act(url) }
    return .cancel
  }
}

/// Answers `rapp-app://canvas/<name>` with the canvas page's own files (gui/assets/pages/canvas), and nothing else.
final class CanvasPages: NSObject, WKURLSchemeHandler {
  static let scheme = "rapp-app"
  private static let host = "canvas"
  static let page = URL(string: "rapp-app://canvas/index.html")!

  /// Where the page's files are; nil: the app has none, and every request fails.
  private let root: URL?

  init(root: URL?) { self.root = root }

  /// Whether [url] is the page itself, which alone a navigation may go to (with a #fragment or not).
  static func isPage(_ url: URL) -> Bool {
    url.scheme?.lowercased() == scheme && url.host == host && url.path == "/index.html" && url.query == nil
  }

  /// The file [url] means, in [root] once links are resolved.
  static func file(_ url: URL, in root: URL) -> URL? {
    guard url.scheme?.lowercased() == scheme, url.host == host else { return nil }
    let parts = url.path.split(separator: "/").map(String.init)
    guard !parts.isEmpty, !parts.contains(where: { $0 == ".." || $0 == "." }) else { return nil }
    let base = root.resolvingSymlinksInPath().path
    let file = root.appendingPathComponent(parts.joined(separator: "/")).resolvingSymlinksInPath()
    var folder: ObjCBool = false
    guard file.path.hasPrefix(base + "/"), FileManager.default.fileExists(atPath: file.path, isDirectory: &folder),
      !folder.boolValue
    else { return nil }
    return file
  }

  /// The type of [file], by its extension.
  static func type(of file: URL) -> String {
    switch file.pathExtension.lowercased() {
    case "html": return "text/html; charset=utf-8"
    case "js": return "text/javascript; charset=utf-8"
    case "css": return "text/css; charset=utf-8"
    default: return "application/octet-stream"
    }
  }

  func webView(_ web: WKWebView, start task: WKURLSchemeTask) {
    guard let url = task.request.url else { return task.didFailWithError(URLError(.badURL)) }
    guard let root, let file = Self.file(url, in: root), let data = try? Data(contentsOf: file) else {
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

/// The rule that blocks every load from the network, whatever the page says: blocked before WebKit asks anybody. Made
/// once and kept; every page of the app that must not reach the network takes this one list.
enum WebOffline {
  static let identifier = "rapp-offline"
  private static var made: WKContentRuleList?

  /// [done] gets the list (nil: it could not be made); on the main thread, as WebKit answers.
  static func rules(_ done: @escaping (WKContentRuleList?) -> Void) {
    if let made { return done(made) }
    // One rule per scheme: WebKit's rule regexes take no `|` (a list with one compiles to nothing and blocks nothing).
    let json = ["^https?:", "^wss?:", "^ftp:"]
      .map { #"{"trigger":{"url-filter":"\#($0)"},"action":{"type":"block"}}"# }
      .joined(separator: ",")
    WKContentRuleListStore.default().compileContentRuleList(forIdentifier: identifier, encodedContentRuleList: "[\(json)]") {
      rules, error in
      if rules == nil { NSLog("rapp: the offline rule list did not compile: %@", String(describing: error)) }
      made = made ?? rules
      done(made)
    }
  }
}

/// Whether a canvas page whose process ended is loaded again (the same budget as Android's `RebuildBudget`): once per
/// crash, and once more only after the page had stayed up [settle] seconds since it last loaded. A page that keeps
/// dying is not loaded over and over.
struct CanvasRebuild {
  private let now: () -> TimeInterval
  private let settle: TimeInterval
  /// When the page last loaded; nil: not since it was last loaded again.
  private var loadedAt: TimeInterval?
  private var spent = false

  init(now: @escaping () -> TimeInterval = { ProcessInfo.processInfo.systemUptime }, settle: TimeInterval = 30) {
    self.now = now
    self.settle = settle
  }

  mutating func loaded() { loadedAt = now() }

  /// Its process ended: true, load it again; false, it is the end.
  mutating func crashed() -> Bool {
    if spent, loadedAt.map({ now() - $0 < settle }) ?? true { return false }
    spent = true
    loadedAt = nil
    return true
  }
}

/// The web view of one canvas page (plan B's contract): the app's own page, which the app draws with `window.rapp`. It
/// loads nothing from the network, leaves nothing behind, and no script message handler leads into the app: the page
/// asks for `open` and `place` by navigating, and only right after a tap or a drag is that heard.
final class CanvasWeb: NSObject, WKNavigationDelegate {
  let id: String
  let web: WKWebView
  private let tapped: () -> Bool
  private let tell: ([String: Any]) -> Void
  /// The page has loaded and has `window.rapp`: until then what Dart says is dropped (it sets the whole scene on `ready`).
  private var loaded = false
  private var rebuild = CanvasRebuild()

  /// [tapped]: whether the person tapped, clicked or dragged just now. [tell]: `ready`, `do` (url), `failed`, as
  /// `{"what": …}`.
  init(id: String, root: URL?, tapped: @escaping () -> Bool, tell: @escaping ([String: Any]) -> Void) {
    self.id = id
    self.tapped = tapped
    self.tell = tell
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.setURLSchemeHandler(CanvasPages(root: root), forURLScheme: CanvasPages.scheme)
    web = WKWebView(frame: .zero, configuration: config)
    super.init()
    web.navigationDelegate = self
    // The app's ground shows through until the page is in: no white flash on a dark app.
    #if os(iOS)
      web.isOpaque = false
      web.backgroundColor = .clear
      web.scrollView.backgroundColor = .clear
    #elseif os(macOS)
      web.setValue(false, forKey: "drawsBackground")
    #endif
    WebOffline.rules { [weak self] rules in
      guard let self else { return }
      if let rules { self.web.configuration.userContentController.add(rules) }
      self.web.load(URLRequest(url: CanvasPages.page))
    }
  }

  /// What Dart asks of the page (`rapp/canvas`): `set` (scene, opts), `patch` (patch), `theme` (theme), all JSON
  /// strings; `fit`; `select` (node, none for no card). Dropped before the page has loaded.
  func call(_ method: String, _ args: [String: Any]) {
    guard loaded else { return }
    switch method {
    case "set":
      guard let scene = args["scene"] as? String else { return }
      if let opts = args["opts"] as? String {
        run("rapp.set(JSON.parse(s), JSON.parse(o))", ["s": scene, "o": opts])
      } else {
        run("rapp.set(JSON.parse(s))", ["s": scene])
      }
    case "patch":
      if let patch = args["patch"] as? String { run("rapp.patch(JSON.parse(p))", ["p": patch]) }
    case "theme":
      if let theme = args["theme"] as? String { run("rapp.theme(JSON.parse(t))", ["t": theme]) }
    case "fit": run("rapp.fit()", [:])
    case "select": run("rapp.select(n)", ["n": args["node"] as? String ?? NSNull()])
    default: break
    }
  }

  private func run(_ body: String, _ arguments: [String: Any]) {
    web.callAsyncJavaScript(body, arguments: arguments, in: nil, in: .page) { _ in }
  }

  func webView(
    _ web: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    guard let url = action.request.url else { return decisionHandler(.cancel) }
    switch CanvasDecide.decide(url, mainFrame: action.targetFrame?.isMainFrame ?? true, tapped: tapped()) {
    // A new window is never made.
    case .allow: decisionHandler(action.targetFrame == nil ? .cancel : .allow)
    case .cancel: decisionHandler(.cancel)
    case .act(let url):
      tell(["what": "do", "url": url.absoluteString])
      decisionHandler(.cancel)
    }
  }

  func webView(_ web: WKWebView, didCommit navigation: WKNavigation!) { loaded = false }

  /// The page's script has run by now (it is deferred): Dart sets the whole scene.
  func webView(_ web: WKWebView, didFinish navigation: WKNavigation!) {
    loaded = true
    rebuild.loaded()
    tell(["what": "ready"])
  }

  /// The page's process ended, for its memory maybe: loaded again while [rebuild] allows; else Dart is told.
  func webViewWebContentProcessDidTerminate(_ web: WKWebView) {
    loaded = false
    if rebuild.crashed() { web.reload() } else { tell(["what": "failed"]) }
  }
}
