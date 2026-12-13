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

  func testAClockThatWentBackStartsOver() {
    var t = ActivityThrottle(every: 5)
    XCTAssertTrue(t.pass(at: 50))
    XCTAssertTrue(t.pass(at: 10))
    XCTAssertFalse(t.pass(at: 12))
  }
}
