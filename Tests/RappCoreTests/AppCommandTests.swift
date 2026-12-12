import XCTest
@testable import RappCore

private final class FakeDevice: AppDevice {
    var trusted = true
    var screenLocked = false
    var drivers: [String: FakeDriver] = [:]
    var clock: TimeInterval = 100
    /// 现在是不是在 `exclusive` 里面。
    var held = false
    var locks: [String] = []

    func status(_ profile: AppProfile) -> AppStatus {
        AppStatus(running: drivers[profile.id] != nil, version: drivers[profile.id] == nil ? nil : "9.9")
    }
    func driver(_ profile: AppProfile) -> AppDriver? { drivers[profile.id] }
    func now() -> TimeInterval { clock }
    func exclusive<T>(_ profile: AppProfile, _ body: () -> T) -> T {
        locks.append(profile.id)
        held = true
        defer { held = false }
        return body()
    }
}

final class AppCommandTests: XCTestCase {
    private var profiles: [AppProfile] = []
    private var device = FakeDevice()

    override func setUpWithError() throws {
        let url = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("gui/assets/app_actions.json")
        profiles = try AppProfile.decodeAll(Data(contentsOf: url))
        device = FakeDevice()
    }

    /// 装一个正在运行的假 app，对话里是「问」和「答」。
    private func app(_ id: String = "claude-desktop") -> FakeDriver {
        let driver = FakeDriver(id)
        driver.turns = [(true, ["问"]), (false, ["答"])]
        driver.onPause = { [device] in device.clock += $0 }
        device.drivers[id] = driver
        return driver
    }

    private func run(_ verb: String, app: String? = "claude", text: String? = "问", chat: String? = "随便聊聊",
                     timeout: Double? = nil, minimizeAfter: Bool? = nil) -> AppReply {
        runAppRequest(AppRequest(verb: verb, app: app, text: text, chat: chat, timeout: timeout,
                                 minimizeAfter: minimizeAfter), profiles: profiles, device: device)
    }

    private func assertError(_ reply: AppReply, _ error: String, _ exit: Int32, line: UInt = #line) {
        XCTAssertEqual(reply.fields["ok"] as? Bool, false, reply.line, line: line)
        XCTAssertEqual(reply.fields["error"] as? String, error, reply.line, line: line)
        XCTAssertEqual(reply.exit, exit, reply.line, line: line)
        XCTAssertFalse((reply.fields["detail"] as? String ?? "").isEmpty, reply.line, line: line)
        XCTAssertNil(reply.fields["reply"], line: line)
    }

    private func assertOK(_ reply: AppReply, line: UInt = #line) {
        XCTAssertEqual(reply.fields["ok"] as? Bool, true, reply.line, line: line)
        XCTAssertEqual(reply.exit, 0, reply.line, line: line)
        XCTAssertEqual(reply.line, jsonLine(reply.fields), line: line)
    }

    func testListShowsEveryProfileWithoutRestoring() throws {
        let claude = app()
        claude.isMinimized = true
        claude.replying = true
        let anti = app("antigravity-app")
        anti.title = ""
        let reply = run("ls", app: nil, text: nil, chat: nil)
        assertOK(reply)
        let apps = try XCTUnwrap(reply.fields["apps"] as? [[String: Any]])
        XCTAssertEqual(apps.map { $0["id"] as? String }, profiles.map(\.id))
        let byID = Dictionary(uniqueKeysWithValues: apps.map { ($0["id"] as! String, $0) })
        let first = try XCTUnwrap(byID["claude-desktop"])
        XCTAssertEqual(Set(first.keys), ["id", "name", "running", "version", "tested", "chat", "minimized", "busy"])
        XCTAssertEqual(first["running"] as? Bool, true)
        XCTAssertEqual(first["version"] as? String, "9.9")
        XCTAssertEqual(first["chat"] as? String, "随便聊聊")
        XCTAssertEqual(first["minimized"] as? Bool, true)
        XCTAssertEqual(first["busy"] as? Bool, true)
        XCTAssertEqual(byID["antigravity-app"]?["chat"] as? String, "")
        let grok = try XCTUnwrap(byID["grok-bot"])
        XCTAssertEqual(grok["running"] as? Bool, false)
        XCTAssertEqual(grok["chat"] as? String, "")
        XCTAssertEqual(grok["minimized"] as? Bool, false)
        XCTAssertEqual(claude.calls + anti.calls, [])
    }

