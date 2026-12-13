import AppKit
import XCTest
import RappCore
@testable import RappSession

/// A MessageLink that may be fed and read from any thread.
private final class SafeLink: MessageLink {
    var onMessage: ((Message) -> Void)?
    var onClosed: ((String) -> Void)?
    var onBytes: ((Int) -> Void)?
    var density: Float = 1
    private let lock = NSLock()
    private var log = [Message]()

    func start() {}
    func send(_ message: Message) { lock.withLock { log.append(message) } }
    func cancel() {}
    var sent: [Message] { lock.withLock { log } }
}

private final class Box<T> {
    private let lock = NSLock()
    private var value: T
    init(_ value: T) { self.value = value }
    var get: T { lock.withLock { value } }
    func set(_ f: (inout T) -> Void) { lock.withLock { f(&value) } }
}

/// The clipboard of an embedded session against SF-261212-04's cases (#n), the three new ones (new 1–3), and how a
/// paste key holds back what follows it. Each session has a board of its own (never the general one) and a clock the
/// test moves. A session queue reaches the board on main, so the main thread is never blocked here: it spins.
final class EmbeddedSessionClipTests: XCTestCase {
    private let cmd = clipCommand, shift = clipShift, ctrl = clipControl
    private var boards = [NSPasteboard]()
    private var sessions = [EmbeddedSession]()
    private let clock = Box(0)

    override func tearDown() {
        boards.forEach { $0.releaseGlobally() }
        boards = []
        sessions = []
        super.tearDown()
    }

    private struct Remote {
        let s: EmbeddedSession
        let q: DispatchQueue
        let link: SafeLink
        let board: NSPasteboard
        let pasteboard: LocalPasteboard
        let events: Box<[SessionEvent]>
    }

    /// A session to a machine whose host takes `clipSet` unless `clipSet` is false, and `clipHold` when `clipMenu`;
    /// `board` shared when given.
    private func remote(clipSet: Bool = true, clipMenu: Bool = false, keys: ClipKeys = .mac,
                        board shared: NSPasteboard? = nil, ready: Bool = true) -> Remote {
        let board = shared ?? NSPasteboard(name: .init("rapp.test.\(UUID().uuidString)"))
        if shared == nil { boards.append(board) }
        let link = SafeLink()
        let q = DispatchQueue(label: "test.clip.\(sessions.count)")
        let pasteboard = LocalPasteboard(board: board)
        let s = EmbeddedSession(address: RemoteAddress(host: "127.0.0.1", port: 1, bundleID: "x", token: "t", mode: .color16),
                                choice: .adaptive, backingScale: 2, link: link, pasteboard: pasteboard, queue: q)
        let events = Box([SessionEvent]())
        s.onEvent = { e in events.set { $0.append(e) } }
        s.clipSync = ClipSync(nowMs: { [clock] in clock.get })
        s.clipPutTimeout = 2
        s.clipHintFor = 30
        sessions.append(s)
        s.start()
        s.setClipboard(carrier: nil, keys: keys, clipSet: clipSet, clipMenu: clipMenu)
        let r = Remote(s: s, q: q, link: link, board: board, pasteboard: pasteboard, events: events)
        if ready { feed(r, .ready(appName: "A", width: 100, height: 100)) }
        return r
    }

    // MARK: Helpers

    /// Spins main (where the boards are) until `done`, at most 3 s.
    private func spin(until done: () -> Bool, _ what: String = "", file: StaticString = #filePath, line: UInt = #line) {
        let end = Date().addingTimeInterval(3)
        while !done() {
            if Date() > end { return XCTFail("timed out: \(what)", file: file, line: line) }
            RunLoop.main.run(until: Date().addingTimeInterval(0.005))
        }
    }

    /// Everything queued on `r`'s queue so far has run.
    private func drain(_ r: Remote) {
        let done = Box(false)
        r.q.async { done.set { $0 = true } }
        spin(until: { done.get }, "drain")
    }

    private func feed(_ r: Remote, _ m: Message) {
        r.q.async { r.link.onMessage?(m) }
        drain(r)
    }

    /// The window of `r`'s machine in use for a while (a change now is the person's).
    private func inUse(_ r: Remote) {
        r.s.clipSync.setActive(true)
        clock.set { $0 += 1000 }
    }

    private func away(_ r: Remote, for ms: Int) {
        r.s.clipSync.setActive(false)
        clock.set { $0 += ms }
    }

