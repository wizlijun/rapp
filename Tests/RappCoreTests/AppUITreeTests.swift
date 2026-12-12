import RappCore
import XCTest

final class AppUITreeTests: XCTestCase {
    func testPlainTextJoinsInlineRunsAndSeparatesBlocks() {
        let body = [UINode("AXGroup", [UINode("AXStaticText", value: "先说"), UINode("AXStaticText", value: "结论")]),
                    UINode("AXList", [UINode("AXGroup", [UINode("AXListMarker", value: "1. "), UINode("AXStaticText", value: "第一条")])])]
        XCTAssertEqual(plainText(body), "先说结论\n1. 第一条")
    }

    func testPlainTextSkipsChromeButKeepsSameWordsInBody() {
        let body = [UINode("AXButton", name: "Ran a command", [UINode("AXStaticText", value: "2 steps")]),
                    UINode("AXGroup", [UINode("AXStaticText", value: "点 Copy 或 Stop response")]),
                    UINode("AXToolbar", name: "Message actions", [UINode("AXStaticText", value: "6:40 PM")])]
        XCTAssertEqual(plainText(body), "点 Copy 或 Stop response")
    }

    func testPlainTextKeepsHeadingsAsBlocks() {
        let body = [UINode("AXStaticText", value: "前"),
                    UINode("AXHeading", name: "忽略的名字", [UINode("AXStaticText", value: "小节"), UINode("AXStaticText", value: "一")]),
                    UINode("AXHeading", name: "只有名字"),
                    UINode("AXStaticText", value: "后")]
        XCTAssertEqual(plainText(body), "前\n小节一\n只有名字\n后")
    }

    func testPlainTextTakesLinkChildrenAndDropsEmptyBlocks() {
        let body = [UINode("AXGroup", [UINode("AXStaticText", value: "看"),
                                       UINode("AXLink", name: "说明页", [UINode("AXStaticText", value: "这里")]),
                                       UINode("AXLink", name: "或那里")]),
                    UINode("AXGroup"),
                    UINode("AXGroup", [UINode("AXStaticText", value: "完")])]
        XCTAssertEqual(plainText(body), "看这里或那里\n完")
    }

    func testLinkWithSilentChildrenFallsBackToNameThenValue() {
        let body = [UINode("AXStaticText", value: "看"),
                    UINode("AXLink", name: "说明页", [UINode("AXImage")]),
                    UINode("AXLink", value: "或那里", [UINode("AXGroup")])]
        XCTAssertEqual(plainText(body), "看说明页或那里")
    }

    func testFindMatchesNameOrValueWithRole() {
        let root = UINode("AXWindow", [UINode("AXStaticText", value: "Cancel (⌃C)"), UINode("AXButton", name: "Cancel (⌃C)")])
        XCTAssertEqual(findAll(NodeSpec(role: "AXButton", text: "Cancel (", prefix: true), in: root), [[1]])
    }

    func testFindReturnsPathsInDocumentOrder() {
        let root = UINode("AXWindow", [UINode("AXGroup", [UINode("AXStaticText", value: "Send")]),
                                       UINode("AXButton", name: "Send"),
                                       UINode("AXButton", name: "Send now")])
        let paths = findAll(NodeSpec(text: "Send"), in: root)
        XCTAssertEqual(paths, [[0, 0], [1]])
        XCTAssertEqual(node(at: paths[0], in: root)?.value, "Send")
        XCTAssertEqual(node(at: [], in: root), root)
        XCTAssertNil(node(at: [0, 1], in: root))
        XCTAssertNil(node(at: [-1], in: root))
    }
}
