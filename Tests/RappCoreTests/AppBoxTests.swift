import XCTest
@testable import RappCore

// "Host text" (words the Host left in the box), the keys, and clear / key / peek against the fake driver.
final class AppBoxTests: XCTestCase {
    // MARK: - Host text

    func testHostTextNeedsTheSameTitleAndExactlyTheSameWords() {
        let left = LeftText(title: "Weekend plan", text: "Pack the")
        XCTAssertTrue(isHostText("Pack the", title: "Weekend plan", left: left))
        XCTAssertFalse(isHostText("Pack th", title: "Weekend plan", left: left))
        XCTAssertFalse(isHostText("Pack the tent", title: "Weekend plan", left: left))
        XCTAssertFalse(isHostText("Pack the", title: "Other plan", left: left))
        XCTAssertFalse(isHostText("Pack the", title: "Weekend plan", left: nil))
    }

    func testHostTextIgnoresCRLFAndTrailingLineBreaks() {
        let left = LeftText(title: "t", text: "a\nb")
        XCTAssertTrue(isHostText("a\r\nb\n\n", title: "t", left: left))
        XCTAssertFalse(isHostText("a\n\nb", title: "t", left: left))
    }

    func testAnEmptyBoxIsNeverHostText() {
        XCTAssertFalse(isHostText("", title: "t", left: LeftText(title: "t", text: "")))
        XCTAssertFalse(isHostText("\n", title: "t", left: LeftText(title: "t", text: "\n")))
    }

    // MARK: - The fake driver's keys

    func testFakeKeysActOnlyOnAFocusedBox() {   // 守住假驱动的行为，后面的任务都靠它
        let d = FakeDriver(.claude, title: "Weekend plan", input: "Pack 👍🏽")
        d.pressKey(.delete); XCTAssertEqual(d.input, "Pack 👍🏽")                      // 没焦点不动
        _ = d.focus(inputPath(d)); d.pressKey(.delete); XCTAssertEqual(d.input, "Pack ")   // 删一个 Character
        XCTAssertEqual(d.calls, [.key(.delete), .focus, .key(.delete)])
    }

    // MARK: - Keys

    func testParseKeysTakesOnlyDeleteEnterEscAndEnterLast() {
        XCTAssertEqual(maxKeys, 20)
        XCTAssertEqual(parseKeys(["delete", "delete", "enter"]), .success([.delete, .delete, .enter]))
        XCTAssertEqual(parseKeys(["esc"]), .success([.esc]))
        let cases: [([String], String)] = [
            ([], "要写要按的键"),
            (["tab"], "只能按 delete、enter、esc"),
            (["left"], "只能按 delete、enter、esc"),
            (["cmd+a"], "只能按 delete、enter、esc"),
            (Array(repeating: "delete", count: 21), "一次最多按 20 个键"),
            (["enter", "delete"], "enter 只能放在最后，只能有一个"),
            (["enter", "enter"], "enter 只能放在最后，只能有一个"),
        ]
        for (words, reason) in cases {
            XCTAssertEqual(parseKeys(words), .failure(KeyWordsError(reason: reason)), "\(words)")
        }
        XCTAssertEqual(parseKeys(Array(repeating: "delete", count: 20)).map(\.count), .success(20))
    }

    // MARK: - clear

    private let history: [FakeTurn] = [(mine: true, paragraphs: ["Where do we camp?"]), (mine: false, paragraphs: ["By the lake."])]
    private let antiTitle = "rapp-probe - sotvault - A..."
    private let weekend = { (text: String) in LeftText(title: "Weekend plan", text: text) }
    private let probe = { (text: String) in LeftText(title: "rapp-probe", text: text) }

    private func claude(_ input: String = "") -> FakeDriver {
        FakeDriver(.claude, title: "Weekend plan", turns: history, input: input)
    }
    private func anti(_ input: String = "") -> FakeDriver { FakeDriver(.anti, title: antiTitle, turns: history, input: input) }

