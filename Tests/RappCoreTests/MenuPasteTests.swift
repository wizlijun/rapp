import XCTest
@testable import RappCore

/// SF-261212-06: the remote right-click menu's 「粘贴」. Host tests 1–4 of the contract (crew/sf-261212-06-contract.md)
/// as the pure state machine sees them, plus the title rules. "Writes" = `mouseDown` returns the text, which the host
/// puts on the clipboard before it injects that press; nil = the clipboard is not touched.
final class MenuPasteTests: XCTestCase {
    private var h = MenuPasteHold()
    private var asked = 0

    override func setUp() {
        super.setUp()
        h = MenuPasteHold()
        asked = 0
    }

    private func down(_ button: MouseButton, at now: TimeInterval, onPaste: Bool = true) -> String? {
        h.mouseDown(button, now: now) { asked += 1; return onPaste }
    }

    // MARK: 1. A right press only holds

    func test_SF261212_06_1_rightPressOnlyHoldsWritesNothing() {
        h.received("L", hasClipboard: true, now: 0)
        XCTAssertNil(down(.right, at: 0.1), "the right press writes nothing")
        XCTAssertTrue(h.holding)
        XCTAssertTrue(h.armed)
        XCTAssertEqual(asked, 0, "the right press asks nothing of the screen")
    }

    // MARK: 2. Paste recognised: the text is written

    func test_SF261212_06_2_leftPressOnPasteWritesTheHeldText() {
        h.received("本机文字", hasClipboard: true, now: 0)
        XCTAssertNil(down(.right, at: 0.1))
        XCTAssertEqual(down(.left, at: 1.5), "本机文字")
        XCTAssertEqual(asked, 1)
        XCTAssertFalse(h.holding, "written once, then gone")
        XCTAssertNil(down(.left, at: 2), "a second press writes nothing")
    }

    func test_SF261212_06_2_atTenSecondsStillWrites() {
        h.received("L", hasClipboard: true, now: 100)
        _ = down(.right, at: 100)
        XCTAssertEqual(down(.left, at: 110), "L")
    }

    // MARK: 3. Another item, the menu closed, ten seconds gone

    func test_SF261212_06_3_anotherItemClearsAndWritesNothing() {
        h.received("L", hasClipboard: true, now: 0)
        _ = down(.right, at: 0)
        XCTAssertNil(down(.left, at: 1, onPaste: false), "拷贝 or any other item")
        XCTAssertFalse(h.holding)
        XCTAssertNil(down(.left, at: 2), "a later press on paste writes nothing")
    }

    func test_SF261212_06_3_escapeClosingTheMenuClears() {
        h.received("L", hasClipboard: true, now: 0)
        _ = down(.right, at: 0)
        h.keyDown()
        XCTAssertFalse(h.holding)
        XCTAssertNil(down(.left, at: 1))
        XCTAssertEqual(asked, 0)
    }

    func test_SF261212_06_3_clickOutsideTheMenuClears() {
        h.received("L", hasClipboard: true, now: 0)
        _ = down(.right, at: 0)
        XCTAssertNil(down(.left, at: 1, onPaste: false))
        XCTAssertNil(down(.left, at: 1.2))
    }

    func test_SF261212_06_3_aSecondRightPressClears() {
        h.received("L", hasClipboard: true, now: 0)
        _ = down(.right, at: 0)
        XCTAssertNil(down(.right, at: 1), "another right press (elsewhere) is not the menu's paste")
        XCTAssertFalse(h.holding)
        XCTAssertNil(down(.left, at: 1.5))
    }

    func test_SF261212_06_3_tenSecondsGoneWritesNothing() {
        h.received("L", hasClipboard: true, now: 0)
        _ = down(.right, at: 0)
        XCTAssertNil(down(.left, at: 10.001))
        XCTAssertEqual(asked, 0, "too late: the screen is not even asked")
        XCTAssertFalse(h.holding)
    }

    func test_SF261212_06_3_sessionEndClears() {
        h.received("L", hasClipboard: true, now: 0)
        _ = down(.right, at: 0)
        h.end()
        XCTAssertNil(down(.left, at: 1))
    }

