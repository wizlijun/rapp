import XCTest
@testable import RappCore

final class AppReplyWatchTests: XCTestCase {
    private func watch(_ id: String, sent: String = "问") throws -> ReplyWatch {
        let url = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("gui/assets/app_actions.json")
        let apps = try AppProfile.decodeAll(Data(contentsOf: url))
        return ReplyWatch(profile: try XCTUnwrap(apps.first { $0.id == id }), sent: sent)
    }

    private let asked: [FakeTurn] = [(true, ["问"]), (false, ["答一", "答二"])]
    private let answer = "答一\n答二"

    private func states(_ watch: inout ReplyWatch, _ window: UINode, at times: [TimeInterval]) -> [WaitState] {
        times.map { watch.observe(window, now: $0) }
    }

    func testBusyMarkerHoldsEvenWhenTextStalls() throws {
        var w = try watch("antigravity-app")
        let times = stride(from: 0.0, through: 30, by: 1.5).map { $0 }
        XCTAssertEqual(states(&w, antiWindow(turns: asked, busy: true), at: times),
                       times.map { _ in .running })
    }

    func testAgentWorkingAloneStillBusy() throws {
        var w = try watch("antigravity-app")
        var window = antiWindow(turns: asked)
        window.children.append(UINode("AXStaticText", value: "Agent working"))
        XCTAssertEqual(states(&w, window, at: [0, 1.5, 3, 30]), [.running, .running, .running, .running])
    }

    func testDoneAfterThreeQuietReads() throws {
        var w = try watch("antigravity-app")
        XCTAssertEqual(states(&w, antiWindow(turns: asked, busy: true), at: [0, 1.5, 3]),
                       [.running, .running, .running])
        // 忙着时读到的正文不算数。
        XCTAssertEqual(states(&w, antiWindow(turns: asked), at: [4.5, 6, 7.5]),
                       [.running, .running, .done(answer)])
    }

    func testReadsCloserThanIntervalDoNotCount() throws {
        var w = try watch("claude-desktop")
        let window = claudeWindow(turns: asked)
        XCTAssertEqual(states(&w, window, at: [0, 0.1, 0.2]), [.running, .running, .running])
        // 靠得太近的读不清零，间隔从上一次算数的读起算。
        XCTAssertEqual(states(&w, window, at: [1.5, 3]), [.running, .done(answer)])
    }

    func testTextChangeRestartsCount() throws {
        var w = try watch("claude-desktop")
        let longer = claudeWindow(turns: [(true, ["问"]), (false, ["答一", "答二", "答三"])])
        XCTAssertEqual(states(&w, claudeWindow(turns: asked), at: [0, 1.5]), [.running, .running])
        // 两次算数的读之间变了，即使离得近也重数。
        XCTAssertEqual(states(&w, longer, at: [1.75, 3, 3.25, 4.75]),
                       [.running, .running, .running, .done(answer + "\n答三")])
    }

    func testNoReplyOrMissingMessageKeepsRunning() throws {
        var w = try watch("claude-desktop")
        for window in [claudeWindow(turns: []), claudeWindow(turns: [(true, ["问"])])] {
            XCTAssertEqual(states(&w, window, at: [0, 20, 40]), [.running, .running, .running])
        }
        // 中途读不到回复，之前数的作废。
        let full = claudeWindow(turns: asked)
        XCTAssertEqual(states(&w, full, at: [50, 51.5]), [.running, .running])
        XCTAssertEqual(w.observe(claudeWindow(turns: []), now: 53), .running)
        XCTAssertEqual(states(&w, full, at: [54.5, 56, 57.5]), [.running, .running, .done(answer)])
    }

    func testGrokReportsReceivedAfterTenSeconds() throws {
        var w = try watch("grok-bot")
        XCTAssertEqual(states(&w, grokWindow(turns: asked), at: [0, 9.9, 10]),
                       [.running, .running, .received(answer)])
    }

    func testGrokNeverDoneAndTextChangeRestartsTenSeconds() throws {
        var w = try watch("grok-bot")
        let longer = grokWindow(turns: [(true, ["问"]), (false, ["答一", "答二", "答三"])])
        XCTAssertEqual(states(&w, grokWindow(turns: asked), at: [0, 9]), [.running, .running])
        XCTAssertEqual(states(&w, longer, at: [9.5, 19, 19.5, 60]),
                       [.running, .running, .received(answer + "\n答三"), .received(answer + "\n答三")])
    }

    // 只靠弹框时忙标志还在；没有单独认确认框的代码。
    func testPermissionPromptNeverDone() throws {
        var w = try watch("claude-desktop")
        var window = claudeWindow(turns: asked, busy: true)
        window.children.append(UINode("AXButton", name: "Allow for this session"))
        XCTAssertEqual(states(&w, window, at: [0, 1.5, 3, 60]), [.running, .running, .running, .running])
    }

    func testReplyMentioningStopResponseIsNotBusy() throws {
        var w = try watch("claude-desktop")
        let window = claudeWindow(turns: [(true, ["问"]), (false, ["Stop response"])])
        XCTAssertEqual(states(&w, window, at: [0, 1.5, 3]), [.running, .running, .done("Stop response")])
    }

    func testForeignMessageSurfaces() throws {
        for busy in [false, true] {
            var w = try watch("claude-desktop")
            let window = claudeWindow(turns: asked + [(true, ["别人插的话"])], busy: busy)
            XCTAssertEqual(w.observe(window, now: 0), .foreignMessage)
        }
    }
}
