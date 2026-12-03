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

    #if os(macOS)
    func testTheKeyIsCoreGraphicsOwn() {
        XCTAssertEqual(sessionOnConsoleKey, kCGSessionOnConsoleKey as String)
    }
    #endif
}