    // MARK: 4. Nothing to write

    func test_SF261212_06_4_leftWithoutARightPressWritesNothing() {
        h.received("L", hasClipboard: true, now: 0)
        XCTAssertNil(down(.left, at: 1))
        XCTAssertFalse(h.holding)
        XCTAssertEqual(asked, 0)
    }

    func test_SF261212_06_4_emptyTextDropsWhatIsHeld() {
        h.received("L", hasClipboard: true, now: 0)
        h.received("", hasClipboard: true, now: 0)
        XCTAssertFalse(h.holding)
        _ = down(.right, at: 0)
        XCTAssertNil(down(.left, at: 1))
    }

    func test_SF261212_06_4_overTheLimitIsNotHeld() {
        h.received(String(repeating: "x", count: MenuPaste.maxHoldBytes), hasClipboard: true, now: 0)
        XCTAssertTrue(h.holding, "exactly the limit is held")
        h.received(String(repeating: "x", count: MenuPaste.maxHoldBytes + 1), hasClipboard: true, now: 0)
        XCTAssertFalse(h.holding)
        _ = down(.right, at: 0)
        XCTAssertNil(down(.left, at: 1))
    }

    func test_SF261212_06_4_aSessionWithoutTheClipboardHoldsNothing() {
        h.received("L", hasClipboard: false, now: 0)
        XCTAssertFalse(h.holding)
        _ = down(.right, at: 0)
        XCTAssertNil(down(.left, at: 1))
    }

    func test_SF261212_06_aNewHoldReplacesTheOldAndDisarms() {
        h.received("old", hasClipboard: true, now: 0)
        _ = down(.right, at: 0)
        h.received("new", hasClipboard: true, now: 1)
        XCTAssertFalse(h.armed)
        _ = down(.right, at: 1)
        XCTAssertEqual(down(.left, at: 2), "new")
    }

    // MARK: Titles

    func test_SF261212_06_normalize() {
        let cases: [(String, String)] = [
            ("Paste", "paste"),
            ("  Paste  ", "paste"),
            ("Paste\tCtrl+V", "paste"),
            ("&Paste\tCtrl+V", "paste"),
            ("粘贴(&P)\tCtrl+V", "粘贴"),
            ("粘贴(P)", "粘贴"),
            ("Paste (P)", "paste"),
            ("Paste (&p)", "paste"),
            ("Paste (&7)", "paste"),
            ("Paste…", "paste"),
            ("Paste...", "paste"),
            ("Paste……", "paste"),
            ("Paste.. .", "paste.. ."),
            ("粘贴(&P)...", "粘贴"),
            ("Paste and Match Style", "paste and match style"),
            ("Paste (PP)", "paste (pp)"),
            ("Paste (中)", "paste (中)"),
            ("P&aste", "paste"),
            ("\u{3000}貼り付け\u{3000}", "貼り付け"),
            ("", ""),
            ("(P)", ""),
        ]
        for (title, want) in cases {
            XCTAssertEqual(MenuPaste.normalize(title), want, title)
        }
    }

    func test_SF261212_06_pasteTitles() {
        for yes in ["Paste", "粘贴", "粘贴(&P)\tCtrl+V", "&Paste\tCtrl+V", "Paste and Match Style", "粘贴并匹配样式",
                    "Paste and Go", "粘贴并前往", "Paste and Search", "粘贴并搜索", "Paste as Plain Text", "粘贴为纯文本",
                    "貼上(&P)", "貼り付け", "ペースト", "붙여넣기", "Paste and Match Format"] {
            XCTAssertTrue(MenuPaste.isPasteTitle(yes), yes)
        }
        for no in ["Paste Item", "粘贴项目", "Paste Style", "粘贴选定内容", "Copy", "拷贝", "Cut", "Pasted", "Paste Special",
                   "Paste Item…", "Select All", ""] {
            XCTAssertFalse(MenuPaste.isPasteTitle(no), no)
        }
    }
}
