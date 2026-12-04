import AppKit
import CoreGraphics
import CoreMedia
import CoreVideo
import RappCore
import ScreenCaptureKit

let windowLookupTimeoutText =
    "timed out asking macOS for windows (check the Screen Recording permission, and look for a permission prompt on A)"

struct HostError: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}

/// What `WindowCapture.find` located: the app, its largest window, and the
/// display (canvas) that holds the window's center.
struct FoundApp {
    let app: NSRunningApplication
    let scApp: SCRunningApplication
    let window: SCWindow
    let display: SCDisplay
}

/// Captures every window of one app on one display with ScreenCaptureKit
/// (multi-window spec §3.1). Only the capture region of the display is
/// streamed; each frame says which region it shows.
final class WindowCapture: NSObject, SCStreamOutput, SCStreamDelegate {
    /// The canvas display in global points (top-left origin).
    let displayFrame: CGRect

    private let onFrame: (CVPixelBuffer, CanvasRect) -> Void
    private let onStopped: (String) -> Void
    private var filter: SCContentFilter
    /// Looks the captured content up again, for `restart()`.
    private let refilter: () async throws -> SCContentFilter
    private let sampleQueue = DispatchQueue(label: "rapp.capture")
    private let lock = NSLock()
    private var stream: SCStream?
    private var configuredRegion: CanvasRect
    /// Frames per second (30, 15, 5 or 1) and capture pixels per point, as the client asked.
    private var configuredFps: Int
    private var configuredDensity: Double
    private var stoppedByUs = false
    /// Serializes every updateConfiguration call; each one applies the
    /// configuration wanted at that moment.
    private let updates = UpdateGate()

    /// Finds the app's largest normal on-screen window. Launches the app if it
    /// is not running; if it runs but shows no window, first brings back what is
    /// there (unhides a hidden app, un-minimizes its frontmost minimized window),
    /// and only when that shows nothing within 2 seconds asks it once to reopen
    /// (closed windows are often only hidden). Gives up after 10 seconds in all,
    /// including any ScreenCaptureKit call that never returns. `quiet` (a probe) leaves A as it is: an app that
    /// is not running or shows no window fails, and nothing is raised; it gives up after 2 seconds.
    static func find(bundleID: String, quiet: Bool = false) async throws -> FoundApp {
        var running = NSRunningApplication.runningApplications(withBundleIdentifier: bundleID).first
        if running == nil {
            if quiet { throw HostError("\(bundleID) is not running") }
            guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleID) else {
                throw HostError("no app with bundle id \(bundleID) is installed")
            }
            running = try await NSWorkspace.shared.openApplication(at: url, configuration: NSWorkspace.OpenConfiguration())
        }
        guard let app = running else { throw HostError("could not start \(bundleID)") }
        if !quiet { app.activate() }

