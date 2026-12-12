import RappCore
import XCTest

final class AppProfileTests: XCTestCase {
    private func shipped() throws -> [AppProfile] {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().appendingPathComponent("gui/assets/app_actions.json")
        return try AppProfile.decodeAll(Data(contentsOf: url))
    }

    private func profile(_ id: String) throws -> AppProfile {
        try XCTUnwrap(shipped().first { $0.id == id }, id)
    }

    func testShippedProfilesDecode() throws {
        let send = NodeSpec(role: "AXButton", text: "Send message")
        XCTAssertEqual(try shipped(), [
            AppProfile(id: "claude-desktop", bundleId: "com.anthropic.claudefordesktop", tested: "19.9903.1",
                       input: NodeSpec(role: "AXTextArea", text: "Write your prompt to Claude"), send: send,
                       write: .setValue, title: .headingAfter("Claude"), multiline: true, bmpOnly: false,
                       reply: .turns, busy: [NodeSpec(role: "AXButton", text: "Stop response")],
                       activateAfterRestore: false),
            AppProfile(id: "antigravity-app", bundleId: "com.google.antigravity", tested: "2.39.0",
                       input: NodeSpec(role: "AXTextArea", text: "Message input"), send: send,
                       write: .type, title: .window, multiline: false, bmpOnly: true,
                       reply: .headingSpans, busy: [NodeSpec(role: "AXButton", text: "Cancel (", prefix: true),
                              NodeSpec(role: "AXStaticText", text: "Agent working")],
                       activateAfterRestore: true),
            AppProfile(id: "grok-bot", bundleId: "com.anysphere.sand", tested: "1.11.1",
                       input: NodeSpec(role: "AXTextArea", text: "Prompt"), send: send,
                       write: .setValue, title: .firstHeading, multiline: true, bmpOnly: false,
                       reply: .stampedGroups, busy: [], activateAfterRestore: false),
        ])
    }

    func testOtherVersionsAndBrokenDataThrow() {
        for bad in [#"{"version":2,"apps":[]}"#, #"{"apps":[]}"#, #"{"version":1}"#,
                    #"{"version":1,"apps":[{"id":"x"}]}"#, "[]"] {
            XCTAssertThrowsError(try AppProfile.decodeAll(Data(bad.utf8)), bad)
        }
    }

    func testAntigravityRefusesMultilineAndAstral() throws {
        let anti = try profile("antigravity-app"), claude = try profile("claude-desktop")
        XCTAssertNil(anti.refusal(for: "单行 \"引号\" abc"))
        XCTAssertNotNil(anti.refusal(for: "两\n行"))
        XCTAssertNotNil(anti.refusal(for: "两\r\n行"))
        XCTAssertNotNil(anti.refusal(for: "带表情🙂"))
        XCTAssertNotNil(anti.refusal(for: "生僻字𠀀"))
        XCTAssertNil(claude.refusal(for: "两\n行🙂"))
    }

    func testEveryProfileRefusesBlankText() throws {
        for app in try shipped() { XCTAssertNotNil(app.refusal(for: "  \n "), app.id) }
    }

    func testSameMessageIgnoresBlankLinesOnly() {
        XCTAssertTrue(sameMessage("一\n\n二", "一\n二"))
        XCTAssertTrue(sameMessage("  一 \r\n \t\n二\n", "一\n二"))
        XCTAssertFalse(sameMessage("一二", "一\n二"))
        XCTAssertFalse(sameMessage("甲🙂乙", "甲乙"))
        XCTAssertFalse(sameMessage("a b", "ab"))
    }

    func testTitleRules() throws {
        let window = UINode("AXWindow", name: "rapp-probe - sotvault", [
            UINode("AXGroup", [UINode("AXHeading", name: "Chats"),
                               UINode("AXStaticText", value: "x")]),
            UINode("AXGroup", [UINode("AXHeading", name: "Claude"),
                               UINode("AXHeading", name: "Rapp Probe 介绍")]),
        ])
        XCTAssertEqual(try profile("antigravity-app").conversationTitle(in: window), "rapp-probe - sotvault")
        XCTAssertEqual(try profile("grok-bot").conversationTitle(in: window), "Chats")
        XCTAssertEqual(try profile("claude-desktop").conversationTitle(in: window), "Rapp Probe 介绍")

        for app in try shipped() { XCTAssertNil(app.conversationTitle(in: UINode("AXWindow")), app.id) }
        // "Claude" 标题要紧挨着在前面；隔了别的节点，或只在上一层，都不算。
        let apart = UINode("AXWindow", [UINode("AXHeading", name: "Claude"), UINode("AXGroup", [
            UINode("AXHeading", name: "甲"),
        ]), UINode("AXHeading", name: "乙")])
        XCTAssertNil(try profile("claude-desktop").conversationTitle(in: apart))
    }

    func testTitleMatchesIsCaseInsensitiveContainment() {
        XCTAssertTrue(titleMatches("Rapp-Probe - sotvault", chat: "rapp-probe"))
        XCTAssertTrue(titleMatches("Rapp Probe 介绍", chat: " probe 介绍 "))
        XCTAssertFalse(titleMatches("rapp", chat: "rapp-probe"))
        XCTAssertFalse(titleMatches("rapp-probe", chat: " \n "))
        XCTAssertFalse(titleMatches("rapp-probe", chat: ""))
    }
}
