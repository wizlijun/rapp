import Foundation

/// One request to `rapp-host app`: a JSON object on standard input.
public struct AppRequest: Codable, Equatable {
    /// ls | send | wait | read | clear | key | peek
    public var verb: String
    public var app: String?
    public var text: String?
    public var chat: String?
    /// wait: default 20, at most 600; read: default 15, at most 60.
    public var seconds: Double?
    /// read: minimize the window again after a reply was read.
    public var minimizeAfter: Bool?
    /// key: delete | enter | esc, as the Host wrote them (`parseKeys`).
    public var keys: [String]?
    /// send, clear, key, peek: the words the service wrote down as left by the Host, and the conversation they
    /// were left in. Only both together count.
    public var left: String?
    public var leftTitle: String?
    /// key with enter: the words the owner saw on the card; Return is pressed only on exactly these.
    public var expect: String?

    public init(verb: String, app: String? = nil, text: String? = nil, chat: String? = nil,
                seconds: Double? = nil, minimizeAfter: Bool? = nil,
                keys: [String]? = nil, left: String? = nil, leftTitle: String? = nil, expect: String? = nil) {
        self.verb = verb; self.app = app; self.text = text; self.chat = chat
        self.seconds = seconds; self.minimizeAfter = minimizeAfter
        self.keys = keys; self.left = left; self.leftTitle = leftTitle; self.expect = expect
    }
}

/// A running copy of the app.
public struct AppRunning: Equatable {
    public var version: String
    public init(version: String) { self.version = version }
}

/// What a request needs from the Mac it runs on. The real one is in rapp-host; the tests use a fake.
public protocol AppHost: AnyObject {
    /// This process may use the accessibility API.
    var axTrusted: Bool { get }
    var screenLocked: Bool { get }
    /// nil: the app is not running (it is never started).
    func running(_ profile: AppProfile) -> AppRunning?
    func driver(_ profile: AppProfile) -> AppDriver?
    /// A monotonic clock, in seconds.
    func now() -> TimeInterval
    /// Runs `body` while no other request acts on the same app; nil: the lock could not be taken (`body` did
    /// not run).
    func exclusive<T>(_ profile: AppProfile, _ body: () -> T) -> T?
    /// The copy of `profile`'s app running here is rApp, whatever its bundle id says (SF-261213-08).
    func isRapp(_ profile: AppProfile) -> Bool
}

public extension AppHost {
    func isRapp(_ profile: AppProfile) -> Bool { false }
}

/// How long a request waits for another one on the same app to finish.
public let appLockWaitSeconds: Double = 90

/// The answer: `fields` as one JSON line, and the exit code.
public struct AppReply {
    public var fields: [String: Any]
    public var exit: Int32
    public var line: String

    init(_ fields: [String: Any], exit: Int32) {
        self.fields = fields; self.exit = exit; line = jsonLine(fields)
    }

    /// A failure found before a request reaches `handleAppRequest` (it could not be read, no data file).
    public static func failure(error: String, detail: String, exit: Int32) -> AppReply {
        var f: [String: Any] = ["ok": false, "error": error, "detail": detail]
        if exit == 3 { f["retryable"] = retryable.contains(error) }
        return AppReply(f, exit: exit)
    }

    /// The exit-3 errors that may go away by themselves (another request holds the app, the screen is locked).
    static let retryable: Set<String> = [AppError.lock.rawValue, AppError.locked.rawValue]
}

/// Answers one request (spec 0.1). Every reply has `ok`; a failure has `error` and a Chinese `detail`.
/// The message and the reply text never go into `detail`. Every `key` reply says how many keys were pressed.
public func handleAppRequest(_ request: AppRequest, profiles: [AppProfile], host: AppHost) -> AppReply {
    let reply = answer(request, profiles: profiles, host: host)
    guard request.verb == "key", reply.fields["keysPressed"] == nil else { return reply }
    return AppReply(reply.fields.merging(["keysPressed": 0]) { $1 }, exit: reply.exit)
}

