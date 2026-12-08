import UIKit
import UniformTypeIdentifiers
import WebKit

/// A web page got from another device, over the whole screen. It is not trusted: its scripts run, but the web view reads no file
/// at all. [PageFiles] gives it those of the page's own directory. It leaves nothing behind, and no script message handler leads
/// into the app.
final class WebPreview: UINavigationController {
  private let file: URL
  private let dir: URL
  let web: WKWebView
  private let taps = Taps()
  var openInBrowser: (URL) -> Void = { UIApplication.shared.open($0) }

  /// [file] has its links resolved (`IosPlugin.fetched`).
  init(_ file: URL) {
    self.file = file
    dir = file.deletingLastPathComponent()
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.setURLSchemeHandler(PageFiles(dir), forURLScheme: PageFiles.scheme)
    web = WKWebView(frame: .zero, configuration: config)
    super.init(nibName: nil, bundle: nil)
    modalPresentationStyle = .overFullScreen  // see FilePreview
    modalPresentationCapturesStatusBarAppearance = true
    web.navigationDelegate = self
    web.uiDelegate = self
    web.allowsBackForwardNavigationGestures = true
    web.addGestureRecognizer(taps)
    viewControllers = [page()]
    web.load(URLRequest(url: PageFiles.url(of: file.lastPathComponent)))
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
    page.view.addSubview(web)
    web.translatesAutoresizingMaskIntoConstraints = false
    NSLayoutConstraint.activate([
      // Not under the bar, whose letters would be lost on a page of their own colour.
      web.topAnchor.constraint(equalTo: page.view.safeAreaLayoutGuide.topAnchor),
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
    if let frame = action.targetFrame, !frame.isMainFrame {
      // about: is a frame whose text is in the page (srcdoc).
      return decisionHandler(Self.allowed(url, in: dir) || url.scheme == "about" ? .allow : .cancel)
    }
    if url.scheme == "https" || url.scheme == "http" {
      // Not when a script goes there by itself, which can look like a link to WebKit. VoiceOver taps without a touch.
      if taps.justNow || UIAccessibility.isVoiceOverRunning { openInBrowser(url) }
      return decisionHandler(.cancel)
    }
    guard Self.allowed(url, in: dir) else { return decisionHandler(.cancel) }
    let window = action.targetFrame == nil  // a new one: here
    if window { web.load(action.request) }
    decisionHandler(window ? .cancel : .allow)
  }

  /// The microphone and the camera are the app's, not the page's.
  func webView(
    _ web: WKWebView, requestMediaCapturePermissionFor origin: WKSecurityOrigin, initiatedByFrame frame: WKFrameInfo,
    type: WKMediaCaptureType, decisionHandler: @escaping (WKPermissionDecision) -> Void
  ) {
    decisionHandler(.deny)
  }

  /// The system ended the page's process, for its memory maybe: without this the page stays white.
  func webViewWebContentProcessDidTerminate(_ web: WKWebView) { web.reload() }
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
  private let disk = DispatchQueue(label: "rapp.page", qos: .userInitiated)

  /// The requests not yet answered to the end. On the main thread only, as every word to WebKit: one for a request that it has
  /// stopped is an exception. Who works for a request holds on to it, or another could get its identifier.
  private var open = Set<ObjectIdentifier>()

  init(_ dir: URL) { self.dir = dir }

  static func url(of name: String) -> URL {
    var url = URLComponents()
    url.scheme = scheme
    url.host = host
    url.path = "/" + name
    return url.url!
  }

  /// The path [url] means in the directory. A % that begins no escape is one of the name's.
  private static func path(_ url: URL) -> String? {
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

  private struct Answer {
    var status: Int
    var headers = [String: String]()
    var body: FileHandle?
    var left = 0
  }

  private func answer(_ request: URLRequest, _ url: URL) -> Answer {
    guard WebPreview.allowed(url, in: dir), let file = Self.file(url, in: dir) else {
      let missing = Self.path(url).map { !FileManager.default.fileExists(atPath: dir.path + $0) } ?? false
      return Answer(status: missing ? 404 : 403)
    }
    guard let body = try? FileHandle(forReadingFrom: file), let end = try? body.seekToEnd() else { return Answer(status: 404) }
    let size = Int(end), part = Self.range(request.value(forHTTPHeaderField: "Range"), of: size)
    if let part, part.isEmpty { return Answer(status: 416, headers: ["Content-Range": "bytes */\(size)"]) }
    let bytes = part ?? 0..<size
    guard (try? body.seek(toOffset: UInt64(bytes.lowerBound))) != nil else { return Answer(status: 404) }
    var headers = [
      "Content-Type": UTType(filenameExtension: file.pathExtension)?.preferredMIMEType ?? "application/octet-stream",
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
