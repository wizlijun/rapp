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
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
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
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe"), .press])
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

    // MARK: - Words the Host left in the box

    func testClaudeHostLeftoverIsClearedThenSent() throws {
        let d = claude(input: "Pack the")
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d,
                            left: LeftText(title: "Weekend plan", text: "Pack the"))
        XCTAssertEqual(r, .sent(title: "Weekend plan"))
        XCTAssertEqual(d.calls, [.setValue(""), .setValue("Pack the tent"), .press])
        XCTAssertEqual(d.turns.last?.paragraphs, ["Pack the tent"])
    }

    func testAntigravityHostLeftoverIsBackspacedThenTyped() throws {
        let d = anti()
        d.input = "Run the"
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d,
                            left: LeftText(title: "rapp-probe", text: "Run the"))
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [.focus, .backspace(7), .focus, .type("Run the probe"), .press])
    }

    func testMinimizedAntigravityLeftoverIsClearedAfterOneActivation() throws {
        let d = anti()
        d.input = "Run the"
        d.isMinimized = true
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d,
                            left: LeftText(title: "rapp-probe", text: "Run the"))
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [.restore, .activateAndReturn, .focus, .backspace(7), .focus, .type("Run the probe"), .press])
    }

    func testLeftoverRecordedInAnotherChatIsSomeonesWords() throws {
        let d = claude(input: "Pack the")
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d,
                            left: LeftText(title: "Other plan", text: "Pack the"))
        XCTAssertEqual(r, .humanBusy("输入框里有没发出去的字"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(d.input, "Pack the")
    }

    func testLeftoverThatDiffersByOneCharacterIsSomeonesWords() throws {
        let d = claude(input: "Pack the")
        let r = performSendReporting("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d,
                                     left: LeftText(title: "Weekend plan", text: "Pack th"))
        XCTAssertEqual(r.outcome, .humanBusy("输入框里有没发出去的字"))
        // The words happen to start the message, but this send wrote none of them: they are someone's.
        XCTAssertEqual(r.end, .other)
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(d.input, "Pack the")
    }

    func testLeftoverThatWillNotClearStopsAtClearAndTypesNothing() throws {
        let d = anti()
        d.input = "Run the"
        d.backspaceIgnored = true
        let r = performSendReporting("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d,
                                     left: LeftText(title: "rapp-probe", text: "Run the"))
        guard case .failed(.clear, .partial, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus, .backspace(7)])
        XCTAssertEqual(r.end, .mine("Run the"))
        XCTAssertEqual(r.title, "rapp-probe")
        XCTAssertEqual(performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d,
                                   left: LeftText(title: "rapp-probe", text: "Run the")), r.outcome)
    }

    func testSentReportsAnEmptyBoxAndTheTitle() throws {
        let d = claude()
        let r = performSendReporting("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, SendReport(outcome: .sent(title: "Weekend plan"), end: .empty, title: "Weekend plan"))
    }

    func testPersonBeforePressReportsOurWordsLeft() throws {
        let d = claude()
        d.afterCall = { [unowned d] call in
            if call == .setValue("Pack the tent") { d.frontmost = [true]; d.idle = [2] }
        }
        let r = performSendReporting("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .humanBusy("有人正在用这个应用，没有按发送。要发的字还留在输入框里", leftOurText: true))
        XCTAssertEqual(r.end, .mine("Pack the tent"))
        XCTAssertEqual(r.title, "Weekend plan")
    }

    func testStoppedWhileTypingReportsTheTypedStart() throws {
        let d = anti()
        // Typing started 0.256 s ago (16 characters); a key or click 0.1 s ago came after.
        d.afterCall = { [unowned d] call in if case .type = call { d.idle = [0.1] } }
        let r = performSendReporting("Run the probe again!", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .humanBusy(_, leftOurText: true) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe ag")])
        XCTAssertEqual(r.end, .mine("Run the probe ag"))
        XCTAssertEqual(r.title, "rapp-probe")
    }

    func testSomeoneElsesWordsReportOther() throws {
        let d = claude()
        d.afterCall = { [unowned d] call in
            if call == .setValue("Pack the tent") { d.input = "Wait— " + d.input }
        }
        let r = performSendReporting("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .partial, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(r.end, .other)
        XCTAssertEqual(r.title, "Weekend plan")
    }

    // MARK: - Antigravity's box is read from its children

    func testAntigravityStaleValueWithAnEmptyBoxSendsNormally() throws {
        let d = anti()
        d.staleValue = "半句话"
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe"), .press])
    }

    func testAntigravityDraftOnlyInTheChildrenIsSomeonesWords() throws {
        let d = anti()
        d.input = "半句话"
        d.staleValue = ""
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("输入框里有没发出去的字"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(d.input, "半句话")
    }

    func testAntigravityReadBackUsesTheChildrenNotAStaleValue() throws {
        let d = anti()
        d.staleValue = "Run the probe"
        d.typeIgnored = true
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [
            .focus, .type("Run the probe"), .activateAndReturn, .focus, .type("Run the probe"),
        ])
    }

    func testAntigravityClearingIsJudgedByTheChildren() throws {
        let d = anti()
        d.staleValue = "半句话"
        d.lossyWrites = 1
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [
            .focus, .type("Run the probe"), .focus, .backspace(12),
            .activateAndReturn, .focus, .type("Run the probe"), .press,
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
        XCTAssertEqual(performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d), .appBusy)
        XCTAssertEqual(d.calls, [])
    }

    func testHalfSentenceInBoxStaysAndNothingIsWritten() throws {
        let d = claude(input: "Also bring the")
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("输入框里有没发出去的字"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(d.input, "Also bring the")
    }

    func testSomeoneUsingTheAppTouchesNothing() throws {
        let d = claude()
        d.frontmost = [true]
        d.idle = [5]
        guard case .humanBusy = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        else { return XCTFail() }
        XCTAssertEqual(d.calls, [])
    }

    func testNoWindowFailsAtWindow() throws {
        let d = claude()
        d.hasWindow = false
        guard case .failed(.window, .rejected, _) = performSend("Hi", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        else { return XCTFail() }
        XCTAssertEqual(d.calls, [])
    }

    // MARK: - Minimized

    func testMinimizedWithSomeoneJustActiveIsNotRestored() throws {
        let d = claude()
        d.isMinimized = true
        d.idle = [5]
        guard case .humanBusy = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        else { return XCTFail() }
        XCTAssertEqual(d.calls, [])
        XCTAssertTrue(d.isMinimized)
    }

    func testMinimizedAndIdleRestoresThenAntigravityActivatesBeforeTyping() throws {
        let d = anti()
        d.isMinimized = true
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [.restore, .activateAndReturn, .focus, .type("Run the probe"), .press])
    }

    func testMinimizedAndIdleRestoresClaudeWithoutActivating() throws {
        let d = claude()
        d.isMinimized = true
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "Weekend plan"))
        XCTAssertEqual(d.calls, [.restore, .setValue("Pack the tent"), .press])
    }

    func testInputBoxShowingLateAfterRestoreIsWaitedFor() throws {
        let d = claude()
        d.isMinimized = true
        d.hideInputAfterRestore = 2
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "Weekend plan"))
        XCTAssertEqual(d.calls, [.restore, .setValue("Pack the tent"), .press])
        XCTAssertEqual(d.pauses.filter { $0 == 1 }.count, 3)
    }

    func testInputBoxNeverShowingAfterRestoreFailsAtInputAfterFiveSeconds() throws {
        let d = claude()
        d.isMinimized = true
        d.hideInputAfterRestore = 100
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .failed(.input, .rejected, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.restore])
        XCTAssertEqual(d.pauses, [1, 1, 1, 1, 1])
    }

    func testSomeoneBackBeforeActivationIsHumanBusyWithoutActivating() throws {
        let d = anti()
        d.isMinimized = true
        d.idle = [600, 5]
        guard case .humanBusy = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        else { return XCTFail() }
        XCTAssertEqual(d.calls, [.restore])
    }

    // MARK: - Writing goes wrong

    func testRenamedInputBoxFailsAtInput() throws {
        var p = try claudeProfile()
        p.input.text = "Write your prompt"
        let d = claude()
        guard case .failed(.input, .rejected, _) = performSend("Pack the tent", chat: "Weekend plan", profile: p, driver: d)
        else { return XCTFail() }
        XCTAssertEqual(d.calls, [])
    }

    func testSetValueRefusedFailsAtWrite() throws {
        let d = claude()
        d.setValueFails = true
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent")])
    }

    func testBoxUnreadableAfterClearingIsUnverifiable() throws {
        let d = claude()
        d.lossyWrites = 1
        d.afterCall = { [unowned d] call in if call == .setValue("") { d.hasWindow = false } }
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .unverifiable, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("读不到"), why)
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .setValue("")])
    }

    func testFocusRefusedMeansNoTyping() throws {
        let d = anti()
        d.focusFails = true
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus])
    }

    func testLostCharactersAreClearedAndNotSent() throws {
        let d = claude()
        d.lossyWrites = 1
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .setValue("")])
        XCTAssertEqual(d.input, "")
    }

    func testAntigravityRewritesOnceAndSends() throws {
        let d = anti()
        d.lossyWrites = 1
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [
            .focus, .type("Run the probe"), .focus, .backspace(12),
            .activateAndReturn, .focus, .type("Run the probe"), .press,
        ])
    }

    func testAntigravityRewriteThatFailsAgainIsClearedAndNotSent() throws {
        let d = anti()
        d.lossyWrites = 2
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [
            .focus, .type("Run the probe"), .focus, .backspace(12),
            .activateAndReturn, .focus, .type("Run the probe"), .focus, .backspace(12),
        ])
        XCTAssertEqual(d.input, "")
    }

    func testBackspaceIgnoredIsPartialAndSaysTextIsLeft() throws {
        let d = anti()
        d.lossyWrites = 1
        d.backspaceIgnored = true
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .partial, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("输入框里还留着字"), why)
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe"), .focus, .backspace(12)])
    }

    func testSomeoneElsesWordsInTheBoxAreNotClearedAndPartial() throws {
        let d = claude()
        d.afterCall = { [unowned d] call in
            if call == .setValue("Pack the tent") { d.input = "Wait— " + d.input }
        }
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .partial, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent")])
        XCTAssertEqual(d.input, "Wait— Pack the tent")
    }

    func testNoSendButtonFailsAtSendWithoutRewriting() throws {
        let d = anti()
        d.showSendButton = false
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.send, .rejected, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("找不到发送按钮"), why)
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe"), .focus, .backspace(13)])
        XCTAssertEqual(d.input, "")
    }

    // MARK: - Just before and after pressing send

    func testChatSwitchedBeforePressIsClearedAndFailsAtChat() throws {
        let d = claude()
        d.afterCall = { [unowned d] call in
            if call == .setValue("Pack the tent") { d.title = "Budget" }
        }
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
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
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("有人正在用这个应用，没有按发送。要发的字还留在输入框里", leftOurText: true))
        XCTAssertEqual(d.calls, [.setValue("Pack the tent")])
        XCTAssertEqual(d.input, "Pack the tent")
    }

    func testSomeoneSwitchingChatsBeforePressIsHumanBusyAndNothingIsCleared() throws {
        let d = claude()
        d.afterCall = { [unowned d] call in
            if call == .setValue("Pack the tent") { d.title = "Budget"; d.frontmost = [true]; d.idle = [2] }
        }
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("有人正在用这个应用，没有按发送。要发的字还留在输入框里", leftOurText: true))
        XCTAssertEqual(d.calls, [.setValue("Pack the tent")])
        XCTAssertEqual(d.input, "Pack the tent")
    }

    func testSendButtonGoneJustBeforePressIsClearedAndNotPressed() throws {
        let d = claude()
        // Snapshot 1: the first look; 2: the read-back after writing; 3: the look just before pressing.
        d.beforeSnapshot = { [unowned d] n in if n == 3 { d.showSendButton = false } }
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .setValue("")])
        XCTAssertEqual(d.input, "")
    }

    func testNoMessageAfterPressIsUnverifiableAndPressedOnce() throws {
        let d = claude()
        d.pressAddsTurn = false
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .unconfirmed(.unverifiable, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .press])
        XCTAssertEqual(d.pauses.filter { $0 == 0.5 }.count, 20)
    }

    func testBoxStillFullAfterPressIsNoEffectAndNotPressedAgain() throws {
        let d = claude()
        d.pressAddsTurn = false
        d.pressClearsBox = false
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .unconfirmed(.noEffect, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .press, .setValue("")])
        XCTAssertEqual(d.input, "")
    }

    func testReplyStillChangingWithoutMyNewTurnIsNotSent() throws {
        let d = FakeDriver(.grok, title: "test", turns: history)
        d.pressAddsTurn = false
        d.onPause = { [unowned d] _ in d.turns[1].paragraphs[0] += " And more." }
        let r = performSend("Where do we camp?", chat: "test", profile: try grokProfile(), driver: d)
        guard case .unconfirmed(.unverifiable, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("输入框空了"), why)
        XCTAssertEqual(d.calls, [.setValue("Where do we camp?"), .press])
    }

    func testLongClaudeConversationDroppingItsOldestTurnStillCountsAsSent() throws {
        let d = FakeDriver(.claude, title: "Weekend plan", turns: history + [
            (mine: true, paragraphs: ["And the stove?"]), (mine: false, paragraphs: ["Bring the small one."]),
        ])
        d.keepLastTurns = 4
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "Weekend plan"))
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .press])
    }

    func testSameWordsResentWithTheOldReplyStillShownAndNothingNewIsNotSent() throws {
        let d = claude()
        d.pressAddsTurn = false
        let r = performSend("Where do we camp?", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .unconfirmed(.unverifiable, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Where do we camp?"), .press])
    }

    func testSameWordsResentWithTheOldTurnDroppedAndItsReplyGoneIsSent() throws {
        let d = claude()
        d.keepLastTurns = 2
        let r = performSend("Where do we camp?", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "Weekend plan"))
        XCTAssertEqual(d.calls, [.setValue("Where do we camp?"), .press])
    }

    func testSameWordsAsLastTimeNeedANewTurn() throws {
        let p = try claudeProfile()
        let quiet = claude()
        quiet.pressAddsTurn = false
        guard case .unconfirmed(.unverifiable, _) = performSend("Where do we camp?", chat: "Weekend plan", profile: p, driver: quiet)
        else { return XCTFail() }

        let shown = claude()
        XCTAssertEqual(performSend("Where do we camp?", chat: "Weekend plan", profile: p, driver: shown), .sent(title: "Weekend plan"))
    }

    // MARK: - Final review fixes

    /// 40 characters: three chunks of 16, 16 and 8.
    private let long = "Run the probe again and tell me the time"

    func testTypingChunksAreSixteenCharactersALineBreakCountsAsOne() {
        XCTAssertEqual(typingChunks(long), ["Run the probe ag", "ain and tell me ", "the time"])
        XCTAssertEqual(typingChunks("123456789012345\r\nabc"), ["123456789012345\r\n", "abc"])
        XCTAssertEqual(typingChunks("123456789012345\nab"), ["123456789012345\n", "ab"])
        XCTAssertEqual(typingChunks("一二三四五六七八九十一二三四五六七"), ["一二三四五六七八九十一二三四五六", "七"])
        XCTAssertEqual(typingChunks("short"), ["short"])
    }

    func testAntigravityTypesInChunksOfSixteen() throws {
        let d = anti()
        let r = performSend(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe ag"), .type("ain and tell me "), .type("the time"), .press])
    }

    func testPersonActingMidTypingStopsAfterTheFirstChunkAndLeavesIt() throws {
        let d = anti()
        // A key or click 0.1 s ago: after typing started (16 characters take 0.256 s).
        d.afterCall = { [unowned d] call in if case .type = call { d.idle = [0.1] } }
        let r = performSend(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .humanBusy(let why, leftOurText: true) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("留在输入框里"), why)
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe ag")])
        XCTAssertEqual(d.input, "Run the probe ag")
    }

    func testFocusReadLostMidTypingWhileKeysStillLandIsSetAgainAndSends() throws {
        let d = anti()
        d.afterCall = { [unowned d] call in if case .type = call { d.focused = false } }
        let r = performSend(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [
            .focus, .type("Run the probe ag"), .focus, .type("ain and tell me "), .focus, .type("the time"), .press,
        ])
    }

    // MARK: - SF-261213-17: focus lost while typing into Antigravity

    func testTheStartOfThisMessageInASetValueBoxIsSomeonesWords() throws {
        // Only a typed send stops half way; Claude's box is written whole.
        let d = claude(input: "Run the probe ag")
        let r = performSend(long, chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("输入框里有没发出去的字"))
        XCTAssertEqual(d.calls, [])
    }

    func testAnUnfinishedStartThatWillNotClearIsReportedAsTheHostsWords() throws {
        let d = anti()
        d.input = "Run the probe ag"
        d.backspaceIgnored = true
        let r = performSendReporting(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .partial, let why) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertTrue(why.hasPrefix("输入框里是上次没打完的这句话"), why)
        XCTAssertEqual(r.end, .mine("Run the probe ag"))
        XCTAssertEqual(d.calls, [.focus, .backspace(16)])
    }

    func testWordsAlreadyInTheBoxAreReportedBeforeSendingAndNothingIsAdded() throws {
        let d = anti()
        d.input = "Ask Mia first"
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("输入框里有没发出去的字"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(d.input, "Ask Mia first")
    }

    func testTheStartOfThisMessageLeftInTheBoxIsClearedAndTypedAgain() throws {
        let d = anti()
        d.input = "Run the probe ag"
        let r = performSend(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [
            .focus, .backspace(16), .focus, .type("Run the probe ag"), .type("ain and tell me "), .type("the time"), .press,
        ])
        XCTAssertEqual(d.turns.last?.paragraphs, [long])
    }

    func testAShortDraftThatStartsTheSameWayIsSomeonesWords() throws {
        let d = anti()
        d.input = "Run the"
        let r = performSend(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("输入框里有没发出去的字"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(d.input, "Run the")
    }

    func testTheStartOfThisMessageLeftWhileSomeoneUsesTheAppIsNotTouched() throws {
        let d = anti()
        d.input = "Run the probe ag"
        d.frontmost = [false, true]
        d.idle = [5]
        let r = performSend(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .humanBusy("有人正在用这个应用，先不动它", leftOurText: true))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(d.input, "Run the probe ag")
    }

    func testKeysGoingAstrayMidTypingAreClearedAndTheBoxIsAsBefore() throws {
        let d = anti()
        // After the first piece the focus goes somewhere else and stays: keys no longer reach the box.
        d.afterCall = { [unowned d] call in
            if case .type = call { d.focused = false; d.typeIgnored = true }
        }
        let r = performSend(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .noEffect, let why) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(why, "打字途中输入框没了焦点，字也不进输入框了，停下没打完。打进去的字已经清掉，输入框和发之前一样")
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe ag"), .focus, .type("ain and tell me "), .focus, .backspace(16)])
        XCTAssertEqual(d.input, "")
        XCTAssertFalse(d.calls.contains(.press))
    }

    func testKeysGoingAstrayWithNoWayBackSayTheWordsAreLeft() throws {
        let d = anti()
        d.afterCall = { [unowned d] call in
            if case .type = call { d.focused = false; d.typeIgnored = true; d.focusFails = true }
        }
        let r = performSend(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .partial, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.hasSuffix("输入框里还留着字"), why)
        // No Backspace without the focus; one Escape to close a menu, then nothing.
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe ag"), .focus, .type("ain and tell me "),
                                 .focus, .dismissPopup, .focus])
        XCTAssertEqual(d.input, "Run the probe ag")
    }

    /// Antigravity's box as Host saw it on 2026-12-13: a path after a blank and a colour code.
    private let pathAndColour = "Please read /Users/x/notes.md and #F2845C"

    func testPathAndColourWithAMenuThatTakesOnlyTheFocusReadAreTypedAndSent() throws {
        let d = anti()
        d.menu = .readsFocus
        d.menuTriggers = ["/", "#"]
        let r = performSend(pathAndColour, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "rapp-probe"))
        XCTAssertEqual(d.calls, [
            .focus, .type("Please read /Use"), .focus, .type("rs/x/notes.md an"), .type("d #F2845C"), .press,
        ])
        XCTAssertEqual(d.turns.last?.paragraphs, [pathAndColour])
    }

    func testPathWithAMenuThatTakesTheKeysIsClosedClearedAndNamed() throws {
        let d = anti()
        d.menu = .takesKeys
        d.menuTriggers = ["/", "#"]
        let r = performSend("Look at /Users/x/rapp/notes.md and #F2845C", chat: "rapp-probe",
                            profile: try antiProfile(), driver: d)
        guard case .failed(.write, .noEffect, let why) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(why, "打字途中输入框没了焦点，字也不进输入框了，停下没打完。多半是「/Users/x」里的「/」弹出了补全菜单。"
                       + "打进去的字已经清掉，输入框和发之前一样")
        XCTAssertEqual(d.calls, [.focus, .type("Look at /Users/x"), .focus, .dismissPopup, .focus, .backspace(9)])
        XCTAssertEqual(d.input, "")
        XCTAssertFalse(d.menuOpen)
    }

    func testMenuHintNamesTheTriggerWordEvenWhenTypingWentPastIt() throws {
        let d = anti()
        d.menu = .takesKeys
        d.menuTriggers = ["#"]
        let r = performSend("See #F2845C please, then more words", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .noEffect, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("多半是「#F2845C」里的「#」弹出了补全菜单"), why)
        XCTAssertEqual(d.calls, [.focus, .type("See #F2845C plea"), .focus, .dismissPopup, .focus, .backspace(5)])
        XCTAssertEqual(d.input, "")
    }

    func testSomeoneTypingWhileClearingStopsTheClearing() throws {
        let d = anti()
        var erased = false
        d.afterCall = { [unowned d] call in
            switch call {
            case .type: d.focused = false; d.typeIgnored = true
            case .backspace where !erased:
                erased = true
                d.input = "Mia's note"
                d.frontmost = [true]
                d.idle = [1]
            default: break
            }
        }
        let r = performSend(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .partial, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls.filter { if case .backspace = $0 { return true } else { return false } }, [.backspace(16)])
        XCTAssertEqual(d.input, "Mia's note")
    }

    func testAnotherConversationShowingAfterTheKeysWentAstrayIsNotCleared() throws {
        let d = anti()
        d.afterCall = { [unowned d] call in
            if case .type = call {
                d.focused = false; d.typeIgnored = true
                d.title = "Budget - sotvault - Antigravity"
                d.input = "their draft"
            }
        }
        let r = performSend(long, chat: "rapp-probe", profile: try antiProfile(), driver: d)
        guard case .failed(.write, .partial, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus, .type("Run the probe ag")])
        XCTAssertEqual(d.input, "their draft")
    }

    func testClearingNeverUsesAnythingButKeysAndSetValue() throws {
        // The driver has no clipboard; this only pins the calls a typed send may make.
        let d = anti()
        d.menu = .takesKeys
        _ = performSend("Look at /Users/x/rapp/notes.md", chat: "rapp-probe", profile: try antiProfile(), driver: d)
        let allowed: (FakeCall) -> Bool = {
            switch $0 {
            case .focus, .dismissPopup, .type, .backspace, .press, .activateAndReturn: return true
            default: return false
            }
        }
        XCTAssertTrue(d.calls.allSatisfy(allowed), "\(d.calls)")
    }

    func testCutWindowAtTheFirstLookIsUnverifiableAndTouchesNothing() throws {
        let d = claude()
        d.cutSnapshot = { _ in true }
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .failed(.window, .unverifiable, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [])
    }

    func testCutReadBackIsUnverifiableAndNothingIsPressedOrCleared() throws {
        let d = claude()
        d.cutSnapshot = { $0 >= 2 }
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .unverifiable, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent")])
    }

    func testCutLookJustBeforePressIsUnverifiableAndNotPressed() throws {
        let d = claude()
        // 1: first look; 2: read-back; 3: the look just before pressing; then clearing reads a whole window.
        d.cutSnapshot = { $0 == 3 }
        let r = performSend("Pack the tent", chat: "Weekend plan", profile: try claudeProfile(), driver: d)
        guard case .failed(.write, .unverifiable, _) = r else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.setValue("Pack the tent"), .setValue("")])
        XCTAssertEqual(d.input, "")
    }

    func testPartOfTheNameIsNotTheConversation() throws {
        let d = claude()
        let r = performSend("Pack the tent", chat: "weekend", profile: try claudeProfile(), driver: d)
        guard case .failed(.chat, .rejected, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("Weekend plan") && why.contains("写全"), why)
        XCTAssertEqual(d.calls, [])
    }

    func testCutAntigravityTitleMatchesTheStartOfTheName() throws {
        let d = FakeDriver(.anti, title: "Notion Style Blog Illustr...", turns: history)
        let r = performSend("Run the probe", chat: "Notion Style Blog Illustrations", profile: try antiProfile(), driver: d)
        XCTAssertEqual(r, .sent(title: "Notion Style Blog Illustr..."))
        let other = anti()
        guard case .failed(.chat, .rejected, _) = performSend("Run the probe", chat: "sotvault", profile: try antiProfile(), driver: other)
        else { return XCTFail() }
        XCTAssertEqual(other.calls, [])
    }

    func testAntigravitySendReturnsTheComparableName() throws {
        let d = anti()
        XCTAssertEqual(performSend("Run the probe", chat: antiTitle, profile: try antiProfile(), driver: d), .sent(title: "rapp-probe"))
        let other = FakeDriver(.anti, title: "other - sotvault - A...", turns: history)
        let r = performSend("Run the probe", chat: "rapp-probe", profile: try antiProfile(), driver: other)
        guard case .failed(.chat, .rejected, let why) = r else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("「other」"), why)
        XCTAssertFalse(why.contains("sotvault"), why)
    }
}