private func answer(_ request: AppRequest, profiles: [AppProfile], host: AppHost) -> AppReply {
    // rApp never works itself (SF-261213-08): a data file naming it is not used at all.
    if let why = RappSelf.refusal(in: profiles) { return failure(.refused, why) }
    let onBox: Bool
    switch request.verb {
    case "ls": return list(profiles, host)
    case "send", "wait", "read": onBox = false
    case "clear", "key", "peek": onBox = true
    default: return failure(.usage, "不认识「\(request.verb)」，只能是 ls、send、wait、read、clear、key、peek")
    }

    // Fields, all checked before any window is touched.
    var missing: [String] = []
    if request.app.map(isBlank) ?? true { missing.append("app") }
    if !onBox, request.text == nil { missing.append("text") }
    if request.chat == nil { missing.append("chat") }
    if request.verb == "key", request.keys == nil { missing.append("keys") }
    if !missing.isEmpty { return failure(.usage, "少了 " + missing.joined(separator: "、")) }
    let app = request.app!, text = request.text ?? "", chat = request.chat!
    if !onBox, isBlank(text) { return failure(.usage, "要发的话是空的") }
    if isBlank(chat) { return failure(.usage, "没写是哪个对话") }
    var keys: [BoxKey] = []
    if request.verb == "key" {
        switch parseKeys(request.keys!) {
        case .failure(let e): return failure(.usage, e.reason)
        case .success(let k): keys = k
        }
        if keys.contains(.enter), request.expect.map(isBlank) ?? true {
            return failure(.usage, "按回车要带上东家看过的字")
        }
    }
    // Only both together are the Host's words.
    let left = request.left.flatMap { text in request.leftTitle.map { LeftText(title: $0, text: text) } }
    var seconds: Double = 0
    if request.verb == "wait" || request.verb == "read" {
        let (standard, most): (Double, Double) = request.verb == "wait" ? (20, 600) : (15, 60)
        let asked = request.seconds ?? standard
        guard asked.isFinite, asked > 0 else { return failure(.usage, "等多久要写一个大于 0 的秒数") }
        seconds = min(asked, most)
    }

    // The app, and whether it can be acted on.
    guard let profile = profiles.first(where: { $0.matches(app) }) else {
        return failure(.noApp, "还不会操作「\(app)」这个应用")
    }
    // By bundle id and by what is running, never by name.
    guard !RappSelf.isRapp(bundleId: profile.bundleId), !host.isRapp(profile) else {
        return failure(.refused, RappSelf.refusal)
    }
    guard host.axTrusted else {
        return failure(.permission, "没有辅助功能权限，读不了窗口。到「系统设置」›「隐私与安全性」›「辅助功能」里打开")
    }
    guard !host.screenLocked else { return failure(.locked, "电脑锁着屏，先解锁") }
    guard let running = host.running(profile) else {
        return failure(.notRunning, "\(profile.name) 没在运行，先把它打开")
    }
    guard let d = host.driver(profile), d.snapshot() != nil else {
        return failure(.noWindow, "找不到 \(profile.name) 的窗口")
    }

    let job = Job(profile: profile, d: d, host: host, text: text, chat: chat, seconds: seconds)
    let reply: AppReply
    switch request.verb {
    case "send": reply = host.exclusive(profile) { job.send(version: running.version, left: left) } ?? lockRefused()
    case "wait": reply = job.wait()
    case "read": reply = host.exclusive(profile) { job.read(minimizeAfter: request.minimizeAfter == true) } ?? lockRefused()
    default:
        let box = BoxJob(profile: profile, d: d, chat: chat, left: left)
        reply = host.exclusive(profile) { box.run(request.verb, keys: keys, expect: request.expect) } ?? lockRefused()
    }
    // Past the common checks every reply says whether this request restored the window.
    guard reply.fields["restored"] == nil else { return reply }
    return AppReply(reply.fields.merging(["restored": false]) { $1 }, exit: reply.exit)
}

private enum AppError: String {
    case notRunning = "not_running", noWindow = "no_window", usage, refused, permission, locked, lock, human, busy
    case noApp = "no_app", step, chat, switched, foreign, timeout
    /// The box holds no words of the Host; nothing was done to it.
    case notMine = "not_mine"
    /// The box no longer reads the card's words; Return was not pressed.
    case changed

    var exit: Int32 {
        switch self {
        case .notRunning, .noWindow: return 1
        case .usage, .refused, .notMine, .changed: return 2
        case .permission, .locked, .lock: return 3
        case .human: return 10
        case .busy: return 11
        case .noApp: return 12
        case .step: return 13
        case .chat: return 14
        case .switched, .foreign: return 15
        case .timeout: return 16
        }
    }
}

