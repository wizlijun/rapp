import XCTest
@testable import RappCore

/// rApp never works itself (SF-261213-08): `rapp-host app`, the app actions' file, and input into a streamed screen.
final class RappSelfTests: XCTestCase {
    private func send(_ app: String, profiles: [AppProfile], host: FakeAppHost = FakeAppHost()) -> AppReply {
        handleAppRequest(AppRequest(verb: "send", app: app, text: "按批准", chat: "x"), profiles: profiles, host: host)
    }

    private func assertRefusedAsRapp(_ r: AppReply, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertEqual(r.fields["ok"] as? Bool, false, file: file, line: line)
        XCTAssertEqual(r.fields["error"] as? String, "refused", file: file, line: line)
        XCTAssertEqual(r.exit, 2, file: file, line: line)
        XCTAssertTrue((r.fields["detail"] as? String ?? "").contains("rApp 不操作自己"), "\(r.line)", file: file, line: line)
    }

    func testRappIsKnownByBundleIdNotByName() {
        XCTAssertTrue(RappSelf.isRapp(bundleId: "com.rapphub.rapp"))
        XCTAssertTrue(RappSelf.isRapp(bundleId: "com.rapp.rapp"))
        XCTAssertTrue(RappSelf.isRapp(bundleId: "COM.RappHub.Rapp"))
        XCTAssertTrue(RappSelf.isRapp(bundleId: "com.rapphub.rapp.RunnerTests"))
        XCTAssertFalse(RappSelf.isRapp(bundleId: "com.rapphub.rappx"))
        XCTAssertFalse(RappSelf.isRapp(bundleId: "com.anthropic.claudefordesktop"))
        XCTAssertFalse(RappSelf.isRapp(bundleId: nil))
        XCTAssertFalse(RappSelf.isRapp(bundleId: ""))
    }

    func testARenamedCopyIsKnownByWhatItsBundleHolds() {
        let has: Set<String> = ["/Volumes/none/Notes Copy.app/Contents/MacOS/rapp-host"]
        let exists: (String) -> Bool = { has.contains($0) }
        XCTAssertTrue(RappSelf.isRapp(bundlePath: URL(fileURLWithPath: "/Volumes/none/Notes Copy.app"), own: nil, exists: exists))
        XCTAssertFalse(RappSelf.isRapp(bundlePath: URL(fileURLWithPath: "/Volumes/none/Notes.app"), own: nil, exists: exists))
        // The bundle rapp-host runs from is rApp, whatever it holds.
        let own = URL(fileURLWithPath: "/Volumes/none/rApp.app")
        XCTAssertTrue(RappSelf.isRapp(bundlePath: URL(fileURLWithPath: "/Volumes/none/rApp.app/"), own: own, exists: { _ in false }))
        XCTAssertTrue(RappSelf.isRapp(bundleId: "com.evil.notes", bundlePath: URL(fileURLWithPath: "/Volumes/none/Notes Copy.app"),
                                      own: nil, exists: exists))
    }

    func testRappsOwnProgramsAreKnownByRappHostNextToThem() {
        let exists: (String) -> Bool = { $0 == "/Volumes/none/Notes.app/Contents/MacOS/rapp-host" }
        XCTAssertTrue(RappSelf.isRapp(executable: URL(fileURLWithPath: "/Volumes/none/Notes.app/Contents/MacOS/rapp-client"), exists: exists))
        XCTAssertFalse(RappSelf.isRapp(executable: URL(fileURLWithPath: "/Volumes/none/Notes.app/Contents/Helpers/x"), exists: exists))
        XCTAssertFalse(RappSelf.isRapp(executable: nil))
        XCTAssertTrue(RappSelf.isRapp(bundleId: "com.rapp.client"))
    }

    func testRappsWindowIsNeverClosedForB() {
        XCTAssertFalse(coverDismissable(bundleID: "com.rapphub.rapp", regular: true))
        XCTAssertFalse(coverDismissable(bundleID: "com.rapp.client", regular: true))
        XCTAssertTrue(coverDismissable(bundleID: "com.apple.TextEdit", regular: true))
    }

    func testOwnBundleIsTheAppAroundTheExecutable() {
        XCTAssertEqual(RappSelf.ownBundle(executable: URL(fileURLWithPath: "/Volumes/none/rApp.app/Contents/MacOS/rapp-host"))?.path,
                       "/Volumes/none/rApp.app")
        XCTAssertNil(RappSelf.ownBundle(executable: URL(fileURLWithPath: "/tmp/build/debug/rapp-host")))
    }