    func testClearOfAnEmptyBoxTouchesNothing() throws {
        let d = claude()
        let r = performClear(chat: "Weekend plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .cleared(""))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.end, .empty)
        XCTAssertEqual(r.pressed, 0)
    }

    func testClaudeClearsHostTextWithOneSetValue() throws {
        let d = claude("Pack the")
        let r = performClear(chat: "Weekend plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .cleared("Pack the"))
        XCTAssertEqual(d.calls, [.setValue("")])
        XCTAssertEqual(r.end, .empty)
        XCTAssertEqual(r.title, "Weekend plan")
        XCTAssertEqual(r.before, "Pack the")
        XCTAssertEqual(r.pressed, 0)
        XCTAssertEqual(d.input, "")
    }

    func testGrokClearsHostTextWithOneSetValue() throws {
        let d = FakeDriver(.grok, title: "test", turns: history, input: "Two lines\nof text")
        let r = performClear(chat: "test", left: LeftText(title: "test", text: "Two lines\nof text"),
                             profile: try grokProfile(), driver: d)
        XCTAssertEqual(r.outcome, .cleared("Two lines\nof text"))
        XCTAssertEqual(d.calls, [.setValue("")])
        XCTAssertEqual(r.end, .empty)
        XCTAssertEqual(r.title, "test")
    }

    func testAntigravityClearsHostTextByBackspacingEveryCharacter() throws {
        let d = anti("跑一下 probe")
        let r = performClear(chat: "rapp-probe", left: probe("跑一下 probe"), profile: try antiProfile(), driver: d)
        XCTAssertEqual(r.outcome, .cleared("跑一下 probe"))
        XCTAssertEqual(d.calls, [.focus, .backspace(9)])
        XCTAssertEqual(r.end, .empty)
        XCTAssertEqual(r.title, "rapp-probe")
    }

    func testClearOfSomeonesWordsIsNotMine() throws {
        let d = claude("draft")
        let r = performClear(chat: "Weekend plan", left: nil, profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .notMine("框里不是你留下的字，没动"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.end, .other)
        XCTAssertEqual(d.input, "draft")
    }

    func testClearOfWordsThatDifferByOneCharacterIsNotMine() throws {
        let d = claude("Pack the!")
        let r = performClear(chat: "Weekend plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .notMine("框里不是你留下的字，没动"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.end, .other)
        XCTAssertEqual(d.input, "Pack the!")
    }

    func testClearInAnotherChatWithTheSameWordsIsNotMine() throws {
        let d = FakeDriver(.claude, title: "Other plan", turns: history, input: "Pack the")
        let r = performClear(chat: "Other plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .notMine("框里不是你留下的字，没动"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.end, .other)
        XCTAssertEqual(r.title, "Other plan")
    }

    func testClearThatLeavesWordsStopsAtClearAndStaysMine() throws {
        let d = anti("Run the")
        d.backspaceIgnored = true
        let r = performClear(chat: "rapp-probe", left: probe("Run the"), profile: try antiProfile(), driver: d)
        guard case .failed(.clear, .partial, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus, .backspace(7)])
        XCTAssertEqual(r.end, .mine("Run the"))
        XCTAssertEqual(d.pauses.filter { $0 == 0.7 }.count, 5)
        XCTAssertEqual(d.pauses.count, 5)
    }

    func testClearWhoseFocusWillNotStickTriesOneEscThenStops() throws {
        // Since the merge with SF-261213-17: one Esc to close a menu that may hold the focus, then the focus once more.
        let d = anti("Run the")
        d.focusFails = true
        let r = performClear(chat: "rapp-probe", left: probe("Run the"), profile: try antiProfile(), driver: d)
        guard case .failed(.focus, .rejected, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus, .dismissPopup, .focus])
        XCTAssertEqual(r.end, .mine("Run the"))
        XCTAssertEqual(d.pauses, [])
    }

    func testClearWhoseFocusAMenuHeldClosesItAndClears() throws {
        let d = anti("Run the")
        d.focusFails = true
        d.afterCall = { [unowned d] call in if call == .dismissPopup { d.focusFails = false } }
        let r = performClear(chat: "rapp-probe", left: probe("Run the"), profile: try antiProfile(), driver: d)
        XCTAssertEqual(r.outcome, .cleared("Run the"))
        XCTAssertEqual(d.calls, [.focus, .dismissPopup, .focus, .backspace(7)])
        XCTAssertEqual(d.input, "")
    }

    func testClearThatRemovedOnlyPartGoesAnotherRound() throws {
        let d = anti("Run the")
        var first = true
        d.afterCall = { [unowned d] call in
            if case .backspace = call, first { first = false; d.input = "Run" }
        }
        let r = performClear(chat: "rapp-probe", left: probe("Run the"), profile: try antiProfile(), driver: d)
        XCTAssertEqual(r.outcome, .cleared("Run the"))
        XCTAssertEqual(d.calls, [.focus, .backspace(7), .focus, .backspace(3)])
        XCTAssertEqual(r.end, .empty)
    }

    func testSomeoneComingIntoTheAppBetweenRoundsStopsTheClear() throws {
        let d = anti("Run the")
        d.afterCall = { [unowned d] call in
            if case .backspace = call { d.input = "Run"; d.frontmost = [true]; d.idle = [1] }
        }
        let r = performClear(chat: "rapp-probe", left: probe("Run the"), profile: try antiProfile(), driver: d)
        guard case .humanBusy = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus, .backspace(7)])
        XCTAssertEqual(r.end, .mine("Run"))
        XCTAssertEqual(d.input, "Run")
    }

    func testClearOnMinimizedAntigravityRestoresAndActivatesFirst() throws {
        let d = anti("Run the")
        d.isMinimized = true
        let r = performClear(chat: "rapp-probe", left: probe("Run the"), profile: try antiProfile(), driver: d)
        XCTAssertEqual(r.outcome, .cleared("Run the"))
        XCTAssertEqual(d.calls, [.restore, .activateAndReturn, .focus, .backspace(7)])
        XCTAssertEqual(r.end, .empty)
    }

    func testClearOnMinimizedClaudeRestoresWithoutActivating() throws {
        let d = claude("Pack the")
        d.isMinimized = true
        let r = performClear(chat: "Weekend plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .cleared("Pack the"))
        XCTAssertEqual(d.calls, [.restore, .setValue("")])
        XCTAssertEqual(r.end, .empty)
    }

    func testClearWhileSomeoneUsesTheAppTouchesNothing() throws {
        let d = claude("Pack the")
        d.frontmost = [true]; d.idle = [5]
        let r = performClear(chat: "Weekend plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: d)
        guard case .humanBusy = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [])
        XCTAssertNil(r.end)
        XCTAssertEqual(d.input, "Pack the")
    }

    func testClearWhileBusyIsAppBusy() throws {
        let d = claude("Pack the")
        d.busy = true
        let r = performClear(chat: "Weekend plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .appBusy)
        XCTAssertEqual(d.calls, [])
        XCTAssertNil(r.end)
        XCTAssertEqual(r.title, "Weekend plan")
    }

    func testClearInTheWrongChatTouchesNothing() throws {
        let d = claude("Pack the")
        let r = performClear(chat: "Other plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: d)
        guard case .failed(.chat, .rejected, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [])
        XCTAssertNil(r.end)
        XCTAssertNil(r.title)
    }

    // MARK: - key

    func testDeleteTwiceRemovesTheLastTwoCharactersOfHostText() throws {
        let d = claude("Pack the tent")
        let r = performKeys([.delete, .delete], chat: "Weekend plan", left: weekend("Pack the tent"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .keys(changed: false))
        XCTAssertEqual(d.calls, [.focus, .setValue("Pack the ten"), .focus, .setValue("Pack the te")])   // 不投删除键
        XCTAssertEqual(r.end, .mine("Pack the te"))
        XCTAssertEqual(r.pressed, 2)
        XCTAssertEqual(r.before, "Pack the tent")
        XCTAssertEqual(r.title, "Weekend plan")
    }

    func testDeleteAfterAnEmojiStillCountsAsHostText() throws {
        let d = claude("Done 👍🏽")
        let r = performKeys([.delete], chat: "Weekend plan", left: weekend("Done 👍🏽"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .keys(changed: false))
        XCTAssertEqual(d.calls, [.focus, .setValue("Done ")])   // 去掉最后一个 Character（带肤色的表情算一个）
        XCTAssertEqual(r.end, .mine("Done "))
        XCTAssertEqual(r.pressed, 1)
    }

    func testDeleteOnSomeonesWordsIsNotMineAndPressesNothing() throws {
        let d = claude("draft")
        let r = performKeys([.delete], chat: "Weekend plan", left: nil, expect: nil, profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .notMine("框里不是你留下的字，没动"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.end, .other)
        XCTAssertEqual(r.pressed, 0)
        XCTAssertEqual(d.input, "draft")
    }

    func testDeleteOnAnEmptyBoxPressesNothing() throws {
        let d = claude()
        let r = performKeys([.delete, .delete], chat: "Weekend plan", left: weekend("Pack"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .keys(changed: false))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.end, .empty)
        XCTAssertEqual(r.pressed, 0)
    }

    func testFocusThatWillNotStickStopsAndSaysWhichKey() throws {
        let d = claude("Pack the tent")
        d.focusFails = true
        let r = performKeys([.delete], chat: "Weekend plan", left: weekend("Pack the tent"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        guard case .failed(.focus, .rejected, let why) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("第 1 个"), why)
        XCTAssertEqual(d.calls, [.focus])
        XCTAssertEqual(r.end, .mine("Pack the tent"))
        XCTAssertEqual(r.pressed, 0)
    }

    func testSomeoneTouchingBetweenKeysStopsAndSaysHowMany() throws {
        let d = claude("Pack the tent")
        d.onPause = { [unowned d] _ in if d.calls.contains(.setValue("Pack the ten")) { d.idle = [0] } }
        let r = performKeys([.delete, .delete], chat: "Weekend plan", left: weekend("Pack the tent"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        guard case .humanBusy(let why) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertTrue(why.contains("前面按了 1 个"), why)
        XCTAssertTrue(why.contains("第 2 个"), why)
        XCTAssertEqual(d.calls, [.focus, .setValue("Pack the ten")])
        XCTAssertEqual(r.pressed, 1)
        XCTAssertEqual(r.end, .mine("Pack the ten"))
    }

    func testDeleteThatDoesNothingStopsAtKey() throws {
        let d = claude("Pack the tent")
        d.setValueIgnored = true
        let r = performKeys([.delete, .delete], chat: "Weekend plan", left: weekend("Pack the tent"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        guard case .failed(.key, .noEffect, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus, .setValue("Pack the ten")])
        XCTAssertEqual(r.pressed, 1)
        XCTAssertEqual(r.end, .mine("Pack the tent"))
    }

    func testDeleteThatTakesMoreThanTheEndStopsAtKeyAsSomeonesWords() throws {
        let d = claude("Pack the tent")
        d.afterCall = { [unowned d] call in if case .setValue = call { d.input = "Pack the te!" } }
        let r = performKeys([.delete, .delete], chat: "Weekend plan", left: weekend("Pack the tent"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        guard case .failed(.key, .partial, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus, .setValue("Pack the ten")])
        XCTAssertEqual(r.pressed, 1)
        XCTAssertEqual(r.end, .other)
    }

    /// Final review I3: Esc may take the words away in some apps, so it is pressed on someone's words no more than delete is.
    func testEscOnSomeonesWordsIsNotMineAndPressesNothing() throws {
        let d = claude("draft")
        let r = performKeys([.esc], chat: "Weekend plan", left: nil, expect: nil, profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .notMine("框里不是你留下的字，没动"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.pressed, 0)
        XCTAssertEqual(r.end, .other)
        XCTAssertEqual(d.input, "draft")
    }

    func testEscOnAnEmptyBoxIsPressed() throws {
        let d = claude()
        let r = performKeys([.esc], chat: "Weekend plan", left: nil, expect: nil, profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .keys(changed: false))
        XCTAssertEqual(d.calls, [.focus, .key(.esc)])
        XCTAssertEqual(r.pressed, 1)
        XCTAssertEqual(r.end, .empty)
    }

    func testEscThatChangesTheBoxSaysSoAndItIsNoLongerHostText() throws {
        let d = claude("Pack the tent")
        d.escClears = true
        let r = performKeys([.esc], chat: "Weekend plan", left: weekend("Pack the tent"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .keys(changed: true))
        XCTAssertEqual(d.calls, [.focus, .key(.esc)])
        XCTAssertEqual(r.pressed, 1)
        XCTAssertEqual(r.end, .empty)
    }

    func testDeleteAfterAnEscThatChangedTheBoxIsNotMine() throws {
        let d = claude("Pack the tent")
        d.afterCall = { [unowned d] call in if call == .key(.esc) { d.input = "Pack the" } }
        let r = performKeys([.esc, .delete], chat: "Weekend plan", left: weekend("Pack the tent"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .notMine("框里不是你留下的字，没动"))
        XCTAssertEqual(d.calls, [.focus, .key(.esc)])
        XCTAssertEqual(r.pressed, 1)
        XCTAssertEqual(r.end, .other)
    }

    func testEscWhileBusyIsAppBusyAndPressesNothing() throws {
        let d = claude("draft")
        d.busy = true
        let r = performKeys([.esc], chat: "Weekend plan", left: nil, expect: nil, profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .appBusy)
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.pressed, 0)
        XCTAssertNil(r.end)
    }

    func testEnterSendsHostTextThatMatchesExpect() throws {
        let d = claude("Pack the tent")
        let r = performKeys([.enter], chat: "Weekend plan", left: weekend("Pack the tent"), expect: "Pack the tent",
                            profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .sent)
        XCTAssertEqual(d.calls, [.press])   // 按发送按钮，和 send 一样，不投回车键
        XCTAssertEqual(d.turns.last?.paragraphs, ["Pack the tent"])
        XCTAssertEqual(r.end, .empty)
        XCTAssertEqual(r.pressed, 1)
    }

    func testEnterWithBoxChangedSinceTheCardIsChangedAndNotPressed() throws {
        let d = claude("Pack the tents")
        let r = performKeys([.enter], chat: "Weekend plan", left: weekend("Pack the tents"), expect: "Pack the tent",
                            profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .changed("框里的字变了，没按回车"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.pressed, 0)
        XCTAssertEqual(r.end, .mine("Pack the tents"))
    }

    func testEnterOnAnEmptyBoxIsNotMine() throws {
        let d = claude()
        let r = performKeys([.enter], chat: "Weekend plan", left: weekend("Pack"), expect: "",
                            profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .notMine("输入框是空的，没有可发的字"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.pressed, 0)
        XCTAssertEqual(r.end, .empty)
    }

    func testEnterOnSomeonesWordsIsNotMine() throws {
        let d = claude("Pack the tent")
        let r = performKeys([.enter], chat: "Weekend plan", left: nil, expect: "Pack the tent",
                            profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .notMine("框里不是你留下的字，没按回车"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.end, .other)
        XCTAssertEqual(d.turns.count, 2)
    }

    func testEnterThatDoesNotShowIsUnconfirmedAndPressedOnce() throws {
        let d = claude("Pack the tent")
        d.pressAddsTurn = false; d.pressClearsBox = false
        let r = performKeys([.enter], chat: "Weekend plan", left: weekend("Pack the tent"), expect: "Pack the tent",
                            profile: try claudeProfile(), driver: d)
        guard case .unconfirmed(.noEffect, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.press])
        XCTAssertEqual(r.end, .mine("Pack the tent"))
        XCTAssertEqual(r.pressed, 1)
        XCTAssertEqual(d.pauses, Array(repeating: 0.5, count: 20))
    }

    func testEnterThatEmptiesTheBoxButDoesNotShowIsUnverifiable() throws {
        let d = claude("Pack the tent")
        d.pressAddsTurn = false
        let r = performKeys([.enter], chat: "Weekend plan", left: weekend("Pack the tent"), expect: "Pack the tent",
                            profile: try claudeProfile(), driver: d)
        guard case .unconfirmed(.unverifiable, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.press])
        XCTAssertEqual(r.end, .empty)
    }

    func testDeleteThenEnterSendsWhatIsLeft() throws {
        let d = claude("Pack the tentx")
        let r = performKeys([.delete, .enter], chat: "Weekend plan", left: weekend("Pack the tentx"),
                            expect: "Pack the tent", profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .sent)
        XCTAssertEqual(d.calls, [.focus, .setValue("Pack the tent"), .press])
        XCTAssertEqual(d.turns.last?.paragraphs, ["Pack the tent"])
        XCTAssertEqual(r.pressed, 2)
        XCTAssertEqual(r.end, .empty)
    }

    func testKeysOnMinimizedClaudeRestoreActivateOnce() throws {
        let d = claude("Pack the tent")
        d.isMinimized = true
        let r = performKeys([.delete], chat: "Weekend plan", left: weekend("Pack the tent"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .keys(changed: false))
        XCTAssertEqual(d.calls, [.restore, .activateAndReturn, .focus, .setValue("Pack the ten")])
        XCTAssertEqual(r.end, .mine("Pack the ten"))
        XCTAssertEqual(r.pressed, 1)
    }

    func testKeysOnMinimizedWithSomeoneAroundTouchNothing() throws {
        let d = claude("Pack the tent")
        d.isMinimized = true
        d.idle = [5]
        let r = performKeys([.delete], chat: "Weekend plan", left: weekend("Pack the tent"), expect: nil,
                            profile: try claudeProfile(), driver: d)
        guard case .humanBusy = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.pressed, 0)
        XCTAssertNil(r.end)
    }

    // Device acceptance 2026-12-13: Grok Bot ignored a posted Delete, so setValue apps set the value instead;
    // Return went the same way, so enter presses the send button in every app.

    func testGrokDeleteSetsTheValueWithoutTheLastCharacter() throws {
        let d = FakeDriver(.grok, title: "test", turns: history, input: "Pack the tent")
        let r = performKeys([.delete], chat: "test", left: LeftText(title: "test", text: "Pack the tent"), expect: nil,
                            profile: try grokProfile(), driver: d)
        XCTAssertEqual(r.outcome, .keys(changed: false))
        XCTAssertEqual(d.calls, [.focus, .setValue("Pack the ten")])
        XCTAssertFalse(d.calls.contains(.key(.delete)))
        XCTAssertEqual(r.end, .mine("Pack the ten"))
        XCTAssertEqual(r.pressed, 1)
    }

    func testGrokDeleteWhoseReadBackDiffersStopsAtKey() throws {
        let d = FakeDriver(.grok, title: "test", turns: history, input: "Pack the tent")
        d.lossyWrites = 1   // 写进去的是 "Pack the te"
        let r = performKeys([.delete, .delete], chat: "test", left: LeftText(title: "test", text: "Pack the tent"),
                            expect: nil, profile: try grokProfile(), driver: d)
        guard case .failed(.key, .partial, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [.focus, .setValue("Pack the ten")])
        XCTAssertEqual(r.pressed, 1)
        XCTAssertEqual(r.end, .other)
    }

    func testDeleteUpToALineBreakComparesWordsLikeTheRest() throws {
        let d = claude("Pack\nthe")
        let r = performKeys([.delete, .delete, .delete, .delete], chat: "Weekend plan", left: weekend("Pack\nthe"),
                            expect: nil, profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .keys(changed: false))
        XCTAssertEqual(d.calls.filter { if case .setValue = $0 { return true } else { return false } },
                       [.setValue("Pack\nth"), .setValue("Pack\nt"), .setValue("Pack\n"), .setValue("Pac")])
        XCTAssertEqual(r.end, .mine("Pac"))   // 末尾的换行不算字（boxWords），和它前面的字一起去掉
    }

    func testAntigravityDeleteStillPostsTheKey() throws {
        let d = anti("Run the")
        let r = performKeys([.delete], chat: "rapp-probe", left: probe("Run the"), expect: nil,
                            profile: try antiProfile(), driver: d)
        XCTAssertEqual(r.outcome, .keys(changed: false))
        XCTAssertEqual(d.calls, [.focus, .key(.delete)])
        XCTAssertEqual(r.end, .mine("Run th"))
    }

    func testEnterPressesSendInEveryApp() throws {
        let apps: [(FakeDriver, String, AppProfile)] = [
            (claude("Pack the tent"), "Weekend plan", try claudeProfile()),
            (FakeDriver(.grok, title: "test", turns: history, input: "Pack the tent"), "test", try grokProfile()),
            (anti("Pack the tent"), "rapp-probe", try antiProfile()),
        ]
        for (d, chat, profile) in apps {
            let r = performKeys([.enter], chat: chat, left: LeftText(title: chat, text: "Pack the tent"),
                                expect: "Pack the tent", profile: profile, driver: d)
            XCTAssertEqual(r.outcome, .sent, "\(d.app)")
            XCTAssertEqual(d.calls, [.press], "\(d.app)")
            XCTAssertEqual(d.turns.last?.paragraphs, ["Pack the tent"], "\(d.app)")
            XCTAssertEqual(r.end, .empty, "\(d.app)")
        }
    }

    func testEnterThatDoesNotShowIsPressedOnceInEveryApp() throws {
        let apps: [(FakeDriver, String, AppProfile)] = [
            (FakeDriver(.grok, title: "test", turns: history, input: "Pack the tent"), "test", try grokProfile()),
            (anti("Pack the tent"), "rapp-probe", try antiProfile()),
        ]
        for (d, chat, profile) in apps {
            d.pressAddsTurn = false; d.pressClearsBox = false
            let r = performKeys([.enter], chat: chat, left: LeftText(title: chat, text: "Pack the tent"),
                                expect: "Pack the tent", profile: profile, driver: d)
            guard case .unconfirmed(.noEffect, _) = r.outcome else { XCTFail("\(d.app) \(r)"); continue }
            XCTAssertEqual(d.calls, [.press], "\(d.app)")
            XCTAssertEqual(r.pressed, 1, "\(d.app)")
        }
    }

    func testEnterWithoutASendButtonIsRejectedAndPressesNothing() throws {
        let d = claude("Pack the tent")
        d.showSendButton = false
        let r = performKeys([.enter], chat: "Weekend plan", left: weekend("Pack the tent"), expect: "Pack the tent",
                            profile: try claudeProfile(), driver: d)
        guard case .failed(.key, .rejected, _) = r.outcome else { return XCTFail("\(r)") }
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.pressed, 0)
        XCTAssertEqual(d.input, "Pack the tent")
    }

    // MARK: - peek

    func testPeekGivesHostTextAndPressesNothing() throws {
        let d = claude("Pack the")
        let r = performPeek(chat: "Weekend plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .peeked("Pack the"))
        XCTAssertEqual(d.calls, [])
        XCTAssertEqual(r.end, .mine("Pack the"))
        XCTAssertEqual(r.title, "Weekend plan")
        XCTAssertEqual(r.pressed, 0)
    }

    func testPeekOfSomeonesWordsOrAnEmptyBoxIsNotMine() throws {
        let other = claude("draft")
        let r1 = performPeek(chat: "Weekend plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: other)
        XCTAssertEqual(r1.outcome, .notMine("框里不是你留下的字，没按回车"))
        XCTAssertEqual(other.calls, [])
        XCTAssertEqual(r1.end, .other)
        let empty = claude()
        let r2 = performPeek(chat: "Weekend plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: empty)
        XCTAssertEqual(r2.outcome, .notMine("输入框是空的，没有可发的字"))
        XCTAssertEqual(empty.calls, [])
        XCTAssertEqual(r2.end, .empty)
    }

    func testPeekOnMinimizedClaudeRestoresWithoutActivating() throws {
        let d = claude("Pack the")
        d.isMinimized = true
        let r = performPeek(chat: "Weekend plan", left: weekend("Pack the"), profile: try claudeProfile(), driver: d)
        XCTAssertEqual(r.outcome, .peeked("Pack the"))
        XCTAssertEqual(d.calls, [.restore])
    }
}