    private func key(_ r: Remote, _ code: UInt16, _ mods: UInt64 = 0, down: Bool) {
        r.s.send(.key(keyCode: code, modifiers: mods, down: down))
    }

    /// A press and release of `code` with `mods`, then whatever the session sends for it.
    private func press(_ r: Remote, _ code: UInt16, _ mods: UInt64) {
        key(r, code, mods, down: true)
        key(r, code, mods, down: false)
        drain(r)
    }

    /// Copied on this Mac (another app's copy).
    private func copyHere(_ r: Remote, _ text: String) {
        r.board.clearContents()
        r.board.setString(text, forType: .string)
    }

    private func copyPasswordHere(_ r: Remote, _ text: String) {
        r.board.clearContents()
        r.board.declareTypes([.string, .init("org.nspasteboard.ConcealedType")], owner: nil)
        r.board.setString(text, forType: .string)
    }

    private func copyImageHere(_ r: Remote) {
        r.board.clearContents()
        r.board.setData(Data([0x89, 0x50, 0x4E, 0x47]), forType: .png)
    }

    /// What `r` sent that the clipboard is about: keys, clipboard writes, pastes and mouse presses.
    private func wire(_ r: Remote) -> [String] {
        r.link.sent.compactMap { m -> String? in
            switch m {
            case let .key(code, _, down): return "key \(code) \(down ? "down" : "up")"
            case let .clipSet(_, .text(t)): return "clipSet \(t)"
            case let .clipSet(_, .item(i)): return "clipSet item \(i)"
            case let .clipHold(t): return "clipHold \(t)"
            case let .paste(_, .text(t)): return "paste \(t)"
            case let .paste(_, .item(i)): return "paste item \(i)"
            case let .mouse(kind, button, _, _, _, _): return "mouse \(button) \(kind)"
            default: return nil
            }
        }
    }

    /// The seq of the last `clipSet` / `paste` `r` sent.
    private func lastSeq(_ r: Remote) -> UInt32? {
        r.link.sent.reversed().lazy.compactMap { m -> UInt32? in
            switch m {
            case let .clipSet(seq, _), let .paste(seq, _): return seq
            default: return nil
            }
        }.first
    }

    /// A answers the last `clipSet` / `paste`.
    private func answer(_ r: Remote, error: String = "") {
        spin(until: { lastSeq(r) != nil }, "a clipSet or paste")
        guard let seq = lastSeq(r) else { return }
        feed(r, .pasted(seq: seq, error: error))
        drain(r)
    }

    private func statuses(_ r: Remote) -> [String] {
        r.events.get.compactMap { if case let .transferStatus(s?) = $0 { return s } else { return nil } }
    }

    private func text(_ r: Remote) -> String? { r.board.string(forType: .string) }

    // MARK: Copies made there (#2 #4–#9 #14)

    func test02CopiedThereWhileInUseIsWrittenHere() {
        let r = remote()
        inUse(r)
        feed(r, .clip(id: 1, .text("A", truncated: false)))
        XCTAssertEqual(text(r), "A")
    }

    func test04SwitchingToItAndBackLeavesThisClipboard() {
        let r = remote()
        copyHere(r, "L")
        let count = r.board.changeCount
        r.s.clipSync.setActive(true)
        clock.set { $0 += 300 }
        // A change from before the switch, arriving just after it.
        feed(r, .clip(id: 1, .text("old", truncated: false)))
        away(r, for: 100)
        XCTAssertEqual(text(r), "L")
        XCTAssertEqual(r.board.changeCount, count)
    }

    func test05AProgramsChangeWhileNotInUseIsNotSentNorLater() {
        let r = remote()
        copyHere(r, "L")
        feed(r, .clip(id: 1, .text("B", truncated: false)))
        inUse(r)
        drain(r)
        XCTAssertEqual(text(r), "L")
    }

    func test06InUseAndUntouchedAProgramsChangeCounts() {
        let r = remote()
        inUse(r)
        clock.set { $0 += 60000 }
        feed(r, .clip(id: 1, .text("P", truncated: false)))
        XCTAssertEqual(text(r), "P")
    }

    func test07SomeoneCopyingAtTheRemoteWhileThisWindowIsNotInUse() {
        let r = remote()
        copyHere(r, "L")
        inUse(r)
        away(r, for: 5000)
        feed(r, .clip(id: 1, .text("theirs", truncated: false)))
        XCTAssertEqual(text(r), "L")
    }

