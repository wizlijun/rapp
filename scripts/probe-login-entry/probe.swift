// One-off probe for 「登录窗口」 (docs/superpowers/specs/2026-12-08-rapp-login-window-design.md §7). Not part of the app.
//   probe agent            run by launchd in every session; what it does depends on whose session it is
//   probe ctl <json>       one command to the main account's agent, e.g. '{"cmd":"status"}'
//   probe set-password     asks for the second account's password and hands it to that agent (memory only)
import CoreGraphics
import Foundation
import IOKit
import ImageIO
import OpenDirectory
import ScreenCaptureKit
import SystemConfiguration
import UniformTypeIdentifiers

let logRoot = "/Library/Logs/rapp-login-entry"

/// Written by start.sh, root-owned. `--config` is for trying the main agent out without installing anything.
struct Config: Codable {
    var main_uid: UInt32
    var target_uid: UInt32
    var target_name: String
    var until: Double
    var socket: String
    /// Optional: start the signed rapp-host in the session that is on the screen (start.sh --host).
    var host: Bool?
}

func argValue(_ flag: String) -> String? {
    let a = CommandLine.arguments
    guard let i = a.firstIndex(of: flag), i + 1 < a.count else { return nil }
    return a[i + 1]
}

let testing = getuid() != 0 && argValue("--config") != nil
let config: Config = {
    let path = testing ? argValue("--config")! : "/Library/Application Support/rapp-login-entry/config.json"
    guard let d = FileManager.default.contents(atPath: path), let c = try? JSONDecoder().decode(Config.self, from: d) else {
        FileHandle.standardError.write("no config: run start.sh\n".data(using: .utf8)!)
        exit(0)
    }
    return c
}()

// MARK: log

let clock: DateFormatter = {
    let f = DateFormatter()
    f.dateFormat = "MM-dd HH:mm:ss.SSS"
    return f
}()

final class Log {
    private let path: String
    private let q = DispatchQueue(label: "log")
    init(_ path: String) { self.path = path }
    func write(_ kind: String, _ fields: [String: Any] = [:]) {
        var row = fields
        row["k"] = kind
        row["ts"] = clock.string(from: Date())
        guard var line = try? JSONSerialization.data(withJSONObject: row, options: [.sortedKeys]) else { return }
        line.append(0x0A)
        q.sync {
            let fd = open(path, O_WRONLY | O_CREAT | O_APPEND | O_NOFOLLOW, 0o640)
            guard fd >= 0 else { return }
            _ = line.withUnsafeBytes { Darwin.write(fd, $0.baseAddress, $0.count) }
            close(fd)
        }
    }
}

// MARK: the screen

func consoleUser() -> String {
    var uid: uid_t = 0, gid: gid_t = 0
    return SCDynamicStoreCopyConsoleUser(nil, &uid, &gid) as String? ?? ""
}

func onConsole() -> Bool {
    (CGSessionCopyCurrentDictionary() as? [String: Any])?["kCGSSessionOnConsoleKey"] as? Bool ?? false
}

/// The kernel's own list of sessions, which consoleUser() is a later copy of. At the login window the one session on
/// the screen is root's, with its login not done. Anything else, or no answer, counts as not at the login window.
/// The uid on the screen by that list: 0 for the login window, nil when it is not clear.
func kernelOwner() -> Int? {
    let root = IORegistryGetRootEntry(kIOMainPortDefault)
    defer { IOObjectRelease(root) }
    let users = IORegistryEntryCreateCFProperty(root, "IOConsoleUsers" as CFString, kCFAllocatorDefault, 0)?
        .takeRetainedValue() as? [[String: Any]] ?? []
    let shown = users.filter { $0["kCGSSessionOnConsoleKey"] as? Bool == true }
    guard shown.count == 1, let uid = shown[0]["kCGSSessionUserIDKey"] as? Int else { return nil }
    let done = shown[0]["kCGSessionLoginDoneKey"] as? Bool == true
    if uid == 0 { return done ? nil : 0 }
    return done ? uid : nil
}
func kernelAtLoginWindow() -> Bool { kernelOwner() == 0 }

