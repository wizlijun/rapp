import Foundation

// The worker command line (platform spec §5): argument parsing, JSON lines on
// stdout, and the commands read from stdin. Shared by rapp-host and rapp-client.

public let rappVersion = "0.3.0"

/// Exit codes of both workers.
public enum ExitCode {
    public static let ok: Int32 = 0
    public static let runtime: Int32 = 1
    public static let usage: Int32 = 2
    public static let permission: Int32 = 3
    public static let version: Int32 = 5
}

public struct HostServeOptions: Equatable {
    /// The app this host shares; nil for the legacy form, which takes the app from each Hello.
    public var app: String?
    public var token: String
    public var port: UInt16
    /// The address to listen on; nil listens on every interface.
    public var bind: String?
    public var json: Bool
    /// Every key, click and paste goes out on stdout as a `post` event instead of into this session: another
    /// process (`rapp-host screen`) posts them where the screen is. This host then only captures.
    public var relayInput: Bool

    public init(app: String?, token: String, port: UInt16, bind: String?, json: Bool, relayInput: Bool = false) {
        self.app = app
        self.token = token
        self.port = port
        self.bind = bind
        self.json = json
        self.relayInput = relayInput
    }
}

public enum HostCommand: Equatable {
    case serve(HostServeOptions)
    case listApps(json: Bool)
    /// The apps installed on this Mac, running or not (plan 2026-12-04-rapp-installed-apps).
    case listInstalled(json: Bool)
    /// Opens the file with this Mac's default app for it (session-resources spec §16).
    case openFile(path: String, json: Bool)
    /// `prompt`: ask macOS for what is missing, so the system lists this app.
    case check(json: Bool, prompt: Bool)
    case version(json: Bool)
    case lock(json: Bool)
    case stayAwake(json: Bool)
    /// Watches who is on the screen, and posts relayed input there (follow-the-screen spec §5).
    case screen(json: Bool)
    /// One `rapp app` request on stdin, one JSON line on stdout (plan 2026-12-12-rapp-app-commands-a-exec).
    /// `actions`: the data file, else the one in the app bundle.
    case app(actions: String?)
}

public enum ClientCommand: Equatable {
    case connect(RemoteAddress, json: Bool)
    case version(json: Bool)
}

/// Splits flags (`--name value`, or bare `--json`) from positional arguments.
private struct Arguments {
    var values = [String: String]()
    var json = false
    var flags = Set<String>()
    var positional = [String]()

    init(_ args: [String], valued: Set<String>, bare: Set<String> = []) throws {
        var rest = args[...]
        while let arg = rest.popFirst() {
            if arg == "--json" {
                json = true
            } else if bare.contains(arg) {
                flags.insert(arg)
            } else if valued.contains(arg) {
                guard let value = rest.popFirst() else { throw CodecError("\(arg) needs a value") }
                values[arg] = value
            } else if arg.hasPrefix("--") {
                throw CodecError("unknown argument \(arg)")
            } else {
                positional.append(arg)
            }
        }
    }

    func noPositional() throws {
        if let extra = positional.first { throw CodecError("unexpected argument \(extra)") }
    }

    /// `--token`, else the variable named by `--token-env`; must not be empty.
    func token(_ environment: [String: String]) throws -> String {
        if let token = values["--token"] {
            guard !token.isEmpty else { throw CodecError("the token is empty") }
            return token
        }
        guard let name = values["--token-env"] else { throw CodecError("--token or --token-env is required") }
        guard let token = environment[name], !token.isEmpty else {
            throw CodecError("environment variable \(name) is empty or not set")
        }
        return token
    }
}

private func parsePort(_ text: String?, allowZero: Bool) throws -> UInt16 {
    guard let text else { return defaultPort }
    guard let port = UInt16(text), allowZero || port != 0 else { throw CodecError("bad port \(text)") }
    return port
}

