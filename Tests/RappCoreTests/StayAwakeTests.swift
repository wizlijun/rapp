import XCTest
@testable import RappCore

final class StayAwakeTests: XCTestCase {
    private var holds = 0
    private var released: [UInt32] = []

    private func make(granted: Bool = true) -> StayAwake {
        StayAwake(hold: { [unowned self] in
            holds += 1
            return granted ? UInt32(holds) : nil
        }, release: { [unowned self] in released.append($0) })
    }

    func testBeginHoldsOnceAndEndReleasesThatHold() {
        let awake = make()
        awake.begin(); awake.begin()
        XCTAssertEqual(holds, 1)
        awake.end(); awake.end()
        XCTAssertEqual(released, [1])
    }

    func testBeginReportsWhetherAHoldIsInPlace() {
        XCTAssertTrue(make().begin())
        let refused = make(granted: false)
        XCTAssertFalse(refused.begin())
        XCTAssertFalse(refused.begin())
    }

    func testEndWithoutBeginReleasesNothing() {
        make().end()
        XCTAssertEqual(holds, 0)
        XCTAssertTrue(released.isEmpty)
    }

    func testRefusedHoldReleasesNothing() {
        let awake = make(granted: false)
        awake.begin()
        awake.end()
        XCTAssertEqual(holds, 1)
        XCTAssertTrue(released.isEmpty)
    }

    /// A session in the background keeps only the machine awake: the display and the idle timer belong to whoever is
    /// on the screen, who must still idle into the screen saver and the lock (multi-account phase 2).
    func testOffTheScreenOnlyTheMachineStaysAwake() {
        XCTAssertEqual(awakeParts(onConsole: true), AwakeParts(display: true, userActivity: true))
        XCTAssertEqual(awakeParts(onConsole: false), AwakeParts(display: false, userActivity: false))
    }

    func testANewSessionHoldsAgain() {
        let awake = make()
        awake.begin(); awake.end()
        awake.begin(); awake.end()
        XCTAssertEqual(released, [1, 2])
    }
}
