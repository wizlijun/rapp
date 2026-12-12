import XCTest
@testable import RappCore

/// 假执行器：拿假控件树当状态，记下对它做过什么。
private final class FakeDriver: AppDriver {
    let app: String
    var title = "随便聊聊"
    var turns: [FakeTurn] = [(true, ["早"]), (false, ["早上好"])]
    var input = ""
    var inputLabel: String?
    var noWindow = false
    var isMinimized = false
    var appBusy = false
    /// app 自己还在出字（和 `appBusy` 的「有人在用」不是一回事）。
    var replying = false
    var idle: Double = 600
    var calls: [String] = []

    var writeIgnored = false
    var writeDropsEmoji = false
    /// 激活过才收得进字。
    var typeNeedsActivation = false
    var clearFails = false
    /// 按了发送：框空了，对话里没多出消息。
    var sendSwallows = false
    /// 按了发送：什么都没发生。
    var sendDead = false
    var titleAfterWrite: String?
    /// 写完以后人动了这个 app，框里多了他打的字。
    var humanTypesAfterWrite: String?
    private var activated = false
    /// 激活前打的字排着队，激活那一下才落进框里。
    var typingQueuedUntilActivation = false
    private var queued = ""
    var humanArrivesOnActivation = false
    /// 发送按钮改了名字。
    var sendRenamed = false
    /// 写完以后、按发送前核对之前，界面变一下。只用于 setValue 类的 app。
    var beforePress: (() -> Void)?

    init(_ app: String = "claude-desktop") {
        self.app = app
        if app == "antigravity-app" { title = "编出来的会话" }
    }

    func window() -> UINode? {
        if noWindow { return nil }
        var window = app == "antigravity-app"
            ? antiWindow(title: title, turns: turns, input: input)
            : claudeWindow(title: title, turns: turns, busy: replying, input: input)
        if let inputLabel {
            let at = window.children.firstIndex { $0.role == "AXTextArea" }!
            window.children[at].name = inputLabel
        }
        if sendRenamed, let at = window.children.firstIndex(where: { $0.name == "Send message" }) {
            window.children[at].name = "换了名字的按钮"
        }
        return window
    }

    private func role(at path: [Int]) -> String? {
        window().flatMap { node(at: path, in: $0) }?.role
    }

    func restore() { calls.append("restore"); isMinimized = false }
    func activateAndReturn() {
        calls.append("activate")
        activated = true
        if !queued.isEmpty { input = queued; queued = "" }
        if humanArrivesOnActivation { appBusy = true }
    }
    func humanUsingApp() -> Bool {
        if calls.contains("setValue"), let change = beforePress { beforePress = nil; change() }
        return appBusy
    }
    func humanIdleSeconds() -> Double { idle }
    func pause(_ seconds: Double) {}

    private func write(_ text: String, at path: [Int]) {
        XCTAssertEqual(role(at: path), "AXTextArea")
        if typingQueuedUntilActivation, !activated { queued = text; return }
        if !writeIgnored, !typeNeedsActivation || activated {
            input = writeDropsEmoji ? String(text.unicodeScalars.filter { $0.value <= 0xFFFF }.map(Character.init)) : text
        }
        if let titleAfterWrite { title = titleAfterWrite }
        if let more = humanTypesAfterWrite { input += more; appBusy = true }
    }

    func setValue(_ text: String, at path: [Int]) { calls.append("setValue"); write(text, at: path) }
    func type(_ text: String, at path: [Int]) { calls.append("type"); write(text, at: path) }

    func press(at path: [Int]) {
        calls.append("press")
        XCTAssertEqual(window().flatMap { node(at: path, in: $0) }?.name, "Send message")
        if sendDead { return }
        if !sendSwallows { turns.append((true, input.split(separator: "\n").map(String.init))) }
        input = ""
    }

    func minimize() { calls.append("minimize"); isMinimized = true }

    func clear(at path: [Int]) {
        calls.append("clear")
        XCTAssertEqual(role(at: path), "AXTextArea")
        if !clearFails { input = "" }
    }
}

final class AppSendTests: XCTestCase {
    private func profile(_ id: String) throws -> AppProfile {
        let url = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("gui/assets/app_actions.json")
        return try XCTUnwrap(AppProfile.decodeAll(Data(contentsOf: url)).first { $0.id == id })
    }

    private func send(_ text: String = "帮我看看", chat: String? = nil, to driver: FakeDriver) throws -> SendOutcome {
        performSend(text, chat: chat ?? driver.title, profile: try profile(driver.app), driver: driver)
    }

    private func assertFailed(_ outcome: SendOutcome, _ step: SendStep, _ result: CheckResult,
                              detail: String = "", line: UInt = #line) {
        guard case .failed(let gotStep, let gotResult, let gotDetail) = outcome else {
            return XCTFail("\(outcome)", line: line)
        }
        XCTAssertEqual(gotStep, step, gotDetail, line: line)
        XCTAssertEqual(gotResult, result, gotDetail, line: line)
        XCTAssertFalse(gotDetail.isEmpty, line: line)
        if !detail.isEmpty { XCTAssertTrue(gotDetail.contains(detail), gotDetail, line: line) }
    }

