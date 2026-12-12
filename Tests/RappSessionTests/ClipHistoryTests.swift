import AppKit
import RappCore
import XCTest
@testable import RappSession

final class ClipHistoryTests: XCTestCase {
    var board: NSPasteboard!
    var history: ClipHistory!

    override func setUp() {
        board = NSPasteboard(name: .init("rapp.test.\(UUID().uuidString)"))
        history = ClipHistory(pasteboard: LocalPasteboard(board: board), log: { _ in })
    }

    override func tearDown() { board.releaseGlobally() }

    func testClipTransferNamesAreReadableChinese() {
        XCTAssertEqual(ClipHistory.transferName(.image(width: 1, height: 1, bytes: 9)), "图片")
        XCTAssertEqual(ClipHistory.transferName(.data(uti: "public.png", bytes: 9)), "数据")
        XCTAssertEqual(ClipHistory.transferName(.data(uti: "com.adobe.pdf", bytes: 9)), "数据")
        XCTAssertEqual(ClipHistory.transferName(.files([ClipFile(name: "a.txt", bytes: 1)])), "a.txt")
        XCTAssertEqual(ClipHistory.transferName(.files([ClipFile(name: "", bytes: 1)])), "文件")
        XCTAssertEqual(ClipHistory.transferName(.files([])), "文件")
    }

    func testClipHistoryKeepsNewestTwentyNewestFirst() {
        for id in 1...25 { history.add(id: UInt32(id), .text("t\(id)", truncated: false)) }
        XCTAssertEqual(history.entries.count, 20)
        XCTAssertEqual(history.entries[0].id, 25)
        XCTAssertEqual(history.entries.last!.id, 6)
        XCTAssertNil(history.info(5))
        XCTAssertEqual(history.info(25), .text("t25", truncated: false))
    }

    /// B's clipboard is ClipSync's business (SF-261212-04): a clip only goes into the list.
    func testAddingTextSignalsAndLeavesTheBoard() {
        var signalled = 0
        history.onClip = { signalled += 1 }
        history.add(id: 1, .text("hello", truncated: false))
        history.add(id: 1, .text("hello", truncated: false))
        XCTAssertEqual(history.entries.count, 1)
        XCTAssertNil(board.string(forType: .string))
        XCTAssertEqual(signalled, 2)
    }

    /// Clip 0: something copied on A that was not sent; it answers 复制 but is not an entry.
    func testClipZeroIsNoEntry() {
        var signalled = 0
        history.onClip = { signalled += 1 }
        history.add(id: 0, .unsupported(clipNotSentText))
        XCTAssertTrue(history.entries.isEmpty)
        XCTAssertNil(history.info(0))
        XCTAssertEqual(signalled, 1)
    }

    func testPickTextWritesToTheGivenBoardOrInserts() {
        history.add(id: 3, .text("abc", truncated: false))
        let other = NSPasteboard(name: .init("rapp.test.\(UUID().uuidString)"))
        defer { other.releaseGlobally() }
        let transfers = TransferQueue(address: RemoteAddress(host: "127.0.0.1", port: 1, bundleID: "x", token: "t", mode: .color16))
        var inserted: InsertPayload?
        history.pick(3, insert: false, transfers: transfers, pasteboard: LocalPasteboard(board: other)) { _, p in inserted = p }
        XCTAssertEqual(other.string(forType: .string), "abc")
        XCTAssertNil(inserted)
        history.pick(3, insert: true, transfers: transfers, pasteboard: LocalPasteboard(board: other)) { _, p in inserted = p }
        guard case .text("abc")? = inserted else { return XCTFail("expected inserted text") }
    }

    func testLimitIsConfigurable() {
        let big = ClipHistory(pasteboard: LocalPasteboard(board: board), limit: 50, log: { _ in })
        for id in 1...60 { big.add(id: UInt32(id), .text("t\(id)", truncated: false)) }
        XCTAssertEqual(big.limit, 50)
        XCTAssertEqual(big.entries.count, 50)
        XCTAssertEqual(big.entries.first?.id, 60)
        XCTAssertEqual(big.entries.last?.id, 11)
        XCTAssertEqual(history.limit, 20)
    }
}