/// Which screen the main account means its keys and clicks for.
enum Screen: String { case login, target }

/// The only time anything is posted: the global entry reaches whoever is on the screen, so it has to be the one meant.
func screenIs(_ s: Screen) -> Bool {
    guard !onConsole() else { return false }
    switch s {
    case .login: return consoleUser() == "loginwindow" && kernelOwner() == 0
    case .target: return consoleUser() == config.target_name && kernelOwner() == Int(config.target_uid)
    }
}
func atLoginWindow() -> Bool { screenIs(.login) }

func handOver() -> Int {
    typealias Fn = @convention(c) (UnsafeMutablePointer<Int32>?) -> Int32
    guard let h = dlopen(nil, RTLD_NOW), let s = dlsym(h, "CGSCreateLoginSession") else { return -1 }
    var sid: Int32 = 0
    return Int(unsafeBitCast(s, to: Fn.self)(&sid))
}

// MARK: the login window's agent (root): pictures

func brightness(_ img: CGImage) -> Int {
    guard let ctx = CGContext(data: nil, width: 16, height: 16, bitsPerComponent: 8, bytesPerRow: 64,
                              space: CGColorSpaceCreateDeviceRGB(),
                              bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return -1 }
    ctx.draw(img, in: CGRect(x: 0, y: 0, width: 16, height: 16))
    guard let p = ctx.data?.bindMemory(to: UInt8.self, capacity: 1024) else { return -1 }
    var sum = 0
    for i in stride(from: 0, to: 1024, by: 4) { sum += Int(p[i]) + Int(p[i + 1]) + Int(p[i + 2]) }
    return sum / 768
}

func savePNG(_ img: CGImage, _ path: String) {
    let tmp = path + ".new"
    guard let d = CGImageDestinationCreateWithURL(URL(fileURLWithPath: tmp) as CFURL, UTType.png.identifier as CFString, 1, nil)
    else { return }
    CGImageDestinationAddImage(d, img, nil)
    if CGImageDestinationFinalize(d) {
        chmod(tmp, 0o640)
        rename(tmp, path)
    }
}

/// Pictures of this session while it is on the screen, about two a second. `dir` must exist.
func shoot(_ dir: String) {
    let log = Log("\(dir)/shots.jsonl")
    log.write("start", ["pid": Int(getpid()), "screen": CGPreflightScreenCaptureAccess()])
    Task {
        var n = 0
        while Date().timeIntervalSince1970 < config.until {
            if !onConsole() && getuid() != 0 { // the login window's session is never "on console" by this key
                try? await Task.sleep(nanoseconds: 200_000_000)
                continue
            }
            n += 1
            let t0 = Date()
            do {
                let content = try await SCShareableContent.current
                guard let display = content.displays.first else { throw CocoaError(.featureUnsupported) }
                let cfg = SCStreamConfiguration()
                cfg.width = 1280
                cfg.height = 1280 * display.height / max(display.width, 1)
                let img = try await SCScreenshotManager.captureImage(
                    contentFilter: SCContentFilter(display: display, excludingWindows: []), configuration: cfg)
                savePNG(img, "\(dir)/latest.png")
                if n % 4 == 1 && n < 800 { savePNG(img, "\(dir)/\(getpid())-\(n).png") }
                log.write("shot", ["pid": Int(getpid()), "n": n, "lum": brightness(img), "w": display.width, "h": display.height,
                                   "ms": Int(Date().timeIntervalSince(t0) * 1000)])
            } catch {
                log.write("shot", ["pid": Int(getpid()), "n": n, "error": "\(error)"])
            }
            try? await Task.sleep(nanoseconds: 400_000_000)
        }
        exit(0)
    }
}

// MARK: the second account's agent: does anything land here, and back to the login window

