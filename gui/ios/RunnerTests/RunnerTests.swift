import CoreLocation
import Flutter
import RappCore
import UniformTypeIdentifiers
import WebKit
import XCTest

@testable import Runner

class RunnerTests: XCTestCase {

  /// The channel's openFile opens what came from other devices, and nothing else of the data root.
  func testOnlyAFileFromAnotherDeviceIsOpened() throws {
    let fm = FileManager.default
    let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? fm.removeItem(at: root) }
    let from = root.appendingPathComponent("files/from")
    for dir in ["files/from/1/d", "files/from2", "local"] {
      try fm.createDirectory(at: root.appendingPathComponent(dir), withIntermediateDirectories: true)
    }
    for file in ["files/from/1/d/报告 1.md", "files/from2/a.md", "local/key"] {
      try Data("x".utf8).write(to: root.appendingPathComponent(file))
    }
    for (link, to) in [("in", "1/d/报告 1.md"), ("out", "../../local/key"), ("dir", "../../local")] {
      try fm.createSymbolicLink(atPath: from.appendingPathComponent(link).path, withDestinationPath: to)
    }
    func opened(_ path: String) -> String? { IosPlugin.fetched(root.path + "/" + path, in: from)?.lastPathComponent }

    for path in ["files/from/1/d/报告 1.md", "files/from/1/../1/d/报告 1.md", "files/from/in"] {
      XCTAssertEqual(opened(path), "报告 1.md", path)
    }
    for path in [
      "files/from/out", "files/from/dir/key", "files/from/../../local/key", "local/key", "files/from2/a.md",
      "files/from/1/d", "files/from", "files/from/none.md", "",
    ] {
      XCTAssertNil(opened(path), path)
    }
    XCTAssertNil(IosPlugin.fetched("", in: from))
    XCTAssertNil(IosPlugin.fetched(from.path + "/in", in: root.appendingPathComponent("none")))
  }

  /// A preview is opened like a copy: from `files/previews/`, and not by a way out of it.
  func testAPreviewIsOpenedButNothingOutsideIt() throws {
    let fm = FileManager.default
    let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? fm.removeItem(at: root) }
    let previews = root.appendingPathComponent("files/previews")
    for dir in ["files/previews/1/d", "local"] {
      try fm.createDirectory(at: root.appendingPathComponent(dir), withIntermediateDirectories: true)
    }
    for file in ["files/previews/1/d/a.png.jpg", "local/x"] {
      try Data("x".utf8).write(to: root.appendingPathComponent(file))
    }
    try fm.createSymbolicLink(atPath: previews.appendingPathComponent("out").path, withDestinationPath: "../../local/x")
    func opened(_ path: String) -> String? { IosPlugin.fetched(root.path + "/" + path, in: previews)?.lastPathComponent }

    // The directories openFile tries: what was got, and its previews.
    XCTAssertEqual(IosPlugin.gotHere.map { $0.path.hasSuffix("rapp/files/from") || $0.path.hasSuffix("rapp/files/previews") }, [true, true])
    XCTAssertEqual(IosPlugin.gotHere.last?.lastPathComponent, "previews")
    XCTAssertEqual(opened("files/previews/1/d/a.png.jpg"), "a.png.jpg")
    for path in ["files/previews/../x", "files/previews/1/../../../local/x", "files/previews/out", "local/x"] {
      XCTAssertNil(opened(path), path)
    }
  }

}

class WebPreviewTests: XCTestCase {

  private var root: URL!
  private var dir: URL { root.appendingPathComponent("w") }

  /// `w` is the page's directory, with a link that stays in it and two that lead out.
  override func setUpWithError() throws {
    // The web pane's words below are asserted in Chinese; the runner otherwise follows the simulator's language.
    L10n.language = .zh
    let fm = FileManager.default
    root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    for dir in ["w/图 1", "w2"] {
      try fm.createDirectory(at: root.appendingPathComponent(dir), withIntermediateDirectories: true)
    }
    for file in ["w/a.html", "w/图 1/b[1].png", "w2/a.html", "key"] {
      try Data("x".utf8).write(to: root.appendingPathComponent(file))
    }
    for (link, to) in [("in", "图 1/b[1].png"), ("out", "../key"), ("up", "..")] {
      try fm.createSymbolicLink(atPath: root.appendingPathComponent("w/" + link).path, withDestinationPath: to)
    }
  }

  override func tearDown() { try? FileManager.default.removeItem(at: root) }

  func testAPageReadsOnlyFilesOfItsOwnDirectory() throws {
    func allowed(_ text: String) throws -> Bool { WebPreview.allowed(try XCTUnwrap(URL(string: text), text), in: dir) }
    for rest in ["a.html", "a.html?x=1#y", "%E5%9B%BE%201/b%5B1%5D.png", "in"] {
      XCTAssertTrue(try allowed("rapp-copy://page/" + rest), rest)
      XCTAssertFalse(try allowed("rapp-copy://other/" + rest), rest)
    }
    for rest in [
      "../key", "%2e%2e/key", "..%2Fkey", "..%2Fw2%2Fa.html", "out", "up/key", "up/w2/a.html", "", "%E5%9B%BE%201", "none.png",
    ] {
      XCTAssertFalse(try allowed("rapp-copy://page/" + rest), rest)
    }
    XCTAssertFalse(WebPreview.allowed(dir.appendingPathComponent("a.html"), in: dir), "not even its own by file:")
    for url in ["https://a.cn/b.js", "http://a.cn/b.png", "HTTPS://a.cn", "data:text/plain,x", "blob:null/1-2"] {
      XCTAssertTrue(try allowed(url), url)
    }
    for url in ["file:///etc/hosts", "ftp://a.cn/b", "rapp://x", "javascript:1", "about:blank", "tel:1", "a.html"] {
      XCTAssertFalse(try allowed(url), url)
    }
  }

  /// A page as the web view shows it: what it uses, fetches and links to.
  @MainActor func testAPageIsServedItsOwnDirectoryAndNothingElse() async throws {
    let png = UIGraphicsImageRenderer(size: CGSize(width: 5, height: 5)).pngData { _ in }
    let gbk = Data([0xd6, 0xd0, 0xce, 0xc4])  // 中文
    let big = Data((0..<3_000_000).map { UInt8(truncatingIfNeeded: $0 % 251) })
    let texts: [String: String] = [
      "w/页 100%.html": "<!doctype html><p id=p>开始", "w/图 1/c.html": "<p id=q>inner", "w/d.json": "012345",
      "w/s.js": "window.beside = 1", "w/m.mjs": "export default 7", "key.js": "window.outside = 1",
      "w/u.js": "'中'", "w/u.css": "/* 中 */", "w/u.svg": "<svg/>", "w/ascii.html": "<meta charset='gb2312'>a",
      "w/8.html": "<META http-equiv=x content='a; charset=UTF-8'>中",
    ]
    let others: [String: Data] = [
      "w/图 1/b.png": png, "w/50%.png": png, "w/图 5%.png": png, "key.png": png, "w/big.bin": big, "w/x.wasm": Data([0, 0x61]),
      "w/g.html": Data("<meta charset=gbk><p id=g>".utf8) + gbk, "w/g.js": gbk,
    ]
    for (path, data) in others.merging(texts.mapValues { Data($0.utf8) }, uniquingKeysWith: { a, _ in a }) {
      try data.write(to: root.appendingPathComponent(path))
    }
    try FileManager.default.createSymbolicLink(
      atPath: root.appendingPathComponent("w/out.png").path, withDestinationPath: "../key.png")
    let outside = try XCTUnwrap(IosPlugin.fetched(root.path + "/key.png", in: root)).deletingLastPathComponent().absoluteString
    let pane = CopyPane(try XCTUnwrap(IosPlugin.fetched(root.path + "/w/页 100%.html", in: root)))
    var addresses = [String]()
    pane.told = { name, more in if name == "pageUrl" { addresses.append(more["url"] as? String ?? "") } }
    let web = pane.web
    func js(_ body: String, _ args: [String: Any] = [:]) async throws -> Any? {
      try await web.callAsyncJavaScript(body, arguments: args, contentWorld: .page)
    }
    func shows(_ id: String) async throws {
      for _ in 0..<200 {
        if try await js("return !!document.getElementById(id)", ["id": id]) as? Bool == true { return }
        try await Task.sleep(nanoseconds: 50_000_000)
      }
      XCTFail("no \(id)")
    }
    func loads(_ tag: String, _ src: String) async throws -> Bool? {
      try await js(
        """
        return await new Promise(done => {
          const e = document.createElement(tag)
          e.onload = () => done(true)
          e.onerror = () => done(false)
          e.src = src
          document.body.append(e)
        })
        """, ["tag": tag, "src": src]) as? Bool
    }
    func get(_ src: String, range: String? = nil) async throws -> [String] {
      try await js(
        """
        try {
          const r = await fetch(src, range ? {headers: {Range: range}} : {})
          return [String(r.status), r.headers.get('content-type') ?? '', r.headers.get('content-range') ?? '', await r.text()]
        } catch (e) { return ['failed'] }
        """, ["src": src, "range": range ?? ""]) as? [String] ?? []
    }
    try await shows("p")
    let text = try await js("return document.getElementById('p').textContent") as? String
    XCTAssertEqual(text, "开始")

    for src in ["图 1/b.png", "%E5%9B%BE%201/b.png?v=1#x", "50%25.png", "50%.png", "图 5%.png", "图%205%25.png"] {
      let ok = try await loads("img", src)
      XCTAssertEqual(ok, true, src)
    }
    for src in ["../key.png", "..%2Fkey.png", "%2e%2e/key.png", "out.png", "up/key.png", outside + "key.png", outside + "w/50%25.png"] {
      let ok = try await loads("img", src)
      XCTAssertEqual(ok, false, src)
    }
    for (src, want) in [("s.js?v=2", true), ("../key.js", false), ("..%2Fkey.js", false), ("up/key.js", false), (outside + "key.js", false)] {
      let ok = try await loads("script", src)
      XCTAssertEqual(ok, want, src)
    }
    let ran = try await js("return [window.beside ?? 0, window.outside ?? 0, (await import('./m.mjs')).default]") as? [Int]
    XCTAssertEqual(ran, [1, 0, 7])

    let utf8 = "; charset=utf-8"
    let types: [String: String] = [
      "x.wasm": "application/wasm", "50%25.png": "image/png", "g.html": "text/html", "ascii.html": "text/html", "g.js": "text/javascript",
      "8.html": "text/html" + utf8, "u.js": "text/javascript" + utf8, "u.css": "text/css" + utf8, "u.svg": "image/svg+xml" + utf8,
    ]
    for (src, want) in types {
      let got = try await get(src)
      XCTAssertEqual(got.dropFirst().first, want, src)
    }
    for (src, range, want) in [
      ("d.json", nil, ["200", "application/json" + utf8, "", "012345"]),
      ("d.json", "bytes=2-3", ["206", "application/json" + utf8, "bytes 2-3/6", "23"]),
      ("d.json", "bytes=4-99", ["206", "application/json" + utf8, "bytes 4-5/6", "45"]),
      ("d.json", "bytes=-2", ["206", "application/json" + utf8, "bytes 4-5/6", "45"]),
      ("d.json", "bytes=6-", ["416", "", "bytes */6", ""]),
      ("none.json", nil, ["404", "", "", ""]), ("out.png", nil, ["403", "", "", ""]), ("..%2Fkey", nil, ["403", "", "", ""]),
      ("..%2Fnone", nil, ["403", "", "", ""]), (outside + "key", nil, ["failed"]),
    ] as [(String, String?, [String])] {
      let got = try await get(src, range: range)
      XCTAssertEqual(got, want, "\(src) \(range ?? "")")
    }
    // Broken off at any point: nothing more may be sent for it.
    let size = try await js(
      """
      for (let i = 0; i < 30; i++) {
        const stop = new AbortController()
        const r = fetch('big.bin', {signal: stop.signal}).then(r => r.arrayBuffer()).catch(() => {})
        await new Promise(r => setTimeout(r, i % 6))
        stop.abort()
        await r
      }
      const b = new Uint8Array(await (await fetch('big.bin')).arrayBuffer())
      return b.every((x, i) => x == i % 251) ? b.length : -1
      """) as? Int
    XCTAssertEqual(size, big.count)

    _ = try await js("location.href = '图 1/c.html?x=1#y'")
    try await shows("q")
    let at = try await js("return location.search + location.hash") as? String
    XCTAssertEqual(at, "?x=1#y")
    _ = try await js("location.href = '../g.html'")
    try await shows("g")
    let own = try await js("return document.getElementById('g').textContent") as? String
    XCTAssertEqual(own, "中文")
    _ = try await js("location.href = '页 100%25.html'")
    try await shows("p")
    for how in ["location.href = url", "open(url)", "Object.assign(document.createElement('a'), {href: url}).click()"] {
      _ = try await js(how, ["url": "https://example.com/"])
    }
    for url in ["../key", outside + "key.js", outside + "w/a.html"] { _ = try await js("location.href = url", ["url": url]) }
    try await Task.sleep(nanoseconds: 500_000_000)
    try await shows("p")
    XCTAssertEqual(addresses, [], "nobody tapped")
  }

