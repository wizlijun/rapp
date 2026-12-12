import XCTest
@testable import RappSession

/// One test for each of gui/test/embed/clip_sync_test.dart's, in the same order and with the same steps.
final class ClipSyncTests: XCTestCase {
    private let cmd = clipCommand, ctrl = clipControl, shift = clipShift, opt = clipOption
    private var now = 0
    private var sync: ClipSync!

    override func setUp() {
        now = 0
        sync = ClipSync(nowMs: { [unowned self] in self.now })
    }

    /// Active for a while, so a change is the person's.
    private func inUse() {
        sync.setActive(true)
        now += 1000
    }

    /// A copy made there, written (or not) here, leaving this device's clipboard at `stamp`.
    @discardableResult
    private func copyThere(_ text: String?, _ stamp: Int?, truncated: Bool = false) -> RemoteCopyStep {
        let r = sync.remoteCopy(text: text, truncated: truncated)
        sync.settled(r.ticket, stamp: stamp)
        return r.step
    }

    private func x(_ n: Int) -> String { String(repeating: "x", count: n) }

    // MARK: keys

    func testCopyChordEverywhereCtrlOnlyOnWindowsNeverWithOption() {
        for k in ClipKeys.allCases {
            XCTAssertTrue(isCopyChord(8, cmd, k))
            XCTAssertTrue(isCopyChord(7, cmd, k))
            XCTAssertTrue(isCopyChord(8, cmd | shift, k))
            XCTAssertFalse(isCopyChord(8, cmd | opt, k))
            XCTAssertFalse(isCopyChord(8, 0, k))
            XCTAssertFalse(isCopyChord(9, cmd, k))
        }
        XCTAssertTrue(isCopyChord(8, ctrl, .windows))
        XCTAssertFalse(isCopyChord(8, ctrl, .mac))
        XCTAssertFalse(isCopyChord(8, ctrl, .linux))
    }

    func testPasteChordForEachSystem() {
        XCTAssertTrue(isPasteChord(9, cmd, .mac))
        XCTAssertTrue(isPasteChord(9, cmd | shift | opt, .mac))
        XCTAssertFalse(isPasteChord(9, ctrl, .mac))
        XCTAssertFalse(isPasteChord(9, cmd | ctrl, .mac))
        XCTAssertFalse(isPasteChord(114, shift, .mac))
        XCTAssertTrue(isPasteChord(9, ctrl, .windows))
        XCTAssertTrue(isPasteChord(9, cmd | shift, .windows))
        XCTAssertFalse(isPasteChord(9, ctrl | opt, .windows), "AltGr+V types a character")
        XCTAssertTrue(isPasteChord(114, shift, .windows))
        XCTAssertTrue(isPasteChord(114, shift, .linux))
        XCTAssertFalse(isPasteChord(9, ctrl, .linux), "⌃ is Super there")
        XCTAssertTrue(isPasteChord(9, cmd | shift, .linux))
        XCTAssertFalse(isPasteChord(9, 0, .mac))
    }

    func testAnOlderHostPastesOnlyPlainCommandV() {
        XCTAssertTrue(isPlainPaste(9, cmd, .mac))
        XCTAssertFalse(isPlainPaste(9, cmd | shift, .mac))
        XCTAssertTrue(isPlainPaste(9, ctrl, .windows))
        XCTAssertFalse(isPlainPaste(9, ctrl, .linux))
        XCTAssertFalse(isPlainPaste(114, shift, .windows))
    }

    // MARK: copies made there

    func test2InUseTheTextIsWrittenHere() {
        inUse()
        XCTAssertEqual(copyThere("A", 1), .write)
    }

    func test5And7NotInUseNothingHereAndNothingLater() {
        XCTAssertEqual(sync.remoteCopy(text: "B").step, .ignore)
        inUse()
        sync.setActive(false)
        now += 5000
        XCTAssertEqual(sync.remoteCopy(text: "B").step, .ignore)
        sync.setActive(true)
        XCTAssertEqual(sync.plan(stamp: 9), .read, "B is nowhere in what a paste knows")
    }

    func test6InUseAndUntouchedAProgramsChangeCounts() {
        inUse()
        now += 60000
        XCTAssertEqual(sync.remoteCopy(text: "P").step, .write)
    }

    func test4AChangeJustAfterSwitchingHappenedBefore() {
        sync.setActive(true)
        now += 300
        XCTAssertEqual(sync.remoteCopy(text: "old").step, .ignore)
        now += 300
        XCTAssertEqual(sync.remoteCopy(text: "new").step, .write)
    }

    func testACopyKeyRightAfterSwitchingMakesTheNextChangeThePersons() {
        sync.setActive(true)
        now += 100
        sync.copyKey()
        now += 100
        XCTAssertEqual(sync.remoteCopy(text: "A").step, .write)
    }

    func testCopyThenLeaveAtOnceTheLateChangeIsStillThePersons() {
        inUse()
        sync.copyKey()
        now += 200
        sync.setActive(false)
        now += 500
        XCTAssertEqual(sync.remoteCopy(text: "A").step, .write)
        inUse()
        sync.copyKey()
        now += 200
        sync.setActive(false)
        now += 1500
        XCTAssertEqual(sync.remoteCopy(text: "B").step, .ignore)
        inUse()
        sync.setActive(false)
        now += 100
        XCTAssertEqual(sync.remoteCopy(text: "C").step, .ignore)
    }