        let deadline = Date().addingTimeInterval(quiet ? 2 : 10)
        var askedToReopen = false
        var restored = false
        // A restored window can take a moment (the Dock animation) to count as on screen;
        // a reopen meanwhile could make a document app open an extra untitled window.
        var reopenAfter = Date()
        repeat {
            let content: SCShareableContent
            do {
                content = try await withTimeout(seconds: max(0.1, deadline.timeIntervalSinceNow)) {
                    try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
                }
            } catch is TimeoutError {
                throw HostError(windowLookupTimeoutText)
            }
            let candidates = content.windows.filter {
                $0.owningApplication?.processID == app.processIdentifier
                    && $0.windowLayer == 0 && $0.frame.width >= 50 && $0.frame.height >= 50
            }
            if let best = candidates.max(by: { $0.frame.width * $0.frame.height < $1.frame.width * $1.frame.height }),
               let scApp = best.owningApplication {
                let center = CGPoint(x: best.frame.midX, y: best.frame.midY)
                guard let display = content.displays.first(where: { $0.frame.contains(center) }) ?? content.displays.first
                else { throw HostError("macOS reports no display") }
                return FoundApp(app: app, scApp: scApp, window: best, display: display)
            }
            if !quiet, !restored {
                restored = true
                if restoreWindows(of: app) {
                    reopenAfter = Date().addingTimeInterval(2)
                    app.activate()
                }
            }
            if !quiet, !askedToReopen, Date() >= reopenAfter, let url = app.bundleURL {
                askedToReopen = true
                // Same as `open -b <bundle-id>`: a running app gets a reopen event.
                let cfg = NSWorkspace.OpenConfiguration()
                cfg.activates = true
                _ = try? await NSWorkspace.shared.openApplication(at: url, configuration: cfg)
            }
            try await Task.sleep(nanoseconds: 300_000_000)
        } while Date() < deadline
        throw HostError("\(bundleID) has no window on screen (open one)")
    }

    /// Brings back a hidden (⌘H) app and its frontmost minimized window, as a Dock click would.
    /// True when something was asked to come back. Never called for a probe.
    @discardableResult
    static func restoreWindows(of app: NSRunningApplication) -> Bool {
        let wasHidden = app.isHidden
        if wasHidden { app.unhide() }
        return WindowResizer.unminimizeFrontmost(pid: app.processIdentifier) || wasHidden
    }

    /// The display a desktop session shows (`desktop:` is the main one), with its number in
    /// `orderedDisplays` (1 = main). A display that was asleep (the session's activity just woke it)
    /// can take a moment to reach ScreenCaptureKit's list, so it is asked again for up to 5 seconds.
    static func findDisplay(_ target: DesktopTarget) async throws -> (SCDisplay, DesktopDisplay, number: Int) {
        let deadline = Date().addingTimeInterval(5)
        while true {
            let content: SCShareableContent
            do {
                content = try await withTimeout(seconds: 10) {
                    try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
                }
            } catch is TimeoutError {
                throw HostError(windowLookupTimeoutText)
            }
            let displays = currentDisplays()
            let id: CGDirectDisplayID
            switch target {
            case .main: id = displays.first(where: \.main)?.id ?? CGMainDisplayID()
            case let .display(wanted): id = wanted
            }
            if let sc = content.displays.first(where: { $0.displayID == id }),
               let index = displays.firstIndex(where: { $0.id == id }) {
                return (sc, displays[index], index + 1)
            }
            guard Date() < deadline else { throw HostError("display \(id) is not connected") }
            try await Task.sleep(nanoseconds: 300_000_000)
        }
    }

    /// A desktop session: the whole display, every window on it.
    init(display: SCDisplay, region: CanvasRect, fps: Int, density: Double,
         onFrame: @escaping (CVPixelBuffer, CanvasRect) -> Void, onStopped: @escaping (String) -> Void) {
        self.displayFrame = display.frame
        self.configuredRegion = region
        self.configuredFps = fps
        self.configuredDensity = density
        self.onFrame = onFrame
        self.onStopped = onStopped
        self.filter = SCContentFilter(display: display, excludingWindows: [])
        let displayID = display.displayID
        self.refilter = {
            let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
            guard let display = content.displays.first(where: { $0.displayID == displayID }) else {
                throw HostError("display \(displayID) is not connected")
            }
            return SCContentFilter(display: display, excludingWindows: [])
        }
        super.init()
    }

    init(found: FoundApp, region: CanvasRect, fps: Int, density: Double,
         onFrame: @escaping (CVPixelBuffer, CanvasRect) -> Void, onStopped: @escaping (String) -> Void) {
        self.displayFrame = found.display.frame
        self.configuredRegion = region
        self.configuredFps = fps
        self.configuredDensity = density
        self.onFrame = onFrame
        self.onStopped = onStopped
        self.filter = SCContentFilter(display: found.display, including: [found.scApp], exceptingWindows: [])
        let displayID = found.display.displayID, pid = found.scApp.processID
        self.refilter = {
            let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
            guard let display = content.displays.first(where: { $0.displayID == displayID }),
                  let app = content.applications.first(where: { $0.processID == pid }) else {
                throw HostError("the app or its display is gone")
            }
            return SCContentFilter(display: display, including: [app], exceptingWindows: [])
        }
        super.init()
    }

    private func makeConfiguration(region: CanvasRect, fps: Int, density: Double) -> SCStreamConfiguration {
        let config = SCStreamConfiguration()
        config.sourceRect = CGRect(x: CGFloat(region.x), y: CGFloat(region.y),
                                   width: CGFloat(region.w), height: CGFloat(region.h))
        // Never ask for more pixels than the display really has.
        let scale = lock.withLock { filter.pointPixelScale }
        let factor = min(CGFloat(density), CGFloat(scale))
        config.width = max(1, Int((CGFloat(region.w) * factor).rounded()))
        config.height = max(1, Int((CGFloat(region.h) * factor).rounded()))
        config.pixelFormat = kCVPixelFormatType_32BGRA
        config.showsCursor = false
        config.minimumFrameInterval = CMTime(value: 1, timescale: CMTimeScale(fps))
        config.queueDepth = 3
        return config
    }

    func start() async throws {
        let stream = try await startStream()
        // Changes asked for while starting are applied now. If stop() ran
        // meanwhile it could not reach this stream, so stop it here.
        guard await updates.open({ [weak self] in await self?.applyConfiguration() }) else {
            lock.withLock { self.stream = nil }
            try? await stream.stopCapture()
            throw HostError("capture was stopped while starting")
        }
    }

    /// A new stream on the current filter and configuration, kept as the active one.
    private func startStream() async throws -> SCStream {
        let (region, fps, density, filter) = lock.withLock { (configuredRegion, configuredFps, configuredDensity, self.filter) }
        let stream = SCStream(filter: filter, configuration: makeConfiguration(region: region, fps: fps, density: density),
                              delegate: self)
        try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: sampleQueue)
        try await stream.startCapture()
        lock.withLock { self.stream = stream }
        return stream
    }

    /// Starts a new stream in place of one that stopped on its own: switching accounts can stop ScreenCaptureKit's
    /// stream ("Failed to find any displays or windows to capture", seen 2026-12-04, multi-account phase 2). The
    /// content is looked up again, as the old display and app objects may be stale. Tries for up to 5 s.
    func restart() async throws {
        let deadline = Date().addingTimeInterval(5)
        var lastError: Error = HostError("capture could not start again")
        while true {
            guard !updates.isClosed else { throw HostError("capture was stopped") }
            do {
                let fresh = try await refilter()
                lock.withLock {
                    filter = fresh
                    stream = nil
                }
                let stream = try await startStream()
                // stop() may have run meanwhile and could not reach this stream.
                if updates.isClosed {
                    lock.withLock { self.stream = nil }
                    try? await stream.stopCapture()
                    throw HostError("capture was stopped")
                }
                await updates.request()
                return
            } catch {
                lastError = error
            }
            guard Date() < deadline else { throw lastError }
            try await Task.sleep(nanoseconds: 500_000_000)
        }
    }

    func stop() {
        updates.close()
        let active: SCStream? = lock.withLock {
            defer { stream = nil }
            stoppedByUs = true
            return stream
        }
        active?.stopCapture { _ in }
    }

    /// Captures `region` (canvas points) from now on. Safe to call before `start()`.
    func setRegion(_ region: CanvasRect) async {
        let changed: Bool = lock.withLock {
            guard region != configuredRegion else { return false }
            configuredRegion = region
            return true
        }
        if changed { await updates.request() }
    }

    /// Switches the frame rate and the capture pixels per point (never more
    /// than the display has). Safe to call before `start()`: it is applied then.
    func setStream(fps: Int, density: Double) async {
        let changed: Bool = lock.withLock {
            guard fps != configuredFps || density != configuredDensity else { return false }
            configuredFps = fps
            configuredDensity = density
            return true
        }
        if changed { await updates.request() }
    }

    /// Run only through `updates`, so never twice at once.
    private func applyConfiguration() async {
        let current: (SCStream, CanvasRect, Int, Double)? = lock.withLock {
            stream.map { ($0, configuredRegion, configuredFps, configuredDensity) }
        }
        guard let (active, region, fps, density) = current else { return }
        try? await active.updateConfiguration(makeConfiguration(region: region, fps: fps, density: density))
    }

    // MARK: SCStreamOutput

    func stream(_ stream: SCStream, didOutputSampleBuffer sampleBuffer: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .screen, sampleBuffer.isValid,
              let attachments = CMSampleBufferGetSampleAttachmentsArray(sampleBuffer, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]],
              let info = attachments.first,
              let rawStatus = info[.status] as? Int,
              SCFrameStatus(rawValue: rawStatus) == .complete,
              let pixelBuffer = sampleBuffer.imageBuffer else { return }
        // The region this frame shows, in global points (Task 1 probe); a
        // frame without it cannot be placed, so it is dropped (spec §3.2).
        guard let raw = info[.screenRect], CFGetTypeID(raw as CFTypeRef) == CFDictionaryGetTypeID(),
              let screen = CGRect(dictionaryRepresentation: raw as! CFDictionary),
              screen.width > 0, screen.height > 0 else { return }
        let region = CanvasRect(x: Float(screen.minX - displayFrame.minX), y: Float(screen.minY - displayFrame.minY),
                                w: Float(screen.width), h: Float(screen.height))
        onFrame(pixelBuffer, region)
    }

    // MARK: SCStreamDelegate

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        let expected = lock.withLock { stoppedByUs }
        if !expected { onStopped(error.localizedDescription) }
    }
}

