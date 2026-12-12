import XCTest
import RappCore
@testable import RappSession

/// SF-261212-04: the rules of `ClipboardGate`, and a session that follows them. Only boards of this test's own are
/// touched, never the system's.
final class ClipboardGateTests: XCTestCase {
    private var t: TimeInterval = 100
    private func makeGate() -> ClipboardGate { ClipboardGate(now: { [unowned self] in self.t }) }
    private let cmd: UInt64 = 1 << 20

    private func front(_ g: ClipboardGate) {
        g.setActive(true)
        t += 2
    }

    func testCopyInUseIsWrittenAndOneMadeAwayIsNot() {
        let g = makeGate()
        XCTAssertEqual(g.clip("A"), .none)
        front(g)
        XCTAssertEqual(g.clip("B"), .write)
        g.setActive(false)
        t += 3
        XCTAssertEqual(g.clip("C"), .none)
        g.setActive(true)
        t += 0.1
        XCTAssertEqual(g.clip("queued"), .none)
        g.key(8, cmd)
        XCTAssertEqual(g.clip("mine"), .write)
    }

    func testCopyThenLeaveAtOnce() {
        let g = makeGate()
        front(g)
        g.key(7, cmd)
        t += 0.2
        g.setActive(false)
        t += 0.3
        XCTAssertEqual(g.clip("A"), .write)
        XCTAssertEqual(g.clip("B"), .none)
    }

    func testPaste() {
        let g = makeGate()
        front(g)
        XCTAssertEqual(g.paste("local"), .push)
        XCTAssertEqual(g.paste(nil), .key)
        XCTAssertEqual(g.paste("pw", concealed: true), .secret)
        XCTAssertEqual(g.paste(String(repeating: "x", count: (1 << 20) + 1)), .tooLong)
        XCTAssertEqual(g.clip("A"), .write)
        XCTAssertEqual(g.paste("A"), .key)
        g.setActive(false)
        g.setActive(true)
        XCTAssertEqual(g.paste("A"), .push)
    }

    func testRemoteOwnCopyIsPastedByTheRemote() {
        let g = makeGate()
        front(g)
        g.key(8, cmd)
        XCTAssertFalse(g.readsLocal())
        t += 2
        XCTAssertTrue(g.readsLocal())
        XCTAssertEqual(g.clip(nil), .none)
        XCTAssertFalse(g.readsLocal())
        g.localWrote()
        XCTAssertTrue(g.readsLocal())
        XCTAssertEqual(g.clip("cut", truncated: true), .tooLong)
    }

    func testPasteKey() {
        XCTAssertTrue(ClipboardGate.isPasteKey(9, cmd))
        XCTAssertTrue(ClipboardGate.isPasteKey(9, cmd | 0x100008))
        XCTAssertFalse(ClipboardGate.isPasteKey(9, cmd | (1 << 17)))
        XCTAssertFalse(ClipboardGate.isPasteKey(8, cmd))
    }

    // MARK: A session

    private var boards: [NSPasteboard] = []
    private var sessions: [EmbeddedSession] = []

    override func tearDown() {
        sessions.forEach { $0.close(reason: "quit") }
        boards.forEach { $0.releaseGlobally() }
        super.tearDown()
    }

    private final class Client {
        let link = FakeLink()
        let board = NSPasteboard(name: .init("rapp.test.\(UUID().uuidString)"))
        let queue = DispatchQueue(label: "test.clipboard")
        var session: EmbeddedSession!
        var string: String? { board.string(forType: .string) }
        func put(_ text: String, concealed: Bool = false) {
            board.clearContents()
            board.setString(text, forType: .string)
            if concealed { board.addTypes([.init("org.nspasteboard.ConcealedType")], owner: nil) }
        }
        /// Lets the session queue run dry. Main must keep turning meanwhile: the board is touched there (main.sync),
        /// so a `queue.sync` from here would never return.
        func settle() {
            for _ in 0..<2 {
                let done = XCTestExpectation(description: "session queue")
                queue.async { done.fulfill() }
                _ = XCTWaiter.wait(for: [done], timeout: 5)
                RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            }
        }
        func press(_ code: UInt16) {
            session.send(.key(keyCode: code, modifiers: 1 << 20, down: true))
            session.send(.key(keyCode: code, modifiers: 1 << 20, down: false))
            settle()
        }
        func feed(_ m: Message) {
            queue.async { [link] in link.feed(m) }
            settle()
        }
    }

    private func client() -> Client {
        let c = Client()
        c.session = EmbeddedSession(address: RemoteAddress(host: "127.0.0.1", port: 1, bundleID: "x", token: "t", mode: .color16),
                                    choice: .adaptive, backingScale: 2, link: c.link,
                                    pasteboard: LocalPasteboard(board: c.board), queue: c.queue)
        boards.append(c.board)
        sessions.append(c.session)
        c.session.start()
        c.settle()
        return c
    }

    /// The person has been in the window for a while.
    private func use(_ c: Client) {
        c.session.setClipboard(active: true)
        Thread.sleep(forTimeInterval: ClipboardGate.settle + 0.05)
    }

    private func clip(_ id: UInt32, _ text: String) -> Message { .clip(id: id, .text(text, truncated: false)) }

    func testSessionWritesOnlyWhileInUse() {
        let c = client()
        c.put("mine")
        c.feed(clip(1, "away"))
        XCTAssertEqual(c.string, "mine")
        use(c)
        XCTAssertEqual(c.string, "mine")  // coming to the window writes nothing
        c.feed(clip(2, "copied"))
        XCTAssertEqual(c.string, "copied")
    }

    func testSessionPushesOnPasteAndHoldsTheKeysBehind() {
        let c = client()
        use(c)
        c.put("local")
        c.press(9)
        c.session.send(.key(keyCode: 36, modifiers: 0, down: true))
        c.settle()
        guard case let .paste(seq, source)? = c.link.sent.last, case let .text(text) = source else {
            return XCTFail("no paste: \(c.link.sent)")
        }
        XCTAssertEqual(text, "local")
        c.feed(.pasted(seq: seq, error: ""))
        XCTAssertEqual(c.link.sent.last, .key(keyCode: 36, modifiers: 0, down: true))
        XCTAssertFalse(c.link.sent.contains(.key(keyCode: 9, modifiers: 1 << 20, down: false)))
    }

    func testSessionLeavesTheRemotesOwnCopyAndSecretsAlone() {
        let c = client()
        use(c)
        c.feed(clip(1, "theirs"))
        c.press(9)
        XCTAssertEqual(c.link.sent.filter { $0 == .key(keyCode: 9, modifiers: cmd, down: true) }.count, 1)
        c.put("pw", concealed: true)
        let before = c.link.sent.count
        c.press(9)
        XCTAssertEqual(c.link.sent.count, before)
    }
}