    func testHappyPathClaude() throws {
        let driver = FakeDriver()
        driver.input = "\n" // Claude 的空框读出来是一个换行
        XCTAssertEqual(try send("第一行\n第二行", to: driver), .sent(title: "随便聊聊", wasMinimized: false))
        XCTAssertEqual(driver.calls, ["setValue", "press"])
    }

    func testMultilineToAntigravityNeverTouchesApp() throws {
        let driver = FakeDriver("antigravity-app")
        driver.isMinimized = true
        assertFailed(try send("一\n二", to: driver), .text, .rejected)
        XCTAssertEqual(driver.calls, [])
    }

    func testNoWindow() throws {
        let driver = FakeDriver()
        driver.noWindow = true
        assertFailed(try send(to: driver), .window, .rejected)
        XCTAssertEqual(driver.calls, [])
    }

    func testHumanUsingAppIsBusy() throws {
        let driver = FakeDriver()
        driver.appBusy = true
        XCTAssertEqual(try send(to: driver), .humanBusy)
        XCTAssertEqual(driver.calls, [])
    }

    func testWrongChatWritesNothing() throws {
        let driver = FakeDriver()
        assertFailed(try send(chat: "别的对话", to: driver), .chat, .rejected, detail: "随便聊聊")
        XCTAssertEqual(driver.calls, [])
    }

    func testBusyAppIsLeftAlone() throws {
        let driver = FakeDriver()
        driver.turns = [(true, ["早"])]
        driver.replying = true
        driver.input = "写了一半" // 在忙先于查草稿
        XCTAssertEqual(try send(to: driver), .appBusy)
        XCTAssertEqual(driver.calls, [])
        XCTAssertEqual(driver.input, "写了一半")
    }

    func testHalfTypedDraftIsLeftAlone() throws {
        let driver = FakeDriver()
        driver.input = "写了一半"
        XCTAssertEqual(try send(to: driver), .humanBusy)
        XCTAssertEqual(driver.calls, [])
        XCTAssertEqual(driver.input, "写了一半")
    }

    func testRenamedInputWritesNothing() throws {
        let driver = FakeDriver()
        driver.inputLabel = "换了名字"
        assertFailed(try send(to: driver), .input, .rejected)
        XCTAssertEqual(driver.calls, [])
    }

    func testMinimizedWithActiveHumanIsBusy() throws {
        let driver = FakeDriver()
        driver.isMinimized = true
        driver.idle = 59
        XCTAssertEqual(try send(to: driver), .humanBusy)
        XCTAssertEqual(driver.calls, [])
    }

    func testMinimizedAntigravityRestoresThenActivatesThenTypes() throws {
        let driver = FakeDriver("antigravity-app")
        driver.isMinimized = true
        XCTAssertEqual(try send(to: driver), .sent(title: "编出来的会话", wasMinimized: true))
        XCTAssertEqual(driver.calls, ["restore", "activate", "type", "press"])
    }

    func testTypingRetriesOnceAfterActivation() throws {
        let driver = FakeDriver("antigravity-app")
        driver.typeNeedsActivation = true
        XCTAssertEqual(try send(to: driver), .sent(title: "编出来的会话", wasMinimized: false))
        XCTAssertEqual(driver.calls, ["type", "activate", "type", "press"])
    }

    func testTypingDoesNotRetryWhileHumanIsAtTheDevice() throws {
        let driver = FakeDriver("antigravity-app")
        driver.typeNeedsActivation = true
        driver.idle = 5
        assertFailed(try send(to: driver), .write, .noEffect)
        XCTAssertEqual(driver.calls, ["type"])
    }

    func testTypingRetriesOnlyOnce() throws {
        let driver = FakeDriver("antigravity-app")
        driver.writeIgnored = true
        assertFailed(try send(to: driver), .write, .noEffect)
        XCTAssertEqual(driver.calls, ["type", "activate", "type"])
    }

    func testReadbackMismatchClearsAndNeverPresses() throws {
        let driver = FakeDriver()
        driver.writeDropsEmoji = true
        assertFailed(try send("好的👌", to: driver), .write, .noEffect)
        XCTAssertEqual(driver.calls, ["setValue", "clear"])
        XCTAssertEqual(driver.input, "")
    }

    func testClearThatFailsReportsPartial() throws {
        let driver = FakeDriver()
        driver.writeDropsEmoji = true
        driver.clearFails = true
        assertFailed(try send("好的👌", to: driver), .write, .partial, detail: "输入框里还有字")
        XCTAssertFalse(driver.calls.contains("press"))
    }

    func testClearThatFailsStopsBeforeRetyping() throws {
        let driver = FakeDriver("antigravity-app")
        driver.writeDropsEmoji = true // refusal 挡不住的丢字：这里拿它当打错字
        driver.clearFails = true
        driver.input = ""
        var lenient = try profile("antigravity-app")
        lenient.bmpOnly = false
        let outcome = performSend("好的👌", chat: driver.title, profile: lenient, driver: driver)
        assertFailed(outcome, .write, .partial, detail: "输入框里还有字")
        XCTAssertEqual(driver.calls, ["type", "clear"])
    }

