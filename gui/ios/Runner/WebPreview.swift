import Flutter
import UIKit
import UniformTypeIdentifiers
import WebKit

/// The pages of the built-in browser (spec §16): each a view inside Flutter, which stacks them under its own bar. [CopyPane]
/// is a web page got from another device, [ReaderPane] the app's reader of a document, [WebPane] a page of the web. Here is
/// the table of where each may go ([decide], spec §4.4).
enum WebPreview {
  enum Kind { case copy, reader, web, canvas }

  /// What becomes of a navigation.
  enum Decision: Equatable {
    case allow, cancel
    /// To the app, which puts a web page on top for it.
    case web(URL)
    /// Another file of the directory, for the app to open: its path from there, as in a URL.
    case open(rel: String)
    /// An action of the canvas page (`rapp-do:open`, `rapp-do:place`), for the app.
    case act(URL)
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

  /// What becomes of a navigation of a page of [kind] in the directory [dir] (none for the web) to [url]; [tapped]: the person
  /// tapped just now; [holding]: a press is going on that a canvas `hold` may come from (only the canvas reads it).
  static func decide(_ url: URL, kind: Kind, mainFrame: Bool, tapped: Bool, holding: Bool = false, dir: URL) -> Decision {
    let scheme = url.scheme?.lowercased()
    let web = scheme == "https" || scheme == "http"
    switch kind {
    case .copy:
      // about: is a frame whose text is in the page (srcdoc).
      if !mainFrame { return allowed(url, in: dir) || scheme == "about" ? .allow : .cancel }
      // Not when a script goes there by itself, which can look like a link to WebKit.
      if web { return tapped ? .web(url) : .cancel }
      return allowed(url, in: dir) ? .allow : .cancel
    case .reader:
      guard mainFrame else { return .cancel }
      if web { return tapped ? .web(url) : .cancel }
      switch scheme {
      case AppPages.scheme: return AppPages.isPage(url) ? .allow : .cancel
      case PageFiles.scheme:
        guard tapped, url.host == "page", let path = PageFiles.path(url), !path.isEmpty, path != "/" else { return .cancel }
        return .open(rel: String(url.path(percentEncoded: true).dropFirst()))
      // rapp-do: among them: the page asks the app for nothing; the bar over it is the app's (reader-toolbar spec §4.3).
      default: return .cancel
      }
    case .web:
      // On the web anywhere, a script's way or not; a frame may also have its text from the page. Nothing of the device's
      // (file:), of the app's or of another app.
      if web { return .allow }
      return !mainFrame && ["about", "data", "blob"].contains(scheme ?? "") ? .allow : .cancel
    case .canvas:
      // The canvas's own table (gui/darwin/CanvasWeb.swift), which the Mac shares.
      switch CanvasDecide.decide(url, mainFrame: mainFrame, tapped: tapped, holding: holding) {
      case .allow: return .allow
      case .cancel: return .cancel
      case .act(let url): return .act(url)
      }
    }
  }
}

/// What a copy page and a web page share: they tell the app where they are (`webState`), and a page whose process ended is
/// loaded again, once; when it ends again the app is told `pageFailed`, and opens it its own way.
final class PageState {
  private let tell: (String, [String: Any]) -> Void
  private var watches = [NSKeyValueObservation]()
  private var last: [String: AnyHashable]?
  private var reloaded = false

  init(_ web: WKWebView, tell: @escaping (String, [String: Any]) -> Void) {
    self.tell = tell
    watches = [
      web.observe(\.url) { [weak self] web, _ in self?.changed(web) },
      web.observe(\.canGoBack) { [weak self] web, _ in self?.changed(web) },
      web.observe(\.canGoForward) { [weak self] web, _ in self?.changed(web) },
    ]
  }

  /// Said once for what changes together.
  private func changed(_ web: WKWebView) {
    // A load that failed takes the address away: the last one stays, and with none yet nothing is said.
    guard let url = web.url?.absoluteString ?? last?["url"] else { return }
    let state: [String: AnyHashable] = ["url": url, "canBack": web.canGoBack, "canForward": web.canGoForward]
    guard state != last else { return }
    last = state
    tell("webState", state)
  }