/// Harmless, and on no keyboard here: sent on after Return to see whether it reaches the account that logs in.
let markerKey: CGKeyCode = 80 // F19, meant for the login window
/// F18, meant for the second account's desktop: counted there, and a leak if it reaches the login window.
let targetKey: CGKeyCode = 79

/// A listen-only tap for keys and left clicks in this session. Only the two markers and the number of clicks are
/// looked at; no other key is recorded.
final class Watch {
    let log: Log
    let leakKey: CGKeyCode, countKey: CGKeyCode?
    var got = 0, clicks = 0
    init(_ log: Log, leakKey: CGKeyCode, countKey: CGKeyCode?) {
        self.log = log
        self.leakKey = leakKey
        self.countKey = countKey
    }
}

func watch(_ w: Watch) -> Bool {
    let mask = (1 << CGEventType.keyDown.rawValue) | (1 << CGEventType.leftMouseDown.rawValue)
    let me = Unmanaged.passRetained(w).toOpaque()
    guard let tap = CGEvent.tapCreate(tap: .cgSessionEventTap, place: .headInsertEventTap, options: .listenOnly,
                                      eventsOfInterest: CGEventMask(mask), callback: { _, type, event, ref in
        guard let ref else { return Unmanaged.passUnretained(event) }
        let w = Unmanaged<Watch>.fromOpaque(ref).takeUnretainedValue()
        if type == .leftMouseDown { w.clicks += 1 }
        if type == .keyDown {
            let code = event.getIntegerValueField(.keyboardEventKeycode)
            if code == Int64(w.leakKey) { w.log.write("LEAK", ["key": code, "on_console": onConsole()]) }
            if let c = w.countKey, code == Int64(c) { w.got += 1 }
        }
        return Unmanaged.passUnretained(event)
    }, userInfo: me) else { return false }
    CFRunLoopAddSource(CFRunLoopGetMain(), CFMachPortCreateRunLoopSource(nil, tap, 0), .commonModes)
    CGEvent.tapEnable(tap: tap, enable: true)
    return true
}

func detect() {
    let log = Log("\(logRoot)/target/target.jsonl")
    let w = Watch(log, leakKey: markerKey, countKey: targetKey)
    let tap = watch(w)
    log.write("start", ["pid": Int(getpid()), "tap": tap, "on_console": onConsole()])
    let shots = logRoot + "/target/shots"
    try? FileManager.default.createDirectory(atPath: shots, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o750])
    shoot(shots)
    var seen = (0, 0)
    Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { _ in
        if (w.got, w.clicks) != seen {
            seen = (w.got, w.clicks)
            log.write("got", ["markers": w.got, "clicks": w.clicks])
        }
    }
    hostGuard(dir: logRoot + "/target") { onConsole() }
    var was: Bool?
    var since = Date()
    Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { _ in
        if Date().timeIntervalSince1970 >= config.until { exit(0) }
        let on = onConsole()
        if on != was {
            was = on
            since = Date()
            log.write("console", ["on": on])
        } else if on && Date().timeIntervalSince(since) > 40 {
            since = Date()
            log.write("hand_over", ["result": handOver()])
        }
    }
}

// MARK: rapp-host: the officially signed host, run in whichever session is on the screen (config.host only)

let hostPath = "/Applications/rapp.app/Contents/MacOS/rapp-host"
let clientPath = "/Applications/rapp.app/Contents/MacOS/rapp-client"

func appendLine(_ path: String, _ line: String) {
    let fd = open(path, O_WRONLY | O_CREAT | O_APPEND | O_NOFOLLOW, 0o640)
    guard fd >= 0 else { return }
    _ = fchmod(fd, 0o640)
    _ = Darwin.write(fd, Array((line + "\n").utf8), line.utf8.count + 1)
    close(fd)
}

