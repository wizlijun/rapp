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

    func testUnclearIsDropped() {
        var g = HoldGate()
        XCTAssertEqual(g.admit(.text, on: .unclear, expected: lw, now: 0), .notOnScreen)
    }
}
