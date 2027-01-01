import Flutter
import GameController
import Network
import QuickLook
import UIKit
import UserNotifications
import WebKit

/// The `rapp/ios` channel: paths, device facts, network state, background time, the share sheet and attachments.
final class IosPlugin: NSObject, FlutterPlugin {
  private let channel: FlutterMethodChannel
  private var background: UIBackgroundTaskIdentifier = .invalid
  private let pathMonitor = NWPathMonitor()
  private var lastPath: NWPath?
  private let attach = AttachPicker()
  /// The readers that are up, by the id Dart gave them.
  private let readers = NSMapTable<NSString, ReaderPane>.strongToWeakObjects()
  /// The copy pages and web pages that are up, by the id Dart gave them. Flutter holds them, as long as they are on its stack.
  private let pages = NSMapTable<NSString, AnyObject>.strongToWeakObjects()
  /// `pushToken` calls waiting for APNs's answer (push spec §4).
  private var tokenWaiters: [FlutterResult] = []

  init(channel: FlutterMethodChannel) {
    self.channel = channel
    super.init()
    NotificationCenter.default.addObserver(
      self, selector: #selector(memoryWarning),
      name: UIApplication.didReceiveMemoryWarningNotification, object: nil)
    for name in [Notification.Name.GCKeyboardDidConnect, .GCKeyboardDidDisconnect] {
      NotificationCenter.default.addObserver(self, selector: #selector(keyboardChanged), name: name, object: nil)
    }
    pathMonitor.pathUpdateHandler = { [weak self] path in
      DispatchQueue.main.async { self?.pathUpdated(path) }
    }
    pathMonitor.start(queue: DispatchQueue(label: "rapp.ios.path"))
    AttachPicker.sweep()
    attach.coming = { [weak self] in self?.attachmentsComing() }
    // A tapped push goes to Dart as `pushTap`; one Dart did not hear stays for `pushTaken`.
    PushCenter.shared.deliver = { [weak self] tap, heard in
      guard let self else { return heard(false) }
      self.channel.invokeMethod("pushTap", arguments: tap) { heard(($0 as? Bool) == true) }
    }
  }

  static func register(with registrar: FlutterPluginRegistrar) {
    let channel = FlutterMethodChannel(name: "rapp/ios", binaryMessenger: registrar.messenger())
    let plugin = IosPlugin(channel: channel)
    registrar.addMethodCallDelegate(plugin, channel: channel)
    registrar.addApplicationDelegate(plugin)
    registrar.register(PaneFactory { [weak plugin] in plugin?.reader($0) ?? NoReader() }, withId: "rapp/reader")
    registrar.register(PaneFactory { [weak plugin] in plugin?.copy($0) ?? NoReader() }, withId: "rapp/copy")
    registrar.register(PaneFactory { [weak plugin] in plugin?.web($0) ?? NoReader() }, withId: "rapp/web")
    CanvasPlugin.register(with: registrar)
    CharTablePlugin.register(with: registrar)
  }

  /// What a page with the id [id] says, to Dart, with its id.
  private func teller(_ id: String) -> (String, [String: Any]) -> Void {
    { [weak self] name, more in self?.channel.invokeMethod(name, arguments: more.merging(["id": id]) { a, _ in a }) }
  }

  /// A page that cannot be: Dart is told `pageFailed` (after it has its view) and opens it its own way.
  private func failed(_ id: String) -> FlutterPlatformView {
    DispatchQueue.main.async { [weak self] in self?.channel.invokeMethod("pageFailed", arguments: ["id": id]) }
    return NoReader()
  }

  /// A copy page for Flutter (built-in browser spec §16): `id`, `path` (a web page in `files/from/`).
  private func copy(_ args: [String: Any]) -> FlutterPlatformView {
    guard let id = args["id"] as? String else { return NoReader() }
    guard let path = args["path"] as? String, let from = Self.fromOthers, let file = Self.fetched(path, in: from) else {
      return failed(id)
    }
    let pane = CopyPane(file)
    pane.told = teller(id)
    pages.setObject(pane, forKey: id as NSString)
    return pane
  }

  /// A web page for Flutter (built-in browser spec §16): `id`, `url` (http or https).
  private func web(_ args: [String: Any]) -> FlutterPlatformView {
    guard let id = args["id"] as? String else { return NoReader() }
    guard let text = args["url"] as? String, let url = URL(string: text), ["http", "https"].contains(url.scheme?.lowercased() ?? "")
    else { return failed(id) }
    let pane = WebPane(url)
    pane.told = teller(id)
    pages.setObject(pane, forKey: id as NSString)
    return pane
  }

  /// A reader for Flutter (reader-toolbar spec §4.3): `id`, `path` (a copy in `files/from/`), `doc` and `theme` (JSON for
  /// `rapp.show`); or `compare` (JSON for `rapp.compare`, live documents step 3 spec §9.2) in place of `doc`. One that cannot
  /// be says `readerFailed` and is nothing.
  private func reader(_ args: [String: Any]) -> FlutterPlatformView {
    guard let id = args["id"] as? String else { return NoReader() }
    let compare = args["compare"] as? String
    guard let doc = args["doc"] as? String ?? compare.map({ _ in "{}" }), let theme = args["theme"] as? String,
      let path = args["path"] as? String,
      let from = Self.fromOthers, let file = Self.fetched(path, in: from)
    else {
      DispatchQueue.main.async { [weak self] in self?.channel.invokeMethod("readerFailed", arguments: ["id": id]) }
      return NoReader()
    }
    let pane = ReaderPane(file, doc: doc, theme: theme, compare: compare)
    pane.told = teller(id)
    readers.setObject(pane, forKey: id as NSString)
    return pane
  }

  /// The copy page or web page Dart calls [args] `id`.
  private func page(_ args: [String: Any]) -> AnyObject? { (args["id"] as? String).flatMap { pages.object(forKey: $0 as NSString) } }

  /// The root controller; the storyboard makes it a `RappViewController`.
  private static var root: RappViewController? {
    if let current = RappViewController.current { return current }
    let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
    for scene in scenes {
      let window = scene.keyWindow ?? scene.windows.first
      if let top = window?.rootViewController as? RappViewController { return top }
    }
    return UIApplication.shared.delegate?.window??.rootViewController as? RappViewController
  }

  func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any] ?? [:]
    switch call.method {
    case "paths":
      do { result(try Self.paths()) } catch {
        result(FlutterError(code: "paths", message: "\(error)", details: nil))
      }
    case "deviceName":
      result(UIDevice.current.name)
    case "idiom":
      switch UIDevice.current.userInterfaceIdiom {
      case .pad: result("pad")
      case .phone: result("phone")
      default: result("")  // anything else reads as unknown, not as a phone
      }
    case "hardwareKeyboard":
      result(GCKeyboard.coalesced != nil)
    case "version":
      result(Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "")
    case "net":
      Self.net(result)
    case "openSettings":
      if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
      result(true)
    case "keepAwake":
      UIApplication.shared.isIdleTimerDisabled = args["on"] as? Bool ?? false
      result(true)
    case "sessionActive":
      RappViewController.wantsSessionActive = args["on"] as? Bool ?? false
      result(true)
    case "fullscreen":
      RappViewController.wantsFullscreen = args["on"] as? Bool ?? false
      result(true)
    case "beginBackground":
      beginBackground()
      result(true)
    case "endBackground":
      endBackground()
      result(true)
    case "share":
      guard let path = args["path"] as? String else {
        return result(FlutterError(code: "share", message: "missing path", details: nil))
      }
      if Self.share(path) { result(true) } else {
        result(FlutterError(code: "share", message: "no view controller to present from", details: nil))
      }
    case "openFile":
      guard let path = args["path"] as? String, let file = Self.gotHere.lazy.compactMap({ Self.fetched(path, in: $0) }).first else {
        return result(FlutterError(code: "openFile", message: "not a file from another device", details: nil))
      }
      if Self.preview(file) || Self.share(file.path) { result(true) } else {
        result(FlutterError(code: "openFile", message: "no view controller to present from", details: nil))
      }
    case "excludeFromBackup":
      guard let path = args["path"] as? String else {
        return result(FlutterError(code: "excludeFromBackup", message: "missing path", details: nil))
      }
      do { try Self.excludeFromBackup(path); result(nil) } catch {
        result(FlutterError(code: "excludeFromBackup", message: "\(error)", details: nil))
      }
    case "pageBack":
      switch page(args) {
      case let copy as CopyPane: copy.back()
      case let web as WebPane: web.back()
      default: break
      }
      result(nil)
    case "pageForward":
      (page(args) as? WebPane)?.forward()
      result(nil)
    case "shareUrl":
      guard let text = args["url"] as? String, let url = URL(string: text) else {
        return result(FlutterError(code: "shareUrl", message: "bad url", details: nil))
      }
      if Self.share([url]) { result(nil) } else {
        result(FlutterError(code: "shareUrl", message: "no view controller to present from", details: nil))
      }
    case "clearWebData":
      // The web pages' store, then the round table's (CharTableStore); the pages of files keep nothing. Flutter calls
      // here on the main thread, and WebKit answers there: both stores are touched on it only (rt-ios-persist-2).
      MainActor.assumeIsolated {
        WKWebsiteDataStore.default().removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast) {
          CharTableStore.forget { result(nil) }
        }
      }
    case "webKeepsLogin":
      result(true)
    case "readerBeside":
      if let id = args["id"] as? String, let state = args["state"] as? String { readers.object(forKey: id as NSString)?.beside(state) }
      result(true)
    case "readerUpdate":
      if let id = args["id"] as? String, let doc = args["doc"] as? String, let words = args["words"] as? String {
        readers.object(forKey: id as NSString)?.update(doc, words: words)
      }
      result(true)
    case "readerMenu":
      if let id = args["id"] as? String {
        let items = (args["items"] as? [[String: Any]] ?? []).compactMap { item -> (act: String, label: String)? in
          guard let act = item["act"] as? String, let label = item["label"] as? String else { return nil }
          return (act, label)
        }
        readers.object(forKey: id as NSString)?.menu(items)
      }
      result(true)
    case "readerNotes":
      if let id = args["id"] as? String, let notes = args["notes"] as? String, let words = args["words"] as? String {
        readers.object(forKey: id as NSString)?.notes(notes, words: words)
      }
      result(true)
    case "readerGoTo":
      guard let id = args["id"] as? String, let key = args["key"] as? String, let reader = readers.object(forKey: id as NSString)
      else { return result(false) }
      reader.goTo(key) { result($0) }
    case "readerSection":
      guard let id = args["id"] as? String, let reader = readers.object(forKey: id as NSString) else { return result(nil) }
      reader.section(whole: args["whole"] as? Bool ?? false) { result($0) }
    case "readerPanel":
      if let id = args["id"] as? String { readers.object(forKey: id as NSString)?.panel(args["panel"] as? String) }
      result(true)
    case "openUrl":
      guard let text = args["url"] as? String, let url = URL(string: text) else {
        return result(FlutterError(code: "openUrl", message: "bad url", details: nil))
      }
      UIApplication.shared.open(url)
      result(true)
    case "hasCamera":
      result(UIImagePickerController.isSourceTypeAvailable(.camera))
    case "pickAttachments":
      guard let top = Self.root else {
        return result(FlutterError(code: "failed", message: "no view controller to present from", details: nil))
      }
      attach.pick(args["kind"] as? String ?? "", over: top) {
        switch $0 {
        case .success(let p): result(["paths": p.paths, "failed": p.failed, "tooBig": p.tooBig])
        case .failure(let e): result(FlutterError(code: e.rawValue, message: nil, details: nil))
        }
      }
    case "clipboard":
      AttachPicker.clipboard(.general, coming: attachmentsComing) { result(Self.map($0)) }
    // 推送通知 (push spec §4, §9): asked only once the person turns the switch on.
    case "pushAllow":
      UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) { ok, _ in
        DispatchQueue.main.async { result(ok) }
      }
    case "pushToken":
      tokenWaiters.append(result)
      UIApplication.shared.registerForRemoteNotifications()
    case "pushOff":
      UIApplication.shared.unregisterForRemoteNotifications()
      result(nil)
    case "pushTaken":
      result(PushCenter.shared.take())
    case "pushClear":
      let center = UNUserNotificationCenter.current()
      center.removeAllDeliveredNotifications()
      center.setBadgeCount(0)
      result(nil)
    default:
      result(FlutterMethodNotImplemented)
    }
  }

  // FlutterAppDelegate hands these to the plugins that are application delegates (`register`).
  func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
    tokenAnswer(["token": deviceToken.map { String(format: "%02x", $0) }.joined(), "env": Self.pushEnv])
  }

  func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
    tokenAnswer(FlutterError(code: Self.pushFailure(error), message: "\(error)", details: nil))
  }

  private func tokenAnswer(_ answer: Any) {
    let waiting = tokenWaiters
    tokenWaiters = []
    for w in waiting { w(answer) }
  }

  /// `no_entitlement` when this build was signed without `aps-environment` (the App ID has no push yet), else `failed`.
  static func pushFailure(_ error: Error) -> String {
    "\(error)".contains("aps-environment") ? "no_entitlement" : "failed"
  }

  /// APNs's environment for this build: what the embedded profile's `aps-environment` says; a development profile without
  /// it is `dev`; no profile (App Store, TestFlight) is `prod`.
  static let pushEnv: String = {
    guard let path = Bundle.main.path(forResource: "embedded", ofType: "mobileprovision"),
      let data = FileManager.default.contents(atPath: path)
    else { return "prod" }
    return pushEnv(profile: data)
  }()

  static func pushEnv(profile data: Data) -> String {
    guard let text = String(data: data, encoding: .isoLatin1), let start = text.range(of: "<?xml"),
      let end = text.range(of: "</plist>", range: start.upperBound..<text.endIndex),
      let plist = try? PropertyListSerialization.propertyList(
        from: Data(text[start.lowerBound..<end.upperBound].utf8), format: nil) as? [String: Any],
      let entitlements = plist["Entitlements"] as? [String: Any]
    else { return "prod" }
    if let aps = entitlements["aps-environment"] as? String { return aps == "development" ? "dev" : "prod" }
    return (entitlements["get-task-allow"] as? Bool) == true ? "dev" : "prod"
  }

  /// A SessionCopy map; an image has the text beside it as `text`.
  private static func map(_ clip: AttachPicker.Clip) -> [String: Any]? {
    switch clip {
    case .files(let p): return ["kind": "files", "files": p.paths, "failed": p.failed, "tooBig": p.tooBig]
    case .image(let image, let text):
      var copy: [String: Any] = ["kind": "image"]
      copy["bytes"] = image.map { FlutterStandardTypedData(bytes: $0.0) }
      copy["uti"] = image?.1.identifier
      copy["text"] = text
      return copy
    case .text(let text): return ["kind": "text", "text": text]
    case .nothing: return nil
    }
  }

  /// `Application Support/rapp` (not backed up, readable after the first unlock) and `Documents/传输`.
  private static func paths() throws -> [String: String] {
    let fm = FileManager.default
    let support = try fm.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    let documents = try fm.url(for: .documentDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    var rapp = support.appendingPathComponent("rapp", isDirectory: true)
    try fm.createDirectory(at: rapp, withIntermediateDirectories: true)
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try rapp.setResourceValues(values)
    try fm.setAttributes([.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication], ofItemAtPath: rapp.path)
    try fm.createDirectory(at: documents.appendingPathComponent("传输", isDirectory: true), withIntermediateDirectories: true)
    return ["support": support.path, "documents": documents.path]
  }

  /// Keeps [path], a file or folder there already, out of iCloud and computer backups; a folder's contents with it. Only
  /// inside `Application Support`: what can be fetched again (the character round table's pictures).
  private static func excludeFromBackup(_ path: String) throws {
    let support = try FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    var url = URL(fileURLWithPath: path).standardizedFileURL.resolvingSymlinksInPath()
    let base = support.standardizedFileURL.resolvingSymlinksInPath().path + "/"
    guard url.path.hasPrefix(base), FileManager.default.fileExists(atPath: url.path) else {
      throw CocoaError(.fileNoSuchFile, userInfo: [NSFilePathErrorKey: path])
    }
    var values = URLResourceValues()
    values.isExcludedFromBackup = true
    try url.setResourceValues(values)
  }

  /// One system HTTP request plus the current network path. On China-region iPhones an app has no network until the
  /// user answers the "无线数据" prompt, and only system networking (URLSession, Network.framework) brings that prompt
  /// up: the hub's own UDP sockets just time out.
  private static func net(_ result: @escaping FlutterResult) {
    let started = Date()
    let monitor = NWPathMonitor()
    monitor.pathUpdateHandler = { path in
      monitor.cancel()
      var request = URLRequest(url: URL(string: "https://captive.apple.com/hotspot-detect.html")!)
      request.timeoutInterval = 5
      URLSession.shared.dataTask(with: request) { _, response, error in
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        let reply: [String: Any] = [
          "ok": error == nil && status == 200,
          "status": status,
          "error": error.map { "\($0)" } ?? "",
          "ms": Int(Date().timeIntervalSince(started) * 1000),
          "wifi": path.usesInterfaceType(.wifi),
          "cellular": path.usesInterfaceType(.cellular),
          "constrained": path.isConstrained,
          "expensive": path.isExpensive,
        ]
        DispatchQueue.main.async { result(reply) }
      }.resume()
    }
    monitor.start(queue: DispatchQueue(label: "rapp.ios.net"))
  }

  private func beginBackground() {
    endBackground()
    background = UIApplication.shared.beginBackgroundTask(withName: "rapp.session") { [weak self] in
      self?.endBackground()
    }
  }

  private func endBackground() {
    guard background != .invalid else { return }
    UIApplication.shared.endBackgroundTask(background)
    background = .invalid
  }

  /// The data root's `files/from/`: where the hub puts what it gets from other devices (rust/conn/src/res/store.rs).
  private static var fromOthers: URL? {
    try? FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: false)
      .appendingPathComponent("rapp/files/from")
  }

  /// The data root's `files/previews/`: the smaller copies of pictures and videos (`preview_path` in the same file).
  private static var previewsOfOthers: URL? {
    try? FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: false)
      .appendingPathComponent("rapp/files/previews")
  }

  /// Where a file may be opened from: what was got, and its previews. (A copy page is for `fromOthers` alone.)
  static var gotHere: [URL] { [fromOthers, previewsOfOthers].compactMap { $0 } }

  /// [path] with its links resolved, when it is a file in the directory [from]: nothing else is opened.
  static func fetched(_ path: String, in from: URL) -> URL? {
    guard let from = resolved(from.path), let file = resolved(path), file.hasPrefix(from + "/") else { return nil }
    var folder: ObjCBool = false
    guard FileManager.default.fileExists(atPath: file, isDirectory: &folder), !folder.boolValue else { return nil }
    return URL(fileURLWithPath: file, isDirectory: false)
  }

  private static func resolved(_ path: String) -> String? {
    guard let real = realpath(path, nil) else { return nil }
    defer { free(real) }
    return String(cString: real)
  }

  /// The system's preview over the whole screen; false when it cannot show [file].
  private static func preview(_ file: URL) -> Bool {
    guard QLPreviewController.canPreview(file as NSURL), var top: UIViewController = root else { return false }
    // Over a reader, which may be over another.
    while let next = top.presentedViewController, !next.isBeingDismissed { top = next }
    top.present(FilePreview(file), animated: true)
    return true
  }

  /// The share sheet for one file (also SessionPlugin's 显示位置 on iOS).
  @discardableResult
  static func share(_ path: String) -> Bool { share([URL(fileURLWithPath: path)]) }

  /// The share sheet for [items]: files, or an address.
  static func share(_ items: [Any]) -> Bool {
    guard let top = root else { return false }
    let sheet = UIActivityViewController(activityItems: items, applicationActivities: nil)
    if let popover = sheet.popoverPresentationController {
      popover.sourceView = top.view
      popover.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.midY, width: 0, height: 0)
      popover.permittedArrowDirections = []
    }
    (top.presentedViewController ?? top).present(sheet, animated: true)
    return true
  }

  @objc private func keyboardChanged() {
    channel.invokeMethod("keyboardChanged", arguments: nil)
  }

  /// No picker is up, and files for a terminal are being copied: Dart's writing panel says so when it takes long.
  private func attachmentsComing() {
    channel.invokeMethod("attachmentsComing", arguments: nil)
  }

  @objc private func memoryWarning() {
    channel.invokeMethod("memoryWarning", arguments: nil)
  }

  /// Tell Dart when the network goes, comes back, or is a different one (Wi-Fi to cellular, one Wi-Fi to
  /// another: a new gateway or interface), not on every path update. Each one makes the hub take a new socket.
  private func pathUpdated(_ path: NWPath) {
    defer { lastPath = path }
    guard let old = lastPath else { return }
    let lost = old.status == .satisfied && path.status != .satisfied
    let regained = old.status != .satisfied && path.status == .satisfied
    let types: [NWInterface.InterfaceType] = [.wifi, .cellular, .wiredEthernet, .other]
    let changed = types.contains { old.usesInterfaceType($0) != path.usesInterfaceType($0) }
    let moved = path.status == .satisfied && Self.place(old) != Self.place(path)
    if lost || regained || changed || moved { channel.invokeMethod("pathChanged", arguments: nil) }
  }

  /// The interfaces in use and their gateways: what tells one Wi-Fi from the next.
  private static func place(_ path: NWPath) -> [String] {
    path.availableInterfaces.map { $0.name } + path.gateways.map { "\($0)" }
  }
}

