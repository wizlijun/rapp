import UIKit
import WebKit

/// A web page got from another device, over the whole screen. It is not trusted: its scripts run, but it reads no file outside
/// its own directory, leaves nothing behind, and no script message handler leads into the app.
final class WebPreview: UINavigationController {
  private let file: URL
  private let dir: URL
  private let web: WKWebView

  /// [file] has its links resolved (`IosPlugin.fetched`).
  init(_ file: URL) {
    self.file = file
    dir = file.deletingLastPathComponent()
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    web = WKWebView(frame: .zero, configuration: config)
    super.init(nibName: nil, bundle: nil)
    modalPresentationStyle = .overFullScreen  // see FilePreview
    modalPresentationCapturesStatusBarAppearance = true
    web.navigationDelegate = self
    web.uiDelegate = self
    web.allowsBackForwardNavigationGestures = true
    viewControllers = [page()]
    web.loadFileURL(file, allowingReadAccessTo: dir)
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
  /// or from the page itself.
  static func allowed(_ url: URL, in dir: URL) -> Bool {
    switch url.scheme?.lowercased() {
    case "file": return IosPlugin.fetched(url.path, in: dir) != nil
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
  // Asked for pages and frames only. What a page uses (pictures, scripts) is held to [dir] by the sandbox of its process, which
  // gets allowingReadAccessTo and no more; a simulator has no such sandbox.
  func webView(
    _ web: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    guard let url = action.request.url else { return decisionHandler(.cancel) }
    if let frame = action.targetFrame, !frame.isMainFrame {
      // about: is a frame whose text is in the page (srcdoc).
      return decisionHandler(Self.allowed(url, in: dir) || url.scheme == "about" ? .allow : .cancel)
    }
    let window = action.targetFrame == nil  // a new one, which only a tap can ask for
    if url.scheme == "https" || url.scheme == "http" {
      if window || action.navigationType == .linkActivated { UIApplication.shared.open(url) }
      return decisionHandler(.cancel)
    }
    guard Self.allowed(url, in: dir) else { return decisionHandler(.cancel) }
    if window, url.isFileURL { web.loadFileURL(url, allowingReadAccessTo: dir) }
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