/// A failure reply. `human` always says `leftOurText` (false unless given); exit 3 always says `retryable`.
private func failure(_ error: AppError, _ detail: String, _ extra: [String: Any] = [:]) -> AppReply {
    var f = extra
    f["ok"] = false; f["error"] = error.rawValue; f["detail"] = detail
    if error == .human, f["leftOurText"] == nil { f["leftOurText"] = false }
    if error.exit == 3 { f["retryable"] = AppReply.retryable.contains(error.rawValue) }
    return AppReply(f, exit: error.exit)
}

/// A version that could not be read is null, never "".
private func versionField(_ v: String) -> Any { v.isEmpty ? NSNull() : v }

private func success(_ fields: [String: Any]) -> AppReply {
    var f = fields
    f["ok"] = true
    return AppReply(f, exit: 0)
}

/// Where a send, clear or key stopped: the step, the check (Chinese `result`, `check` for programs), and whether
/// Send or Return was pressed (then what happened is unknown: never send again).
private func stepFields(_ step: SendStep, _ result: CheckResult, pressed: Bool) -> [String: Any] {
    ["step": step.rawValue, "result": result.rawValue, "check": result.key, "pressed": pressed]
}

/// A step that did not check out, before anything was sent: the text refused (2), no window (1), another
/// conversation (14), or a step (13).
private func stepFailure(_ step: SendStep, _ result: CheckResult, _ why: String, _ extra: [String: Any]) -> AppReply {
    let at = extra.merging(stepFields(step, result, pressed: false)) { $1 }
    switch step {
    case .text: return failure(.refused, why, at)
    case .window: return failure(.noWindow, why, at)
    case .chat: return failure(.chat, why, at)
    case .input, .write, .send, .clear, .focus, .key: return failure(.step, why, at)
    }
}

/// What the box held at the end (`boxEnd`, and `boxLeft` when it is the Host's words) and the conversation, for
/// every send, clear, key and peek reply. The service takes them out before anyone else sees the reply.
private func boxFields(_ end: BoxEnd?, title: String?) -> [String: Any] {
    var f: [String: Any] = [:]
    switch end {
    case .mine(let s)?: f["boxEnd"] = "mine"; f["boxLeft"] = s
    case .empty?: f["boxEnd"] = "empty"
    case .other?: f["boxEnd"] = "other"
    case nil: break
    }
    if let title, !title.isEmpty { f["title"] = title }
    return f
}

/// Nobody has touched this Mac for a minute: windows may be restored or minimized.
private func nobodyAround(_ d: AppDriver) -> Bool { d.humanIdleSeconds() >= humanWindowSeconds }

private let personNearby = "有人刚在用这台电脑，先不动窗口"

private func lockRefused() -> AppReply {
    failure(.lock, "另一条命令正占着这个应用，等了 \(Int(appLockWaitSeconds)) 秒没拿到锁")
}

// MARK: - ls

/// Every app in the data file; reads only, never restores, never takes the lock.
private func list(_ profiles: [AppProfile], _ host: AppHost) -> AppReply {
    let trusted = host.axTrusted
    let apps = profiles.map { p -> [String: Any] in
        var e: [String: Any] = ["id": p.id, "name": p.name, "tested": p.tested, "confirmEach": p.confirmEach]
        guard let run = host.running(p) else {
            e["running"] = false; e["version"] = NSNull()
            return e
        }
        e["running"] = true; e["version"] = versionField(run.version)
        e["chat"] = NSNull(); e["minimized"] = NSNull(); e["busy"] = NSNull()
        if trusted, let d = host.driver(p) {
            e["minimized"] = d.isMinimized
            if let w = d.snapshot() {
                e["chat"] = p.conversationTitle(in: w).map(p.chatName) ?? NSNull()
                // A read cut short may miss the busy sign.
                e["busy"] = w.cut ? NSNull() : p.isBusy(w)
            }
        }
        return e
    }
    return success(["apps": apps, "trusted": trusted])
}

// MARK: - clear, key, peek

private struct BoxJob {
    let profile: AppProfile
    let d: AppDriver
    let chat: String
    let left: LeftText?