    func test08TwoClientsOnlyTheOneInUseGetsTheCopyAndEachPastesItsOwn() {
        let a = remote(), b = remote()
        copyHere(b, "b's")
        inUse(a)
        feed(a, .clip(id: 1, .text("A", truncated: false)))
        feed(b, .clip(id: 1, .text("A", truncated: false)))
        XCTAssertEqual(text(a), "A")
        XCTAssertEqual(text(b), "b's")
        // b pastes there: its own text goes.
        away(a, for: 10)
        inUse(b)
        press(b, 9, cmd)
        spin(until: { wire(b) == ["clipSet b's"] }, "b's clipSet")
    }

    func test09SeveralRemoteWindowsOnlyTheOneInUse() {
        let one = remote(), two = remote(board: nil)
        inUse(one)
        feed(two, .clip(id: 1, .text("two", truncated: false)))
        feed(one, .clip(id: 1, .text("one", truncated: false)))
        XCTAssertEqual(text(one), "one")
        XCTAssertNil(text(two))
        away(one, for: 10)
        inUse(two)
        feed(one, .clip(id: 2, .text("one again", truncated: false)))
        feed(two, .clip(id: 2, .text("two again", truncated: false)))
        XCTAssertEqual(text(one), "one")
        XCTAssertEqual(text(two), "two again")
    }

    func test14ConnectingAndReconnectingWriteNothing() {
        let r = remote(ready: false)
        copyHere(r, "L")
        let count = r.board.changeCount
        inUse(r)  // in use from before the link is up
        feed(r, .clip(id: 1, .text("first report", truncated: false)))
        feed(r, .ready(appName: "A", width: 1, height: 1))
        // A reconnect is a new session: in use just now.
        let again = remote(board: r.board)
        again.s.clipSync.setActive(true)
        clock.set { $0 += 100 }
        feed(again, .clip(id: 1, .text("first report", truncated: false)))
        r.link.onClosed?("gone")
        drain(r)
        XCTAssertEqual(text(r), "L")
        XCTAssertEqual(r.board.changeCount, count)
    }

    // MARK: Pastes there (#1 #3 #12 #13)

    func test01CopiedHerePastedThereTheTextGoesFirst() {
        let r = remote()
        inUse(r)
        copyHere(r, "L")
        press(r, 9, cmd)
        spin(until: { wire(r) == ["clipSet L"] }, "clipSet")
        answer(r)
        XCTAssertEqual(wire(r), ["clipSet L", "key 9 down", "key 9 up"])
        // It stays there: the next paste is the key alone.
        press(r, 9, cmd)
        XCTAssertEqual(wire(r).suffix(2), ["key 9 down", "key 9 up"])
        XCTAssertEqual(text(r), "L", "a paste never writes this clipboard")
    }

    func test03CopiedTherePastedThereRappStaysOut() {
        let r = remote()
        inUse(r)
        feed(r, .clip(id: 1, .text("A", truncated: false)))
        press(r, 9, cmd)
        XCTAssertEqual(wire(r), ["key 9 down", "key 9 up"])
    }

    func test12CopiedThereAMomentAgoThePasteIsTheRemotesOwn() {
        let r = remote()
        inUse(r)
        copyHere(r, "L")
        press(r, 8, cmd)  // ⌘C there; its change not here yet
        clock.set { $0 += 200 }
        press(r, 9, cmd)
        XCTAssertEqual(wire(r), ["key 8 down", "key 8 up", "key 9 down", "key 9 up"])
        XCTAssertEqual(r.pasteboard.contentReads, 0)
    }

    func test13AProgramReplacedTheCopyWhileAwayThePersonsTextIsPutBack() {
        let r = remote()
        inUse(r)
        feed(r, .clip(id: 1, .text("A", truncated: false)))
        away(r, for: 5000)
        feed(r, .clip(id: 2, .text("B", truncated: false)))
        inUse(r)
        press(r, 9, cmd)
        spin(until: { wire(r) == ["clipSet A"] }, "clipSet A")
        answer(r)
        XCTAssertEqual(wire(r), ["clipSet A", "key 9 down", "key 9 up"])
        XCTAssertEqual(text(r), "A")
        XCTAssertEqual(r.pasteboard.contentReads, 0)
    }

    // MARK: What does not go (#15–#17)