  func ended(_ web: WKWebView) {
    if reloaded { tell("pageFailed", [:]) } else { web.reload() }
    reloaded = true
  }
}

/// A copy page (built-in browser spec §4.1): a web page got from another device, not trusted, its scripts run, but the web
/// view reads no file at all; [PageFiles] gives it those of the page's own directory. It leaves nothing behind, and no script
/// message handler leads into the app. A tapped address goes to the app (`pageUrl`), which puts a web page on top.
final class CopyPane: NSObject, FlutterPlatformView {
  let web: WKWebView
  private let dir: URL
  private let taps = Taps()
  private var state: PageState!
  /// Tells the app: `pageUrl` (url), `webState` (url, canBack, canForward), `pageFailed`.
  var told: (String, [String: Any]) -> Void = { _, _ in }
  /// Whether the person tapped just now. VoiceOver taps without a touch.
  var tapped: () -> Bool

  /// [file] has its links resolved (`IosPlugin.fetched`).
  init(_ file: URL) {
    dir = file.deletingLastPathComponent()
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.setURLSchemeHandler(PageFiles(dir), forURLScheme: PageFiles.scheme)
    WebMedia.plays(config)
    web = WKWebView(frame: .zero, configuration: config)
    tapped = { [taps] in taps.justNow || UIAccessibility.isVoiceOverRunning }
    super.init()
    state = PageState(web) { [weak self] in self?.told($0, $1) }
    web.navigationDelegate = self
    web.uiDelegate = self
    web.allowsBackForwardNavigationGestures = true
    web.addGestureRecognizer(taps)
    web.load(URLRequest(url: PageFiles.url(of: file.lastPathComponent)))
  }

  func view() -> UIView { web }

  func back() { web.goBack() }
}

extension CopyPane: WKNavigationDelegate, WKUIDelegate {
  // Asked for pages and frames only. What a page uses (pictures, scripts) is up to [PageFiles]; WebKit itself refuses it `file:`.
  func webView(
    _ web: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    guard let url = action.request.url else { return decisionHandler(.cancel) }
    let mainFrame = action.targetFrame?.isMainFrame ?? true
    switch WebPreview.decide(url, kind: .copy, mainFrame: mainFrame, tapped: tapped(), dir: dir) {
    case .cancel, .open, .act: decisionHandler(.cancel)
    case .web(let url):
      told("pageUrl", ["url": url.absoluteString])
      decisionHandler(.cancel)
    case .allow:
      let window = action.targetFrame == nil  // a new one: here
      if window { web.load(action.request) }
      decisionHandler(window ? .cancel : .allow)
    }
  }

  /// The microphone and the camera are the app's, not the page's.
  func webView(
    _ web: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo,
    type: WKMediaCaptureType, decisionHandler: @escaping (WKPermissionDecision) -> Void
  ) {
    decisionHandler(.deny)
  }

  func webViewWebContentProcessDidTerminate(_ web: WKWebView) { state.ended(web) }
}

/// A page of the web (built-in browser spec §16): links go on in it, and it keeps its logins, in the default store, which no
/// page of a file sees. No file, no other app, no download; the microphone, the camera and where the person is (the app asks
/// for no location) are refused. Its alerts, confirms and prompts are asked of the person ([WebDialogs]).
final class WebPane: NSObject, FlutterPlatformView {
  let web: WKWebView
  private var state: PageState!
  /// The page's dialogs.
  let dialogs = WebDialogs()
  /// Tells the app: `webState` (url, canBack, canForward), `webTell` (text), `pageFailed`.
  var told: (String, [String: Any]) -> Void = { _, _ in }

  /// [url]: http or https.
  init(_ url: URL) {
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .default()
    WebMedia.plays(config)
    web = WKWebView(frame: .zero, configuration: config)
    super.init()
    state = PageState(web) { [weak self] in self?.told($0, $1) }
    web.navigationDelegate = self
    web.uiDelegate = self
    web.allowsBackForwardNavigationGestures = true
    web.load(URLRequest(url: url))
  }

