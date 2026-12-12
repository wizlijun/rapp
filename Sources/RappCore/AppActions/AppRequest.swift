import Foundation

/// One request to `rapp-host app`: a JSON object on standard input.
public struct AppRequest: Codable, Equatable {
    /// ls | send | wait | read
    public var verb: String
    public var app: String?
    public var text: String?
    public var chat: String?
    /// wait: default 20, at most 600; read: default 15, at most 60.
    public var seconds: Double?
    /// read: minimize the window again after a reply was read.
    public var minimizeAfter: Bool?

    public init(verb: String, app: String? = nil, text: String? = nil, chat: String? = nil,
                seconds: Double? = nil, minimizeAfter: Bool? = nil) {
        self.verb = verb; self.app = app; self.text = text; self.chat = chat
        self.seconds = seconds; self.minimizeAfter = minimizeAfter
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
}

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
        AppReply(["ok": false, "error": error, "detail": detail], exit: exit)
    }
}

/// Answers one request (spec 0.1). Every reply has `ok`; a failure has `error` and a Chinese `detail`.
/// The message and the reply text never go into `detail`.
public func handleAppRequest(_ request: AppRequest, profiles: [AppProfile], host: AppHost) -> AppReply {
    switch request.verb {
    case "ls": return list(profiles, host)
    case "send", "wait", "read": break
    default: return failure(.usage, "不认识「\(request.verb)」，只能是 ls、send、wait、read")
    }

    // Fields.
    var missing: [String] = []
    if request.app.map(isBlank) ?? true { missing.append("app") }
    if request.text == nil { missing.append("text") }
    if request.chat == nil { missing.append("chat") }
    if !missing.isEmpty { return failure(.usage, "少了 " + missing.joined(separator: "、")) }
    let app = request.app!, text = request.text!, chat = request.chat!
    if isBlank(text) { return failure(.usage, "要发的话是空的") }
    if isBlank(chat) { return failure(.usage, "没写是哪个对话") }
    var seconds: Double = 0
    if request.verb != "send" {
        let (standard, most): (Double, Double) = request.verb == "wait" ? (20, 600) : (15, 60)
        let asked = request.seconds ?? standard
        guard asked.isFinite, asked > 0 else { return failure(.usage, "等多久要写一个大于 0 的秒数") }
        seconds = min(asked, most)
    }

    // The app, and whether it can be acted on.
    guard let profile = profiles.first(where: { $0.matches(app) }) else {
        return failure(.noApp, "还不会操作「\(app)」这个应用")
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
    switch request.verb {
    case "send": return host.exclusive(profile) { job.send(version: running.version) } ?? lockRefused()
    case "wait": return job.wait()
    default: return host.exclusive(profile) { job.read(minimizeAfter: request.minimizeAfter == true) } ?? lockRefused()
    }
}

private enum AppError: String {
    case notRunning = "not_running", noWindow = "no_window", usage, refused, permission, locked, lock, human, busy
    case noApp = "no_app", step, chat, switched, foreign, timeout

    var exit: Int32 {
        switch self {
        case .notRunning, .noWindow: return 1
        case .usage, .refused: return 2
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

private func failure(_ error: AppError, _ detail: String, _ extra: [String: Any] = [:]) -> AppReply {
    var f = extra
    f["ok"] = false; f["error"] = error.rawValue; f["detail"] = detail
    return AppReply(f, exit: error.exit)
}

private func success(_ fields: [String: Any]) -> AppReply {
    var f = fields
    f["ok"] = true
    return AppReply(f, exit: 0)
}

/// Nobody has touched this Mac for a minute: windows may be restored or minimized.
private func nobodyAround(_ d: AppDriver) -> Bool { d.humanIdleSeconds() >= humanWindowSeconds }

private let personNearby = "有人刚在用这台电脑，先不动窗口"

private func lockRefused() -> AppReply { failure(.lock, "另一条命令正占着这个应用，没拿到锁") }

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
        e["running"] = true; e["version"] = run.version
        e["chat"] = NSNull(); e["minimized"] = NSNull(); e["busy"] = NSNull()
        if trusted, let d = host.driver(p) {
            e["minimized"] = d.isMinimized
            if let w = d.snapshot() {
                e["chat"] = p.conversationTitle(in: w) ?? NSNull()
                e["busy"] = p.isBusy(w)
            }
        }
        return e
    }
    return success(["apps": apps, "trusted": trusted])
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
    func send(version: String) -> AppReply {
        let wasMinimized = d.isMinimized
        let outcome = performSend(text, chat: chat, profile: profile, driver: d)
        let restored = wasMinimized && !d.isMinimized
        let extra: [String: Any] = restored ? ["restored": true] : [:]
        let reply: AppReply
        switch outcome {
        case .sent(let title):
            return success(extra.merging([
                "id": profile.id, "title": title, "wasMinimized": wasMinimized,
                "version": version, "tested": profile.tested,
            ]) { $1 })
        case .humanBusy(let why): reply = failure(.human, why, extra)
        case .appBusy: reply = failure(.busy, "\(profile.name) 正在回答，等它说完再发", extra)
        case .failed(let step, let result, let why):
            let at = extra.merging(["step": step.rawValue, "result": result.rawValue]) { $1 }
            switch step {
            case .text: reply = failure(.refused, why, at)
            case .window: reply = failure(.noWindow, why, at)
            case .chat: reply = failure(.chat, why, at)
            case .input, .write, .send: reply = failure(.step, why, at)
            }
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
        var got = false
        let reply: AppReply
        if let stop = r.stop {
            reply = stop
        } else {
            switch watch(extra) {
            case .stop(let s): reply = s
            case .got(let state, let text):
                got = true
                reply = success(extra.merging(["state": state, "reply": text]) { $1 })
            }
        }
        if r.restored || (got && minimizeAfter) { putBack() }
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
        var answering = false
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
                    answering = stillAnswering(window)
                }
            } else {
                misses += 1
                if misses >= 5 { return .stop(failure(.noWindow, "连着 5 次读不到 \(profile.name) 的窗口", extra)) }
            }
            if host.now() >= deadline {
                let waited = "等了 \(Int(seconds.rounded(.up))) 秒，"
                return .stop(failure(.timeout, waited + (answering ? "它还在答，还没说完" : "对话里没看到这次发的话"), extra))
            }
            d.pause(1.5)
        }
    }

    /// The window shows a busy sign, or this message is there (with or without a reply growing after it).
    private func stillAnswering(_ window: UINode) -> Bool {
        if profile.isBusy(window) { return true }
        return replyAfter(text, in: turns(window, profile: profile)) != .messageMissing
    }
}
