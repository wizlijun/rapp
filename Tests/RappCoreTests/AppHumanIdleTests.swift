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

    func testAnotherReaderSeesTheRecordWhileABatchIsRunning() {
        var clock = 1000.0
        var idle = 300.0
        var stored: PostRecord?
        var saves = 0
        let batch = PostBatch(record: nil, systemIdle: { idle }, now: { clock }) {
            stored = $0
            saves += 1
        }
        batch.mark()
        // 第一个事件还没投，盘上已经有了。
        XCTAssertEqual(stored, PostRecord(firstAt: 1000, lastAt: 1000, idleBefore: 300))
        idle = 0
        for _ in 0..<300 {
            clock += 0.01
            batch.mark()
            XCTAssertEqual(humanIdle(systemIdle: 0, record: stored, now: clock), 300 + clock - 1000, accuracy: 0.001)
        }
        // 3 秒里隔 0.25 秒写一次，不是每个事件都写。
        XCTAssertGreaterThanOrEqual(saves, 11)
        XCTAssertLessThanOrEqual(saves, 13)
        let before = saves
        batch.finish()
        XCTAssertEqual(saves, before + 1)
        XCTAssertEqual(stored?.lastAt, clock)
        XCTAssertEqual(batch.record, stored)
    }

    func testBatchThatPostedNothingWritesNothing() {
        let old = PostRecord(firstAt: 1, lastAt: 2, idleBefore: 3)
        let batch = PostBatch(record: old, systemIdle: { 0 }, now: { 10 }) { _ in XCTFail("不该写") }
        batch.finish()
        XCTAssertEqual(batch.record, old)
    }

    func testRecordFromBeforeRebootIgnored() {
        let record = PostRecord(firstAt: 5000, lastAt: 5001, idleBefore: 300)
        XCTAssertEqual(humanIdle(systemIdle: 12, record: record, now: 100), 12)
        XCTAssertEqual(posting(record, systemIdle: 12, now: 100),
                       PostRecord(firstAt: 100, lastAt: 100, idleBefore: 12))
    }
}
