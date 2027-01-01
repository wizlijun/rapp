import AVFoundation
import Flutter
import UIKit
import WebKit

// The character table on iOS (round-table iOS spec §6, plan Task 9): the page from rapp-roundtable's iOS bundle
// (gui/assets/pages/char-table) in a web view, its pictures from the cache Dart fills, and the one thing it may say: a
// tap on a seat, and the `rt` bridge ([CharTableRt]: chat log, say, stop, view, voice, tv, speak, onboard, done by Dart).
//
// The view `rapp/char-table`, creation params `{id: String, lang: "zh"|"en"|"ja"}`. The channel `rapp/char-table`,
// every call with the view's `id`:
//   Dart → native
//     feed    {id, feed: String}     JSON of {v: 1, chat, metric, error}     → rt.feed(JSON.parse(feed))
//     packs   {id}                                                           → rt.packs()
//     focus   {id, device: String?}  a device, or nil for none                → rt.focus(device)
//     power   {id, power: String}    JSON of {fps, liveMax, still}           → rt.power(JSON.parse(power))
//     visible {id, on: Bool}                                                 → rt.visible(on)
//     bar     {id, right, bottom}    where the title's corner reaches (CSS px) → --rapp-bar-right, --rapp-bar-bottom
//     voice   {id, voice: String}    JSON of {partial} or {error, message}    → rt.voice(JSON.parse(voice)), if the page has it
//     speak   {id, speak: String}    JSON of {token, sampleRate|pcm|end}      → rt.speak(JSON.parse(speak)), if the page has it
//     audio   {id}                   the page's sound plays now: the audio session for playback (the ring switch aside)
//     tv      {id, allow: String?}   the TV plays from this origin (scheme://host[:port]): it alone gets through the
//                                    offline rule, and an iframe may go there; nil: nothing. Answered once it is so
//     close   {id}                   the view goes, with its page
//     probe   {id, query: String}    the same view loads probe.html?<query> (Dart calls it in debug builds only)
//   Calls before the page has loaded, and while the probe page is up, are dropped: Dart sends everything again on ready.
//   native → Dart: `event {id, what, …}`
//     ready                          the page has loaded and has window.rt
//     do      {url}                  rapp-do:open?key=…, right after a tap (or under VoiceOver)
//     failed                         the page's process ended again too soon; it is not loaded again
//     power   {lowPower: Bool, thermal: "nominal"|"fair"|"serious"|"critical"}  when the view is made and on every change
//   native → Dart: `rt {id, op, args}`, the page's `rt` bridge ([CharTableRt]) checked: Dart's answer is the page's reply
//
// <cache> is Application Support/rapp/char-table: `page-index.json` (served as packs/index.json), `routes.json`
// (`{"packs/<device>/<rel>": "files/<sha>.<ext>", "theme/table-bg.png": "files/…"}`; a theme from the center service has
// its `theme/theme.json` there too; one without both backdrop and foreground is not used at all, the bundle's is),
// `files/`, `tv/`: the file on the TV now (`tv/<32 hex>.<ext>`, served as itself, in ranges for a video), and `onboard/<device>/`:
// the candidates of a Host's onboarding (`c1-<12 hex>.png`, `v1-<12 hex>.wav`…, served as themselves). Dart writes them.