  /// A dialog still up when Flutter lets the page go is answered as if cancelled, and taken away.
  deinit { dialogs.close() }

  func view() -> UIView { web }

  func back() { web.goBack() }

  func forward() { web.goForward() }

  /// Whether a response is to be saved rather than shown: the web view cannot show it, or the site says so.
  static func isDownload(canShow: Bool, disposition: String?) -> Bool {
    !canShow || disposition?.trimmingCharacters(in: .whitespaces).lowercased().hasPrefix("attachment") == true
  }

  /// Whether [error] is that of a certificate: the server's is bad, one of the device's was refused, or no safe connection.
  static func badCertificate(_ error: Error) -> Bool {
    let error = error as NSError
    let codes = [
      NSURLErrorServerCertificateHasBadDate, NSURLErrorServerCertificateUntrusted, NSURLErrorServerCertificateHasUnknownRoot,
      NSURLErrorServerCertificateNotYetValid, NSURLErrorClientCertificateRejected, NSURLErrorSecureConnectionFailed,
    ]
    return error.domain == NSURLErrorDomain && codes.contains(error.code)
  }

  /// What the person is told when a page could not be opened for [error]; nil: nothing. A page without encryption is let through
  /// (Info.plist: NSAllowsArbitraryLoadsInWebContent); should the system refuse one all the same, the person hears of it. Any
  /// other failure (offline, no such site, refused) is said too; not a load that was stopped (cancelled, or a download this
  /// page refused, which says so itself).
  static func words(for error: Error) -> String? {
    if badCertificate(error) { return RunnerWords.text("web.badCertificate") }
    let error = error as NSError
    if error.domain == NSURLErrorDomain && error.code == NSURLErrorAppTransportSecurityRequiresSecureConnection {
      return RunnerWords.text("web.notEncrypted")
    }
    if error.domain == NSURLErrorDomain && error.code == NSURLErrorCancelled { return nil }
    // WebKitErrorFrameLoadInterruptedByPolicyChange (102), WebKitErrorPlugInWillHandleLoad (204).
    if error.domain == "WebKitErrorDomain" && [102, 204].contains(error.code) { return nil }
    return RunnerWords.text("web.cantOpen")
  }

  private func tell(_ text: String) { told("webTell", ["text": text]) }
}

extension WebPane: WKNavigationDelegate, WKUIDelegate {
  func webView(
    _ web: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    guard let url = action.request.url else { return decisionHandler(.cancel) }
    let mainFrame = action.targetFrame?.isMainFrame ?? true
    // No directory: none is read on the web.
    guard WebPreview.decide(url, kind: .web, mainFrame: mainFrame, tapped: false, dir: URL(fileURLWithPath: "/")) == .allow else {
      return decisionHandler(.cancel)
    }
    let window = action.targetFrame == nil  // a new one: here
    if window { web.load(action.request) }
    decisionHandler(window ? .cancel : .allow)
  }

