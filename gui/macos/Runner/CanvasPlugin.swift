import Cocoa
import FlutterMacOS
import WebKit

/// The canvas page on macOS (project canvas spec §10, plan C C2, C5, U18): the view `rapp/canvas` and the channel
/// `rapp/canvas`. Each page is one [CanvasWeb] known by the id Dart gave it, and lives as long as that id, not as long as
/// a view: Flutter's view for it only holds the web view while the canvas sits in the main window, and the web view can
/// move into a window of its own and back without loading again. What a page says goes to Dart as
/// `event {id, what, url?}`.
final class CanvasPlugin: NSObject, FlutterPlatformViewFactory, NSWindowDelegate {
  /// One page that is up, until Dart closes it.
  private final class Page {
    let canvas: CanvasWeb
    /// When the person last clicked in it, or pressed Return or Space in its window (system uptime).
    var touched: TimeInterval?
    /// The left-button press going on in it, for `hold` (round-table spec §13).
    var press = CanvasPress()
    /// Its own window, while it is out of the main window.
    var window: CanvasWindow?
    /// The view Flutter last placed for it, which takes the web view back when it comes home.
    weak var host: CanvasHostView?

    init(_ canvas: CanvasWeb) { self.canvas = canvas }
  }

  private let channel: FlutterMethodChannel
  private weak var main: NSWindow?
  private var pages = [String: Page]()
  private var monitor: Any?
  private var resigned: NSObjectProtocol?

  private init(channel: FlutterMethodChannel, main: NSWindow) {
    self.channel = channel
    self.main = main
  }

  static func register(with registrar: FlutterPluginRegistrar, window: NSWindow) {
    let channel = FlutterMethodChannel(name: "rapp/canvas", binaryMessenger: registrar.messenger)
    let plugin = CanvasPlugin(channel: channel, main: window)
    channel.setMethodCallHandler { [weak plugin] call, result in
      guard let plugin else { return result(nil) }
      plugin.handle(call, result: result)
    }
    registrar.register(plugin, withId: "rapp/canvas")
  }

  /// Flutter's copy of gui/assets/pages/canvas in the app.
  static var bundled: URL? {
    Bundle.main.privateFrameworksURL?
      .appendingPathComponent("App.framework/Resources/flutter_assets/assets/pages/canvas", isDirectory: true)
  }

  func createArgsCodec() -> (NSObjectProtocol & FlutterMessageCodec)? { FlutterStandardMessageCodec.sharedInstance() }

  /// `id`: the pane's. A view made again for the same id takes the same page, which is not loaded again; while the page
  /// is in its own window the view stays empty. A view with no id stays empty: no page that nothing could reach.
  func create(withViewIdentifier viewId: Int64, arguments args: Any?) -> NSView {
    let id = (args as? [String: Any])?["id"] as? String ?? ""
    guard !id.isEmpty else {
      NSLog("rapp canvas: a view with no id, left empty")
      return NSView()
    }
    let page = pages[id] ?? open(id)
    // A page closed since (gone) is never home: the web view must not come back into a view Flutter still holds.
    let host = CanvasHostView(page.canvas.web) { [weak page] in page.map { $0.window == nil } ?? false }
    page.host = host
    if page.window == nil { host.take() }
    return host
  }

  private func open(_ id: String) -> Page {
    let canvas = CanvasWeb(
      id: id, root: Self.bundled,
      tapped: { [weak self] in self?.touchedJustNow(id) ?? false },
      holding: { [weak self] in self?.pages[id]?.press.holding(ProcessInfo.processInfo.systemUptime) ?? false },
      tookHold: { [weak self] in self?.pages[id]?.press.tookHold() },
      tell: { [weak self] more in self?.tell(id, more) })
    let page = Page(canvas)
    pages[id] = page
    watch()
    return page
  }

  private func tell(_ id: String, _ more: [String: Any]) {
    channel.invokeMethod("event", arguments: more.merging(["id": id]) { a, _ in a })
  }