/// A's online displays (asleep ones included) in global points, in `orderedDisplays` order (main first, then left to right).
func currentDisplays() -> [DesktopDisplay] {
    // Online, not active: an asleep display is not active, and A's display sleeps whenever no
    // session holds it awake, which dropped 桌面 from the app list. Opening it wakes the display.
    var count: UInt32 = 0
    guard CGGetOnlineDisplayList(0, nil, &count) == .success, count > 0 else { return [] }
    var ids = [CGDirectDisplayID](repeating: 0, count: Int(count))
    guard CGGetOnlineDisplayList(count, &ids, &count) == .success else { return [] }
    let names: [CGDirectDisplayID: String] = Dictionary(NSScreen.screens.compactMap { screen in
        (screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)
            .map { ($0.uint32Value, screen.localizedName) }
    }, uniquingKeysWith: { a, _ in a })
    let main = CGMainDisplayID()
    // Mirrored displays show the same picture: only the one leading the mirror set counts.
    let shown = ids.prefix(Int(count)).filter { CGDisplayMirrorsDisplay($0) == kCGNullDirectDisplay }
    return orderedDisplays(shown.map { id in
        DesktopDisplay(id: id, name: names[id] ?? "屏幕", main: id == main, frame: CGDisplayBounds(id))
    })
}

/// While A is locked: the display `bundleID`'s largest window is on, from the window server's list
/// (ScreenCaptureKit cannot be asked then). nil when the app is not running or lists no usable window;
/// the caller then uses the main display.
func lockedAppDisplay(bundleID: String) -> CGRect? {
    guard let pid = NSRunningApplication.runningApplications(withBundleIdentifier: bundleID).first?.processIdentifier,
          let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                                kCGNullWindowID) as? [[String: Any]]
    else { return nil }
    let windows = list.compactMap { info -> CGRect? in
        guard (info[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == pid,
              (info[kCGWindowLayer as String] as? NSNumber)?.intValue == 0,
              let bounds = info[kCGWindowBounds as String] as? NSDictionary
        else { return nil }
        return CGRect(dictionaryRepresentation: bounds as CFDictionary)
    }
    return lockedStartDisplay(windows: windows, displays: currentDisplays().map(\.frame))
}