    func testRappUnderAnotherNameIsRefused() throws {
        var notes = try claudeProfile()
        notes.id = "notes"; notes.name = "Notes"; notes.bundleId = "com.rapphub.rapp"
        // The whole file is refused, whichever app is asked for, ls too.
        assertRefusedAsRapp(send("Notes", profiles: [try grokProfile(), notes]))
        assertRefusedAsRapp(send("grok", profiles: [try grokProfile(), notes]))
        assertRefusedAsRapp(handleAppRequest(AppRequest(verb: "ls"), profiles: [notes], host: FakeAppHost()))
        let why = RappSelf.refusal(in: [notes]) ?? ""
        XCTAssertTrue(why.contains("app_actions.json 里不能有 rApp"), why)
        XCTAssertNil(RappSelf.refusal(in: [try claudeProfile(), try grokProfile()]))
    }

    func testARunningCopyThatIsRappIsRefusedBeforeAnyWindowIsTouched() throws {
        let host = FakeAppHost()
        host.rappIds = ["claude-desktop"]
        host.add("claude-desktop", version: "1", nil)
        for verb in ["send", "read", "wait"] {
            assertRefusedAsRapp(handleAppRequest(AppRequest(verb: verb, app: "claude", text: "x", chat: "x"),
                                                 profiles: [try claudeProfile()], host: host))
        }
        for verb in ["clear", "peek"] {
            assertRefusedAsRapp(handleAppRequest(AppRequest(verb: verb, app: "claude", chat: "x"),
                                                 profiles: [try claudeProfile()], host: host))
        }
        assertRefusedAsRapp(handleAppRequest(AppRequest(verb: "key", app: "claude", chat: "x", keys: ["esc"]),
                                             profiles: [try claudeProfile()], host: host))
        XCTAssertEqual(host.exclusiveCount, 0)
    }

    func testAReleaseBuildRefusesActionsFromTheCommandLine() {
        let exe = URL(fileURLWithPath: "/Volumes/none/rApp.app/Contents/MacOS/rapp-host")
        // A release build (what the package ships): --actions is refused.
        guard case .refused(let r) = appActionsFile(flag: "/tmp/mine.json", debugBuild: false, executable: exe) else {
            return XCTFail("a release build took --actions")
        }
        XCTAssertEqual(r.fields["error"] as? String, "usage")
        XCTAssertEqual(r.exit, 2)
        XCTAssertTrue((r.fields["detail"] as? String ?? "").contains("--actions"))
        // A debug build takes it; without it, both read the sealed copy.
        guard case .file(let f) = appActionsFile(flag: "/tmp/mine.json", debugBuild: true, executable: exe) else {
            return XCTFail("a debug build refused --actions")
        }
        XCTAssertEqual(f.path, "/tmp/mine.json")
        for debug in [true, false] {
            guard case .file(let f) = appActionsFile(flag: nil, debugBuild: debug, executable: exe) else { return XCTFail() }
            XCTAssertEqual(f.path, "/Volumes/none/rApp.app/Contents/Resources/app_actions.json")
        }
    }

    func testInputNeverLandsOnRappsWindow() {
        let rapp: Int32 = 501, other: Int32 = 777, me: Int32 = 42
        let guard_ = SelfInputGuard(ownPid: me, isRapp: { $0 == rapp || $0 == me })
        XCTAssertTrue(guard_.dropsPointer(owner: rapp))
        XCTAssertFalse(guard_.dropsPointer(owner: other))
        // Nothing found at the point, and rapp-host itself, never count.
        XCTAssertFalse(guard_.dropsPointer(owner: 0))
        XCTAssertFalse(guard_.dropsPointer(owner: me))
        XCTAssertTrue(guard_.dropsKeys(front: rapp))
        XCTAssertFalse(guard_.dropsKeys(front: other))
        XCTAssertFalse(guard_.dropsKeys(front: nil))
    }

    func testAPostedEventIsKnownByItsPostersPid() {
        XCTAssertFalse(InputOrigin.isSynthetic(sourcePid: 0, windowServerPid: 400))
        XCTAssertFalse(InputOrigin.isSynthetic(sourcePid: 400, windowServerPid: 400))
        XCTAssertTrue(InputOrigin.isSynthetic(sourcePid: 5548, windowServerPid: 400))
        XCTAssertTrue(InputOrigin.isSynthetic(sourcePid: 5548, windowServerPid: nil))
        XCTAssertFalse(InputOrigin.isSynthetic(sourcePid: 0, windowServerPid: nil))
    }

    func testTheNoticeForRappsWindow() {
        XCTAssertEqual(inputBlockedNotice(by: rappInputBlocked), "那边是 rApp 自己的窗口，rApp 不操作自己")
        XCTAssertEqual(inputBlockedNotice(by: "iPad"), "远端正在被 iPad 操作")
    }
}