  private func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any] ?? [:]
    let id = args["id"] as? String ?? ""
    switch call.method {
    case "set", "patch", "theme", "fit", "select":
      pages[id]?.canvas.call(call.method, args)
    case "detach":
      if let page = pages[id] { detach(id, page, title: args["title"] as? String ?? "") }
    case "attach":
      if let page = pages[id] { attach(id, page) }
    case "raise":
      (pages[id]?.window ?? main)?.makeKeyAndOrderFront(nil)
    case "showMain":
      main?.makeKeyAndOrderFront(nil)
    case "close":
      if let page = pages.removeValue(forKey: id) { close(page) }
    default:
      return result(FlutterMethodNotImplemented)
    }
    result(nil)
  }

  // MARK: Its own window

  /// Moves the web view out of the main window into a window of its own, as big as it was, beside the main window.
  private func detach(_ id: String, _ page: Page, title: String) {
    cancelHold(id, page)
    if let window = page.window {
      window.title = title
      return window.makeKeyAndOrderFront(nil)
    }
    let web = page.canvas.web
    let size = web.bounds.width >= 1 && web.bounds.height >= 1 ? web.bounds.size : CGSize(width: 900, height: 640)
    let window = CanvasWindow(content: size, title: title)
    window.delegate = self
    web.removeFromSuperview()
    web.frame = window.contentView?.bounds ?? .zero
    web.autoresizingMask = [.width, .height]
    window.contentView?.addSubview(web)
    if let main, let visible = (main.screen ?? NSScreen.main)?.visibleFrame {
      let frame = window.frameRect(forContentRect: CGRect(origin: .zero, size: size))
      window.setFrame(Self.place(frame.size, beside: main.frame, in: visible), display: false)
    } else {
      window.center()
    }
    page.window = window
    window.makeKeyAndOrderFront(nil)
    tell(id, ["what": "detached"])
  }

  /// Where a window of [size] goes: right of [main], tops level; when the screen has no room there, 40 points down and
  /// right of [main]'s top left. Always inside [visible].
  static func place(_ size: CGSize, beside main: CGRect, in visible: CGRect) -> CGRect {
    let size = CGSize(width: min(size.width, visible.width), height: min(size.height, visible.height))
    var origin = CGPoint(x: main.maxX, y: main.maxY - size.height)
    if origin.x + size.width > visible.maxX { origin = CGPoint(x: main.minX + 40, y: main.maxY - 40 - size.height) }
    origin.x = min(max(origin.x, visible.minX), visible.maxX - size.width)
    origin.y = min(max(origin.y, visible.minY), visible.maxY - size.height)
    return CGRect(origin: origin, size: size)
  }

  /// Takes the web view out of its own window, closes that and hands it to the main window's view.
  private func attach(_ id: String, _ page: Page) {
    guard let window = page.window else { return }
    cancelHold(id, page)
    page.window = nil
    page.canvas.web.removeFromSuperview()
    window.delegate = nil
    window.close()
    page.host?.take()
    main?.makeKeyAndOrderFront(nil)
    tell(id, ["what": "attached"])
  }

  private func close(_ page: Page) {
    let web = page.canvas.web
    web.stopLoading()
    web.removeFromSuperview()
    if let window = page.window {
      window.delegate = nil
      window.close()
    }
    if pages.isEmpty { unwatch() }
  }

  /// The close button of the canvas's own window closes the canvas: Dart closes it, then says `close` (like a
  /// detached session's window).
  func windowShouldClose(_ sender: NSWindow) -> Bool {
    if let id = pages.first(where: { $0.value.window === sender })?.key { tell(id, ["what": "closed"]) }
    return false
  }

  // MARK: Clicked just now (C18), pressed now (hold)

  /// Notes a left button pressed and let go over a page's web view, or Return or Space pressed in its window; the event
  /// goes on. The app going to the background while a hold is open cancels it (the button's release may never come).
  private func watch() {
    guard monitor == nil else { return }
    monitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .leftMouseUp, .keyDown]) { [weak self] event in
      self?.note(event)
      return event
    }
    resigned = NotificationCenter.default.addObserver(
      forName: NSApplication.didResignActiveNotification, object: nil, queue: .main
    ) { [weak self] _ in
      guard let self else { return }
      for (id, page) in self.pages { self.cancelHold(id, page) }
    }
  }

  private func unwatch() {
    if let monitor { NSEvent.removeMonitor(monitor) }
    monitor = nil
    if let resigned { NotificationCenter.default.removeObserver(resigned) }
    resigned = nil
  }

  /// A press a hold was taken from will not be seen to its end (the web view moves, the app goes to the background):
  /// Dart is told it was cancelled.
  private func cancelHold(_ id: String, _ page: Page) {
    if page.press.cancel() { tell(id, ["what": "up", "cancel": true]) }
  }

  private func note(_ event: NSEvent) {
    let now = ProcessInfo.processInfo.systemUptime
    for (id, page) in pages {
      let web = page.canvas.web
      guard let window = web.window, event.window === window, !web.isHiddenOrHasHiddenAncestor else { continue }
      let at = web.convert(event.locationInWindow, from: nil)
      switch event.type {
      case .leftMouseDown:
        // Only a real click: VoiceOver's press (VO-Space) is an accessibility action, no mouse event, so it never gives a
        // hold; tapping the seat (open) is the way there (round-table spec §19 #10).
        if web.bounds.contains(at) { page.press.down(now) }
      case .leftMouseUp:
        if web.bounds.contains(at) { page.touched = now }
        // Wherever it is let go, even outside the web view (Dart tells a slide away from a release).
        if page.press.up() {
          let y = web.isFlipped ? at.y : web.bounds.height - at.y
          tell(id, ["what": "up", "x": Double(at.x), "y": Double(y)])
        }
      case .keyDown:
        // Return, keypad Enter, Space.
        if [36, 76, 49].contains(event.keyCode) { page.touched = now }
      default:
        break
      }
    }
  }

  private func touchedJustNow(_ id: String) -> Bool {
    guard let at = pages[id]?.touched else { return false }
    return ProcessInfo.processInfo.systemUptime - at < 1
  }
}

