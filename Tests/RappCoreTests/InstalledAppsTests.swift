import Foundation
import XCTest
@testable import RappCore

/// `list-installed` (plan 2026-12-04-rapp-installed-apps): which bundles count as apps B may start.
final class InstalledAppsTests: XCTestCase {
    private var root: URL!

    override func setUpWithError() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("installed-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: root)
    }

    /// A fake bundle `dir/name.app` with `info` as its Info.plist (nil: no Info.plist at all).
    @discardableResult
    private func bundle(_ dir: String, _ name: String, _ info: [String: Any]?) throws -> URL {
        let app = root.appendingPathComponent(dir).appendingPathComponent("\(name).app")
        let contents = app.appendingPathComponent("Contents")
        try FileManager.default.createDirectory(at: contents, withIntermediateDirectories: true)
        if let info {
            let data = try PropertyListSerialization.data(fromPropertyList: info, format: .xml, options: 0)
            try data.write(to: contents.appendingPathComponent("Info.plist"))
        }
        return app
    }

    private func dir(_ name: String) -> URL { root.appendingPathComponent(name) }

    func testListsAppsWithABundleIDAndSkipsTheRest() throws {
        try bundle("Applications", "Safari", ["CFBundleIdentifier": "com.apple.Safari", "CFBundleName": "Safari"])
        try bundle("Applications", "Notes", ["CFBundleIdentifier": "com.apple.Notes", "CFBundleDisplayName": "备忘录",
                                             "CFBundleName": "Notes"])
        try bundle("Applications", "NoID", ["CFBundleName": "NoID"])
        try bundle("Applications", "Empty", ["CFBundleIdentifier": ""])
        try bundle("Applications", "Broken", nil)
        try bundle("Applications", "Agent", ["CFBundleIdentifier": "com.x.agent", "LSUIElement": true])
        try bundle("Applications", "AgentText", ["CFBundleIdentifier": "com.x.agent2", "LSUIElement": "1"])
        try bundle("Applications", "Daemon", ["CFBundleIdentifier": "com.x.daemon", "LSBackgroundOnly": "YES"])
        try bundle("Applications", "rApp", ["CFBundleIdentifier": "com.rapphub.rapp"])
        try bundle("Applications", "rApp old", ["CFBundleIdentifier": "com.rapp.rapp"])
        try bundle("Applications", "Visible", ["CFBundleIdentifier": "com.x.visible", "LSUIElement": false])
        // Not a bundle: a plain file named like one is passed over.
        try Data().write(to: dir("Applications").appendingPathComponent("Fake.app"))

        let apps = installedApps(in: [dir("Applications")], excluding: ["com.rapphub.rapp", "com.rapp.rapp"])
        XCTAssertEqual(apps.map(\.app).sorted(), ["com.apple.Notes", "com.apple.Safari", "com.x.visible"])
        XCTAssertEqual(apps.first { $0.app == "com.apple.Notes" }?.name, "备忘录")
        XCTAssertEqual(apps.first { $0.app == "com.x.visible" }?.name, "Visible")
    }

    func testLooksOneFolderDeepOnlyAndKeepsTheFirstCopy() throws {
        try bundle("Applications", "Mail", ["CFBundleIdentifier": "com.apple.mail"])
        try bundle("Applications/Utilities", "Terminal", ["CFBundleIdentifier": "com.apple.Terminal"])
        try bundle("Applications/Vendor/Deeper", "Deep", ["CFBundleIdentifier": "com.x.deep"])
        // An app's own Contents are not searched for more apps.
        try bundle("Applications/Mail.app/Contents/Helpers", "Helper", ["CFBundleIdentifier": "com.apple.mail.helper"])
        try bundle("System", "Mail", ["CFBundleIdentifier": "com.apple.mail", "CFBundleName": "Second"])
        let apps = installedApps(in: [dir("Applications"), dir("System"), dir("Missing")], excluding: [])
        XCTAssertEqual(apps.map(\.app).sorted(), ["com.apple.Terminal", "com.apple.mail"])
        XCTAssertEqual(apps.first { $0.app == "com.apple.mail" }?.name, "Mail")
    }

    func testOrderedByLastUseThenUsesThenName() throws {
        let a = try bundle("A", "Alpha", ["CFBundleIdentifier": "x.alpha"])
        let b = try bundle("A", "Beta", ["CFBundleIdentifier": "x.beta"])
        let c = try bundle("A", "Gamma", ["CFBundleIdentifier": "x.gamma"])
        try bundle("A", "Zeta", ["CFBundleIdentifier": "x.zeta"])
        try bundle("A", "Delta", ["CFBundleIdentifier": "x.delta"])
        let usage: [String: AppUsage] = [
            a.lastPathComponent: AppUsage(uses: 3, lastUsed: Date(timeIntervalSince1970: 100)),
            b.lastPathComponent: AppUsage(uses: 9, lastUsed: Date(timeIntervalSince1970: 200)),
            c.lastPathComponent: AppUsage(uses: 7, lastUsed: nil),
        ]
        let apps = installedApps(in: [dir("A")], excluding: [], usage: { usage[$0.lastPathComponent] })
        XCTAssertEqual(apps.map(\.app), ["x.beta", "x.alpha", "x.gamma", "x.delta", "x.zeta"])
        XCTAssertEqual(apps[0], InstalledApp(app: "x.beta", name: "Beta", uses: 9, lastUsed: 200))
        XCTAssertEqual(apps[3], InstalledApp(app: "x.delta", name: "Delta", uses: nil, lastUsed: nil))
    }

    func testDisplayNameCanBeGiven() throws {
        try bundle("A", "Calendar", ["CFBundleIdentifier": "com.apple.iCal"])
        let apps = installedApps(in: [dir("A")], excluding: [], displayName: { _ in "日历" })
        XCTAssertEqual(apps.map(\.name), ["日历"])
        // A name with a dot of its own keeps .app in Finder's name; it is dropped.
        try bundle("B", "note.md", ["CFBundleIdentifier": "net.notemd.app"])
        let dotted = installedApps(in: [dir("B")], excluding: [], displayName: { $0.lastPathComponent })
        XCTAssertEqual(dotted.map(\.name), ["note.md"])
    }

    func testJSONCarriesUsageOnlyWhenKnown() throws {
        let line = installedJSON([
            InstalledApp(app: "x.a", name: "A", uses: 2, lastUsed: 100),
            InstalledApp(app: "x.b", name: "B", uses: nil, lastUsed: nil),
        ])
        let object = try JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any]
        let apps = object?["apps"] as? [[String: Any]]
        XCTAssertEqual(apps?.count, 2)
        XCTAssertEqual(apps?[0]["app"] as? String, "x.a")
        XCTAssertEqual(apps?[0]["uses"] as? Int, 2)
        XCTAssertEqual(apps?[0]["last"] as? Int, 100)
        XCTAssertNil(apps?[1]["uses"])
        XCTAssertNil(apps?[1]["last"])
    }

    func testDefaultFoldersAreTheUsualOnes() {
        let home = URL(fileURLWithPath: "/Users/me")
        XCTAssertEqual(applicationFolders(home: home).map(\.path),
                       ["/Applications", "/System/Applications", "/Users/me/Applications"])
    }

    func testListInstalledArguments() throws {
        XCTAssertEqual(try parseHostArguments(["list-installed"], environment: [:]), .listInstalled(json: false))
        XCTAssertEqual(try parseHostArguments(["list-installed", "--json"], environment: [:]), .listInstalled(json: true))
        XCTAssertThrowsError(try parseHostArguments(["list-installed", "extra"], environment: [:]))
    }
}
