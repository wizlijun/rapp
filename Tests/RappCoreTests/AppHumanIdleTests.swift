import XCTest
@testable import RappCore

final class AppHumanIdleTests: XCTestCase {
    func testNoRecordUsesSystemIdle() {
        XCTAssertEqual(humanIdle(systemIdle: 42, record: nil, now: 1000), 42)
    }

    func testOwnPostsDoNotCountAsHuman() {
        // 人闲了 300 秒，我们投了一批
        var record = posting(nil, systemIdle: 300, now: 1000)
        record = posting(record, systemIdle: 0, now: 1000)
        XCTAssertEqual(humanIdle(systemIdle: 30, record: record, now: 1030), 330, accuracy: 0.001)
    }

    func testHumanAfterOurPostCounts() {
        var record = posting(nil, systemIdle: 300, now: 1000)
        record = posting(record, systemIdle: 0, now: 1000)
        XCTAssertEqual(humanIdle(systemIdle: 5, record: record, now: 1030), 5)
    }

    func testSecondBatchKeepsTheOriginalIdle() {
        var record = posting(nil, systemIdle: 300, now: 1000)
        record = posting(record, systemIdle: 0, now: 1000.01)
        record = posting(record, systemIdle: 19.99, now: 1020)
        record = posting(record, systemIdle: 0, now: 1020.01)
        XCTAssertEqual(record, PostRecord(firstAt: 1000, lastAt: 1020.01, idleBefore: 300))
        XCTAssertEqual(humanIdle(systemIdle: 9.99, record: record, now: 1030), 330, accuracy: 0.001)
    }

    func testRecordFromBeforeRebootIgnored() {
        let record = PostRecord(firstAt: 5000, lastAt: 5001, idleBefore: 300)
        XCTAssertEqual(humanIdle(systemIdle: 12, record: record, now: 100), 12)
        XCTAssertEqual(posting(record, systemIdle: 12, now: 100),
                       PostRecord(firstAt: 100, lastAt: 100, idleBefore: 12))
    }
}
