import AppKit
import ApplicationServices
import CoreGraphics
import Foundation
import RappCore

let usage = """
    usage: rapp-host --token <secret> [--port \(defaultPort)]
           rapp-host serve --app <bundle-id> (--token <secret> | --token-env <VAR>) [--port \(defaultPort)] [--bind <address>] [--json]
           rapp-host list-apps [--json]
           rapp-host list-installed [--json]
           rapp-host open-file <path> [--json]
           rapp-host check [--prompt] [--json]
           rapp-host lock [--json]
           rapp-host stay-awake [--json]
           rapp-host version [--json]
           rapp-host app [--actions <path>]
    """

let arguments = Array(CommandLine.arguments.dropFirst())
let command: HostCommand
do {
    command = try parseHostArguments(arguments, environment: ProcessInfo.processInfo.environment)
} catch {
    let output = WorkerOutput(json: arguments.contains("--json"))
    output.error(usage)
    output.finish(ExitCode.usage, "\(error)")
}

/// Both permissions belong to the app this command runs in (the terminal, or the service).
func permissions(prompt: Bool) -> (screenRecording: Bool, accessibility: Bool) {
    let screen = CGPreflightScreenCaptureAccess()
    // The grant only takes effect after a restart, so it still counts as missing.
    if !screen && prompt { _ = CGRequestScreenCaptureAccess() }
    let accessibility = AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt": prompt] as CFDictionary)
    return (screen, accessibility)
}

/// `relayInput`: a capture-only host posts nothing itself (`rapp-host screen`, in the owner's account, does), so it
/// needs Screen Recording only; another account on the screen need not grant Accessibility for it.
func missingPermissions(_ p: (screenRecording: Bool, accessibility: Bool), relayInput: Bool = false) -> [String] {
    (p.screenRecording ? [] : ["Screen Recording"]) + (p.accessibility || relayInput ? [] : ["Accessibility"])
}

/// Regular apps with a normal on-screen window. Window bounds, layer and
/// owner need no permission, so this never prompts.
func listApps() -> [SharedApp] {
    let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
        as? [[String: Any]] ?? []
    let windows = list.compactMap { info -> ListedWindow? in
        guard let pid = info[kCGWindowOwnerPID as String] as? Int32,
              let layer = info[kCGWindowLayer as String] as? Int,
              let bounds = info[kCGWindowBounds as String] as? [String: Any],
              let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary) else { return nil }
        return ListedWindow(pid: pid, layer: layer, width: rect.width, height: rect.height)
    }
    var apps = [Int32: SharedApp]()
    for app in NSWorkspace.shared.runningApplications where app.activationPolicy == .regular {
        guard let id = app.bundleIdentifier else { continue }
        apps[app.processIdentifier] = SharedApp(app: id, name: app.localizedName ?? id)
    }
    return shareableApps(windows: windows, regularApps: apps)
}

/// The apps installed here, running or not, with Spotlight's record of their use; rApp itself left out.
func listInstalled() -> [InstalledApp] {
    let home = FileManager.default.homeDirectoryForCurrentUser
    return installedApps(in: applicationFolders(home: home), excluding: ["com.rapphub.rapp", "com.rapp.rapp"],
                         displayName: { FileManager.default.displayName(atPath: $0.path) },
                         usage: { url in
                             guard let item = MDItemCreateWithURL(kCFAllocatorDefault, url as CFURL) else { return nil }
                             let uses = MDItemCopyAttribute(item, "kMDItemUseCount" as CFString) as? Int
                             let last = MDItemCopyAttribute(item, "kMDItemLastUsedDate" as CFString) as? Date
                             return AppUsage(uses: uses, lastUsed: last)
                         })
}

/// Opens the file at `path` with the default app for it: that app, once it has the file, or why not (never the path).
func openFile(_ path: String) -> Result<SharedApp, CodecError> {
    let file = URL(fileURLWithPath: path)
    guard let app = NSWorkspace.shared.urlForApplication(toOpen: file),
          let id = Bundle(url: app)?.bundleIdentifier else { return .failure(CodecError("no app")) }
    if runsWhatItOpens(id) { return .failure(CodecError("runnable")) }
    let done = DispatchSemaphore(value: 0)
    var name: String?
    // The handler runs on a queue of its own, so this thread may wait for it.
    NSWorkspace.shared.open([file], withApplicationAt: app, configuration: NSWorkspace.OpenConfiguration()) { running, _ in
        name = running.map { $0.localizedName ?? id }
        done.signal()
    }
    guard done.wait(timeout: .now() + 20) == .success, let name else { return .failure(CodecError("failed")) }
    return .success(SharedApp(app: id, name: name))
}

