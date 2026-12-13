import XCTest
@testable import RappCore

// "Host text" (words the Host left in the box), the keys, and clear / key / peek against the fake driver.
final class AppBoxTests: XCTestCase {
    // MARK: - Host text

    func testHostTextNeedsTheSameTitleAndExactlyTheSameWords() {
        let left = LeftText(title: "Weekend plan", text: "Pack the")
        XCTAssertTrue(isHostText("Pack the", title: "Weekend plan", left: left))
        XCTAssertFalse(isHostText("Pack th", title: "Weekend plan", left: left))
        XCTAssertFalse(isHostText("Pack the tent", title: "Weekend plan", left: left))
        XCTAssertFalse(isHostText("Pack the", title: "Other plan", left: left))
        XCTAssertFalse(isHostText("Pack the", title: "Weekend plan", left: nil))
    }

    func testHostTextIgnoresCRLFAndTrailingLineBreaks() {
        let left = LeftText(title: "t", text: "a\nb")
        XCTAssertTrue(isHostText("a\r\nb\n\n", title: "t", left: left))
        XCTAssertFalse(isHostText("a\n\nb", title: "t", left: left))
    }

    func testAnEmptyBoxIsNeverHostText() {
        XCTAssertFalse(isHostText("", title: "t", left: LeftText(title: "t", text: "")))
        XCTAssertFalse(isHostText("\n", title: "t", left: LeftText(title: "t", text: "\n")))
    }

    // MARK: - The fake driver's keys

    func testFakeKeysActOnlyOnAFocusedBox() {   // 守住假驱动的行为，后面的任务都靠它
        let d = FakeDriver(.claude, title: "Weekend plan", input: "Pack 👍🏽")
        d.pressKey(.delete); XCTAssertEqual(d.input, "Pack 👍🏽")                      // 没焦点不动
        _ = d.focus(inputPath(d)); d.pressKey(.delete); XCTAssertEqual(d.input, "Pack ")   // 删一个 Character
        XCTAssertEqual(d.calls, [.key(.delete), .focus, .key(.delete)])
    }
}