  func webView(
    _ web: WKWebView, decidePolicyFor response: WKNavigationResponse,
    decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void
  ) {
    let disposition = (response.response as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Disposition")
    guard Self.isDownload(canShow: response.canShowMIMEType, disposition: disposition) else { return decisionHandler(.allow) }
    decisionHandler(.cancel)
    // Said for the page itself; a frame's is only left out.
    if response.isForMainFrame { tell(RunnerWords.text("web.noDownload")) }
  }

  /// The system judges the certificate; a bad one is not opened.
  func webView(
    _ web: WKWebView, didReceive challenge: URLAuthenticationChallenge,
    completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void
  ) {
    completionHandler(.performDefaultHandling, nil)
  }

  func webView(_ web: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
    if let words = Self.words(for: error) { tell(words) }
  }

  /// The page itself failed after it had begun to come in (the connection dropped): said the same way.
  func webView(_ web: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
    if let words = Self.words(for: error) { tell(words) }
  }

  /// A new window is never made: what would open in one opens here (in the policy above).
  func webView(
    _ web: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
    windowFeatures: WKWindowFeatures
  ) -> WKWebView? {
    nil
  }

  /// A new page asks afresh, however often the last one did.
  func webView(_ web: WKWebView, didCommit navigation: WKNavigation!) { dialogs.newPage() }

  func webView(
    _ web: WKWebView, runJavaScriptAlertPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo,
    completionHandler: @escaping () -> Void
  ) {
    dialogs.ask(.alert, message, host: WebDialogs.host(frame.securityOrigin), in: web) { _ in completionHandler() }
  }

  func webView(
    _ web: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo,
    completionHandler: @escaping (Bool) -> Void
  ) {
    dialogs.ask(.confirm, message, host: WebDialogs.host(frame.securityOrigin), in: web) { completionHandler($0.ok) }
  }

  func webView(
    _ web: WKWebView, runJavaScriptTextInputPanelWithPrompt prompt: String, defaultText: String?,
    initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping (String?) -> Void
  ) {
    dialogs.ask(.prompt(defaultText), prompt, host: WebDialogs.host(frame.securityOrigin), in: web) {
      completionHandler($0.ok ? $0.text ?? "" : nil)
    }
  }

  /// The microphone and the camera are the app's, not the page's.
  func webView(
    _ web: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo,
    type: WKMediaCaptureType, decisionHandler: @escaping (WKPermissionDecision) -> Void
  ) {
    decisionHandler(.deny)
  }

  func webViewWebContentProcessDidTerminate(_ web: WKWebView) { state.ended(web) }
}

/// A web page's alert, confirm and prompt, asked of the person over it (the owner's JetKVM asks to confirm a restart), titled
/// with the host of the page that asks, in the app's language. A page that is not on screen, or one that asks again right
/// after each answer, gets WebKit's own answer at once (nothing, no, none): it could otherwise ask for ever. Each question
/// is answered once and only once, which WebKit insists on. On the main thread only.
final class WebDialogs {
  enum Ask: Equatable {
    case alert, confirm
    /// With what is in its field to begin with.
    case prompt(String?)
  }

  /// [ok]: 好 rather than 取消, or nothing chosen; [text]: what is in a prompt's field.
  typealias Answer = (ok: Bool, text: String?)

  /// Puts the dialog over [web]; false when it cannot (no window). Tests put their own.
  var show: (UIAlertController, WKWebView) -> Bool = WebDialogs.present
  /// The time now, in seconds. Tests put their own.
  var now: () -> TimeInterval = { ProcessInfo.processInfo.systemUptime }
  /// The dialog up and who hears its answer.
  private var open: (controller: UIAlertController, field: UITextField?, done: (Answer) -> Void)?
  private var gate = DialogGate()

  /// The dialog up now, if any.
  var shown: UIAlertController? { open?.controller }

  /// [ask] with the page's [message], from the page at [host] (nil: none to say) in [web]; [done] hears the answer once.
  func ask(_ ask: Ask, _ message: String, host: String?, in web: WKWebView, _ done: @escaping (Answer) -> Void) {
    var answered = false
    let once: (Answer) -> Void = { answer in
      guard !answered else { return }
      answered = true
      done(answer)
    }
    // One at a time: a second, from another frame say, is not stacked on the first.
    guard open == nil, web.window != nil, gate.mayAsk(at: now()) else { return once((false, nil)) }
    let controller = UIAlertController(title: host, message: message, preferredStyle: .alert)
    var field: UITextField?
    if case .prompt(let text) = ask {
      controller.addTextField { $0.text = text }
      field = controller.textFields?.first
    }
    if ask != .alert {
      controller.addAction(
        UIAlertAction(title: RunnerWords.text("web.dialogCancel"), style: .cancel) { [weak self] _ in self?.answer(false) })
    }
    let ok = UIAlertAction(title: RunnerWords.text("web.dialogOK"), style: .default) { [weak self] _ in self?.answer(true) }
    controller.addAction(ok)
    controller.preferredAction = ok
    open = (controller, field, once)
    guard show(controller, web) else {
      open = nil
      return once((false, nil))
    }
  }

