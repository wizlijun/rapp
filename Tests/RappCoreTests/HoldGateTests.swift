import XCTest
@testable import RappCore

final class HoldGateTests: XCTestCase {
    private let lw = ScreenOwner.loginWindow

    func testReturnHoldsThreeSeconds() {
        var g = HoldGate()
        XCTAssertEqual(g.admit(.keyDown(36), on: lw, expected: lw, now: 10), .post)
        XCTAssertEqual(g.admit(.keyUp(36), on: lw, expected: lw, now: 10.015), .post)
        XCTAssertEqual(g.admit(.text, on: lw, expected: lw, now: 12.9), .held)
        XCTAssertEqual(g.admit(.text, on: lw, expected: lw, now: 13.01), .post)
    }

    func testEnterHoldsToo() {
        var g = HoldGate()
        XCTAssertEqual(g.admit(.keyDown(76), on: lw, expected: lw, now: 10), .post)
        XCTAssertEqual(g.admit(.text, on: lw, expected: lw, now: 11), .held)
    }

    func testClickAfterTypingHolds() {
        var g = HoldGate()
        XCTAssertEqual(g.admit(.text, on: lw, expected: lw, now: 10), .post)
        XCTAssertEqual(g.admit(.mouseDown, on: lw, expected: lw, now: 10.1), .post)
        XCTAssertEqual(g.admit(.mouseUp, on: lw, expected: lw, now: 10.16), .post)
        XCTAssertEqual(g.admit(.mouseMove, on: lw, expected: lw, now: 11.16), .held)
    }

    func testClickWithoutTypingDoesNotHold() {
        var g = HoldGate()
        XCTAssertEqual(g.admit(.mouseDown, on: lw, expected: lw, now: 10), .post)
        XCTAssertEqual(g.admit(.mouseUp, on: lw, expected: lw, now: 10.06), .post)
        XCTAssertEqual(g.admit(.mouseMove, on: lw, expected: lw, now: 10.16), .post)
    }

    func testHoldClearsTyped() {
        var g = HoldGate()
        XCTAssertEqual(g.admit(.text, on: lw, expected: lw, now: 10), .post)
        XCTAssertEqual(g.admit(.keyDown(36), on: lw, expected: lw, now: 10.1), .post)
        XCTAssertEqual(g.admit(.mouseDown, on: lw, expected: lw, now: 13.2), .post)
        XCTAssertEqual(g.admit(.mouseUp, on: lw, expected: lw, now: 13.26), .post)
        XCTAssertEqual(g.admit(.mouseMove, on: lw, expected: lw, now: 13.3), .post)
    }

    func testWrongScreenIsDropped() {
        var g = HoldGate()
        XCTAssertEqual(g.admit(.text, on: .user(uid: 502), expected: lw, now: 0), .notOnScreen)
    }

    // DownTracker: every down gets its up, on the screen it went down on only.

    private let alice = ScreenOwner.user(uid: 501)

    func testHeldKeyUpStillReleases() {
        var g = HoldGate()
        var d = DownTracker()
        // A key goes down, then Return starts a hold before the key comes up.
        XCTAssertEqual(g.admit(.keyDown(0), on: lw, expected: lw, now: 10), .post)
        d.posted(.keyDown(0), on: lw)
        XCTAssertEqual(g.admit(.keyDown(36), on: lw, expected: lw, now: 10.1), .post)
        d.posted(.keyDown(36), on: lw)
        XCTAssertEqual(g.admit(.keyUp(0), on: lw, expected: lw, now: 10.2), .held)
        XCTAssertTrue(d.releases(.keyUp(0), on: lw, expected: lw))
        d.posted(.keyUp(0), on: lw)
        XCTAssertFalse(d.releases(.keyUp(0), on: lw, expected: lw), "only once")
        // A key that never went down is not let through.
        XCTAssertFalse(d.releases(.keyUp(12), on: lw, expected: lw))
        XCTAssertFalse(d.releases(.keyDown(12), on: lw, expected: lw), "a down is never forced")
    }

    func testButtonsAndModifiers() {
        var d = DownTracker()
        d.posted(.buttonDown(0), on: lw)
        XCTAssertTrue(d.releases(.buttonUp(0), on: lw, expected: lw))
        XCTAssertFalse(d.releases(.buttonUp(1), on: lw, expected: lw))
        let shift: UInt64 = 0x02_0000, cmd: UInt64 = 0x10_0000
        d.posted(.modifiers(shift | cmd | 0x100), on: lw)
        XCTAssertTrue(d.releases(.modifiers(cmd), on: lw, expected: lw), "shift lets go")
        XCTAssertTrue(d.releases(.modifiers(0), on: lw, expected: lw))
        XCTAssertFalse(d.releases(.modifiers(cmd | shift), on: lw, expected: lw), "nothing let go")
        XCTAssertFalse(d.releases(.modifiers(0x04_0000), on: lw, expected: lw), "control goes down")
        XCTAssertFalse(d.releases(.modifiers(shift | cmd | 0x1_0000), on: lw, expected: lw), "caps lock is no modifier held")
        d.posted(.modifiers(0), on: lw)
        d.posted(.buttonUp(0), on: lw)
        XCTAssertTrue(d.isEmpty)
    }

    func testUpsNeverGoToAnotherSession() {
        var d = DownTracker()
        d.posted(.keyDown(0), on: lw)
        d.posted(.buttonDown(0), on: lw)
        // Alice is on the screen now: the login window's downs are not hers to release.
        XCTAssertFalse(d.releases(.keyUp(0), on: alice, expected: lw))
        XCTAssertFalse(d.releases(.keyUp(0), on: alice, expected: alice))
        XCTAssertFalse(d.releases(.keyUp(0), on: .unclear, expected: lw))
        // An up meant for another screen does not release this one's key.
        XCTAssertFalse(d.releases(.keyUp(0), on: lw, expected: alice))
        // Something posted on Alice's screen forgets the login window's downs.
        d.posted(.other, on: alice)
        XCTAssertTrue(d.isEmpty)
        XCTAssertFalse(d.releases(.keyUp(0), on: lw, expected: lw), "back on the login window: forgotten")
    }

    func testUnclearIsDropped() {
        var g = HoldGate()
        XCTAssertEqual(g.admit(.text, on: .unclear, expected: lw, now: 0), .notOnScreen)
    }
}
