import AppKit
import XCTest
@testable import RappSession

/// A drag of what is on `draggingPasteboard`, held at `draggingLocation` (from the window's bottom left).
private final class FakeDrag: NSObject, NSDraggingInfo {
    let draggingPasteboard: NSPasteboard
    var draggingLocation = NSPoint(x: 30, y: 280)
    init(_ board: NSPasteboard) { draggingPasteboard = board }

    var draggingDestinationWindow: NSWindow? { nil }
    var draggingSourceOperationMask: NSDragOperation { .copy }
    var draggedImageLocation: NSPoint { .zero }
    var draggedImage: NSImage? { nil }
    var draggingSource: Any? { nil }
    var draggingSequenceNumber: Int { 1 }
    var draggingFormation = NSDraggingFormation.default
    var animatesToDestination = false
    var numberOfValidItemsForDrop = 1
    var springLoadingHighlight: NSSpringLoadingHighlight { .none }
    func slideDraggedImage(to screenPoint: NSPoint) {}
    func resetSpringLoading() {}
    func enumerateDraggingItems(options: NSDraggingItemEnumerationOptions, for view: NSView?, classes: [AnyClass],
                                searchOptions: [NSPasteboard.ReadingOptionKey: Any],
                                using block: @escaping (NSDraggingItem, Int, UnsafeMutablePointer<ObjCBool>) -> Void) {}
}

final class FileDropViewTests: XCTestCase {
    private var window: NSWindow!
    private var view: FileDropView!
    private var board: NSPasteboard!
    private var files: FakeDrag!
    /// What it said, and the questions not answered yet.
    private var said: [String] = []
    private var asked: [(Bool) -> Void] = []

    override func setUp() {
        said = []
        asked = []
        view = FileDropView(
            drag: { [unowned self] at, answer in said.append("drag \(Int(at.x)),\(Int(at.y))"); asked.append(answer) },
            ended: { [unowned self] in said.append("end") },
            dropped: { [unowned self] at, paths in said.append("drop \(Int(at.x)),\(Int(at.y)) \(paths)") })
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [.titled], backing: .buffered,
                          defer: true)
        window.isReleasedWhenClosed = false
        view.frame = window.contentView!.bounds
        window.contentView!.addSubview(view)
        board = NSPasteboard(name: .init("rapp.test.\(UUID().uuidString)"))
        board.clearContents()
        board.writeObjects([NSURL(fileURLWithPath: "/w/a b.md"), NSURL(fileURLWithPath: "/w/图.png")])
        files = FakeDrag(board)
    }

    override func tearDown() { board.releaseGlobally() }

    private func answer(_ yes: Bool) {
        let all = asked
        asked = []
        all.forEach { $0(yes) }
    }

    /// The main queue's next turn.
    private func turn() {
        let done = expectation(description: "turn")
        DispatchQueue.main.async { done.fulfill() }
        wait(for: [done], timeout: 5)
    }

    func testTakesFilesOnlyAndNeverTheMouse() {
        XCTAssertEqual(view.registeredDraggedTypes, [.fileURL])
        XCTAssertNil(view.hitTest(NSPoint(x: 10, y: 10)))
    }

    func testSaysWhereFromTheTopLeft() {
        _ = view.draggingEntered(files)
        files.draggingLocation = NSPoint(x: 40, y: 100)
        _ = view.draggingUpdated(files)
        XCTAssertEqual(said, ["drag 30,20", "drag 40,200"])
    }

    func testYesUntilTheFirstAnswerThenTheLastOne() {
        XCTAssertEqual(view.draggingEntered(files), .copy)
        XCTAssertEqual(view.draggingUpdated(files), .copy)
        answer(false)
        XCTAssertEqual(view.draggingUpdated(files), [])
        answer(true)
        XCTAssertEqual(view.draggingUpdated(files), .copy)
    }

    func testLetGoAtOnceIsADrop() {
        _ = view.draggingEntered(files)
        XCTAssertTrue(view.prepareForDragOperation(files))
        XCTAssertTrue(view.performDragOperation(files))
        XCTAssertEqual(said, ["drag 30,20", "end", "drop 30,20 [\"/w/a b.md\", \"/w/图.png\"]"])
        turn()
        XCTAssertEqual(said.filter { $0 == "end" }.count, 1)
    }

    /// Between the window and the editor, which passes the drag on: out and in again at once.
    func testACrossingKeepsTheAnswer() {
        for yes in [true, false] {
            said = []
            _ = view.draggingEntered(files)
            answer(yes)
            view.draggingExited(files)
            XCTAssertEqual(view.draggingEntered(files), yes ? .copy : [])
            turn()
            XCTAssertEqual(view.draggingUpdated(files), yes ? .copy : [])
            XCTAssertFalse(said.contains("end"))
            view.draggingExited(nil)
            turn()
        }
    }

    func testGoneFromTheWindow() {
        _ = view.draggingEntered(files)
        answer(false)
        _ = view.draggingUpdated(files)
        view.draggingExited(nil)
        turn()
        XCTAssertEqual(said.last, "end")
        // Back again: the first moment is a yes, whatever was said, or is still said, of the last visit.
        XCTAssertEqual(view.draggingEntered(files), .copy)
        asked.removeFirst()(false)
        XCTAssertEqual(view.draggingUpdated(files), .copy)
    }

    func testNoFileAfterAll() {
        board.clearContents()
        board.setString("x", forType: .string)
        _ = view.draggingEntered(files)
        XCTAssertFalse(view.performDragOperation(files))
        XCTAssertEqual(said, ["drag 30,20", "end"])
    }
}
