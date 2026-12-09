import Flutter
import UIKit
import UniformTypeIdentifiers
import WebKit

/// A page over the whole screen, of one of two kinds (built-in browser spec §4.1). A copy page is a web page got from another
/// device: not trusted, its scripts run, but the web view reads no file at all; [PageFiles] gives it those of the page's own
/// directory. The reader is the app's own page ([AppPages]) showing a document of such a directory, which the app hands it
/// with a script; it reads only the pictures of that directory and nothing from the network. Either leaves nothing behind,
/// and no script message handler leads into the app: the reader asks for something only by a link the person taps (§4.4).
final class WebPreview: UINavigationController {
  enum Kind { case copy, reader }

  /// What becomes of a navigation.
  enum Decision: Equatable {
    case allow, cancel
    /// To the system's browser.
    case browser(URL)
    /// Another file of the directory, for the app to open: its path from there, as in a URL.
    case open(rel: String)
    /// A `rapp-do:` action.
    case act(String)
  }

  let kind: Kind
  private let file: URL
  private let dir: URL
  let web: WKWebView
  private let taps = Taps()
  var openInBrowser: (URL) -> Void = { UIApplication.shared.open($0) }
  private let note: String?
  private var reloaded = false

  /// The reader's: the document (JSON for `rapp.show`), the latest state of its card and outline, whether the page has them.
  private let doc: String?
  private var besideState: String?
  private var given = false
  /// Tells the app of the reader: `readerOpen` (rel), `readerAsk`, `readerClosed`.
  var told: (String, [String: Any]) -> Void = { _, _ in }
  private var closed = false

  /// [page] over all that is over [root]. [done]: whether it is up; UIKit can refuse, and then does not say so.
  static func show(_ page: WebPreview, over root: UIViewController, done: @escaping (Bool) -> Void) {
    var top = root, waiting = true
    while let next = top.presentedViewController, !next.isBeingDismissed { top = next }
    func end(_ up: Bool) {
      if waiting { done(up) }
      waiting = false
    }
    top.present(page, animated: true) { end(true) }
    // UIKit may first wait for another one to go.
    DispatchQueue.main.asyncAfter(deadline: .now() + 2) { if page.presentingViewController == nil { end(false) } }
  }

  /// [file] has its links resolved (`IosPlugin.fetched`). [note] stands under the bar. A reader has [doc] to show.
  init(_ file: URL, note: String? = nil, kind: Kind = .copy, doc: String? = nil, pages: AppPages? = nil) {
    self.file = file
    self.note = note
    self.kind = kind
    self.doc = doc
    dir = file.deletingLastPathComponent()
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.setURLSchemeHandler(PageFiles(dir, imagesOnly: kind == .reader), forURLScheme: PageFiles.scheme)
    if kind == .reader { config.setURLSchemeHandler(pages ?? AppPages(), forURLScheme: AppPages.scheme) }
    web = WKWebView(frame: .zero, configuration: config)
    super.init(nibName: nil, bundle: nil)
    modalPresentationStyle = .overFullScreen  // see FilePreview
    modalPresentationCapturesStatusBarAppearance = true
    web.navigationDelegate = self
    web.uiDelegate = self
    web.allowsBackForwardNavigationGestures = kind == .copy
    web.addGestureRecognizer(taps)
    viewControllers = [page()]
    switch kind {
    case .copy: web.load(URLRequest(url: PageFiles.url(of: file.lastPathComponent)))
    case .reader:
      // Nothing from the network, whatever the page says: blocked before WebKit asks anybody.
      Self.offline { [weak self] rules in
        guard let self else { return }
        if let rules { self.web.configuration.userContentController.add(rules) }
        self.web.load(URLRequest(url: AppPages.page))
      }
    }
  }

  deinit {
    if !closed, kind == .reader { told("readerClosed", [:]) }
  }

  private static var offlineRules: WKContentRuleList?

  /// The rule that blocks every load from the network, made once.
  static func offline(_ done: @escaping (WKContentRuleList?) -> Void) {
    if let rules = offlineRules { return done(rules) }
    let json = #"[{"trigger":{"url-filter":"^(https?|wss?|ftp):"},"action":{"type":"block"}}]"#
    WKContentRuleListStore.default().compileContentRuleList(forIdentifier: "rapp-reader-offline", encodedContentRuleList: json) {
      rules, _ in
      offlineRules = rules
      done(rules)
    }
  }

