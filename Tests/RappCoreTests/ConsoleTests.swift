import XCTest
@testable import RappCore
#if os(macOS)
import CoreGraphics
#endif

/// Whether this login session is the one on the screen (multi-account spec §4.1), from `CGSessionCopyCurrentDictionary()`.
final class ConsoleTests: XCTestCase {
    func testOnConsoleReadsTheSessionFlag() {
        XCTAssertFalse(onConsole(["kCGSSessionOnConsoleKey": false]))
        XCTAssertTrue(onConsole(["kCGSSessionOnConsoleKey": true]))
        // Nothing to read is taken as on the screen: a single-account Mac behaves as before.
        XCTAssertTrue(onConsole([:]))
        XCTAssertTrue(onConsole(nil))
        XCTAssertTrue(onConsole(["kCGSSessionOnConsoleKey": "no"]))
    }

    /// A session in the background may say it is locked too: that is not a lock screen this session can type at.
    func testLockedHereOnlyOnTheScreen() {
        XCTAssertTrue(lockedHere(["CGSSessionScreenIsLocked": true, "kCGSSessionOnConsoleKey": true]))
        XCTAssertTrue(lockedHere(["CGSSessionScreenIsLocked": true]))
        XCTAssertFalse(lockedHere(["CGSSessionScreenIsLocked": true, "kCGSSessionOnConsoleKey": false]))
        XCTAssertFalse(lockedHere(["CGSSessionScreenIsLocked": false, "kCGSSessionOnConsoleKey": true]))
        XCTAssertFalse(lockedHere(["kCGSSessionOnConsoleKey": false]))
        XCTAssertFalse(lockedHere(nil))
    }

    func testOtherUserIsTheReservedWord() {
        XCTAssertEqual(otherUserBy, "other user")
        XCTAssertEqual(otherUserNotice, "别的用户正在用这台电脑的屏幕，现在只能看")
    }

    /// Off the screen only the picture's own requests go ahead: everything that would act on A is dropped.
    func testOnlyThePictureRequestsPassOffTheScreen() {
        XCTAssertTrue(passesOffConsole(.setStream(mode: .color16, fps: 15, density: 1, pinned: false)))
        XCTAssertTrue(passesOffConsole(.setView(window: 1, rect: CanvasRect(x: 0, y: 0, w: 10, h: 10))))
        let acting: [Message] = [
            .text("a"), .key(keyCode: 0, modifiers: 0, down: true),
            .mouse(kind: .down, button: .left, window: 1, x: 1, y: 1, clickCount: 1),
            .mouse(kind: .move, button: .left, window: 1, x: 1, y: 1, clickCount: 0),
            .scroll(window: 1, x: 0, y: 0, dx: 0, dy: 3), .paste(seq: 1, .text("贴")), .focus(1), .menuPick([0]),
            .resize(window: 1, width: 100, height: 100), .move(window: 1, x: 0, y: 0), .close(1),
            .selectInput(id: ""), .unlock(password: "pw"), .dismissCover(7),
        ]
        for m in acting { XCTAssertFalse(passesOffConsole(m), "\(m)") }
    }

    /// "other user" goes out every second while off the screen, and for a dropped input at most once a second.
    func testOtherUserNoticesAreAtMostOneASecond() {
        var p = OtherUserPacer()
        XCTAssertTrue(p.pass(at: 10))
        XCTAssertFalse(p.pass(at: 10.5))
        XCTAssertTrue(p.pass(at: 11))
        XCTAssertTrue(p.pass(at: 11.2, force: true)) // the 1 s check always tells
        XCTAssertFalse(p.pass(at: 12.1))
        p.reset() // back on the screen
        XCTAssertTrue(p.pass(at: 12.2))
    }

    #if os(macOS)
    func testTheKeyIsCoreGraphicsOwn() {
        XCTAssertEqual(sessionOnConsoleKey, kCGSessionOnConsoleKey as String)
    }
    #endif
}
