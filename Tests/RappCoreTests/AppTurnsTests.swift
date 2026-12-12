import XCTest
@testable import RappCore

final class AppTurnsTests: XCTestCase {
    private func profile(_ id: String) throws -> AppProfile {
        let url = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("gui/assets/app_actions.json")
        return try XCTUnwrap(AppProfile.decodeAll(Data(contentsOf: url)).first { $0.id == id })
    }

    private let asked: [FakeTurn] = [(true, ["问"]), (false, ["答一", "答二"])]
    private let askedTurns = [Turn(mine: true, text: "问"), Turn(mine: false, text: "答一\n答二")]

    func testClaudeTurnsDropSummaryAndChrome() throws {
        let window = claudeWindow(turns: asked)
        XCTAssertEqual(turns(window, profile: try profile("claude-desktop")), askedTurns)
    }

    func testAntigravityTurnsStopAtResponseActions() throws {
        let app = try profile("antigravity-app")
        XCTAssertEqual(turns(antiWindow(turns: asked), profile: app), askedTurns)
        // 第二轮问答：上一轮回复在工具组处结束，下一个标题照样接得上。
        XCTAssertEqual(turns(antiWindow(turns: asked + asked), profile: app), askedTurns + askedTurns)
    }

    func testAntigravityWorkingStatusIsNotPartOfAnyTurn() throws {
        let app = try profile("antigravity-app")
        let window = antiWindow(turns: [(true, ["问"])], busy: true)
        XCTAssertEqual(turns(window, profile: app), [Turn(mine: true, text: "问")])
        XCTAssertTrue(app.isBusy(window))
        // 状态后面接着的说话人标题照样算一轮。
        var list = window.children[0]
        list.children += antiWindow(turns: asked).children[0].children
        XCTAssertEqual(turns(list, profile: app), [Turn(mine: true, text: "问")] + askedTurns)
    }

    func testGrokTurnsSkipBotNameLabel() throws {
        let window = grokWindow(turns: asked)
        XCTAssertEqual(turns(window, profile: try profile("grok-bot")), askedTurns)
    }

    private let sectioned: [FakeTurn] = [(true, ["问"]), (false, ["## 第一节", "甲", "## 第二节", "乙"])]
    private let sectionedTurns = [Turn(mine: true, text: "问"),
                                  Turn(mine: false, text: "第一节\n甲\n第二节\n乙")]

    func testClaudeReplyKeepsContentHeadings() throws {
        let window = claudeWindow(turns: sectioned)
        XCTAssertEqual(turns(window, profile: try profile("claude-desktop")), sectionedTurns)
    }

    func testAntigravityReplyKeepsContentHeadings() throws {
        let window = antiWindow(turns: sectioned)
        XCTAssertEqual(turns(window, profile: try profile("antigravity-app")), sectionedTurns)
    }

    func testReplyAfterJoinsSeveralAssistantTurns() throws {
        let window = grokWindow(turns: [(true, ["问"]), (false, ["一"]), (false, ["二"])])
        let found = turns(window, profile: try profile("grok-bot"))
        XCTAssertEqual(replyAfter("问", in: found), .reply("一\n\n二"))
    }

    func testGrokStampAllowsNarrowSpaceBeforeMeridiem() throws {
        func narrowed(_ node: UINode) -> UINode {
            var node = node
            node.name = node.name.replacingOccurrences(of: " PM", with: "\u{202F}PM")
            node.children = node.children.map(narrowed)
            return node
        }
        let window = narrowed(grokWindow(turns: asked))
        XCTAssertEqual(turns(window, profile: try profile("grok-bot")), askedTurns)
    }

    func testClaudeDropsSpeakerHeadingKnownOnlyByValue() throws {
        func turn(_ speaker: String, _ body: String, _ index: Int) -> UINode {
            UINode("AXGroup", name: "Message \(index) of 2", [
                UINode("AXHeading", value: speaker + body, [UINode("AXStaticText", value: body)]),
                UINode("AXGroup", [UINode("AXStaticText", value: body)]),
            ])
        }
        let window = UINode("AXWindow", [turn("You said: ", "问", 1), turn("Claude responded: ", "答", 2)])
        XCTAssertEqual(turns(window, profile: try profile("claude-desktop")),
                       [Turn(mine: true, text: "问"), Turn(mine: false, text: "答")])
    }

    func testReplyAfterForeignMessage() {
        let found = [Turn(mine: true, text: "问"), Turn(mine: false, text: "答"), Turn(mine: true, text: "别人插的一句")]
        XCTAssertEqual(replyAfter("问", in: found), .foreignMessage)
    }

    func testReplyAfterIgnoresOlderReply() {
        let found = [Turn(mine: true, text: "旧问"), Turn(mine: false, text: "旧答"), Turn(mine: true, text: "新问")]
        XCTAssertEqual(replyAfter("新问", in: found), .noReply)
    }

    func testReplyAfterMissing() {
        XCTAssertEqual(replyAfter("问", in: []), .messageMissing)
        XCTAssertEqual(replyAfter("问", in: [Turn(mine: false, text: "问")]), .messageMissing)
        XCTAssertEqual(replyAfter(" \n", in: [Turn(mine: true, text: "")]), .messageMissing)
    }

    func testReplyAfterMatchesLongMessageByPrefix() {
        let sent = String(repeating: "长 句\n", count: 80)
        let shown = String(repeating: "长句", count: 55) + "…展开"
        let found = [Turn(mine: true, text: shown), Turn(mine: false, text: "收到")]
        XCTAssertEqual(replyAfter(sent, in: found), .reply("收到"))
    }
}
