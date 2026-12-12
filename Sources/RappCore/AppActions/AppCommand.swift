import Foundation

/// 一条 `rapp app` 请求。
public struct AppRequest: Codable, Equatable {
    /// ls | send | wait | read
    public var verb: String
    public var app: String?
    public var text: String?
    public var chat: String?
    /// wait 用，默认 600 秒。
    public var timeout: Double?
    /// read 用：发话时为它还原过。
    public var minimizeAfter: Bool?

    public init(verb: String, app: String? = nil, text: String? = nil, chat: String? = nil,
                timeout: Double? = nil, minimizeAfter: Bool? = nil) {
        self.verb = verb
        self.app = app
        self.text = text
        self.chat = chat
        self.timeout = timeout
        self.minimizeAfter = minimizeAfter
    }
}

public struct AppStatus: Equatable {
    public var running: Bool
    public var version: String?

    public init(running: Bool, version: String?) {
        self.running = running
        self.version = version
    }
}

/// 这台设备：能问 app 在不在、拿到动手的办法。
public protocol AppDevice: AnyObject {
    var trusted: Bool { get }
    var screenLocked: Bool { get }
    func status(_ profile: AppProfile) -> AppStatus
    /// 没在运行返回 nil。
    func driver(_ profile: AppProfile) -> AppDriver?
    /// 单调时钟。
    func now() -> TimeInterval
    /// 对同一个 app 动手的事一次只做一件。
    func exclusive<T>(_ profile: AppProfile, _ body: () -> T) -> T
}

public struct AppReply {
    public var fields: [String: Any]
    public var exit: Int32
    public var line: String

    public init(fields: [String: Any], exit: Int32) {
        self.fields = fields
        self.exit = exit
        line = jsonLine(fields)
    }

    fileprivate static func ok(_ fields: [String: Any]) -> AppReply {
        AppReply(fields: fields.merging(["ok": true]) { $1 }, exit: 0)
    }

    fileprivate static func fail(_ failure: AppFailure, _ detail: String,
                                 _ more: [String: Any] = [:]) -> AppReply {
        let fields: [String: Any] = ["ok": false, "error": failure.rawValue, "detail": detail]
        return AppReply(fields: fields.merging(more) { $1 }, exit: failure.exit)
    }
}

/// 结果里的 `error`，每个对应一个退出码。
private enum AppFailure: String {
    case notRunning = "not_running", noWindow = "no_window", usage, permission, locked
    case human, busy, noRecipe = "no_recipe", step, chat, switched, foreign, timeout

    var exit: Int32 {
        switch self {
        case .notRunning, .noWindow: return 1
        case .usage: return 2
        case .permission, .locked: return 3
        case .human: return 10
        case .busy: return 11
        case .noRecipe: return 12
        case .step: return 13
        case .chat: return 14
        case .switched, .foreign: return 15
        case .timeout: return 16
        }
    }
}

/// 「有人在用」按这么多秒算。
private let humanWindow: Double = 60

public func runAppRequest(_ request: AppRequest, profiles: [AppProfile], device: AppDevice) -> AppReply {
    if request.verb == "ls" { return .ok(["apps": profiles.map { entry($0, device: device) }]) }
    guard ["send", "wait", "read"].contains(request.verb) else { return .fail(.usage, "不认识的动作") }
    guard let query = request.app else { return .fail(.usage, "没说是哪个应用") }
    guard let profile = profiles.first(where: { $0.matches(query) }) else {
        return .fail(.noRecipe, "还不会操作「\(query)」")
    }
    guard let text = request.text, let chat = request.chat,
          !text.allSatisfy(\.isWhitespace), !chat.allSatisfy(\.isWhitespace) else { return .fail(.usage, "要带上发的话和对话名") }
    if !device.trusted { return .fail(.permission, "这台设备还没给辅助功能权限") }
    if device.screenLocked { return .fail(.locked, "这台设备锁屏了") }
    guard device.status(profile).running, let driver = device.driver(profile) else {
        return .fail(.notRunning, "\(profile.name) 没在运行")
    }
    guard driver.window() != nil else { return noWindow(profile) }

    let target = Target(profile: profile, driver: driver, device: device, text: text, chat: chat)
    switch request.verb {
    case "send": return device.exclusive(profile) { target.send() }
    case "wait": return target.wait(timeout: request.timeout ?? 600)
    default: return device.exclusive(profile) { target.read(minimizeAfter: request.minimizeAfter ?? false) }
    }
}

private func noWindow(_ profile: AppProfile) -> AppReply {
    .fail(.noWindow, "找不到 \(profile.name) 的窗口")
}

/// ls 的一条。只看，不还原任何窗口。
private func entry(_ profile: AppProfile, device: AppDevice) -> [String: Any] {
    let status = device.status(profile)
    let driver = status.running ? device.driver(profile) : nil
    let window = driver?.window()
    return ["id": profile.id, "name": profile.name, "running": status.running,
            "version": status.version ?? "", "tested": profile.tested,
            "chat": window.flatMap { profile.conversationTitle(in: $0) } ?? "",
            "minimized": driver?.isMinimized ?? false,
            "busy": window.map { profile.isBusy($0) } ?? false]
}

