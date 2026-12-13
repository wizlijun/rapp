import XCTest
@testable import RappCore

/// A pretend host for handleAppRequest: apps it says are running, their fake drivers, a clock moved only by
/// the drivers' pauses, and a lock that records whether each pause happened while it was held.
final class FakeAppHost: AppHost {
    var axTrusted = true
    var screenLocked = false
    var versions: [String: String] = [:]
    var drivers: [String: FakeDriver] = [:]
    var clock: TimeInterval = 0
    /// Runs after each pause has moved the clock (gets the new time).
    var onPause: ((TimeInterval) -> Void)?
    private(set) var inLock = false
    private(set) var exclusiveCount = 0
    private(set) var pauses: [(seconds: Double, locked: Bool)] = []
    /// Whether the lock was held at each minimize().
    private(set) var minimizeLocks: [Bool] = []
    /// Refuses the lock on these calls of exclusive (1-based).
    var refuseLock: (Int) -> Bool = { _ in false }
    /// The profiles whose running copy is rApp (SF-261213-08).
    var rappIds: Set<String> = []
    func isRapp(_ profile: AppProfile) -> Bool { rappIds.contains(profile.id) }

    /// The app is running with this version; `driver` nil: running but no driver.
    func add(_ id: String, version: String, _ driver: FakeDriver?) {
        versions[id] = version
        guard let driver else { return }
        drivers[id] = driver
        driver.onPause = { [unowned self] s in
            clock += s
            pauses.append((s, inLock))
            onPause?(clock)
        }
        driver.afterCall = { [unowned self] call in
            if call == .minimize { minimizeLocks.append(inLock) }
        }
    }

    func running(_ profile: AppProfile) -> AppRunning? { versions[profile.id].map { AppRunning(version: $0) } }
    func driver(_ profile: AppProfile) -> AppDriver? { drivers[profile.id] }
    func now() -> TimeInterval { clock }
    func exclusive<T>(_ profile: AppProfile, _ body: () -> T) -> T? {
        XCTAssertFalse(inLock, "exclusive inside exclusive")
        exclusiveCount += 1
        if refuseLock(exclusiveCount) { return nil }
        inLock = true
        defer { inLock = false }
        return body()
    }
}

final class AppRequestTests: XCTestCase {
    private let history: [FakeTurn] = [(mine: true, paragraphs: ["Where do we camp?"]), (mine: false, paragraphs: ["By the lake."])]
    private let asked: FakeTurn = (mine: true, paragraphs: ["Pack the tent"])
    private let answer: FakeTurn = (mine: false, paragraphs: ["Take the blue one."])
    private let antiTitle = "rapp-probe - sotvault - A..."
    private var profiles: [AppProfile] = []

    override func setUpWithError() throws {
        let all = try shippedProfiles()
        profiles = try ["claude-desktop", "antigravity-app", "grok-bot"].map {
            guard let p = all[$0] else { throw MissingProfile(id: $0) }
            return p
        }
    }

    private func handle(_ r: AppRequest, _ h: FakeAppHost) -> AppReply { handleAppRequest(r, profiles: profiles, host: h) }

    private func claude(_ turns: [FakeTurn]? = nil, input: String = "") -> FakeDriver {
        FakeDriver(.claude, title: "Weekend plan", turns: turns ?? history, input: input)
    }

    /// A host with Claude running on `d`.
    private func host(claude d: FakeDriver?) -> FakeAppHost {
        let h = FakeAppHost()
        h.add("claude-desktop", version: "19.9903.1", d)
        return h
    }

    private func send(_ text: String = "Pack the tent", chat: String = "Weekend plan") -> AppRequest {
        AppRequest(verb: "send", app: "claude", text: text, chat: chat)
    }

    private func wait(chat: String = "Weekend plan", seconds: Double? = nil) -> AppRequest {
        AppRequest(verb: "wait", app: "claude", text: "Pack the tent", chat: chat, seconds: seconds)
    }

    private func read(chat: String = "Weekend plan", minimizeAfter: Bool? = nil) -> AppRequest {
        AppRequest(verb: "read", app: "claude", text: "Pack the tent", chat: chat, minimizeAfter: minimizeAfter)
    }

    /// Exit code, `ok`, `error`, a Chinese `detail` on failure, and `line` being the fields as one JSON line.
    private func expect(_ r: AppReply, exit: Int32, error: String? = nil, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertEqual(r.exit, exit, "\(r.line)", file: file, line: line)
        XCTAssertEqual(r.fields["ok"] as? Bool, exit == 0, file: file, line: line)
        XCTAssertEqual(r.fields["error"] as? String, error, file: file, line: line)
        if exit != 0 {
            let detail = r.fields["detail"] as? String ?? ""
            XCTAssertTrue(detail.unicodeScalars.contains { (0x4E00...0x9FFF).contains($0.value) }, detail, file: file, line: line)
        }
        XCTAssertFalse(r.line.contains("\n"), file: file, line: line)
        let parsed = (try? JSONSerialization.jsonObject(with: Data(r.line.utf8))) as? [String: Any]
        XCTAssertEqual(parsed?["ok"] as? Bool, exit == 0, r.line, file: file, line: line)
        XCTAssertEqual(parsed?["error"] as? String, error, r.line, file: file, line: line)
    }

    // MARK: - ls