switch command {
case let .version(json):
    let output = WorkerOutput(json: json)
    output.result(json ? versionJSON() : "rapp-host \(rappVersion) (protocol \(protocolVersion))")
    output.finish(ExitCode.ok, "done")

case let .listApps(json):
    let output = WorkerOutput(json: json)
    let apps = listApps()
    if json {
        let granted = permissions(prompt: false)
        output.result(appsJSON(apps, screenRecording: granted.screenRecording, accessibility: granted.accessibility,
                               displays: currentDisplays()))
    } else if !apps.isEmpty {
        FileHandle.standardOutput.write(Data(appsText(apps).utf8))
    }
    output.finish(ExitCode.ok, "done")

case let .listInstalled(json):
    let output = WorkerOutput(json: json)
    let apps = listInstalled()
    if json {
        output.result(installedJSON(apps))
    } else if !apps.isEmpty {
        FileHandle.standardOutput.write(Data(appsText(apps.map { SharedApp(app: $0.app, name: $0.name) }).utf8))
    }
    output.finish(ExitCode.ok, "done")

case let .openFile(path, json):
    let output = WorkerOutput(json: json)
    switch openFile(path) {
    case let .success(app):
        output.result(json ? jsonLine(["app": app.app, "name": app.name]) : "\(app.app)\t\(app.name)")
        output.finish(ExitCode.ok, "done")
    case let .failure(why):
        output.result(json ? jsonLine(["error": why.message]) : "open-file: \(why)")
        output.finish(ExitCode.runtime, why.message)
    }

case let .check(json, prompt):
    let output = WorkerOutput(json: json)
    let granted = permissions(prompt: prompt)
    output.result(checkJSON(screenRecording: granted.screenRecording, accessibility: granted.accessibility))
    let missing = missingPermissions(granted)
    if missing.isEmpty { output.finish(ExitCode.ok, "done") }
    output.finish(ExitCode.permission, "missing permission: \(missing.joined(separator: ", "))")

case let .lock(json):
    let output = WorkerOutput(json: json)
    switch ScreenLocker.lock() {
    case .locked:
        output.result(json ? jsonLine(["ok": true]) : "locked")
        output.finish(ExitCode.ok, "done")
    case .already:
        output.result(json ? jsonLine(["ok": true, "already": true]) : "already locked")
        output.finish(ExitCode.ok, "done")
    case let .failed(reason):
        output.result(json ? jsonLine(["ok": false, "error": reason]) : "lock failed: \(reason)")
        output.finish(ExitCode.runtime, reason)
    }

case let .stayAwake(json):
    // Holds the Mac awake until stdin closes or SIGTERM, then lets go and exits 0.
    let output = WorkerOutput(json: json)
    let awake = PowerHold.stayAwake(reason: "rapp: 不锁屏") { output.log($0) }
    if !awake.begin() {
        let reason = "could not keep this Mac awake"
        output.result(json ? jsonLine(["ok": false, "error": reason]) : "stay-awake: \(reason)")
        output.finish(ExitCode.runtime, reason)
    }
    output.result(json ? jsonLine(["ok": true]) : "staying awake")
    let finish = {
        awake.end()
        exit(ExitCode.ok)
    }
    signal(SIGTERM, SIG_IGN)
    let term = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
    term.setEventHandler(handler: finish)
    term.resume()
    Thread.detachNewThread {
        while FileHandle.standardInput.availableData.count > 0 {}
        DispatchQueue.main.async(execute: finish)
    }
    dispatchMain()

case let .screen(json):
    ScreenPoster(output: WorkerOutput(json: json)).run()

case let .app(actions):
    runApp(actions: actions)

case let .serve(options):
    // A relay host's only reader is rapp-service: its exit (a missing permission among them) is always a JSON
    // `exit` line on stdout, which the service passes on as the error.
    let output = WorkerOutput(json: options.json || options.relayInput)
    if options.relayInput { relayEventsTo(output) }
    // rApp never works its own window (SF-261213-08).
    if let id = options.app, RappSelf.isRapp(bundleId: id) { output.finish(ExitCode.usage, RappSelf.refusal) }
    // The legacy form asks for the permissions as before; `serve` never prompts.
    let legacy = options.app == nil
    let missing = missingPermissions(permissions(prompt: legacy), relayInput: options.relayInput)
    if !missing.isEmpty {
        output.finish(legacy ? ExitCode.usage : ExitCode.permission, """
            missing permission: \(missing.joined(separator: ", "))
            Allow rApp (or the terminal running rapp-host) under System Settings > Privacy & Security, then connect again.
            """)
    }

    let application = NSApplication.shared
    application.setActivationPolicy(.accessory)
    // Every AX call in this process gives up after 1 s instead of the
    // default 6: an app whose main thread is busy (TextEdit tearing down its
    // Save panel) must not stall the 10-times-a-second window poll.
    AXUIElementSetMessagingTimeout(AXUIElementCreateSystemWide(), 1)

    let server = Server(options: options, output: output)
    do {
        try server.start()
    } catch {
        output.finish(ExitCode.runtime, "cannot start: \(error.localizedDescription)")
    }
    if options.json {
        output.readCommands(onCommand: { command in
            switch command {
            case .kick: server.kick()
            case .quit: server.stop("quit")
            case let .peer(port, name): server.peer(port: port, name: name)
            case let .yield(by): server.yieldTo(by)
            case let .probe(port): server.probe(port: port)
            case .focus: break  // a rapp-client command; the host has no window of its own
            }
        }, onEOF: { server.stop("stdin closed") })
    }
    application.run()
}