  /// The page's process ended, for its memory maybe: it is loaded again; when it ends again the app is told, once.
  @MainActor func testAPageWhoseProcessEndsTwiceFails() throws {
    let copy = CopyPane(dir.appendingPathComponent("a.html"))
    let web = WebPane(URL(string: "https://e.test/")!)
    web.web.stopLoading()  // no lookup of e.test
    var told = [String]()
    copy.told = { name, _ in if name == "pageFailed" { told.append("copy") } }
    web.told = { name, _ in if name == "pageFailed" { told.append("web") } }
    copy.webViewWebContentProcessDidTerminate(copy.web)
    web.webViewWebContentProcessDidTerminate(web.web)
    web.web.stopLoading()
    XCTAssertEqual(told, [], "loaded again")
    copy.webViewWebContentProcessDidTerminate(copy.web)
    web.webViewWebContentProcessDidTerminate(web.web)
    XCTAssertEqual(told, ["copy", "web"])
  }

  /// A page that could not be opened leaves the address it was going to in the bar: the web view, which forgets it, does not
  /// say it is nowhere.
  @MainActor func testAPageThatFailsKeepsItsAddress() async throws {
    let pane = WebPane(URL(string: "http://127.0.0.1:9/")!)  // refused at once
    var states = [String]()
    var said = [String]()
    pane.told = { name, more in
      if name == "webState" { states.append(more["url"] as? String ?? "?") }
      if name == "webTell" { said.append(more["text"] as? String ?? "?") }
    }
    let failed = expectation(description: "failed")
    let watch = pane.web.observe(\.isLoading) { web, _ in if !web.isLoading { failed.fulfill() } }
    await fulfillment(of: [failed], timeout: 10)
    watch.invalidate()
    try await Task.sleep(nanoseconds: 300_000_000)  // what the web view says after
    XCTAssertFalse(states.contains(""), "\(states)")
    XCTAssertEqual(said, ["打不开这个网页"], "the person is told")
  }