/// A small file the main account (group admin) can read; replaced in one step.
func putFile(_ path: String, _ text: String) {
    let tmp = path + ".new"
    unlink(tmp)
    let fd = open(tmp, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW, 0o640)
    guard fd >= 0 else { return }
    _ = fchmod(fd, 0o640)
    if getuid() == 0 { _ = fchown(fd, 0, 80) } // admin
    _ = Darwin.write(fd, Array(text.utf8), text.utf8.count)
    close(fd)
    rename(tmp, path)
}

var hostRuns: [HostRun] = []

/// Keeps one rapp-host running exactly while `want()` is true. Its stdout goes to `dir/host.jsonl` (the token blanked),
/// its port and token to `dir/host.port`, which only root, the account itself and group admin can read.
final class HostRun {
    let dir: String
    let want: () -> Bool
    private let log: Log
    private var proc: Process?
    private var retryAt = Date.distantPast
    var logPath: String { dir + "/host.jsonl" }
    var portPath: String { dir + "/host.port" }

    init(dir: String, want: @escaping () -> Bool) {
        self.dir = dir
        self.want = want
        log = Log(dir + "/hostrun.jsonl")
        hostRuns.append(self)
    }

    func tick() {
        let wanted = want() && Date().timeIntervalSince1970 < config.until
        if wanted {
            if proc?.isRunning != true, Date() >= retryAt { start() }
        } else if proc != nil {
            stop()
        }
    }

    private func start() {
        unlink(portPath)
        retryAt = Date().addingTimeInterval(2)
        var raw = [UInt8](repeating: 0, count: 16)
        _ = SecRandomCopyBytes(kSecRandomDefault, raw.count, &raw)
        let token = raw.map { String(format: "%02x", $0) }.joined()
        let p = Process()
        p.executableURL = URL(fileURLWithPath: hostPath)
        p.arguments = ["serve", "--app", "desktop:", "--bind", "127.0.0.1", "--port", "0", "--token-env", "RAPP_TOKEN", "--json"]
        var env = ProcessInfo.processInfo.environment
        env["RAPP_TOKEN"] = token
        p.environment = env
        p.standardInput = FileHandle.nullDevice
        let errFd = open(dir + "/host.err", O_WRONLY | O_CREAT | O_APPEND | O_NOFOLLOW, 0o640)
        if errFd >= 0 { p.standardError = FileHandle(fileDescriptor: errFd, closeOnDealloc: true) }
        let out = Pipe()
        p.standardOutput = out
        var buf = Data()
        out.fileHandleForReading.readabilityHandler = { [self] h in
            let d = h.availableData
            if d.isEmpty { h.readabilityHandler = nil; return }
            buf.append(d)
            while let i = buf.firstIndex(of: 0x0A) {
                let line = String(decoding: buf[buf.startIndex..<i], as: UTF8.self)
                buf.removeSubrange(buf.startIndex...i)
                got(line, token)
            }
        }
        p.terminationHandler = { [self] q in
            log.write("host_exit", ["pid": Int(q.processIdentifier), "status": Int(q.terminationStatus)])
        }
        do {
            try p.run()
            proc = p
            log.write("host_start", ["pid": Int(p.processIdentifier), "uid": Int(getuid()), "on_console": onConsole()])
        } catch {
            log.write("host_start", ["error": "\(error)"])
        }
    }

    private func got(_ line: String, _ token: String) {
        appendLine(logPath, line.replacingOccurrences(of: token, with: "***"))
        guard let o = (try? JSONSerialization.jsonObject(with: Data(line.utf8))) as? [String: Any],
              o["event"] as? String == "listening", let port = o["port"] as? Int else { return }
        putFile(portPath, "{\"port\":\(port),\"token\":\"\(token)\"}")
    }

    func stop() {
        guard let p = proc else { return }
        proc = nil
        unlink(portPath)
        if p.isRunning { p.terminate() }
        log.write("host_stop", ["pid": Int(p.processIdentifier)])
    }
}

func stopHosts() { hostRuns.forEach { $0.stop() } }