public func parseHostArguments(_ args: [String], environment: [String: String]) throws -> HostCommand {
    let subcommand = args.first ?? ""
    switch subcommand {
    case "list-apps", "list-installed", "check", "version", "lock", "stay-awake", "screen":
        let parsed = try Arguments(Array(args.dropFirst()), valued: [],
                                   bare: subcommand == "check" ? ["--prompt"] : [])
        try parsed.noPositional()
        switch subcommand {
        case "list-apps": return .listApps(json: parsed.json)
        case "list-installed": return .listInstalled(json: parsed.json)
        case "check": return .check(json: parsed.json, prompt: parsed.flags.contains("--prompt"))
        case "lock": return .lock(json: parsed.json)
        case "stay-awake": return .stayAwake(json: parsed.json)
        case "screen": return .screen(json: parsed.json)
        default: return .version(json: parsed.json)
        }
    case "app":
        let parsed = try Arguments(Array(args.dropFirst()), valued: ["--actions"])
        try parsed.noPositional()
        // The answer is always one JSON line.
        guard !parsed.json else { throw CodecError("unknown argument --json") }
        return .app(actions: parsed.values["--actions"])
    case "open-file":
        let parsed = try Arguments(Array(args.dropFirst()), valued: [])
        guard let path = parsed.positional.first, !path.isEmpty else { throw CodecError("open-file needs a path") }
        guard parsed.positional.count == 1 else { throw CodecError("unexpected argument \(parsed.positional[1])") }
        return .openFile(path: path, json: parsed.json)
    case "serve":
        let parsed = try Arguments(Array(args.dropFirst()),
                                   valued: ["--app", "--token", "--token-env", "--port", "--bind"], bare: ["--relay-input"])
        try parsed.noPositional()
        guard let app = parsed.values["--app"], !app.isEmpty else { throw CodecError("--app is required") }
        return .serve(HostServeOptions(app: app, token: try parsed.token(environment),
                                       port: try parsePort(parsed.values["--port"], allowZero: true),
                                       bind: parsed.values["--bind"], json: parsed.json,
                                       relayInput: parsed.flags.contains("--relay-input")))
    default:
        // Legacy: rapp-host --token X [--port N]
        let parsed = try Arguments(args, valued: ["--token", "--port"])
        try parsed.noPositional()
        guard !parsed.json else { throw CodecError("unknown argument --json") }
        guard parsed.values["--token"] != nil else { throw CodecError("--token is required") }
        return .serve(HostServeOptions(app: nil, token: try parsed.token(environment),
                                       port: try parsePort(parsed.values["--port"], allowZero: false),
                                       bind: nil, json: false))
    }
}

public func parseClientArguments(_ args: [String], environment: [String: String]) throws -> ClientCommand {
    if args.first == "version" {
        let parsed = try Arguments(Array(args.dropFirst()), valued: [])
        try parsed.noPositional()
        return .version(json: parsed.json)
    }
    let parsed = try Arguments(args.first == "connect" ? Array(args.dropFirst()) : args, valued: ["--token-env"])
    guard parsed.positional.count == 1 else { throw CodecError("give exactly one address") }
    let fallback = parsed.values["--token-env"].flatMap { environment[$0] }
    return .connect(try RemoteAddress(url: parsed.positional[0], fallbackToken: fallback), json: parsed.json)
}

/// The client's exit code after the host sent `Error(reason)`.
public func exitCode(forHostError reason: String) -> Int32 {
    reason.hasPrefix("protocol version mismatch") ? ExitCode.version : ExitCode.runtime
}

/// The app a Hello asks for, given the app this host was started for (if any).
public func resolveHelloApp(requested: String, bound: String?) -> Result<String, CodecError> {
    guard let bound else { return .success(requested) }
    return requested.isEmpty || requested == bound ? .success(bound) : .failure(CodecError("this host shares \(bound)"))
}

/// Checks a Hello's token (constant time), then resolves the app it asks for.
public func checkHello(token: String, bundleID: String, expected: String, bound: String?) -> Result<String, CodecError> {
    guard constantTimeEquals(token, expected) else { return .failure(CodecError("bad token")) }
    return resolveHelloApp(requested: bundleID, bound: bound)
}

/// The `Error` reason sent to a client whose session another client took over.
public func takenOverError(by name: String?) -> String {
    guard let name, !name.isEmpty else { return "taken over" }
    return "taken over by \(name)"
}

/// The notice shown to the user for a takeover reason (with or without the `host says: ` prefix); nil for other reasons.
public func takeoverNotice(_ reason: String) -> String? {
    let prefix = "host says: "
    let text = reason.hasPrefix(prefix) ? String(reason.dropFirst(prefix.count)) : reason
    if text == "taken over" { return "这个窗口在另一台设备上打开了" }
    let by = "taken over by "
    if text.hasPrefix(by) {
        let name = text.dropFirst(by.count)
        return name.isEmpty ? "这个窗口在另一台设备上打开了" : "这个窗口在 \(name) 上打开了"
    }
    return nil
}

/// The notice shown to a client whose input is blocked because another client is operating A.
public func inputBlockedNotice(by: String) -> String {
    if by == rappInputBlocked { return rappInputBlockedNotice }
    return by.isEmpty ? "远端正在被另一台设备操作" : "远端正在被 \(by) 操作"
}

