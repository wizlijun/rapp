import XCTest
@testable import RappSession

final class ActivityThrottleTests: XCTestCase {
  func testAtMostOncePerFiveSeconds() {
    var t = ActivityThrottle()
    XCTAssertTrue(t.pass(at: 100))
    XCTAssertFalse(t.pass(at: 100.5))
    XCTAssertFalse(t.pass(at: 104.9))
    XCTAssertTrue(t.pass(at: 105))
    XCTAssertFalse(t.pass(at: 106))
    XCTAssertTrue(t.pass(at: 200))
  }

  func testInputOnTheComputerWhileBehindCountsWithinFiveSeconds() {
    XCTAssertTrue(ActivityThrottle.inputWhileBehind(secondsSinceLastInput: 0))
    XCTAssertTrue(ActivityThrottle.inputWhileBehind(secondsSinceLastInput: 4.9))
    XCTAssertFalse(ActivityThrottle.inputWhileBehind(secondsSinceLastInput: 5))
    XCTAssertFalse(ActivityThrottle.inputWhileBehind(secondsSinceLastInput: 600))
    XCTAssertFalse(ActivityThrottle.inputWhileBehind(secondsSinceLastInput: -1))
    XCTAssertFalse(ActivityThrottle.inputWhileBehind(secondsSinceLastInput: .nan))
  }

  func testAClockThatWentBackStartsOver() {
    var t = ActivityThrottle(every: 5)
    XCTAssertTrue(t.pass(at: 50))
    XCTAssertTrue(t.pass(at: 10))
    XCTAssertFalse(t.pass(at: 12))
  }
}
