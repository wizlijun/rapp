import XCTest
@testable import RappSession

final class DictationClipTests: XCTestCase {
    private var clip = DictationClip()

    override func setUp() {
        clip = DictationClip()
        clip.resume(recording: false, count: 5)
    }

    private func tick(_ at: TimeInterval, _ on: Bool, _ count: Int, own: Int = -1) -> [DictationClip.Event] {
        clip.tick(at: at, recording: on, count: count, own: own)
    }

    func testTheChangeAfterARecordingIsItsText() {
        XCTAssertEqual(tick(0, true, 5), [.started(1)])
        XCTAssertEqual(tick(2, false, 5), [.stopped])
        XCTAssertTrue(clip.waiting)
        XCTAssertEqual(tick(3, false, 6), [.ready(1)])
        clip.taken()
        XCTAssertFalse(clip.waiting)
        // 豆包 (or anyone) writing again: not a second text.
        XCTAssertEqual(tick(3.1, false, 7), [])
    }

    func testACopyWithoutARecordingIsNothing() {
        XCTAssertEqual(tick(0, false, 6), [])
        XCTAssertEqual(tick(1, true, 6), [.started(1)])
        XCTAssertEqual(tick(1.1, true, 6), [])
    }

    func testAChangeSeenWithTheStartIsOlder() {
        XCTAssertEqual(tick(0, true, 6), [.started(1)])
        XCTAssertEqual(tick(0.1, true, 6), [])
    }

    func testTextWhileTheMicrophoneIsStillOpen() {
        _ = tick(0, true, 5)
        XCTAssertEqual(tick(1, true, 6), [.ready(1)])
    }

    func testTooLate() {
        _ = tick(0, true, 5)
        _ = tick(1, false, 5)
        XCTAssertEqual(tick(10.9, false, 5), [])
        XCTAssertEqual(tick(11.1, false, 5), [.expired(1)])
        XCTAssertEqual(tick(11.2, false, 6), [])
    }

    func testRappsOwnWriteIsSkippedAndTheTextStillComes() {
        _ = tick(0, true, 5)
        _ = tick(1, false, 5)
        XCTAssertEqual(tick(1.5, false, 6, own: 6), [])
        XCTAssertEqual(tick(2, false, 7, own: 6), [.ready(1)])
    }

    func testARecordingFromBeforeRappWasInFrontIsNotOurs() {
        clip.resume(recording: true, count: 5)
        XCTAssertEqual(tick(1, false, 5), [])
        XCTAssertEqual(tick(1.5, false, 6), [])
        XCTAssertEqual(tick(2, true, 6), [.started(1)])
    }

    func testLeavingForgetsTheRecordingAndIdsGoOn() {
        _ = tick(0, true, 5)
        _ = tick(1, false, 5)
        clip.resume(recording: false, count: 6)
        XCTAssertFalse(clip.waiting)
        XCTAssertEqual(tick(2, false, 7), [])
        XCTAssertEqual(tick(3, true, 7), [.started(2)])
    }

    func testTwoRecordingsAreOwedATextEach() {
        _ = tick(0, true, 5)
        _ = tick(1, false, 5)
        XCTAssertEqual(tick(1.2, true, 5), [.started(2)])
        XCTAssertEqual(tick(1.5, true, 6), [.ready(1)])
        clip.taken()
        _ = tick(2, false, 6)
        XCTAssertEqual(tick(2.5, false, 7), [.ready(2)])
    }

    func testAClearedBoardIsLookedAtAgainForAMoment() {
        _ = tick(0, true, 5)
        _ = tick(1, false, 5)
        XCTAssertEqual(tick(2, false, 6), [.ready(1)])
        clip.refused(at: 2, final: false)
        XCTAssertEqual(tick(2.1, false, 6), [.ready(1)])
        clip.refused(at: 2.6, final: false)
        XCTAssertEqual(tick(2.7, false, 6), [])
        // Still owed: the next change is looked at.
        XCTAssertEqual(tick(3, false, 7), [.ready(1)])
        clip.refused(at: 3, final: true)
        XCTAssertEqual(tick(3.1, false, 7), [])
    }

    func testWhoDictates() {
        XCTAssertTrue(isDictationApp(bundle: "com.bytedance.inputmethod.doubaoime", path: ""))
        XCTAssertTrue(isDictationApp(bundle: "", path: "/Library/Input Methods/DoubaoIme.app/Contents/MacOS/helper"))
        XCTAssertFalse(isDictationApp(bundle: "com.rapphub.rapp", path: "/Applications/rapp.app/Contents/MacOS/rapp"))
    }
}
