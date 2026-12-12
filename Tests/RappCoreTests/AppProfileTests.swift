import XCTest
@testable import RappCore

final class AppProfileTests: XCTestCase {
    private func shipped() throws -> [String: AppProfile] {
        let url = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().appendingPathComponent("gui/assets/app_actions.json")
        let all = try AppProfile.decodeAll(try Data(contentsOf: url))
        XCTAssertEqual(all.map(\.id), ["claude-desktop", "antigravity-app", "grok-bot"])
        return Dictionary(uniqueKeysWithValues: all.map { ($0.id, $0) })
    }

    private func spec(_ role: String, _ text: String, prefix: Bool = false) -> NodeSpec {
        NodeSpec(role: role, text: text, prefix: prefix)
    }

    func testShippedClaude() throws {
        let p = try XCTUnwrap(try shipped()["claude-desktop"])
        XCTAssertEqual(p.name, "Claude")
        XCTAssertEqual(p.bundleId, "com.anthropic.claudefordesktop")
        XCTAssertEqual(p.tested, "19.9903.1")
        XCTAssertEqual(p.input, spec("AXTextArea", "Write your prompt to Claude"))
        XCTAssertEqual(p.send, spec("AXButton", "Send message"))
        XCTAssertEqual(p.write, .setValue)
        XCTAssertEqual(p.box, .value)
        XCTAssertEqual(p.title, .headingAfter("Claude"))
        XCTAssertEqual(p.turns, .messageGroups)
        XCTAssertTrue(p.multiline); XCTAssertFalse(p.bmpOnly)
        XCTAssertEqual(p.busy, [spec("AXButton", "Stop response"), spec("AXButton", "Allow for this session")])
        XCTAssertFalse(p.activateAfterRestore)
        XCTAssertEqual(p.newChatTitles, ["New session", "New chat"])
        XCTAssertFalse(p.confirmEach)
    }

    func testShippedAntigravity() throws {
        let p = try XCTUnwrap(try shipped()["antigravity-app"])
        XCTAssertEqual(p.name, "Antigravity")
        XCTAssertEqual(p.bundleId, "com.google.antigravity")
        XCTAssertEqual(p.tested, "2.40.0")
        XCTAssertEqual(p.input, spec("AXTextArea", "Message input"))
        XCTAssertEqual(p.send, spec("AXButton", "Send message"))
        XCTAssertEqual(p.write, .type)
        XCTAssertEqual(p.box, .children)
        XCTAssertEqual(p.title, .window)
        XCTAssertEqual(p.turns, .headingSpans)
        XCTAssertFalse(p.multiline); XCTAssertTrue(p.bmpOnly)
        XCTAssertEqual(p.busy, [spec("AXButton", "Cancel (", prefix: true), spec("AXHeading", "Agent working")])
        XCTAssertTrue(p.activateAfterRestore)
        XCTAssertEqual(p.newChatTitles, [])
        XCTAssertFalse(p.confirmEach)
    }

    func testShippedGrokBot() throws {
        let p = try XCTUnwrap(try shipped()["grok-bot"])
        XCTAssertEqual(p.name, "Grok Bot")
        XCTAssertEqual(p.bundleId, "com.anysphere.sand")
        XCTAssertEqual(p.tested, "1.11.1")
        XCTAssertEqual(p.input, spec("AXTextArea", "Prompt"))
        XCTAssertEqual(p.send, spec("AXButton", "Send message"))
        XCTAssertEqual(p.write, .setValue)
        XCTAssertEqual(p.box, .value)
        XCTAssertEqual(p.title, .firstHeading)
        XCTAssertEqual(p.turns, .stampedGroups)
        XCTAssertTrue(p.multiline); XCTAssertFalse(p.bmpOnly)
        XCTAssertEqual(p.busy, [])
        XCTAssertFalse(p.activateAfterRestore)
        XCTAssertEqual(p.newChatTitles, [])
        XCTAssertTrue(p.confirmEach)
    }