/// The `inputBlocked` reason for input dropped on rApp's own window there (SF-261213-08), and what B shows.
public let rappInputBlocked = "rapp"
public let rappInputBlockedNotice = "那边是 rApp 自己的窗口，rApp 不操作自己"

// MARK: JSON lines

/// One JSON object on one line, keys sorted.
public func jsonLine(_ object: [String: Any]) -> String {
    let data = try! JSONSerialization.data(withJSONObject: object, options: [.sortedKeys, .withoutEscapingSlashes])
    return String(decoding: data, as: UTF8.self)
}

/// Which way a clipboard item or file went.
public enum TransferDirection: String, Sendable { case aToB = "a_to_b", bToA = "b_to_a" }

public enum WorkerEvent: Equatable {
    case listening(port: UInt16)
    case sessionStarted(client: String, mode: Mode, fps: Int)
    case sessionEnded(reason: String)
    case rejected(reason: String)
    case stats(kbps: Double, fps: Int, width: Int, height: Int, rttMs: Int?, baseRttMs: Int?, latencyMs: Int?, weak: Bool,
                fulls: Int = 0, encMs: Int? = nil)
    case ready(width: Int, height: Int, title: String)
    /// The client's window table changed; `count` windows in it (multi-window spec §4.6).
    case windows(count: Int)
    /// One clipboard item or file finished crossing (observability spec §4.3). `name` only for files.
    case transfer(dir: TransferDirection, kind: ClipKind, bytes: UInt64, name: String?)
    /// This client's own input reached the host.
    case input
    /// This client's input was blocked because `by` is operating A.
    case inputBlocked(by: String)
    /// B had A's system password typed at the lock screen (never the password itself).
    case unlock
    case exit(code: Int32, reason: String)
    /// The `probe` command for `port` landed (peek spec): rapp-service may say hello on that connection now.
    case probing(port: UInt16)
    /// Relay mode: an input event (base64 of `CGEvent.data`) for `rapp-host screen` to post.
    case post(data: String)
    /// `rapp-host screen`: who is on the screen now; `name` is the account's name, when known.
    case screen(ScreenOwner, name: String?)
    /// `rapp-host screen`: input dropped since the last such line (at most one a second).
    case dropped(reason: String, count: Int)
    /// `rapp-host screen`: the answer of `CGSCreateLoginSession` (-1 with `error` when it was not called).
    case handedOver(result: Int32, error: String?)

    public var jsonLine: String {
        switch self {
        case let .listening(port):
            return RappCore.jsonLine(["event": "listening", "port": Int(port)])
        case let .sessionStarted(client, mode, fps):
            return RappCore.jsonLine(["event": "session", "state": "started", "client": client, "mode": mode.name, "fps": fps])
        case let .sessionEnded(reason):
            return RappCore.jsonLine(["event": "session", "state": "ended", "reason": reason])
        case let .rejected(reason):
            return RappCore.jsonLine(["event": "rejected", "reason": reason])
        case let .stats(kbps, fps, width, height, rttMs, baseRttMs, latencyMs, weak, fulls, encMs):
            // A decimal, so it prints as 12.3 rather than 12.300000000000001.
            let rounded = NSDecimalNumber(string: String(format: "%.1f", kbps))
            var object: [String: Any] = ["event": "stats", "kbps": rounded, "fps": fps, "width": width, "height": height,
                                         "weak": weak, "fulls": fulls]
            if let rttMs { object["rttMs"] = rttMs }
            if let baseRttMs { object["baseRttMs"] = baseRttMs }
            if let latencyMs { object["latencyMs"] = latencyMs }
            if let encMs { object["encMs"] = encMs }
            return RappCore.jsonLine(object)
        case let .ready(width, height, title):
            return RappCore.jsonLine(["event": "ready", "width": width, "height": height, "title": title])
        case let .windows(count):
            return RappCore.jsonLine(["event": "windows", "count": count])
        case let .transfer(dir, kind, bytes, name):
            var object: [String: Any] = ["event": "transfer", "dir": dir.rawValue, "kind": "\(kind)", "bytes": bytes]
            if let name { object["name"] = name }
            return RappCore.jsonLine(object)
        case .input:
            return RappCore.jsonLine(["event": "input"])
        case let .inputBlocked(by):
            return RappCore.jsonLine(["event": "input_blocked", "by": by])
        case .unlock:
            return RappCore.jsonLine(["event": "unlock"])
        case let .exit(code, reason):
            return RappCore.jsonLine(["event": "exit", "code": Int(code), "reason": reason])
        case let .probing(port):
            return RappCore.jsonLine(["event": "probing", "port": Int(port)])
        case let .post(data):
            return RappCore.jsonLine(["event": "post", "data": data])
        case let .screen(owner, name):
            var object: [String: Any] = ["event": "screen"]
            switch owner {
            case .loginWindow: object["owner"] = "loginwindow"
            case let .user(uid):
                object["owner"] = "user"
                object["uid"] = Int(uid)
                if let name { object["name"] = name }
            case .unclear: object["owner"] = "unclear"
            }
            return RappCore.jsonLine(object)
        case let .dropped(reason, count):
            return RappCore.jsonLine(["event": "dropped", "reason": reason, "count": count])
        case let .handedOver(result, error):
            var object: [String: Any] = ["event": "handed_over", "result": Int(result)]
            if let error { object["error"] = error }
            return RappCore.jsonLine(object)
        }
    }
}