    func testUnknownAppIs12() {
        assertError(run("send", app: "gpt"), "no_recipe", 12)
    }

    func testBadRequestIs2() {
        _ = app()
        assertError(run("close"), "usage", 2)
        assertError(run("send", app: nil), "usage", 2)
        assertError(run("send", text: nil), "usage", 2)
        assertError(run("wait", chat: nil), "usage", 2)
        assertError(run("read", chat: " "), "usage", 2)
        for verb in ["send", "wait", "read"] {
            assertError(run(verb, text: " \n "), "usage", 2)
            assertError(run(verb, text: ""), "usage", 2)
        }
    }

    func testNotTrustedAndLockedAre3() {
        let driver = app()
        device.trusted = false
        for verb in ["send", "wait", "read"] { assertError(run(verb), "permission", 3) }
        device.trusted = true
        device.screenLocked = true
        for verb in ["send", "wait", "read"] { assertError(run(verb), "locked", 3) }
        XCTAssertEqual(driver.calls, [])
    }

    func testNotRunningIs1() {
        for verb in ["send", "wait", "read"] { assertError(run(verb), "not_running", 1) }
        app().noWindow = true
        for verb in ["send", "wait", "read"] { assertError(run(verb), "no_window", 1) }
    }

    func testSendReportsTitleAndWasMinimized() {
        let driver = app()
        driver.isMinimized = true
        let reply = run("send", text: "帮我看看")
        assertOK(reply)
        XCTAssertEqual(reply.fields["id"] as? String, "claude-desktop")
        XCTAssertEqual(reply.fields["title"] as? String, "随便聊聊")
        XCTAssertEqual(reply.fields["wasMinimized"] as? Bool, true)
        XCTAssertEqual(reply.fields["version"] as? String, "9.9")
        XCTAssertEqual(reply.fields["tested"] as? String, profiles.first { $0.id == "claude-desktop" }?.tested)
        // 发出去了就留着窗口，取完结果才最小化回去。
        XCTAssertEqual(driver.calls, ["restore", "setValue", "press"])
    }

    func testFailedSendMinimizesBackWhatItRestored() {
        let wrongChat = app()
        wrongChat.isMinimized = true
        assertError(run("send", chat: "别的"), "chat", 14)
        XCTAssertEqual(wrongChat.calls, ["restore", "minimize"])

        let busy = app()
        busy.isMinimized = true
        busy.replying = true
        assertError(run("send"), "busy", 11)
        XCTAssertEqual(busy.calls, ["restore", "minimize"])

        let draft = app()
        draft.isMinimized = true
        draft.input = "写了一半"
        assertError(run("send"), "human", 10)
        XCTAssertEqual(draft.calls, ["restore", "minimize"])

        // 还原以后有人上手了，窗口留给他。
        let arrived = app("antigravity-app")
        arrived.isMinimized = true
        arrived.humanArrivesOnActivation = true
        arrived.writeIgnored = true
        XCTAssertNotEqual(run("send", app: "antigravity", chat: "编出来的").exit, 0)
        XCTAssertFalse(arrived.calls.contains("minimize"))

        // 本来就没最小化的，失败了也不去动它。
        let open = app()
        assertError(run("send", chat: "别的"), "chat", 14)
        XCTAssertEqual(open.calls, [])
    }