    func testLsTouchesNoWindowAndReportsVersions() {
        let c = claude()
        c.isMinimized = true
        let g = FakeDriver(.grok, title: "test", turns: history)
        let h = FakeAppHost()
        h.add("claude-desktop", version: "19.9999.0", c)
        h.add("grok-bot", version: "1.11.1", g)
        let r = handle(AppRequest(verb: "ls"), h)
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["trusted"] as? Bool, true)
        let apps = r.fields["apps"] as? [[String: Any]] ?? []
        XCTAssertEqual(apps.map { $0["id"] as? String }, ["claude-desktop", "antigravity-app", "grok-bot"])
        guard apps.count == 3 else { return }
        let cl = apps[0], an = apps[1], gr = apps[2]
        XCTAssertEqual(cl["running"] as? Bool, true)
        XCTAssertEqual(cl["version"] as? String, "19.9999.0")
        XCTAssertEqual(cl["tested"] as? String, "19.9903.1")
        XCTAssertEqual(cl["name"] as? String, "Claude")
        XCTAssertEqual(cl["chat"] as? String, "Weekend plan")
        XCTAssertEqual(cl["minimized"] as? Bool, true)
        XCTAssertEqual(cl["busy"] as? Bool, false)
        XCTAssertEqual(cl["confirmEach"] as? Bool, false)
        XCTAssertEqual(Set(an.keys), ["id", "name", "running", "version", "tested", "confirmEach"])
        XCTAssertEqual(an["running"] as? Bool, false)
        XCTAssertEqual(gr["chat"] as? String, "test")
        XCTAssertEqual(gr["minimized"] as? Bool, false)
        XCTAssertEqual(gr["confirmEach"] as? Bool, true)
        XCTAssertEqual(c.calls, [])
        XCTAssertEqual(g.calls, [])
        XCTAssertTrue(c.isMinimized)
        XCTAssertEqual(h.exclusiveCount, 0)
        XCTAssertTrue(h.pauses.isEmpty)
    }

    func testLsWithoutPermissionSaysUntrusted() {
        let c = claude()
        let h = host(claude: c)
        h.axTrusted = false
        let r = handle(AppRequest(verb: "ls"), h)
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["trusted"] as? Bool, false)
        let apps = r.fields["apps"] as? [[String: Any]] ?? []
        XCTAssertEqual(apps.first?["running"] as? Bool, true)
        XCTAssertEqual(apps.first?["version"] as? String, "19.9903.1")
        XCTAssertEqual(c.snapshots, 0)
        XCTAssertEqual(c.calls, [])
    }

    // MARK: - Before anything is touched

    func testFailureReplyForTheRunner() {
        let r = AppReply.failure(error: "no_actions", detail: "缺少数据文件", exit: 3)
        XCTAssertEqual(r.exit, 3)
        XCTAssertEqual(r.fields["ok"] as? Bool, false)
        XCTAssertEqual(r.fields["error"] as? String, "no_actions")
        XCTAssertEqual(r.fields["detail"] as? String, "缺少数据文件")
        XCTAssertEqual(r.line, jsonLine(["ok": false, "error": "no_actions", "detail": "缺少数据文件", "retryable": false]))
    }

    func testUnknownAppIs12() {
        let c = claude()
        let r = handle(AppRequest(verb: "send", app: "chatgpt", text: "hi", chat: "weekend"), host(claude: c))
        expect(r, exit: 12, error: "no_app")
        XCTAssertEqual(c.snapshots, 0)
    }

    func testUnknownVerbIs2() {
        let c = claude()
        let r = handle(AppRequest(verb: "sned", app: "claude", text: "hi", chat: "weekend"), host(claude: c))
        expect(r, exit: 2, error: "usage")
        XCTAssertEqual(c.snapshots, 0)
    }

    func testMissingFieldIs2() {
        for req in [
            AppRequest(verb: "send", app: "claude", text: "hi"),
            AppRequest(verb: "wait", app: "claude", chat: "weekend"),
            AppRequest(verb: "read", text: "hi", chat: "weekend"),
            AppRequest(verb: "wait", app: "claude", text: "hi", chat: "weekend", seconds: -1),
        ] {
            let c = claude()
            expect(handle(req, host(claude: c)), exit: 2, error: "usage")
            XCTAssertEqual(c.snapshots, 0)
        }
    }

    func testBlankTextOrChatIs2() {
        for req in [send(" \n "), send(chat: "  "), AppRequest(verb: "read", app: "nobody", text: "\t", chat: "weekend")] {
            let c = claude()
            expect(handle(req, host(claude: c)), exit: 2, error: "usage")
            XCTAssertEqual(c.snapshots, 0)
        }
    }

    func testNoPermissionIs3() {
        let c = claude()
        let h = host(claude: c)
        h.axTrusted = false
        expect(handle(send(), h), exit: 3, error: "permission")
        XCTAssertEqual(c.snapshots, 0)
    }

    func testLockedScreenIs3() {
        let c = claude()
        let h = host(claude: c)
        h.screenLocked = true
        expect(handle(read(), h), exit: 3, error: "locked")
        XCTAssertEqual(c.snapshots, 0)
    }

    func testNotRunningIs1() {
        expect(handle(send(), FakeAppHost()), exit: 1, error: "not_running")
    }

    func testNoDriverOrWindowIs1() {
        expect(handle(send(), host(claude: nil)), exit: 1, error: "no_window")
        let c = claude()
        c.hasWindow = false
        expect(handle(wait(), host(claude: c)), exit: 1, error: "no_window")
        XCTAssertEqual(c.calls, [])
    }

    // MARK: - send

    func testSendCarriesTitleAndWasMinimized() {
        let open = claude()
        let r1 = handle(send(), host(claude: open))
        expect(r1, exit: 0)
        XCTAssertEqual(r1.fields["title"] as? String, "Weekend plan")
        XCTAssertEqual(r1.fields["wasMinimized"] as? Bool, false)
        XCTAssertEqual(r1.fields["id"] as? String, "claude-desktop")
        XCTAssertEqual(r1.fields["version"] as? String, "19.9903.1")
        XCTAssertEqual(r1.fields["tested"] as? String, "19.9903.1")
        XCTAssertEqual(r1.fields["restored"] as? Bool, false)
        XCTAssertEqual(open.calls, [.setValue("Pack the tent"), .press])

        let small = claude()
        small.isMinimized = true
        let r2 = handle(send(), host(claude: small))
        expect(r2, exit: 0)
        XCTAssertEqual(r2.fields["title"] as? String, "Weekend plan")
        XCTAssertEqual(r2.fields["wasMinimized"] as? Bool, true)
        XCTAssertEqual(r2.fields["restored"] as? Bool, true)
        // Left open: wait and read come next.
        XCTAssertEqual(small.calls, [.restore, .setValue("Pack the tent"), .press])
        XCTAssertFalse(small.isMinimized)
    }

    func testFailedSendMinimizesTheWindowItRestored() {
        let d = claude()
        d.isMinimized = true
        let r = handle(send(chat: "Budget"), host(claude: d))
        expect(r, exit: 14, error: "chat")
        XCTAssertEqual(r.fields["restored"] as? Bool, true)
        XCTAssertEqual(d.calls, [.restore, .minimize])
        XCTAssertTrue(d.isMinimized)
    }

    func testFailedSendLeavesTheWindowWhenSomeoneIsThere() {
        let d = claude()
        d.isMinimized = true
        d.idle = [600, 5]   // idle for the restore, then someone touches the Mac
        let r = handle(send(chat: "Budget"), host(claude: d))
        expect(r, exit: 14, error: "chat")
        XCTAssertEqual(r.fields["restored"] as? Bool, true)
        XCTAssertEqual(d.calls, [.restore])
        XCTAssertFalse(d.isMinimized)
    }

    func testFailedSendLeavesAnOpenWindowAlone() {
        let d = claude()
        let r = handle(send(chat: "Budget"), host(claude: d))
        expect(r, exit: 14, error: "chat")
        XCTAssertEqual(r.fields["restored"] as? Bool, false)
        XCTAssertEqual(d.calls, [])
    }

    func testEverySendOutcomeHasItsExitCode() {
        // A draft in the box: someone's words.
        expect(handle(send(), host(claude: claude(input: "half a sen"))), exit: 10, error: "human")
        // The app is answering.
        let busy = claude()
        busy.busy = true
        expect(handle(send(), host(claude: busy)), exit: 11, error: "busy")
        // Text the app cannot take.
        let anti = FakeDriver(.anti, title: antiTitle, turns: history)
        let h = FakeAppHost()
        h.add("antigravity-app", version: "2.40.0", anti)
        let refused = handle(AppRequest(verb: "send", app: "antigravity", text: "one\ntwo", chat: "rapp-probe"), h)
        expect(refused, exit: 2, error: "refused")
        XCTAssertEqual(anti.calls, [])
        // The window goes away during the send.
        let gone = claude()
        gone.beforeSnapshot = { n in if n == 2 { gone.hasWindow = false } }
        expect(handle(send(), host(claude: gone)), exit: 1, error: "no_window")
        // Another conversation.
        expect(handle(send(chat: "Budget"), host(claude: claude())), exit: 14, error: "chat")
        // A step that does not check out.
        let stuck = claude()
        stuck.setValueFails = true
        let r = handle(send(), host(claude: stuck))
        expect(r, exit: 13, error: "step")
        XCTAssertEqual(r.fields["step"] as? String, "write")
        XCTAssertTrue(["已核实", "无法核实", "疑似没生效", "部分生效", "被拒绝"].contains(r.fields["result"] as? String ?? ""))
        XCTAssertFalse(r.line.contains("Pack the tent"))
    }

    // MARK: - wait

    func testWaitUntilDone() {
        let d = claude(history + [asked, answer])
        d.busy = true
        let h = host(claude: d)
        h.onPause = { t in if t >= 3 { d.busy = false } }
        let r = handle(wait(), h)
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["state"] as? String, "done")
        XCTAssertNil(r.fields["reply"])
        XCTAssertFalse(r.line.contains("Take the blue one"))
        // Not busy from 3 s on; three steady reads 1.5 s apart.
        XCTAssertEqual(h.clock, 6)
        XCTAssertEqual(d.calls, [])
    }

    func testWaitTimesOutWith16AndSaysWhy() {
        let answering = claude(history + [asked, answer])
        answering.busy = true
        let h1 = host(claude: answering)
        let r1 = handle(wait(seconds: 6), h1)
        expect(r1, exit: 16, error: "timeout")
        XCTAssertTrue((r1.fields["detail"] as? String ?? "").contains("还在答"), r1.line)
        XCTAssertGreaterThanOrEqual(h1.clock, 6)
        XCTAssertLessThan(h1.clock, 7.5)

        let h2 = host(claude: claude())
        let r2 = handle(wait(seconds: 6), h2)
        expect(r2, exit: 16, error: "timeout")
        XCTAssertTrue((r2.fields["detail"] as? String ?? "").contains("没看到这次发的话"), r2.line)
        XCTAssertFalse(r2.line.contains("Pack the tent"))
    }

    // MARK: - read

    func testGrokReadWaitsForTenQuietSeconds() {
        let d = FakeDriver(.grok, title: "test", turns: [(mine: true, paragraphs: ["Hi bot"]), (mine: false, paragraphs: ["Part"])])
        let h = FakeAppHost()
        h.add("grok-bot", version: "1.11.1", d)
        h.onPause = { t in if t <= 6 { d.turns[1] = (mine: false, paragraphs: ["Part \(t)"]) } }
        let r = handle(AppRequest(verb: "read", app: "grok", text: "Hi bot", chat: "test", seconds: 30), h)
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["reply"] as? String, "Part 6.0")
        // Last change seen at 6 s: nothing is handed over before 16 s.
        XCTAssertGreaterThanOrEqual(h.clock, 16)
    }

    func testReadWhileBusyTimesOutWithoutText() {
        let d = claude(history + [asked, answer])
        d.busy = true
        let h = host(claude: d)
        let r = handle(read(), h)
        expect(r, exit: 16, error: "timeout")
        XCTAssertNil(r.fields["reply"])
        XCTAssertFalse(r.line.contains("Take the blue one"))
        XCTAssertEqual(h.clock, 15)   // read waits 15 s unless told otherwise
    }

    func testReadMinimizesAfterWhenAsked() {
        let asks = claude(history + [asked, answer])
        let r1 = handle(read(minimizeAfter: true), host(claude: asks))
        expect(r1, exit: 0)
        XCTAssertEqual(r1.fields["reply"] as? String, "Take the blue one.")
        XCTAssertEqual(asks.calls, [.minimize])

        let stays = claude(history + [asked, answer])
        expect(handle(read(), host(claude: stays)), exit: 0)
        XCTAssertEqual(stays.calls, [])

        let someone = claude(history + [asked, answer])
        someone.idle = [5]
        expect(handle(read(minimizeAfter: true), host(claude: someone)), exit: 0)
        XCTAssertEqual(someone.calls, [])
    }

    func testReadMinimizesWhatItRestored() {
        let d = claude(history + [asked, answer])
        d.isMinimized = true
        let r = handle(read(), host(claude: d))
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["restored"] as? Bool, true)
        XCTAssertEqual(r.fields["reply"] as? String, "Take the blue one.")
        XCTAssertEqual(d.calls, [.restore, .minimize])
    }

    func testMinimizedAndSomeoneJustThereIs10WithoutRestore() {
        for req in [read(), wait()] {
            let d = claude(history + [asked, answer])
            d.isMinimized = true
            d.idle = [5]
            let r = handle(req, host(claude: d))
            expect(r, exit: 10, error: "human")
            XCTAssertEqual(r.fields["restored"] as? Bool, false)
            XCTAssertEqual(d.calls, [])
            XCTAssertTrue(d.isMinimized)
        }
    }

    func testAntigravityIsActivatedAfterRestoreOnlyWhenNobodyCame() {
        let turns: [FakeTurn] = [(mine: true, paragraphs: ["Run it"]), (mine: false, paragraphs: ["Ran it."])]
        let req = AppRequest(verb: "read", app: "antigravity", text: "Run it", chat: "rapp-probe")

        let d = FakeDriver(.anti, title: antiTitle, turns: turns)
        d.isMinimized = true
        let h = FakeAppHost()
        h.add("antigravity-app", version: "2.40.0", d)
        let r = handle(req, h)
        expect(r, exit: 0)
        XCTAssertEqual(d.calls, [.restore, .activateAndReturn, .minimize])

        let late = FakeDriver(.anti, title: antiTitle, turns: turns)
        late.isMinimized = true
        late.idle = [600, 5]
        let h2 = FakeAppHost()
        h2.add("antigravity-app", version: "2.40.0", late)
        let r2 = handle(req, h2)
        expect(r2, exit: 10, error: "human")
        XCTAssertEqual(r2.fields["restored"] as? Bool, true)
        XCTAssertEqual(late.calls, [.restore])
    }

    func testFailureAfterRestoreSaysRestored() {
        let d = claude(history + [asked, answer])
        d.isMinimized = true
        let r = handle(read(chat: "Budget"), host(claude: d))
        expect(r, exit: 15, error: "switched")
        XCTAssertEqual(r.fields["restored"] as? Bool, true)
        XCTAssertEqual(d.calls, [.restore, .minimize])

        let w = claude(history + [asked, answer])
        w.isMinimized = true
        w.busy = true
        let r2 = handle(wait(seconds: 3), host(claude: w))
        expect(r2, exit: 16, error: "timeout")
        XCTAssertEqual(r2.fields["restored"] as? Bool, true)
        XCTAssertEqual(w.calls, [.restore, .minimize])
    }

    func testWaitDoneMinimizesWhatItRestored() {
        let d = claude(history + [asked, answer])
        d.isMinimized = true
        let h = host(claude: d)
        let r = handle(wait(), h)
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["state"] as? String, "done")
        XCTAssertEqual(r.fields["restored"] as? Bool, true)
        XCTAssertEqual(d.calls, [.restore, .minimize])
        XCTAssertTrue(d.isMinimized)
    }

    func testReadTimeoutMinimizesWhatItRestored() {
        let d = claude(history + [asked, answer])
        d.isMinimized = true
        d.busy = true
        let r = handle(read(), host(claude: d))
        expect(r, exit: 16, error: "timeout")
        XCTAssertEqual(r.fields["restored"] as? Bool, true)
        XCTAssertEqual(d.calls, [.restore, .minimize])
        XCTAssertTrue(d.isMinimized)
    }

    func testRestoredWindowStaysOpenWhenSomeoneIsThereAtTheEnd() {
        for req in [read(), wait(), read(chat: "Budget")] {
            let d = claude(history + [asked, answer])
            d.isMinimized = true
            d.idle = [600, 5]   // idle for the restore, then someone touches the Mac
            let r = handle(req, host(claude: d))
            XCTAssertEqual(r.fields["restored"] as? Bool, true, r.line)
            XCTAssertEqual(d.calls, [.restore], r.line)
            XCTAssertFalse(d.isMinimized)
        }
    }

    func testLockNotTakenIs3() {
        for req in [send(), read(), wait()] {
            let d = claude(history + [asked, answer])
            d.isMinimized = true
            let h = host(claude: d)
            h.refuseLock = { _ in true }
            let r = handle(req, h)
            expect(r, exit: 3, error: "lock")
            XCTAssertEqual(r.fields["detail"] as? String, "另一条命令正占着这个应用，等了 90 秒没拿到锁")
            XCTAssertEqual(r.fields["retryable"] as? Bool, true)
            XCTAssertEqual(r.fields["restored"] as? Bool, false)
            XCTAssertEqual(d.calls, [])
        }
        // wait on an open window needs no lock.
        let open = claude(history + [asked, answer])
        let h = host(claude: open)
        h.refuseLock = { _ in true }
        expect(handle(wait(), h), exit: 0)
        // The lock is gone by the time wait would put the window back: it is left open.
        let late = claude(history + [asked, answer])
        late.isMinimized = true
        let h2 = host(claude: late)
        h2.refuseLock = { $0 == 2 }
        expect(handle(wait(), h2), exit: 0)
        XCTAssertEqual(late.calls, [.restore])
    }

    func testSomeoneElsesMessageIs15() {
        let d = claude(history + [asked, answer, (mine: true, paragraphs: ["And the stove?"]), (mine: false, paragraphs: ["Yes."])])
        let r = handle(read(), host(claude: d))
        expect(r, exit: 15, error: "foreign")
        XCTAssertNil(r.fields["reply"])
    }

    func testWindowGoneFiveReadsIs1() {
        let d = claude(history + [asked, answer])
        d.busy = true
        d.beforeSnapshot = { n in if n >= 3 { d.hasWindow = false } }
        let r = handle(wait(seconds: 60), host(claude: d))
        expect(r, exit: 1, error: "no_window")
    }

    // MARK: - The lock

    func testSendAndReadHoldTheLockWaitOnlyForTheRestore() {
        let s = claude()
        s.isMinimized = true
        let hs = host(claude: s)
        expect(handle(send(), hs), exit: 0)
        XCTAssertFalse(hs.pauses.isEmpty)
        XCTAssertTrue(hs.pauses.allSatisfy(\.locked))
        XCTAssertEqual(hs.exclusiveCount, 1)

        let r = claude(history + [asked, answer])
        r.isMinimized = true
        let hr = host(claude: r)
        expect(handle(read(), hr), exit: 0)
        XCTAssertFalse(hr.pauses.isEmpty)
        XCTAssertTrue(hr.pauses.allSatisfy(\.locked))
        XCTAssertEqual(hr.exclusiveCount, 1)

        let w = claude(history + [asked, answer])
        w.isMinimized = true
        let hw = host(claude: w)
        expect(handle(wait(), hw), exit: 0)
        let restoring = hw.pauses.filter { $0.seconds == 1 }, watching = hw.pauses.filter { $0.seconds == 1.5 }
        XCTAssertFalse(restoring.isEmpty)
        XCTAssertFalse(watching.isEmpty)
        XCTAssertEqual(restoring.count + watching.count, hw.pauses.count)
        XCTAssertTrue(restoring.allSatisfy(\.locked))
        XCTAssertTrue(watching.allSatisfy { !$0.locked })
        // The restore and the putting back, each in the lock.
        XCTAssertEqual(hw.exclusiveCount, 2)
        XCTAssertEqual(hw.minimizeLocks, [true])

        let open = claude(history + [asked, answer])
        let ho = host(claude: open)
        expect(handle(wait(), ho), exit: 0)
        XCTAssertEqual(ho.exclusiveCount, 0)
    }

    // MARK: - Final review fixes

    func testReadMinimizesAfterOnEveryOutcomeWhenAsked() {
        // Timed out while it is still answering.
        let busy = claude(history + [asked, answer])
        busy.busy = true
        expect(handle(read(minimizeAfter: true), host(claude: busy)), exit: 16, error: "timeout")
        XCTAssertEqual(busy.calls, [.minimize])
        // Switched to another conversation.
        let other = claude(history + [asked, answer])
        expect(handle(read(chat: "Budget", minimizeAfter: true), host(claude: other)), exit: 15, error: "switched")
        XCTAssertEqual(other.calls, [.minimize])
        // Someone else's message after mine.
        let foreign = claude(history + [asked, answer, (mine: true, paragraphs: ["And the stove?"])])
        expect(handle(read(minimizeAfter: true), host(claude: foreign)), exit: 15, error: "foreign")
        XCTAssertEqual(foreign.calls, [.minimize])
        // A person is there: left alone.
        let someone = claude(history + [asked, answer])
        someone.busy = true
        someone.idle = [5]
        expect(handle(read(minimizeAfter: true), host(claude: someone)), exit: 16, error: "timeout")
        XCTAssertEqual(someone.calls, [])
    }

    func testReadOfACutWindowNeverHandsOverText() {
        let d = claude(history + [asked, answer])
        d.cutSnapshot = { _ in true }
        let r = handle(read(), host(claude: d))
        expect(r, exit: 16, error: "timeout")
        XCTAssertNil(r.fields["reply"])
    }

    func testEverySendWaitReadReplySaysWhetherItRestored() {
        let busy = claude(history + [asked, answer])
        busy.busy = true
        let gone = claude()
        gone.beforeSnapshot = { n in if n == 2 { gone.hasWindow = false } }
        let cases: [(AppRequest, FakeDriver, Bool)] = [
            (send(), claude(), false),
            (send(chat: "Budget"), claude(), false),
            (send(), gone, false),
            (read(), claude(history + [asked, answer]), false),
            (wait(seconds: 3), busy, false),
            (read(), { let d = claude(history + [asked, answer]); d.isMinimized = true; return d }(), true),
        ]
        for (req, d, restored) in cases {
            let r = handle(req, host(claude: d))
            XCTAssertEqual(r.fields["restored"] as? Bool, restored, r.line)
            let parsed = (try? JSONSerialization.jsonObject(with: Data(r.line.utf8))) as? [String: Any]
            XCTAssertEqual(parsed?["restored"] as? Bool, restored, r.line)
        }
    }

    func testStepFailuresSayWhetherSendWasPressedAndTheCheck() {
        let stuck = claude()
        stuck.setValueFails = true
        let r1 = handle(send(), host(claude: stuck))
        expect(r1, exit: 13, error: "step")
        XCTAssertEqual(r1.fields["pressed"] as? Bool, false, r1.line)
        XCTAssertEqual(r1.fields["check"] as? String, "noEffect", r1.line)
        XCTAssertEqual(r1.fields["result"] as? String, "疑似没生效", r1.line)

        let quiet = claude()
        quiet.pressAddsTurn = false
        let r2 = handle(send(), host(claude: quiet))
        expect(r2, exit: 13, error: "step")
        XCTAssertEqual(r2.fields["step"] as? String, "send", r2.line)
        XCTAssertEqual(r2.fields["pressed"] as? Bool, true, r2.line)
        XCTAssertEqual(r2.fields["check"] as? String, "unverifiable", r2.line)
        XCTAssertEqual(r2.fields["result"] as? String, "无法核实", r2.line)

        let r3 = handle(send(chat: "Budget"), host(claude: claude()))
        expect(r3, exit: 14, error: "chat")
        XCTAssertEqual(r3.fields["pressed"] as? Bool, false, r3.line)
        XCTAssertEqual(r3.fields["check"] as? String, "rejected", r3.line)
    }

    func testKeysLostToAMenuAre13AndSayTheBoxIsAsBefore() {
        let d = FakeDriver(.anti, title: antiTitle, turns: history)
        d.menu = .takesKeys
        let h = FakeAppHost()
        h.add("antigravity-app", version: "2.40.0", d)
        let r = handle(AppRequest(verb: "send", app: "antigravity-app", text: "Look at /Users/x/rapp/notes.md and #F2845C",
                                  chat: "rapp-probe"), h)
        expect(r, exit: 13, error: "step")
        XCTAssertEqual(r.fields["step"] as? String, "write", r.line)
        XCTAssertEqual(r.fields["pressed"] as? Bool, false, r.line)
        XCTAssertEqual(r.fields["check"] as? String, "noEffect", r.line)
        let detail = r.fields["detail"] as? String ?? ""
        XCTAssertTrue(detail.contains("补全菜单") && detail.hasSuffix("打进去的字已经清掉，输入框和发之前一样"), detail)
        XCTAssertEqual(d.input, "")
    }

    func testHumanBusyRepliesSayWhetherOurTextWasLeft() {
        // Someone's draft: nothing of ours is there.
        let r1 = handle(send(), host(claude: claude(input: "half a sen")))
        expect(r1, exit: 10, error: "human")
        XCTAssertEqual(r1.fields["leftOurText"] as? Bool, false, r1.line)
        // Someone came into the app just before Send: our words stay in the box.
        let late = claude()
        let lateHost = host(claude: late)
        late.afterCall = { [unowned late] call in if call == .setValue("Pack the tent") { late.frontmost = [true]; late.idle = [2] } }
        let r2 = handle(send(), lateHost)
        expect(r2, exit: 10, error: "human")
        XCTAssertEqual(r2.fields["leftOurText"] as? Bool, true, r2.line)
        // Minimized and someone is at the Mac.
        let small = claude(history + [asked, answer])
        small.isMinimized = true
        small.idle = [5]
        let r3 = handle(read(), host(claude: small))
        expect(r3, exit: 10, error: "human")
        XCTAssertEqual(r3.fields["leftOurText"] as? Bool, false, r3.line)
    }

    func testTimeoutRepliesSayWhetherItIsAnswering() {
        let answering = claude(history + [asked, answer])
        answering.busy = true
        let r1 = handle(wait(seconds: 3), host(claude: answering))
        expect(r1, exit: 16, error: "timeout")
        XCTAssertEqual(r1.fields["answering"] as? Bool, true, r1.line)

        let r2 = handle(wait(seconds: 3), host(claude: claude()))
        expect(r2, exit: 16, error: "timeout")
        XCTAssertEqual(r2.fields["answering"] as? Bool, false, r2.line)
        XCTAssertTrue((r2.fields["detail"] as? String ?? "").contains("没看到这次发的话"), r2.line)

        // My message is there, no reply and no busy sign yet.
        let r3 = handle(wait(seconds: 3), host(claude: claude(history + [asked])))
        expect(r3, exit: 16, error: "timeout")
        XCTAssertEqual(r3.fields["answering"] as? Bool, false, r3.line)
        XCTAssertTrue((r3.fields["detail"] as? String ?? "").contains("还没看到回复"), r3.line)
    }

    func testExit3RepliesSayWhetherToRetry() {
        let locked = host(claude: claude())
        locked.screenLocked = true
        let r1 = handle(read(), locked)
        expect(r1, exit: 3, error: "locked")
        XCTAssertEqual(r1.fields["retryable"] as? Bool, true, r1.line)

        let untrusted = host(claude: claude())
        untrusted.axTrusted = false
        let r2 = handle(send(), untrusted)
        expect(r2, exit: 3, error: "permission")
        XCTAssertEqual(r2.fields["retryable"] as? Bool, false, r2.line)

        let r3 = AppReply.failure(error: "no_actions", detail: "缺少数据文件", exit: 3)
        XCTAssertEqual(r3.fields["retryable"] as? Bool, false, r3.line)
        XCTAssertNil(AppReply.failure(error: "usage", detail: "看不懂", exit: 2).fields["retryable"])
    }

    func testSendSuccessCarriesConfirmEach() {
        let r1 = handle(send(), host(claude: claude()))
        expect(r1, exit: 0)
        XCTAssertEqual(r1.fields["confirmEach"] as? Bool, false, r1.line)

        let g = FakeDriver(.grok, title: "test", turns: history)
        let h = FakeAppHost()
        h.add("grok-bot", version: "1.11.1", g)
        let r2 = handle(AppRequest(verb: "send", app: "grok", text: "Hi bot", chat: "test"), h)
        expect(r2, exit: 0)
        XCTAssertEqual(r2.fields["confirmEach"] as? Bool, true, r2.line)
    }

    func testUnreadableVersionIsNull() {
        let h = FakeAppHost()
        h.add("claude-desktop", version: "", claude())
        let ls = handle(AppRequest(verb: "ls"), h)
        let apps = ls.fields["apps"] as? [[String: Any]] ?? []
        XCTAssertTrue(apps.first?["version"] is NSNull, ls.line)
        XCTAssertTrue(ls.line.contains("\"version\":null"), ls.line)
        XCTAssertFalse(ls.line.contains("\"version\":\"\""), ls.line)

        let h2 = FakeAppHost()
        h2.add("claude-desktop", version: "", claude())
        let r = handle(send(), h2)
        expect(r, exit: 0)
        XCTAssertTrue(r.fields["version"] is NSNull, r.line)
    }

    func testAppLockWaitIsNinetySeconds() {
        XCTAssertEqual(appLockWaitSeconds, 90)
    }

    func testAntigravityNameFromSendWorksForWaitAndRead() {
        let turns: [FakeTurn] = [(mine: true, paragraphs: ["Run it"]), (mine: false, paragraphs: ["Ran it."])]
        func anti(_ t: [FakeTurn]) -> (FakeDriver, FakeAppHost) {
            let d = FakeDriver(.anti, title: antiTitle, turns: t)
            let h = FakeAppHost()
            h.add("antigravity-app", version: "2.40.0", d)
            return (d, h)
        }
        let (_, hs) = anti([])
        let sent = handle(AppRequest(verb: "send", app: "antigravity", text: "Run it", chat: "rapp-probe"), hs)
        expect(sent, exit: 0)
        let name = sent.fields["title"] as? String ?? ""
        XCTAssertEqual(name, "rapp-probe")
        for chat in [name, antiTitle] {
            let (_, hw) = anti(turns)
            expect(handle(AppRequest(verb: "wait", app: "antigravity", text: "Run it", chat: chat), hw), exit: 0)
            let (_, hr) = anti(turns)
            let r = handle(AppRequest(verb: "read", app: "antigravity", text: "Run it", chat: chat), hr)
            expect(r, exit: 0)
            XCTAssertEqual(r.fields["reply"] as? String, "Ran it.")
        }
        let (_, hl) = anti(turns)
        let ls = handle(AppRequest(verb: "ls"), hl)
        let apps = ls.fields["apps"] as? [[String: Any]] ?? []
        XCTAssertEqual(apps.first { $0["id"] as? String == "antigravity-app" }?["chat"] as? String, "rapp-probe", ls.line)
    }

    func testSwitchedDetailShowsTheComparableName() {
        let d = FakeDriver(.anti, title: "other - sotvault - A...", turns: [(mine: true, paragraphs: ["Run it"])])
        let h = FakeAppHost()
        h.add("antigravity-app", version: "2.40.0", d)
        let r = handle(AppRequest(verb: "read", app: "antigravity", text: "Run it", chat: "rapp-probe"), h)
        expect(r, exit: 15, error: "switched")
        XCTAssertTrue((r.fields["detail"] as? String ?? "").contains("「other」"), r.line)
    }
    // MARK: - clear, key, peek

    private func clear(left: String? = nil, leftTitle: String? = nil) -> AppRequest {
        AppRequest(verb: "clear", app: "claude", chat: "Weekend plan", left: left, leftTitle: leftTitle)
    }

    private func key(_ keys: [String]?, left: String? = nil, expect: String? = nil) -> AppRequest {
        AppRequest(verb: "key", app: "claude", chat: "Weekend plan", keys: keys, left: left,
                   leftTitle: left == nil ? nil : "Weekend plan", expect: expect)
    }

    private func peek(left: String? = nil) -> AppRequest {
        AppRequest(verb: "peek", app: "claude", chat: "Weekend plan", left: left, leftTitle: left == nil ? nil : "Weekend plan")
    }

    func testClearReplyCarriesTitleCharsAndTheClearedText() {
        let d = claude(input: "Pack the")
        let r = handle(clear(left: "Pack the", leftTitle: "Weekend plan"), host(claude: d))
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["title"] as? String, "Weekend plan", r.line)
        XCTAssertEqual(r.fields["already"] as? Bool, false, r.line)
        XCTAssertEqual(r.fields["chars"] as? Int, 8, r.line)
        XCTAssertEqual(r.fields["cleared"] as? String, "Pack the", r.line)
        XCTAssertEqual(r.fields["boxEnd"] as? String, "empty", r.line)
        XCTAssertNil(r.fields["boxLeft"], r.line)
        XCTAssertEqual(r.fields["restored"] as? Bool, false, r.line)
        XCTAssertEqual(d.input, "")
    }

    func testClearOfAnEmptyBoxSaysAlready() {
        let d = claude()
        let r = handle(clear(), host(claude: d))
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["already"] as? Bool, true, r.line)
        XCTAssertEqual(r.fields["chars"] as? Int, 0, r.line)
        XCTAssertEqual(r.fields["cleared"] as? String, "", r.line)
        XCTAssertEqual(d.calls, [])
    }

    func testWordsThatAreNotHostsAre2NotMine() {
        for req in [clear(), key(["delete"]), key(["enter"], expect: "draft"), peek()] {
            let d = claude(input: "draft")
            let r = handle(req, host(claude: d))
            expect(r, exit: 2, error: "not_mine")
            XCTAssertEqual(r.fields["boxEnd"] as? String, "other", r.line)
            XCTAssertNil(r.fields["boxLeft"], r.line)
            XCTAssertEqual(d.input, "draft", r.line)
        }
    }

    func testLeftWithoutLeftTitleIsNoLeft() {
        let d = claude(input: "Pack the")
        let r = handle(clear(left: "Pack the"), host(claude: d))
        expect(r, exit: 2, error: "not_mine")
        XCTAssertEqual(d.input, "Pack the")
    }

    func testKeyReplyCarriesPressedTheBoxAndWhetherItIsHosts() {
        let d = claude(input: "Pack the tent")
        let r = handle(key(["delete", "delete"], left: "Pack the tent"), host(claude: d))
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["keysPressed"] as? Int, 2, r.line)
        XCTAssertEqual(r.fields["boxBefore"] as? String, "Pack the tent", r.line)
        XCTAssertEqual(r.fields["box"] as? String, "Pack the te", r.line)
        XCTAssertEqual(r.fields["boxChars"] as? Int, 11, r.line)
        XCTAssertEqual(r.fields["boxMine"] as? Bool, true, r.line)
        XCTAssertEqual(r.fields["boxEnd"] as? String, "mine", r.line)
        XCTAssertEqual(r.fields["boxLeft"] as? String, "Pack the te", r.line)
        XCTAssertEqual(r.fields["boxChanged"] as? Bool, false, r.line)
        XCTAssertEqual(r.fields["title"] as? String, "Weekend plan", r.line)
        XCTAssertEqual(r.fields["restored"] as? Bool, false, r.line)
        XCTAssertNil(r.fields["sent"], r.line)
    }

    /// Final review I3: Esc on someone's words is not pressed, as delete is not.
    func testEscOnSomeonesWordsIs2AndPressesNothing() {
        let d = claude(input: "draft")
        d.escClears = true
        let r = handle(key(["esc"]), host(claude: d))
        expect(r, exit: 2, error: "not_mine")
        XCTAssertEqual(r.fields["keysPressed"] as? Int, 0, r.line)
        XCTAssertEqual(r.fields["boxEnd"] as? String, "other", r.line)
        XCTAssertEqual(r.fields["title"] as? String, "Weekend plan", r.line)
        XCTAssertEqual(d.calls, [], r.line)
        XCTAssertEqual(d.input, "draft", r.line)
    }

    func testBadKeysAre2AndTouchNothing() {
        for req in [key(["tab"]), key(Array(repeating: "delete", count: 21)), key(["enter", "delete"]),
                    key(["enter"], left: "Pack the tent"), key(nil)] {
            let d = claude(input: "Pack the tent")
            let r = handle(req, host(claude: d))
            expect(r, exit: 2, error: "usage")
            XCTAssertEqual(r.fields["keysPressed"] as? Int, 0, r.line)
            XCTAssertEqual(d.calls, [], r.line)
            XCTAssertEqual(d.snapshots, 0, r.line)
        }
        XCTAssertEqual(handle(key(["enter"], left: "Pack the tent"), host(claude: claude())).fields["detail"] as? String,
                       "按回车要带上东家看过的字")
        XCTAssertEqual(handle(key(nil), host(claude: claude())).fields["detail"] as? String, "少了 keys")
        XCTAssertEqual(handle(key(["tab"]), host(claude: claude())).fields["detail"] as? String, "只能按 delete、enter、esc")
    }

    func testKeyStoppedBySomeoneIs10AndSaysHowManyWerePressed() {
        let d = claude(input: "Pack the tent")
        let h = host(claude: d)
        h.onPause = { _ in d.idle = [0] }   // someone touches the Mac right after the first key
        let r = handle(key(["delete", "delete"], left: "Pack the tent"), h)
        expect(r, exit: 10, error: "human")
        XCTAssertEqual(r.fields["keysPressed"] as? Int, 1, r.line)
        XCTAssertEqual(r.fields["leftOurText"] as? Bool, false, r.line)
        XCTAssertEqual(r.fields["boxEnd"] as? String, "mine", r.line)
        XCTAssertEqual(r.fields["boxLeft"] as? String, "Pack the ten", r.line)
    }

    func testKeyFocusFailureIs13WithStepFocus() {
        let d = claude(input: "Pack the tent")
        d.focusFails = true
        let r = handle(key(["delete"], left: "Pack the tent"), host(claude: d))
        expect(r, exit: 13, error: "step")
        XCTAssertEqual(r.fields["step"] as? String, "focus", r.line)
        XCTAssertEqual(r.fields["pressed"] as? Bool, false, r.line)
        XCTAssertEqual(r.fields["keysPressed"] as? Int, 0, r.line)
        XCTAssertEqual(r.fields["check"] as? String, "rejected", r.line)
    }

    func testEnterThatWentCarriesSentAndWasMinimized() {
        let d = claude(input: "Pack the tent")
        d.isMinimized = true
        let r = handle(key(["enter"], left: "Pack the tent", expect: "Pack the tent"), host(claude: d))
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["sent"] as? Bool, true, r.line)
        XCTAssertEqual(r.fields["wasMinimized"] as? Bool, true, r.line)
        XCTAssertEqual(r.fields["restored"] as? Bool, true, r.line)
        XCTAssertEqual(r.fields["keysPressed"] as? Int, 1, r.line)
        XCTAssertEqual(r.fields["boxBefore"] as? String, "Pack the tent", r.line)
        XCTAssertEqual(r.fields["box"] as? String, "", r.line)
        XCTAssertEqual(r.fields["boxChars"] as? Int, 0, r.line)
        XCTAssertEqual(r.fields["boxMine"] as? Bool, false, r.line)
        XCTAssertEqual(r.fields["boxEnd"] as? String, "empty", r.line)
        XCTAssertEqual(d.calls.last, .minimize)
        XCTAssertTrue(d.isMinimized)
        XCTAssertEqual(d.turns.last?.paragraphs, ["Pack the tent"])
    }

    func testEnterUnconfirmedIs13WithPressed() {
        let d = claude(input: "Pack the tent")
        d.pressAddsTurn = false; d.pressClearsBox = false
        let r = handle(key(["enter"], left: "Pack the tent", expect: "Pack the tent"), host(claude: d))
        expect(r, exit: 13, error: "step")
        XCTAssertEqual(r.fields["step"] as? String, "send", r.line)
        XCTAssertEqual(r.fields["pressed"] as? Bool, true, r.line)
        XCTAssertEqual(r.fields["keysPressed"] as? Int, 1, r.line)
        XCTAssertEqual(r.fields["boxEnd"] as? String, "mine", r.line)
        XCTAssertEqual(d.calls.filter { $0 == .press }.count, 1)
    }

    func testChangedBoxIs2Changed() {
        let d = claude(input: "Pack the tents")
        let r = handle(key(["enter"], left: "Pack the tents", expect: "Pack the tent"), host(claude: d))
        expect(r, exit: 2, error: "changed")
        XCTAssertEqual(r.fields["keysPressed"] as? Int, 0, r.line)
        XCTAssertFalse(d.calls.contains(.press))
        XCTAssertEqual(d.input, "Pack the tents")
    }

    func testPeekCarriesTheBox() {
        let d = claude(input: "Pack the")
        let r = handle(peek(left: "Pack the"), host(claude: d))
        expect(r, exit: 0)
        XCTAssertEqual(r.fields["box"] as? String, "Pack the", r.line)
        XCTAssertEqual(r.fields["boxMine"] as? Bool, true, r.line)
        XCTAssertEqual(r.fields["title"] as? String, "Weekend plan", r.line)
        XCTAssertEqual(r.fields["restored"] as? Bool, false, r.line)
        XCTAssertNil(r.fields["keysPressed"], r.line)
        XCTAssertEqual(d.calls, [])
    }

    func testBusyAppSaysWhatItWaitsFor() {
        for (req, again) in [(clear(left: "Pack the", leftTitle: "Weekend plan"), "清"), (key(["esc"]), "按"), (peek(left: "Pack the"), "按")] {
            let d = claude(input: "Pack the")
            d.busy = true
            let r = handle(req, host(claude: d))
            expect(r, exit: 11, error: "busy")
            XCTAssertEqual(r.fields["detail"] as? String, "Claude 正在回答，等它说完再" + again, r.line)
            XCTAssertEqual(d.calls, [], r.line)
        }
    }

    func testWrongChatIs14AndMinimizesWhatItRestored() {
        let d = claude(input: "Pack the")
        d.isMinimized = true
        let r = handle(AppRequest(verb: "clear", app: "claude", chat: "Budget", left: "Pack the", leftTitle: "Budget"), host(claude: d))
        expect(r, exit: 14, error: "chat")
        XCTAssertEqual(r.fields["restored"] as? Bool, true, r.line)
        XCTAssertEqual(r.fields["pressed"] as? Bool, false, r.line)
        XCTAssertEqual(d.calls, [.restore, .minimize])
    }

    func testFailedSendCarriesBoxLeftAndTitle() {
        let late = claude()
        let lateHost = host(claude: late)
        late.afterCall = { [unowned late] call in if call == .setValue("Pack the tent") { late.frontmost = [true]; late.idle = [2] } }
        let r = handle(send(), lateHost)
        expect(r, exit: 10, error: "human")
        XCTAssertEqual(r.fields["boxEnd"] as? String, "mine", r.line)
        XCTAssertEqual(r.fields["boxLeft"] as? String, "Pack the tent", r.line)
        XCTAssertEqual(r.fields["title"] as? String, "Weekend plan", r.line)
    }

    func testSendWithLeftClearsThenSends() {
        let d = claude(input: "Pack the")
        let req = AppRequest(verb: "send", app: "claude", text: "Pack the tent", chat: "Weekend plan",
                             left: "Pack the", leftTitle: "Weekend plan")
        let r = handle(req, host(claude: d))
        expect(r, exit: 0)
        XCTAssertEqual(d.calls, [.setValue(""), .setValue("Pack the tent"), .press])
        XCTAssertEqual(r.fields["boxEnd"] as? String, "empty", r.line)
        XCTAssertEqual(r.fields["title"] as? String, "Weekend plan", r.line)
    }

    func testClearKeyAndPeekTakeTheLock() {
        for req in [clear(left: "Pack the", leftTitle: "Weekend plan"), key(["delete"], left: "Pack the"), peek(left: "Pack the")] {
            let d = claude(input: "Pack the")
            let h = host(claude: d)
            expect(handle(req, h), exit: 0)
            XCTAssertEqual(h.exclusiveCount, 1, req.verb)
            XCTAssertTrue(h.pauses.allSatisfy(\.locked), req.verb)

            let refused = claude(input: "Pack the")
            let hr = host(claude: refused)
            hr.refuseLock = { _ in true }
            let r = handle(req, hr)
            expect(r, exit: 3, error: "lock")
            XCTAssertEqual(r.fields["retryable"] as? Bool, true, r.line)
            XCTAssertEqual(r.fields["restored"] as? Bool, false, r.line)
            XCTAssertEqual(refused.calls, [], r.line)
        }
    }

    func testUnknownVerbNamesAllSeven() {
        let c = claude()
        let r = handle(AppRequest(verb: "sned", app: "claude", text: "hi", chat: "weekend"), host(claude: c))
        expect(r, exit: 2, error: "usage")
        XCTAssertEqual(r.fields["detail"] as? String, "不认识「sned」，只能是 ls、send、wait、read、clear、key、peek")
    }

    func testClearAndPeekNeedOnlyAppAndChat() {
        for req in [AppRequest(verb: "clear", app: "claude"), AppRequest(verb: "peek", chat: "Weekend plan")] {
            let d = claude()
            let r = handle(req, host(claude: d))
            expect(r, exit: 2, error: "usage")
            XCTAssertEqual(d.snapshots, 0)
        }
        XCTAssertEqual(handle(AppRequest(verb: "clear", app: "claude"), host(claude: claude())).fields["detail"] as? String, "少了 chat")
    }
}
