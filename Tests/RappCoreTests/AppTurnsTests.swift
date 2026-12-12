import XCTest
@testable import RappCore

final class AppTurnsTests: XCTestCase {
    private func mine(_ s: String) -> Turn { Turn(mine: true, text: s) }
    private func theirs(_ s: String) -> Turn { Turn(mine: false, text: s) }

    // MARK: - turns

    func testClaudeTwoTurnsKeepTheTextAndDropTheNoise() throws {
        let w = claudeWindow(turns: [
            (true, ["Plan my weekend"]),
            (false, ["# Saturday", "- Hike in the morning", "- Lunch by the lake",
                     "```python\ndef pick():\n    return \"hike\"", "Have fun."]),
        ])
        let got = turns(w, profile: try claudeProfile())
        XCTAssertEqual(got, [
            mine("Plan my weekend"),
            theirs("Saturday\n• Hike in the morning\n• Lunch by the lake\npython\ndef pick():\n    return \"hike\"\nHave fun."),
        ])
        for noise in [claudeSummary, "You said", "Claude responded", "Show message actions", "Copy", "Retry", "AM"] {
            XCTAssertFalse(got.map(\.text).joined().contains(noise), noise)
        }
    }

    func testClaudeSummaryEchoGoesButTheSameWordsElsewhereStay() throws {
        let p = try claudeProfile()
        // The echo right after the summary button goes; the reply itself starting with the same words stays.
        XCTAssertEqual(turns(claudeWindow(turns: [(true, ["q"]), (false, [claudeSummary, "More."])]), profile: p),
                       [mine("q"), theirs("\(claudeSummary)\nMore.")])
        // Not right after the button: kept.
        let reply = axGroup("Message 1 of 1", [
            axHeading("Claude responded: x"),
            axGroup([axButton("Read 2 files")]), axGroup([axText("Between")]), axGroup([axText("Read 2 files")]),
        ])
        XCTAssertEqual(turns(UINode("AXWindow", [reply]), profile: p), [theirs("Between\nRead 2 files")])
        // Right after it: gone.
        let echoed = axGroup("Message 1 of 1", [
            axHeading("Claude responded: x"),
            axGroup([axButton("Read 2 files")]), axGroup([axText("Read 2 files")]), axGroup([axText("Body")]),
        ])
        XCTAssertEqual(turns(UINode("AXWindow", [echoed]), profile: p), [theirs("Body")])
    }

    func testClaudeReplyHeadingThatSaysYouSaidStaysAndDoesNotMakeItMine() throws {
        let w = claudeWindow(turns: [(true, ["q"]), (false, ["# You said: hello", "That is what you said."])])
        XCTAssertEqual(turns(w, profile: try claudeProfile()),
                       [mine("q"), theirs("You said: hello\nThat is what you said.")])
    }

    func testClaudeSpeakerHeadingAsADirectChild() throws {
        let w = UINode("AXWindow", [axGroup("Message 1 of 1", [
            axHeading("You said: mine", level: 3), axGroup([axText("mine")]),
        ])])
        XCTAssertEqual(turns(w, profile: try claudeProfile()), [mine("mine")])
    }

    func testClaudeSpeakerHeadingOneLevelDown() throws {
        let w = UINode("AXWindow", [axGroup("Message 1 of 1", [
            axGroup([axHeading("Claude responded: reply", level: 3), axGroup([axText("reply")])]),
            axButton("Show message actions"),
        ])])
        XCTAssertEqual(turns(w, profile: try claudeProfile()), [theirs("reply")])
    }

    func testClaudeWordsBeforeTheHeadingMeanNoSpeaker() throws {
        let w = UINode("AXWindow", [axGroup("Message 1 of 1", [
            axGroup([axText("words first")]),
            axGroup([axHeading("You said: x", level: 3), axGroup([axText("x")])]),
        ])])
        XCTAssertEqual(turns(w, profile: try claudeProfile()), [])
    }

    func testClaudeGroupWithoutASpeakerIsSkipped() throws {
        let w = UINode("AXWindow", [axGroup("Message 1 of 1", [axGroup([axText("no speaker")])])])
        XCTAssertEqual(turns(w, profile: try claudeProfile()), [])
    }

    func testAntigravityTwoTurnsLeaveOutTimesAndWorkedFor() throws {
        let w = antiWindow(turns: [(true, ["Rename the file"]), (false, ["Done.", "- a.txt is now b.txt"])])
        let got = turns(w, profile: try antiProfile())
        XCTAssertEqual(got, [mine("Rename the file"), theirs("Done.\n• a.txt is now b.txt")])
        for noise in ["just now", "Worked for 27s", "Undo", "Copy", "Good response"] {
            XCTAssertFalse(got.map(\.text).joined().contains(noise), noise)
        }
    }