    func test15APasswordGoesNeitherWay() {
        let r = remote()
        inUse(r)
        copyPasswordHere(r, "secret")
        press(r, 9, cmd)
        XCTAssertEqual(wire(r), [], "neither the text nor the key")
        XCTAssertEqual(statuses(r), [pasteSecretWhy])
        // A password copied there: told as clip 0, nothing written here.
        feed(r, .clip(id: 0, .unsupported(clipNotSentText)))
        XCTAssertEqual(text(r), "secret")
    }

    func test16AnImageGoesNeitherWayAndClearsNothing() {
        let r = remote()
        inUse(r)
        copyImageHere(r)
        press(r, 9, cmd)
        XCTAssertEqual(wire(r), [])
        XCTAssertEqual(statuses(r), [pasteNotTextWhy])
        copyHere(r, "L")
        feed(r, .clip(id: 3, .image(width: 2, height: 2, bytes: 100)))
        XCTAssertEqual(text(r), "L")
    }

    func test17TooLongTextGoesNeitherWaySaid() {
        let r = remote()
        inUse(r)
        copyHere(r, "L")
        feed(r, .clip(id: 1, .text("cut", truncated: true)))
        XCTAssertEqual(text(r), "L")
        XCTAssertEqual(statuses(r), [copyTooLongWhy])
        copyHere(r, String(repeating: "x", count: clipTextLimit + 1))
        press(r, 9, cmd)
        XCTAssertEqual(wire(r), [])
        XCTAssertEqual(statuses(r).last, pasteTooLongWhy)
    }

    // MARK: Reading and writing this clipboard (#18 #19)

    func test18ThisClipboardIsReadOnlyWhenAPasteNeedsIt() {
        let r = remote()
        inUse(r)
        feed(r, .clip(id: 1, .text("A", truncated: false)))
        away(r, for: 3000)
        inUse(r)
        press(r, 9, cmd)
        press(r, 0, 0)
        XCTAssertEqual(r.pasteboard.contentReads, 0, "the remote's copy is the last one")
        copyHere(r, "L")
        press(r, 9, cmd)
        spin(until: { wire(r).last == "clipSet L" }, "clipSet L")
        XCTAssertEqual(r.pasteboard.contentReads, 1)
    }

    func test19OnlyThePersonsCopyThereChangesThisClipboard() {
        let r = remote()
        copyHere(r, "L")
        let count = r.board.changeCount
        r.s.clipSync.setActive(true)
        feed(r, .clip(id: 1, .text("queued", truncated: false)))  // from before the switch
        clock.set { $0 += 1000 }
        press(r, 9, cmd)  // L goes there; nothing here
        answer(r)
        away(r, for: 5000)
        feed(r, .clip(id: 2, .text("a program", truncated: false)))
        inUse(r)
        feed(r, .clip(id: 3, .text("the person's", truncated: false)))
        XCTAssertEqual(r.board.changeCount, count + 1)
        XCTAssertEqual(text(r), "the person's")
    }

    // MARK: The three new cases

    func testNew1AnImageCopiedThereAwayAndBackPastesTheImage() {
        let r = remote()
        copyHere(r, "older")
        inUse(r)
        feed(r, .clip(id: 4, .image(width: 2, height: 2, bytes: 100)))
        away(r, for: 60000)
        inUse(r)
        press(r, 9, cmd)
        XCTAssertEqual(wire(r), ["key 9 down", "key 9 up"])
        XCTAssertEqual(r.pasteboard.contentReads, 0)
        XCTAssertEqual(text(r), "older")
    }

    func testNew2APasswordCopiedThereAwayAndBackPastesThePassword() {
        let r = remote()
        copyHere(r, "older")
        inUse(r)
        feed(r, .clip(id: 0, .unsupported(clipNotSentText)))
        away(r, for: 60000)
        inUse(r)
        press(r, 9, cmd)
        XCTAssertEqual(wire(r), ["key 9 down", "key 9 up"])
        XCTAssertEqual(text(r), "older")
    }

    func testNew3AnImageThereThenTextCopiedHerePastesTheText() {
        let r = remote()
        inUse(r)
        feed(r, .clip(id: 4, .image(width: 2, height: 2, bytes: 100)))
        away(r, for: 2000)
        copyHere(r, "here")
        inUse(r)
        press(r, 9, cmd)
        spin(until: { wire(r) == ["clipSet here"] }, "clipSet here")
        answer(r)
        XCTAssertEqual(wire(r), ["clipSet here", "key 9 down", "key 9 up"])
    }

    // MARK: How the paste key goes