    func testSendErrorsMapToExitCodes() {
        app().appBusy = true
        assertError(run("send"), "human", 10)
        app().replying = true
        assertError(run("send"), "busy", 11)
        _ = app("antigravity-app")
        assertError(run("send", app: "antigravity", text: "一\n二", chat: "编出来的"), "usage", 2)
        _ = app()
        assertError(run("send", chat: "别的"), "chat", 14)
        app().writeIgnored = true
        let step = run("send")
        assertError(step, "step", 13)
        XCTAssertEqual(step.fields["step"] as? String, "write")
        XCTAssertEqual(step.fields["result"] as? String, "疑似没生效")
    }

    func testWaitReturnsReplyWhenDone() {
        let driver = app()
        driver.replying = true
        driver.onPause = { [device] in
            device.clock += $0
            if device.clock >= 106 { driver.replying = false }
        }
        let reply = run("wait")
        assertOK(reply)
        XCTAssertEqual(reply.fields["state"] as? String, "done")
        XCTAssertEqual(reply.fields["reply"] as? String, "答")
        XCTAssertEqual(reply.fields["restored"] as? Bool, false)
        XCTAssertEqual(device.clock, 109, accuracy: 0.01)

        // Grok Bot 只能说收到了。
        _ = app("grok-bot")
        let received = run("wait", app: "grok", chat: "test")
        assertOK(received)
        XCTAssertEqual(received.fields["state"] as? String, "received")
        XCTAssertEqual(received.fields["reply"] as? String, "答")
    }

    func testWaitTimesOutAs16() {
        app().replying = true
        assertError(run("wait", timeout: 6), "timeout", 16)
        XCTAssertEqual(device.clock, 106, accuracy: 0.01)
        device.clock = 0
        assertError(run("wait"), "timeout", 16)
        XCTAssertEqual(device.clock, 600, accuracy: 0.01)
    }

    func testWaitWhoseWindowIsGoneIs1() {
        let driver = app()
        driver.replying = true
        driver.onPause = { [device] in
            device.clock += $0
            driver.noWindow = true
        }
        assertError(run("wait", timeout: 6), "no_window", 1)
    }

    func testWaitGivesUpAfterFiveMissingWindows() {
        let driver = app()
        driver.replying = true
        driver.onPause = { [device] in
            device.clock += $0
            driver.noWindow = true
        }
        assertError(run("wait"), "no_window", 1)
        XCTAssertEqual(device.clock, 107.5, accuracy: 0.01)

        // 缺四次又回来的不算，重新数。
        let blinking = app()
        blinking.replying = true
        device.clock = 100
        var pauses = 0
        blinking.onPause = { [device] in
            device.clock += $0
            pauses += 1
            blinking.noWindow = pauses % 5 != 0
            if pauses == 12 { blinking.replying = false; blinking.noWindow = false }
        }
        assertOK(run("wait"))
    }

    func testFailureAfterRestoringSaysSo() {
        func minimized() -> FakeDriver {
            let driver = app()
            driver.isMinimized = true
            return driver
        }
        func assertRestored(_ reply: AppReply, _ error: String, _ exit: Int32, line: UInt = #line) {
            assertError(reply, error, exit, line: line)
            XCTAssertEqual(reply.fields["restored"] as? Bool, true, reply.line, line: line)
            XCTAssertEqual(reply.line, jsonLine(reply.fields), line: line)
        }
        for verb in ["wait", "read"] {
            _ = minimized()
            assertRestored(run(verb, chat: "别的"), "switched", 15)
            minimized().turns.append((true, ["别人插的话"]))
            assertRestored(run(verb), "foreign", 15)
            minimized().replying = true
            assertRestored(run(verb, timeout: 6), "timeout", 16)
        }
        _ = minimized()
        assertRestored(run("read", text: "没发过"), "step", 13)
        let gone = minimized()
        gone.onPause = { [device] in
            device.clock += $0
            gone.noWindow = true
        }
        gone.replying = true
        assertRestored(run("wait"), "no_window", 1)

        // 没还原过的失败不带这一项。
        _ = app()
        XCTAssertNil(run("read", chat: "别的").fields["restored"])
        XCTAssertNil(run("wait", chat: "别的").fields["restored"])
    }