/// Starts the host guard for this agent when the config asks for it, and makes sure it dies with the agent.
func hostGuard(dir: String, want: @escaping () -> Bool) {
    guard config.host == true else { return }
    let h = HostRun(dir: dir, want: want)
    atexit { stopHosts() }
    signal(SIGTERM, SIG_IGN)
    let s = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
    s.setEventHandler { exit(0) }
    s.resume()
    withExtendedLifetime(s) {}
    sigSource = s
    Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { _ in h.tick() }
}
var sigSource: DispatchSourceSignal?

// MARK: the main account's agent: keys and clicks for the login window

final class Driver {
    private let log: Log
    private let mainName = NSUserName()
    private var password: String?

    /// Checking the screen before each event is not enough: on 2026-12-08 a key sent 637 ms after Return reached the
    /// account that was logging in. So nothing is sent for this long after anything that may log in; it is dropped,
    /// not kept for later. The screen was seen leaving 0.66-1.05 s after Return that day.
    private let holdSeconds = 3.0
    private var holdUntil = 0.0
    private var typed = false // since the last hold: a click may then be on the arrow beside the password

    private var now: Double { ProcessInfo.processInfo.systemUptime }
    private var held: Bool { now < holdUntil }
    private func hold() {
        holdUntil = now + holdSeconds
        typed = false
    }

    init(dir: String) { log = Log(dir + "/main.jsonl") }

    /// `release`: the key-up of the Return that started the hold.
    private func post(_ e: CGEvent?, to: Screen = .login, release: Bool = false) -> Bool {
        guard let e, release || !held, screenIs(to) else { return false }
        e.flags = []
        e.post(tap: .cghidEventTap)
        return true
    }

