import Foundation

/// rApp itself: its own automation never works rApp's windows (SF-261213-08). `rapp app`, `rapp-host app` and input
/// injected into a streamed screen all refuse a target that is rApp. Known by bundle id or by what its bundle holds,
/// never by its name.
public enum RappSelf {
    /// rApp's bundle ids: the one now, and the one before the App Store id.
    /// rApp's bundle ids: the app now, and before the App Store id; and `rapp-client`, the window rApp opens for a
    /// remote app (its signing identifier).
    public static let bundleIds: Set<String> = ["com.rapphub.rapp", "com.rapp.rapp", "com.rapp.client"]
    /// What a person reads when rApp is the target.
    public static let refusal = "rApp 不操作自己"

    /// `id` is rApp's, or one of rApp's own bundles' (an extension, the tests): bundle ids ignore case.
    public static func isRapp(bundleId id: String?) -> Bool {
        guard let id = id?.lowercased(), !id.isEmpty else { return false }
        return bundleIds.contains { id == $0 || id.hasPrefix($0 + ".") }
    }

    /// The app bundle at `path` is rApp: the one rapp-host runs from (`own`), or any bundle carrying
    /// `Contents/MacOS/rapp-host` (a copy renamed, or signed with another id).
    public static func isRapp(bundlePath path: URL?, own: URL?,
                              exists: (String) -> Bool = { FileManager.default.fileExists(atPath: $0) }) -> Bool {
        guard let path else { return false }
        let p = path.standardizedFileURL.resolvingSymlinksInPath()
        if let own, p.path == own.standardizedFileURL.resolvingSymlinksInPath().path { return true }
        return exists(p.appendingPathComponent("Contents/MacOS/rapp-host").path)
    }

    /// The program at `executable` is one of rApp's: `rapp-host` sits next to it (rApp's `Contents/MacOS`).
    public static func isRapp(executable: URL?,
                              exists: (String) -> Bool = { FileManager.default.fileExists(atPath: $0) }) -> Bool {
        guard let executable else { return false }
        return exists(executable.resolvingSymlinksInPath().deletingLastPathComponent().appendingPathComponent("rapp-host").path)
    }

    /// Either of the two above.
    public static func isRapp(bundleId: String?, bundlePath: URL?, own: URL?,
                              exists: (String) -> Bool = { FileManager.default.fileExists(atPath: $0) }) -> Bool {
        isRapp(bundleId: bundleId) || isRapp(bundlePath: bundlePath, own: own, exists: exists)
    }

    /// The app bundle `executable` is in (`<x>.app/Contents/MacOS/<exe>` gives `<x>.app`); nil outside one (a build tree).
    public static func ownBundle(executable: URL) -> URL? {
        let macos = executable.resolvingSymlinksInPath().deletingLastPathComponent()
        let contents = macos.deletingLastPathComponent()
        let app = contents.deletingLastPathComponent()
        guard macos.lastPathComponent == "MacOS", contents.lastPathComponent == "Contents", app.pathExtension == "app"
        else { return nil }
        return app
    }

    /// Why these apps' parameters are not used: one of them is rApp. nil when none is.
    public static func refusal(in profiles: [AppProfile]) -> String? {
        profiles.contains { isRapp(bundleId: $0.bundleId) } ? "\(refusal)：app_actions.json 里不能有 rApp" : nil
    }
}

/// Where `rapp-host app` reads the apps' parameters (SF-261213-08): the copy sealed in rApp's Resources, next to the
/// executable. `--actions` names another file only in a debug build (`swift build`, which defines DEBUG); a release
/// build (`swift build -c release`, what the package ships) refuses it, so no one hands it a file that names rApp.
public func appActionsFile(flag: String?, debugBuild: Bool, executable: URL) -> AppActionsFile {
    if let flag {
        guard debugBuild else {
            return .refused(.failure(error: "usage", detail: "发布版不认 --actions，只用 rApp 里带的操作数据", exit: 2))
        }
        return .file(URL(fileURLWithPath: flag))
    }
    let me = executable.resolvingSymlinksInPath()
    return .file(me.deletingLastPathComponent().appendingPathComponent("../Resources/app_actions.json").standardizedFileURL)
}

/// The file to read, or the reply that refuses the request.
public enum AppActionsFile {
    case file(URL)
    case refused(AppReply)
}

/// Input injected into a streamed screen never lands on rApp's own windows (SF-261213-08): a press or scroll on a
/// window of rApp is dropped (its drags and up with it, as for a covered press); a key down or text while rApp is in
/// front is dropped. A key up always goes, so nothing stays held elsewhere.
public struct SelfInputGuard {
    /// Whether the process `pid` is rApp.
    private let isRapp: (Int32) -> Bool
    /// This process (rapp-host): its own windows (none take input) never count.
    private let ownPid: Int32

    public init(ownPid: Int32, isRapp: @escaping (Int32) -> Bool) {
        self.ownPid = ownPid
        self.isRapp = isRapp
    }

    /// A press or scroll whose top window at the point belongs to `owner` is dropped.
    public func dropsPointer(owner: Int32) -> Bool { owner > 0 && owner != ownPid && isRapp(owner) }

    /// A key down or text while `front` is the frontmost app is dropped; nil (none in front) is not.
    public func dropsKeys(front: Int32?) -> Bool { front.map(dropsPointer(owner:)) ?? false }
}

/// Whether an input event was posted by a program rather than made by a mouse, trackpad or keyboard (SF-261213-08):
/// the window server stamps every posted event with the poster's pid (`kCGEventSourceUnixProcessID`; a 0 written in
/// before `CGEventPost` is overwritten, checked on a Mac 2026-12-14). A device's event carries 0; the window server's
/// own pid counts as a device's too.
public enum InputOrigin {
    public static func isSynthetic(sourcePid: Int64, windowServerPid: Int32?) -> Bool {
        sourcePid != 0 && sourcePid != Int64(windowServerPid ?? 0)
    }
}
