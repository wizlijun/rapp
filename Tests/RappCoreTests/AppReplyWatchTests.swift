import XCTest
@testable import RappCore

final class AppReplyWatchTests: XCTestCase {
    private let chat = [(mine: true, paragraphs: ["hello"]), (mine: false, paragraphs: ["Hi! How can I help?"])]

    private func watch(_ p: AppProfile, _ seen: [(TimeInterval, UINode)], sent: String = "hello",
                       chat name: String) -> [WatchState] {
        var w = ReplyWatch(profile: p, sent: sent, chat: name)
        return seen.map { w.observe($0.1, at: $0.0) }
    }

    func testDoneAfterThreeSteadyReadsOneAndAHalfSecondsApart() throws {
        let win = claudeWindow(turns: chat)
        XCTAssertEqual(watch(try claudeProfile(), [(0, win), (1.5, win), (3.0, win)], chat: "Weekend plan"),
                       [.running, .running, .done("Hi! How can I help?")])
    }

    func testReadsCloserThanOneAndAHalfSecondsDoNotCount() throws {
        let win = claudeWindow(turns: chat)
        XCTAssertEqual(watch(try claudeProfile(), [(0, win), (0.1, win), (0.2, win), (1.5, win), (3.0, win)], chat: "Weekend plan"),
                       [.running, .running, .running, .running, .done("Hi! How can I help?")])
    }

    func testChangedTextStartsCountingAgain() throws {
        let a = claudeWindow(turns: [(true, ["hello"]), (false, ["Hi"])])
        let b = claudeWindow(turns: [(true, ["hello"]), (false, ["Hi there"])])
        XCTAssertEqual(watch(try claudeProfile(), [(0, a), (1.5, a), (3.0, b), (4.5, b), (6.0, b)], chat: "Weekend plan"),
                       [.running, .running, .running, .running, .done("Hi there")])
    }

    func testAntigravityCancelButtonKeepsItRunningForThirtySeconds() throws {
        let win = antiWindow(turns: chat, working: true)
            .removingAll { ($0.role == "AXHeading" && $0.name == "Agent working") || $0.value == "Working" }
        XCTAssertTrue(readText([win]).contains("Hi! How can I help?"))
        let seen = stride(from: 0.0, through: 30.0, by: 1.5).map { ($0, win) }
        XCTAssertEqual(watch(try antiProfile(), seen, chat: "rapp-probe"), Array(repeating: .running, count: seen.count))
    }

    func testAntigravityAgentWorkingHeadingAloneKeepsItRunning() throws {
        let win = antiWindow(turns: chat, working: true).removingAll { $0.role == "AXButton" && $0.name.hasPrefix("Cancel") }
        let seen = stride(from: 0.0, through: 6.0, by: 1.5).map { ($0, win) }
        XCTAssertEqual(watch(try antiProfile(), seen, chat: "rapp-probe"), Array(repeating: .running, count: seen.count))
    }

    func testClaudeAllowButtonAloneKeepsItRunning() throws {
        let win = claudeWindow(turns: chat, busy: ["Allow for this session"])
        let seen = stride(from: 0.0, through: 6.0, by: 1.5).map { ($0, win) }
        XCTAssertEqual(watch(try claudeProfile(), seen, chat: "Weekend plan"), Array(repeating: .running, count: seen.count))
    }

    func testStopResponseWrittenInTheReplyIsNotBusy() throws {
        let win = claudeWindow(turns: [(true, ["hello"]), (false, ["Press Stop response to stop me."])])
        XCTAssertEqual(watch(try claudeProfile(), [(0, win), (1.5, win), (3.0, win)], chat: "Weekend plan"),
                       [.running, .running, .done("Press Stop response to stop me.")])
    }

    func testGrokIsReceivedAfterTenQuietSecondsAndNeverDone() throws {
        let win = grokWindow(turns: chat)
        XCTAssertEqual(watch(try grokProfile(), [(0, win), (1.5, win), (3.0, win), (9.9, win), (10, win)], chat: "test"),
                       [.running, .running, .running, .running, .received("Hi! How can I help?")])
    }

    func testGrokTextChangeRestartsTheTenSeconds() throws {
        let a = grokWindow(turns: [(true, ["hello"]), (false, ["Hi"])])
        let b = grokWindow(turns: [(true, ["hello"]), (false, ["Hi there"])])
        XCTAssertEqual(watch(try grokProfile(), [(0, a), (9, b), (18.9, b), (19, b)], chat: "test"),
                       [.running, .running, .running, .received("Hi there")])
    }

    func testAnotherConversationIsOtherChatEvenWithTheSameWords() throws {
        let other = claudeWindow(title: "Other chat", turns: chat)
        XCTAssertEqual(watch(try claudeProfile(), [(0, other)], chat: "Weekend plan"), [.otherChat("Other chat")])
    }

    func testOtherChatStartsCountingAgain() throws {
        let p = try claudeProfile()
        let win = claudeWindow(turns: chat), other = claudeWindow(title: "Other chat", turns: chat)
        XCTAssertEqual(watch(p, [(0, win), (1.5, win), (3.0, other), (4.5, win), (6.0, win), (7.5, win)], chat: "Weekend plan"),
                       [.running, .running, .otherChat("Other chat"), .running, .running, .done("Hi! How can I help?")])
    }

    func testUnreadableTitleIsRunning() throws {
        let win = claudeWindow(title: nil, turns: chat)
        XCTAssertEqual(watch(try claudeProfile(), [(0, win), (1.5, win), (3.0, win)], chat: "Weekend plan"),
                       [.running, .running, .running])
    }

    func testSomeoneElsesMessageIsForeign() throws {
        let win = claudeWindow(turns: chat + [(mine: true, paragraphs: ["a message I did not send"])])
        XCTAssertEqual(watch(try claudeProfile(), [(0, win)], chat: "Weekend plan"), [.foreign])
    }

    func testNoReplyYetIsRunning() throws {
        let win = claudeWindow(turns: [(true, ["hello"])], busy: [])
        XCTAssertEqual(watch(try claudeProfile(), [(0, win), (1.5, win), (3.0, win)], chat: "Weekend plan"),
                       [.running, .running, .running])
    }

    func testCutWindowIsNeverDoneAndStartsCountingAgain() throws {
        let win = claudeWindow(turns: chat)
        var cut = win
        cut.cut = true
        XCTAssertEqual(watch(try claudeProfile(), [(0, win), (1.5, win), (3.0, cut), (4.5, win), (6.0, win), (7.5, win)], chat: "Weekend plan"),
                       [.running, .running, .running, .running, .running, .done("Hi! How can I help?")])
    }

    func testCutWindowIsNeverReceived() throws {
        let win = grokWindow(turns: chat)
        var cut = win
        cut.cut = true
        XCTAssertEqual(watch(try grokProfile(), [(0, win), (10, cut), (12, win), (22, win)], chat: "test"),
                       [.running, .running, .running, .received("Hi! How can I help?")])
    }

    func testPartOfTheNameIsAnotherChat() throws {
        let win = claudeWindow(turns: chat)
        XCTAssertEqual(watch(try claudeProfile(), [(0, win)], chat: "weekend"), [.otherChat("Weekend plan")])
    }
}