public func versionJSON() -> String {
    jsonLine(["version": rappVersion, "protocol": Int(protocolVersion)])
}

public func checkJSON(screenRecording: Bool, accessibility: Bool) -> String {
    jsonLine(["screen_recording": screenRecording, "accessibility": accessibility])
}

/// A command read from a worker's stdin.
public enum WorkerCommand: Equatable {
    case kick, quit, focus
    case peer(port: UInt16, name: String)
    case yield(by: String)
    /// rapp-service's connection from local port `port` is a probe (peek spec): it opens quietly and never takes over.
    case probe(port: UInt16)
}

/// The command on one stdin line; nil if the line is not a JSON object with a known `cmd` and its fields.
public func parseWorkerCommand(_ line: String) -> WorkerCommand? {
    guard let object = try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any],
          let cmd = object["cmd"] as? String else { return nil }
    switch cmd {
    case "kick": return .kick
    case "quit": return .quit
    case "focus": return .focus
    case "peer":
        guard let port = object["port"] as? Int, let port = UInt16(exactly: port),
              let name = object["name"] as? String else { return nil }
        return .peer(port: port, name: name)
    case "yield":
        guard let by = object["by"] as? String else { return nil }
        return .yield(by: by)
    case "probe":
        guard let port = object["port"] as? Int, let port = UInt16(exactly: port) else { return nil }
        return .probe(port: port)
    default: return nil
    }
}

/// A command read from `rapp-host screen`'s stdin.
public enum ScreenCommand: Equatable {
    /// `data` is `CGEvent.data`; it may only be posted while `for` is on the screen.
    case post(for: ScreenOwner, data: Data)
    case handOver
}

/// The command on one stdin line; nil if it is not one (a bad owner or bad base64 included).
public func parseScreenCommand(_ line: String) -> ScreenCommand? {
    guard let object = try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any],
          let cmd = object["cmd"] as? String else { return nil }
    switch cmd {
    case "hand_over": return .handOver
    case "post":
        guard let text = object["data"] as? String, let data = Data(base64Encoded: text) else { return nil }
        if let name = object["for"] as? String, name == "loginwindow" { return .post(for: .loginWindow, data: data) }
        if let uid = object["for"] as? Int, let uid = UInt32(exactly: uid), uid > 0 { return .post(for: .user(uid: uid), data: data) }
        return nil
    default: return nil
    }
}

// MARK: list-apps

public struct SharedApp: Equatable {
    public var app: String
    public var name: String
    public init(app: String, name: String) {
        self.app = app
        self.name = name
    }
}

public struct ListedWindow {
    public var pid: Int32
    public var layer: Int
    public var width: Double
    public var height: Double
    public init(pid: Int32, layer: Int, width: Double, height: Double) {
        self.pid = pid
        self.layer = layer
        self.width = width
        self.height = height
    }
}

/// Regular apps owning at least one on-screen window of layer 0 and at least
/// 50×50 points, each once, sorted by name.
public func shareableApps(windows: [ListedWindow], regularApps: [Int32: SharedApp]) -> [SharedApp] {
    var byID = [String: SharedApp]()
    for w in windows where w.layer == 0 && w.width >= 50 && w.height >= 50 {
        if let app = regularApps[w.pid] { byID[app.app] = app }
    }
    return byID.values.sorted {
        let order = $0.name.localizedStandardCompare($1.name)
        return order == .orderedSame ? $0.app < $1.app : order == .orderedAscending
    }
}

