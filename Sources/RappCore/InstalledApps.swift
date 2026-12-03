import Foundation

// `rapp-host list-installed` (plan 2026-12-04-rapp-installed-apps): the apps installed on this Mac that B may
// start by their bundle id, with how much the system saw them used. macOS only; other hosts answer not supported.

public struct InstalledApp: Equatable {
    public var app: String
    public var name: String
    /// Spotlight's use count; nil when the system has none.
    public var uses: Int?
    /// Spotlight's last use, unix seconds; nil when the system has none.
    public var lastUsed: Int64?
    public init(app: String, name: String, uses: Int? = nil, lastUsed: Int64? = nil) {
        self.app = app
        self.name = name
        self.uses = uses
        self.lastUsed = lastUsed
    }
}

/// What the system knows of an app's use.
public struct AppUsage: Equatable {
    public var uses: Int?
    public var lastUsed: Date?
    public init(uses: Int?, lastUsed: Date?) {
        self.uses = uses
        self.lastUsed = lastUsed
    }
}

/// Where apps are installed: `/Applications`, `/System/Applications` and `~/Applications` (each with one level of
/// folders, so `Utilities` too).
public func applicationFolders(home: URL) -> [URL] {
    [URL(fileURLWithPath: "/Applications"), URL(fileURLWithPath: "/System/Applications"),
     home.appendingPathComponent("Applications")]
}

/// The `.app` bundles directly in each folder of `dirs` and in the plain folders right under it.
func appBundles(in dirs: [URL]) -> [URL] {
    let fm = FileManager.default
    func entries(_ dir: URL) -> [URL] {
        let list = (try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: [.isDirectoryKey],
                                                 options: [.skipsHiddenFiles])) ?? []
        return list.sorted { $0.lastPathComponent < $1.lastPathComponent }
    }
    func isDirectory(_ url: URL) -> Bool { (try? url.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory == true }
    var out = [URL]()
    for dir in dirs {
        for entry in entries(dir) where isDirectory(entry) {
            if entry.pathExtension == "app" {
                out.append(entry)
            } else {
                out += entries(entry).filter { $0.pathExtension == "app" && isDirectory($0) }
            }
        }
    }
    return out
}

/// An Info.plist flag set the ways bundles set it: a boolean, `1`, `YES` or `true`.
private func flag(_ v: Any?) -> Bool {
    if let b = v as? Bool { return b }
    if let s = v as? String { return ["1", "yes", "true"].contains(s.lowercased()) }
    return false
}

/// The name in the bundle: its display name, else its name, else the folder's name without `.app`.
public func bundleName(_ url: URL, _ info: [String: Any]) -> String {
    for key in ["CFBundleDisplayName", "CFBundleName"] {
        if let name = info[key] as? String, !name.isEmpty { return name }
    }
    return url.deletingPathExtension().lastPathComponent
}

/// A Finder name keeps `.app` when the bundle's name has a dot of its own (`note.md.app`); B never shows it.
func withoutAppSuffix(_ name: String) -> String {
    name.hasSuffix(".app") ? String(name.dropLast(4)) : name
}

/// The apps in `dirs` (see `appBundles`) B may start: a bundle id, not background-only or an agent (no Dock icon),
/// not one of `excluding` (rApp itself); the first copy of an id wins. Most recently used first, then the most used,
/// then by name. `displayName` names an app (nil: `bundleName`); `usage` reads the system's record of it.
public func installedApps(in dirs: [URL], excluding: Set<String>,
                          displayName: ((URL) -> String?)? = nil,
                          usage: (URL) -> AppUsage? = { _ in nil }) -> [InstalledApp] {
    var seen = Set<String>()
    var apps = [InstalledApp]()
    for url in appBundles(in: dirs) {
        let plist = url.appendingPathComponent("Contents/Info.plist")
        guard let data = try? Data(contentsOf: plist),
              let info = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any],
              let id = info["CFBundleIdentifier"] as? String, !id.isEmpty,
              !flag(info["LSBackgroundOnly"]), !flag(info["LSUIElement"]),
              !excluding.contains(id), seen.insert(id).inserted else { continue }
        let name = displayName?(url).map(withoutAppSuffix).flatMap { $0.isEmpty ? nil : $0 } ?? bundleName(url, info)
        let used = usage(url)
        apps.append(InstalledApp(app: id, name: name, uses: used?.uses,
                                 lastUsed: used?.lastUsed.map { Int64($0.timeIntervalSince1970) }))
    }
    return apps.sorted {
        if $0.lastUsed != $1.lastUsed { return ($0.lastUsed ?? Int64.min) > ($1.lastUsed ?? Int64.min) }
        if $0.uses != $1.uses { return ($0.uses ?? -1) > ($1.uses ?? -1) }
        let order = $0.name.localizedStandardCompare($1.name)
        return order == .orderedSame ? $0.app < $1.app : order == .orderedAscending
    }
}

/// `{"apps":[{"app","name","uses"?,"last"?}]}`: usage only where the system has it.
public func installedJSON(_ apps: [InstalledApp]) -> String {
    let listed: [[String: Any]] = apps.map { a in
        var o: [String: Any] = ["app": a.app, "name": a.name]
        if let uses = a.uses { o["uses"] = uses }
        if let last = a.lastUsed { o["last"] = last }
        return o
    }
    return jsonLine(["apps": listed])
}