/// 核对过前置条件的一个目标。
private struct Target {
    let profile: AppProfile
    let driver: AppDriver
    let device: AppDevice
    let text: String
    let chat: String

    func send() -> AppReply {
        let wasMinimized = driver.isMinimized
        let outcome = performSend(text, chat: chat, profile: profile, driver: driver)
        if case .sent(let title, let wasMinimized) = outcome {
            return .ok(["id": profile.id, "title": title, "wasMinimized": wasMinimized,
                        "version": device.status(profile).version ?? "", "tested": profile.tested])
        }
        // 为它还原过的窗口，没发成就收回去。
        if wasMinimized, !driver.isMinimized { minimizeIfUnused() }
        switch outcome {
        case .sent: preconditionFailure("handled above")
        case .humanBusy: return .fail(.human, "有人在用，或输入框里有没发出去的字，什么都没写")
        case .appBusy: return .fail(.busy, "\(profile.name) 还在忙（在回复或在等确认），什么都没写")
        case .failed(.text, _, let detail): return .fail(.usage, detail)
        case .failed(.window, _, let detail): return .fail(.noWindow, detail)
        case .failed(.chat, _, let detail): return .fail(.chat, detail)
        case .failed(let step, let result, let detail):
            return .fail(.step, detail, ["step": step.rawValue, "result": result.rawValue])
        }
    }

    /// 只有还原窗口那一下要独占，等回复的时候别人可以用。
    func wait(timeout: Double) -> AppReply {
        guard let restored = device.exclusive(profile, restoreIfMinimized) else { return humanAtDevice() }
        return noting(restored, watchReply(timeout: timeout, restored: restored))
    }

    private func watchReply(timeout: Double, restored: Bool) -> AppReply {
        var watch = ReplyWatch(profile: profile, sent: text, chat: chat)
        let deadline = device.now() + timeout
        var missing = 0
        while true {
            let window = driver.window()
            if let window {
                missing = 0
                switch watch.observe(window, now: device.now()) {
                case .running: break
                case .done(let reply): return .ok(["state": "done", "reply": reply, "restored": restored])
                case .received(let reply): return .ok(["state": "received", "reply": reply, "restored": restored])
                case .foreignMessage: return foreign()
                case .otherChat(let title): return switched(to: title)
                }
            } else {
                missing += 1
                // 连着几次都没有窗口，是关了或退出了，不用等到超时。
                if missing >= 5 { return noWindow(profile) }
            }
            if device.now() >= deadline {
                return window == nil ? noWindow(profile) : .fail(.timeout, "等到超时了，还在忙")
            }
            driver.pause(1.5)
        }
    }

    func read(minimizeAfter: Bool) -> AppReply {
        guard let restored = restoreIfMinimized() else { return humanAtDevice() }
        return noting(restored, readReply(minimize: minimizeAfter || restored))
    }

    private func readReply(minimize: Bool) -> AppReply {
        guard let window = driver.window() else { return noWindow(profile) }
        guard let title = profile.conversationTitle(in: window) else {
            return unverified("chat", "读不到当前对话的名字")
        }
        if !titleMatches(title, chat: chat) { return switched(to: title) }
        if profile.isBusy(window) { return .fail(.timeout, "还在忙，回复没说完") }
        switch replyAfter(text, in: turns(window, profile: profile)) {
        case .messageMissing: return unverified("read", "对话里没找到发出去的那句话")
        case .foreignMessage: return foreign()
        case .noReply: return .fail(.timeout, "还没有回复")
        case .reply(let reply):
            if minimize { minimizeIfUnused() }
            return .ok(["reply": reply])
        }
    }

    /// 为它还原过窗口又没成的，在结果里说一声，调用方好知道要收回去。
    private func noting(_ restored: Bool, _ reply: AppReply) -> AppReply {
        guard restored, reply.exit != 0 else { return reply }
        return AppReply(fields: reply.fields.merging(["restored": true]) { $1 }, exit: reply.exit)
    }

    /// 最小化了就还原。返回还原过没有；有人在用这台设备时不动，返回 nil。
    private func restoreIfMinimized() -> Bool? {
        guard driver.isMinimized else { return false }
        if driver.humanIdleSeconds() < humanWindow { return nil }
        driver.restore()
        if profile.activateAfterRestore { driver.activateAndReturn() }
        for _ in 0..<5 {
            if driver.window().flatMap({ profile.conversationTitle(in: $0) }) != nil { break }
            driver.pause(1)
        }
        return true
    }

    private func minimizeIfUnused() {
        if !driver.humanUsingApp() { driver.minimize() }
    }

    private func humanAtDevice() -> AppReply {
        .fail(.human, "窗口最小化了，这台设备上有人在用，没去动它")
    }

    private func foreign() -> AppReply {
        .fail(.foreign, "发出去以后，对话里又有别人发了话")
    }

    private func switched(to title: String) -> AppReply {
        .fail(.switched, "当前对话是「\(title)」，不是「\(chat)」")
    }

    private func unverified(_ step: String, _ detail: String) -> AppReply {
        .fail(.step, detail, ["step": step, "result": CheckResult.unverifiable.rawValue])
    }
}