    func testAntigravityReplyWithHeadingListCodeAndLinkReadsCompletely() throws {
        let w = antiWindow(turns: [
            (true, ["请写一段"]),
            (false, ["# 开头小节", "第一段正文。", "- 甲项", "- 乙项", "```\nlet a = 1\n    return a",
                     "看 [[示例链接]] 这里", "END-4"]),
        ])
        // The heading and the list hang straight off the turn's parent, like on the real app.
        let flat = try XCTUnwrap(w.children.first)
        XCTAssertTrue(flat.children.contains { $0.role == "AXHeading" && $0.name == "开头小节" })
        XCTAssertTrue(flat.children.contains { $0.role == "AXList" })
        XCTAssertEqual(turns(w, profile: try antiProfile()), [
            mine("请写一段"),
            theirs("开头小节\n第一段正文。\n• 甲项\n• 乙项\nlet a = 1\n    return a\n看 示例链接 这里\nEND-4"),
        ])
    }

    func testAntigravityMyTurnLeavesOutTheTime() throws {
        let w = antiWindow(turns: [(true, ["only my words"])])
        XCTAssertEqual(turns(w, profile: try antiProfile()), [mine("only my words")])
    }

    func testAntigravityWhileWorkingMyTurnIsExactlyWhatISent() throws {
        let w = antiWindow(turns: [(true, ["first"]), (false, ["ok"]), (true, ["second question"])], working: true)
        XCTAssertEqual(turns(w, profile: try antiProfile()), [mine("first"), theirs("ok"), mine("second question")])
    }

    func testGrokLeavesOutTheSpeakerName() throws {
        let w = grokWindow(turns: [(true, ["hi"]), (false, ["Hello there", "Second paragraph"])])
        XCTAssertEqual(turns(w, profile: try grokProfile()), [mine("hi"), theirs("Hello there\nSecond paragraph")])
    }

    func testGrokBotNameWithRegexCharacters() throws {
        let w = grokWindow(bot: "c++ (beta)?", turns: [(true, ["hi"]), (false, ["yo"])])
        XCTAssertEqual(turns(w, profile: try grokProfile()), [mine("hi"), theirs("yo")])
    }

    func testGrokBotNamedYouBotIsNotMine() throws {
        let w = grokWindow(bot: "You Bot", turns: [(true, ["hi"]), (false, ["yo"])])
        XCTAssertEqual(turns(w, profile: try grokProfile()), [mine("hi"), theirs("yo")])
    }

    func testGrokWithoutABotNameHasNoTurns() throws {
        XCTAssertEqual(turns(grokWindow(bot: nil, turns: [(true, ["hi"])]), profile: try grokProfile()), [])
    }

    func testGrokReadsTwelveAndTwentyFourHourTimes() throws {
        let w = UINode("AXWindow", [
            axHeading("test", level: 1),
            axGroup([
                grokTurn("You", at: "18:39", ["a"]),
                grokTurn("test", at: "18:40:05", ["b"]),
                grokTurn("You", at: "6:41 AM", ["c"]),
                grokTurn("test", at: "6:41:30\u{202F}PM", ["d"]),
                grokTurn("test", at: "yesterday", ["not a turn"]),
                grokTurn("someone", at: "6:42 PM", ["not a turn either"]),
            ]),
        ])
        XCTAssertEqual(turns(w, profile: try grokProfile()), [mine("a"), theirs("b"), mine("c"), theirs("d")])
    }

    // MARK: - replyAfter

    func testReplyAfterFindsTheReply() {
        XCTAssertEqual(replyAfter("hello", in: [mine("hello"), theirs("hi")]), .reply("hi"))
    }

    func testReplyAfterMessageMissing() {
        XCTAssertEqual(replyAfter("hello", in: [mine("something else"), theirs("hi")]), .messageMissing)
        XCTAssertEqual(replyAfter("   ", in: [mine(""), theirs("hi")]), .messageMissing)
    }

    func testReplyAfterForeign() {
        XCTAssertEqual(replyAfter("hello", in: [mine("hello"), theirs("hi"), mine("who wrote this")]), .foreign)
    }

    func testReplyAfterNoReply() {
        XCTAssertEqual(replyAfter("hello", in: [mine("hello")]), .noReply)
        XCTAssertEqual(replyAfter("hello", in: [mine("hello"), theirs(""), theirs("  ")]), .noReply)
    }

    func testReplyAfterJoinsTwoRepliesWithABlankLine() {
        XCTAssertEqual(replyAfter("hello", in: [mine("hello"), theirs("first"), theirs(""), theirs("second")]),
                       .reply("first\n\nsecond"))
    }

    func testReplyAfterMatchesALongMessageShownCutShort() {
        let sent = (1...60).map { "word\($0)" }.joined(separator: " ")
        let shown = String(sent.prefix(150)) + "…"
        XCTAssertEqual(replyAfter(sent, in: [mine(shown), theirs("ok")]), .reply("ok"))
        // Spaces and line breaks do not count; the first 100 other characters must be the same.
        XCTAssertEqual(replyAfter("a b\nc", in: [mine("abc"), theirs("ok")]), .reply("ok"))
        XCTAssertEqual(replyAfter(sent, in: [mine("x" + shown), theirs("ok")]), .messageMissing)
    }

    func testReplyAfterOldReplyDoesNotCount() {
        XCTAssertEqual(replyAfter("hello", in: [mine("hello"), theirs("old answer"), mine("hello")]), .noReply)
    }
}
