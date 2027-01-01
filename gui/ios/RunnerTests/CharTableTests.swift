import AVFoundation
import Flutter
import WebKit
import XCTest

@testable import Runner

/// The character table's shell on iOS (round-table iOS spec §6, plan Task 9): what its scheme handler serves, where its
/// navigations may go, and the web view that shows it.
final class CharTableTests: XCTestCase {
  private let fm = FileManager.default
  private var bundle: URL!
  private var cache: URL!
  private var outside: URL!

  /// A bundle like gui/assets/pages/char-table and a cache like Application Support/rapp/char-table, with a file outside
  /// both.
  override func setUpWithError() throws {
    let top = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    bundle = top.appendingPathComponent("char-table")
    cache = top.appendingPathComponent("cache")
    outside = top.appendingPathComponent("secret.png")
    for dir in ["assets", "p2l", "theme", "probe", "default/tint"] {
      try fm.createDirectory(at: bundle.appendingPathComponent(dir), withIntermediateDirectories: true)
    }
    try fm.createDirectory(at: cache.appendingPathComponent("files"), withIntermediateDirectories: true)
    let files = [
      "index.html": Self.page, "probe.html": "<!doctype html><title>probe</title>", "assets/main.js": "1",
      "assets/main.css": "a{}", "p2l/p2l_runtime.wasm": "\0asm", "theme/theme.json": "{}", "theme/outfits.json": "[]",
      "theme/secret.txt": "no", "LICENSE": "MIT", "probe/model.p2lrt": "m",
      "theme/table-bg.webp": "app bg", "theme/table-fg.webp": "app fg", "theme/table-chair.webp": "app chair",
      "theme/docs-1.webp": "app docs", "default/character.json": #"{"name":"app"}"#, "default/idle.webp": "app idle",
      "default/tint/idle.webp": "app mask",
    ]
    for (name, text) in files { try Data(text.utf8).write(to: bundle.appendingPathComponent(name)) }
    try Data("outside".utf8).write(to: outside)
    try Data(#"{"recruit":null,"packs":[]}"#.utf8).write(to: cache.appendingPathComponent("page-index.json"))
    try Data([0x89, 0x50, 0x4E, 0x47]).write(to: cache.appendingPathComponent("files/aa11.png"))
    try Data("webp".utf8).write(to: cache.appendingPathComponent("files/bb22.webp"))
    try Data("bg".utf8).write(to: cache.appendingPathComponent("files/cc33.png"))
    try fm.createSymbolicLink(
      atPath: cache.appendingPathComponent("files/dd44.png").path, withDestinationPath: "../../secret.png")
    let routes = [
      "packs/d1/work.png": "files/aa11.png", "packs/d1/tint/work.webp": "files/bb22.webp",
      "theme/table-bg.png": "files/cc33.png", "theme/table-fg.png": "files/aa11.png", "packs/d1/out.png": "files/dd44.png", "packs/d1/up.png": "../secret.png",
      "packs/d1/abs.png": outside.path, "packs/d1/none.png": "files/ee55.png", "theme/secret.txt": "files/cc33.png",
    ]
    try JSONSerialization.data(withJSONObject: routes).write(to: cache.appendingPathComponent("routes.json"))
  }

  override func tearDownWithError() throws { try? fm.removeItem(at: bundle.deletingLastPathComponent()) }

  /// A page with the page's whole window.rt, which writes down every call.
  static let page = """
    <!doctype html><meta charset="utf-8"><script>
    window.calls = [];
    window.rt = {
      feed(s) { calls.push(['feed', s]) }, packs() { calls.push(['packs']) }, focus(d) { calls.push(['focus', d]) },
      power(p) { calls.push(['power', p]) }, visible(b) { calls.push(['visible', b]) }, voice(v) { calls.push(['voice', v]) },
      speak(v) { calls.push(['speak', v]) },
    };
    </script>
    """

  private func answer(_ text: String) -> CharTableFiles.Answer {
    CharTableFiles(bundle: bundle, cache: cache).answer(URL(string: text)!)
  }

  func testBundleFilesAreServedWithTheirTypes() throws {
    let types = [
      "index.html": "text/html; charset=utf-8", "probe.html": "text/html; charset=utf-8",
      "assets/main.js": "text/javascript; charset=utf-8", "assets/main.css": "text/css; charset=utf-8",
      "p2l/p2l_runtime.wasm": "application/wasm", "theme/theme.json": "application/json",
      "theme/outfits.json": "application/json", "probe/model.p2lrt": "application/octet-stream",
      "default/character.json": "application/json", "default/idle.webp": "image/webp", "default/tint/idle.webp": "image/webp",
    ]
    for (name, type) in types {
      let got = answer("rapp-chars://table/\(name)")
      XCTAssertEqual(got.status, 200, name)
      XCTAssertEqual(got.type, type, name)
      XCTAssertEqual(got.data, try Data(contentsOf: bundle.appendingPathComponent(name)), name)
    }
    // A picture's version asks for a new copy; the file is the same.
    XCTAssertEqual(answer("rapp-chars://table/index.html?lang=ja").status, 200)
    // Only the page's own folders: not its license, not another theme file.
    for name in ["LICENSE", "theme/secret.txt", "assets", "none.html", ""] {
      XCTAssertEqual(answer("rapp-chars://table/\(name)").status, 404, name)
    }
    XCTAssertEqual(CharTableFiles(bundle: nil, cache: cache).answer(URL(string: "rapp-chars://table/index.html")!).status, 404)
  }

  /// A theme from the center service: WebP under the names the page asks for, its parts by their own names, its config.
  func testAThemeFromTheCenterService() throws {
    try Data(#"{"v":1}"#.utf8).write(to: cache.appendingPathComponent("files/ff66.json"))
    let routes = [
      "theme/table-bg.png": "files/bb22.webp", "theme/table-bg.webp": "files/bb22.webp", "theme/docs-1.webp": "files/bb22.webp",
      "theme/table-fg.png": "files/bb22.webp", "theme/table-fg.webp": "files/bb22.webp",
      "theme/theme.json": "files/ff66.json", "theme/outfits.json": "files/ff66.json", "theme/secret.txt": "files/ff66.json",
    ]
    try JSONSerialization.data(withJSONObject: routes).write(to: cache.appendingPathComponent("routes.json"))
    for name in ["table-bg.png", "table-bg.webp", "table-fg.webp", "docs-1.webp"] {
      let got = answer("rapp-chars://table/theme/\(name)")
      XCTAssertEqual(got.status, 200, name)
      XCTAssertEqual(got.type, "image/webp", name)
      XCTAssertEqual(got.data, Data("webp".utf8), name)
    }
    let config = answer("rapp-chars://table/theme/theme.json")
    XCTAssertEqual(config.type, "application/json")
    XCTAssertEqual(config.data, Data(#"{"v":1}"#.utf8))
    // The rest of the theme folder stays the app's, or nothing.
    XCTAssertEqual(answer("rapp-chars://table/theme/outfits.json").data, Data("[]".utf8))
    // A part this theme has not is not there: never the app's (table-chair.webp is in the bundle).
    for name in ["secret.txt", "table-chair.webp", "sub/table-bg.webp"] {
      XCTAssertEqual(answer("rapp-chars://table/theme/\(name)").status, 404, name)
    }
  }

  /// Puts [routes] in the cache's routes.json, with a config of the owner's theme in files/.
  private func route(_ routes: [String: String]) throws {
    try Data(#"{"v":1}"#.utf8).write(to: cache.appendingPathComponent("files/ff66.json"))
    try JSONSerialization.data(withJSONObject: routes).write(to: cache.appendingPathComponent("routes.json"))
  }

  /// Without a whole theme of the owner's, all of it is the app's: its pictures and its config, nothing of the cache's.
  func testTheAppsThemeIsUsedWholeWithoutAWholeOne() throws {
    let halves: [(String, [String: String])] = [
      ("no theme", [:]),
      ("no foreground", ["theme/table-bg.webp": "files/bb22.webp", "theme/table-bg.png": "files/bb22.webp"]),
      ("no backdrop", ["theme/table-fg.webp": "files/bb22.webp", "theme/docs-1.webp": "files/bb22.webp"]),
      ("a file that is gone", ["theme/table-bg.webp": "files/bb22.webp", "theme/table-fg.webp": "files/ee55.webp"]),
      ("one of each kind", ["theme/table-bg.webp": "files/bb22.webp", "theme/table-fg.png": "files/bb22.webp"]),
    ]
    let app = [
      "table-bg.webp": "app bg", "table-fg.webp": "app fg", "table-chair.webp": "app chair", "docs-1.webp": "app docs",
      "theme.json": "{}",
    ]
    func isTheApps(_ why: String) {
      for (name, text) in app {
        let got = answer("rapp-chars://table/theme/\(name)?v=3")
        XCTAssertEqual(got.status, 200, "\(why): \(name)")
        XCTAssertEqual(got.data, Data(text.utf8), "\(why): \(name)")
      }
      // The old names, which the bundle has not, lead nowhere: not to half a theme either.
      for name in ["table-bg.png", "table-fg.png", "docs-9.webp"] {
        XCTAssertEqual(answer("rapp-chars://table/theme/\(name)").status, 404, "\(why): \(name)")
      }
    }
    for (why, routes) in halves {
      try route(routes.merging(["theme/theme.json": "files/ff66.json"]) { a, _ in a })
      isTheApps(why)
    }
    try fm.removeItem(at: cache)
    isTheApps("no cache")
  }

  /// A computer's export has the old names and no config: its pictures, laid out by the app's theme.json.
  func testAThemeFromAComputersExport() throws {
    try route(["theme/table-bg.png": "files/cc33.png", "theme/table-fg.png": "files/aa11.png"])
    XCTAssertEqual(answer("rapp-chars://table/theme/table-bg.png").data, Data("bg".utf8))
    XCTAssertEqual(answer("rapp-chars://table/theme/theme.json").data, Data("{}".utf8))
    // The page asks for the standard names first: the app's would win over the owner's.
    for name in ["table-bg.webp", "table-fg.webp", "docs-1.webp"] {
      XCTAssertEqual(answer("rapp-chars://table/theme/\(name)").status, 404, name)
    }
  }

  /// The Recruit: the owner's comes as a pack (@default, in packs/index.json), the app's own is under default/.
  func testTheRecruitOfTheOwnerAndTheApps() throws {
    try route(["packs/@default/idle.webp": "files/bb22.webp"])
    XCTAssertEqual(answer("rapp-chars://table/packs/@default/idle.webp?v=1").data, Data("webp".utf8))
    XCTAssertEqual(answer("rapp-chars://table/default/character.json").data, Data(#"{"name":"app"}"#.utf8))
    XCTAssertEqual(answer("rapp-chars://table/default/idle.webp").data, Data("app idle".utf8))
    for name in ["default", "default/none.webp", "default/../LICENSE", "default/%2e%2e/LICENSE"] {
      XCTAssertEqual(answer("rapp-chars://table/\(name)").status, 404, name)
    }
  }

  func testPackFilesComeOnlyThroughRoutes() throws {
    let work = answer("rapp-chars://table/packs/d1/work.png?v=1735380000")
    XCTAssertEqual(work.status, 200)
    XCTAssertEqual(work.type, "image/png")
    XCTAssertEqual(work.data, Data([0x89, 0x50, 0x4E, 0x47]))
    let tint = answer("rapp-chars://table/packs/d1/tint/work.webp?v=2")
    XCTAssertEqual(tint.status, 200)
    XCTAssertEqual(tint.type, "image/webp")
    let bg = answer("rapp-chars://table/theme/table-bg.png")
    XCTAssertEqual(bg.status, 200)
    XCTAssertEqual(bg.data, Data("bg".utf8))
    let index = answer("rapp-chars://table/packs/index.json")
    XCTAssertEqual(index.status, 200)
    XCTAssertEqual(index.type, "application/json")
    XCTAssertEqual(index.data, Data(#"{"recruit":null,"packs":[]}"#.utf8))
    for path in [
      "packs/d/x.png", "packs/d1/none.png", "theme/table-chair.png", "files/aa11.png", "routes.json", "page-index.json",
      "packs/index.json/x",
    ] {
      XCTAssertEqual(answer("rapp-chars://table/\(path)").status, 404, path)
    }
    // No cache yet (nothing synced): the page falls back to its placeholders.
    try fm.removeItem(at: cache)
    XCTAssertEqual(answer("rapp-chars://table/packs/d1/work.png").status, 404)
    XCTAssertEqual(answer("rapp-chars://table/packs/index.json").status, 404)
    XCTAssertEqual(answer("rapp-chars://table/index.html").status, 200)
  }

  func testNothingOutsideBundleOrCache() throws {
    for text in [
      "rapp-chars://table/../secret.png", "rapp-chars://table/%2e%2e/secret.png", "rapp-chars://table/assets/../../secret.png",
      "rapp-chars://table/assets/%2E%2E/%2E%2E/secret.png", "rapp-chars://table/./index.html",
      "rapp-chars://table//index.html", "rapp-chars://table/" + outside.path,
      "rapp-chars://table/packs/../../secret.png", "rapp-chars://table/packs/%2e%2e/%2e%2e/cache/files/aa11.png",
      // Routes that lead out: a link in files/, a way up, an absolute path.
      "rapp-chars://table/packs/d1/out.png", "rapp-chars://table/packs/d1/up.png", "rapp-chars://table/packs/d1/abs.png",
      // Another host, another scheme.
      "rapp-chars://other/index.html", "rapp-app://table/index.html", "file://" + outside.path,
    ] {
      XCTAssertEqual(answer(text).status, 404, text)
      XCTAssertTrue(answer(text).data.isEmpty, text)
    }
    // A link in the bundle that leads out.
    try fm.createSymbolicLink(
      atPath: bundle.appendingPathComponent("assets/out.png").path, withDestinationPath: "../../secret.png")
    XCTAssertEqual(answer("rapp-chars://table/assets/out.png").status, 404)
  }

  func testOnlyOpenAndOnlyAfterATap() throws {
    func decide(_ text: String, mainFrame: Bool = true, tapped: Bool) -> CanvasNav {
      CharTableDecide.decide(URL(string: text)!, mainFrame: mainFrame, tapped: tapped)
    }
    let seat = "rapp-do:open?key=seat:d1"
    XCTAssertEqual(decide(seat, tapped: true), .act(URL(string: seat)!))
    XCTAssertEqual(decide("rapp-do:open?key=summary", tapped: true), .act(URL(string: "rapp-do:open?key=summary")!))
    XCTAssertEqual(decide(seat, tapped: false), .cancel)
    XCTAssertEqual(decide(seat, mainFrame: false, tapped: true), .cancel)
    for text in [
      "rapp-do:place?node=a&x=0&y=0&width=1&height=1", "rapp-do:hold?node=a", "rapp-do:openx?key=a", "rapp-do:",
      "https://example.com", "http://127.0.0.1:5173/index.html", "file:///etc/hosts", "rapp-chars://other/index.html",
      "rapp-app://table/index.html", "rapp-chars://table/index.html?x=1", "rapp-chars://table/index.html?lang=ja&x=1",
      "rapp-chars://table/assets/main.js", "rapp-chars://table/packs/d1/work.png", "rapp-chars://table/../index.html",
    ] {
      XCTAssertEqual(decide(text, tapped: true), .cancel, text)
    }
    for text in [
      "rapp-chars://table/index.html", "rapp-chars://table/index.html?lang=ja", "rapp-chars://table/index.html?lang=zh#a",
      // The probe page (debug builds open it), with any query. RunnerTests build Debug; a shipped build refuses it (#if DEBUG).
      "rapp-chars://table/probe.html", "rapp-chars://table/probe.html?gl=32&label=iphone-normal",
    ] {
      XCTAssertEqual(decide(text, tapped: false), .allow, text)
      XCTAssertEqual(decide(text, mainFrame: false, tapped: false), .cancel, text)
    }
    XCTAssertEqual(CharTableFiles.page(lang: "ja").absoluteString, "rapp-chars://table/index.html?lang=ja")
    XCTAssertEqual(CharTableFiles.page(lang: "a&b=c").absoluteString, "rapp-chars://table/index.html?lang=en")
    XCTAssertEqual(CharTableFiles.probe(query: "gl=32&label=x").absoluteString, "rapp-chars://table/probe.html?gl=32&label=x")
    XCTAssertEqual(CharTableFiles.probe(query: "").absoluteString, "rapp-chars://table/probe.html")
  }

  /// Power and heat as Dart hears them.
  func testPowerIsToldInPlainNames() {
    XCTAssertEqual(CharTablePower.thermal(.nominal), "nominal")
    XCTAssertEqual(CharTablePower.thermal(.fair), "fair")
    XCTAssertEqual(CharTablePower.thermal(.serious), "serious")
    XCTAssertEqual(CharTablePower.thermal(.critical), "critical")
    let told = CharTablePower.event(lowPower: true, thermal: .serious)
    XCTAssertEqual(told["what"] as? String, "power")
    XCTAssertEqual(told["lowPower"] as? Bool, true)
    XCTAssertEqual(told["thermal"] as? String, "serious")
  }

  @MainActor func testTheWebViewHasNoHandlersAndAStoreOfItsOwn() async throws {
    let ready = expectation(description: "ready")
    let table = CharTableWeb(id: "t", bundle: bundle, cache: cache, lang: "ja", tapped: { false }) {
      if $0["what"] as? String == "ready" { ready.fulfill() }
    }
    let config = table.web.configuration
    // What the page keeps is there when it opens again (rt-ios-persist), in a store no other page uses.
    XCTAssertTrue(config.websiteDataStore.isPersistent)
    XCTAssertEqual(config.websiteDataStore.identifier, CharTableStore.id)
    XCTAssertFalse(config.websiteDataStore === WKWebsiteDataStore.default())
    XCTAssertTrue(config.urlSchemeHandler(forURLScheme: CharTableFiles.scheme) is CharTableFiles)
    // One script, the shell's style (CharTableShell): no message handler comes with it.
    XCTAssertEqual(config.userContentController.userScripts.map(\.source), [CharTableShell.script.source])
    if #available(iOS 26.0, *) { XCTAssertTrue(table.web.scrollView.topEdgeEffect.isHidden, "no blur under the status bar") }
    XCTAssertFalse(table.web.isOpaque)
    await fulfillment(of: [ready], timeout: 10)
    func js(_ body: String) async throws -> Any? { try await table.web.callAsyncJavaScript(body, arguments: [:], contentWorld: .page) }
    XCTAssertEqual(table.web.url?.absoluteString, "rapp-chars://table/index.html?lang=ja")
    // No message handler at all: WebKit gives the page no window.webkit then.
    let webkit = try await js("return typeof window.webkit") as? String
    XCTAssertEqual(webkit, "undefined")
    let blocked = try await js("try { await fetch('https://e.test/x'); return 'fetched' } catch (e) { return 'blocked' }")
    XCTAssertEqual(blocked as? String, "blocked", "nothing from the network")
    let picture = try await js("const r = await fetch('packs/d1/work.png?v=9'); return r.status + ' ' + r.headers.get('content-type')")
    XCTAssertEqual(picture as? String, "200 image/png", "pictures from the cache, the version ignored")
  }

  /// The speaker's switch, who the bar talks to and what was not sent are in the page's localStorage: a table opened again
  /// (the same identifier, another web view) finds them; a wipe ([CharTableStore.forget]) leaves nothing.
  @MainActor func testTheSameStoreIsThereWhenTheTableOpensAgain() async throws {
    func open(_ id: String) async -> CharTableWeb {
      let ready = expectation(description: "ready \(id)")
      let table = CharTableWeb(id: id, bundle: bundle, cache: cache, lang: "en", tapped: { false }) {
        if $0["what"] as? String == "ready" { ready.fulfill() }
      }
      await fulfillment(of: [ready], timeout: 10)
      return table
    }
    func js(_ table: CharTableWeb, _ body: String) async throws -> Any? {
      try await table.web.callAsyncJavaScript(body, arguments: [:], contentWorld: .page)
    }
    await CharTableStore.forget()
    let first = await open("kept-1")
    _ = try await js(first, "localStorage.setItem('rt-ios-persist.test', 'on'); return null")
    let again = await open("kept-2")
    XCTAssertEqual(again.web.configuration.websiteDataStore.identifier, first.web.configuration.websiteDataStore.identifier)
    let kept = try await js(again, "return localStorage.getItem('rt-ios-persist.test')") as? String
    XCTAssertEqual(kept, "on", "kept from one opening to the next")
    await CharTableStore.forget()
    let wiped = await open("kept-3")
    let left = try await js(wiped, "return localStorage.getItem('rt-ios-persist.test')")
    XCTAssertTrue(left == nil || left is NSNull, "a wipe leaves nothing: \(String(describing: left))")
  }

  @MainActor func testNothingIsCalledBeforeTheFirstLoad() async throws {
    let ready = expectation(description: "ready")
    var told = [String]()
    let table = CharTableWeb(id: "t", bundle: bundle, cache: cache, lang: "en", tapped: { false }) {
      told.append($0["what"] as? String ?? "")
      if $0["what"] as? String == "ready" { ready.fulfill() }
    }
    for (method, args) in Self.calls { table.call(method, args) }
    await fulfillment(of: [ready], timeout: 10)
    func js(_ body: String) async throws -> Any? { try await table.web.callAsyncJavaScript(body, arguments: [:], contentWorld: .page) }
    let before = try await js("return JSON.stringify(calls)") as? String
    XCTAssertEqual(before, "[]", "what came before the load is dropped")

    for (method, args) in Self.calls { table.call(method, args) }
    var calls = ""
    for _ in 0..<100 {
      calls = (try? await js("return JSON.stringify(calls)")) as? String ?? ""
      if calls.contains("visible") { break }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTAssertEqual(
      calls,
      #"[["feed",{"v":1}],["packs"],["focus","d1"],["focus",null],["power",{"fps":30,"liveMax":2,"still":false}],["visible",false]]"#)

    // The probe page, in the same view: no second ready, and the page's calls are dropped there.
    table.call("probe", ["query": "gl=32&label=t"])
    for _ in 0..<100 {
      if table.web.url?.path == "/probe.html", !table.web.isLoading { break }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTAssertEqual(table.web.url?.absoluteString, "rapp-chars://table/probe.html?gl=32&label=t")
    let title = try await js("return document.title") as? String
    XCTAssertEqual(title, "probe")
    XCTAssertEqual(told, ["ready"])
  }

  /// The shell's style comes last on the page; the title's corner, once told, keeps the banner clear of it.
  @MainActor func testTheBannerClearsTheTitlesCorner() async throws {
    let ready = expectation(description: "ready")
    let table = CharTableWeb(id: "t", bundle: bundle, cache: cache, lang: "en", tapped: { false }) {
      if $0["what"] as? String == "ready" { ready.fulfill() }
    }
    await fulfillment(of: [ready], timeout: 10)
    func js(_ body: String) async throws -> Any? { try await table.web.callAsyncJavaScript(body, arguments: [:], contentWorld: .page) }
    let last = try await js("return document.head.lastElementChild.id") as? String
    XCTAssertEqual(last, "rapp-shell")
    table.call("bar", ["id": "t", "right": 140.0, "bottom": 60.0])
    var bar = ""
    for _ in 0..<100 {
      bar = (try? await js(
        "const s = document.documentElement.style; return s.getPropertyValue('--rapp-bar-right') + ' ' + s.getPropertyValue('--rapp-bar-bottom')"
      )) as? String ?? ""
      if bar.hasSuffix("px") { break }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTAssertEqual(bar, "140px 60px")
    let banner = try await js("""
      const b = document.createElement('div'); b.className = 'banner'; b.textContent = 'x'; document.body.append(b);
      const c = getComputedStyle(b), shown = [c.display, c.minHeight, c.paddingLeft].join(' ');
      b.hidden = true; return shown + ' ' + getComputedStyle(b).display
      """) as? String
    // The test page's text is 16 px: the words start 1em right of the corner; the strip reaches 6 px below it.
    XCTAssertEqual(banner, "flex 66px 156px none")
  }

  // MARK: the page's `rt` bridge (rt-ios-parity §2)

  private static let table = URL(string: "rapp-chars://table/index.html?lang=zh")!

  /// What Dart was asked through the bridge, and what the page got back.
  private final class Bridge {
    var asked = [(String, [String: Any])]()
    var answer: Any? = ["ok": true]
    var replies = [(Any?, String?)]()

    lazy var ask: CharTableRt.Ask = { [unowned self] op, args, reply in
      self.asked.append((op, args))
      let (value, error) = CharTableRt.answer(self.answer)
      reply(value, error)
    }

    func send(_ body: Any, from url: URL? = CharTableTests.table, mainFrame: Bool = true) {
      CharTableRt.handle(body, from: url, mainFrame: mainFrame, ask: ask) { self.replies.append(($0, $1)) }
    }

    var lastReply: [String: Any]? { replies.last?.0 as? [String: Any] }
    var lastError: String? { replies.last?.1 }
  }

  func testHelloListsOnlyTheOpsDartHasOfTheBridges() throws {
    let b = Bridge()
    b.answer = ["v": 1, "ops": ["log", "say", "stop", "view", "voice", "wardrobe", 7]]
    b.send(["op": "hello"])
    XCTAssertEqual(b.asked.map(\.0), ["hello"])
    XCTAssertEqual(b.lastReply?["v"] as? Int, 1)
    XCTAssertEqual(b.lastReply?["ops"] as? [String], ["log", "say", "stop", "view", "voice"])
    XCTAssertEqual(CharTableRt.ops, ["log", "say", "stop", "view", "voice", "tv", "speak", "onboard"])
    // onboard only with a center service (rt-ios-onboard): Dart lists it then, and so does the page.
    b.answer = ["v": 1, "ops": ["log", "say", "stop", "onboard"]]
    b.send(["op": "hello"])
    XCTAssertEqual(b.lastReply?["ops"] as? [String], ["log", "say", "stop", "onboard"])
    // tv only with a center service, speak only with a gateway: Dart lists them then, and so does the page.
    b.answer = ["v": 1, "ops": ["log", "say", "stop", "tv", "speak"]]
    b.send(["op": "hello"])
    XCTAssertEqual(b.lastReply?["ops"] as? [String], ["log", "say", "stop", "tv", "speak"])
    // No view without a browser, no voice without a recogniser: Dart leaves them out, and so does the page.
    b.answer = ["v": 1, "ops": ["log", "say", "stop"]]
    b.send(["op": "hello"])
    XCTAssertEqual(b.lastReply?["ops"] as? [String], ["log", "say", "stop"])
    // Dart not there: none, and the page hides all that needs them.
    b.answer = FlutterError(code: "none", message: "no bridge", details: nil)
    b.send(["op": "hello"])
    XCTAssertEqual(b.lastReply?["ops"] as? [String], [])
    XCTAssertNil(b.lastError)
  }

  func testSayIsAlwaysTheOwnersAndNoDeviceIsEveryone() throws {
    let b = Bridge()
    b.send(["op": "say", "device": "297283213", "text": "看一下日志", "queue": true, "trace": "rt-3"])
    var args = try XCTUnwrap(b.asked.last?.1)
    XCTAssertEqual(b.asked.last?.0, "say")
    XCTAssertEqual(args["device"] as? String, "297283213")
    XCTAssertEqual(args["text"] as? String, "看一下日志")
    XCTAssertEqual(args["queue"] as? Bool, true)
    XCTAssertEqual(args["owner"] as? Bool, true)
    XCTAssertEqual(args["trace"] as? String, "rt-3")
    XCTAssertNil(args["spoken"], "not asked: not there")
    // spoken-say: the speaker is on.
    b.send(["op": "say", "device": "d1", "text": "几点了", "spoken": true])
    XCTAssertEqual(try XCTUnwrap(b.asked.last?.1)["spoken"] as? Bool, true)
    b.send(["op": "say", "device": "d1", "text": "几点了", "spoken": "yes"])
    XCTAssertNil(try XCTUnwrap(b.asked.last?.1)["spoken"])
    // say-all: to every seated Host; only when true.
    b.send(["op": "say", "device": NSNull(), "text": "大家好", "all": true])
    XCTAssertEqual(try XCTUnwrap(b.asked.last?.1)["all"] as? Bool, true)
    b.send(["op": "say", "device": NSNull(), "text": "大家好", "all": 1])
    XCTAssertNil(try XCTUnwrap(b.asked.last?.1)["all"])
    for body: [String: Any] in [["op": "say", "text": "大家好"], ["op": "say", "device": NSNull(), "text": "大家好"]] {
      b.send(body)
      args = try XCTUnwrap(b.asked.last?.1)
      XCTAssertTrue(args["device"] is NSNull, "to everyone")
      XCTAssertEqual(args["owner"] as? Bool, true)
      XCTAssertEqual(args["queue"] as? Bool, false)
      XCTAssertNil(args["trace"])
    }
    // A number that is not one is left out; the words are not touched.
    b.send(["op": "say", "device": "d1", "text": " 好 ", "trace": "two words"])
    args = try XCTUnwrap(b.asked.last?.1)
    XCTAssertNil(args["trace"])
    XCTAssertEqual(args["text"] as? String, " 好 ")
  }

  func testWhatDidNotGoComesBackAsItCame() throws {
    let b = Bridge()
    let refused: [String: Any] = ["ok": false, "error": "no lead", "message": "还没有接话的人。用 @ 点一位"]
    b.answer = refused
    b.send(["op": "say", "text": "大家好"])
    XCTAssertEqual(b.lastReply as NSDictionary?, refused as NSDictionary)
    XCTAssertNil(b.lastError)
    let blocked: [String: Any] = ["ok": false, "error": "blocked", "message": "它在等你回答", "ask": ["msg": "要删掉吗？"]]
    b.answer = blocked
    b.send(["op": "say", "device": "d1", "text": "好"])
    XCTAssertEqual(b.lastReply as NSDictionary?, blocked as NSDictionary)
    // Dart's own failure rejects the page's call with its words; an answer that is none, too.
    b.answer = FlutterError(code: "usage", message: "text", details: nil)
    b.send(["op": "say", "device": "d1", "text": "好"])
    XCTAssertNil(b.replies.last?.0)
    XCTAssertEqual(b.lastError, "text")
    b.answer = FlutterMethodNotImplemented
    b.send(["op": "stop", "device": "d1"])
    XCTAssertEqual(b.lastError, "unsupported")
    b.answer = nil
    b.send(["op": "stop", "device": "d1"])
    XCTAssertEqual(b.lastError, "no answer")
  }

  func testLogReadsAtMostFiftyTurns() throws {
    let b = Bridge()
    for (limit, sent) in [(500, 50), (0, 1), (-3, 1), (12, 12), (50, 50)] {
      b.send(["op": "log", "device": "d1", "limit": limit])
      XCTAssertEqual(b.asked.last?.1["limit"] as? Int, sent, "\(limit)")
      XCTAssertEqual(b.asked.last?.1["device"] as? String, "d1")
    }
    b.send(["op": "log", "device": "d1"])
    XCTAssertEqual(b.asked.last?.1["limit"] as? Int, CharTableRt.limitMax)
    b.send(["op": "log", "device": "d1", "limit": "9"])
    XCTAssertEqual(b.asked.last?.1["limit"] as? Int, 50)
    XCTAssertEqual(CharTableRt.limitMax, 50)
    XCTAssertEqual(Set(b.asked.map(\.0)), ["log"])
  }

  func testViewOpensOnlyAPathOrAWebAddress() throws {
    let b = Bridge()
    // rt-doc-open: relative, Windows with \\?\, a blank and Chinese, as a Host wrote them on its device
    let fine = ["https://e.test/a?b=1", "http://localhost:5173/", "/Users/me/notes/a.md", "~/sotvault/x.md", #"C:\Users\me\a.md"#,
      "notes/a.md", "./a.md", "docs/周 报.md", #"\\?\C:\w\a.md"#]
    for target in fine {
      b.send(["op": "view", "target": target, "device": "d1"])
      XCTAssertEqual(b.asked.last?.1["target"] as? String, target, target)
      XCTAssertEqual(b.asked.last?.1["device"] as? String, "d1")
    }
    b.send(["op": "view", "target": "https://e.test"])
    XCTAssertNil(b.asked.last?.1["device"], "a device only when the page names one")
    let asked = b.asked.count
    let no: [Any] = [
      "javascript:alert(1)", "file:///etc/passwd", "rapp-do:open?key=summary", "rapp-chars://table/index.html",
      "data:text/html,x", "//e.test/x", #"\\server\a"#, "-a.md", " /Users/me/a.md", "/Users/me/a\nb.md", "", "https://",
      "https://e.test/a b", 7, NSNull(),
    ]
    for target in no {
      b.send(["op": "view", "target": target])
      XCTAssertEqual(b.lastError, "target", "\(target)")
      XCTAssertNil(b.replies.last?.0)
    }
    b.send(["op": "view"])
    XCTAssertEqual(b.lastError, "target")
    b.send(["op": "view", "target": "/a.md", "device": "a b"])
    XCTAssertEqual(b.lastError, "device")
    // Relative, with no device: it is a file only on the device of the Host that wrote it.
    b.send(["op": "view", "target": "notes/a.md"])
    XCTAssertEqual(b.lastError, "device")
    XCTAssertEqual(b.asked.count, asked, "nothing refused reached Dart")
  }

  /// rt-docs: a paper on a Host's desk is opened by its address; Dart finds its device and session in it.
  func testViewTakesTheAddressOfAFileAHostHandedOver() throws {
    let b = Bridge()
    let addr = "rapp://297283213/term:pty:1798438389T00/Users/bruce/git/x/%E5%91%A8%E6%8A%A5.md"
    b.send(["op": "view", "addr": addr])
    XCTAssertEqual(b.asked.last?.0, "view")
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["addr": addr], "the address alone")
    let asked = b.asked.count
    let no: [Any] = [
      "https://e.test/a", "rapp://297283213/term:pty:1", "rapp:///term:pty:1/a.md", "rapp://a b/term:pty:1/a.md",
      "rapp://297283213/term:pty:1/a b.md", "rapp://297283213/term:pty:1/a\nb.md", "rapp://297283213//a.md", "", 7,
    ]
    for a in no {
      b.send(["op": "view", "addr": a])
      XCTAssertEqual(b.lastError, "addr", "\(a)")
    }
    XCTAssertEqual(b.asked.count, asked, "nothing refused reached Dart")
    XCTAssertTrue(CharTableRt.isAddr(addr))
  }

  func testOnlyTheTablesOwnPageMayAsk() throws {
    let b = Bridge()
    b.send(["op": "hello"], mainFrame: false)
    b.send(["op": "hello"], from: URL(string: "rapp-chars://table/probe.html?gl=32"))
    b.send(["op": "hello"], from: URL(string: "https://e.test/index.html"))
    b.send(["op": "hello"], from: URL(string: "rapp-chars://table/assets/index.html"))
    b.send(["op": "hello"], from: nil)
    XCTAssertTrue(b.asked.isEmpty)
    XCTAssertEqual(b.replies.count, 5)
    XCTAssertTrue(b.replies.allSatisfy { $0.0 == nil && $0.1 != nil })
    CharTableRt.handle(["op": "hello"], from: Self.table, mainFrame: true, ask: nil) { b.replies.append(($0, $1)) }
    XCTAssertEqual(b.lastError, "no bridge")
  }

  func testArgumentsThatAreWrongAreRefusedHere() throws {
    let b = Bridge()
    let wrong: [(Any, String)] = [
      ("hello", "op"), (["op": "wardrobe"], "op"), (["text": "x"], "op"),
      (["op": "say", "device": "d1"], "text"), (["op": "say", "device": "d1", "text": " \n "], "text"),
      (["op": "say", "device": "a b", "text": "x"], "device"), (["op": "say", "device": 7, "text": "x"], "device"),
      (["op": "stop"], "device"), (["op": "log", "device": ""], "device"),
      (["op": "voice", "action": "louder"], "action"), (["op": "voice"], "action"),
    ]
    for (body, why) in wrong {
      b.send(body)
      XCTAssertEqual(b.lastError, why, "\(body)")
    }
    XCTAssertTrue(b.asked.isEmpty)
    for action in ["start", "stop", "cancel"] {
      b.send(["op": "voice", "action": action])
      XCTAssertEqual(b.asked.last?.0, "voice")
      XCTAssertEqual(b.asked.last?.1["action"] as? String, action)
    }
  }

  // MARK: tv and speak (rt-ios-tv-speak)

  func testTvArgumentsAreCheckedHere() throws {
    let b = Bridge()
    b.send(["op": "tv", "action": "now"])
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "now"])
    b.send(["op": "tv", "action": "show", "name": "鱼缸"])
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "show", "name": "鱼缸"])
    b.send(["op": "tv", "action": "meeting", "ifSeq": 17])
    XCTAssertEqual(b.asked.last?.1["ifSeq"] as? Int64, 17)
    for body: [String: Any] in [["op": "tv", "action": "meeting"], ["op": "tv", "action": "meeting", "ifSeq": NSNull()]] {
      b.send(body)
      XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "meeting"], "no ifSeq: back whatever is on")
    }
    let asked = b.asked.count
    let wrong: [([String: Any], String)] = [
      (["op": "tv"], "action"), (["op": "tv", "action": "louder"], "action"), (["op": "tv", "action": "show"], "name"),
      (["op": "tv", "action": "show", "name": ""], "name"), (["op": "tv", "action": "show", "name": "a\nb"], "name"),
      (["op": "tv", "action": "show", "name": String(repeating: "字", count: 21)], "name"),
      (["op": "tv", "action": "show", "name": 7], "name"), (["op": "tv", "action": "meeting", "ifSeq": -1], "ifSeq"),
      (["op": "tv", "action": "meeting", "ifSeq": 1.5], "ifSeq"), (["op": "tv", "action": "meeting", "ifSeq": "4"], "ifSeq"),
      (["op": "tv", "action": "meeting", "ifSeq": true], "ifSeq"),
    ]
    for (body, why) in wrong {
      b.send(body)
      XCTAssertEqual(b.lastError, why, "\(body)")
    }
    XCTAssertEqual(b.asked.count, asked, "nothing refused reached Dart")
    XCTAssertEqual(CharTableRt.channel(String(repeating: "字", count: 20)), String(repeating: "字", count: 20))
  }

  /// rt-ios-onboard: the page's onboarding as the round-table window's `rapp host onboard` / `face pick` take it.
  func testOnboardArgumentsAreCheckedHere() throws {
    let b = Bridge()
    let d = "278612169"
    b.send(["op": "onboard", "action": "show", "device": d])
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "show", "device": d])
    b.send(["op": "onboard", "action": "files", "device": d])
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "files", "device": d])
    b.send(["op": "onboard", "action": "start", "device": d, "note": "话少，声音低一点", "only": "voice"])
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "start", "device": d, "note": "话少，声音低一点", "only": "voice"])
    b.send(["op": "onboard", "action": "start", "device": d, "note": NSNull()])
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "start", "device": d])
    b.send(["op": "onboard", "action": "again", "device": d, "which": "voice", "words": "再沉一点"])
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "again", "device": d, "which": "voice", "words": "再沉一点"])
    b.send(["op": "onboard", "action": "pick", "device": d, "which": "face", "n": 2])
    XCTAssertEqual(b.asked.last?.1["n"] as? Int, 2)
    XCTAssertEqual(b.asked.last?.1["which"] as? String, "face")
    b.send(["op": "onboard", "action": "start", "device": d, "note": String(repeating: "字", count: CharTableRt.noteMax)])
    let asked = b.asked.count
    let long = String(repeating: "字", count: CharTableRt.noteMax + 1)
    let wrong: [([String: Any], String)] = [
      (["op": "onboard"], "action"), (["op": "onboard", "action": "seal", "device": d], "action"),
      (["op": "onboard", "action": "show"], "device"), (["op": "onboard", "action": "show", "device": "a b"], "device"),
      (["op": "onboard", "action": "start", "device": d, "only": "face"], "only"),
      (["op": "onboard", "action": "start", "device": d, "note": 3], "note"),
      (["op": "onboard", "action": "start", "device": d, "note": long], "note"),
      (["op": "onboard", "action": "again", "device": d], "which"),
      (["op": "onboard", "action": "again", "device": d, "which": "hair"], "which"),
      (["op": "onboard", "action": "again", "device": d, "which": "face", "words": long], "words"),
      (["op": "onboard", "action": "pick", "device": d, "n": 1], "which"),
      (["op": "onboard", "action": "pick", "device": d, "which": "face"], "n"),
      (["op": "onboard", "action": "pick", "device": d, "which": "face", "n": 0], "n"),
      (["op": "onboard", "action": "pick", "device": d, "which": "face", "n": 10], "n"),
      (["op": "onboard", "action": "pick", "device": d, "which": "face", "n": 1.5], "n"),
      (["op": "onboard", "action": "pick", "device": d, "which": "face", "n": "1"], "n"),
      (["op": "onboard", "action": "pick", "device": d, "which": "face", "n": true], "n"),
    ]
    for (body, why) in wrong {
      b.send(body)
      XCTAssertEqual(b.lastError, why, "\(body)")
    }
    XCTAssertEqual(b.asked.count, asked, "nothing refused reached Dart")
  }

  /// rt-ios-onboard: the candidates Dart put in the cache's `onboard/<device>/`, by their names only; a recording as WAV, so
  /// the page can fetch it.
  func testTheOnboardingsCandidatesAreServedFromTheCache() throws {
    let dir = cache.appendingPathComponent("onboard/278612169")
    try fm.createDirectory(at: dir, withIntermediateDirectories: true)
    let wav = Data("RIFF....WAVE".utf8), png = Data([0x89, 0x50, 0x4e, 0x47])
    try wav.write(to: dir.appendingPathComponent("v1-0123456789ab.wav"))
    try png.write(to: dir.appendingPathComponent("c2-0123456789ab.png"))
    try png.write(to: dir.appendingPathComponent("face.png"))
    try fm.createSymbolicLink(atPath: dir.appendingPathComponent("c3-0123456789ab.png").path, withDestinationPath: outside.path)
    let files = CharTableFiles(bundle: bundle, cache: cache)
    func answer(_ s: String) -> CharTableFiles.Answer { files.answer(URL(string: s)!) }
    let v = answer("rapp-chars://table/onboard/278612169/v1-0123456789ab.wav")
    XCTAssertEqual(v.status, 200)
    XCTAssertEqual(v.type, "audio/wav")
    XCTAssertEqual(v.data, wav)
    let c = answer("rapp-chars://table/onboard/278612169/c2-0123456789ab.png")
    XCTAssertEqual(c.status, 200)
    XCTAssertEqual(c.type, "image/png")
    XCTAssertEqual(c.data, png)
    for path in [
      "onboard/278612169/face.png", "onboard/278612169/c3-0123456789ab.png", "onboard/278612169/c2-0123456789AB.png",
      "onboard/278612169/c0-0123456789ab.png", "onboard/278612169/c2-0123456789ab.html", "onboard/278612169",
      "onboard/2786.12169/c2-0123456789ab.png", "onboard/../onboard/278612169/c2-0123456789ab.png",
      "onboard/278612169/x/c2-0123456789ab.png", "onboard/c2-0123456789ab.png",
    ] {
      XCTAssertEqual(answer("rapp-chars://table/\(path)").status, 404, path)
    }
  }

  /// phone-speak-stutter: the app plays a line itself (`play: native`) where Dart says so, and only then.
  func testHelloSaysTheAppPlaysOnlyWhenDartSaysSoWithSpeak() throws {
    let b = Bridge()
    b.answer = ["v": 1, "ops": ["log", "say", "stop", "speak"], "speakPlay": ["native"]]
    b.send(["op": "hello"])
    XCTAssertEqual(b.lastReply?["speakPlay"] as? [String], ["native"])
    b.answer = ["v": 1, "ops": ["log", "say", "stop"], "speakPlay": ["native"]]
    b.send(["op": "hello"])
    XCTAssertNil(b.lastReply?["speakPlay"], "no speak, no playing")
    b.answer = ["v": 1, "ops": ["log", "say", "stop", "speak"], "speakPlay": ["loud", 7]]
    b.send(["op": "hello"])
    XCTAssertNil(b.lastReply?["speakPlay"], "only native")
  }

  func testSpeakStartTakesPlayNativeAndNothingElse() throws {
    let b = Bridge()
    let start: [String: Any] = ["op": "speak", "action": "start", "device": "297283213", "text": "好", "token": "t"]
    b.send(start.merging(["play": "native"]) { $1 })
    XCTAssertEqual(
      b.asked.last?.1 as? [String: String], ["action": "start", "device": "297283213", "text": "好", "token": "t", "play": "native"])
    // anything else: the page plays it, as before
    b.send(start.merging(["play": "speaker"]) { $1 })
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "start", "device": "297283213", "text": "好", "token": "t"])
    b.send(start.merging(["play": 1]) { $1 })
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "start", "device": "297283213", "text": "好", "token": "t"])
  }

  func testTheAppsPlayerTurnsPcmIntoFloatsAndReadsItsLevel() throws {
    let f = try XCTUnwrap(AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 24000, channels: 1, interleaved: false))
    // 0, the loudest up, the loudest down, -1, and an odd last byte that is no sample
    let pcm = Data([0x00, 0x00, 0xFF, 0x7F, 0x00, 0x80, 0xFF, 0xFF, 0x12])
    let buf = try XCTUnwrap(CharTableSound.buffer(pcm, f))
    XCTAssertEqual(buf.frameLength, 4)
    let d = try XCTUnwrap(buf.floatChannelData?[0])
    XCTAssertEqual(d[0], 0)
    XCTAssertEqual(d[1], 1)
    XCTAssertEqual(d[2], -1)
    XCTAssertEqual(d[3], -1 / 32768, accuracy: 1e-9)
    XCTAssertNil(CharTableSound.buffer(Data([0x01]), f), "no whole sample")
    XCTAssertEqual(CharTableSound.level(buf), 1, "loud: the ring is full")
    let quiet = try XCTUnwrap(CharTableSound.buffer(Data(count: 480), f))
    XCTAssertEqual(CharTableSound.level(quiet), 0)
  }

  /// The player's bookkeeping: an end with nothing left answers at once, a stop answers a waiting end, another line's
  /// token changes nothing. (That it sounds with the ring switch on is checked on the phone: the report's steps.)
  func testTheAppsPlayerEndsAndStops() throws {
    let s = CharTableSound()
    var ends = [[String: Any]]()
    s.end("a") { ends.append($0) }
    XCTAssertEqual(ends.count, 1, "nothing playing: at once")
    s.begin("a", rate: 24000)
    XCTAssertEqual(s.token, "a")
    s.feed("b", Data(count: 4800))
    XCTAssertEqual(s.queued, 0, "not the line playing")
    s.stop("b")
    XCTAssertEqual(s.token, "a", "another line's stop changes nothing")
    s.stop("a")
    XCTAssertNil(s.token)
    XCTAssertEqual(s.queued, 0)
  }

  func testSpeakArgumentsAreCheckedHere() throws {
    let b = Bridge()
    b.send(["op": "speak", "action": "start", "device": "297283213", "text": " 活干完了。 ", "token": "rt-7"])
    XCTAssertEqual(
      b.asked.last?.1 as? [String: String], ["action": "start", "device": "297283213", "text": "活干完了。", "token": "rt-7"])
    b.send(["op": "speak", "action": "stop", "token": "rt-7"])
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "stop", "token": "rt-7"])
    b.send(["op": "speak", "action": "stop"])
    XCTAssertEqual(b.asked.last?.1 as? [String: String], ["action": "stop"], "no token: every line")
    let asked = b.asked.count
    let start: [String: Any] = ["op": "speak", "action": "start", "device": "297283213", "text": "好", "token": "t"]
    let wrong: [([String: Any], String)] = [
      (["op": "speak"], "action"), (["op": "speak", "action": "louder"], "action"),
      (start.merging(["device": "a b"]) { $1 }, "device"), (start.merging(["device": NSNull()]) { $1 }, "device"),
      (start.merging(["text": " \n "]) { $1 }, "text"), (start.merging(["text": 7]) { $1 }, "text"),
      (start.merging(["text": String(repeating: "字", count: 2001)]) { $1 }, "text"),
      (start.merging(["token": "a b"]) { $1 }, "token"), (start.merging(["token": NSNull()]) { $1 }, "token"),
      (start.merging(["token": String(repeating: "a", count: 65)]) { $1 }, "token"),
      (["op": "speak", "action": "stop", "token": 7], "token"),
    ]
    for (body, why) in wrong {
      b.send(body)
      XCTAssertEqual(b.lastError, why, "\(body)")
    }
    XCTAssertEqual(b.asked.count, asked, "nothing refused reached Dart")
    b.send(start.merging(["text": String(repeating: "字", count: 2000)]) { $1 })
    XCTAssertEqual(b.asked.count, asked + 1, "2000 is the most")
    // What Dart answers comes back as it came: a line that was stopped too.
    b.answer = ["ok": false, "error": "stopped", "message": "停了"]
    b.send(start)
    XCTAssertEqual(b.lastReply?["error"] as? String, "stopped")
  }

  func testTheTvsFileIsServedWholeOrInRanges() throws {
    let name = String(repeating: "ab", count: 16) + ".mp4"
    try fm.createDirectory(at: cache.appendingPathComponent("tv"), withIntermediateDirectories: true)
    let bytes = Data((0..<100).map { UInt8($0) })
    try bytes.write(to: cache.appendingPathComponent("tv/\(name)"))
    let url = URL(string: "rapp-chars://table/tv/\(name)")!
    let files = CharTableFiles(bundle: bundle, cache: cache)
    let whole = files.answer(url)
    XCTAssertEqual(whole.status, 200)
    XCTAssertEqual(whole.type, "video/mp4")
    XCTAssertEqual(whole.data, bytes)
    XCTAssertEqual(whole.headers["Accept-Ranges"], "bytes")
    let part = files.answer(url, range: "bytes=10-19")
    XCTAssertEqual(part.status, 206)
    XCTAssertEqual(part.data, bytes.subdata(in: 10..<20))
    XCTAssertEqual(part.headers["Content-Range"], "bytes 10-19/100")
    XCTAssertEqual(files.answer(url, range: "bytes=90-").data, bytes.subdata(in: 90..<100))
    XCTAssertEqual(files.answer(url, range: "bytes=-5").headers["Content-Range"], "bytes 95-99/100")
    XCTAssertEqual(files.answer(url, range: "bytes=95-500").data.count, 5)
    for bad in ["bytes=100-", "bytes=20-10", "items=0-1", "bytes=-0"] {
      XCTAssertEqual(files.answer(url, range: bad).status, 416, bad)
      XCTAssertEqual(files.answer(url, range: bad).headers["Content-Range"], "bytes */100", bad)
    }
    XCTAssertEqual(CharTableFiles.type(of: URL(fileURLWithPath: "/a.JPG")), "image/jpeg")
    // Only a name Dart gives, right in tv/: not another file of the cache, not a link out of it.
    try fm.createSymbolicLink(
      atPath: cache.appendingPathComponent("tv/\(String(repeating: "cd", count: 16)).png").path, withDestinationPath: outside.path)
    for path in [
      "tv/\(String(repeating: "cd", count: 16)).png", "tv/\(String(repeating: "AB", count: 16)).mp4", "tv/a.mp4",
      "tv/\(String(repeating: "ab", count: 16)).html", "tv/../files/aa11.png", "tv", "tv/x/\(name)",
    ] {
      XCTAssertEqual(answer("rapp-chars://table/\(path)").status, 404, path)
    }
  }

  func testAnInnerFrameGoesOnlyWhereTheTvPlaysFrom() throws {
    let tv = "https://e.test"
    func d(_ s: String, main: Bool = false, tv: String? = tv) -> CanvasNav {
      CharTableDecide.decide(URL(string: s)!, mainFrame: main, tapped: false, tv: tv)
    }
    XCTAssertEqual(d("https://e.test/live?k=1"), .allow)
    XCTAssertEqual(d("https://e.test:443/a"), .allow)
    for no in ["https://e.test.evil/a", "http://e.test/a", "https://e.test:8443/a", "https://x.e.test/a", "rapp-do:open?key=x"] {
      XCTAssertEqual(d(no), .cancel, no)
    }
    XCTAssertEqual(d("https://e.test/a", tv: nil), .cancel, "nothing on: no inner frame anywhere")
    XCTAssertEqual(d("https://e.test/a", main: true), .cancel, "the page itself never goes there")
    XCTAssertEqual(d("rapp-chars://table/index.html", main: true), .allow)
  }

  func testTheTvsRuleLetsOnlyItsOriginThrough() throws {
    XCTAssertEqual(CharTableTv.origin(of: URL(string: "http://127.0.0.1:28011/cam/i.m3u8?k=s")!), "http://127.0.0.1:28011")
    XCTAssertEqual(CharTableTv.origin(of: URL(string: "https://E.test:443/a")!), "https://e.test")
    XCTAssertEqual(CharTableTv.origin(of: URL(string: "http://e.test:80/")!), "http://e.test")
    XCTAssertNil(CharTableTv.origin(of: URL(string: "rapp-chars://table/tv/a.png")!))
    XCTAssertNil(CharTableTv.origin(of: URL(string: "file:///etc/passwd")!))
    for ok in ["https://e.test", "http://127.0.0.1:28011"] { XCTAssertEqual(CharTableTv.checked(ok), ok) }
    for no in ["https://e.test/", "https://e.test/a", "rtsp://cam", "javascript:1", "", "https://e.test:443"] {
      XCTAssertNil(CharTableTv.checked(no), no)
    }
    XCTAssertNil(CharTableTv.checked(nil))
    let rules = try XCTUnwrap(
      JSONSerialization.jsonObject(with: Data(CharTableTv.json("http://127.0.0.1:28011").utf8)) as? [[String: [String: String]]])
    XCTAssertEqual(rules.map { $0["trigger"]?["url-filter"] }, ["^https?:", "^wss?:", "^ftp:", #"^http://127\.0\.0\.1:28011/"#])
    XCTAssertEqual(rules.map { $0["action"]?["type"] }, ["block", "block", "block", "ignore-previous-rules"])
  }

  /// In WebKit: rt.speak is pushed to the page; media plays without a tap of its own; the TV's rule goes on and off.
  @MainActor func testThePageGetsSpeakAndTheTvsWayOut() async throws {
    let ready = expectation(description: "ready")
    let table = CharTableWeb(id: "t", bundle: bundle, cache: cache, lang: "zh", tapped: { false }, rt: Bridge().ask) {
      if $0["what"] as? String == "ready" { ready.fulfill() }
    }
    await fulfillment(of: [ready], timeout: 10)
    XCTAssertEqual(table.web.configuration.mediaTypesRequiringUserActionForPlayback, [])
    XCTAssertTrue(table.web.configuration.allowsInlineMediaPlayback)
    table.call("speak", ["id": "t", "speak": #"{"token":"a","sampleRate":24000}"#])
    var calls = ""
    for _ in 0..<100 {
      calls = (try? await table.web.callAsyncJavaScript("return JSON.stringify(calls)", arguments: [:], contentWorld: .page)) as? String ?? ""
      if calls.contains("speak") { break }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTAssertEqual(calls, #"[["speak",{"token":"a","sampleRate":24000}]]"#)
    let on = expectation(description: "on")
    table.allowTv("http://127.0.0.1:28011") { on.fulfill() }
    await fulfillment(of: [on], timeout: 10)
    XCTAssertEqual(table.tv, "http://127.0.0.1:28011")
    let bad = expectation(description: "bad")
    table.allowTv("https://e.test/a?k=1") { bad.fulfill() }
    await fulfillment(of: [bad], timeout: 10)
    XCTAssertNil(table.tv, "not an origin: nothing let through")
    CharTableWeb.audio()
    XCTAssertEqual(AVAudioSession.sharedInstance().category, .playback)
  }

  /// In WebKit: the page has the bridge, its replies and rejections arrive, and rt.voice is pushed to it.
  @MainActor func testThePageHasTheRtBridge() async throws {
    let ready = expectation(description: "ready")
    let b = Bridge()
    b.answer = ["v": 1, "ops": ["log", "say", "stop"]]
    let table = CharTableWeb(id: "t", bundle: bundle, cache: cache, lang: "zh", tapped: { false }, rt: b.ask) {
      if $0["what"] as? String == "ready" { ready.fulfill() }
    }
    await fulfillment(of: [ready], timeout: 10)
    func js(_ body: String) async throws -> Any? { try await table.web.callAsyncJavaScript(body, arguments: [:], contentWorld: .page) }
    let kind = try await js("return typeof window.webkit.messageHandlers.rt.postMessage") as? String
    XCTAssertEqual(kind, "function")
    let hello = try await js("return JSON.stringify(await window.webkit.messageHandlers.rt.postMessage({op: 'hello'}))") as? String
    let helloObj = try hello.flatMap { $0.data(using: .utf8) }.flatMap { try JSONSerialization.jsonObject(with: $0) as? NSDictionary }
    XCTAssertEqual(helloObj, ["v": 1, "ops": ["log", "say", "stop"]] as NSDictionary)
    let refused = try await js("""
      try { await window.webkit.messageHandlers.rt.postMessage({op: 'view', target: 'javascript:1'}); return 'went' }
      catch (e) { return 'refused: ' + (e.message || e) }
      """) as? String
    XCTAssertEqual(refused, "refused: target")
    XCTAssertEqual(b.asked.map(\.0), ["hello"])
    table.call("voice", ["id": "t", "voice": #"{"partial":"今天"}"#])
    var calls = ""
    for _ in 0..<100 {
      calls = (try? await js("return JSON.stringify(calls)")) as? String ?? ""
      if calls.contains("voice") { break }
      try await Task.sleep(nanoseconds: 50_000_000)
    }
    XCTAssertEqual(calls, #"[["voice",{"partial":"今天"}]]"#)
  }

  static let calls: [(String, [String: Any])] = [
    ("feed", ["feed": #"{"v":1}"#]), ("packs", [:]), ("focus", ["device": "d1"]), ("focus", ["device": NSNull()]),
    ("power", ["power": #"{"fps":30,"liveMax":2,"still":false}"#]), ("visible", ["on": false]),
  ]
}