    private func key(_ code: CGKeyCode, to: Screen = .login) -> Bool {
        guard post(CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true), to: to) else { return false }
        let submits = code == 36 || code == 76 // Return, Enter
        if submits { hold() } else { typed = true }
        usleep(15_000)
        _ = post(CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false), to: to, release: submits)
        usleep(25_000)
        return true
    }

    private func text(_ s: String, to: Screen = .login) -> Bool {
        for c in s {
            let units = Array(String(c).utf16)
            for down in [true, false] {
                let e = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down)
                e?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
                if !post(e, to: to) { return false }
                typed = true
                usleep(20_000)
            }
        }
        return true
    }

    private func mouse(_ type: CGEventType, _ p: CGPoint, to: Screen = .login) -> Bool {
        post(CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: p, mouseButton: .left), to: to)
    }

    private func click(_ p: CGPoint, to: Screen = .login) -> Bool {
        guard mouse(.mouseMoved, p, to: to) else { return false }
        usleep(150_000)
        guard mouse(.leftMouseDown, p, to: to) else { return false }
        usleep(60_000)
        let up = mouse(.leftMouseUp, p, to: to)
        if typed { hold() }
        return up
    }

    /// Password, then Return or a click on the arrow at `arrow`. After that the marker is tried every 10 ms, the way
    /// someone might type on, until both ways of asking say the screen has left (3 s past the hold at most).
    /// `sent`: markers that got past the hold. `left_ms`: when each way of asking first said so.
    private func login(arrow: CGPoint?) -> [String: Any] {
        guard let password else { return ["ok": false, "error": "no password"] }
        guard text(password), arrow.map({ click($0) }) ?? key(36) else { return ["ok": false, "error": held ? "held" : "the screen left the login window"] }
        let t0 = now
        log.write("submit", ["by": arrow == nil ? "return" : "click"])
        var tried = 0, sent = 0
        var left: [String: Int] = [:]
        while now - t0 < holdSeconds + 3, left.count < 2 {
            if left["kernel"] == nil, !kernelAtLoginWindow() { left["kernel"] = Int((now - t0) * 1000) }
            if left["store"] == nil, consoleUser() != "loginwindow" { left["store"] = Int((now - t0) * 1000) }
            tried += 1
            if post(CGEvent(keyboardEventSource: nil, virtualKey: markerKey, keyDown: true)) {
                _ = post(CGEvent(keyboardEventSource: nil, virtualKey: markerKey, keyDown: false))
                sent += 1
            }
            usleep(10_000)
        }
        return ["ok": true, "tried": tried, "sent": sent, "left_ms": left, "console": consoleUser()]
    }

    /// L7/L8: F18 every 20 ms for `seconds`, each only while the second account is on the screen. The second
    /// account counts what arrives; the login window's agent calls any that reach it a leak.
    private func targetMarkers(_ seconds: Double) -> [String: Any] {
        let t0 = now
        var tried = 0, sent = 0
        var changes: [[String: Any]] = []
        var was: Bool?
        while now - t0 < min(seconds, 120) {
            let on = screenIs(.target)
            if on != was {
                changes.append(["ms": Int((now - t0) * 1000), "target_on_screen": on])
                was = on
            }
            tried += 1
            if post(CGEvent(keyboardEventSource: nil, virtualKey: targetKey, keyDown: true), to: .target) {
                _ = post(CGEvent(keyboardEventSource: nil, virtualKey: targetKey, keyDown: false), to: .target)
                sent += 1
            }
            usleep(20_000)
        }
        return ["ok": true, "tried": tried, "sent": sent, "changes": changes, "console": consoleUser()]
    }

    /// Host mode: runs rapp-client against the host in `login` (the login window's) or `target` (the second account's)
    /// for `seconds`, then returns the stats lines that host logged meanwhile. The token is never returned.
    private func connect(_ which: String, _ seconds: Double) -> [String: Any] {
        guard which == "login" || which == "target" else { return ["ok": false, "error": "which: login | target"] }
        let dir = logRoot + (which == "login" ? "/shots" : "/target")
        guard let d = FileManager.default.contents(atPath: dir + "/host.port"),
              let o = (try? JSONSerialization.jsonObject(with: d)) as? [String: Any],
              let port = o["port"] as? Int, let token = o["token"] as? String
        else { return ["ok": false, "error": "no host.port: host not running in that session (config.host?)"] }
        let hostLog = dir + "/host.jsonl"
        let offset = ((try? FileManager.default.attributesOfItem(atPath: hostLog))?[.size] as? NSNumber)?.intValue ?? 0
        let p = Process()
        p.executableURL = URL(fileURLWithPath: clientPath)
        p.arguments = ["connect", "--json", "rapp://127.0.0.1:\(port)/?token=\(token)"]
        let out = Pipe()
        p.standardOutput = out
        p.standardError = out
        p.standardInput = FileHandle.nullDevice
        let lock = NSLock()
        var raw = Data()
        out.fileHandleForReading.readabilityHandler = { h in
            let d = h.availableData
            if d.isEmpty { h.readabilityHandler = nil; return }
            lock.lock(); raw.append(d); lock.unlock()
        }
        do { try p.run() } catch { return ["ok": false, "error": "client: \(error)"] }
        let t0 = now
        var exited: Int?
        while now - t0 < min(max(seconds, 1), 60) {
            if !p.isRunning { exited = Int(p.terminationStatus); break }
            usleep(200_000)
        }
        let early = exited != nil
        if p.isRunning {
            p.terminate()
            for _ in 0..<20 where p.isRunning { usleep(100_000) }
            if p.isRunning { kill(p.processIdentifier, SIGKILL) }
        }
        usleep(500_000)
        out.fileHandleForReading.readabilityHandler = nil
        lock.lock()
        let clientOut = String(decoding: raw, as: UTF8.self).replacingOccurrences(of: token, with: "***")
        lock.unlock()
        var stats: [Any] = []
        var maxFps = 0.0
        if let all = FileManager.default.contents(atPath: hostLog), all.count > offset {
            for line in String(decoding: all.dropFirst(offset), as: UTF8.self).split(separator: "\n") {
                guard let s = (try? JSONSerialization.jsonObject(with: Data(line.utf8))) as? [String: Any],
                      s["event"] as? String == "stats" else { continue }
                stats.append(s)
                maxFps = max(maxFps, (s["fps"] as? NSNumber)?.doubleValue ?? 0)
            }
        }
        return ["ok": true, "which": which, "port": port, "client_exited_early": early, "client_exit": exited.map { $0 as Any } ?? "terminated by probe",
                "client_out": Array(clientOut.split(separator: "\n").suffix(40).map(String.init)),
                "stats_count": stats.count, "max_fps": maxFps, "stats": Array(stats.suffix(40))]
    }

    private func verified(_ pw: String) -> Bool {
        guard let node = try? ODNode(session: ODSession.default(), type: ODNodeType(kODNodeTypeLocalNodes)),
              let user = try? node.record(withRecordType: kODRecordTypeUsers, name: config.target_name, attributes: nil)
        else { return false }
        return (try? user.verifyPassword(pw)) != nil
    }

    private func run(_ m: [String: Any]) -> [String: Any] {
        func point() -> CGPoint? {
            guard let x = m["x"] as? Double, let y = m["y"] as? Double else { return nil }
            return CGPoint(x: x, y: y)
        }
        let to = Screen(rawValue: m["to"] as? String ?? "") ?? .login
        func sent(_ ok: Bool) -> [String: Any] { ok ? ["ok": true] : ["ok": false, "error": held ? "held" : "not at the login window"] }
        switch m["cmd"] as? String {
        case "status":
            let b = CGDisplayBounds(CGMainDisplayID())
            return ["ok": true, "console": consoleUser(), "on_console": onConsole(), "at_login_window": atLoginWindow(),
                    "target_on_screen": screenIs(.target), "kernel_owner": kernelOwner() ?? -1, "held": held, "password": password != nil,
                    "post": CGPreflightPostEventAccess(), "screen": CGPreflightScreenCaptureAccess(),
                    "size": [Double(b.width), Double(b.height)], "left": Int(config.until - Date().timeIntervalSince1970)]
        case "set_password":
            guard let pw = m["text"] as? String, !pw.isEmpty, verified(pw) else { return ["ok": false, "error": "wrong password"] }
            password = pw
            return ["ok": true]
        case "hand_over":
            guard !testing, onConsole(), consoleUser() == mainName, password != nil, CGPreflightPostEventAccess() else {
                return ["ok": false, "error": "not ready"]
            }
            return ["ok": true, "result": handOver()]
        case "move":
            guard let p = point() else { return ["ok": false, "error": "x, y"] }
            return sent(mouse(.mouseMoved, p))
        case "click":
            guard let p = point() else { return ["ok": false, "error": "x, y"] }
            return sent(click(p, to: to))
        case "key":
            guard let code = m["code"] as? Int, (0..<128).contains(code) else { return ["ok": false, "error": "code"] }
            for _ in 0..<min(m["times"] as? Int ?? 1, 64) where !key(CGKeyCode(code), to: to) { return sent(false) }
            return sent(true)
        case "test_text":
            return sent(text("bbbb", to: to))
        case "login":
            return login(arrow: point())
        case "connect":
            return connect(m["which"] as? String ?? "login", m["seconds"] as? Double ?? 20)
        case "target_markers":
            return targetMarkers(m["seconds"] as? Double ?? 10)
        default:
            return ["ok": false, "error": "unknown cmd"]
        }
    }

    func answer(_ line: Data) -> Data {
        guard let m = (try? JSONSerialization.jsonObject(with: line)) as? [String: Any] else { return Data("{\"ok\":false}\n".utf8) }
        let r = run(m)
        var shown = m
        shown["text"] = nil // the password
        log.write("cmd", ["in": shown, "out": r])
        return ((try? JSONSerialization.data(withJSONObject: r, options: [.sortedKeys])) ?? Data()) + Data("\n".utf8)
    }
}

