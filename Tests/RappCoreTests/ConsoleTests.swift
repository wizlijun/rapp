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

    /// A capture that stops right around an account switch starts again; any other stop still ends the session.
    func testCaptureRestartsOnlyRightAfterASwitch() {
        XCTAssertFalse(restartsCapture(changedAt: nil, now: 100, restarts: 0))
        XCTAssertTrue(restartsCapture(changedAt: 95, now: 100, restarts: 0))
        XCTAssertTrue(restartsCapture(changedAt: 88.5, now: 100, restarts: 2))
        XCTAssertFalse(restartsCapture(changedAt: 88, now: 100, restarts: 0))
        XCTAssertFalse(restartsCapture(changedAt: 99, now: 100, restarts: 3))
    }

    #if os(macOS)
    func testTheKeyIsCoreGraphicsOwn() {
        XCTAssertEqual(sessionOnConsoleKey, kCGSessionOnConsoleKey as String)
    }
    #endif
}