    func testHumanTypingMidwayIsNeverClearedOrSent() throws {
        let driver = FakeDriver()
        driver.humanTypesAfterWrite = "我也在打"
        assertFailed(try send(to: driver), .write, .partial, detail: "有人")
        XCTAssertEqual(driver.calls, ["setValue"])
        XCTAssertEqual(driver.input, "帮我看看我也在打")
    }

    func testSendWithoutNewMessageIsUnverifiableAndNotRetried() throws {
        let driver = FakeDriver()
        driver.sendSwallows = true
        assertFailed(try send(to: driver), .send, .unverifiable)
        XCTAssertEqual(driver.calls, ["setValue", "press"])
    }

    func testSameWordsAsLastTimeStillNeedsANewMessage() throws {
        let driver = FakeDriver()
        driver.turns = [(true, ["继续"]), (false, ["好"])]
        driver.sendSwallows = true
        assertFailed(try send("继续", to: driver), .send, .unverifiable)
    }

    func testSendThatDoesNothingIsNoEffectAndNotRetried() throws {
        let driver = FakeDriver()
        driver.sendDead = true
        assertFailed(try send(to: driver), .send, .noEffect)
        XCTAssertEqual(driver.calls, ["setValue", "press"])
    }

    func testChatChangedBeforePressClears() throws {
        let driver = FakeDriver()
        driver.titleAfterWrite = "另一条"
        assertFailed(try send(chat: "随便", to: driver), .chat, .rejected, detail: "另一条")
        XCTAssertEqual(driver.calls, ["setValue", "clear"])
    }

    func testQueuedTypingLandingOnActivationIsCleared() throws {
        let driver = FakeDriver("antigravity-app")
        driver.typingQueuedUntilActivation = true
        assertFailed(try send(to: driver), .write, .noEffect, detail: "输入框已经清空")
        XCTAssertEqual(driver.calls, ["type", "activate", "clear"])
        XCTAssertEqual(driver.input, "")
    }

    func testHumanArrivingOnActivationKeepsTheBox() throws {
        let driver = FakeDriver("antigravity-app")
        driver.typingQueuedUntilActivation = true
        driver.humanArrivesOnActivation = true
        assertFailed(try send(to: driver), .write, .partial, detail: "有人")
        XCTAssertEqual(driver.calls, ["type", "activate"])
        XCTAssertEqual(driver.input, "帮我看看")
    }

    func testRenamedSendButtonClearsAndNeverRetypes() throws {
        let driver = FakeDriver("antigravity-app")
        driver.sendRenamed = true
        assertFailed(try send(to: driver), .send, .rejected, detail: "找不到发送按钮")
        XCTAssertEqual(driver.calls, ["type", "clear"])
        XCTAssertEqual(driver.input, "")
    }

    func testRenamedSendButtonWithStuckTextReportsPartial() throws {
        let driver = FakeDriver()
        driver.sendRenamed = true
        driver.clearFails = true
        assertFailed(try send(to: driver), .send, .partial, detail: "输入框里还有字")
        XCTAssertEqual(driver.calls, ["setValue", "clear"])
    }

    func testChatSwitchedBeforePressWithStuckTextIsPartial() throws {
        let driver = FakeDriver()
        driver.clearFails = true
        driver.beforePress = { driver.title = "另一条" }
        assertFailed(try send(to: driver), .chat, .partial, detail: "输入框里还有字")
        XCTAssertEqual(driver.calls, ["setValue", "clear"])
    }

    func testChatSwitchedToSomeoneElsesDraftLeavesIt() throws {
        let driver = FakeDriver()
        driver.beforePress = { driver.title = "另一条"; driver.input = "别人的草稿" }
        assertFailed(try send(to: driver), .chat, .partial, detail: "输入框里的字没动")
        XCTAssertEqual(driver.calls, ["setValue"])
        XCTAssertEqual(driver.input, "别人的草稿")
    }

    func testUnreadableInputBeforePressIsUnverifiable() throws {
        let driver = FakeDriver()
        driver.beforePress = { driver.inputLabel = "换了名字" }
        assertFailed(try send(to: driver), .send, .unverifiable, detail: "不知道里面还有没有字")
        XCTAssertEqual(driver.calls, ["setValue"])
    }

    func testTextChangedBeforePressClears() throws {
        let driver = FakeDriver()
        driver.beforePress = { driver.input = "被改过了" }
        assertFailed(try send(to: driver), .send, .rejected, detail: "输入框已经清空")
        XCTAssertEqual(driver.calls, ["setValue", "clear"])
    }

    func testSendButtonGoneBeforePressClears() throws {
        let driver = FakeDriver()
        driver.beforePress = { driver.sendRenamed = true }
        assertFailed(try send(to: driver), .send, .rejected, detail: "输入框已经清空")
        XCTAssertEqual(driver.calls, ["setValue", "clear"])
    }
}
