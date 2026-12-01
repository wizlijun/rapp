// One-off login-window probe. Build: swiftc -O -o probe probe.swift
// Usage: probe loop <secs> [--out <dir>]
import Foundation
import CoreGraphics
import ImageIO
import UniformTypeIdentifiers
import ScreenCaptureKit
import SystemConfiguration

func savePNG(_ img: CGImage, to url: URL) {
    guard let d = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else { return }
    CGImageDestinationAddImage(d, img, nil)
    CGImageDestinationFinalize(d)
}

func probeSCK(png: URL) async -> [String: Any] {
    let t0 = Date()
    do {
        let content = try await SCShareableContent.current
        guard let disp = content.displays.first else {
            return ["ok": false, "error": "no displays in SCShareableContent"]
        }
        let cfg = SCStreamConfiguration()
        cfg.width = disp.width
        cfg.height = disp.height
        let filter = SCContentFilter(display: disp, excludingWindows: [])
        let img = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: cfg)
        savePNG(img, to: png)
        return ["ok": true, "w": img.width, "h": img.height,
                "ms": Int(Date().timeIntervalSince(t0) * 1000)]
    } catch {
        return ["ok": false, "ms": Int(Date().timeIntervalSince(t0) * 1000), "error": "\(error)"]
    }
}

func probeCGImage(png: URL) -> [String: Any] {
    // CGDisplayCreateImage is obsoleted in newer SDKs; resolve dynamically.
    typealias Fn = @convention(c) (UInt32) -> Unmanaged<CGImage>?
    guard let h = dlopen(nil, RTLD_NOW), let s = dlsym(h, "CGDisplayCreateImage") else {
        return ["ok": false, "error": "CGDisplayCreateImage symbol not found"]
    }
    let fn = unsafeBitCast(s, to: Fn.self)
    guard let img = fn(CGMainDisplayID())?.takeRetainedValue() else {
        return ["ok": false, "error": "CGDisplayCreateImage returned NULL"]
    }
    savePNG(img, to: png)
    return ["ok": true, "w": img.width, "h": img.height]
}

func probeDisplayStream() -> [String: Any] {
    // CGDisplayStream is obsoleted in the newest SDK; resolve by symbol.
    typealias Handler = @convention(block) (Int32, UInt64, OpaquePointer?, OpaquePointer?) -> Void
    typealias Create = @convention(c) (UInt32, Int, Int, Int32, CFDictionary?, DispatchQueue, Handler?) -> OpaquePointer?
    typealias StartStop = @convention(c) (OpaquePointer?) -> Int32
    guard let h = dlopen(nil, RTLD_NOW),
          let c = dlsym(h, "CGDisplayStreamCreateWithDispatchQueue"),
          let st = dlsym(h, "CGDisplayStreamStart"),
          let sp = dlsym(h, "CGDisplayStreamStop") else {
        return ["ok": false, "error": "CGDisplayStream symbols not found"]
    }
    let create = unsafeBitCast(c, to: Create.self)
    let start = unsafeBitCast(st, to: StartStop.self)
    let stop = unsafeBitCast(sp, to: StartStop.self)
    let id = CGMainDisplayID()
    let w = CGDisplayPixelsWide(id), h2 = CGDisplayPixelsHigh(id)
    var frames = 0
    let q = DispatchQueue(label: "probe.ds")
    let handler: Handler = { status, _, _, _ in if status == 0 { frames += 1 } }
    guard let ds = create(id, max(w, 1), max(h2, 1), 1111970369 /* BGRA */, nil, q, handler) else {
        return ["ok": false, "error": "CGDisplayStream create returned nil"]
    }
    let r = start(ds)
    if r != 0 { return ["ok": false, "error": "start failed: \(r)"] }
    Thread.sleep(forTimeInterval: 2.0)
    _ = stop(ds)
    let n = q.sync { frames }
    return ["ok": n > 0, "fps": Double(n) / 2.0, "error": n > 0 ? "" : "no frames in 2s (static screen or no access)"]
}

func probeInput() -> [String: Any] {
    guard let before = CGEvent(source: nil)?.location else {
        return ["posted": false, "error": "cannot read mouse location"]
    }
    let target = CGPoint(x: before.x + 40, y: before.y)
    guard let ev = CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: target, mouseButton: .left) else {
        return ["posted": false, "error": "cannot create CGEvent"]
    }
    ev.post(tap: .cghidEventTap)
    Thread.sleep(forTimeInterval: 0.3)
    let after = CGEvent(source: nil)?.location ?? before
    // restore
    if let back = CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: before, mouseButton: .left) {
        back.post(tap: .cghidEventTap)
    }
    let moved = abs(after.x - target.x) < 2 && abs(after.y - target.y) < 2
    return ["posted": true, "moved": moved, "from": [before.x, before.y], "moved_to": [after.x, after.y],
            "error": moved ? "" : "mouse did not move"]
}

func sessionInfo() -> [String: Any] {
    guard let d = CGSessionCopyCurrentDictionary() as? [String: Any] else { return ["_nil": true] }
    var out: [String: Any] = [:]
    for (k, v) in d {
        if v is NSNumber || v is String { out[k] = v } else { out[k] = "\(v)" }
    }
    return out
}

func consoleUser() -> String {
    var uid: uid_t = 0, gid: gid_t = 0
    if let n = SCDynamicStoreCopyConsoleUser(nil, &uid, &gid) as String? { return n }
    return ""
}

func argValue(_ flag: String) -> String? {
    let a = CommandLine.arguments
    if let i = a.firstIndex(of: flag), i + 1 < a.count { return a[i + 1] }
    return nil
}

func runLoop(secs: Int, outDir: String) async {
    try? FileManager.default.createDirectory(atPath: outDir, withIntermediateDirectories: true)
    let fmt = DateFormatter(); fmt.dateFormat = "yyyyMMdd-HHmmss"
    let end = Date().addingTimeInterval(Double(secs))
    var round = 0
    repeat {
        round += 1
        let stem = "\(fmt.string(from: Date()))-\(round)"
        let base = URL(fileURLWithPath: outDir)
        let sck = await probeSCK(png: base.appendingPathComponent("\(stem)-sck.png"))
        let cg = probeCGImage(png: base.appendingPathComponent("\(stem)-cg.png"))
        let ds = probeDisplayStream()
        let inp = probeInput()
        let obj: [String: Any] = ["uid": Int(getuid()), "console_user": consoleUser(), "session": sessionInfo(),
                                  "sck": sck, "cg_image": cg, "display_stream": ds, "input": inp]
        if let data = try? JSONSerialization.data(withJSONObject: obj, options: [.prettyPrinted, .sortedKeys]) {
            try? data.write(to: base.appendingPathComponent("\(stem).json"))
        }
        if Date() >= end { break }
        try? await Task.sleep(nanoseconds: 5_000_000_000)
    } while Date() < end
}


let args = CommandLine.arguments
if args.count >= 3, args[1] == "loop", let secs = Int(args[2]) {
    let out = argValue("--out") ?? (getuid() == 0
        ? "/Library/Logs/rapp-probe"
        : NSHomeDirectory() + "/Library/Logs/rapp-probe")
    Task { await runLoop(secs: secs, outDir: out); exit(0) }
    RunLoop.main.run()
} else {
    FileHandle.standardError.write("usage: probe loop <secs> [--out <dir>]\n".data(using: .utf8)!)
    exit(2)
}