  /// Answers the dialog up now, if any: [ok], with what is in its field; taken away when it is still there.
  func answer(_ ok: Bool) {
    guard let open else { return }
    self.open = nil
    gate.answered(at: now())
    if open.controller.presentingViewController != nil, !open.controller.isBeingDismissed {
      open.controller.dismiss(animated: true)
    }
    open.done((ok, ok ? open.field?.text ?? "" : nil))
  }

  /// The page goes: a dialog up is answered as if cancelled.
  func close() { answer(false) }

  /// Another page is in the view now: it may ask as any page may.
  func newPage() { gate = DialogGate() }

  /// What a dialog is titled for a page of [origin]: its host, with its port when it says one (localhost:28007).
  static func host(_ origin: WKSecurityOrigin) -> String? { host(origin.host, port: origin.port) }

  static func host(_ host: String, port: Int) -> String? {
    guard !host.isEmpty else { return nil }
    let name = host.contains(":") && !host.hasPrefix("[") ? "[\(host)]" : host  // IPv6
    return port > 0 ? "\(name):\(port)" : name
  }

  /// Over whatever is on top in [web]'s window.
  static func present(_ controller: UIAlertController, over web: WKWebView) -> Bool {
    guard var top = web.window?.rootViewController else { return false }
    while let next = top.presentedViewController, !next.isBeingDismissed { top = next }
    // UIKit refuses one over a controller that is not on screen, and says nothing: the page would wait for ever.
    guard top.viewIfLoaded?.window != nil else { return false }
    top.present(controller, animated: true)
    return true
  }
}

/// When a page has asked too often: once [limit] dialogs in a row each come within [quick] seconds of the last answer, the
/// page's dialogs are answered at once from then on, until another page comes. One that comes later breaks the row.
struct DialogGate {
  static let quick: TimeInterval = 1
  static let limit = 4
  private var last: TimeInterval?
  private var inARow = 0
  private var quiet = false

  mutating func mayAsk(at now: TimeInterval) -> Bool {
    guard !quiet else { return false }
    inARow = last.map { now - $0 < Self.quick } == true ? inARow + 1 : 0
    if inARow >= Self.limit { quiet = true }
    return !quiet
  }

  mutating func answered(at now: TimeInterval) { last = now }
}

/// Knows when the person last tapped, and takes no touch from anybody. For the canvas it also knows the press going on
/// ([press], round-table spec §13): once a `hold` is taken from it, [ended] hears how that press ended.
final class Taps: UIGestureRecognizer {
  private var last: TimeInterval?
  /// The press going on, for `hold`.
  private(set) var press = CanvasPress()
  /// The end of a press a hold was taken from: where it was let go (in this recognizer's view, points; nil when not
  /// known), or [cancelled] when the system took the touch away (or a scroll or a second finger did).
  var ended: ((_ at: CGPoint?, _ cancelled: Bool) -> Void)?

  var justNow: Bool { last.map { ProcessInfo.processInfo.systemUptime - $0 < 1 } ?? false }

  /// A press is going on that a `hold` may come from.
  var holding: Bool { press.holding(ProcessInfo.processInfo.systemUptime) }

  /// The canvas acted on a `hold`: the end of this press is told.
  func tookHold() { press.tookHold() }

  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
    if !press.pressed {
      press.down(ProcessInfo.processInfo.systemUptime)
    } else if press.cancel() {
      // A second finger: a pinch, not a hold.
      ended?(nil, true)
    }
  }

  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
    last = ProcessInfo.processInfo.systemUptime
    if press.up() { ended?(touches.first.map { $0.location(in: view) }, false) }
    state = .failed
  }

  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
    if press.cancel() { ended?(nil, true) }
    state = .failed
  }

  /// After a scroll took the touch (this one failed and heard no more of it), at the latest when the touch ends: a hold
  /// still open was cancelled, as far as the canvas knows.
  override func reset() {
    super.reset()
    if press.cancel() { ended?(nil, true) }
  }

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

