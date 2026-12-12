import XCTest
@testable import RappCore

final class AppTreeTests: XCTestCase {
    private func t(_ s: String) -> UINode { UINode("AXStaticText", value: s) }
    private func g(_ kids: [UINode]) -> UINode { UINode("AXGroup", kids) }

    func testInlineNodesJoinAndBlocksBreak() {
        let tree = g([
            g([t("Hello "), UINode("AXLink", name: "u", [t("world")]), t("!")]),
            g([t("Second")]),
        ])
        XCTAssertEqual(readText([tree]), "Hello world!\nSecond")
        XCTAssertEqual(readText([g([t("a"), g([t("b")]), t("c")])]), "a\nb\nc")
        XCTAssertEqual(readText([t("x"), t("y"), g([t("z")])]), "xy\nz")
    }

    func testSkipsControlsButKeepsTheSameWordsInText() {
        let tree = g([
            t("点 Copy 或 Stop response"),
            UINode("AXButton", name: "Copy"),
            UINode("AXButton", name: "Stop response", [t("Stop response")]),
            UINode("AXToolbar", name: "Message actions", [UINode("AXButton", name: "Retry"), t("9:41 AM")]),
            UINode("AXPopUpButton", name: "Model", value: "Opus"),
            UINode("AXMenuButton", name: "More"),
            UINode("AXCheckBox", name: "Think", value: "1"),
            UINode("AXRadioButton", name: "Tab"),
            UINode("AXImage", name: "avatar"),
            UINode("AXTextArea", name: "Prompt", value: "draft"),
            UINode("AXTextField", name: "Search", value: "query"),
        ])
        XCTAssertEqual(readText([tree]), "点 Copy 或 Stop response")
    }

    func testCodeIndentIsKept() {
        let code = UINode("AXGroup", name: "python code", [
            UINode("AXButton", name: "Copy to clipboard"),
            g([t("def f():")]),
            g([t("    return 1  ")]),
        ])
        XCTAssertEqual(readText([code]), "def f():\n    return 1  ")
    }

    func testLinkTakesChildTextElseItsName() {
        XCTAssertEqual(readText([g([t("see "), UINode("AXLink", name: "ignored", [t("docs")]), t(" here")])]), "see docs here")
        XCTAssertEqual(readText([g([t("see "), UINode("AXLink", name: "the docs"), t(".")])]), "see the docs.")
    }

    func testStaticTextAndListMarkerTakeValueElseName() {
        XCTAssertEqual(readText([UINode("AXStaticText", name: "n", value: "v")]), "v")
        XCTAssertEqual(readText([UINode("AXStaticText", name: "n")]), "n")
        XCTAssertEqual(readText([g([UINode("AXListMarker", value: "1. "), t("one")])]), "1. one")
    }

    /// Real headings (all three apps, 2026-12-12): the words are in the name, the value is the level ("1"…"6").
    func testHeadingIsItsOwnLine() {
        let tree = g([t("before"), UINode("AXHeading", name: "Title", value: "2", [t("Title")]), t("after")])
        XCTAssertEqual(readText([tree]), "before\nTitle\nafter", "the name once, not again from the child")
        XCTAssertEqual(readText([g([t("a"), UINode("AXHeading", name: "Only name", value: "5"), t("b")])]), "a\nOnly name\nb")
        XCTAssertEqual(readText([g([t("a"), UINode("AXHeading", value: "3", [t("From kids")]), t("b")])]), "a\nFrom kids\nb")
    }

    func testHeadingLevelIsNeverText() {
        XCTAssertEqual(readText([g([t("a"), UINode("AXHeading", value: "4"), t("b")])]), "a\nb")
    }

    func testWhitespaceOnlyLinesAreDropped() {
        XCTAssertEqual(readText([g([g([t("  ")]), t("x"), g([t("\t")])])]), "x")
        XCTAssertEqual(readText([]), "")
    }

    func testFindAllWantsTheRoleAndHonoursPrefix() {
        let tree = g([
            t("Cancel (⌃C)"),
            g([UINode("AXButton", name: "Cancel (⌃C)")]),
            UINode("AXTextArea", name: "Prompt", value: "hi"),
            UINode("AXButton", name: "Cancel (now)"),
        ])
        XCTAssertEqual(findAll(NodeSpec(role: "AXButton", text: "Cancel (", prefix: true), in: tree), [[1, 0], [3]])
        XCTAssertEqual(findAll(NodeSpec(role: "AXButton", text: "Cancel ("), in: tree), [])
        XCTAssertEqual(findAll(NodeSpec(role: "AXButton", text: "Cancel (⌃C)"), in: tree), [[1, 0]])
        XCTAssertEqual(findAll(NodeSpec(role: "AXStaticText", text: "Cancel (⌃C)"), in: tree), [[0]])
        XCTAssertEqual(findAll(NodeSpec(role: "AXTextArea", text: "hi"), in: tree), [[2]], "value matches too")
        XCTAssertEqual(findAll(NodeSpec(role: "AXGroup", text: ""), in: tree), [[], [1]], "root first, document order")
    }