    // MARK: decoding

    private let minimalApp = #"{"id":"x","name":"X App","bundleId":"com.example.x","tested":"1.0","input":{"role":"AXTextArea","text":"In"},"send":{"role":"AXButton","text":"Send"},"write":"setValue","box":"value","title":{"window":true},"turns":"messageGroups","multiline":true,"bmpOnly":false,"activateAfterRestore":false,"busy":[]}"#

    private func decode(app: String, version: String = "1") throws -> [AppProfile] {
        try AppProfile.decodeAll(Data(#"{"version":\#(version),"apps":[\#(app)]}"#.utf8))
    }

    /// The minimal app with one top-level key replaced (or removed with nil).
    private func app(_ key: String, _ json: String?) throws -> String {
        var o = try XCTUnwrap(try JSONSerialization.jsonObject(with: Data(minimalApp.utf8)) as? [String: Any])
        if let json { o[key] = try JSONSerialization.jsonObject(with: Data(json.utf8), options: .fragmentsAllowed) } else { o[key] = nil }
        return String(decoding: try JSONSerialization.data(withJSONObject: o), as: UTF8.self)
    }

    func testDefaultsForOptionalFields() throws {
        let p = try XCTUnwrap(try decode(app: minimalApp).first)
        XCTAssertEqual(p.newChatTitles, [])
        XCTAssertFalse(p.confirmEach)
        XCTAssertFalse(p.input.prefix)
        XCTAssertEqual(p.title, .window)
    }

    func testVersionTwoThrows() {
        XCTAssertThrowsError(try decode(app: minimalApp, version: "2"))
        XCTAssertThrowsError(try AppProfile.decodeAll(Data(#"{"apps":[]}"#.utf8)))
        XCTAssertThrowsError(try AppProfile.decodeAll(Data(#"{"version":1}"#.utf8)))
        XCTAssertThrowsError(try AppProfile.decodeAll(Data("not json".utf8)))
    }

    func testMissingInputThrows() throws {
        XCTAssertThrowsError(try decode(app: try app("input", nil)))
    }

    func testBoxIsRequiredAndKnown() throws {
        XCTAssertNoThrow(try decode(app: try app("box", #""children""#)))
        XCTAssertThrowsError(try decode(app: try app("box", nil)))
        XCTAssertThrowsError(try decode(app: try app("box", #""text""#)))
        XCTAssertThrowsError(try decode(app: try app("box", "true")))
    }

    func testBoxTextReadsValueOrChildren() throws {
        let s = try shipped()
        let claude = try XCTUnwrap(s["claude-desktop"]), ag = try XCTUnwrap(s["antigravity-app"])
        let stale = UINode("AXTextArea", name: "Message input", value: "半句话", [UINode("AXGroup", [UINode("AXStaticText", value: "Z")])])
        XCTAssertEqual(ag.boxText(stale), "Z")
        XCTAssertEqual(ag.boxText(UINode("AXTextArea", value: "半句话", [UINode("AXGroup")])), "")
        XCTAssertEqual(claude.boxText(stale), "半句话")
    }

    func testUnknownWriteThrows() throws {
        XCTAssertThrowsError(try decode(app: try app("write", #""paste""#)))
        XCTAssertThrowsError(try decode(app: try app("turns", #""chatBubbles""#)))
    }

    func testPrefixOfWrongTypeThrows() throws {
        XCTAssertThrowsError(try decode(app: try app("input", #"{"role":"AXTextArea","text":"In","prefix":"yes"}"#)))
        let p = try XCTUnwrap(try decode(app: try app("input", #"{"role":"AXTextArea","text":"In","prefix":true}"#)).first)
        XCTAssertTrue(p.input.prefix)
    }

    func testOtherWrongTypesThrow() throws {
        XCTAssertThrowsError(try decode(app: try app("multiline", #""yes""#)))
        XCTAssertThrowsError(try decode(app: try app("busy", #"{"role":"AXButton","text":"Stop"}"#)))
        XCTAssertThrowsError(try decode(app: try app("newChatTitles", "[1]")))
        XCTAssertThrowsError(try decode(app: try app("confirmEach", "1")))
        XCTAssertThrowsError(try decode(app: try app("name", "null")))
    }

    func testDuplicateOrEmptyIdThrows() throws {
        XCTAssertThrowsError(try decode(app: minimalApp + "," + minimalApp))
        XCTAssertThrowsError(try decode(app: try app("id", #""""#)))
        XCTAssertThrowsError(try decode(app: try app("id", #""  ""#)))
    }

    func testEmptySpecTextThrows() throws {
        XCTAssertThrowsError(try decode(app: try app("input", #"{"role":"AXTextArea","text":""}"#)))
        XCTAssertThrowsError(try decode(app: try app("send", #"{"role":"AXButton","text":""}"#)))
        XCTAssertThrowsError(try decode(app: try app("busy", #"[{"role":"AXButton","text":""}]"#)))
        XCTAssertThrowsError(try decode(app: try app("busy", #"[{"role":"AXButton","text":"","prefix":true}]"#)))
    }

    func testTitleForms() throws {
        XCTAssertEqual(try decode(app: try app("title", #"{"firstHeading":true}"#)).first?.title, .firstHeading)
        XCTAssertEqual(try decode(app: try app("title", #"{"headingAfter":"Claude"}"#)).first?.title, .headingAfter("Claude"))
        for bad in [#"{"window":false}"#, #"{"headingAfter":1}"#, #"{"lastHeading":true}"#, #""window""#, "{}",
                    #"{"window":true,"firstHeading":true}"#] {
            XCTAssertThrowsError(try decode(app: try app("title", bad)), bad)
        }
    }

    // MARK: behaviour

    func testMatches() throws {
        let all = Array(try shipped().values)
        func hits(_ q: String) -> [String] { all.filter { $0.matches(q) }.map(\.id).sorted() }
        XCTAssertEqual(hits("claude"), ["claude-desktop"])
        XCTAssertEqual(hits("Grok Bot"), ["grok-bot"])
        XCTAssertEqual(hits("grokbot"), ["grok-bot"])
        XCTAssertEqual(hits("grok"), ["grok-bot"])
        XCTAssertEqual(hits("antigravity-app"), ["antigravity-app"])
        XCTAssertEqual(hits("ANTIGRAVITY"), ["antigravity-app"])
        XCTAssertEqual(hits("claude-desktop"), ["claude-desktop"])
        for q in ["gpt", "bot", "", " - "] { XCTAssertEqual(hits(q), [], q) }
    }

    func testRefusal() throws {
        let s = try shipped()
        let ag = try XCTUnwrap(s["antigravity-app"]), claude = try XCTUnwrap(s["claude-desktop"])
        XCTAssertEqual(ag.refusal(for: "line one\nline two"), "这个应用只能发单行，去掉换行再发")
        XCTAssertEqual(ag.refusal(for: "line one\rline two"), "这个应用只能发单行，去掉换行再发")
        XCTAssertEqual(ag.refusal(for: "nice 👍"), "这个应用打不进表情和生僻字，会丢字，去掉再发")
        XCTAssertEqual(ag.refusal(for: "生僻字 𠀀"), "这个应用打不进表情和生僻字，会丢字，去掉再发")
        XCTAssertNil(ag.refusal(for: #"say "hi" and 'bye'"#))
        XCTAssertNil(claude.refusal(for: "line one\nline two 👍"))
        for blank in ["", "   ", "\n\t "] {
            XCTAssertNotNil(ag.refusal(for: blank), blank)
            XCTAssertNotNil(claude.refusal(for: blank), blank)
        }
    }

    func testConversationTitleHeadingAfter() throws {
        let p = try XCTUnwrap(try shipped()["claude-desktop"])
        // Real shape: name holds the words, value the level.
        let win = UINode("AXWindow", name: "Claude", [
            UINode("AXHeading", name: "Recents", value: "2"),
            UINode("AXGroup", [UINode("AXHeading", name: "Claude", value: "1", [UINode("AXStaticText", value: "Claude")]),
                               UINode("AXHeading", name: "Trip plan", value: "2", [UINode("AXStaticText", value: "Trip plan")])]),
        ])
        XCTAssertEqual(p.conversationTitle(in: win), "Trip plan")
        let gap = UINode("AXWindow", name: "Claude", [
            UINode("AXGroup", [UINode("AXHeading", name: "Claude", value: "1"), UINode("AXStaticText", value: "x"),
                               UINode("AXHeading", name: "Trip plan", value: "2")]),
        ])
        XCTAssertNil(p.conversationTitle(in: gap), "only the sibling right after counts")
        XCTAssertNil(p.conversationTitle(in: UINode("AXWindow", name: "Claude", [UINode("AXHeading", name: "Trip plan", value: "2")])))
        let levelOnly = UINode("AXWindow", [UINode("AXGroup", [UINode("AXHeading", name: "Claude", value: "1"),
                                                               UINode("AXHeading", value: "2")])])
        XCTAssertNil(p.conversationTitle(in: levelOnly), "the level is not a title")
    }

    func testConversationTitleWindowAndFirstHeading() throws {
        let s = try shipped()
        let win = UINode("AXWindow", name: "rapp-probe - sotvault - A...", [
            UINode("AXGroup", [UINode("AXHeading", name: "test", value: "2")]),
            UINode("AXHeading", name: "Later", value: "1"),
        ])
        XCTAssertEqual(try XCTUnwrap(s["antigravity-app"]).conversationTitle(in: win), "rapp-probe - sotvault - A...")
        XCTAssertEqual(try XCTUnwrap(s["grok-bot"]).conversationTitle(in: win), "test")
        XCTAssertEqual(try XCTUnwrap(s["grok-bot"]).conversationTitle(in: UINode("AXWindow", [
            UINode("AXHeading", value: "2", [UINode("AXStaticText", value: "kid name")])])), "kid name")
        XCTAssertNil(try XCTUnwrap(s["grok-bot"]).conversationTitle(in: UINode("AXWindow", name: "w")))
        XCTAssertNil(try XCTUnwrap(s["antigravity-app"]).conversationTitle(in: UINode("AXWindow")))
    }

    func testIsBusy() throws {
        let s = try shipped()
        let claude = try XCTUnwrap(s["claude-desktop"]), ag = try XCTUnwrap(s["antigravity-app"])
        let quiet = UINode("AXWindow", [UINode("AXGroup", [UINode("AXStaticText", value: "Stop response"),
                                                          UINode("AXStaticText", value: "Cancel (⌃C)")])])
        XCTAssertFalse(claude.isBusy(quiet), "the words in text are not the button")
        XCTAssertFalse(ag.isBusy(quiet))
        XCTAssertTrue(claude.isBusy(UINode("AXWindow", [UINode("AXGroup", [UINode("AXButton", name: "Stop response")])])))
        XCTAssertTrue(claude.isBusy(UINode("AXWindow", [UINode("AXButton", name: "Allow for this session")])))
        XCTAssertTrue(ag.isBusy(UINode("AXWindow", [UINode("AXButton", name: "Cancel (⌃C)")])))
        XCTAssertTrue(ag.isBusy(UINode("AXWindow", [UINode("AXHeading", name: "Agent working", value: "5")])))
        XCTAssertFalse(try XCTUnwrap(s["grok-bot"]).isBusy(quiet))
    }

    func testIsNewChat() throws {
        let p = try XCTUnwrap(try shipped()["claude-desktop"])
        XCTAssertTrue(p.isNewChat("New session"))
        XCTAssertTrue(p.isNewChat("new CHAT"))
        XCTAssertFalse(p.isNewChat("New session about cats"))
        XCTAssertFalse(try XCTUnwrap(try shipped()["grok-bot"]).isNewChat("New chat"))
    }
}