  /// A page taken off the stack (the 20-page cap, 完成, 返回) is let go by Flutter: nothing else of the app holds on to it, its
  /// web view goes with it (built-in browser spec §16 item 8).
  @MainActor func testAPageLetGoTakesItsWebViewWithIt() async throws {
    let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
    weak var copyWeb: WKWebView?
    weak var webWeb: WKWebView?
    weak var readerWeb: WKWebView?
    do {
      let file = dir.appendingPathComponent("a.html")
      let panes: [FlutterPlatformView] = [
        CopyPane(file), WebPane(URL(string: "https://e.test/")!), ReaderPane(file, doc: "{}", theme: "{}", pages: AppPages(root: nil)),
      ]
      for pane in panes { window.addSubview(pane.view()) }
      copyWeb = (panes[0] as? CopyPane)?.web
      webWeb = (panes[1] as? WebPane)?.web
      webWeb?.stopLoading()  // no lookup of e.test
      readerWeb = (panes[2] as? ReaderPane)?.web
      try await Task.sleep(nanoseconds: 300_000_000)  // loading
      for pane in panes { pane.view().removeFromSuperview() }
    }
    for _ in 0..<40 where copyWeb != nil || webWeb != nil || readerWeb != nil {
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTAssertNil(copyWeb, "copy page")
    XCTAssertNil(webWeb, "web page")
    XCTAssertNil(readerWeb, "reader")
  }

  /// Media plays as a page asks, in every web view of the app: on its own and in the page (JetKVM's screen is a
  /// `<video autoplay muted playsinline>`; refused, it says "Autoplay permissions required" and covers itself).
  @MainActor func testEveryWebViewPlaysMediaOnItsOwnInThePage() throws {
    let file = dir.appendingPathComponent("a.html")
    let copy = CopyPane(file)
    let web = WebPane(URL(string: "https://e.test/")!)
    web.web.stopLoading()  // no lookup of e.test
    let reader = ReaderPane(file, doc: "{}", theme: "{}", pages: AppPages(root: nil))
    let canvas = CanvasWeb(id: "t", root: CanvasPlugin.bundled, tapped: { false }, holding: { false }, tookHold: {}) { _ in }
    let views: [(String, WKWebView)] = [("copy", copy.web), ("web", web.web), ("reader", reader.web), ("canvas", canvas.web)]
    for (name, view) in views {
      XCTAssertEqual(view.configuration.mediaTypesRequiringUserActionForPlayback, [], name)
      XCTAssertTrue(view.configuration.allowsInlineMediaPlayback, name)
    }
  }

  /// A page that starts a muted video and a sound itself, with no tap, has them play, the video in the page; a web view as
  /// WebKit makes it by default refuses the video (what JetKVM met).
  @MainActor func testAPageStartsAMutedVideoAndASoundWithoutATap() async throws {
    try Data(Self.autoplay.utf8).write(to: dir.appendingPathComponent("v.html"))
    let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
    let pane = CopyPane(dir.appendingPathComponent("v.html"))
    let plain = WKWebView(frame: .zero, configuration: WKWebViewConfiguration())
    plain.loadHTMLString(Self.autoplay, baseURL: nil)
    for view in [pane.web, plain] {
      view.frame = window.bounds
      window.addSubview(view)
    }
    defer { for view in [pane.web, plain] { view.removeFromSuperview() } }
    func played(_ view: WKWebView) async throws -> [String] {
      for _ in 0..<200 {
        let got = try? await view.callAsyncJavaScript(
          "return window.played ? await window.played : null", arguments: [:], contentWorld: .page)
        if let got = got as? [String] { return got }
        try await Task.sleep(nanoseconds: 50_000_000)
      }
      XCTFail("the page never tried")
      return []
    }
    let ours = try await played(pane.web)
    XCTAssertEqual(ours, ["played", "inline", "played"], "video, where, sound")
    let theirs = try await played(plain)
    XCTAssertEqual(theirs.first, "NotAllowedError", "WebKit's default asks for a tap: \(theirs)")
  }

  /// A web page at http://localhost:28007/ (as a page lent a port is), its text from the test: no server, no network.
  @MainActor private func dialogPage() async throws -> WebPane {
    let pane = WebPane(URL(string: "https://e.test/")!)
    pane.web.stopLoading()  // no lookup of e.test
    pane.web.loadHTMLString("<!doctype html><p>dialogs</p>", baseURL: URL(string: "http://localhost:28007/")!)
    for _ in 0..<200 {
      let host = try? await pane.web.evaluateJavaScript("document.readyState == 'complete' ? location.host : ''") as? String
      if host == "localhost:28007" { return pane }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTFail("the page never came")
    return pane
  }

  /// What [script] gives in [pane]'s page, as JSON; [asked] hears the dialog it brings up, if one comes up.
  @MainActor private func run(_ script: String, in pane: WebPane, asked: (WebDialogs) -> Void = { _ in }) async throws -> String? {
    var got: Result<Any, Error>?
    pane.web.callAsyncJavaScript("return JSON.stringify(\(script))", arguments: [:], in: nil, in: .page) { got = $0 }
    for _ in 0..<200 where got == nil && pane.dialogs.shown == nil { try await Task.sleep(nanoseconds: 20_000_000) }
    if pane.dialogs.shown != nil { asked(pane.dialogs) }
    for _ in 0..<200 where got == nil { try await Task.sleep(nanoseconds: 20_000_000) }
    return try XCTUnwrap(got, "the page never answered").get() as? String
  }

  /// A page that is not on screen (taken off the stack, or under another page) gets WebKit's own answers at once, as before:
  /// nothing comes up, and WebKit, which stops the app when a dialog is answered twice or never, hears each once.
  @MainActor func testAPageOffScreenHasItsDialogsAnsweredAtOnce() async throws {
    let pane = try await dialogPage()
    var shown = 0
    pane.dialogs.show = { _, _ in shown += 1; return true }
    let got = try await run("[typeof alert('a'), confirm('c'), prompt('p', 'd')]", in: pane)
    XCTAssertEqual(got, #"["undefined",false,null]"#)
    XCTAssertEqual(shown, 0, "nothing came up")
  }

  /// A page on screen asks the person (JetKVM asks to confirm a restart): titled with its host and port, the page's words
  /// under it, the app's buttons. What the person answers is what the page hears, once: a second answer is not heard.
  @MainActor func testADialogIsAskedOverThePageAndAnsweredOnce() async throws {
    let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
    let pane = try await dialogPage()
    pane.web.frame = window.bounds
    window.addSubview(pane.web)
    defer { pane.web.removeFromSuperview() }
    var clock: TimeInterval = 0
    pane.dialogs.now = { clock }  // the person takes their time
    var shown = [(title: String?, message: String?, buttons: [String], field: String?)]()
    pane.dialogs.show = { controller, web in
      XCTAssertTrue(web === pane.web)
      shown.append((controller.title, controller.message, controller.actions.map { $0.title ?? "" }, controller.textFields?.first?.text))
      return true
    }
    func answer(_ ok: Bool, typing: String? = nil) -> (WebDialogs) -> Void {
      { dialogs in
        if let typing { dialogs.shown?.textFields?.first?.text = typing }
        dialogs.answer(ok)
        dialogs.answer(!ok)
        clock += 10
      }
    }
    let alerted = try await run("typeof alert('它说了一句')", in: pane, asked: answer(true))
    XCTAssertEqual(alerted, #""undefined""#)
    let restart = try await run("confirm('重启？')", in: pane, asked: answer(true))
    XCTAssertEqual(restart, "true")
    let stay = try await run("confirm('断开？')", in: pane, asked: answer(false))
    XCTAssertEqual(stay, "false")
    let typed = try await run("prompt('名字', '默认')", in: pane, asked: answer(true, typing: "改了"))
    XCTAssertEqual(typed, #""改了""#)
    let kept = try await run("prompt('名字', '默认')", in: pane, asked: answer(true))
    XCTAssertEqual(kept, #""默认""#, "what was in the field")
    let none = try await run("prompt('名字')", in: pane, asked: answer(false, typing: "不要"))
    XCTAssertEqual(none, "null")
    XCTAssertEqual(shown.map(\.title), Array(repeating: "localhost:28007", count: 6))
    XCTAssertEqual(shown.map(\.message), ["它说了一句", "重启？", "断开？", "名字", "名字", "名字"])
    XCTAssertEqual(shown.map(\.buttons), [["好"]] + Array(repeating: ["取消", "好"], count: 5))
    XCTAssertEqual(shown.map(\.field), [nil, nil, nil, "默认", "默认", ""])
    XCTAssertNil(pane.dialogs.shown)
  }

  /// A dialog up when the page goes is answered as if cancelled; one that cannot be put up (no window to put it in) too.
  @MainActor func testADialogLeftOpenIsCancelled() async throws {
    let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
    let pane = try await dialogPage()
    window.addSubview(pane.web)
    defer { pane.web.removeFromSuperview() }
    pane.dialogs.show = { _, _ in true }
    let closed = try await run("confirm('重启？')", in: pane) { $0.close(); $0.close() }
    XCTAssertEqual(closed, "false")
    pane.dialogs.show = { _, _ in false }
    let refused = try await run("[confirm('重启？'), prompt('名字', '默认')]", in: pane)
    XCTAssertEqual(refused, "[false,null]")
  }

  /// A page that asks again right after each answer could ask for ever: from the fourth in a row on, it is answered at
  /// once. One that asks after a while is not counted with them; a new page asks afresh.
  func testAPageThatAsksRightAfterEachAnswerIsAnsweredAtOnce() {
    var gate = DialogGate()
    XCTAssertTrue(gate.mayAsk(at: 0))
    gate.answered(at: 2)
    XCTAssertTrue(gate.mayAsk(at: 5), "a while after")
    gate.answered(at: 5.5)
    for at in [5.6, 5.7, 5.8] {
      XCTAssertTrue(gate.mayAsk(at: at), "\(at)")
      gate.answered(at: at + 0.05)
    }
    XCTAssertFalse(gate.mayAsk(at: 5.9), "the fourth in a row")
    XCTAssertFalse(gate.mayAsk(at: 100), "nor later, on this page")
    gate = DialogGate()
    XCTAssertTrue(gate.mayAsk(at: 101), "a new page")
  }

  /// A dialog is titled with the host of the page that asks, its port when it has one.
  func testADialogIsTitledWithTheHost() {
    XCTAssertEqual(WebDialogs.host("localhost", port: 28007), "localhost:28007")
    XCTAssertEqual(WebDialogs.host("e.test", port: 0), "e.test")
    XCTAssertEqual(WebDialogs.host("::1", port: 8080), "[::1]:8080")
    XCTAssertNil(WebDialogs.host("", port: 0), "a page of its own text, without a base")
  }

  /// A page that, as it loads, plays a muted `<video autoplay playsinline>` and an `<audio>` of a second of silence made
  /// in the page (no file, no network): `window.played` is [the video's play(), whether it is in the page, the sound's].
  private static let autoplay = """
    <!doctype html><video id=v autoplay muted playsinline></video><audio id=a></audio><script>
    const n = 8000, b = new ArrayBuffer(44 + n * 2), d = new DataView(b)
    const s = (o, t) => [...t].forEach((c, i) => d.setUint8(o + i, c.charCodeAt(0)))
    s(0, 'RIFF'); d.setUint32(4, 36 + n * 2, true); s(8, 'WAVE'); s(12, 'fmt '); d.setUint32(16, 16, true)
    d.setUint16(20, 1, true); d.setUint16(22, 1, true); d.setUint32(24, 8000, true); d.setUint32(28, 16000, true)
    d.setUint16(32, 2, true); d.setUint16(34, 16, true); s(36, 'data'); d.setUint32(40, n * 2, true)
    const src = URL.createObjectURL(new Blob([b], {type: 'audio/wav'}))
    const v = document.getElementById('v'), a = document.getElementById('a')
    v.src = src; a.src = src
    const play = e => e.play().then(() => 'played', x => x.name)
    window.played = play(v).then(async video => [video, v.webkitDisplayingFullscreen ? 'full screen' : 'inline', await play(a)])
    </script>
    """
}

class AttachPickerTests: XCTestCase {

  private var root: URL!

  override func setUpWithError() throws {
    root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
  }

  override func tearDown() { try? FileManager.default.removeItem(at: root) }

  /// 40 x 20 pixels as stored, the left half red and the right one blue, with EXIF `orientation`.
  private func image(_ type: UTType, orientation: Int) throws -> Data {
    let c = try XCTUnwrap(CGContext(
      data: nil, width: 40, height: 20, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    c.setFillColor(red: 1, green: 0, blue: 0, alpha: 1)
    c.fill(CGRect(x: 0, y: 0, width: 20, height: 20))
    c.setFillColor(red: 0, green: 0, blue: 1, alpha: 1)
    c.fill(CGRect(x: 20, y: 0, width: 20, height: 20))
    let out = NSMutableData()
    guard let to = CGImageDestinationCreateWithData(out, type.identifier as CFString, 1, nil) else {
      throw XCTSkip("no encoder for \(type)")
    }
    CGImageDestinationAddImage(to, try XCTUnwrap(c.makeImage()), [kCGImagePropertyOrientation: orientation] as CFDictionary)
    guard CGImageDestinationFinalize(to) else { throw XCTSkip("no encoder for \(type)") }
    return out as Data
  }

  /// Its type, its size as stored, and whether the top of what is stored is red: upright without its orientation.
  private func look(_ data: Data) throws -> (type: String, w: Int, h: Int, redOnTop: Bool) {
    let source = try XCTUnwrap(CGImageSourceCreateWithData(data as CFData, nil))
    let image = try XCTUnwrap(CGImageSourceCreateImageAtIndex(source, 0, nil))
    var px = [UInt8](repeating: 0, count: 4)
    let c = try XCTUnwrap(CGContext(
      data: &px, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB(),
      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    let top = try XCTUnwrap(image.cropping(to: CGRect(x: image.width / 2, y: image.height / 8, width: 1, height: 1)))
    c.draw(top, in: CGRect(x: 0, y: 0, width: 1, height: 1))
    return (CGImageSourceGetType(source)! as String, image.width, image.height, px[0] > 180 && px[2] < 80)
  }

  func testAHEICBecomesAnUprightJPEGOfTheSameSize() throws {
    // 6: to be turned clockwise, so the left is the top.
    let file = root.appendingPathComponent("IMG_0001.HEIC")
    try image(.heic, orientation: 6).write(to: file)
    let shown = try XCTUnwrap(UIImage(contentsOfFile: file.path)).size
    XCTAssertEqual(shown, CGSize(width: 20, height: 40))

    let made = try XCTUnwrap(AttachPicker.jpeg(from: file))
    XCTAssertEqual(made.lastPathComponent, "IMG_0001.jpg")
    XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: root.path), ["IMG_0001.jpg"])
    XCTAssertEqual(UIImage(contentsOfFile: made.path)?.size, shown)
    let now = try look(Data(contentsOf: made))
    XCTAssertEqual([now.w, now.h], [20, 40])
    XCTAssertEqual(now.type, UTType.jpeg.identifier)
    XCTAssertTrue(now.redOnTop)

    let text = root.appendingPathComponent("a.heic")
    try Data("x".utf8).write(to: text)
    XCTAssertNil(AttachPicker.jpeg(from: text))
  }

  func testAPhotoTakenAndAnImageOnTheClipboardAreUpright() throws {
    let turned = try image(.jpeg, orientation: 6)
    let photo = try look(AttachPicker.jpeg(from: XCTUnwrap(UIImage(data: turned))))
    XCTAssertEqual([photo.w, photo.h], [20, 40])
    XCTAssertTrue(photo.redOnTop)
    // A photo stays a JPEG, or becomes one; what is neither goes as a PNG.
    for (from, to) in [(UTType.jpeg, UTType.jpeg), (.heic, .jpeg), (.tiff, .png)] {
      let (data, type) = try XCTUnwrap(AttachPicker.pasted(image(from, orientation: 6)))
      let now = try look(data)
      XCTAssertEqual([now.w, now.h], [20, 40], "\(from)")
      XCTAssertEqual([type.identifier, now.type], [to.identifier, to.identifier])
      XCTAssertTrue(now.redOnTop, "\(from)")
    }
    for type in [UTType.png, .jpeg] {
      let own = try image(type, orientation: 1)
      XCTAssertEqual(AttachPicker.pasted(own)?.0, own)
      XCTAssertEqual(AttachPicker.pasted(own)?.1, type)
    }
    XCTAssertNil(AttachPicker.pasted(Data("x".utf8)))
  }

  func testNames() {
    for (suggested, type, want) in [
      ("IMG_0001", UTType.jpeg, "IMG_0001.jpg"), ("IMG_0001.HEIC", .jpeg, "IMG_0001.jpg"), ("a.jpeg", .jpeg, "a.jpeg"),
      ("IMG_2", .quickTimeMovie, "IMG_2.mov"), ("v1.2", .png, "v1.2.png"), ("a/b", .pdf, "a_b.pdf"), ("报告.pdf", .pdf, "报告.pdf"),
    ] {
      XCTAssertEqual(AttachPicker.name(suggested, type), want)
    }
    XCTAssertEqual(AttachPicker.name("Makefile", nil), "Makefile")
    for none in [nil, "", " ", ".", ".."] {
      XCTAssertNotNil(
        AttachPicker.name(none, .jpeg).range(of: #"^photo-\d{8}-\d{6}\.jpg$"#, options: .regularExpression), none ?? "nil")
    }
  }

  func testWhichRepresentationIsCopied() {
    for (ids, want) in [
      (["public.heic", "public.jpeg"], "public.jpeg"), (["public.heic"], "public.heic"),
      (["com.apple.quicktime-movie", "public.heic"], "public.heic"), (["com.apple.quicktime-movie"], "com.apple.quicktime-movie"),
      (["public.file-url", "com.adobe.pdf", "public.png"], "com.adobe.pdf"), (["public.file-url"], nil), (["public.url"], nil), ([], nil),
    ] as [([String], String?)] {
      XCTAssertEqual(AttachPicker.representation(ids), want, "\(ids)")
    }
  }

  func testWhatIsTakenOfAClipboard() {
    let text = "public.utf8-plain-text"
    for (items, hasText, want) in [
      ([], false, .nothing), ([[text]], true, .text), ([["public.url"]], true, .text), ([["public.png", text]], true, .image),
      ([["public.heic"]], false, .image), ([["public.jpeg"], ["public.jpeg"]], false, .files),
      ([["public.file-url", "public.png"]], false, .files), ([["public.file-url", text]], true, .files),
      ([["com.adobe.pdf"]], false, .files), ([["public.file-url"]], false, .nothing),
    ] as [([[String]], Bool, AttachPicker.Held)] {
      XCTAssertEqual(AttachPicker.held(items, text: hasText), want, "\(items)")
    }
  }

  private func provider(_ name: String, _ type: UTType, _ data: Data?) -> NSItemProvider {
    let p = NSItemProvider()
    p.suggestedName = name
    p.registerDataRepresentation(forTypeIdentifier: type.identifier, visibility: .all) { done in
      // The first is the last to come.
      DispatchQueue.global().asyncAfter(deadline: .now() + (name == "1" ? 0.3 : 0)) {
        done(data, data == nil ? CocoaError(.fileReadUnknown) : nil)
      }
      return nil
    }
    return p
  }

  func testACopyOfTheSystemsGoesAlsoWhenItIsRefused() throws {
    AttachPicker.limit = 4
    defer { AttachPicker.limit = 256 * 1024 * 1024 }
    var file: URL { root.appendingPathComponent("a.bin") }  // a URL keeps the size it once read
    func there() -> Bool { FileManager.default.fileExists(atPath: file.path) }
    try Data(count: 5).write(to: file)
    XCTAssertEqual(AttachPicker.copy(file, named: "a.bin"), .tooBig)
    XCTAssertTrue(there(), "not ours to delete")
    XCTAssertEqual(AttachPicker.copy(file, named: "a.bin", move: true), .tooBig)
    XCTAssertFalse(there())
    try Data(count: 4).write(to: file)
    XCTAssertEqual(AttachPicker.copy(file, named: "none/a.bin", move: true), .failed)
    XCTAssertFalse(there())
    try Data(count: 4).write(to: file)
    guard case .file(let moved) = AttachPicker.copy(file, named: "a.bin", move: true) else { return XCTFail("not moved") }
    try FileManager.default.removeItem(at: moved.deletingLastPathComponent())
    XCTAssertFalse(there())
  }

  func testFilesOnAClipboardAreCountedAndAnnounced() {
    AttachPicker.limit = 4
    defer { AttachPicker.limit = 256 * 1024 * 1024 }
    for (items, want, names) in [
      ([provider("a", .pdf, Data(count: 5))], [0, 1], []),
      ([provider("a", .pdf, Data(count: 4)), provider("b", .pdf, nil)], [1, 0], ["a.pdf"]),
    ] as [([NSItemProvider], [Int], [String])] {
      let read = expectation(description: "read")
      var told = 0
      AttachPicker.clip(items, hasText: false, text: { nil }, coming: { told += 1 }) {
        guard case .files(let got) = $0 else { return XCTFail("\($0)") }
        XCTAssertEqual([got.failed, got.tooBig], want)
        XCTAssertEqual(got.paths.map { ($0 as NSString).lastPathComponent }, names)
        got.paths.forEach { try? FileManager.default.removeItem(at: URL(fileURLWithPath: $0).deletingLastPathComponent()) }
        read.fulfill()
      }
      wait(for: [read], timeout: 10)
      XCTAssertEqual(told, 1)
    }
    let read = expectation(description: "text")
    AttachPicker.clip([provider("", .utf8PlainText, Data("x".utf8))], hasText: true, text: { "x" }, coming: { XCTFail("text") }) {
      guard case .text("x") = $0 else { return XCTFail("\($0)") }
      read.fulfill()
    }
    wait(for: [read], timeout: 10)
  }

  func testWhatWasPickedIsCopiedInOrderAndAFailureLosesNoOther() throws {
    AttachPicker.limit = 5000
    defer { AttachPicker.limit = 256 * 1024 * 1024 }
    let heic = try image(.heic, orientation: 1)
    let loaded = expectation(description: "loaded")
    var got = AttachPicker.Picked()
    AttachPicker.load([
      provider("1", .png, Data("one".utf8)), provider("2", .jpeg, nil), provider("3", .heic, heic),
      provider("4", .mpeg4Movie, Data(count: 5001)), provider("5", .mpeg4Movie, Data("five".utf8)), NSItemProvider(),
    ]) {
      got = $0
      loaded.fulfill()
    }
    wait(for: [loaded], timeout: 10)
    defer { got.paths.forEach { try? FileManager.default.removeItem(at: URL(fileURLWithPath: $0).deletingLastPathComponent()) } }
    XCTAssertEqual(got.paths.map { ($0 as NSString).lastPathComponent }, ["1.png", "3.jpg", "5.mp4"])
    XCTAssertEqual([got.failed, got.tooBig], [2, 1])
    guard let first = got.paths.first else { return }
    XCTAssertEqual(try String(contentsOfFile: first, encoding: .utf8), "one")
    XCTAssertEqual(Set(got.paths.map { ($0 as NSString).deletingLastPathComponent }).count, 3, "each alone")
  }

}

/// The reader (built-in browser spec §4.4, §5.1): what it may load and where its links go.
class ReaderTests: XCTestCase {

  private var root: URL!
  private var dir: URL { root.appendingPathComponent("w") }
  /// gui/assets/pages/reader of this checkout: the simulator reads the Mac's disk.
  private let shipped = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    .appendingPathComponent("../../assets/pages/reader").standardizedFileURL

  override func setUpWithError() throws {
    let fm = FileManager.default
    root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    for dir in ["w/图 1", "w2"] {
      try fm.createDirectory(at: root.appendingPathComponent(dir), withIntermediateDirectories: true)
    }
    let png = UIGraphicsImageRenderer(size: CGSize(width: 4, height: 4)).pngData { _ in }
    for (file, data) in [
      ("w/a.md", Data("# x".utf8)), ("w/图 1/b.png", png), ("w/s.js", Data("window.beside = 1".utf8)),
      ("w/p.html", Data("<p>".utf8)), ("w2/c.png", png),
    ] {
      try data.write(to: root.appendingPathComponent(file))
    }
  }

  override func tearDown() { try? FileManager.default.removeItem(at: root) }

  private func decide(
    _ text: String, kind: WebPreview.Kind = .reader, mainFrame: Bool = true, tapped: Bool = true, holding: Bool = false
  ) throws -> WebPreview.Decision {
    WebPreview.decide(
      try XCTUnwrap(URL(string: text), text), kind: kind, mainFrame: mainFrame, tapped: tapped, holding: holding, dir: dir)
  }

  func testTheReaderGoesWhereTheTableOfSection44Says() throws {
    XCTAssertEqual(try decide("rapp-app://reader/index.html"), .allow)
    XCTAssertEqual(try decide("rapp-app://reader/index.html#x", tapped: false), .allow)
    XCTAssertEqual(try decide("rapp-app://reader/reader.js"), .cancel)
    XCTAssertEqual(try decide("rapp-app://other/index.html"), .cancel)
    XCTAssertEqual(try decide("https://e.test/a"), .web(URL(string: "https://e.test/a")!))
    XCTAssertEqual(try decide("https://e.test/a", tapped: false), .cancel, "a script went there by itself")
    XCTAssertEqual(try decide("rapp-copy://page/sub/%E5%9B%BE.md"), .open(rel: "sub/%E5%9B%BE.md"))
    XCTAssertEqual(try decide("rapp-copy://page/a.md", tapped: false), .cancel)
    XCTAssertEqual(try decide("rapp-copy://page/"), .cancel)
    XCTAssertEqual(try decide("rapp-copy://page/..%2Fkey"), .cancel)
    XCTAssertEqual(try decide("rapp-copy://other/a.md"), .cancel)
    // The page asks the app for nothing, tapped or not: the bar over it is the app's (reader-toolbar spec §4.3).
    XCTAssertEqual(try decide("rapp-do:ask-card"), .cancel)
    XCTAssertEqual(try decide("rapp-do:ask-card", tapped: false), .cancel)
    XCTAssertEqual(try decide("rapp-do:run"), .cancel)
    for url in ["file:///etc/hosts", "javascript:1", "about:blank", "data:text/html,x", "tel:1", "rapp://x"] {
      XCTAssertEqual(try decide(url), .cancel, url)
    }
    for url in ["rapp-app://reader/index.html", "rapp-copy://page/a.md", "https://e.test", "about:blank"] {
      XCTAssertEqual(try decide(url, mainFrame: false), .cancel, "no frames: \(url)")
    }
  }

  func testACopyPageGoesWhereItDidAndTakesNoAction() throws {
    XCTAssertEqual(try decide("rapp-do:ask-card", kind: .copy), .cancel)
    XCTAssertEqual(try decide("rapp-copy://page/p.html", kind: .copy), .allow)
    XCTAssertEqual(try decide("rapp-copy://page/../w2/c.png", kind: .copy), .cancel)
    XCTAssertEqual(try decide("https://e.test", kind: .copy), .web(URL(string: "https://e.test")!))
    XCTAssertEqual(try decide("https://e.test", kind: .copy, tapped: false), .cancel)
    XCTAssertEqual(try decide("https://e.test/f", kind: .copy, mainFrame: false), .allow)
    XCTAssertEqual(try decide("about:srcdoc", kind: .copy, mainFrame: false), .allow)
    XCTAssertEqual(try decide("rapp-app://reader/index.html", kind: .copy), .cancel)
  }

  /// A web page goes anywhere on the web, in itself, script or not; and nowhere else (built-in browser spec §4.4).
  func testAWebPageGoesAnywhereOnTheWebAndNowhereElse() throws {
    XCTAssertEqual(try decide("https://e.test/a", kind: .web, tapped: false), .allow)
    XCTAssertEqual(try decide("HTTP://e.test", kind: .web, tapped: false), .allow)
    XCTAssertEqual(try decide("http://e.test", kind: .web, mainFrame: false, tapped: false), .allow)
    for url in ["about:blank", "about:srcdoc", "data:text/html,x", "blob:https://e.test/1-2"] {
      XCTAssertEqual(try decide(url, kind: .web, mainFrame: false), .allow, "a frame: \(url)")
      XCTAssertEqual(try decide(url, kind: .web), .cancel, url)
    }
    for url in [
      "file:///etc/hosts", "rapp-copy://page/a.html", "rapp-app://reader/index.html", "rapp-do:ask-card", "weixin://x", "tel:1",
      "javascript:1",
    ] {
      XCTAssertEqual(try decide(url, kind: .web), .cancel, url)
      XCTAssertEqual(try decide(url, kind: .web, mainFrame: false), .cancel, "a frame: \(url)")
    }
  }

  /// The web pages keep their logins in the default store; the pages of files see none of it and leave nothing (§4.2).
  @MainActor func testTheTwoStoresAreApart() throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/p.html", in: root))
    let pane = WebPane(URL(string: "https://e.test/")!)
    pane.web.stopLoading()  // no lookup of e.test
    let web = pane.web.configuration.websiteDataStore
    XCTAssertTrue(web === WKWebsiteDataStore.default())
    XCTAssertTrue(web.isPersistent)
    XCTAssertFalse(CopyPane(file).web.configuration.websiteDataStore.isPersistent)
    let reader = ReaderPane(file, doc: "{}", theme: "{}", pages: AppPages(root: shipped))
    XCTAssertFalse(reader.web.configuration.websiteDataStore.isPersistent)
  }

  /// A navigation as WebKit asks about it, of the main frame of a page.
  private final class Navigation: WKNavigationAction {
    private let url: URL
    init(_ url: URL) {
      self.url = url
      super.init()
    }
    override var request: URLRequest { URLRequest(url: url) }
    override var targetFrame: WKFrameInfo? { nil }
  }

  /// What a page of a file says to the app ([told]), and what WebKit is answered, when it goes to [url].
  @MainActor private func follow(_ url: String, tapped: Bool, in pane: NSObject, told: inout [String: String]) throws
    -> WKNavigationActionPolicy?
  {
    var said = [String: String]()
    var policy: WKNavigationActionPolicy?
    let action = Navigation(try XCTUnwrap(URL(string: url)))
    switch pane {
    case let copy as CopyPane:
      copy.tapped = { tapped }
      copy.told = { name, more in said[name] = more["url"] as? String ?? "" }
      copy.webView(copy.web, decidePolicyFor: action) { policy = $0 }
    case let reader as ReaderPane:
      reader.tapped = { tapped }
      reader.told = { name, more in said[name] = more["url"] as? String ?? "" }
      reader.webView(reader.web, decidePolicyFor: action) { policy = $0 }
    default: XCTFail("\(pane)")
    }
    told = said
    return policy
  }

  /// A tapped address goes to the app, which puts a web page on top (§16); one a script went to by itself goes nowhere.
  @MainActor func testACopyPageHandsATappedAddressToTheApp() throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/p.html", in: root))
    let panes: [NSObject] = [
      CopyPane(file), ReaderPane(file, doc: "{}", theme: "{}", pages: AppPages(root: shipped)),
    ]
    for pane in panes {
      var told = [String: String]()
      XCTAssertEqual(try follow("https://e.test/x", tapped: true, in: pane, told: &told), .cancel, "\(pane)")
      XCTAssertEqual(told, ["pageUrl": "https://e.test/x"], "\(pane)")
      XCTAssertEqual(try follow("https://e.test/x", tapped: false, in: pane, told: &told), .cancel, "\(pane)")
      XCTAssertEqual(told, [:], "\(pane): nobody tapped")
    }
  }

  /// What the web view cannot show, or the site says to save, is not taken: the person is told to use the system's browser.
  func testAWebPageTakesNoDownload() {
    XCTAssertTrue(WebPane.isDownload(canShow: false, disposition: nil))
    XCTAssertTrue(WebPane.isDownload(canShow: true, disposition: "Attachment; filename=a.html"))
    XCTAssertTrue(WebPane.isDownload(canShow: true, disposition: "attachment"))
    XCTAssertFalse(WebPane.isDownload(canShow: true, disposition: nil))
    XCTAssertFalse(WebPane.isDownload(canShow: true, disposition: "inline"))
    XCTAssertFalse(WebPane.isDownload(canShow: true, disposition: "inline; filename=attachment.html"))
  }

  /// A page whose certificate is bad is not opened, and the person is told why; other failures are not this one.
  func testAWebPageSaysABadCertificate() {
    for code in [
      NSURLErrorServerCertificateHasBadDate, NSURLErrorServerCertificateUntrusted, NSURLErrorServerCertificateHasUnknownRoot,
      NSURLErrorServerCertificateNotYetValid, NSURLErrorClientCertificateRejected, NSURLErrorSecureConnectionFailed,
    ] {
      XCTAssertTrue(WebPane.badCertificate(NSError(domain: NSURLErrorDomain, code: code)), "\(code)")
    }
    for error in [
      NSError(domain: NSURLErrorDomain, code: NSURLErrorNotConnectedToInternet), NSError(domain: NSURLErrorDomain, code: NSURLErrorCancelled),
      NSError(domain: "WebKitErrorDomain", code: NSURLErrorServerCertificateUntrusted),
    ] {
      XCTAssertFalse(WebPane.badCertificate(error), "\(error)")
    }
  }

  /// A page of the web without encryption opens, as the web view alone may load one; should the system refuse it all the same,
  /// the person is told, as for a bad certificate, and not left with a white page.
  func testAWebPageWithoutEncryptionOpensOrIsSaid() throws {
    let security = try XCTUnwrap(Bundle.main.infoDictionary?["NSAppTransportSecurity"] as? [String: Any])
    XCTAssertEqual(security["NSAllowsArbitraryLoadsInWebContent"] as? Bool, true)
    XCTAssertNil(security["NSAllowsArbitraryLoads"], "only web content, not the app's own connections")
    XCTAssertEqual(
      WebPane.words(for: NSError(domain: NSURLErrorDomain, code: NSURLErrorAppTransportSecurityRequiresSecureConnection)),
      "这个网站没有加密，没有打开")
    XCTAssertEqual(
      WebPane.words(for: NSError(domain: NSURLErrorDomain, code: NSURLErrorServerCertificateUntrusted)), "这个网站的证书有问题，没有打开")
    // Any other failure is said; a load that was stopped is not.
    for error in [
      NSError(domain: NSURLErrorDomain, code: NSURLErrorNotConnectedToInternet), NSError(domain: NSURLErrorDomain, code: NSURLErrorCannotFindHost),
      NSError(domain: NSURLErrorDomain, code: NSURLErrorCannotConnectToHost), NSError(domain: NSURLErrorDomain, code: NSURLErrorTimedOut),
      NSError(domain: "WebKitErrorDomain", code: NSURLErrorAppTransportSecurityRequiresSecureConnection),
    ] {
      XCTAssertEqual(WebPane.words(for: error), "打不开这个网页", "\(error)")
    }
    for error in [
      NSError(domain: NSURLErrorDomain, code: NSURLErrorCancelled), NSError(domain: "WebKitErrorDomain", code: 102),
      NSError(domain: "WebKitErrorDomain", code: 204),
    ] {
      XCTAssertNil(WebPane.words(for: error), "\(error)")
    }
  }

  /// The app asks where the person is only while it is in use, for 「汇报位置」 (pos report spec §7.2), never always.
  func testTheAppAsksForLocationOnlyWhileInUse() throws {
    let info = try XCTUnwrap(Bundle.main.infoDictionary)
    XCTAssertNotNil(info["CFBundleIdentifier"], "the app's own")
    XCTAssertEqual(
      info["NSLocationWhenInUseUsageDescription"] as? String,
      "打开「汇报位置」后，rApp 在你点卡片时记下所在位置，交给你自己的中心服务。")
    for key in ["NSLocationAlwaysAndWhenInUseUsageDescription", "NSLocationAlwaysUsageDescription"] {
      XCTAssertNil(info[key], key)
    }
    let modes = info["UIBackgroundModes"] as? [String] ?? []
    XCTAssertFalse(modes.contains("location"), "no location in the background")
  }

  func testTheAppsPagesGiveOnlyTheirOwnFiles() throws {
    func file(_ text: String) -> String? { AppPages.file(URL(string: text)!, in: shipped)?.lastPathComponent }
    XCTAssertEqual(file("rapp-app://reader/index.html"), "index.html")
    XCTAssertEqual(file("rapp-app://reader/fonts/KaTeX_Main-Regular.woff2"), "KaTeX_Main-Regular.woff2")
    for url in ["rapp-app://reader/../reader/index.html", "rapp-app://reader/%2E%2E/x", "rapp-app://other/index.html",
                "rapp-copy://reader/index.html", "rapp-app://reader/", "rapp-app://reader/none.js"] {
      XCTAssertNil(file(url), url)
    }
    XCTAssertNotNil(AppPages.bundled, "the app carries the reader")
  }

  /// What the reader is given, loaded as the person would see it, and nothing of the network.
  @MainActor func testTheReaderShowsADocumentAndRunsNothingOfIt() async throws {
    let text = """
      ---
      title: t
      ---
      # 标题

      $E=mc^2$

      ![图](图%201/b.png) ![别处](../w2/c.png) ![网](https://e.test/a.png)

      <img src=x onerror="window.pwned = 1"><script>window.pwned = 2</script>

      \u{60}\u{60}\u{60}mermaid
      flowchart LR
        A[开始] --> B[结束]
      \u{60}\u{60}\u{60}
      """
    let doc = String(data: try JSONSerialization.data(withJSONObject: ["kind": "markdown", "name": "a.md", "ext": "md", "text": text]), encoding: .utf8)!
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    let theme = ##"{"bg":"#102030","text":"#eeeeee","muted":"#999999","line":"#333333","raise":"#1a1a1a","link":"#ff5500","warn":"#ffaa00"}"##
    let page = ReaderPane(file, doc: doc, theme: theme, pages: AppPages(root: shipped))
    func js(_ body: String) async throws -> Any? { try await page.web.callAsyncJavaScript(body, arguments: [:], contentWorld: .page) }
    var drawn = false
    for _ in 0..<200 {
      drawn = (try? await js("return !!document.querySelector('figure.diagram svg')")) as? Bool == true
      if drawn { break }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTAssertTrue(drawn, "the diagram is drawn")
    let heading = try await js("return document.querySelector('#doc h1').textContent") as? String
    XCTAssertEqual(heading, "标题")
    let math = try await js("return !!document.querySelector('.katex')") as? Bool
    XCTAssertEqual(math, true)
    for _ in 0..<40 {
      if try await js("return document.querySelector('#doc img')?.complete") as? Bool == true { break }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    let width = try await js("return document.querySelector('#doc img')?.naturalWidth ?? -1") as? Int
    XCTAssertGreaterThan(width ?? -1, 0, "the picture of its own directory is shown")
    let missing = try await js("return document.querySelectorAll('.missing').length") as? Int
    XCTAssertEqual(missing, 2, "one outside, one not there")
    let pwned = try await js("return typeof window.pwned") as? String
    XCTAssertEqual(pwned, "undefined")
    let web = try await js("return performance.getEntries().map(e => e.name).filter(n => /^(https?|wss?):/.test(n))") as? [String]
    XCTAssertEqual(web, [])
    let ground = try await js("return getComputedStyle(document.body).backgroundColor") as? String
    XCTAssertEqual(ground, "rgb(16, 32, 48)", "the app's colours")
    let bar = try await js("return document.querySelectorAll('#bar, header, a[href^=\"rapp-do:\"]').length") as? Int
    XCTAssertEqual(bar, 0, "the page draws no bar and asks for nothing")
    let blocked = try await js(
      "try { await fetch('https://e.test/x'); return 'fetched' } catch (e) { return 'blocked' }") as? String
    XCTAssertEqual(blocked, "blocked", "not even the app's own script reaches the network")
  }

  /// JSON of the document [text], as the app gives it.
  private func doc(_ text: String) throws -> String {
    let doc = ["kind": "markdown", "name": "a.md", "ext": "md", "text": text]
    return String(data: try JSONSerialization.data(withJSONObject: doc), encoding: .utf8)!
  }

  private let updateWords = ##"{"below":{"one":"1 below","many":"{n} below"},"above":{"one":"1 above","many":"{n} above"}}"##

  /// What [body] gives in the page of [pane], asked until it is what is [wanted] (at most 10 s): the last answer.
  @MainActor private func ask<T: Equatable>(_ pane: ReaderPane, _ body: String, until wanted: T) async throws -> T? {
    var last: T?
    for _ in 0..<200 {
      last = (try? await pane.web.callAsyncJavaScript(body, arguments: [:], contentWorld: .page)) as? T
      if last == wanted { break }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    return last
  }

  private let shownText = "return [...document.querySelectorAll('#doc p')].map(p => p.textContent).join('|')"

  /// [pane] in a window of its own, as large as a phone's.
  @MainActor private func show(_ pane: ReaderPane) -> UIWindow {
    let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 800))
    window.rootViewController = UIViewController()
    pane.web.frame = window.bounds
    window.rootViewController!.view.addSubview(pane.web)
    window.isHidden = false
    return window
  }

  /// Pictures above what is being read come in a moment after the text: iOS may lose one of two moves so close together.
  @MainActor func testPicturesThatComeInLaterDoNotMoveWhatIsRead() async throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    var blocks = (0..<100).map { "第 \($0) 段 " + String(repeating: "字", count: 20 + $0 * 37 % 90) }
    let page = ReaderPane(file, doc: try doc(blocks.joined(separator: "\n\n")), theme: "{}", pages: AppPages(root: shipped))
    let window = show(page)
    defer { window.isHidden = true }
    let count = try await ask(page, "return document.querySelectorAll('#doc p').length", until: 100)
    XCTAssertEqual(count, 100)
    let top = "return Math.round([...document.querySelectorAll('#doc p')].find(p => p.textContent.startsWith('第 50 段')).getBoundingClientRect().top)"
    _ = try await page.web.callAsyncJavaScript(
      "[...document.querySelectorAll('#doc p')][50].scrollIntoView(); window.scrollBy(0, 5)", arguments: [:], contentWorld: .page)
    try await Task.sleep(nanoseconds: 500_000_000)
    for round in 0..<8 {
      let png = UIGraphicsImageRenderer(size: CGSize(width: 100, height: 160)).pngData { $0.fill(CGRect(x: 0, y: 0, width: 50, height: 50)) }
      try png.write(to: dir.appendingPathComponent("p\(round).png"))
      blocks.insert(contentsOf: ["![p](p\(round).png)", "新 \(round)"], at: 0)
      page.update(try doc(blocks.joined(separator: "\n\n")), words: updateWords)
      let there = try await ask(page, "return document.querySelectorAll('#doc img').length === \(round + 1) && [...document.querySelectorAll('#doc img')].every(i => i.naturalHeight > 0)", until: true)
      XCTAssertEqual(there, true)
      try await Task.sleep(nanoseconds: 1_000_000_000)
      let now = try await page.web.callAsyncJavaScript(top, arguments: [:], contentWorld: .page) as? Int
      XCTAssertEqual(Double(now ?? 0), -5, accuracy: 1, "round \(round)")
    }
  }

  /// A newer text goes into the page that is there (live documents spec §6.2), and what is being read stays where it is.
  @MainActor func testAReaderIsUpdatedInPlace() async throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    let page = ReaderPane(file, doc: try doc("甲\n\n乙"), theme: "{}", pages: AppPages(root: shipped))
    let window = show(page)
    defer { window.isHidden = true }
    var told = [String]()
    page.told = { name, _ in told.append(name) }
    // Before the page is up: it begins with the newer one.
    page.update(try doc("甲\n\n丙"), words: updateWords)
    let first = try await ask(page, shownText, until: "甲|丙")
    XCTAssertEqual(first, "甲|丙")
    _ = try await page.web.callAsyncJavaScript("window.sameOne = true", arguments: [:], contentWorld: .page)
    let long = (0..<100).map { "第 \($0) 段 " + String(repeating: "字", count: 20 + $0 * 37 % 90) }
    page.update(try doc(long.joined(separator: "\n\n")), words: updateWords)
    let count = try await ask(page, "return document.querySelectorAll('#doc p').length", until: 100)
    XCTAssertEqual(count, 100)
    let top = "return Math.round([...document.querySelectorAll('#doc p')].find(p => p.textContent.startsWith('第 50 段')).getBoundingClientRect().top)"
    _ = try await page.web.callAsyncJavaScript(
      "[...document.querySelectorAll('#doc p')][50].scrollIntoView(); window.scrollBy(0, 5)", arguments: [:], contentWorld: .page)
    let before = try await ask(page, top, until: -5)
    XCTAssertEqual(before, -5)
    try await Task.sleep(nanoseconds: 500_000_000)  // the scroll view, in this process, has it too
    page.update(try doc(((0..<20).map { "新 \($0)" } + long).joined(separator: "\n\n")), words: updateWords)
    let more = try await ask(page, "return document.querySelectorAll('#doc p').length", until: 120)
    XCTAssertEqual(more, 120)
    try await Task.sleep(nanoseconds: 1_000_000_000)
    let after = try await page.web.callAsyncJavaScript(top, arguments: [:], contentWorld: .page) as? Int
    XCTAssertEqual(Double(after ?? 0), -5, accuracy: 1, "20 paragraphs before it: what is being read does not move")
    let moved = try await page.web.callAsyncJavaScript(
      "return document.querySelector('#moved').textContent", arguments: [:], contentWorld: .page) as? String
    XCTAssertEqual(moved, "1 above")
    let same = try await page.web.callAsyncJavaScript("return window.sameOne === true", arguments: [:], contentWorld: .page) as? Bool
    XCTAssertEqual(same, true, "not loaded again")
    XCTAssertEqual(told, [])
  }

  /// Live documents step 2 spec §12.1: the menu over a selection is the system's own until the app asks for more.
  @MainActor func testTheMenuHasOurItemsOnlyWhenAsked() throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    let page = ReaderPane(file, doc: try doc("甲"), theme: "{}", pages: AppPages(root: shipped))
    XCTAssertNil(page.web.own)
    page.menu([("note", "Note"), ("mark", "Highlight"), ("edit", "Edit paragraph")])
    XCTAssertEqual(page.web.own?.children.map(\.title), ["Note", "Highlight", "Edit paragraph"])
    page.menu([])
    XCTAssertNil(page.web.own)
  }

  /// A tap on an item, and only that, asks the page what is selected.
  @MainActor func testAPickedSentenceIsTold() async throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    let page = ReaderPane(file, doc: try doc("# 标题\n\n先**换缓存**，再说。"), theme: "{}", pages: AppPages(root: shipped))
    let window = show(page)
    defer { window.isHidden = true }
    var told = [(String, [String: Any])]()
    page.told = { told.append(($0, $1)) }
    let up = try await ask(page, shownText, until: "先换缓存，再说。")
    XCTAssertEqual(up, "先换缓存，再说。")
    _ = try await page.web.callAsyncJavaScript(
      "getSelection().selectAllChildren(document.querySelector('#doc strong'))", arguments: [:], contentWorld: .page)
    try await Task.sleep(nanoseconds: 300_000_000)
    XCTAssertTrue(told.isEmpty, "selecting says nothing")
    page.web.chosen("note")
    for _ in 0..<100 where told.isEmpty { try await Task.sleep(nanoseconds: 50_000_000) }
    XCTAssertEqual(told.map(\.0), ["readerPicked"])
    XCTAssertEqual(told.first?.1["act"] as? String, "note")
    let json = try XCTUnwrap(told.first?.1["picked"] as? String)
    let picked = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])
    XCTAssertEqual(picked["quote"] as? String, "换缓存")
    XCTAssertEqual(picked["heading"] as? String, "标题")
    XCTAssertEqual((picked["para"] as? [String: Any])?["old"] as? String, "先**换缓存**，再说。")
    // Nothing selected: told so, for the app to say something.
    _ = try await page.web.callAsyncJavaScript("getSelection().removeAllRanges()", arguments: [:], contentWorld: .page)
    page.web.chosen("edit")
    for _ in 0..<100 where told.count < 2 { try await Task.sleep(nanoseconds: 50_000_000) }
    XCTAssertEqual(told.last?.1["picked"] as? String, "null")
  }

  func testWhatThePageSaysIsLookedAt() throws {
    let good = ##"{"quote":"a","heading":"","before":"","after":"","para":{"old":"a","before":"","after":""}}"##
    XCTAssertEqual(ReaderPane.picked(good), good)
    let long = good.replacingOccurrences(of: ##""quote":"a""##, with: ##""quote":""## + String(repeating: "字", count: 17000) + "\"")
    for bad: Any? in [nil, NSNull(), "null", "[]", "{", 7, good.replacingOccurrences(of: "para", with: "p"), long] {
      XCTAssertNil(ReaderPane.picked(bad), "\(bad ?? "nil")".prefix(60).description)
    }
  }

  /// Live documents step 3 spec §6.1: what the page says of a section is looked at before the app hears it.
  func testWhatThePageSaysOfASectionIsLookedAt() throws {
    let good = ##"{"heading":"一","old":"# 一\n\n甲","before":"","after":""}"##
    XCTAssertEqual(ReaderPane.section(good), good)
    let long = ##"{"heading":"一","old":"","before":"","after":"","long":true}"##
    XCTAssertEqual(ReaderPane.section(long), long)
    for bad: Any? in [nil, NSNull(), "null", "[]", "{", 7, good.replacingOccurrences(of: "old", with: "o")] {
      XCTAssertNil(ReaderPane.section(bad), "\(bad ?? "nil")")
    }
  }

  /// The app asks for the section to edit, and gets the source of it (gui/pages/test/section.test.ts has the rest); or the whole
  /// document.
  @MainActor func testASectionIsGiven() async throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    let page = ReaderPane(file, doc: try doc("# 一\n\n甲。\n\n# 二\n\n乙。"), theme: "{}", pages: AppPages(root: shipped))
    let window = show(page)
    defer { window.isHidden = true }
    let up = try await ask(page, shownText, until: "甲。|乙。")
    XCTAssertEqual(up, "甲。|乙。")
    let section = await withCheckedContinuation { done in page.section(whole: false) { done.resume(returning: $0) } }
    let one = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(try XCTUnwrap(section).utf8)) as? [String: Any])
    XCTAssertEqual(one["heading"] as? String, "一")
    XCTAssertEqual(one["old"] as? String, "# 一\n\n甲。")
    let whole = await withCheckedContinuation { done in page.section(whole: true) { done.resume(returning: $0) } }
    let all = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(try XCTUnwrap(whole).utf8)) as? [String: Any])
    XCTAssertEqual(all["old"] as? String, "# 一\n\n甲。\n\n# 二\n\n乙。")
    XCTAssertEqual(all["heading"] as? String, "")
  }

  /// Live documents step 3 spec §9.2: a reader made with `compare` shows two versions in one, not a document.
  @MainActor func testAComparisonIsDrawnInsteadOfTheDocument() async throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    let compare = ##"{"parts":[{"do":"same","b":"甲"},{"do":"changed","a":"先换缓存。","b":"先换缓存，观察一天。","bits":[{"do":"same","t":"先换缓存"},{"do":"removed","t":"。"},{"do":"added","t":"，观察一天。"}]}],"who":[{"part":1,"label":"第 43 版 · 手机"}],"words":{"unchanged":"没变的 {n} 段"}}"##
    let page = ReaderPane(file, doc: "{}", theme: "{}", compare: compare, pages: AppPages(root: shipped))
    let window = show(page)
    defer { window.isHidden = true }
    let drawn = "return [...document.querySelectorAll('#doc .cmp-who, #doc ins, #doc del')].map(e => e.textContent).join('|')"
    let marks = try await ask(page, drawn, until: "第 43 版 · 手机|。|，观察一天。")
    XCTAssertEqual(marks, "第 43 版 · 手机|。|，观察一天。")
    let none = await withCheckedContinuation { done in page.section(whole: false) { done.resume(returning: $0) } }
    XCTAssertNil(none, "a comparison has no section to edit")
  }

  /// The notes go in with the document, whenever the app gave them, and again when the page is loaded again.
  @MainActor func testNotesAreOnThePageAndCanBeGoneTo() async throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    let page = ReaderPane(file, doc: try doc("甲\n\n乙{>>为什么？<<}"), theme: "{}", pages: AppPages(root: shipped))
    page.notes(##"[{"key":"k","quote":"","text":"为什么？","answer":"因为","state":"ok"}]"##, words: ##"{"answered":"A","open":"O"}"##)
    let window = show(page)
    defer { window.isHidden = true }
    let opened = "const b = document.querySelector('.crit-badge'); if (!document.querySelector('.thread')) b?.click(); return document.querySelector('.thread')?.textContent ?? ''"
    let first = try await ask(page, opened, until: "为什么？A因为")
    XCTAssertEqual(first, "为什么？A因为")
    let there = await withCheckedContinuation { done in page.goTo("k") { done.resume(returning: $0) } }
    XCTAssertTrue(there)
    let none = await withCheckedContinuation { done in page.goTo("x") { done.resume(returning: $0) } }
    XCTAssertFalse(none)
    page.web.reload()
    let again = try await ask(page, opened, until: "为什么？A因为")
    XCTAssertEqual(again, "为什么？A因为")
  }

  /// The system took the page's process, and the page is loaded again: it shows the document as it is by now.
  @MainActor func testAReloadedReaderShowsTheLatestDocument() async throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    let page = ReaderPane(file, doc: try doc("旧"), theme: "{}", pages: AppPages(root: shipped))
    let old = try await ask(page, shownText, until: "旧")
    XCTAssertEqual(old, "旧")
    page.update(try doc("新"), words: updateWords)
    let new = try await ask(page, shownText, until: "新")
    XCTAssertEqual(new, "新")
    _ = try await page.web.callAsyncJavaScript("window.sameOne = true", arguments: [:], contentWorld: .page)
    page.web.reload()
    let again = try await ask(page, "return window.sameOne ? 'not yet' : (() => { \(shownText) })()", until: "新")
    XCTAssertEqual(again, "新")
  }

  /// A newer text that comes while the page is loaded again after its process ended is for the new page: no failure.
  @MainActor func testAnUpdateWhileThePageComesBackWaitsForIt() async throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    let page = ReaderPane(file, doc: try doc("旧"), theme: "{}", pages: AppPages(root: shipped))
    let old = try await ask(page, shownText, until: "旧")
    XCTAssertEqual(old, "旧")
    var told = [String]()
    page.told = { name, _ in told.append(name) }
    // As after its process ended: a page with nothing of the reader in it.
    _ = try await page.web.callAsyncJavaScript("delete window.rapp; window.rapp = undefined", arguments: [:], contentWorld: .page)
    page.webViewWebContentProcessDidTerminate(page.web)
    page.update(try doc("新"), words: updateWords)
    let new = try await ask(page, shownText, until: "新")
    XCTAssertEqual(new, "新")
    XCTAssertEqual(told, [])
  }

  /// The page could not take the newer text: the app is told, and shows the document its own way.
  @MainActor func testAnUpdateThatThrowsGivesUp() async throws {
    let file = try XCTUnwrap(IosPlugin.fetched(dir.path + "/a.md", in: root))
    let page = ReaderPane(file, doc: try doc("甲"), theme: "{}", pages: AppPages(root: shipped))
    let up = try await ask(page, shownText, until: "甲")
    XCTAssertEqual(up, "甲")
    let failed = expectation(description: "readerFailed")
    page.told = { name, _ in if name == "readerFailed" { failed.fulfill() } }
    page.update("{", words: updateWords)
    await fulfillment(of: [failed], timeout: 10)
  }

  /// The canvas page asks for two things only, right after a tap or a drag (canvas spec §10); nothing else goes anywhere.
  func testCanvasTakesOnlyOpenAndPlaceRightAfterATap() throws {
    let open = "rapp-do:open?node=c2%2Fk%2Fitem%3A1"
    let place = "rapp-do:place?node=c1&x=0&y=0&width=960&height=320"
    XCTAssertEqual(try decide(open, kind: .canvas), .act(URL(string: open)!))
    XCTAssertEqual(try decide(place, kind: .canvas), .act(URL(string: place)!))
    XCTAssertEqual(try decide(open, kind: .canvas, tapped: false), .cancel, "a script went there by itself")
    XCTAssertEqual(try decide(place, kind: .canvas, tapped: false), .cancel, "a script went there by itself")
    for url in ["rapp-do:run", "rapp-do:openx?node=a", "rapp-do:", "https://example.com", "rapp-app://canvas/index.html?x=1",
                "rapp-app://reader/index.html", "file:///etc/hosts", "https://canvas/index.html"] {
      XCTAssertEqual(try decide(url, kind: .canvas), .cancel, url)
    }
    XCTAssertEqual(try decide("rapp-app://canvas/index.html", kind: .canvas), .allow)
    XCTAssertEqual(try decide("rapp-app://canvas/index.html", kind: .canvas, tapped: false), .allow)
    XCTAssertEqual(try decide("rapp-do:open?node=a", kind: .canvas, mainFrame: false), .cancel, "not from a frame")
    XCTAssertEqual(CanvasDecide.action(URL(string: open)!), "open")
    XCTAssertEqual(CanvasDecide.action(URL(string: place)!), "place")
    XCTAssertNil(CanvasDecide.action(URL(string: "rapp-do:openx?node=a")!))
  }

  /// `hold` (round-table spec §13) only while a press is going on; a tap just now is not one, and a press is no tap.
  func testHoldWithoutARecentTouchIsIgnored() throws {
    let hold = "rapp-do:hold?node=rt%2Fk%2Fseat%3Aa&x=10&y=20&width=120&height=90"
    XCTAssertEqual(CanvasDecide.action(URL(string: hold)!), "hold")
    XCTAssertEqual(try decide(hold, kind: .canvas, tapped: false), .cancel, "no press")
    XCTAssertEqual(try decide(hold, kind: .canvas, tapped: true), .cancel, "a tap just now, no press going on")
    XCTAssertEqual(try decide(hold, kind: .canvas, tapped: false, holding: true), .act(URL(string: hold)!), "pressed now")
    XCTAssertEqual(try decide(hold, kind: .canvas, mainFrame: false, holding: true), .cancel, "not from a frame")
    XCTAssertEqual(try decide("rapp-do:open?node=a", kind: .canvas, tapped: false, holding: true), .cancel, "open needs a tap")
    for url in ["rapp-do:holdx?node=a", "rapp-do:Hold?node=a", "rapp-do:HOLD?node=a", "rapp-do:hold/../x?node=a",
                "rapp-do:xhold?node=a"] {
      XCTAssertEqual(try decide(url, kind: .canvas, holding: true), .cancel, url)
    }
    for kind in [WebPreview.Kind.reader, .copy, .web] {
      XCTAssertEqual(try decide(hold, kind: kind, holding: true), .cancel, "\(kind)")
    }
  }

  /// The press a hold may come from: less than 5 seconds old, one hold a press, its end told once (and only if a hold
  /// was taken).
  func testCanvasPressHoldsOnceAndTellsItsEnd() {
    var p = CanvasPress()
    XCTAssertFalse(p.holding(0), "no press")
    p.down(10)
    XCTAssertTrue(p.holding(10.45))
    XCTAssertTrue(p.holding(14.99))
    XCTAssertFalse(p.holding(15), "five seconds at most")
    XCTAssertFalse(p.holding(9), "a clock that went back")
    p.tookHold()
    XCTAssertTrue(p.holdTaken)
    XCTAssertFalse(p.holding(11), "one hold a press")
    XCTAssertTrue(p.up(), "its end is told")
    XCTAssertFalse(p.up(), "once")
    XCTAssertFalse(p.holding(11), "let go")
    var quiet = CanvasPress()
    quiet.down(0)
    XCTAssertFalse(quiet.up(), "no hold, nothing told")
    quiet.tookHold()
    XCTAssertFalse(quiet.holdTaken, "no hold after the press")
    var cancelled = CanvasPress()
    cancelled.down(0)
    cancelled.tookHold()
    XCTAssertTrue(cancelled.cancel())
    XCTAssertFalse(cancelled.cancel())
  }

  func testOtherPagesStillRefuseCanvasActions() throws {
    for kind in [WebPreview.Kind.reader, .copy, .web] {
      for url in ["rapp-do:open?node=a", "rapp-do:place?node=a&x=0&y=0&width=200&height=120", "rapp-app://canvas/index.html"] {
        XCTAssertEqual(try decide(url, kind: kind), .cancel, "\(kind): \(url)")
      }
    }
  }

  func testCanvasPagesServeOnlyTheCanvasFolder() throws {
    let fm = FileManager.default
    let pages = root.appendingPathComponent("canvas")
    try fm.createDirectory(at: pages, withIntermediateDirectories: true)
    for name in ["canvas/index.html", "canvas/canvas.js", "secret"] {
      try Data("x".utf8).write(to: root.appendingPathComponent(name))
    }
    try fm.createSymbolicLink(atPath: pages.appendingPathComponent("out").path, withDestinationPath: "../secret")
    func file(_ text: String) -> String? { CanvasPages.file(URL(string: text)!, in: pages)?.lastPathComponent }
    XCTAssertEqual(file("rapp-app://canvas/canvas.js"), "canvas.js")
    XCTAssertEqual(file("rapp-app://canvas/index.html"), "index.html")
    for url in ["rapp-app://reader/canvas.js", "rapp-app://canvas/../secret", "rapp-app://canvas/%2E%2E/secret",
                "rapp-app://canvas/out", "rapp-app://canvas/none.js", "rapp-app://canvas/", "rapp-copy://canvas/canvas.js"] {
      XCTAssertNil(file(url), url)
    }
    XCTAssertTrue(CanvasPages.isPage(CanvasPages.page))
    XCTAssertNotNil(CanvasPlugin.bundled, "the app carries the canvas page")
  }

  /// The page the app carries loads in the shell, says it is ready and draws what it is set.
  @MainActor func testCanvasPageLoadsAndTakesASet() async throws {
    let ready = expectation(description: "ready")
    var told = [[String: Any]]()
    let canvas = CanvasWeb(id: "t", root: CanvasPlugin.bundled, tapped: { false }, holding: { false }, tookHold: {}) {
      told.append($0)
      if $0["what"] as? String == "ready" { ready.fulfill() }
    }
    await fulfillment(of: [ready], timeout: 10)
    let scene = #"""
      {"nodes":[{"id":"g","type":"group","label":"组","x":0,"y":0,"width":400,"height":300},
                {"id":"t","type":"text","text":"一段字","x":20,"y":40,"width":200,"height":80}],"edges":[]}
      """#
    canvas.call("set", ["scene": scene, "opts": "{}"])
    func js(_ body: String) async throws -> Any? { try await canvas.web.callAsyncJavaScript(body, arguments: [:], contentWorld: .page) }
    var drawn = 0
    for _ in 0..<100 {
      drawn = (try? await js("return document.querySelectorAll('[data-node]').length")) as? Int ?? 0
      if drawn > 0 { break }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTAssertGreaterThan(drawn, 0, "the scene is drawn")
    XCTAssertEqual(told.compactMap { $0["what"] as? String }, ["ready"])
    let blocked = try await js(
      "try { await fetch('https://e.test/x'); return 'fetched' } catch (e) { return 'blocked' }") as? String
    XCTAssertEqual(blocked, "blocked", "nothing from the network")
  }

  /// A page whose process ended comes back once; once more only after it had stayed up 30 s since it last loaded
  /// (the same budget as Android's `RebuildBudget`).
  func testCanvasComesBackOncePerCrash() {
    var now: TimeInterval = 100
    var budget = CanvasRebuild(now: { now })
    XCTAssertTrue(budget.crashed(), "the first crash, even before the page loaded")
    XCTAssertFalse(budget.crashed(), "again before it loaded")
    budget.loaded()
    now += 29
    XCTAssertFalse(budget.crashed(), "up less than 30 s since it loaded")
    budget.loaded()
    now += 30
    XCTAssertTrue(budget.crashed(), "up 30 s: refilled")
    XCTAssertFalse(budget.crashed(), "not loaded since")
    budget.loaded()
    now += 31
    XCTAssertTrue(budget.crashed())
  }

  /// One rule keeps the app's own pages off the network: the reader and the canvas take the same list, and it compiles
  /// (a regex WebKit refuses leaves no rule at all, and nothing blocked).
  func testOneOfflineRuleForEveryPage() {
    var got = [WKContentRuleList?]()
    let made = expectation(description: "made")
    made.expectedFulfillmentCount = 2
    WebOffline.rules { first in
      got.append(first)
      made.fulfill()
      WebOffline.rules {
        got.append($0)
        made.fulfill()
      }
    }
    wait(for: [made], timeout: 10)
    XCTAssertNotNil(got.first ?? nil, "the rule compiles")
    XCTAssertTrue(got.first! === got.last!, "made once, then kept")
    XCTAssertEqual(got.first??.identifier, WebOffline.identifier)
  }
}


/// The `rapp/pos` channel's answers (pos report spec §7, plan Task 5): what Dart reads, built from what CoreLocation gives.
class PosPluginTests: XCTestCase {

  func testWhetherToAskOrFixOrFail() {
    XCTAssertEqual(PosPlugin.gate(services: false, status: .authorizedWhenInUse), .off)
    XCTAssertEqual(PosPlugin.gate(services: false, status: .notDetermined), .off, "the switch off comes first")
    XCTAssertEqual(PosPlugin.gate(services: true, status: .notDetermined), .ask)
    XCTAssertEqual(PosPlugin.gate(services: true, status: .denied), .denied)
    XCTAssertEqual(PosPlugin.gate(services: true, status: .restricted), .denied)
    XCTAssertEqual(PosPlugin.gate(services: true, status: .authorizedWhenInUse), .fix)
    XCTAssertEqual(PosPlugin.gate(services: true, status: .authorizedAlways), .fix)
  }

  func testAFailureIsOneOfTheFixedCodes() {
    XCTAssertEqual(PosPlugin.code(for: CLError(.denied)), "denied")
    XCTAssertEqual(PosPlugin.code(for: CLError(.locationUnknown)), "timeout", "no fix to be had")
    XCTAssertEqual(PosPlugin.code(for: CLError(.network)), "error")
    XCTAssertEqual(PosPlugin.code(for: NSError(domain: "x", code: CLError.Code.denied.rawValue)), "error", "another domain")
  }

  func testThePlaceTakesTheAreaOfInterestBeforeTheName() {
    XCTAssertEqual(
      PosPlugin.place(country: "中国", province: "湖北省", city: "武汉市", areas: ["光谷软件园", "别处"], name: "关山大道 1 号"),
      ["country": "中国", "province": "湖北省", "city": "武汉市", "poi": "光谷软件园"])
    XCTAssertEqual(
      PosPlugin.place(country: "中国", province: nil, city: "武汉市", areas: nil, name: "关山大道 1 号"),
      ["country": "中国", "province": "", "city": "武汉市", "poi": "关山大道 1 号"])
    XCTAssertEqual(
      PosPlugin.place(country: "中国", province: "湖北省", city: "武汉市", areas: [], name: nil),
      ["country": "中国", "province": "湖北省", "city": "武汉市", "poi": ""])
    XCTAssertNil(PosPlugin.place(country: nil, province: "", city: nil, areas: [], name: nil), "no name at all")
  }

  func testWhatDartIsAnswered() throws {
    let plain = PosPlugin.fix(lat: 30.5076213, lon: 114.4195649, acc: 64.6, place: nil)
    XCTAssertEqual(plain["ok"] as? Bool, true)
    XCTAssertEqual(plain["lat"] as? Double, 30.5076213, "Dart rounds")
    XCTAssertEqual(plain["lon"] as? Double, 114.4195649)
    XCTAssertEqual(plain["acc"] as? Int, 65, "whole metres")
    XCTAssertNil(plain["place"])
    let named = PosPlugin.fix(lat: 1, lon: 2, acc: -1, place: ["country": "中国", "province": "", "city": "", "poi": ""])
    XCTAssertEqual(named["place"] as? [String: String], ["country": "中国", "province": "", "city": "", "poi": ""])
    XCTAssertEqual(named["acc"] as? Int, 0, "an accuracy CoreLocation does not know")

    let failed = PosPlugin.fail("busy")
    XCTAssertEqual(failed["ok"] as? Bool, false)
    XCTAssertEqual(failed["code"] as? String, "error")
    XCTAssertEqual(failed["detail"] as? String, "busy")
    XCTAssertEqual(PosPlugin.fail(code: "denied")["code"] as? String, "denied")
    XCTAssertNil(PosPlugin.fail(code: "denied")["detail"])
  }

  /// A second fetch while one is on its way is turned down at once, and the first is left alone.
  @MainActor func testOneFetchAtATime() {
    let plugin = PosPlugin()
    var first: Any?
    var waiting = 0
    plugin.pending = { _ in waiting += 1 }
    plugin.handle(FlutterMethodCall(methodName: "fetch", arguments: nil)) { first = $0 }
    XCTAssertEqual((first as? [String: Any])?["detail"] as? String, "busy")
    XCTAssertEqual(waiting, 0, "the first one is not answered for it")
    XCTAssertNotNil(plugin.pending)
    var other: Any? = "unset"
    plugin.handle(FlutterMethodCall(methodName: "nope", arguments: nil)) { other = $0 }
    XCTAssertTrue((other as AnyObject) === (FlutterMethodNotImplemented as AnyObject))
  }

  /// A push (push spec §4, §9): the build's APNs environment from its profile, a tap kept until Dart hears it, and no
  /// background mode for it (alert pushes need none).
  func testThePushEnvironmentComesFromTheProfile() {
    func profile(_ entitlements: String) -> Data {
      Data(("junk\u{0}<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>Entitlements</key><dict>"
        + entitlements + "</dict></dict></plist>\u{0}junk").utf8)
    }
    XCTAssertEqual(IosPlugin.pushEnv(profile: profile("<key>aps-environment</key><string>development</string>")), "dev")
    XCTAssertEqual(IosPlugin.pushEnv(profile: profile("<key>aps-environment</key><string>production</string>")), "prod")
    XCTAssertEqual(IosPlugin.pushEnv(profile: profile("<key>get-task-allow</key><true/>")), "dev")
    XCTAssertEqual(IosPlugin.pushEnv(profile: profile("<key>get-task-allow</key><false/>")), "prod")
    XCTAssertEqual(IosPlugin.pushEnv(profile: Data("no plist".utf8)), "prod")
  }

  func testAPushWithoutTheEntitlementSaysSo() {
    let missing = NSError(domain: NSCocoaErrorDomain, code: 3000, userInfo: [
      NSLocalizedDescriptionKey: "no valid “aps-environment” entitlement string found for application"])
    XCTAssertEqual(IosPlugin.pushFailure(missing), "no_entitlement")
    XCTAssertEqual(IosPlugin.pushFailure(NSError(domain: NSCocoaErrorDomain, code: 3010)), "failed")
  }

  func testATappedPushIsKeptUntilDartHearsIt() {
    let center = PushCenter()
    center.tapped(["r": "R1"])
    XCTAssertEqual(center.pending, ["r": "R1"], "no one to hand it to yet")
    center.deliver = { _, heard in heard(false) }
    center.tapped(["r": "R2"])
    XCTAssertEqual(center.take(), ["r": "R2"])
    XCTAssertNil(center.take(), "once")
    center.deliver = { _, heard in heard(true) }
    center.tapped(["r": "R3"])
    XCTAssertNil(center.pending)
    let info = Bundle.main.infoDictionary ?? [:]
    XCTAssertFalse((info["UIBackgroundModes"] as? [String] ?? []).contains("remote-notification"))
  }

  func testASecurityCheckPushSaysSoAndHasNoR() {
    // The gateway's security check push (website/push-api.mjs): thread-id `sec`, no `r`.
    XCTAssertEqual(PushCenter.tap(userInfo: ["aps": ["thread-id": "sec"]], thread: "sec"), ["r": "", "k": "sec"])
    XCTAssertEqual(PushCenter.tap(userInfo: ["r": "R1"], thread: "needs"), ["r": "R1"])
    XCTAssertEqual(PushCenter.tap(userInfo: [:], thread: ""), ["r": ""], "none: 需要你")
  }
}