/// The reader as a view inside Flutter (reader-toolbar spec §4.3; built-in browser spec §5.1): the app's own page
/// ([AppPages]) showing a document of a copy's directory, which the app hands it with a script, in the app's colours. It
/// reads only the pictures of that directory and nothing from the network, leaves nothing behind, and no script message
/// handler leads into the app: the page draws no button, the bar over it is Flutter's; a tapped link is all it can say: a file
/// of the directory (`readerOpen`) or an address, for a web page on top (`pageUrl`).
final class ReaderPane: NSObject, FlutterPlatformView {
  let web: ReaderWeb
  private let dir: URL
  /// JSON for `rapp.show`: the document as it is by now (a page that is loaded again gets this one), the app's colours.
  private var doc: String
  private let theme: String
  /// JSON `{parts, who, words}` for `rapp.compare`: the page shows two versions in one instead of [doc] (live documents step 3
  /// spec §9.2).
  private let compare: String?
  private let taps = Taps()
  /// The latest state of its card and outline, and whether the page has the document.
  private var besideState: String?
  private var given = false
  /// A panel asked for before the page had its document: opened once it has.
  private var panelWanted: String?
  /// The notes on the document and the words for them, JSON for `rapp.notes`: a page that is loaded again gets them too.
  private var notesState: (notes: String, words: String)?
  private var reloaded = false
  /// Tells the app: `readerOpen` (rel), `pageUrl` (url), `readerPicked` (act, picked), `readerFailed`.
  var told: (String, [String: Any]) -> Void = { _, _ in }
  /// Whether the person tapped just now. VoiceOver taps without a touch.
  var tapped: () -> Bool

  /// [file] has its links resolved (`IosPlugin.fetched`).
  init(_ file: URL, doc: String, theme: String, compare: String? = nil, pages: AppPages? = nil) {
    dir = file.deletingLastPathComponent()
    self.doc = doc
    self.theme = theme
    self.compare = compare
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.setURLSchemeHandler(PageFiles(dir, imagesOnly: true), forURLScheme: PageFiles.scheme)
    config.setURLSchemeHandler(pages ?? AppPages(), forURLScheme: AppPages.scheme)
    WebMedia.plays(config)
    web = ReaderWeb(frame: .zero, configuration: config)
    tapped = { [taps] in taps.justNow || UIAccessibility.isVoiceOverRunning }
    super.init()
    web.chosen = { [weak self] in self?.pick($0) }
    web.navigationDelegate = self
    web.uiDelegate = self
    // Flutter's page shows through until the document is in: no white flash on a dark app.
    web.isOpaque = false
    web.backgroundColor = .clear
    web.scrollView.backgroundColor = .clear
    web.addGestureRecognizer(taps)
    // Nothing from the network, whatever the page says: blocked before WebKit asks anybody.
    WebOffline.rules { [weak self] rules in
      guard let self else { return }
      if let rules { self.web.configuration.userContentController.add(rules) }
      self.web.load(URLRequest(url: AppPages.page))
    }
  }

  func view() -> UIView { web }

  /// The card and the outline of the document, as JSON for `rapp.beside`.
  func beside(_ state: String) {
    besideState = state
    if given { run("rapp.beside(JSON.parse(s))", ["s": state]) }
  }

  /// Opens the page's panel [name] (outline, card), or closes it when it is open; nil closes either.
  func panel(_ name: String?) {
    if given { run("rapp.panel(p)", ["p": name ?? NSNull()]) } else { panelWanted = name }
  }

  /// The document is [doc] now, JSON as for `rapp.show`: the page changes in place (live documents spec §6.2). [words]: JSON
  /// for the line about changes out of sight. A page that cannot says `readerFailed`; one that is not up yet, or whose
  /// process has ended, gets the document when it is.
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

  /// What the menu over a selection has besides the system's own (live documents step 2 spec §12.1); none: it is as it was.
  func menu(_ items: [(act: String, label: String)]) { web.items = items }

  /// The notes on the document and the words for them, as JSON for `rapp.notes`.
  func notes(_ notes: String, words: String) {
    notesState = (notes, words)
    if given { giveNotes() }
  }

  private func giveNotes() {
    if let notesState { run("rapp.notes(JSON.parse(n), JSON.parse(w))", ["n": notesState.notes, "w": notesState.words]) }
  }