  // MARK: - The reader

  /// The card and the outline of the document, as JSON for `rapp.beside`.
  func beside(_ state: String) {
    besideState = state
    if given { run("rapp.beside(JSON.parse(s))", ["s": state]) }
  }

  /// A line for the person, from the app.
  func tell(_ text: String) {
    if given { run("rapp.tell(t)", ["t": text]) }
  }

  private func give() {
    guard kind == .reader, let doc, !given else { return }
    given = true
    run("rapp.show(JSON.parse(d), b)", ["d": doc, "b": PageFiles.url(of: "").absoluteString])
    if let besideState { run("rapp.beside(JSON.parse(s))", ["s": besideState]) }
  }

  private func run(_ body: String, _ arguments: [String: Any]) {
    web.callAsyncJavaScript(body, arguments: arguments, in: nil, in: .page) { _ in }
  }

  override func viewDidDisappear(_ animated: Bool) {
    super.viewDidDisappear(animated)
    if kind == .reader, !closed, isBeingDismissed || presentingViewController == nil {
      closed = true
      told("readerClosed", [:])
    }
  }

  required init?(coder: NSCoder) { fatalError("not in a storyboard") }

  private func page() -> UIViewController {
    let page = UIViewController()
    page.title = file.lastPathComponent
    page.navigationItem.leftBarButtonItem = UIBarButtonItem(
      title: "完成", primaryAction: UIAction(title: "完成") { [weak self] _ in self?.dismiss(animated: true) })
    page.navigationItem.rightBarButtonItem = UIBarButtonItem(
      title: "分享", primaryAction: UIAction(title: "分享") { [weak self] in self?.share(from: $0.sender) })
    page.view.backgroundColor = .systemBackground
    var top = page.view.safeAreaLayoutGuide.topAnchor
    if let note {
      let label = UILabel()
      label.text = note
      label.numberOfLines = 0
      label.font = .preferredFont(forTextStyle: .footnote)
      label.textColor = .secondaryLabel
      label.translatesAutoresizingMaskIntoConstraints = false
      page.view.addSubview(label)
      NSLayoutConstraint.activate([
        label.topAnchor.constraint(equalTo: top),
        label.leadingAnchor.constraint(equalTo: page.view.layoutMarginsGuide.leadingAnchor),
        label.trailingAnchor.constraint(equalTo: page.view.layoutMarginsGuide.trailingAnchor),
      ])
      top = label.bottomAnchor
    }
    page.view.addSubview(web)
    web.translatesAutoresizingMaskIntoConstraints = false
    NSLayoutConstraint.activate([
      // Not under the bar, whose letters would be lost on a page of their own colour.
      web.topAnchor.constraint(equalTo: top, constant: note == nil ? 0 : 8),
      web.bottomAnchor.constraint(equalTo: page.view.bottomAnchor),
      web.leadingAnchor.constraint(equalTo: page.view.leadingAnchor),
      web.trailingAnchor.constraint(equalTo: page.view.trailingAnchor),
    ])
    return page
  }

  private func share(from button: Any?) {
    let sheet = UIActivityViewController(activityItems: [file], applicationActivities: nil)
    sheet.popoverPresentationController?.sourceItem = button as? UIBarButtonItem
    present(sheet, animated: true)
  }

  /// Whether a page in the directory [dir] may load [url]: a file in or below it, links resolved, or what comes from the network
  /// or from the page itself. Never by `file:`.
  static func allowed(_ url: URL, in dir: URL) -> Bool {
    switch url.scheme?.lowercased() {
    case PageFiles.scheme: return PageFiles.file(url, in: dir) != nil
    case "https", "http", "data", "blob": return true
    default: return false
    }
  }