/// The system's preview of one file.
final class FilePreview: QLPreviewController, QLPreviewControllerDataSource {
  private var file: URL?

  convenience init(_ file: URL) {
    self.init(nibName: nil, bundle: nil)
    self.file = file
    dataSource = self
    // Not .fullScreen: that takes Flutter's view off the screen, which is expected (not tried) to count as the background
    // and to close the sessions.
    modalPresentationStyle = .overFullScreen
  }

  func numberOfPreviewItems(in controller: QLPreviewController) -> Int { file == nil ? 0 : 1 }

  func previewController(_ controller: QLPreviewController, previewItemAt index: Int) -> QLPreviewItem {
    (file ?? URL(fileURLWithPath: "/")) as NSURL
  }

  // A key the preview has no use for would go on to the controller below, and from there to the remote session.
  override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {}
  override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {}
  override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {}
}

/// The notification center's delegate (push spec §9), set by AppDelegate before the app finishes launching so the tap that
/// starts the app is not lost. In front nothing is shown: 需要你 is on the screen. A tap goes to Dart through [deliver] as
/// [tap(userInfo:thread:)] makes it; one Dart did not hear stays until `pushTaken`.
final class PushCenter: NSObject, UNUserNotificationCenterDelegate {
  static let shared = PushCenter()