    func testReadWhileBusyGivesNoText() {
        app().replying = true
        assertError(run("read"), "timeout", 16)
    }

    func testReadWithoutReplyOrMessage() {
        app().turns = [(true, ["问"])]
        assertError(run("read"), "timeout", 16)
        _ = app()
        let missing = run("read", text: "没发过")
        assertError(missing, "step", 13)
        XCTAssertEqual(missing.fields["result"] as? String, "无法核实")
        app().title = ""
        assertError(run("read"), "step", 13)
    }

    func testReadMinimizesWhenAsked() {
        let plain = app()
        let reply = run("read")
        assertOK(reply)
        XCTAssertEqual(reply.fields["reply"] as? String, "答")
        XCTAssertEqual(plain.calls, [])

        let asked = app()
        assertOK(run("read", minimizeAfter: true))
        XCTAssertEqual(asked.calls, ["minimize"])

        let minimized = app()
        minimized.isMinimized = true
        assertOK(run("read"))
        XCTAssertEqual(minimized.calls, ["restore", "minimize"])

        let inUse = app()
        inUse.appBusy = true
        assertOK(run("read", minimizeAfter: true))
        XCTAssertEqual(inUse.calls, [])
    }

    func testReadOfMinimizedWindowWithActiveHumanIs10() {
        let driver = app()
        driver.isMinimized = true
        driver.idle = 59
        assertError(run("read"), "human", 10)
        assertError(run("wait"), "human", 10)
        XCTAssertEqual(driver.calls, [])
    }

    func testRestoreActivatesAndWaitsForTheTitle() {
        let driver = app("antigravity-app")
        driver.isMinimized = true
        driver.title = ""
        var pauses: [Double] = []
        driver.onPause = { [device] in
            pauses.append($0)
            device.clock += $0
            if pauses.count == 2 { driver.title = "编出来的会话" }
        }
        assertOK(run("read", app: "antigravity", chat: "编出来的"))
        XCTAssertEqual(driver.calls, ["restore", "activate", "minimize"])
        XCTAssertEqual(pauses, [1, 1])
    }

    func testForeignAndSwitchedAre15() {
        let driver = app()
        for verb in ["wait", "read"] {
            assertError(run(verb, chat: "别的"), "switched", 15)
        }
        driver.turns.append((true, ["别人插的话"]))
        for verb in ["wait", "read"] {
            assertError(run(verb), "foreign", 15)
        }
    }

    func testLockCoversSendAndReadButOnlyRestoreOfWait() {
        let driver = app()
        var heldAtPause: [Bool] = []
        driver.onPause = { [device] in
            heldAtPause.append(device.held)
            device.clock += $0
        }
        assertOK(run("send", text: "帮我看看"))
        XCTAssertFalse(heldAtPause.isEmpty)
        XCTAssertFalse(heldAtPause.contains(false))

        heldAtPause = []
        driver.isMinimized = true
        driver.title = ""
        driver.turns = [(true, ["问"]), (false, ["答"])]
        // 还原后第 1 秒对话名回来。
        driver.onPause = { [device] in
            heldAtPause.append(device.held)
            device.clock += $0
            driver.title = "随便聊聊"
        }
        assertOK(run("wait"))
        XCTAssertEqual(heldAtPause.first, true)
        XCTAssertFalse(heldAtPause.dropFirst().isEmpty)
        XCTAssertFalse(heldAtPause.dropFirst().contains(true))

        let before = device.locks.count
        assertOK(run("read"))
        _ = run("ls", app: nil, text: nil, chat: nil)
        XCTAssertEqual(device.locks.count, before + 1)
    }
}