  /// What becomes of a navigation of a page of [kind] in the directory [dir] to [url]; [tapped]: the person tapped just now.
  static func decide(_ url: URL, kind: Kind, mainFrame: Bool, tapped: Bool, dir: URL) -> Decision {
    let scheme = url.scheme?.lowercased()
    let web = scheme == "https" || scheme == "http"
    switch kind {
    case .copy:
      // about: is a frame whose text is in the page (srcdoc).
      if !mainFrame { return allowed(url, in: dir) || scheme == "about" ? .allow : .cancel }
      // Not when a script goes there by itself, which can look like a link to WebKit.
      if web { return tapped ? .browser(url) : .cancel }
      return allowed(url, in: dir) ? .allow : .cancel
    case .reader:
      guard mainFrame else { return .cancel }
      if web { return tapped ? .browser(url) : .cancel }
      switch scheme {
      case AppPages.scheme: return AppPages.isPage(url) ? .allow : .cancel
      case PageFiles.scheme:
        guard tapped, url.host == "page", let path = PageFiles.path(url), !path.isEmpty, path != "/" else { return .cancel }
        return .open(rel: String(url.path(percentEncoded: true).dropFirst()))
      case "rapp-do": return tapped && url.absoluteString == "rapp-do:ask-card" ? .act("ask-card") : .cancel
      default: return .cancel
      }
    }
  }

  // MARK: - Hardware keys

  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    web.becomeFirstResponder()
  }

  /// Keys the page has no use for go past the controller below, and so past the remote session. They are not swallowed as in
  /// FilePreview: a key gets into a form of the page only when it has gone all the way up.
  override var next: UIResponder? { viewIfLoaded?.window }
}

extension WebPreview: WKNavigationDelegate, WKUIDelegate {
  // Asked for pages and frames only. What a page uses (pictures, scripts) is up to [PageFiles]; WebKit itself refuses it `file:`.
  func webView(
    _ web: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    guard let url = action.request.url else { return decisionHandler(.cancel) }
    let mainFrame = action.targetFrame?.isMainFrame ?? true
    // VoiceOver taps without a touch.
    let tapped = taps.justNow || UIAccessibility.isVoiceOverRunning
    switch Self.decide(url, kind: kind, mainFrame: mainFrame, tapped: tapped, dir: dir) {
    case .cancel: decisionHandler(.cancel)
    case .browser(let url):
      openInBrowser(url)
      decisionHandler(.cancel)
    case .open(let rel):
      told("readerOpen", ["rel": rel])
      decisionHandler(.cancel)
    case .act(let name):
      if name == "ask-card" { told("readerAsk", [:]) }
      decisionHandler(.cancel)
    case .allow:
      let window = action.targetFrame == nil  // a new one: here
      if window { web.load(action.request) }
      decisionHandler(window ? .cancel : .allow)
    }
  }

  func webView(_ web: WKWebView, didCommit navigation: WKNavigation!) { given = false }

  /// The reader's script has run by now (it is deferred): the document goes in.
  func webView(_ web: WKWebView, didFinish navigation: WKNavigation!) { give() }

  /// The microphone and the camera are the app's, not the page's.
  func webView(
    _ web: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo,
    type: WKMediaCaptureType, decisionHandler: @escaping (WKPermissionDecision) -> Void
  ) {
    decisionHandler(.deny)
  }

  /// The page's process ended, for its memory maybe: without this the page stays white. One that ends again is closed.
  func webViewWebContentProcessDidTerminate(_ web: WKWebView) {
    if reloaded { presentingViewController?.dismiss(animated: true) } else { web.reload() }
    reloaded = true
  }
}

/// Knows when the person last tapped, and takes no touch from anybody.
private final class Taps: UIGestureRecognizer {
  private var last: TimeInterval?

  var justNow: Bool { last.map { ProcessInfo.processInfo.systemUptime - $0 < 1 } ?? false }

  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
    last = ProcessInfo.processInfo.systemUptime
    state = .failed
  }

  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { state = .failed }

  /// Scrolling is no tap.
  override func canBePrevented(by other: UIGestureRecognizer) -> Bool { other is UIPanGestureRecognizer }
  override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
}

/// Answers `rapp-copy://page/<path>` with the file at that path in the page's directory.
final class PageFiles: NSObject, WKURLSchemeHandler {
  static let scheme = "rapp-copy"
  private static let host = "page"
  private static let chunk = 1 << 20