  /// Goes to the note [key]; [done] gets whether it is on the page.
  func goTo(_ key: String, _ done: @escaping (Bool) -> Void) {
    guard given else { return done(false) }
    web.callAsyncJavaScript("return rapp.goTo(k)", arguments: ["k": key], in: nil, in: .page) { result in
      if case .success(let there) = result { done(there as? Bool ?? false) } else { done(false) }
    }
  }

  /// The section to edit, as the page says it (live documents step 3 spec §6.1; `rapp.section`); [whole]: the whole document.
  /// [done] gets its JSON, or nil when there is none, the page is not up or cannot say.
  func section(whole: Bool, _ done: @escaping (String?) -> Void) {
    guard given else { return done(nil) }
    web.callAsyncJavaScript(
      "return JSON.stringify(rapp.section(w))", arguments: ["w": whole], in: nil, in: .page
    ) { result in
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

  /// The person tapped [act] in the menu: only now is the page asked what is selected. It cannot say so by itself.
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
    let base = PageFiles.url(of: "").absoluteString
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

extension ReaderPane: WKNavigationDelegate, WKUIDelegate {
  func webView(
    _ web: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    guard let url = action.request.url else { return decisionHandler(.cancel) }
    let mainFrame = action.targetFrame?.isMainFrame ?? true
    switch WebPreview.decide(url, kind: .reader, mainFrame: mainFrame, tapped: tapped(), dir: dir) {
    case .allow: decisionHandler(action.targetFrame == nil ? .cancel : .allow)
    case .cancel, .act: decisionHandler(.cancel)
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

  /// The microphone and the camera are the app's, not the page's.
  func webView(
    _ web: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo,
    type: WKMediaCaptureType, decisionHandler: @escaping (WKPermissionDecision) -> Void
  ) {
    decisionHandler(.deny)
  }

  /// The page's process ended, for its memory maybe: without this the page stays white. One that ends again gives up, and
  /// the app shows the document its own way.
  func webViewWebContentProcessDidTerminate(_ web: WKWebView) {
    given = false // what comes until it is up again is for the new page
    if reloaded { told("readerFailed", [:]) } else { web.reload() }
    reloaded = true
  }
}

/// The reader's web view: the menu over a selection has what the app put there too, and a tap on it goes to the app, not to the
/// page.
final class ReaderWeb: WKWebView {
  var items = [(act: String, label: String)]()
  var chosen: (String) -> Void = { _ in }

  /// What is added to the system's menu; nil: nothing.
  var own: UIMenu? {
    guard !items.isEmpty else { return nil }
    let actions = items.map { item in
      UIAction(title: item.label, identifier: .init("rapp.\(item.act)")) { [weak self] _ in self?.chosen(item.act) }
    }
    return UIMenu(title: "", identifier: .init("rapp.reader"), options: .displayInline, children: actions)
  }

  override func buildMenu(with builder: UIMenuBuilder) {
    super.buildMenu(with: builder)
    // The menu over a selection only, not the iPad's menu bar.
    guard builder.system == .context, let own else { return }
    // Behind Copy.
    if builder.menu(for: .standardEdit) != nil {
      builder.insertSibling(own, afterMenu: .standardEdit)
    } else {
      builder.insertChild(own, atStartOfMenu: .root)
    }
  }
}

/// What stands in for a page that cannot be: the app has been told, and shows it its own way.
final class NoReader: NSObject, FlutterPlatformView {
  func view() -> UIView { UIView() }
}

/// Makes the pages Flutter asks for: `rapp/reader` (reader-toolbar spec §4.3), `rapp/copy`, `rapp/web` (built-in browser spec
/// §16), each with its own [make].
final class PaneFactory: NSObject, FlutterPlatformViewFactory {
  private let make: ([String: Any]) -> FlutterPlatformView

  init(_ make: @escaping ([String: Any]) -> FlutterPlatformView) { self.make = make }

  func createArgsCodec() -> FlutterMessageCodec & NSObjectProtocol { FlutterStandardMessageCodec.sharedInstance() }

  func create(withFrame frame: CGRect, viewIdentifier viewId: Int64, arguments args: Any?) -> FlutterPlatformView {
    make(args as? [String: Any] ?? [:])
  }
}