/// With the permissions when given, so B sees what A is missing before opening an app.
/// With `displays`, the list starts with the desktop entry (desktop sessions spec §4.1).
public func appsJSON(_ apps: [SharedApp], screenRecording: Bool? = nil, accessibility: Bool? = nil,
                     displays: [DesktopDisplay] = []) -> String {
    let listed: [[String: Any]] = apps.map { ["app": $0.app, "name": $0.name] }
    var object: [String: Any] = ["apps": (desktopEntry(displays).map { [$0] } ?? []) + listed]
    if let screenRecording, let accessibility {
        object["permissions"] = ["screen_recording": screenRecording, "accessibility": accessibility]
    }
    return jsonLine(object)
}

/// `bundleID<TAB>name`, one app per line.
public func appsText(_ apps: [SharedApp]) -> String {
    apps.map { "\($0.app)\t\($0.name)\n" }.joined()
}

// MARK: open-file

/// The apps that run, install or unpack what they open, in lower case.
private let runners: Set<String> = [
    "com.apple.terminal", "com.googlecode.iterm2", "com.mitchellh.ghostty", "com.apple.installer",
    "com.apple.scripteditor2", "com.apple.diskimagemounter", "com.apple.archiveutility", "net.kovidgoyal.kitty",
    "com.github.wez.wezterm", "dev.warp.warp-stable", "org.alacritty", "co.zeit.hyper", "com.apple.automator",
    "com.apple.jarlauncher",
]

/// Whether `open-file` leaves a file alone whose default app this is. Bundle ids are case-blind.
public func runsWhatItOpens(_ bundleID: String) -> Bool {
    let id = bundleID.lowercased()
    // Python Launcher, and whatever else comes with Python.
    return runners.contains(id) || id.hasPrefix("org.python.")
}

// MARK: Output

/// Where a worker writes. With `json`, stdout carries only JSON event lines and
/// human logs go to stderr; without it logs go to stdout as before.
public final class WorkerOutput {
    public let json: Bool
    private let lock = NSLock()

    public init(json: Bool) { self.json = json }

    public func log(_ text: String) {
        write(text, to: json ? .standardError : .standardOutput)
    }

    public func error(_ text: String) {
        write(text, to: .standardError)
    }

    /// Writes the event line; does nothing without `json`.
    public func emit(_ event: WorkerEvent) {
        if json { write(event.jsonLine, to: .standardOutput) }
    }

    /// Writes a result line (version, check, list-apps) to stdout.
    public func result(_ line: String) {
        write(line, to: .standardOutput)
    }

    /// Ends the process. A failure reason also goes to stderr; with `json` the
    /// last stdout line is the exit event. Later callers block until the exit.
    public func finish(_ code: Int32, _ reason: String) -> Never {
        lock.lock()  // never released: nothing may be written after the exit event
        if code != ExitCode.ok { FileHandle.standardError.write(Data((reason + "\n").utf8)) }
        if json { FileHandle.standardOutput.write(Data((WorkerEvent.exit(code: code, reason: reason).jsonLine + "\n").utf8)) }
        exit(code)
    }

    private func write(_ text: String, to handle: FileHandle) {
        lock.withLock { handle.write(Data((text + "\n").utf8)) }
    }

    /// Reads `rapp-host screen` commands from stdin on a background thread; `onEOF` once stdin closes.
    public func readScreenCommands(onCommand: @escaping (ScreenCommand) -> Void, onEOF: @escaping () -> Void) {
        let thread = Thread { [self] in
            while let line = readLine() {
                if let command = parseScreenCommand(line) {
                    onCommand(command)
                } else if !line.trimmingCharacters(in: .whitespaces).isEmpty {
                    error("ignored stdin line (not logged)")
                }
            }
            onEOF()
        }
        thread.start()
    }

    /// Reads JSON-line commands from stdin on a background thread, calling
    /// `onCommand` with each command (unknown or malformed lines are logged and skipped)
    /// and `onEOF` once stdin closes.
    public func readCommands(onCommand: @escaping (WorkerCommand) -> Void, onEOF: @escaping () -> Void) {
        let thread = Thread { [self] in
            while let line = readLine() {
                if let command = parseWorkerCommand(line) {
                    onCommand(command)
                } else if !line.trimmingCharacters(in: .whitespaces).isEmpty {
                    error("ignored stdin line: \(line)")
                }
            }
            onEOF()
        }
        thread.start()
    }
}

/// Whether a takeover prompt is up. While it is, the closing socket and later host messages must not end the
/// client (the user is still choosing), and a second takeover must not stack another prompt.
public final class TakeoverGate {
    public private(set) var pending = false
    public init() {}
    /// True the first time only: the caller shows the prompt then.
    public func begin() -> Bool {
        if pending { return false }
        pending = true
        return true
    }
}