  private let dir: URL
  /// The reader's: it shows pictures, and nothing else of the directory runs or loads in it.
  private let imagesOnly: Bool
  private let disk = DispatchQueue(label: "rapp.page", qos: .userInitiated)
  static let images: Set<String> = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"]

  /// The requests not yet answered to the end. On the main thread only, as every word to WebKit: one for a request that it has
  /// stopped is an exception. Who works for a request holds on to it, or another could get its identifier.
  private var open = Set<ObjectIdentifier>()

  init(_ dir: URL, imagesOnly: Bool = false) {
    self.dir = dir
    self.imagesOnly = imagesOnly
  }

  static func url(of name: String) -> URL {
    var url = URLComponents()
    url.scheme = scheme
    url.host = host
    url.path = "/" + name
    return url.url!
  }

  /// The path [url] means in the directory. A % that begins no escape is one of the name's.
  static func path(_ url: URL) -> String? {
    guard url.scheme?.lowercased() == scheme, url.host == host else { return nil }
    let path = url.path(percentEncoded: true)
      .replacingOccurrences(of: "%(?![0-9A-Fa-f]{2})", with: "%25", options: .regularExpression).removingPercentEncoding
    // WebKit has resolved the .. of a link; what is left is hidden in an escape.
    return path.flatMap { $0.split(separator: "/").contains("..") ? nil : $0 }
  }

  /// The file [url] means, links resolved, when it is in or below [dir].
  static func file(_ url: URL, in dir: URL) -> URL? { path(url).flatMap { IosPlugin.fetched(dir.path + $0, in: dir) } }

  /// The bytes that a Range [header] asks of [size]; empty: there are none such. Nil: it asks for no one range, all are sent.
  static func range(_ header: String?, of size: Int) -> Range<Int>? {
    guard let parts = header?.wholeMatch(of: /bytes=(\d*)-(\d*)/) else { return nil }
    switch (Int(parts.1), Int(parts.2)) {
    case (let from?, let to?): return to < from ? nil : min(from, size)..<min(to, size - 1) + 1
    case (let from?, nil): return min(from, size)..<size
    case (nil, let last?): return max(0, size - last)..<size
    case (nil, nil): return nil
    }
  }

