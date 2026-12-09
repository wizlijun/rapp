import XCTest
@testable import RappCore

final class ScreenOwnerTests: XCTestCase {
    private func lw(on: Bool, done: Bool = false) -> [String: Any] {
        ["kCGSSessionUserIDKey": 0, "kCGSSessionOnConsoleKey": on, "kCGSessionLoginDoneKey": done]
    }
    private func user(_ uid: Int, on: Bool) -> [String: Any] {
        ["kCGSSessionUserIDKey": uid, "kCGSSessionOnConsoleKey": on, "kCGSessionLoginDoneKey": true]
    }

    func testLoginWindow() { XCTAssertEqual(screenOwner(consoleUsers: [lw(on: true), user(502, on: false)]), .loginWindow) }
    func testUserOnScreen() { XCTAssertEqual(screenOwner(consoleUsers: [lw(on: false), user(502, on: true)]), .user(uid: 502)) }
    func testTwoOnScreenIsUnclear() { XCTAssertEqual(screenOwner(consoleUsers: [user(501, on: true), user(502, on: true)]), .unclear) }
    func testRootLoggedInIsUnclear() { XCTAssertEqual(screenOwner(consoleUsers: [lw(on: true, done: true)]), .unclear) }
    func testEmptyIsUnclear() { XCTAssertEqual(screenOwner(consoleUsers: []), .unclear) }
}