    func test16AnImageFilesOrPasswordNotSentKeptThere() {
        inUse()
        XCTAssertEqual(copyThere(nil, 1), .keep)
    }

    func test17TextCutByTheHostOrOver1MBNotWrittenSaid() {
        inUse()
        XCTAssertEqual(copyThere("x", 1, truncated: true), .tooLong)
        XCTAssertEqual(copyThere(x(clipTextLimit + 1), 1), .tooLong)
        XCTAssertEqual(copyThere(x(clipTextLimit), 1), .write)
    }

    // MARK: pastes there

    func test1NothingCopiedThereThisDevicesTextGoes() {
        inUse()
        XCTAssertEqual(sync.plan(stamp: 1), .read)
        XCTAssertEqual(sync.withLocal(text: "L"), .push("L"))
    }

    func test3And12CopiedTherePastedThereTheKeyAlone() {
        inUse()
        copyThere("A", 2)
        XCTAssertEqual(sync.plan(stamp: 2), .key)
    }

    func testCopiedThereAMomentAgoTheKeyAloneWithoutReading() {
        inUse()
        sync.copyKey()
        now += 300
        XCTAssertEqual(sync.plan(stamp: 5), .key)
        now += 1300
        XCTAssertEqual(sync.plan(stamp: 5), .read)
    }

    func test13AProgramReplacedACopiedTextWhileAwayItIsPutBack() {
        inUse()
        copyThere("A", 2)
        sync.setActive(false)
        now += 5000
        XCTAssertEqual(sync.remoteCopy(text: "B").step, .ignore)
        inUse()
        XCTAssertEqual(sync.plan(stamp: 2), .push("A"))
        sync.pushed("A", stamp: 2)
        XCTAssertEqual(sync.plan(stamp: 2), .key)
    }

    func test13ForAnImageThereItCannotBePutBack() {
        inUse()
        copyThere(nil, 2)
        sync.setActive(false)
        now += 5000
        sync.remoteCopy(text: "B")
        inUse()
        XCTAssertEqual(sync.plan(stamp: 2), .key)
    }

    func testNew1New2AnImageOrPasswordCopiedThereAwayAndBack() {
        inUse()
        copyThere(nil, 7)
        sync.setActive(false)
        now += 60000
        inUse()
        XCTAssertEqual(sync.plan(stamp: 7), .key)
    }

    func testNew3AnImageThereThenTextCopiedHere() {
        inUse()
        copyThere(nil, 7)
        sync.setActive(false)
        now += 2000
        inUse()
        XCTAssertEqual(sync.plan(stamp: 8), .read)
        XCTAssertEqual(sync.withLocal(text: "here", other: false), .push("here"))
    }

    func testTheSameTextThereAndHereTheKeyAlone() {
        inUse()
        copyThere("A", 2)
        XCTAssertEqual(sync.plan(stamp: 3), .read)
        XCTAssertEqual(sync.withLocal(text: "A"), .key)
    }

    func testAPushedTextStaysThereUntilSomethingIsCopiedHere() {
        inUse()
        XCTAssertEqual(sync.plan(stamp: 4), .read)
        XCTAssertEqual(sync.withLocal(text: "L"), .push("L"))
        sync.pushed("L", stamp: 4)
        XCTAssertEqual(sync.plan(stamp: 4), .key)
        XCTAssertEqual(sync.plan(stamp: 5), .read)
    }

    func test15APasswordHereIsRefused() {
        inUse()
        XCTAssertEqual(sync.withLocal(text: "pw", concealed: true), .refuse(pasteSecretWhy))
    }

    func test16AnImageOrFilesHereRefused() {
        inUse()
        XCTAssertEqual(sync.withLocal(text: nil, other: true), .refuse(pasteNotTextWhy))
        XCTAssertEqual(sync.withLocal(text: "caption", other: true), .push("caption"), "rich text goes as text")
    }

    func testAnEmptyClipboardHereTheKeyAlone() {
        inUse()
        XCTAssertEqual(sync.withLocal(text: nil), .key)
    }

    func test17Over1MBHereRefused() {
        inUse()
        XCTAssertEqual(sync.withLocal(text: x(clipTextLimit + 1)), .refuse(pasteTooLongWhy))
    }

    func testAnUnknownStampCountsAsChanged() {
        inUse()
        copyThere("A", nil)
        XCTAssertEqual(sync.plan(stamp: nil), .read)
    }

    func testAPasteWhileTheCopyIsStillBeingWrittenReadsThisDevice() {
        inUse()
        sync.remoteCopy(text: "A")
        XCTAssertEqual(sync.plan(stamp: 1), .read)
    }

    func testASettleOfAnOlderCopyDoesNotMarkTheNewerOne() {
        inUse()
        let a = sync.remoteCopy(text: "A")
        let b = sync.remoteCopy(text: "B")
        sync.settled(a.ticket, stamp: 1)
        XCTAssertEqual(sync.plan(stamp: 1), .read)
        sync.settled(b.ticket, stamp: 2)
        XCTAssertEqual(sync.plan(stamp: 2), .key)
    }
}