/// The view Flutter places for a canvas: holds the page's web view while the canvas is in the main window.
final class CanvasHostView: NSView {
  private let web: WKWebView
  /// Whether the web view may come here (it is not in the canvas's own window).
  private let home: () -> Bool

  init(_ web: WKWebView, home: @escaping () -> Bool) {
    self.web = web
    self.home = home
    super.init(frame: .zero)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError("not from a nib") }

  /// Takes the web view from wherever it is (a view made before for the same page), filling this view.
  func take() {
    guard home(), web.superview !== self else { return }
    web.removeFromSuperview()
    web.frame = bounds
    web.autoresizingMask = [.width, .height]
    addSubview(web)
  }

  /// Flutter takes this view down: the web view goes with it only if it is still here, not when it has moved to its own
  /// window or to a newer view.
  override func viewWillMove(toSuperview newSuperview: NSView?) {
    if newSuperview == nil, web.superview === self { web.removeFromSuperview() }
    super.viewWillMove(toSuperview: newSuperview)
  }

  /// Put back up while the web view is free (it came down with this view): it comes back here.
  override func viewDidMoveToSuperview() {
    super.viewDidMoveToSuperview()
    if superview != nil, web.superview == nil { take() }
  }
}

/// The canvas's own window, out of the main window. AppKit neither restores nor tabs it; rapp places it.
final class CanvasWindow: NSWindow {
  init(content: CGSize, title: String) {
    super.init(contentRect: CGRect(origin: .zero, size: content),
               styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
    isReleasedWhenClosed = false
    isRestorable = false
    tabbingMode = .disallowed
    self.title = title
    contentMinSize = CGSize(width: 320, height: 240)
    contentView = NSView(frame: CGRect(origin: .zero, size: content))
  }
}