    func testNodeAtPathAndOutOfRange() {
        let tree = g([g([t("a"), t("b")])])
        XCTAssertEqual(node(at: [], in: tree), tree)
        XCTAssertEqual(node(at: [0, 1], in: tree), t("b"))
        XCTAssertNil(node(at: [1], in: tree))
        XCTAssertNil(node(at: [0, 2], in: tree))
        XCTAssertNil(node(at: [0, 1, 0], in: tree))
        XCTAssertNil(node(at: [-1], in: tree))
    }

    func testSameMessageIgnoresBlankLinesAndCRLFOnly() {
        XCTAssertTrue(sameMessage("a\nb", "a\nb"))
        XCTAssertTrue(sameMessage("a\n\nb\n", "a\nb"))
        XCTAssertTrue(sameMessage("a\r\nb", "a\nb"))
        XCTAssertTrue(sameMessage("\n", ""))
        XCTAssertTrue(sameMessage("a\n  \n\tb", "a\n\tb"))
        XCTAssertFalse(sameMessage("def f():\nreturn 1", "def f():\n    return 1"), "lost indent")
        XCTAssertFalse(sameMessage("hi ", "hi 👋"), "lost emoji")
        XCTAssertFalse(sameMessage("helo", "hello"), "one char short")
        XCTAssertFalse(sameMessage("hello ", "hello"), "trailing space counts")
        XCTAssertFalse(sameMessage("Hello", "hello"))
    }

    func testTitleMatchesWholeNames() {
        let anti = "rapp-probe - sotvault - A..."
        XCTAssertFalse(titleMatches(anti, chat: "sotvault", rule: .window))
        XCTAssertFalse(titleMatches(anti, chat: "Antigravity", rule: .window))
        XCTAssertFalse(titleMatches(anti, chat: "rapp", rule: .window))
        XCTAssertTrue(titleMatches(anti, chat: "rapp-probe", rule: .window))
        XCTAssertTrue(titleMatches(anti, chat: "  RAPP-probe ", rule: .window))
        XCTAssertTrue(titleMatches("Notion Style Blog Illustr...", chat: "Notion Style Blog Illustrations", rule: .window))
        XCTAssertTrue(titleMatches("Notion Style Blog Illustr…", chat: "notion style blog illustrations", rule: .headingAfter("Claude")))
        XCTAssertFalse(titleMatches("Notion Style Blog Illustr...", chat: "Notion Style", rule: .window))
        XCTAssertFalse(titleMatches("ACC-2 回复测试", chat: "测试", rule: .headingAfter("Claude")))
        XCTAssertTrue(titleMatches("ACC-2 回复测试", chat: "acc-2 回复测试", rule: .headingAfter("Claude")))
        XCTAssertTrue(titleMatches("Weekly Plan", chat: "weekly plan", rule: .firstHeading))
        XCTAssertFalse(titleMatches("Weekly Plan", chat: "plan", rule: .firstHeading))
        // Only a window title is cut at " - ".
        XCTAssertFalse(titleMatches("a - b", chat: "a", rule: .firstHeading))
        XCTAssertTrue(titleMatches("a - b", chat: "a - b", rule: .firstHeading))
        XCTAssertFalse(titleMatches("...", chat: "x", rule: .window))
        XCTAssertFalse(titleMatches("Weekly Plan", chat: "", rule: .window))
        XCTAssertFalse(titleMatches("Weekly Plan", chat: " \n\t", rule: .window))
    }

    func testChatNameIsTheComparablePartOfTheTitle() {
        let anti = "rapp-probe - sotvault - A..."
        XCTAssertEqual(chatName(anti, rule: .window), "rapp-probe")
        XCTAssertEqual(chatName("  Notion Style Blog Illustr... ", rule: .window), "Notion Style Blog Illustr...")
        XCTAssertEqual(chatName("a - b", rule: .firstHeading), "a - b")
        XCTAssertEqual(chatName("ACC-2 回复测试", rule: .headingAfter("Claude")), "ACC-2 回复测试")
        // What send hands back matches again.
        for t in [anti, "Notion Style Blog Illustr...", "plain"] {
            XCTAssertTrue(titleMatches(t, chat: chatName(t, rule: .window), rule: .window), t)
        }
    }

    func testWindowRuleAlsoTakesTheWholeWindowTitle() {
        let anti = "rapp-probe - sotvault - A..."
        XCTAssertTrue(titleMatches(anti, chat: anti, rule: .window))
        XCTAssertTrue(titleMatches(anti, chat: " RAPP-PROBE - sotvault - a... ", rule: .window))
        XCTAssertFalse(titleMatches(anti, chat: "rapp-probe - sotvault", rule: .window))
        XCTAssertFalse(titleMatches("a - b", chat: "a", rule: .firstHeading))
    }
}