    func testKeysAfterAPasteWaitUntilItIsDone() {
        let r = remote()
        inUse(r)
        copyHere(r, "L")
        key(r, 9, cmd, down: true)
        key(r, 9, cmd, down: false)
        key(r, 0, 0, down: true)
        r.s.send(.mouse(kind: .down, button: .left, window: 1, x: 1, y: 1, clickCount: 1))
        key(r, 0, 0, down: false)
        spin(until: { wire(r) == ["clipSet L"] }, "clipSet first")
        drain(r)
        XCTAssertEqual(wire(r), ["clipSet L"], "nothing goes before the paste is done")
        answer(r)
        XCTAssertEqual(wire(r), ["clipSet L", "key 9 down", "key 9 up", "key 0 down", "mouse left down", "key 0 up"])
    }

    func testAHeldPasteKeyRepeatsAsItsFirstPressWent() {
        let r = remote()
        inUse(r)
        copyPasswordHere(r, "pw")
        key(r, 9, cmd, down: true)
        key(r, 9, cmd, down: true)
        key(r, 9, cmd, down: false)
        drain(r)
        spin(until: { statuses(r) == [pasteSecretWhy] }, "the notice")
        XCTAssertEqual(wire(r), [])
        press(r, 0, 0)
        XCTAssertEqual(wire(r), ["key 0 down", "key 0 up"])
    }

    func testAFailedClipSetSaysSoAndSendsNoKey() {
        let r = remote()
        inUse(r)
        copyHere(r, "L")
        press(r, 9, cmd)
        answer(r, error: "screen locked")
        XCTAssertEqual(wire(r), ["clipSet L"])
        XCTAssertEqual(statuses(r), ["粘贴没成功：\(pasteErrorMessage("screen locked"))"])
        // Not taken as there: the next paste sends it again.
        press(r, 9, cmd)
        spin(until: { wire(r) == ["clipSet L", "clipSet L"] }, "again")
    }

    func testNoAnswerFromAInTimeSaysSo() {
        let r = remote()
        r.s.clipPutTimeout = 0.1
        inUse(r)
        copyHere(r, "L")
        press(r, 9, cmd)
        spin(until: { !statuses(r).isEmpty }, "the notice")
        XCTAssertEqual(statuses(r), ["粘贴没成功：远程没有回应"])
        XCTAssertEqual(wire(r), ["clipSet L"])
    }

    func testAnOlderHostPastesPlainCommandVItselfAndGetsOtherPastesAsKeys() {
        let r = remote(clipSet: false)
        inUse(r)
        copyHere(r, "L")
        press(r, 9, cmd)
        spin(until: { wire(r) == ["paste L"] }, "paste")
        answer(r)
        XCTAssertEqual(wire(r), ["paste L"], "the host pressed its own ⌘V")
        press(r, 9, cmd | shift)
        XCTAssertEqual(wire(r), ["paste L", "key 9 down", "key 9 up"])
    }

    func testWindowsTakesControlVAsPaste() {
        let r = remote(keys: .windows)
        inUse(r)
        copyHere(r, "L")
        press(r, 9, ctrl)
        spin(until: { wire(r) == ["clipSet L"] }, "clipSet")
        answer(r)
        XCTAssertEqual(wire(r), ["clipSet L", "key 9 down", "key 9 up"])
    }

    func testARightClickWritesNoClipboard() {
        let r = remote()
        inUse(r)
        copyHere(r, "L")
        let count = r.board.changeCount
        r.s.send(.mouse(kind: .down, button: .right, window: 1, x: 1, y: 1, clickCount: 1))
        r.s.send(.mouse(kind: .up, button: .right, window: 1, x: 1, y: 1, clickCount: 1))
        drain(r)
        XCTAssertEqual(wire(r), ["mouse right down", "mouse right up"])
        XCTAssertEqual(r.board.changeCount, count)
        XCTAssertEqual(r.pasteboard.contentReads, 0)
    }

    // MARK: The right-click menu's 「粘贴」 (SF-261212-06, contract client tests 5–9)

    private func rightDown(_ r: Remote) {
        r.s.send(.mouse(kind: .down, button: .right, window: 1, x: 1, y: 1, clickCount: 1))
    }

    private func rightUp(_ r: Remote) {
        r.s.send(.mouse(kind: .up, button: .right, window: 1, x: 1, y: 1, clickCount: 1))
    }

