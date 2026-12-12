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
            AppProfile(id: "claude-desktop", name: "Claude", bundleId: "com.anthropic.claudefordesktop", tested: "19.9903.1",
                       input: NodeSpec(role: "AXTextArea", text: "Write your prompt to Claude"), send: send,
                       write: .setValue, title: .headingAfter("Claude"), multiline: true, bmpOnly: false,
                       reply: .turns, busy: [NodeSpec(role: "AXButton", text: "Stop response"),
                              NodeSpec(role: "AXButton", text: "Allow for this session")],
                       activateAfterRestore: false, newChatTitles: ["New session", "New chat"]),
            AppProfile(id: "antigravity-app", name: "Antigravity", bundleId: "com.google.antigravity", tested: "2.40.0",
                       input: NodeSpec(role: "AXTextArea", text: "Message input"), send: send,
                       write: .type, title: .window, multiline: false, bmpOnly: true,
                       reply: .headingSpans, busy: [NodeSpec(role: "AXButton", text: "Cancel (", prefix: true),
                              NodeSpec(role: "AXStaticText", text: "Agent working")],
                       activateAfterRestore: true),
            AppProfile(id: "grok-bot", name: "Grok Bot", bundleId: "com.anysphere.sand", tested: "1.11.1",
                       input: NodeSpec(role: "AXTextArea", text: "Prompt"), send: send,
                       write: .setValue, title: .firstHeading, multiline: true, bmpOnly: false,
                       reply: .stampedGroups, busy: [], activateAfterRestore: false),
        ])
    }

    func testProfileNames() throws {
        let apps = try shipped()
        for (query, id) in [("claude", "claude-desktop"), ("Grok Bot", "grok-bot"), ("grokbot", "grok-bot"),
                            ("grok", "grok-bot"), ("antigravity-app", "antigravity-app"),
                            ("antigravity", "antigravity-app")] {
            XCTAssertEqual(apps.filter { $0.matches(query) }.map(\.id), [id], query)
        }
        for query in ["gpt", "bot", "", " - "] {
            XCTAssertEqual(apps.filter { $0.matches(query) }.map(\.id), [], query)
        }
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

    func testPrefixOfWrongTypeThrows() throws {
        func document(_ extra: String) -> Data {
            Data("""
            {"version":1,"apps":[{"id":"x","name":"X","bundleId":"b","tested":"1",
              "input":{"role":"AXTextArea","text":"i"},"send":{"role":"AXButton","text":"s"\(extra)},
              "write":"type","title":{"rule":"window"},"multiline":true,"bmpOnly":false,
              "reply":"turns","busy":[],"activateAfterRestore":false}]}
            """.utf8)
        }
        XCTAssertEqual(try AppProfile.decodeAll(document("")).first?.send.prefix, false)
        XCTAssertEqual(try AppProfile.decodeAll(document(#","prefix":true"#)).first?.send.prefix, true)
        for bad in [#","prefix":"true""#, #","prefix":1"#, #","prefix":null"#] {
            XCTAssertThrowsError(try AppProfile.decodeAll(document(bad)), bad)
        }
    }

    func testNewChatTitlesIsOptionalButTyped() throws {
        func document(_ extra: String) -> Data {
            Data("""
            {"version":1,"apps":[{"id":"x","name":"X","bundleId":"b","tested":"1",
              "input":{"role":"AXTextArea","text":"i"},"send":{"role":"AXButton","text":"s"},
              "write":"type","title":{"rule":"window"},"multiline":true,"bmpOnly":false,
              "reply":"turns","busy":[],"activateAfterRestore":false\(extra)}]}
            """.utf8)
        }
        XCTAssertEqual(try AppProfile.decodeAll(document("")).first?.newChatTitles, [])
        XCTAssertEqual(try AppProfile.decodeAll(document(#","newChatTitles":["新"]"#)).first?.newChatTitles, ["新"])
        for bad in [#","newChatTitles":"新""#, #","newChatTitles":[1]"#, #","newChatTitles":null"#] {
            XCTAssertThrowsError(try AppProfile.decodeAll(document(bad)), bad)
        }
    }

    func testSameMessageIgnoresBlankLinesOnly() {
        XCTAssertTrue(sameMessage("一\n\n二", "一\n二"))
        XCTAssertTrue(sameMessage("一\r\n \t\n二\n", "一\n二"))
        XCTAssertFalse(sameMessage("if a:\nb()", "if a:\n    b()"))
        XCTAssertFalse(sameMessage("一 ", "一"))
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