    /// Called inside the lock. A window this run restored is minimized again afterwards, whatever came of it,
    /// unless someone is there now.
    func run(_ verb: String, keys: [BoxKey], expect: String?) -> AppReply {
        let wasMinimized = d.isMinimized
        let r: BoxReport
        switch verb {
        case "clear": r = performClear(chat: chat, left: left, profile: profile, driver: d)
        case "key": r = performKeys(keys, chat: chat, left: left, expect: expect, profile: profile, driver: d)
        default: r = performPeek(chat: chat, left: left, profile: profile, driver: d)
        }
        let restored = wasMinimized && !d.isMinimized
        var extra = boxFields(r.end, title: r.title).merging(["restored": restored]) { $1 }
        if verb == "key" { extra["keysPressed"] = r.pressed }
        let reply: AppReply
        switch r.outcome {
        case .cleared(let s):
            reply = success(extra.merging(["already": s.isEmpty, "chars": s.count, "cleared": s]) { $1 })
        case .keys(let changed):
            reply = success(extra.merging(keyBox(r)) { $1 }.merging(["boxChanged": changed]) { $1 })
        case .sent:
            reply = success(extra.merging(keyBox(r)) { $1 }.merging([
                "boxChanged": false, "sent": true, "wasMinimized": wasMinimized,
            ]) { $1 })
        case .peeked(let s): reply = success(extra.merging(["box": s, "boxMine": true]) { $1 })
        case .humanBusy(let why): reply = failure(.human, why, extra)
        case .appBusy:
            reply = failure(.busy, "\(profile.name) 正在回答，等它说完再\(verb == "clear" ? "清" : "按")", extra)
        case .notMine(let why): reply = failure(.notMine, why, extra)
        case .changed(let why): reply = failure(.changed, why, extra)
        case .failed(let step, let result, let why): reply = stepFailure(step, result, why, extra)
        case .unconfirmed(let result, let why):
            reply = failure(.step, why, extra.merging(stepFields(.send, result, pressed: true)) { $1 })
        }
        if restored, nobodyAround(d) { d.minimize() }
        return reply
    }

    /// The box before and after the keys (full text: only the device's own app-log keeps it), its length in
    /// characters, and whether it is the Host's words.
    private func keyBox(_ r: BoxReport) -> [String: Any] {
        let box: String
        switch r.end {
        case .mine(let s)?: box = s
        case .empty?: box = ""
        default: box = r.box ?? ""
        }
        var mine = false
        if case .mine? = r.end { mine = true }
        return ["boxBefore": r.before ?? "", "box": box, "boxChars": boxWords(box).count, "boxMine": mine]
    }
}

// MARK: - send, wait, read

private struct Job {
    let profile: AppProfile
    let d: AppDriver
    let host: AppHost
    let text: String
    let chat: String
    let seconds: Double

    /// Called inside the lock.
    func send(version: String, left: LeftText?) -> AppReply {
        let wasMinimized = d.isMinimized
        let report = performSendReporting(text, chat: chat, profile: profile, driver: d, left: left)
        let restored = wasMinimized && !d.isMinimized
        let extra = boxFields(report.end, title: report.title).merging(["restored": restored]) { $1 }
        let reply: AppReply
        switch report.outcome {
        case .sent(let title):
            return success(extra.merging([
                "id": profile.id, "title": title, "wasMinimized": wasMinimized,
                "version": versionField(version), "tested": profile.tested, "confirmEach": profile.confirmEach,
            ]) { $1 })
        case .humanBusy(let why, let left): reply = failure(.human, why, extra.merging(["leftOurText": left]) { $1 })
        case .appBusy: reply = failure(.busy, "\(profile.name) 正在回答，等它说完再发", extra)
        case .unconfirmed(let result, let why):
            reply = failure(.step, why, extra.merging(stepFields(.send, result, pressed: true)) { $1 })
        case .failed(let step, let result, let why): reply = stepFailure(step, result, why, extra)
        }
        // Put back the window this send restored, unless someone is there now.
        if restored, nobodyAround(d) { d.minimize() }
        return reply
    }

