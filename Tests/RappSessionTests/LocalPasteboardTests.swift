import AppKit
import XCTest
@testable import RappSession

final class LocalPasteboardTests: XCTestCase {
    var board: NSPasteboard!

    override func setUp() { board = NSPasteboard(name: .init("rapp.test.\(UUID().uuidString)")) }

    override func tearDown() { board.releaseGlobally() }

    func testWritesToTheBoardItIsGiven() {
        LocalPasteboard(board: board).write(text: "x")
        XCTAssertEqual(board.string(forType: .string), "x")
    }

    func testReadsBackWhatWasWritten() {
        let pasteboard = LocalPasteboard(board: board)
        pasteboard.write(uti: "public.data", data: [1, 2, 3])
        XCTAssertEqual(pasteboard.data(uti: "public.data"), [1, 2, 3])
    }

    func testWriteGivesTheStampAndTheStampMovesWithAnyWrite() {
        let pasteboard = LocalPasteboard(board: board)
        let stamp = pasteboard.write(text: "x")
        XCTAssertEqual(stamp, pasteboard.stamp)
        board.clearContents()
        XCTAssertNotEqual(pasteboard.stamp, stamp)
        XCTAssertEqual(pasteboard.contentReads, 0, "a stamp reads no content")
    }

    func testPasteContentSortsTheBoard() {
        let pasteboard = LocalPasteboard(board: board)
        board.clearContents()
        XCTAssertEqual(pasteboard.pasteContent(), LocalClip(text: nil, other: false, concealed: false))
        board.clearContents()
        board.setString("t", forType: .string)
        XCTAssertEqual(pasteboard.pasteContent(), LocalClip(text: "t", other: false, concealed: false))
        board.clearContents()
        board.declareTypes([.string, .rtf], owner: nil)
        board.setString("rich", forType: .string)
        board.setData(Data("{\\rtf1 rich}".utf8), forType: .rtf)
        XCTAssertEqual(pasteboard.pasteContent(), LocalClip(text: "rich", other: false, concealed: false))
        board.clearContents()
        board.declareTypes([.string, .init("org.nspasteboard.ConcealedType")], owner: nil)
        board.setString("pw", forType: .string)
        XCTAssertEqual(pasteboard.pasteContent(), LocalClip(text: nil, other: false, concealed: true))
        board.clearContents()
        board.setData(Data([1]), forType: .png)
        XCTAssertEqual(pasteboard.pasteContent(), LocalClip(text: nil, other: true, concealed: false))
        board.clearContents()
        board.writeObjects([URL(fileURLWithPath: "/tmp/a.txt") as NSURL])
        XCTAssertEqual(pasteboard.pasteContent(), LocalClip(text: nil, other: true, concealed: false), "a file's name is not the copy")
        board.clearContents()
        board.setData(Data([1]), forType: .init("com.example.thing"))
        XCTAssertEqual(pasteboard.pasteContent(), LocalClip(text: nil, other: true, concealed: false))
        XCTAssertEqual(pasteboard.contentReads, 7)
    }

    /// Two sessions take a clip at the same moment on their own queues (crash 2026-11-18:
    /// NSPasteboard's type cache is not thread-safe, so both threads threw inside AppKit).
    func testTwoQueuesAtOnceDoNotCrash() {
        let pasteboard = LocalPasteboard(board: board)
        let done = expectation(description: "both queues finish")
        done.expectedFulfillmentCount = 2
        for n in 0..<2 {
            DispatchQueue(label: "rapp.test.session.\(n)").async {
                for i in 0..<3000 {
                    if pasteboard.string != "\(n)-\(i)" { pasteboard.write(text: "\(n)-\(i)") }
                }
                done.fulfill()
            }
        }
        wait(for: [done], timeout: 60)
    }
}
