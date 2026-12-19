import XCTest
import RappCore
@testable import RappSession

/// RappSession's words follow `L10n.language`; a cancelled transfer is known by its flag, not its words.
final class SessionL10nTests: XCTestCase {
    override func tearDown() {
        L10n.language = .zh
        super.tearDown()
    }

    func testEnglish() {
        L10n.language = .en
        XCTAssertEqual(copyTooLongWhy, "The text copied on the remote computer is over 1 MB, so it wasn't brought here")
        XCTAssertEqual(ClipHistory.transferName(.image(width: 1, height: 1, bytes: 9)), "Image")
        XCTAssertEqual(TransferFailure.byPerson.reason, "Cancelled")
        XCTAssertTrue(TransferFailure.byPerson.cancelled)
        XCTAssertFalse(TransferFailure(reason: "Cancelled").cancelled)
    }
}