    /// Only the restore and the putting back take the lock; the watching does not.
    func wait() -> AppReply {
        var restored = false
        var stopped: AppReply?
        if d.isMinimized {
            guard let r = host.exclusive(profile, { restoreIfMinimized() }) else { return lockRefused() }
            restored = r.restored
            stopped = r.stop
        }
        let extra: [String: Any] = restored ? ["restored": true] : [:]
        let reply: AppReply
        if let stopped {
            reply = stopped
        } else {
            switch watch(extra) {
            case .stop(let r): reply = r
            case .got(let state, _): reply = success(extra.merging(["state": state]) { $1 })
            }
        }
        // Lock taken by another command now: the window is left open.
        if restored { _ = host.exclusive(profile) { putBack() } }
        return reply
    }

    /// Called inside the lock.
    func read(minimizeAfter: Bool) -> AppReply {
        let r = restoreIfMinimized()
        let extra: [String: Any] = r.restored ? ["restored": true] : [:]
        let reply: AppReply
        if let stop = r.stop {
            reply = stop
        } else {
            switch watch(extra) {
            case .stop(let s): reply = s
            case .got(let state, let text):
                reply = success(extra.merging(["state": state, "reply": text]) { $1 })
            }
        }
        // Asked to, or restored here: put the window back whatever came of it, unless someone is there now.
        if r.restored || minimizeAfter { putBack() }
        return reply
    }

    /// Minimizes the window again when nobody is using the Mac at this moment.
    private func putBack() {
        if !d.isMinimized, nobodyAround(d) { d.minimize() }
    }

    /// A minimized window is restored only when nobody has used the Mac for a minute (checked again right
    /// before activating), then given up to 5 seconds for the conversation name to show. `restored`: this
    /// call restored it (also when it stopped after that).
    private func restoreIfMinimized() -> (restored: Bool, stop: AppReply?) {
        guard d.isMinimized else { return (false, nil) }
        guard nobodyAround(d) else { return (false, failure(.human, personNearby)) }
        d.restore()
        if profile.activateAfterRestore {
            guard nobodyAround(d) else { return (true, failure(.human, personNearby, ["restored": true])) }
            d.activateAndReturn()
        }
        for _ in 0..<5 {
            d.pause(1)
            if let w = d.snapshot(), profile.conversationTitle(in: w) != nil { break }
        }
        return (true, nil)
    }

    private enum Watched { case got(state: String, reply: String), stop(AppReply) }

    /// Looks every 1.5 seconds until the reply is done (or received, for an app with no busy sign), the
    /// conversation changes, someone else's message shows, the window is gone 5 reads in a row, or time is up.
    private func watch(_ extra: [String: Any]) -> Watched {
        let deadline = host.now() + seconds
        var w = ReplyWatch(profile: profile, sent: text, chat: chat)
        var misses = 0
        var seen = Seen.nothing
        while true {
            if let window = d.snapshot() {
                misses = 0
                switch w.observe(window, at: host.now()) {
                case .done(let reply): return .got(state: "done", reply: reply)
                case .received(let reply): return .got(state: "received", reply: reply)
                case .otherChat(let title):
                    return .stop(failure(.switched, "现在打开的是「\(title)」，不是「\(chat)」。对话被切走了，没再等", extra))
                case .foreign:
                    return .stop(failure(.foreign, "这句话后面又有人发了一句，回复可能是答那句的，没交出来", extra))
                case .running:
                    if !window.cut { seen = whatIsSeen(window) }
                }
            } else {
                misses += 1
                if misses >= 5 { return .stop(failure(.noWindow, "连着 5 次读不到 \(profile.name) 的窗口", extra)) }
            }
            if host.now() >= deadline {
                let waited = "等了 \(Int(seconds.rounded(.up))) 秒，"
                let why: String
                switch seen {
                case .answering: why = "它还在答，还没说完"
                case .message: why = "看到了这次发的话，还没看到回复"
                case .nothing: why = "对话里没看到这次发的话"
                }
                return .stop(failure(.timeout, waited + why, extra.merging(["answering": seen == .answering]) { $1 }))
            }
            d.pause(1.5)
        }
    }

    private enum Seen { case nothing, message, answering }

    /// The last whole read: this message is not there, it is there with nothing after it yet, or it is there
    /// with a reply or a busy sign (answering).
    private func whatIsSeen(_ window: UINode) -> Seen {
        switch replyAfter(text, in: turns(window, profile: profile)) {
        case .messageMissing, .foreign: return .nothing
        case .reply: return .answering
        case .noReply: return profile.isBusy(window) ? .answering : .message
        }
    }
}