  /// The type of [file]. WebKit takes text for Latin when nobody says what it is in: UTF-8 is said when it is that, and when a
  /// web page does not say otherwise itself, which this would overrule.
  static func type(of file: URL) -> String {
    let ext = file.pathExtension.lowercased()
    let type = ext == "wasm" ? "application/wasm" : UTType(filenameExtension: ext)?.preferredMIMEType ?? "application/octet-stream"
    let text = type.hasPrefix("text/") || ["application/json", "application/javascript", "image/svg+xml"].contains(type)
    guard text, let data = try? Data(contentsOf: file), String(data: data, encoding: .utf8) != nil else { return type }
    if type == "text/html" {
      let charset = /<meta[^>]*?charset\s*=\s*["']?\s*([^\s"'\/>;]+)/.ignoresCase()
      let said = String(decoding: data.prefix(1024), as: UTF8.self).firstMatch(of: charset)?.1.lowercased()
      if let said, said != "utf-8", said != "utf8" { return type }
    }
    return type + "; charset=utf-8"
  }

  private struct Answer {
    var status: Int
    var headers = [String: String]()
    var body: FileHandle?
    var left = 0
  }

  private func answer(_ request: URLRequest, _ url: URL) -> Answer {
    guard WebPreview.allowed(url, in: dir), let file = Self.file(url, in: dir),
      !imagesOnly || Self.images.contains(file.pathExtension.lowercased())
    else {
      let missing = Self.path(url).map { !FileManager.default.fileExists(atPath: dir.path + $0) } ?? false
      return Answer(status: missing && !imagesOnly ? 404 : 403)
    }
    guard let body = try? FileHandle(forReadingFrom: file), let end = try? body.seekToEnd() else { return Answer(status: 404) }
    let size = Int(end), part = Self.range(request.value(forHTTPHeaderField: "Range"), of: size)
    if let part, part.isEmpty { return Answer(status: 416, headers: ["Content-Range": "bytes */\(size)"]) }
    let bytes = part ?? 0..<size
    guard (try? body.seek(toOffset: UInt64(bytes.lowerBound))) != nil else { return Answer(status: 404) }
    var headers = [
      "Content-Type": Self.type(of: file),
      "Content-Length": "\(bytes.count)",
      "Accept-Ranges": "bytes",
    ]
    if part != nil { headers["Content-Range"] = "bytes \(bytes.lowerBound)-\(bytes.upperBound - 1)/\(size)" }
    return Answer(status: part == nil ? 200 : 206, headers: headers, body: body, left: bytes.count)
  }

  func webView(_ web: WKWebView, start task: WKURLSchemeTask) {
    let request = task.request
    guard let url = request.url else { return task.didFailWithError(URLError(.badURL)) }
    open.insert(ObjectIdentifier(task))
    disk.async {
      let answer = self.answer(request, url)
      let response = HTTPURLResponse(url: url, statusCode: answer.status, httpVersion: "HTTP/1.1", headerFields: answer.headers)!
      DispatchQueue.main.async {
        guard self.open.contains(ObjectIdentifier(task)) else { return }
        task.didReceive(response)
        self.send(answer.body, answer.left, to: task)
      }
    }
  }

  /// The next [left] bytes of [body], a chunk at a time: the next is read when WebKit has the last.
  private func send(_ body: FileHandle?, _ left: Int, to task: WKURLSchemeTask) {
    let id = ObjectIdentifier(task)
    guard open.contains(id) else { return }
    guard let body, left > 0 else {
      open.remove(id)
      return task.didFinish()
    }
    disk.async {
      let data = (try? body.read(upToCount: min(left, Self.chunk))) ?? Data()
      DispatchQueue.main.async {
        guard self.open.contains(id) else { return }
        guard !data.isEmpty else {  // cut short since it was measured
          self.open.remove(id)
          return task.didFailWithError(URLError(.networkConnectionLost))
        }
        task.didReceive(data)
        self.send(body, left - data.count, to: task)
      }
    }
  }

  func webView(_ web: WKWebView, stop task: WKURLSchemeTask) { open.remove(ObjectIdentifier(task)) }
}

/// Answers `rapp-app://reader/<name>` with the reader's own files (gui/assets/pages/reader), and nothing else.
final class AppPages: NSObject, WKURLSchemeHandler {
  static let scheme = "rapp-app"
  private static let host = "reader"
  static let page = URL(string: "\(scheme)://\(host)/index.html")!

  /// Where the reader's files are; null: the app has none, and every request fails.
  private let root: URL?

  init(root: URL? = AppPages.bundled) { self.root = root }

  /// Flutter's copy of gui/assets/pages/reader in the app.
  static var bundled: URL? {
    let key = FlutterDartProject.lookupKey(forAsset: "assets/pages/reader/index.html")
    return Bundle.main.url(forResource: key, withExtension: nil)?.deletingLastPathComponent()
  }

  /// Whether [url] is the reader itself, which alone a navigation may go to (with a #fragment or not).
  static func isPage(_ url: URL) -> Bool { url.host == host && url.path == "/index.html" && url.query == nil }

  /// The file [url] means, in [root] and no deeper than its folders go.
  static func file(_ url: URL, in root: URL) -> URL? {
    guard url.scheme?.lowercased() == scheme, url.host == host else { return nil }
    let parts = url.path.split(separator: "/").map(String.init)
    guard !parts.isEmpty, !parts.contains(where: { $0 == ".." || $0 == "." }) else { return nil }
    return IosPlugin.fetched(root.path + "/" + parts.joined(separator: "/"), in: root)
  }

  func webView(_ web: WKWebView, start task: WKURLSchemeTask) {
    guard let url = task.request.url else { return task.didFailWithError(URLError(.badURL)) }
    guard let root, let file = Self.file(url, in: root), let data = try? Data(contentsOf: file) else {
      task.didReceive(HTTPURLResponse(url: url, statusCode: 404, httpVersion: "HTTP/1.1", headerFields: [:])!)
      return task.didFinish()
    }
    let headers = ["Content-Type": PageFiles.type(of: file), "Content-Length": "\(data.count)"]
    task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: headers)!)
    task.didReceive(data)
    task.didFinish()
  }

  func webView(_ web: WKWebView, stop task: WKURLSchemeTask) {}
}
