import XCTest
@testable import RappCore

/// The words this device makes follow `L10n.language` (i18n spec §2.2); unset, they are Chinese, as before.
final class L10nTests: XCTestCase {
    override func tearDown() {
        L10n.language = .zh
        super.tearDown()
    }

    func testTheSystemsFirstLanguageDecides() {
        XCTAssertEqual(L10n.language(ofSystem: ["zh-Hans-CN", "en"]), .zh)
        XCTAssertEqual(L10n.language(ofSystem: ["zh-Hant-TW"]), .zh)
        XCTAssertEqual(L10n.language(ofSystem: ["ja-JP", "zh-Hans"]), .ja)
        XCTAssertEqual(L10n.language(ofSystem: ["de-DE", "ja-JP"]), .en)
        XCTAssertEqual(L10n.language(ofSystem: []), .en)
        XCTAssertEqual(L10n.language(code: "ja"), .ja)
        XCTAssertNil(L10n.language(code: "fr"))
        XCTAssertNil(L10n.language(code: nil))
    }

    func testEnglish() {
        L10n.language = .en
        XCTAssertEqual(pasteErrorMessage("screen locked"), "The remote computer is locked. Unlock it there first")
        XCTAssertEqual(pasteErrorMessage("some other error"), "some other error")
        XCTAssertEqual(chipLabel(.text(n: 1, lines: 1)), "[Pasted text #1 +1 line]")
        XCTAssertEqual(chipLabel(.text(n: 2, lines: 243)), "[Pasted text #2 +243 lines]")
        XCTAssertEqual(chipLabel(.image(n: 2, width: 1280, height: 720)), "[Image #2 1280×720]")
        XCTAssertEqual(historyTitle(.image(width: 1280, height: 720, bytes: 348_160)), "Image 1280×720 · 340 KB")
        XCTAssertEqual(historyTitle(.files(Array(repeating: ClipFile(name: "a", bytes: 4_194_304), count: 3))),
                       "3 files · 12 MB")
        XCTAssertEqual(historyTitle(.unsupported("文件夹（不支持）")), "文件夹（不支持）", "the remote side's words as they came")
    }

    func testJapanese() {
        L10n.language = .ja
        XCTAssertEqual(chipLabel(.file(name: "app.log", bytes: 2_411_724)), "[ファイル app.log 2.3 MB]")
        XCTAssertEqual(historyTitle(.text("a\r\nb", truncated: false)), "テキスト · a b")
    }

    func testUnsetIsChinese() {
        XCTAssertEqual(L10n.language, .zh)
        XCTAssertEqual(chipLabel(.text(n: 1, lines: 243)), "[贴入文字 #1 +243 行]")
    }
}