/// Answers `rapp-chars://table/<path>` by the path (a query, such as a picture's `?v=<version>`, changes nothing):
/// the page's own files from the bundle (the Recruit it falls back to, `default/`, among them), `packs/index.json` and the
/// packs' pictures from the cache, the theme from the cache or the bundle ([theme]), the TV's file from the cache's `tv/`
/// (with a `Range`, the part asked for: a video is played in ranges), the candidates of an onboarding from its `onboard/`,
/// and nothing else.
final class CharTableFiles: NSObject, WKURLSchemeHandler {
  static let scheme = "rapp-chars"
  private static let host = "table"
  /// The bundle's files the page may have: these, and whatever is under [bundleFolders].
  private static let bundleFiles: Set<String> = ["index.html", "probe.html", "theme/outfits.json"]
  private static let bundleFolders = ["assets/", "p2l/", "probe/", "default/"]
  /// Whether [path] is a picture of the theme ([theme]). It is typed by the file it leads to: `theme/table-bg.png` may be
  /// a WebP.
  static func isThemePicture(_ path: String) -> Bool {
    path.wholeMatch(of: #/theme\/[a-z0-9-]{1,32}\.(png|webp)/#) != nil
  }

  /// The page, in [lang] (letters, and a region after a `-` or `_`; anything else is `en`).
  static func page(lang: String) -> URL {
    let ok = lang.wholeMatch(of: #/[A-Za-z]{2,3}([-_][A-Za-z0-9]{1,8})?/#) != nil
    return URL(string: "\(scheme)://\(host)/index.html?lang=\(ok ? lang : "en")")!
  }

  /// The probe page with [query] (debug builds; spec §9.3). A query that makes no address is left out.
  static func probe(query: String) -> URL {
    let bare = URL(string: "\(scheme)://\(host)/probe.html")!
    guard !query.isEmpty else { return bare }
    return URL(string: bare.absoluteString + "?" + query) ?? bare
  }

  /// The path [url] means here, as its parts. Nil for another scheme or host, an empty part (a `//`, an absolute
  /// path), `.` or `..` (also when it came as `%2e%2e`: [URL.path] has the escapes undone).
  static func parts(_ url: URL) -> [String]? {
    guard url.scheme?.lowercased() == scheme, url.host == host else { return nil }
    let path = url.path
    guard path.hasPrefix("/") else { return nil }
    let parts = path.dropFirst().split(separator: "/", omittingEmptySubsequences: false).map(String.init)
    guard !parts.isEmpty, !parts.contains(where: { $0.isEmpty || $0 == "." || $0 == ".." }) else { return nil }
    return parts
  }

  /// Whether [url] is the page itself, which alone a navigation may go to: index.html with no query or only `lang`,
  /// or (debug builds only) the probe page with any query; with a #fragment or not. Not [CanvasPages.isPage], which takes no query.
  static func isPage(_ url: URL) -> Bool {
    guard let parts = parts(url), parts.count == 1 else { return false }
    switch parts[0] {
    #if DEBUG
    // The probe (spec §9.3) is for debug builds only: in a shipped build the page cannot go there.
    case "probe.html": return true
    #endif
    case "index.html":
      guard let query = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems else { return true }
      return query.count == 1 && query[0].name == "lang"
    default: return false
    }
  }

  /// The file [path] means in [root], links resolved, when it stays in [root] (not [root] itself, not a folder).
  static func file(_ path: String, in root: URL) -> URL? {
    let base = root.resolvingSymlinksInPath().path
    let file = root.appendingPathComponent(path).resolvingSymlinksInPath()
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
    case "js", "mjs": return "text/javascript; charset=utf-8"
    case "css": return "text/css; charset=utf-8"
    case "json": return "application/json"
    case "wasm": return "application/wasm"
    case "png": return "image/png"
    case "webp": return "image/webp"
    case "jpg", "jpeg": return "image/jpeg"
    case "gif": return "image/gif"
    case "heic": return "image/heic"
    case "bmp": return "image/bmp"
    case "mp4", "m4v": return "video/mp4"
    case "wav": return "audio/wav"
    case "mov": return "video/quicktime"
    default: return "application/octet-stream"
    }
  }

  struct Answer {
    var status: Int
    var type: String?
    var data = Data()
    /// More headers: a range's.
    var headers = [String: String]()

    static let missing = Answer(status: 404)
  }

  /// The TV's file Dart put in the cache (tv.dart's `tvServe`): `<32 hex>.<a kind the TV plays>`.
  static func isTvName(_ name: String) -> Bool {
    name.wholeMatch(of: #/[0-9a-f]{32}\.(png|jpg|jpeg|webp|gif|heic|bmp|mp4|mov|m4v)/#) != nil
  }

  /// A candidate of a Host's onboarding Dart put in the cache (onboard.dart): `onboard/<device>/<c|v><n>-<12 hex>.<kind>`, a
  /// picture or a recording (rt-ios-onboard). The device as a folder's name: letters, digits, `_` and `-`.
  static func isOnboard(device: String, name: String) -> Bool {
    device.wholeMatch(of: #/[A-Za-z0-9_-]{1,64}/#) != nil && name.wholeMatch(of: #/[cv][1-9]-[0-9a-f]{12}\.(png|jpg|webp|wav)/#) != nil
  }

  /// The bytes [header] (`bytes=a-b`, `bytes=a-`, `bytes=-n`) asks of a file of [size]: the first and the last; nil
  /// for one that cannot be had (416). One range only.
  static func range(_ header: String, size: Int) -> ClosedRange<Int>? {
    guard let m = header.trimmingCharacters(in: .whitespaces).wholeMatch(of: #/bytes=(\d*)-(\d*)/#), size > 0 else { return nil }
    let (a, b) = (Int(m.1), Int(m.2))
    switch (a, b) {
    case let (a?, b?) where a <= b && a < size: return a...min(b, size - 1)
    case let (a?, nil) where a < size: return a...(size - 1)
    case let (nil, n?) where n > 0: return max(0, size - n)...(size - 1)
    default: return nil
    }
  }

  /// Flutter's copy of the page's files; nil: the app has none, and only the cache's are served.
  private let bundle: URL?
  /// The pictures Dart has fetched; nil or not there yet: none.
  private let cache: URL?
  private let disk = DispatchQueue(label: "rapp.char-table", qos: .userInitiated)
  /// The requests not yet answered. On the main thread only: a word to WebKit about a request it has stopped is an
  /// exception.
  private var open = Set<ObjectIdentifier>()

  init(bundle: URL?, cache: URL?) {
    self.bundle = bundle
    self.cache = cache
  }

  /// The file [url] means, or nil.
  func file(_ url: URL) -> URL? {
    guard let parts = Self.parts(url) else { return nil }
    let path = parts.joined(separator: "/")
    if path == "packs/index.json" { return cache.flatMap { Self.file("page-index.json", in: $0) } }
    if parts.count == 2, parts[0] == "tv" {
      guard Self.isTvName(parts[1]) else { return nil }
      return cache.flatMap { Self.file(parts[1], in: $0.appendingPathComponent("tv")) }
    }
    if parts.count == 3, parts[0] == "onboard" {
      guard Self.isOnboard(device: parts[1], name: parts[2]) else { return nil }
      return cache.flatMap { Self.file(parts[2], in: $0.appendingPathComponent("onboard").appendingPathComponent(parts[1])) }
    }
    if parts[0] == "packs" { return routed(path, in: routes()) }
    if path == "theme/theme.json" || Self.isThemePicture(path) { return theme(path) }
    guard Self.bundleFiles.contains(path) || Self.bundleFolders.contains(where: { path.hasPrefix($0) }) else { return nil }
    return bundle.flatMap { Self.file(path, in: $0) }
  }

  /// A file of the theme, all of it from one place (data spec §1, §6): the owner's when the cache has both its backdrop
  /// and its foreground, else the bundle's. A picture the owner's has not is not there, never the bundle's; its config is
  /// the bundle's only when it came with none (a computer's export).
  private func theme(_ path: String) -> URL? {
    let routes = routes()
    let own = ["webp", "png"].contains { ext in
      ["table-bg", "table-fg"].allSatisfy { routed("theme/\($0).\(ext)", in: routes) != nil }
    }
    if own, let file = routed(path, in: routes) { return file }
    if own, path != "theme/theme.json" { return nil }
    return bundle.flatMap { Self.file(path, in: $0) }
  }

  /// routes.json; empty when there is none.
  private func routes() -> [String: Any] {
    guard let data = cache.flatMap({ try? Data(contentsOf: $0.appendingPathComponent("routes.json")) }) else { return [:] }
    return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
  }

  /// A picture by [routes]: only to a file right in `<cache>/files/` that stays there once links are resolved.
  private func routed(_ path: String, in routes: [String: Any]) -> URL? {
    guard let cache, let to = routes[path] as? String,
      let name = to.wholeMatch(of: #/files\/([A-Za-z0-9_-]+\.[A-Za-z0-9]+)/#)?.1
    else { return nil }
    return Self.file(String(name), in: cache.appendingPathComponent("files"))
  }

  func answer(_ url: URL, range: String? = nil) -> Answer {
    guard let file = file(url) else { return .missing }
    let tv = Self.parts(url)?.first == "tv"
    guard tv else {
      guard let data = try? Data(contentsOf: file) else { return .missing }
      return Answer(status: 200, type: Self.type(of: file), data: data)
    }
    // The TV's file may be a video of hundreds of MB: mapped, and only the part asked for is read.
    guard let size = (try? FileManager.default.attributesOfItem(atPath: file.path))?[.size] as? Int else { return .missing }
    guard let range else {
      guard let data = try? Data(contentsOf: file, options: .mappedIfSafe) else { return .missing }
      return Answer(status: 200, type: Self.type(of: file), data: data, headers: ["Accept-Ranges": "bytes"])
    }
    guard let r = Self.range(range, size: size) else {
      return Answer(status: 416, type: nil, headers: ["Content-Range": "bytes */\(size)", "Accept-Ranges": "bytes"])
    }
    guard let h = try? FileHandle(forReadingFrom: file) else { return .missing }
    defer { try? h.close() }
    guard (try? h.seek(toOffset: UInt64(r.lowerBound))) != nil, let data = try? h.read(upToCount: r.count) else { return .missing }
    return Answer(
      status: 206, type: Self.type(of: file), data: data,
      headers: ["Content-Range": "bytes \(r.lowerBound)-\(r.lowerBound + data.count - 1)/\(size)", "Accept-Ranges": "bytes"])
  }

  func webView(_ web: WKWebView, start task: WKURLSchemeTask) {
    guard let url = task.request.url else { return task.didFailWithError(URLError(.badURL)) }
    let id = ObjectIdentifier(task)
    open.insert(id)
    let range = task.request.value(forHTTPHeaderField: "Range")
    disk.async {
      let answer = self.answer(url, range: range)
      var headers = ["Content-Length": "\(answer.data.count)", "Cache-Control": "no-store"]
      headers["Content-Type"] = answer.type
      headers.merge(answer.headers) { _, theirs in theirs }
      let response = HTTPURLResponse(url: url, statusCode: answer.status, httpVersion: "HTTP/1.1", headerFields: headers)!
      DispatchQueue.main.async {
        guard self.open.remove(id) != nil else { return }
        task.didReceive(response)
        if !answer.data.isEmpty { task.didReceive(answer.data) }
        task.didFinish()
      }
    }
  }

  func webView(_ web: WKWebView, stop task: WKURLSchemeTask) { open.remove(ObjectIdentifier(task)) }
}

/// Where the character table's navigations may go (spec §6.3): the page itself; `rapp-do:open` right after a tap;
/// an inner frame (the TV showing a page) only to the origin the TV plays from now ([tv]); nothing else, not the web,
/// not the canvas's `place` or `hold`.
enum CharTableDecide {
  static func decide(_ url: URL, mainFrame: Bool, tapped: Bool, tv: String? = nil) -> CanvasNav {
    guard mainFrame else { return tv != nil && CharTableTv.origin(of: url) == tv ? .allow : .cancel }
    if CharTableFiles.isPage(url) { return .allow }
    return CanvasDecide.action(url) == "open" && tapped ? .act(url) : .cancel
  }
}

/// What the shell lays over the page's own style (rapp-roundtable bd98f71's iOS bundle does not do these yet; take them
/// out here once a new bundle does):
/// - the banner clears the status bar (`env(safe-area-inset-top)`) and the title's corner Dart draws over the page
///   (`--rapp-bar-right`, `--rapp-bar-bottom`, the `bar` call): it is a strip behind the corner, not a line through it;
/// - the table drawn without pictures is an ellipse (`50%/38%` left its two ends straight).
enum CharTableShell {
  static let css = """
    .banner{display:flex;align-items:center;justify-content:center;\
    padding:calc(env(safe-area-inset-top) + .6em) max(1em, calc(env(safe-area-inset-right) + 1em)) .6em \
    max(1em, calc(var(--rapp-bar-right, 0px) + 1em));min-height:calc(var(--rapp-bar-bottom, 0px) + 6px)}
    .banner[hidden]{display:none}
    .table:before{border-radius:50%}
    """

  /// Adds [css] as the last style of the page, so it wins over the page's own.
  static var script: WKUserScript {
    let text = String(data: try! JSONSerialization.data(withJSONObject: [css], options: []), encoding: .utf8)!
    let source = "(() => { const s = document.createElement('style'); s.id = 'rapp-shell'; s.textContent = \(text)[0];"
      + " document.head.appendChild(s); })();"
    return WKUserScript(source: source, injectionTime: .atDocumentEnd, forMainFrameOnly: true)
  }
}

/// The page's `rt` bridge (rt-ios-parity §2): `await window.webkit.messageHandlers.rt.postMessage({op, …})`. What the page
/// sends is checked here; Dart does the op (gui/lib/char_table/bridge.dart has each op's way) and its answer is the reply,
/// as `rapp chat … --json` prints it (`{ok: false, error, message}` included). Arguments that are wrong, a page that is not
/// the table's, or no answer from Dart reject the page's call with a word. Only the ops of [ops] that Dart lists in
/// `hello` are there: the page hides what needs the others.
///   hello  {}                              → {v: 1, ops}
///   log    {device, limit}                 limit 1…[limitMax] (none: [limitMax]); read only
///   say    {device | null, text, queue, trace?, spoken?, all?}  always the owner's (`owner: true` to Dart); no device:
///                                          everyone; `spoken` goes on only when true (spoken-say), `all` too (say-all: every
///                                          seated Host, not only whoever takes it up)
///   stop   {device}
///   view   {target, device?}               a path or an http(s) address, nothing else
///          {addr}                          or a file a Host handed over, by its `rapp://device/session/path` (rt-docs)
///   voice  {action: start | stop | cancel}
///   tv     {action: now} | {action: show, name} | {action: meeting, ifSeq?}   name 1…20 characters; ifSeq a whole number ≥ 0
///   speak  {action: start, device, text, token, play?} | {action: stop, token?}  text 1…[speakMax] once trimmed; token
///                                                                              letters, digits and `-`; play: native, where
///                                                                              `hello` says `speakPlay: [native]`
///                                                                              ([CharTableSound]; anything else: the page plays)
///   onboard {action: show | files, device} | {action: start, device, note?, only?} | {action: again, device, which, words?}
///          | {action: pick, device, which, n}   note and words at most [noteMax] characters; only: voice; which: face or
///                                               voice; n a whole number 1…9 (rt-ios-onboard)
enum CharTableRt {
  static let name = "rt"
  static let ops = ["log", "say", "stop", "view", "voice", "tv", "speak", "onboard"]
  /// The most characters of the owner's words for an onboarding (`rapp host onboard … --note`, `--words`).
  static let noteMax = 500
  static let limitMax = 50
  /// The most characters a line to say may have (rapp speak R3.2).
  static let speakMax = 2000

  /// A token of a line the page says.
  static func token(_ v: Any?) -> String? {
    guard let s = v as? String, s.wholeMatch(of: #/[A-Za-z0-9-]{1,64}/#) != nil else { return nil }
    return s
  }

  /// Which half of an onboarding: `face` or `voice`.
  static func half(_ v: Any?) -> String? {
    guard let s = v as? String, s == "face" || s == "voice" else { return nil }
    return s
  }

  /// The owner's words for an onboarding: a string of at most [noteMax] characters (as Dart counts them, by code point).
  static func note(_ v: Any?) -> String? {
    guard let s = v as? String, s.unicodeScalars.count <= noteMax else { return nil }
    return s
  }

  /// A channel's name, as `rapp tv` takes them: 1 to 20 characters, no control character.
  static func channel(_ v: Any?) -> String? {
    guard let s = v as? String, !s.isEmpty, s.count <= 20,
      !s.unicodeScalars.contains(where: { $0.value < 0x20 || $0.value == 0x7f })
    else { return nil }
    return s
  }

  typealias Reply = (Any?, String?) -> Void
  /// Hands [op] with its checked arguments to Dart; [Reply] gets the answer ([answer] makes it of Dart's).
  typealias Ask = (_ op: String, _ args: [String: Any], _ reply: @escaping Reply) -> Void

  struct Refused: Error, Equatable {
    let why: String
  }

  /// A device id as the hub has them.
  static func device(_ v: Any?) -> String? {
    guard let s = v as? String, s.wholeMatch(of: #/[A-Za-z0-9._:-]{1,64}/#) != nil else { return nil }
    return s
  }

  /// A web address (http, https) or a path as a Host wrote it, of its device: `/…`, `~/…`, `C:\…` (also with the `\\?\`
  /// that following links puts before it), or relative to where the Host works (rt-doc-open). What `view` opens. Not a
  /// share (`//x`, `\\x`), nothing that reads as a flag, nothing with another scheme.
  static func isTarget(_ s: String) -> Bool {
    guard !s.isEmpty, s.count <= 4096, s.trimmingCharacters(in: .whitespacesAndNewlines) == s,
      !s.unicodeScalars.contains(where: { $0.value < 0x20 || $0.value == 0x7f })
    else { return false }
    if s.hasPrefix("http://") || s.hasPrefix("https://") {
      guard !s.contains(" "), let host = URL(string: s)?.host, !host.isEmpty else { return false }
      return true
    }
    if s.prefixMatch(of: #/(\\\\\?\\)?[A-Za-z]:[\\\/]/#) != nil { return true }
    if s.prefixMatch(of: #/[A-Za-z][A-Za-z0-9+.\-]*:/#) != nil || s.hasPrefix("//") || s.hasPrefix(#"\\"#) || s.hasPrefix("-") {
      return false
    }
    return true
  }

  /// Whether a path [isTarget] takes is relative: it means a file only on the device of the Host that wrote it.
  static func isRelative(_ s: String) -> Bool {
    !(s.hasPrefix("/") || s.hasPrefix("~/") || s.hasPrefix(#"~\"#) || s.prefixMatch(of: #/(\\\\\?\\)?[A-Za-z]:[\\\/]/#) != nil)
  }

  /// A file a Host handed over, by its address: `rapp://<device id>/<session>/<path>`, as the service writes it (every
  /// byte that is not a letter, a digit or `- . _ ~ :` written as `%XX`, so never a blank or a control character).
  static func isAddr(_ s: String) -> Bool {
    guard s.count <= 4096, s.hasPrefix("rapp://"),
      !s.unicodeScalars.contains(where: { $0.value <= 0x20 || $0.value == 0x7f })
    else { return false }
    let parts = s.dropFirst("rapp://".count).split(separator: "/", maxSplits: 2, omittingEmptySubsequences: false)
    guard parts.count == 3, device(String(parts[0])) != nil, !parts[1].isEmpty, !parts[2].isEmpty else { return false }
    return true
  }

  /// The op and what Dart gets for the page's message [body], or why it is refused.
  static func check(_ body: Any) -> Result<(op: String, args: [String: Any]), Refused> {
    guard let m = body as? [String: Any], let op = m["op"] as? String else { return .failure(Refused(why: "op")) }
    func none(_ v: Any?) -> Bool { v == nil || v is NSNull }
    switch op {
    case "hello":
      return .success((op, [:]))
    case "log":
      guard let d = device(m["device"]) else { return .failure(Refused(why: "device")) }
      // A JavaScript number; anything else is the most.
      let n = (m["limit"] as? NSNumber).map { $0.intValue } ?? limitMax
      return .success((op, ["device": d, "limit": min(max(n, 1), limitMax)]))
    case "say":
      guard let text = m["text"] as? String, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
        return .failure(Refused(why: "text"))
      }
      var to: Any = NSNull()
      if !none(m["device"]) {
        guard let d = device(m["device"]) else { return .failure(Refused(why: "device")) }
        to = d
      }
      var args: [String: Any] = ["device": to, "text": text, "queue": m["queue"] as? Bool ?? false, "owner": true]
      if let t = m["trace"] as? String, t.wholeMatch(of: #/[A-Za-z0-9-]{1,32}/#) != nil { args["trace"] = t }
      // spoken-say: the speaker is on; the Host's device asks for a short spoken answer first. Only when true; none else.
      if m["spoken"] as? Bool == true { args["spoken"] = true }
      // say-all: to every seated Host, each told it was to everyone (Dart says it to each one's device). Only when true.
      if m["all"] as? Bool == true { args["all"] = true }
      return .success((op, args))
    case "stop":
      guard let d = device(m["device"]) else { return .failure(Refused(why: "device")) }
      return .success((op, ["device": d]))
    case "view" where !none(m["addr"]):
      guard let addr = m["addr"] as? String, isAddr(addr) else { return .failure(Refused(why: "addr")) }
      return .success((op, ["addr": addr]))
    case "view":
      guard let target = m["target"] as? String, isTarget(target) else { return .failure(Refused(why: "target")) }
      var args: [String: Any] = ["target": target]
      if !none(m["device"]) {
        guard let d = device(m["device"]) else { return .failure(Refused(why: "device")) }
        args["device"] = d
      } else if !target.hasPrefix("http://") && !target.hasPrefix("https://") && isRelative(target) {
        // From where the Host works: without its device, no file at all.
        return .failure(Refused(why: "device"))
      }
      return .success((op, args))
    case "voice":
      guard let action = m["action"] as? String, ["start", "stop", "cancel"].contains(action) else {
        return .failure(Refused(why: "action"))
      }
      return .success((op, ["action": action]))
    case "tv":
      switch m["action"] as? String {
      case "now": return .success((op, ["action": "now"]))
      case "show":
        guard let name = channel(m["name"]) else { return .failure(Refused(why: "name")) }
        return .success((op, ["action": "show", "name": name]))
      case "meeting":
        guard !none(m["ifSeq"]) else { return .success((op, ["action": "meeting"])) }
        // A JavaScript number that is a whole one, not a boolean.
        guard let n = m["ifSeq"] as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(), n.doubleValue >= 0,
          n.doubleValue == n.doubleValue.rounded(), n.doubleValue < 9_007_199_254_740_992
        else { return .failure(Refused(why: "ifSeq")) }
        return .success((op, ["action": "meeting", "ifSeq": n.int64Value]))
      default: return .failure(Refused(why: "action"))
      }
    case "speak":
      switch m["action"] as? String {
      case "start":
        guard let d = device(m["device"]) else { return .failure(Refused(why: "device")) }
        let text = (m["text"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard !text.isEmpty, text.count <= speakMax else { return .failure(Refused(why: "text")) }
        guard let t = token(m["token"]) else { return .failure(Refused(why: "token")) }
        // The app plays it (CharTableSound); any other value, or none: the page does, as before.
        var start: [String: Any] = ["action": "start", "device": d, "text": text, "token": t]
        if (m["play"] as? String) == "native" { start["play"] = "native" }
        return .success((op, start))
      case "stop":
        if none(m["token"]) { return .success((op, ["action": "stop"])) }
        guard let t = token(m["token"]) else { return .failure(Refused(why: "token")) }
        return .success((op, ["action": "stop", "token": t]))
      default: return .failure(Refused(why: "action"))
      }
    case "onboard":
      guard let action = m["action"] as? String, ["show", "start", "again", "pick", "files"].contains(action) else {
        return .failure(Refused(why: "action"))
      }
      guard let d = device(m["device"]) else { return .failure(Refused(why: "device")) }
      var args: [String: Any] = ["action": action, "device": d]
      switch action {
      case "start":
        if !none(m["note"]) {
          guard let n = note(m["note"]) else { return .failure(Refused(why: "note")) }
          args["note"] = n
        }
        // As the round-table window: one half by itself is only ever the voice.
        if !none(m["only"]) {
          guard (m["only"] as? String) == "voice" else { return .failure(Refused(why: "only")) }
          args["only"] = "voice"
        }
      case "again":
        guard let which = half(m["which"]) else { return .failure(Refused(why: "which")) }
        args["which"] = which
        if !none(m["words"]) {
          guard let w = note(m["words"]) else { return .failure(Refused(why: "words")) }
          args["words"] = w
        }
      case "pick":
        guard let which = half(m["which"]) else { return .failure(Refused(why: "which")) }
        // A JavaScript number that is a whole one, not a boolean.
        guard let n = m["n"] as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID(), n.doubleValue >= 1, n.doubleValue <= 9,
          n.doubleValue == n.doubleValue.rounded()
        else { return .failure(Refused(why: "n")) }
        args["which"] = which
        args["n"] = n.intValue
      default: break
      }
      return .success((op, args))
    default:
      return .failure(Refused(why: "op"))
    }
  }

  /// `hello`'s reply: the ops of [ops] that Dart's [answer] lists; none when Dart gave none.
  static func hello(_ answer: Any?) -> [String: Any] {
    let theirs = ((answer as? [String: Any])?["ops"] as? [Any])?.compactMap { $0 as? String } ?? []
    var reply: [String: Any] = ["v": 1, "ops": ops.filter(theirs.contains)]
    // The app plays a line itself (CharTableSound) when Dart says so: only `native`, only with `speak`.
    let plays = ((answer as? [String: Any])?["speakPlay"] as? [Any])?.compactMap { $0 as? String } ?? []
    if theirs.contains("speak"), plays.contains("native") { reply["speakPlay"] = ["native"] }
    return reply
  }

  /// The reply of Dart's [result]: a map as it is; Dart's error rejects with its words.
  static func answer(_ result: Any?) -> (Any?, String?) {
    if let e = result as? FlutterError { return (nil, e.message ?? e.code) }
    if let o = result as AnyObject?, o === FlutterMethodNotImplemented { return (nil, "unsupported") }
    if let m = result as? [String: Any] { return (m, nil) }
    return (nil, "no answer")
  }

  /// Only the table's own page, in the main frame, may ask (not the probe page, not a frame in it).
  static func fromTable(_ url: URL?, mainFrame: Bool) -> Bool {
    guard mainFrame, let url, CharTableFiles.isPage(url) else { return false }
    return url.path == "/index.html"
  }

  /// The page's message [body] from the frame at [url]: checked, handed to [ask], answered by [reply].
  static func handle(_ body: Any, from url: URL?, mainFrame: Bool, ask: Ask?, reply: @escaping Reply) {
    guard fromTable(url, mainFrame: mainFrame) else { return reply(nil, "not the table") }
    guard let ask else { return reply(nil, "no bridge") }
    switch check(body) {
    case .failure(let refused):
      reply(nil, refused.why)
    case .success(let (op, args)):
      ask(op, args) { value, error in
        // Without Dart's list the page has none of the ops: it hides what needs them.
        if op == "hello" { return reply(hello(error == nil ? value : nil), nil) }
        reply(value, error)
      }
    }
  }
}

/// The TV's way out of the page's offline rule (rt-ios-tv-speak): the origin of what it plays now, as Dart says it, and only
/// that. A rule list made for it blocks the web as [WebOffline] does, then lets that origin through; it takes the plain
/// one's place while the TV plays from outside the app.
enum CharTableTv {
  static let identifier = "rapp-offline-tv"

  /// [url]'s origin as Dart's `Uri.origin` writes it: `scheme://host`, and `:port` when it is not the scheme's own.
  static func origin(of url: URL) -> String? {
    guard let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https", let host = url.host?.lowercased(),
      !host.isEmpty
    else { return nil }
    let shown = host.contains(":") ? "[\(host)]" : host
    if let port = url.port, port != (scheme == "https" ? 443 : 80) { return "\(scheme)://\(shown):\(port)" }
    return "\(scheme)://\(shown)"
  }

  /// [s] if it is an origin [origin(of:)] would give, else nil.
  static func checked(_ s: String?) -> String? {
    guard let s, s.count <= 300, !s.hasSuffix("/"), let url = URL(string: s + "/"), origin(of: url) == s else { return nil }
    return s
  }

  /// The rule list: the web blocked as [WebOffline] blocks it, then [origin]'s addresses let through.
  static func json(_ origin: String) -> String {
    let escaped = origin.map { c -> String in c.isLetter || c.isNumber || c == ":" || c == "/" || c == "-" ? String(c) : "\\\(c)" }.joined()
    let block = ["^https?:", "^wss?:", "^ftp:"].map { ["trigger": ["url-filter": $0], "action": ["type": "block"]] as [String: Any] }
    let pass: [String: Any] = ["trigger": ["url-filter": "^\(escaped)/"], "action": ["type": "ignore-previous-rules"]]
    let data = try! JSONSerialization.data(withJSONObject: block + [pass], options: [.sortedKeys])
    return String(data: data, encoding: .utf8)!
  }

  /// [done] gets the list for [origin] (nil: it could not be made), on the main thread.
  static func rules(_ origin: String, _ done: @escaping (WKContentRuleList?) -> Void) {
    WKContentRuleListStore.default().compileContentRuleList(forIdentifier: identifier, encodedContentRuleList: json(origin)) {
      rules, error in
      if rules == nil { NSLog("rapp: the TV's rule list did not compile: %@", String(describing: error)) }
      done(rules)
    }
  }
}

/// The handler WebKit calls for `rt` ([CharTableRt]); it does nothing of its own.
final class CharTableRtHandler: NSObject, WKScriptMessageHandlerWithReply {
  private let ask: CharTableRt.Ask

  init(ask: @escaping CharTableRt.Ask) { self.ask = ask }

  func userContentController(
    _ controller: WKUserContentController, didReceive message: WKScriptMessage,
    replyHandler: @escaping (Any?, String?) -> Void
  ) {
    CharTableRt.handle(
      message.body, from: message.frameInfo.request.url, mainFrame: message.frameInfo.isMainFrame, ask: ask,
      reply: replyHandler)
  }
}

/// Power and heat, as Dart is told them (spec §12).
enum CharTablePower {
  static func thermal(_ state: ProcessInfo.ThermalState) -> String {
    switch state {
    case .nominal: return "nominal"
    case .fair: return "fair"
    case .serious: return "serious"
    case .critical: return "critical"
    @unknown default: return "serious"
    }
  }

  static func event(lowPower: Bool, thermal state: ProcessInfo.ThermalState) -> [String: Any] {
    ["what": "power", "lowPower": lowPower, "thermal": thermal(state)]
  }

  static var now: [String: Any] {
    event(lowPower: ProcessInfo.processInfo.isLowPowerModeEnabled, thermal: ProcessInfo.processInfo.thermalState)
  }
}

/// The table's own store of web data (rt-ios-persist, 峻哥 01-01): what the page keeps in its localStorage (the speaker's
/// switch, who the bar talks to, what was typed and not sent, the talk box's height) is there when the table opens again.
/// Only the table's page uses it (the app's own page, nothing from the network; the pages of files keep nothing, the web
/// pages have the default store), and a wipe or 清除网页数据 empties it with the web pages' ([forget], `clearWebData`).
/// On the main thread only, as WebKit's stores are (WKWebsiteDataStore is main-actor): an async [forget] left unbound ran
/// on a background thread and WebKit stopped the app there (rt-ios-persist-2).
@MainActor enum CharTableStore {
  nonisolated static let id = UUID(uuidString: "3E33707E-17D0-4415-9BB5-4F78B9E055D9")!

  /// The same store each time for [id]: a table made again finds what the last one kept.
  static var store: WKWebsiteDataStore { WKWebsiteDataStore(forIdentifier: id) }

  /// Empties it; [done] once it is.
  static func forget(_ done: @escaping @MainActor () -> Void) {
    store.removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast) { done() }
  }

  static func forget() async {
    await withCheckedContinuation { (c: CheckedContinuation<Void, Never>) in forget { c.resume() } }
  }
}

/// The web view of the character table, as [CanvasWeb] is the canvas's: the app's own page, nothing from the network;
/// what it keeps is in a store of its own ([CharTableStore]); the page tells a tap only by navigating, and asks for anything else only through the `rt`
/// bridge ([CharTableRt]), there when [rt] is given.
final class CharTableWeb: NSObject, WKNavigationDelegate {
  let id: String
  let web: WKWebView
  private let tapped: () -> Bool
  private let tell: ([String: Any]) -> Void
  /// The table's page has loaded and has window.rt: until then what Dart says is dropped.
  private var loaded = false
  private var rebuild = CanvasRebuild()

  /// [tapped]: whether the person tapped just now. [rt]: where the page's `rt` bridge goes (nil: the page has none).
  /// [tell]: `ready`, `do` (url), `failed`, as `{"what": …}`.
  init(
    id: String, bundle: URL?, cache: URL?, lang: String, tapped: @escaping () -> Bool, rt: CharTableRt.Ask? = nil,
    tell: @escaping ([String: Any]) -> Void
  ) {
    self.id = id
    self.tapped = tapped
    self.tell = tell
    let config = WKWebViewConfiguration()
    // Flutter makes platform views on the main thread.
    config.websiteDataStore = MainActor.assumeIsolated { CharTableStore.store }
    // The TV's videos play in place, and a Host's voice (Web Audio) and the TV play without a tap of their own: the page
    // wakes its sound on the owner's taps (rt-ios-parity §2).
    config.allowsInlineMediaPlayback = true
    config.mediaTypesRequiringUserActionForPlayback = []
    config.setURLSchemeHandler(CharTableFiles(bundle: bundle, cache: cache), forURLScheme: CharTableFiles.scheme)
    config.userContentController.addUserScript(CharTableShell.script)
    if let rt {
      config.userContentController.addScriptMessageHandler(CharTableRtHandler(ask: rt), contentWorld: .page, name: CharTableRt.name)
    }
    web = WKWebView(frame: .zero, configuration: config)
    super.init()
    web.navigationDelegate = self
    // The app's ground shows through until the page is in: no white flash.
    web.isOpaque = false
    web.backgroundColor = .clear
    web.scrollView.backgroundColor = .clear
    // The table is laid out to fit the screen: it does not scroll.
    web.scrollView.isScrollEnabled = false
    web.scrollView.bounces = false
    // iOS 26 blurs a scroll view's content under the status bar (its edge effect), which made the banner's words a
    // smear on an iPad. Nothing scrolls here: no edge effects.
    if #available(iOS 26.0, *) {
      let s = web.scrollView
      for edge in [s.topEdgeEffect, s.leftEdgeEffect, s.bottomEdgeEffect, s.rightEdgeEffect] { edge.isHidden = true }
    }
    load(CharTableFiles.page(lang: lang))
  }

  /// What Dart asks of the page (the channel's calls at the top of this file). Dropped before the table's page has loaded.
  func call(_ method: String, _ args: [String: Any]) {
    if method == "probe" {
      #if DEBUG
      loaded = false
      load(CharTableFiles.probe(query: args["query"] as? String ?? ""))
      #endif
      return
    }
    guard loaded else { return }
    switch method {
    case "feed": if let feed = args["feed"] as? String { run("rt.feed(JSON.parse(s))", ["s": feed]) }
    case "packs": run("rt.packs()", [:])
    case "focus": run("rt.focus(d)", ["d": args["device"] as? String ?? NSNull()])
    case "power": if let power = args["power"] as? String { run("rt.power(JSON.parse(p))", ["p": power]) }
    case "visible": if let on = args["on"] as? Bool { run("rt.visible(b)", ["b": on]) }
    // A page from before the bridge has no rt.voice.
    case "voice":
      if let voice = args["voice"] as? String { run("if (typeof rt.voice === 'function') rt.voice(JSON.parse(v))", ["v": voice]) }
    // A page from before `speak` has no rt.speak.
    case "speak":
      if let speak = args["speak"] as? String { run("if (typeof rt.speak === 'function') rt.speak(JSON.parse(v))", ["v": speak]) }
    case "bar":
      if let right = args["right"] as? Double, let bottom = args["bottom"] as? Double {
        run(
          "const s = document.documentElement.style; s.setProperty('--rapp-bar-right', r + 'px');"
            + " s.setProperty('--rapp-bar-bottom', b + 'px')", ["r": right, "b": bottom])
      }
    default: break
    }
  }

  /// [url], once the offline rule is on (the first time it is made; after that it is on already).
  private func load(_ url: URL) {
    WebOffline.rules { [weak self] rules in
      guard let self else { return }
      let content = self.web.configuration.userContentController
      if let rules, !self.ruled {
        content.add(rules)
        self.offline = rules
        self.ruled = true
      }
      self.web.load(URLRequest(url: url))
    }
  }

  private var ruled = false
  /// The plain offline rule, while it is on; the TV's ([CharTableTv]) takes its place while the TV plays from outside.
  private var offline: WKContentRuleList?
  private var tvRules: WKContentRuleList?

  /// The origin the TV plays from now; nil: nothing outside the app.
  private(set) var tv: String?

  /// Lets [origin] (one [CharTableTv.checked] takes) through, and only it; nil: nothing. [done] once it is so (also when
  /// it could not be: then nothing new is let through).
  func allowTv(_ origin: String?, done: @escaping () -> Void = {}) {
    let content = web.configuration.userContentController
    guard let origin = CharTableTv.checked(origin) else {
      tv = nil
      if let t = tvRules {
        if let o = offline { content.add(o) }
        content.remove(t)
        tvRules = nil
      }
      return done()
    }
    CharTableTv.rules(origin) { [weak self] rules in
      guard let self, let rules else { return done() }
      // The new list first: there is no moment with nothing blocked.
      content.add(rules)
      if let t = self.tvRules { content.remove(t) } else if let o = self.offline { content.remove(o) }
      self.tvRules = rules
      self.tv = origin
      done()
    }
  }

  /// The page's sound plays now: playback, which the ring switch does not silence; mixed with what else plays. Hold to
  /// talk sets its own when it records (Dart does not ask while it does).
  static func audio() {
    let session = AVAudioSession.sharedInstance()
    if session.category != .playback { try? session.setCategory(.playback, mode: .default, options: [.mixWithOthers]) }
    try? session.setActive(true)
  }

  private func run(_ body: String, _ arguments: [String: Any]) {
    web.callAsyncJavaScript(body, arguments: arguments, in: nil, in: .page) { _ in }
  }

  func webView(
    _ web: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    guard let url = action.request.url else { return decisionHandler(.cancel) }
    switch CharTableDecide.decide(url, mainFrame: action.targetFrame?.isMainFrame ?? true, tapped: tapped(), tv: tv) {
    // A new window is never made.
    case .allow: decisionHandler(action.targetFrame == nil ? .cancel : .allow)
    case .cancel: decisionHandler(.cancel)
    case .act(let url):
      tell(["what": "do", "url": url.absoluteString])
      decisionHandler(.cancel)
    }
  }

  func webView(_ web: WKWebView, didCommit navigation: WKNavigation!) { loaded = false }

  /// The page's script has run by now: Dart sends the feed and the rest. The probe page has no window.rt: no `ready`.
  func webView(_ web: WKWebView, didFinish navigation: WKNavigation!) {
    rebuild.loaded()
    guard web.url?.path == "/index.html" else { return }
    loaded = true
    tell(["what": "ready"])
  }

  /// The page's process ended, for its memory maybe: loaded again while [rebuild] allows; else Dart is told.
  func webViewWebContentProcessDidTerminate(_ web: WKWebView) {
    loaded = false
    if rebuild.crashed() { web.reload() } else { tell(["what": "failed"]) }
  }
}

/// The view and the channel `rapp/char-table` (see the top of this file). Each view holds one [CharTableWeb], known by
/// the id Dart gave it, until Dart closes it.
final class CharTablePlugin: NSObject, FlutterPlatformViewFactory {
  private let channel: FlutterMethodChannel
  private var webs = [String: (table: CharTableWeb, taps: Taps)]()

  private init(channel: FlutterMethodChannel) {
    self.channel = channel
    super.init()
    for name in [Notification.Name.NSProcessInfoPowerStateDidChange, ProcessInfo.thermalStateDidChangeNotification] {
      NotificationCenter.default.addObserver(self, selector: #selector(powerChanged), name: name, object: nil)
    }
  }

  static func register(with registrar: FlutterPluginRegistrar) {
    let channel = FlutterMethodChannel(name: "rapp/char-table", binaryMessenger: registrar.messenger())
    let plugin = CharTablePlugin(channel: channel)
    channel.setMethodCallHandler { [weak plugin] call, result in
      guard let plugin else { return result(nil) }
      plugin.handle(call, result: result)
    }
    registrar.register(plugin, withId: "rapp/char-table")
  }

  /// Flutter's copy of gui/assets/pages/char-table in the app.
  static var bundled: URL? {
    let key = FlutterDartProject.lookupKey(forAsset: "assets/pages/char-table/index.html")
    return Bundle.main.url(forResource: key, withExtension: nil)?.deletingLastPathComponent()
  }

  /// Application Support/rapp/char-table, where Dart keeps the pictures.
  static var cache: URL? {
    try? FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: false)
      .appendingPathComponent("rapp/char-table", isDirectory: true)
  }

  func createArgsCodec() -> FlutterMessageCodec & NSObjectProtocol { FlutterStandardMessageCodec.sharedInstance() }

  /// `id`, `lang`. A view made again for the same id takes the same page, which is not loaded again.
  func create(withFrame frame: CGRect, viewIdentifier viewId: Int64, arguments args: Any?) -> FlutterPlatformView {
    let args = args as? [String: Any] ?? [:]
    let id = args["id"] as? String ?? ""
    if let up = webs[id] { return CanvasView(up.table.web, up.taps) }
    let taps = Taps()
    let table = CharTableWeb(
      id: id, bundle: Self.bundled, cache: Self.cache, lang: args["lang"] as? String ?? "en",
      // VoiceOver taps without a touch.
      tapped: { taps.justNow || UIAccessibility.isVoiceOverRunning },
      rt: asker(id),
      tell: teller(id))
    if !id.isEmpty { webs[id] = (table, taps) }
    // Power and heat as they are, once Dart has the view.
    let tell = teller(id)
    DispatchQueue.main.async { tell(CharTablePower.now) }
    return CanvasView(table.web, taps)
  }

  /// A Host's voice when the page asks the app to play it (`play: native`), and the view whose line it is.
  private lazy var sound = CharTableSound()
  private var soundOf = ""

  /// `sound {id, token, action: begin | feed | end | stop, rate?, pcm?}` from Dart (speak.dart's CharSpeakSound): `end`
  /// answers once all of the line has played, `{dry}`; the level goes to the page of [id] as `rt.speak({token, level})`.
  private func soundCall(_ id: String, _ args: [String: Any], _ result: @escaping FlutterResult) {
    guard let token = CharTableRt.token(args["token"]) else { return result(nil) }
    switch args["action"] as? String {
    case "begin":
      let rate = (args["rate"] as? NSNumber)?.doubleValue ?? 24000
      guard (8000...192_000).contains(rate) else { return result(nil) }
      soundOf = id
      sound.level = { [weak self] token, level in
        guard let table = self?.webs[id]?.table else { return }
        let v = String(format: "%.2f", level)
        table.call("speak", ["speak": #"{"token":"\#(token)","level":\#(v)}"#])
      }
      sound.begin(token, rate: rate)
      result(nil)
    case "feed":
      if let pcm = args["pcm"] as? FlutterStandardTypedData { sound.feed(token, pcm.data) }
      result(nil)
    case "end":
      sound.end(token) { result($0) }
    case "stop":
      sound.stop(token)
      result(nil)
    default:
      result(nil)
    }
  }

  /// The page's `rt` calls, to Dart as `rt {id, op, args}`; its answer is the page's reply.
  private func asker(_ id: String) -> CharTableRt.Ask {
    { [weak self] op, args, reply in
      guard let self else { return reply(nil, "gone") }
      self.channel.invokeMethod("rt", arguments: ["id": id, "op": op, "args": args]) { result in
        let (value, error) = CharTableRt.answer(result)
        reply(value, error)
      }
    }
  }

  private func teller(_ id: String) -> ([String: Any]) -> Void {
    { [weak self] more in self?.channel.invokeMethod("event", arguments: more.merging(["id": id]) { a, _ in a }) }
  }

  /// Heard on any thread; told on the main one, to every view that is up.
  @objc private func powerChanged() {
    DispatchQueue.main.async { [weak self] in
      guard let self else { return }
      let now = CharTablePower.now
      for id in self.webs.keys { self.teller(id)(now) }
    }
  }

  private func handle(_ call: FlutterMethodCall, result: @escaping FlutterResult) {
    let args = call.arguments as? [String: Any] ?? [:]
    let id = args["id"] as? String ?? ""
    switch call.method {
    case "feed", "packs", "focus", "power", "visible", "bar", "probe", "voice", "speak":
      webs[id]?.table.call(call.method, args)
      result(nil)
    case "audio":
      CharTableWeb.audio()
      result(nil)
    case "sound":
      soundCall(id, args, result)
    case "tv":
      guard let table = webs[id]?.table else { return result(nil) }
      table.allowTv(args["allow"] as? String) { result(nil) }
    case "close":
      if soundOf == id { sound.stop(nil) }
      if let web = webs.removeValue(forKey: id)?.table.web {
        web.configuration.userContentController.removeAllScriptMessageHandlers()
        web.stopLoading()
        web.removeFromSuperview()
      }
      result(nil)
    default:
      result(FlutterMethodNotImplemented)
    }
  }
}

/// A Host's voice played by the app itself (phone-speak-stutter), when the page asks for it (`play: native`): in the app's
/// own audio session, which Dart sets to `.playback` before each line ([CharTableWeb.audio]; not while hold to talk
/// records) and which the ring switch does not silence. The page's Web Audio is ambient sound to iOS whatever the app
/// sets (WebKit plays it in a session of its own), so the switch silenced it. Pieces play back to back as they come;
/// one that comes after the last ran out plays at once (Dart keeps enough back that this is rare). One line at a time.
final class CharTableSound {
  private let engine = AVAudioEngine()
  private let node = AVAudioPlayerNode()
  private var format: AVAudioFormat?
  private(set) var token: String?
  /// Pieces scheduled and not played yet.
  private(set) var queued = 0
  /// Bumped by [stop]: what was scheduled before it is no longer counted.
  private var round = 0
  /// Times it ran out before the next piece came, this line.
  private(set) var dry = 0
  private var draining: (([String: Any]) -> Void)?
  private var tapped = false
  private var told = 0.0
  /// The level of what plays, 0…1, about 15 times a second, on the main thread: for the page's ring.
  var level: ((String, Double) -> Void)?

  init() {
    engine.attach(node)
    // A route change (headphones in or out) stops the engine: it goes on with the line.
    NotificationCenter.default.addObserver(
      forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main
    ) { [weak self] _ in
      guard let self, self.token != nil else { return }
      _ = self.run()
    }
  }

  func begin(_ token: String, rate: Double) {
    stop(nil)
    self.token = token
    dry = 0
    guard let f = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: rate, channels: 1, interleaved: false) else { return }
    if format?.sampleRate != rate {
      engine.disconnectNodeOutput(node)
      engine.connect(node, to: engine.mainMixerNode, format: f)
      format = f
    }
    if !tapped {
      tapped = true
      engine.mainMixerNode.installTap(onBus: 0, bufferSize: 1024, format: nil) { [weak self] buf, _ in
        let v = Self.level(buf)
        DispatchQueue.main.async { self?.heard(v) }
      }
    }
  }

  private func heard(_ v: Double) {
    guard let token, queued > 0 else { return }
    let now = CFAbsoluteTimeGetCurrent()
    guard now - told >= 1.0 / 15 else { return }
    told = now
    level?(token, v)
  }

  /// The engine runs and the node plays: false when the engine cannot start (no output now).
  private func run() -> Bool {
    if !engine.isRunning {
      engine.prepare()
      do { try engine.start() } catch { return false }
    }
    if !node.isPlaying { node.play() }
    return true
  }

  func feed(_ token: String, _ pcm: Data) {
    guard token == self.token, let format, let buf = Self.buffer(pcm, format) else { return }
    if queued == 0, played { dry += 1 }
    guard run() else { return }
    played = true
    queued += 1
    let r = round
    node.scheduleBuffer(buf, completionCallbackType: .dataPlayedBack) { [weak self] _ in
      DispatchQueue.main.async {
        guard let self, self.round == r else { return }
        self.queued -= 1
        if self.queued == 0, let d = self.draining {
          self.draining = nil
          d(["dry": self.dry])
        }
      }
    }
  }
  private var played = false

  /// [done] once all of [token] has played (at once when nothing is left, or it is not the line playing).
  func end(_ token: String, done: @escaping ([String: Any]) -> Void) {
    guard token == self.token, queued > 0 else { return done(["dry": dry]) }
    draining?(["dry": dry])
    draining = done
  }

  /// Drops what is left of [token] (nil: of any line).
  func stop(_ token: String?) {
    if let token, token != self.token { return }
    round += 1
    node.stop()
    queued = 0
    played = false
    let d = draining
    draining = nil
    d?(["dry": dry, "stopped": true])
    self.token = nil
  }

  /// 16-bit little-endian mono as floats, -1…1; nil for no whole sample.
  static func buffer(_ pcm: Data, _ format: AVAudioFormat) -> AVAudioPCMBuffer? {
    let n = pcm.count / 2
    guard n > 0, let buf = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(n)),
      let out = buf.floatChannelData?[0]
    else { return nil }
    buf.frameLength = AVAudioFrameCount(n)
    pcm.withUnsafeBytes { (raw: UnsafeRawBufferPointer) in
      for i in 0..<n {
        let v = Int16(bitPattern: UInt16(raw[2 * i]) | UInt16(raw[2 * i + 1]) << 8)
        out[i] = Float(v) / (v < 0 ? 32768 : 32767)
      }
    }
    return buf
  }

  /// How loud [buf] is, 0…1 (as the page's ring reads its analyser: the root mean square, times 3).
  static func level(_ buf: AVAudioPCMBuffer) -> Double {
    guard let d = buf.floatChannelData?[0], buf.frameLength > 0 else { return 0 }
    var sum: Float = 0
    for i in 0..<Int(buf.frameLength) { sum += d[i] * d[i] }
    return min(1, Double(sqrt(sum / Float(buf.frameLength))) * 3)
  }
}
