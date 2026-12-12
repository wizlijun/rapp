import XCTest
@testable import RappCore

// performSend against the fake driver (AppFixtures.swift). Every test checks the exact list of actions.
final class AppSendTests: XCTestCase {
    private let history: [FakeTurn] = [(mine: true, paragraphs: ["Where do we camp?"]), (mine: false, paragraphs: ["By the lake."])]
    private let antiTitle = "rapp-probe - sotvault - A..."

    private func claude(input: String = "") -> FakeDriver { FakeDriver(.claude, title: "Weekend plan", turns: history, input: input) }
    private func anti() -> FakeDriver { FakeDriver(.anti, title: antiTitle, turns: history) }

    // MARK: - Sending

    func testClaudeSendsWithOneSetValueAndOnePress() throws {
        let d = claude()
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "Weekend plan"))
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .press])
        XCTAssertEqual(d.turns.last?.paragraphs, ["Pack the tent"])
    }

    func testGrokSendsWithOneSetValueAndOnePress() throws {
        let d = FakeDriver(.grok, title: "test", turns: history)
        let r = performSend("Two lines\nof text", chat: "test", profile: try grokProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "test"))
        XCTAssertEqual(d.calls, [.setValue("Two lines\nof text"), .press])
    }

    func testAntigravitySendsByFocusTypePress() throws {
        let d = anti()
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: antiTitle))
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe again"), .press])
    }

    func testAntigravityMultilineOrEmojiTouchesNothing() throws {
        for text in ["first line\nsecond line", "done 👍"] {
            let d = anti()
            let r = performSend(text, chat: "rapp-probe", profile: try antiProfile(), driver: d)
            guard case .failed(.text, .rejected, _) = r else { return XCTFail("\(text): \(r)") }
            XCTAssertEqual(d.calls, [], text)
            XCTAssertEqual(d.snapshots, 0, text)
        }
    }

    // MARK: - Antigravity's box is read from its children

    func testAntigravityStaleValueWithAnEmptyBoxSendsNormally() throws {
        let d = anti()
        d.staleValue = "半句话"
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: antiTitle))
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe again"), .press])
    }

    func testAntigravityDraftOnlyInTheChildrenIsSomeonesWords() throws {
        let d = anti()
        d.input = "半句话"
        d.staleValue = ""
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("输入框里有没发出去的字"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(d.input, "半句话")
    }

    func testAntigravityReadBackUsesTheChildrenNotAStaleValue() throws {
        let d = anti()
        d.staleValue = "Run the probe again"
        d.typeIgnored = true
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [
            .focus, .type("Run the probe again"), .activateAndReturn, .focus, .type("Run the probe again"),
        ])
    }

    func testAntigravityClearingIsJudgedByTheChildren() throws {
        let d = anti()
        d.staleValue = "半句话"
        d.lossyWrites = 1
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: antiTitle))
        XCTAssertEqual(d.calls, [
            .focus, .type("Run the probe again"), .focus, .backspace(18),
            .activateAndReturn, .focus, .type("Run the probe again"), .press,
        ])
    }

    // MARK: - Nothing written

    func testWrongChatWritesNothingAndNamesTheOpenOne() throws {
        let d = claude()
        let r = performSend("Pack the tent", chat: "Budget", profile: try claudeProfile(), driver: d)
        guard case .failed(.chat, .rejected, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("Weekend plan"), why)
        XCTAssertEqual(d.calls, [])
    }

    func testNewChatWritesNothing() throws {
        let d = FakeDriver(.claude, title: "New chat", turns: [])
        let r = performSend("Hello", chat: "new chat", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .failed(.chat, .rejected, "这是还没开始的新对话，发出第一句后名字会变。先在里面发一句，再用改后的名字"))
        XCTAssertEqual(d.calls, [])
    }

    func testBusyAppWritesNothing() throws {
        let d = claude()
        d.busy = true
        XCTAssertEqual(performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d), .appBusy)
        XCTAssertEqual(d.calls, [])
    }

    func testHalfSentenceInBoxStaysAndNothingIsWritten() throws {
        let d = claude(input: "Also bring the")
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("输入框里有没发出去的字"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(d.input, "Also bring the")
    }

    func testSomeoneUsingTheAppTouchesNothing() throws {
        let d = claude()
        d.frontmost = [true]
        d.idle = [5]
        guard case .humanBusy = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        else { return XCTFail() }
        XCTAssertEqual(d.calls, [])
    }

    func testNoWindowFailsAtWindow() throws {
        let d = claude()
        d.hasWindow = false
        guard case .failed(.window, .rejected, _) = performSend("Hi", chat: "weekend", profile: try claudeProfile(), driver: d)
        else { return XCTFail() }
        XCTAssertEqual(d.calls, [])
    }

    // MARK: - Minimized

    func testMinimizedWithSomeoneJustActiveIsNotRestored() throws {
        let d = claude()
        d.isMinimized = true
        d.idle = [5]
        guard case .humanBusy = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        else { return XCTFail() }
        XCTAssertEqual(d.calls, [])
        XCTAssertTrue(d.isMinimized)
    }

    func testMinimizedAndIdleRestoresThenAntigravityActivatesBeforeTyping() throws {
        let d = anti()
        d.isMinimized = true
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: antiTitle))
        XCTAssertEqual(d.calls, [.restore, .activateAndReturn, .focus, .type("Run the probe again"), .press])
    }

    func testMinimizedAndIdleRestoresClaudeWithoutActivating() throws {
        let d = claude()
        d.isMinimized = true
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "Weekend plan"))
        XCTAssertEqual(d.calls, [.restore, .setValue("Pack the tent"), .press])
    }

    func testInputBoxShowingLateAfterRestoreIsWaitedFor() throws {
        let d = claude()
        d.isMinimized = true
        d.hideInputAfterRestore = 2
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "Weekend plan"))
        XCTAssertEqual(d.calls, [.restore, .setValue("Pack the tent"), .press])
        XCTAssertEqual(d.pauses.filter { $0 == 1 }.count, 3)
    }

    func testInputBoxNeverShowingAfterRestoreFailsAtInputAfterFiveSeconds() throws {
        let d = claude()
        d.isMinimized = true
        d.hideInputAfterRestore = 100
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.input, .rejected, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.restore])
        XCTAssertEqual(d.pauses, [1, 1, 1, 1, 1])
    }

    func testSomeoneBackBeforeActivationIsHumanBusyWithoutActivating() throws {
        let d = anti()
        d.isMinimized = true
        d.idle = [600, 5]
        guard case .humanBusy = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        else { return XCTFail() }
        XCTAssertEqual(d.calls, [.restore])
    }

    // MARK: - Writing goes wrong

    func testRenamedInputBoxFailsAtInput() throws {
        var p = try claudeProfile()
        p.input.text = "Write your prompt"
        let d = claude()
        guard case .failed(.input, .rejected, _) = performSend("Pack the tent", chat: "weekend", profile: p, driver: d)
        else { return XCTFail() }
        XCTAssertEqual(d.calls, [])
    }

    func testSetValueRefusedFailsAtWrite() throws {
        let d = claude()
        d.setValueFails = true
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent")])
    }

    func testBoxUnreadableAfterClearingIsUnverifiable() throws {
        let d = claude()
        d.lossyWrites = 1
        d.afterCall = { [unowned d] call in if call == .setValue("") { d.hasWindow = false } }
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .unverifiable, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("读不到"), why)
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .setValue("")])
    }

    func testFocusRefusedMeansNoTyping() throws {
        let d = anti()
        d.focusFails = true
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus])
    }

    func testLostCharactersAreClearedAndNotSent() throws {
        let d = claude()
        d.lossyWrites = 1
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .setValue("")])
        XCTAssertEqual(d.input, "")
    }

    func testAntigravityRewritesOnceAndSends() throws {
        let d = anti()
        d.lossyWrites = 1
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: antiTitle))
        XCTAssertEqual(d.calls, [
            .focus, .type("Run the probe again"), .focus, .backspace(18),
            .activateAndReturn, .focus, .type("Run the probe again"), .press,
        ])
    }

    func testAntigravityRewriteThatFailsAgainIsClearedAndNotSent() throws {
        let d = anti()
        d.lossyWrites = 2
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [
            .focus, .type("Run the probe again"), .focus, .backspace(18),
            .activateAndReturn, .focus, .type("Run the probe again"), .focus, .backspace(18),
        ])
        XCTAssertEqual(d.input, "")
    }

    func testBackspaceIgnoredIsPartialAndSaysTextIsLeft() throws {
        let d = anti()
        d.lossyWrites = 1
        d.backspaceIgnored = true
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .partial, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("输入框里还留着字"), why)
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe again"), .focus, .backspace(18)])
    }

    func testSomeoneElsesWordsInTheBoxAreNotClearedAndPartial() throws {
        let d = claude()
        d.afterCall = { [unowned d] call in
            if call == .setValue("Pack the tent") { d.input = "Wait— " + d.input }
        }
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .partial, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent")])
        XCTAssertEqual(d.input, "Wait— Pack the tent")
    }

    func testNoSendButtonFailsAtSendWithoutRewriting() throws {
        let d = anti()
        d.showSendButton = false
        let r = performSend("Run the probe again", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.send, .rejected, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("找不到发送按钮"), why)
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe again"), .focus, .backspace(19)])
        XCTAssertEqual(d.input, "")
    }

    // MARK: - Just before and after pressing send

    func testChatSwitchedBeforePressIsClearedAndFailsAtChat() throws {
        let d = claude()
        d.afterCall = { [unowned d] call in
            if call == .setValue("Pack the tent") { d.title = "Budget" }
        }
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.chat, .rejected, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("Budget"), why)
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .setValue("")])
        XCTAssertEqual(d.input, "")
    }

    func testSomeoneUsingTheAppBeforePressLeavesTheBoxAlone() throws {
        let d = claude()
        d.afterCall = { [unowned d] call in
            if call == .setValue("Pack the tent") { d.frontmost = [true]; d.idle = [2] }
        }
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("有人正在用这个应用，没有按发送。要发的字还留在输入框里"))
        XCTAssertEqual(d.calls, [.setValue("Pack the tent")])
        XCTAssertEqual(d.input, "Pack the tent")
    }

    func testSomeoneSwitchingChatsBeforePressIsHumanBusyAndNothingIsCleared() throws {
        let d = claude()
        d.afterCall = { [unowned d] call in
            if call == .setValue("Pack the tent") { d.title = "Budget"; d.frontmost = [true]; d.idle = [2] }
        }
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("有人正在用这个应用，没有按发送。要发的字还留在输入框里"))
        XCTAssertEqual(d.calls, [.setValue("Pack the tent")])
        XCTAssertEqual(d.input, "Pack the tent")
    }

    func testSendButtonGoneJustBeforePressIsClearedAndNotPressed() throws {
        let d = claude()
        // Snapshot 1: the first look; 2: the read-back after writing; 3: the look just before pressing.
        d.beforeSnapshot = { [unowned d] n in if n == 3 { d.showSendButton = false } }
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .setValue("")])
        XCTAssertEqual(d.input, "")
    }

    func testNoMessageAfterPressIsUnverifiableAndPressedOnce() throws {
        let d = claude()
        d.pressAddsTurn = false
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.send, .unverifiable, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .press])
        XCTAssertEqual(d.pauses.filter { $0 == 0.5 }.count, 20)
    }

    func testBoxStillFullAfterPressIsNoEffectAndNotPressedAgain() throws {
        let d = claude()
        d.pressAddsTurn = false
        d.pressClearsBox = false
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.send, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .press, .setValue("")])
        XCTAssertEqual(d.input, "")
    }

    func testReplyStillChangingWithoutMyNewTurnIsNotSent() throws {
        let d = FakeDriver(.grok, title: "test", turns: history)
        d.pressAddsTurn = false
        d.onPause = { [unowned d] _ in d.turns[1].paragraphs[0] += " And more." }
        let r = performSend("Where do we camp?", chat: "test", profile: try grokProfile(), driver: d)
        guard case .failed(.send, .unverifiable, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("输入框空了"), why)
        XCTAssertEqual(d.calls, [.setValue("Where do we camp?"), .press])
    }

    func testLongClaudeConversationDroppingItsOldestTurnStillCountsAsSent() throws {
        let d = FakeDriver(.claude, title: "Weekend plan", turns: history + [
            (mine: true, paragraphs: ["And the stove?"]), (mine: false, paragraphs: ["Bring the small one."]),
        ])
        d.keepLastTurns = 4
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "Weekend plan"))
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .press])
    }

    func testSameWordsResentWithTheOldReplyStillShownAndNothingNewIsNotSent() throws {
        let d = claude()
        d.pressAddsTurn = false
        let r = performSend("Where do we camp?", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.send, .unverifiable, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Where do we camp?"), .press])
    }

    func testSameWordsResentWithTheOldTurnDroppedAndItsReplyGoneIsSent() throws {
        let d = claude()
        d.keepLastTurns = 2
        let r = performSend("Where do we camp?", chat: "weekend", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "Weekend plan"))
        XCTAssertEqual(d.calls, [.setValue("Where do we camp?"), .press])
    }

    func testSameWordsAsLastTimeNeedANewTurn() throws {
        let p = try claudeProfile()
        let quiet = claude()
        quiet.pressAddsTurn = false
        guard case .failed(.send, .unverifiable, _) = performSend("Where do we camp?", chat: "weekend", profile: p, driver: quiet)
        else { return XCTFail() }

        let shown = claude()
        XCTAssertEqual(performSend("Where do we camp?", chat: "weekend", profile: p, driver: shown), .sent(title: "Weekend plan"))
    }
}