  /// The thread of the security check's pushes (website/push-api.mjs): they have no `r`, and open the 安全巡检 page.
  static let secThread = "sec"

  /// What a tapped push says to Dart: its `r` ("" when it had none: the app opens on 需要你), and `k: sec` for one of
  /// the security check (its thread `sec`).
  static func tap(userInfo: [AnyHashable: Any], thread: String) -> [String: String] {
    var tap = ["r": userInfo["r"] as? String ?? ""]
    if thread == secThread { tap["k"] = secThread }
    return tap
  }

  /// The last tap nobody heard yet.
  private(set) var pending: [String: String]?

  /// Hands a tap to Dart and calls back whether Dart heard it (IosPlugin).
  var deliver: (([String: String], @escaping (Bool) -> Void) -> Void)?

  func userNotificationCenter(
    _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
    withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
  ) {
    completionHandler([])
  }

  func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
    withCompletionHandler completionHandler: @escaping () -> Void
  ) {
    defer { completionHandler() }
    guard response.actionIdentifier == UNNotificationDefaultActionIdentifier else { return }
    let content = response.notification.request.content
    tapped(Self.tap(userInfo: content.userInfo, thread: content.threadIdentifier))
  }

  /// A tap, as [tap(userInfo:thread:)] makes it.
  func tapped(_ tap: [String: String]) {
    pending = tap
    deliver?(tap) { [weak self] heard in
      if heard, self?.pending == tap { self?.pending = nil }
    }
  }

  /// The tap nobody heard, once.
  func take() -> [String: String]? {
    defer { pending = nil }
    return pending
  }
}