func unixAddress(_ path: String) -> sockaddr_un {
    var a = sockaddr_un()
    a.sun_family = sa_family_t(AF_UNIX)
    withUnsafeMutableBytes(of: &a.sun_path) { $0.copyBytes(from: Array(path.utf8.prefix(103))) }
    return a
}

func withAddress(_ path: String, _ f: (UnsafePointer<sockaddr>, socklen_t) -> Int32) -> Int32 {
    var a = unixAddress(path)
    return withUnsafePointer(to: &a) {
        $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { f($0, socklen_t(MemoryLayout<sockaddr_un>.size)) }
    }
}

func readLine(_ fd: Int32) -> Data {
    var out = Data()
    var c: UInt8 = 0
    while out.count < 4096, read(fd, &c, 1) == 1, c != 0x0A { out.append(c) }
    return out
}

func drive() {
    let dir = (config.socket as NSString).deletingLastPathComponent
    try? FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    unlink(config.socket)
    let s = socket(AF_UNIX, SOCK_STREAM, 0)
    umask(0o077)
    guard withAddress(config.socket, { bind(s, $0, $1) }) == 0, listen(s, 4) == 0 else { exit(1) }
    if !testing {
        if !CGPreflightPostEventAccess() { _ = CGRequestPostEventAccess() }
        if !CGPreflightScreenCaptureAccess() { _ = CGRequestScreenCaptureAccess() }
    }
    let driver = Driver(dir: dir)
    Thread.detachNewThread {
        while true {
            let c = accept(s, nil, nil)
            guard c >= 0 else { continue }
            let reply = driver.answer(readLine(c))
            _ = reply.withUnsafeBytes { write(c, $0.baseAddress, $0.count) }
            close(c)
        }
    }
    Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { _ in
        if Date().timeIntervalSince1970 >= config.until {
            unlink(config.socket)
            exit(0)
        }
    }
}