    func test_SF261212_06_5_copiedHereLaterTheTextGoesBeforeTheRightPressInOrder() {
        let r = remote(clipMenu: true)
        inUse(r)
        copyHere(r, "L")
        let count = r.board.changeCount
        rightDown(r)
        key(r, 0, 0, down: true)
        rightUp(r)
        key(r, 0, 0, down: false)
        drain(r)
        XCTAssertEqual(wire(r), ["clipHold L", "mouse right down", "key 0 down", "mouse right up", "key 0 up"])
        XCTAssertEqual(r.board.changeCount, count, "this clipboard is not written")
        XCTAssertEqual(statuses(r), [], "nothing is said")
    }

    func test_SF261212_06_6_aPasswordCopiedHereIsNotHeld() {
        let r = remote(clipMenu: true)
        inUse(r)
        copyPasswordHere(r, "secret")
        rightDown(r)
        rightUp(r)
        drain(r)
        XCTAssertEqual(wire(r), ["mouse right down", "mouse right up"])
        XCTAssertEqual(statuses(r), [], "no notice: a right press is not always a paste")
    }

    func test_SF261212_06_7_copiedThereLaterIsNotHeld() {
        let r = remote(clipMenu: true)
        inUse(r)
        copyHere(r, "L")
        feed(r, .clip(id: 1, .text("A", truncated: false)))  // the remote copied after this device
        rightDown(r)
        drain(r)
        XCTAssertEqual(wire(r), ["mouse right down"])
        XCTAssertEqual(r.pasteboard.contentReads, 0, "the remote's copy is the last one: this clipboard is not read")
    }

    func test_SF261212_06_8_anOlderHostWithoutClipMenuGetsTheRightPressAlone() {
        let r = remote(clipMenu: false)
        inUse(r)
        copyHere(r, "L")
        rightDown(r)
        rightUp(r)
        drain(r)
        XCTAssertEqual(wire(r), ["mouse right down", "mouse right up"])
        XCTAssertEqual(r.pasteboard.contentReads, 0)
    }

    func test_SF261212_06_9_aHoldIsNotAPushTheNextPasteKeyPushesAgain() {
        let r = remote(clipMenu: true)
        inUse(r)
        copyHere(r, "L")
        rightDown(r)
        drain(r)
        XCTAssertEqual(wire(r), ["clipHold L", "mouse right down"])
        press(r, 9, cmd)
        spin(until: { wire(r).last == "clipSet L" }, "clipSet L")
        answer(r)
        XCTAssertEqual(wire(r), ["clipHold L", "mouse right down", "clipSet L", "key 9 down", "key 9 up"])
    }

    func test_SF261212_06_anotherScreenSendsItsRightPressAsItIs() {
        let main = remote(clipMenu: true)
        let screen = remote(clipMenu: true, board: main.board)
        screen.s.setClipboard(carrier: main.s, keys: .mac, clipSet: true, clipMenu: true)
        drain(screen)
        inUse(main)
        copyHere(main, "L")
        rightDown(screen)
        rightUp(screen)
        drain(screen)
        drain(main)
        XCTAssertEqual(wire(screen), ["mouse right down", "mouse right up"])
        XCTAssertEqual(wire(main), [])
        XCTAssertEqual(screen.pasteboard.contentReads + main.pasteboard.contentReads, 0, "nothing is read")
    }

    // MARK: Several screens of one machine

    func testAnotherScreenPastesThroughTheCarrierAndKeepsItsKeys() {
        let main = remote()
        let screen = remote(board: main.board)
        screen.s.setClipboard(carrier: main.s, keys: .mac, clipSet: true)
        drain(screen)
        inUse(main)  // the machine's clipboard is the carrier's
        // Copies come through the carrier; the other screen's link writes nothing here.
        feed(screen, .clip(id: 1, .text("not here", truncated: false)))
        XCTAssertNil(text(main))
        copyHere(main, "L")
        press(screen, 9, cmd)
        spin(until: { wire(main) == ["clipSet L"] }, "clipSet on the carrier")
        XCTAssertEqual(wire(screen), [])
        answer(main)
        spin(until: { wire(screen) == ["key 9 down", "key 9 up"] }, "the key on its own screen")
        XCTAssertEqual(wire(main), ["clipSet L"])
        // A copy key on the screen counts for the machine: the paste right after is the remote's own.
        press(screen, 8, cmd)
        press(screen, 9, cmd)
        XCTAssertEqual(wire(screen).suffix(4), ["key 8 down", "key 8 up", "key 9 down", "key 9 up"])
        XCTAssertEqual(wire(main), ["clipSet L"])
    }
}