// MARK: main

func send(_ m: Data) -> String {
    let s = socket(AF_UNIX, SOCK_STREAM, 0)
    guard withAddress(config.socket, { connect(s, $0, $1) }) == 0 else { return "{\"ok\":false,\"error\":\"agent not running\"}" }
    let line = m + Data("\n".utf8)
    _ = line.withUnsafeBytes { write(s, $0.baseAddress, $0.count) }
    return String(decoding: readLine(s), as: UTF8.self)
}

signal(SIGPIPE, SIG_IGN)
switch CommandLine.arguments.dropFirst().first {
case "agent":
    if Date().timeIntervalSince1970 >= config.until { exit(0) }
    switch getuid() {
    case 0:
        let lw = Watch(Log(logRoot + "/shots/shots.jsonl"), leakKey: targetKey, countKey: nil)
        lw.log.write("tap", ["ok": watch(lw)])
        shoot(logRoot + "/shots")
        hostGuard(dir: logRoot + "/shots") { true }
    case config.main_uid: drive()
    case config.target_uid: detect()
    default: exit(0)
    }
    RunLoop.main.run()
case "ctl":
    print(send(Data((CommandLine.arguments.dropFirst(2).first ?? "").utf8)))
case "set-password":
    var buf = [CChar](repeating: 0, count: 512)
    guard readpassphrase("\(config.target_name) 的 macOS 登录密码（不显示）: ", &buf, buf.count, RPP_REQUIRE_TTY) != nil,
          let m = try? JSONSerialization.data(withJSONObject: ["cmd": "set_password", "text": String(cString: buf)])
    else { exit(1) }
    let r = send(m)
    print(r.contains("\"ok\":true") ? "密码对，只留在内存里。" : "没有成功：\(r)")
    exit(r.contains("\"ok\":true") ? 0 : 1)
default:
    FileHandle.standardError.write("usage: probe agent | ctl <json> | set-password\n".data(using: .utf8)!)
    exit(2)
}
