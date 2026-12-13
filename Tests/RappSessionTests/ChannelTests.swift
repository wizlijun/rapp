import CoreGraphics
import XCTest
import RappCore
@testable import RappSession

final class ChannelTests: XCTestCase {
    func testKeyEventAndLatchParse() throws {
        XCTAssertEqual(try channelCommand("key_event", ["sid": 1, "keyCode": 48, "modifiers": 1048576, "down": false]),
                       .keyEvent(sid: 1, keyCode: 48, modifiers: 1048576, down: false))
        XCTAssertEqual(try channelCommand("latch", ["sid": 1, "modifiers": 1048576]), .latch(sid: 1, modifiers: 1048576))
    }

    func testStartParses() throws {
        let c = try channelCommand("start", ["sid": 3, "port": 5000, "token": "t", "mode": "color16", "fps": 15, "density": "adaptive"])
        XCTAssertEqual(c, .start(sid: 3, port: 5000, token: "t", mode: .color16, fps: 15, density: .adaptive))
    }

    func testSetStreamPinnedParsed() throws {
        let base: [String: Any] = ["sid": 1, "mode": "duogray", "fps": 1, "density": "saver1x"]
        XCTAssertEqual(try channelCommand("set_stream", base),
                       .setStream(sid: 1, mode: .duogray, fps: 1, density: .saver1x, pinned: false))
        XCTAssertEqual(try channelCommand("set_stream", base.merging(["pinned": true]) { $1 }),
                       .setStream(sid: 1, mode: .duogray, fps: 1, density: .saver1x, pinned: true))
        XCTAssertEqual(try channelCommand("set_stream", base.merging(["pinned": false]) { $1 }),
                       .setStream(sid: 1, mode: .duogray, fps: 1, density: .saver1x, pinned: false))
    }

    func testMouseBecomesAMessage() throws {
        let c = try channelCommand("mouse", ["sid": 1, "window": 7, "kind": "down", "button": "right", "x": 10.5, "y": 20, "clicks": 2])
        XCTAssertEqual(c, .mouse(sid: 1, .mouse(kind: .down, button: .right, window: 7, x: 10.5, y: 20, clickCount: 2)))
    }

    func testOtherInputParses() throws {
        XCTAssertEqual(try channelCommand("scroll", ["sid": 1, "window": 7, "x": 1, "y": 2, "dx": -0.5, "dy": 3]),
                       .scroll(sid: 1, .scroll(window: 7, x: 1, y: 2, dx: -0.5, dy: 3)))
        XCTAssertEqual(try channelCommand("key", ["sid": 1, "keyCode": 123, "modifiers": 1_048_576]),
                       .key(sid: 1, keyCode: 123, modifiers: 1_048_576))
        // Sizes clamp to what the protocol carries.
        XCTAssertEqual(try channelCommand("resize", ["sid": 1, "window": 7, "w": 800.4, "h": 70_000]),
                       .resize(sid: 1, .resize(window: 7, width: 800, height: 65535)))
        XCTAssertEqual(try channelCommand("select_window", ["sid": 1, "window": 2]), .selectWindow(sid: 1, window: 2))
        XCTAssertEqual(try channelCommand("close_window", ["sid": 1, "window": 2]), .closeWindow(sid: 1, window: 2))
        XCTAssertEqual(try channelCommand("select_input", ["sid": 1, "id": ""]), .selectInput(sid: 1, id: ""))
        XCTAssertEqual(try channelCommand("select_input", ["sid": 1, "id": "com.apple.keylayout.ABC"]),
                       .selectInput(sid: 1, id: "com.apple.keylayout.ABC"))
        XCTAssertEqual(try channelCommand("set_stream", ["sid": 1, "mode": "duogray", "fps": 1, "density": "saver1x"]),
                       .setStream(sid: 1, mode: .duogray, fps: 1, density: .saver1x, pinned: false))
        XCTAssertEqual(try channelCommand("set_stream", ["sid": 1, "mode": "duogray", "fps": 1, "density": "saver1x", "pinned": true]),
                       .setStream(sid: 1, mode: .duogray, fps: 1, density: .saver1x, pinned: true))
        XCTAssertEqual(try channelCommand("close", ["sid": 4]), .close(sid: 4))
        XCTAssertEqual(try channelCommand("cancel_transfer", ["sid": 4]), .cancelTransfer(sid: 4, id: nil))
        XCTAssertEqual(try channelCommand("cancel_transfer", ["sid": 1, "id": 3]), .cancelTransfer(sid: 1, id: 3))
        XCTAssertEqual(try channelCommand("fetch_clip", ["sid": 1, "clip": 2]), .fetchClip(sid: 1, clip: 2))
        XCTAssertEqual(try channelCommand("copy_local", ["copy": 4]), .copyLocal(copy: 4))
        XCTAssertEqual(try channelCommand("drop_copy", ["copy": 4]), .dropCopy(copy: 4))
        XCTAssertEqual(try channelCommand("reveal", ["path": "/tmp/x"]), .reveal(path: "/tmp/x"))
        XCTAssertEqual(try channelCommand("pin_save", ["copy": 2, "text_dir": "/t", "file_dir": "/f", "stem": "s"]),
                       .pinSave(copy: 2, textDir: "/t", fileDir: "/f", stem: "s"))
        XCTAssertEqual(try channelCommand("pin_load", ["path": "/t/s.md"]), .pinLoad(path: "/t/s.md"))
        XCTAssertThrowsError(try channelCommand("pin_save", ["copy": 2]))
        XCTAssertThrowsError(try channelCommand("fetch_clip", ["sid": 1])) { XCTAssertEqual($0 as? ChannelError, .bad("fetch_clip")) }
        XCTAssertThrowsError(try channelCommand("copy_local", ["copy": "x"]))
        XCTAssertThrowsError(try channelCommand("reveal", [:]))
        XCTAssertEqual(try channelCommand("init", nil), .initialize)
    }

    func testBadArgsThrow() {
        XCTAssertThrowsError(try channelCommand("start", ["sid": 3, "port": 5000, "mode": "color16", "fps": 15, "density": "adaptive"]))
        XCTAssertThrowsError(try channelCommand("mouse", ["sid": 1, "window": 7, "kind": "hop", "button": "left", "x": 1, "y": 1, "clicks": 1]))
        XCTAssertThrowsError(try channelCommand("start", ["sid": 3, "port": 70000, "token": "t", "mode": "color16", "fps": 15, "density": "adaptive"]))
        XCTAssertThrowsError(try channelCommand("start", ["sid": 3, "port": 5000, "token": "t", "mode": "color16", "fps": 15, "density": "huge"]))
        XCTAssertThrowsError(try channelCommand("set_stream", ["sid": 1, "mode": "color16", "fps": 7, "density": "adaptive"]))
        // v15: 0 pauses a running stream; a new session always starts with pictures.
        XCTAssertEqual(try channelCommand("set_stream", ["sid": 1, "mode": "duogray", "fps": 0, "density": "saver1x"]),
                       .setStream(sid: 1, mode: .duogray, fps: 0, density: .saver1x, pinned: false))
        XCTAssertThrowsError(try channelCommand("start", ["sid": 3, "port": 5000, "token": "t", "mode": "color16", "fps": 0, "density": "adaptive"]))
        XCTAssertThrowsError(try channelCommand("close", ["sid": "1"]))
        XCTAssertThrowsError(try channelCommand("close", ["sid": true]))
        XCTAssertThrowsError(try channelCommand("close", "x"))
        XCTAssertThrowsError(try channelCommand("scroll", ["sid": 1, "window": 7, "x": Double.nan, "y": 2, "dx": 0, "dy": 0]))
        XCTAssertThrowsError(try channelCommand("mouse", ["sid": 1, "window": -1, "kind": "down", "button": "left", "x": 1, "y": 1, "clicks": 1]))
        XCTAssertThrowsError(try channelCommand("start", [3, 5000]))
    }

    func testClipPickParses() throws {
        XCTAssertEqual(try channelCommand("clip_pick", ["sid": 1, "clip": 5, "insert": true]),
                       .clipPick(sid: 1, clip: 5, insert: true))
        XCTAssertEqual(try channelCommand("clip_pick", ["sid": 1, "clip": 5, "insert": false]),
                       .clipPick(sid: 1, clip: 5, insert: false))
        XCTAssertThrowsError(try channelCommand("clip_pick", ["sid": 1, "clip": 5]))
        XCTAssertThrowsError(try channelCommand("clip_pick", ["sid": 1, "clip": -1, "insert": true]))
        XCTAssertThrowsError(try channelCommand("clip_pick", ["sid": 1, "clip": 5, "insert": 1]))
    }

    func testMenuPickAndMoveTopLeftParse() throws {
        XCTAssertEqual(try channelCommand("menu_pick", ["sid": 1, "path": [0, 2]]), .menuPick(sid: 1, path: [0, 2]))
        XCTAssertThrowsError(try channelCommand("menu_pick", ["sid": 1, "path": []]))
        XCTAssertThrowsError(try channelCommand("menu_pick", ["sid": 1, "path": [0, -1]]))
        XCTAssertThrowsError(try channelCommand("menu_pick", ["sid": 1, "path": "0"]))
        XCTAssertThrowsError(try channelCommand("menu_pick", ["sid": 1, "path": Array(repeating: 0, count: 9)]))
        XCTAssertNoThrow(try channelCommand("menu_pick", ["sid": 1, "path": Array(repeating: 0, count: maxMenuDepth)]))
        XCTAssertEqual(try channelCommand("move_top_left", ["sid": 1, "window": 7]), .moveTopLeft(sid: 1, window: 7))
    }

    func testComposerCommandsParse() throws {
        XCTAssertEqual(try channelCommand("composer_paste", ["sid": 1]), .composerPaste(sid: 1))
        XCTAssertEqual(try channelCommand("composer_attach", ["sid": 1]), .composerAttach(sid: 1))
        XCTAssertEqual(try channelCommand("composer_send", ["sid": 1, "pieces": [["block": 3], ["text": "x"]]]),
                       .composerSend(sid: 1, pieces: [.chunk(3), .text("x")]))
        XCTAssertEqual(try channelCommand("composer_send", ["sid": 1, "pieces": []]), .composerSend(sid: 1, pieces: []))
        XCTAssertEqual(try channelCommand("composer_drop_block", ["sid": 1, "block": 2]), .composerDropBlock(sid: 1, block: 2))
        XCTAssertThrowsError(try channelCommand("composer_send", ["sid": 1]))
        XCTAssertThrowsError(try channelCommand("composer_send", ["sid": 1, "pieces": [["block": -1]]]))
        XCTAssertThrowsError(try channelCommand("composer_send", ["sid": 1, "pieces": [["text": 3]]]))
        XCTAssertThrowsError(try channelCommand("composer_send", ["sid": 1, "pieces": [["block": 1, "text": "x"]]]))
        XCTAssertThrowsError(try channelCommand("composer_send", ["sid": 1, "pieces": ["x"]]))
        XCTAssertThrowsError(try channelCommand("composer_drop_block", ["sid": 1, "block": 1.5]))
        XCTAssertThrowsError(try channelCommand("composer_drop_block", ["sid": 1]))
    }

    func testParsesAutoEnglish() throws {
        XCTAssertEqual(try channelCommand("auto_english", ["sid": 7, "on": false]), .autoEnglish(sid: 7, on: false))
        XCTAssertEqual(try channelCommand("auto_english", ["sid": 7, "on": true]), .autoEnglish(sid: 7, on: true))
    }

    func testCloseWindowAndSelectInputRejectBadArgs() {
        XCTAssertThrowsError(try channelCommand("close_window", ["sid": 1])) { XCTAssertEqual($0 as? ChannelError, .bad("close_window")) }
        XCTAssertThrowsError(try channelCommand("close_window", ["sid": 1, "window": -1]))
        XCTAssertThrowsError(try channelCommand("select_input", ["sid": 1])) { XCTAssertEqual($0 as? ChannelError, .bad("select_input")) }
        XCTAssertThrowsError(try channelCommand("select_input", ["sid": 1, "id": 3]))
        XCTAssertThrowsError(try channelCommand("select_input", ["sid": 1, "id": String(repeating: "x", count: maxInputSourceID + 1)]))
    }

    func testUnlockAndBannerCommands() {
        XCTAssertEqual(try channelCommand("unlock", ["sid": 2, "password": "pässwörd"]), .unlock(sid: 2, password: "pässwörd"))
        XCTAssertEqual(try channelCommand("unlock", ["sid": 2, "password": String(repeating: "x", count: 1024)]),
                       .unlock(sid: 2, password: String(repeating: "x", count: 1024)))
        XCTAssertThrowsError(try channelCommand("unlock", ["sid": 2])) { XCTAssertEqual($0 as? ChannelError, .bad("unlock")) }
        XCTAssertThrowsError(try channelCommand("unlock", ["sid": 2, "password": 7]))
        XCTAssertThrowsError(try channelCommand("unlock", ["sid": 2, "password": String(repeating: "x", count: 1025)]))
        XCTAssertEqual(try channelCommand("set_banner", ["sid": 2, "text": "A 已锁屏"]), .setBanner(sid: 2, text: "A 已锁屏"))
        XCTAssertEqual(try channelCommand("set_banner", ["sid": 2, "text": ""]), .setBanner(sid: 2, text: ""))
        XCTAssertThrowsError(try channelCommand("set_banner", ["sid": 2])) { XCTAssertEqual($0 as? ChannelError, .bad("set_banner")) }
    }

    func testSetStreamFocusParsed() throws {
        let base: [String: Any] = ["sid": 1, "mode": "duogray", "fps": 1, "density": "saver1x"]
        XCTAssertEqual(try channelCommand("set_stream", base.merging(["focus": true]) { $1 }),
                       .setStream(sid: 1, mode: .duogray, fps: 1, density: .saver1x, pinned: false, focus: true))
        XCTAssertEqual(try channelCommand("set_stream", base),
                       .setStream(sid: 1, mode: .duogray, fps: 1, density: .saver1x, pinned: false, focus: false))
    }

    func testFocusRegionPayload() throws {
        let p = try XCTUnwrap(eventPayload(.focusRegion(window: 7, rects: [CanvasRect(x: 0.25, y: 0.5, w: 0.5, h: 0.125)]),
                                           sid: 4, textures: [:]))
        XCTAssertEqual(p.method, "focus")
        XCTAssertEqual(p.args["window"] as? UInt32, 7)
        XCTAssertEqual(p.args["rects"] as? [[Double]], [[0.25, 0.5, 0.5, 0.125]])
        XCTAssertEqual(p.args["sid"] as? Int64, 4)
        let e = try XCTUnwrap(eventPayload(.focusRegion(window: 7, rects: []), sid: 4, textures: [:]))
        XCTAssertEqual((e.args["rects"] as? [[Double]])?.count, 0)
    }

    func testDismissCoverCommand() {
        XCTAssertEqual(try channelCommand("dismiss_cover", ["sid": 2, "id": 412]), .dismissCover(sid: 2, id: 412))
        XCTAssertThrowsError(try channelCommand("dismiss_cover", ["sid": 2])) { XCTAssertEqual($0 as? ChannelError, .bad("dismiss_cover")) }
        XCTAssertThrowsError(try channelCommand("dismiss_cover", ["sid": 2, "id": -1]))
        XCTAssertThrowsError(try channelCommand("dismiss_cover", ["sid": 2, "id": 1 << 33]))
    }

    func testStateRulesCommandAndAppStateEvent() throws {
        XCTAssertEqual(try channelCommand("state_rules", ["sid": 2, "json": "{\"id\":\"x\"}"]), .stateRules(sid: 2, json: "{\"id\":\"x\"}"))
        XCTAssertThrowsError(try channelCommand("state_rules", ["sid": 2]))
        let e = try XCTUnwrap(eventPayload(.appState("{\"state\":\"done\"}"), sid: 4, textures: [:]))
        XCTAssertEqual(e.method, "app_state")
        XCTAssertEqual(e.args["json"] as? String, "{\"state\":\"done\"}")
        XCTAssertEqual(e.args["sid"] as? Int64, 4)
    }

    func testDropTexturesCommand() {
        XCTAssertEqual(try channelCommand("drop_textures", ["sid": 3]), .dropTextures(sid: 3))
        XCTAssertThrowsError(try channelCommand("drop_textures", [:])) { XCTAssertEqual($0 as? ChannelError, .bad("drop_textures")) }
    }

    func testSetViewCommand() throws {
        let args: [String: Any] = ["sid": 3, "window": 7, "x": 1.5, "y": 2.0, "w": 100.0, "h": 50.0, "zoom": 2.0]
        XCTAssertEqual(try channelCommand("set_view", args),
                       .setView(sid: 3, window: 7, rect: CanvasRect(x: 1.5, y: 2, w: 100, h: 50), zoom: 2))
        for key in ["sid", "window", "x", "y", "w", "h", "zoom"] {
            var bad = args
            bad[key] = nil
            XCTAssertThrowsError(try channelCommand("set_view", bad)) { XCTAssertEqual($0 as? ChannelError, .bad("set_view"), key) }
        }
    }

    func testWindowsPayloadCarriesTheBaseTexture() throws {
        let info = WindowInfo(id: 7, parent: 0, kind: .normal, resizable: true, focused: true,
                              rect: CanvasRect(x: 0, y: 0, w: 64, h: 32), titleBar: 0, title: "Calc")
        let ws = [SessionWindow(info: info, visible: CGRect(x: 0, y: 0, width: 1, height: 1))]
        func first(_ bases: [UInt32: Int64]) throws -> [String: Any] {
            let p = try XCTUnwrap(eventPayload(.windows(ws), sid: 1, textures: [7: 11], bases: bases))
            return try XCTUnwrap((p.args["windows"] as? [[String: Any]])?.first)
        }
        XCTAssertEqual(try first([7: 12])["base"] as? Int64, 12)
        XCTAssertNil(try first([:])["base"])
    }

    func testHostHintPayloads() throws {
        let c = try XCTUnwrap(eventPayload(.covered(id: 9, name: "通知中心", bundleID: "com.apple.notificationcenterui",
                                                    dismissable: true), sid: 4, textures: [:]))
        XCTAssertEqual(c.method, "covered")
        XCTAssertEqual(c.args["id"] as? UInt32, 9)
        XCTAssertEqual(c.args["name"] as? String, "通知中心")
        XCTAssertEqual(c.args["bundle"] as? String, "com.apple.notificationcenterui")
        XCTAssertEqual(c.args["dismissable"] as? Bool, true)
        XCTAssertEqual(c.args["sid"] as? Int64, 4)
        let o = try XCTUnwrap(eventPayload(.appOpened(bundleID: "com.apple.Safari", name: "Safari"), sid: 4, textures: [:]))
        XCTAssertEqual(o.method, "app_opened")
        XCTAssertEqual(o.args["bundle"] as? String, "com.apple.Safari")
        XCTAssertEqual(o.args["name"] as? String, "Safari")
        let s = try XCTUnwrap(eventPayload(.secureFocus(true), sid: 4, textures: [:]))
        XCTAssertEqual(s.method, "secure_focus")
        XCTAssertEqual(s.args["on"] as? Bool, true)
    }

    func testScreenLockedPayload() throws {
        let p = try XCTUnwrap(eventPayload(.screenLocked(true), sid: 4, textures: [:]))
        XCTAssertEqual(p.method, "screen_locked")
        XCTAssertEqual(p.args["locked"] as? Bool, true)
        XCTAssertEqual(p.args["sid"] as? Int64, 4)
    }

    func testInputSourcePayload() throws {
        let p = try XCTUnwrap(eventPayload(.inputSource(id: "com.apple.inputmethod.SCIM.ITABC", name: "简体拼音", ascii: false),
                                           sid: 3, textures: [:]))
        XCTAssertEqual(p.method, "input_source")
        XCTAssertEqual(p.args["id"] as? String, "com.apple.inputmethod.SCIM.ITABC")
        XCTAssertEqual(p.args["name"] as? String, "简体拼音")
        XCTAssertEqual(p.args["ascii"] as? Bool, false)
        XCTAssertEqual(p.args["sid"] as? Int64, 3)
    }

    func testComposerPayloads() throws {
        XCTAssertEqual(pasteResultPayload(.text("hi")) as? [String: String], ["text": "hi"])
        XCTAssertEqual(pasteResultPayload(.status("no")) as? [String: String], ["status": "no"])
        XCTAssertTrue(pasteResultPayload(.nothing).isEmpty)
        let blocks = try XCTUnwrap(pasteResultPayload(.blocks([BlockChip(n: 2, label: "[图片 #1 10×20]")]))["blocks"] as? [[String: Any]])
        XCTAssertEqual(blocks.first?["n"] as? Int, 2)
        XCTAssertEqual(blocks.first?["label"] as? String, "[图片 #1 10×20]")

        let chips = [BlockChip(n: 1, label: "[贴入文字 #1 +1 行]", kind: "text", bytes: 9, text: "长文字\n第二行"),
                     BlockChip(n: 2, label: "[文件 a.txt 9 B]", kind: "file", bytes: 9, name: "a.txt"),
                     BlockChip(n: 3, label: "[图片 #1 10×20]", kind: "image", bytes: 70)]
        let encoded = try XCTUnwrap(pasteResultPayload(.blocks(chips))["blocks"] as? [[String: Any]])
        XCTAssertEqual(encoded[0]["kind"] as? String, "text")
        XCTAssertEqual(encoded[0]["bytes"] as? Int, 9)
        XCTAssertEqual(encoded[0]["text"] as? String, "长文字\n第二行")
        XCTAssertNil(encoded[0]["name"])
        XCTAssertEqual(encoded[1]["kind"] as? String, "file")
        XCTAssertEqual(encoded[1]["name"] as? String, "a.txt")
        XCTAssertNil(encoded[1]["text"])
        XCTAssertEqual(encoded[2]["kind"] as? String, "image")
        XCTAssertEqual(encoded[2]["bytes"] as? Int, 70)
        XCTAssertNil(encoded[2]["text"])
        XCTAssertNil(encoded[2]["name"])

        let weak = eventPayload(.saving(level: 1), sid: 3, textures: [:])
        XCTAssertEqual(weak?.method, "weak")
        XCTAssertEqual(weak?.args["on"] as? Bool, true)
        XCTAssertEqual(weak?.args["level"] as? Int, 1)
        XCTAssertEqual(weak?.args["sid"] as? Int64, 3)
        let off = eventPayload(.saving(level: 0), sid: 3, textures: [:])
        XCTAssertEqual(off?.args["on"] as? Bool, false)
        let rtt = eventPayload(.rtt(ms: 42), sid: 3, textures: [:])
        XCTAssertEqual(rtt?.method, "rtt")
        XCTAssertEqual(rtt?.args["ms"] as? Int, 42)
        let stalled = eventPayload(.stalled(true), sid: 3, textures: [:])
        XCTAssertEqual(stalled?.method, "stalled")
        XCTAssertEqual(stalled?.args["on"] as? Bool, true)

        let blocked = eventPayload(.inputBlocked(by: "Mac mini"), sid: 3, textures: [:])
        XCTAssertEqual(blocked?.method, "input_blocked")
        XCTAssertEqual(blocked?.args["by"] as? String, "Mac mini")
        XCTAssertEqual(blocked?.args["sid"] as? Int64, 3)
        let done = try XCTUnwrap(eventPayload(.composer(.done(sent: 2, failure: nil)), sid: 3, textures: [:]))
        XCTAssertEqual(done.method, "composer")
        let d = try XCTUnwrap(done.args["done"] as? [String: Any])
        XCTAssertEqual(d["sent"] as? Int, 2); XCTAssertTrue(d["failure"] is NSNull)
        let failed = try XCTUnwrap(eventPayload(.composer(.done(sent: 0, failure: "x")), sid: 3, textures: [:]))
        XCTAssertEqual((failed.args["done"] as? [String: Any])?["failure"] as? String, "x")
        let insert = try XCTUnwrap(eventPayload(.composer(.insert(.text("hi"))), sid: 3, textures: [:]))
        XCTAssertEqual(insert.method, "composer_insert")
        XCTAssertEqual(insert.args["text"] as? String, "hi"); XCTAssertEqual(insert.args["sid"] as? Int64, 3)
        XCTAssertNil(eventPayload(.composer(.insert(.nothing)), sid: 3, textures: [:]))
    }

    func testPictureFocusTakesASidOrNull() throws {
        XCTAssertEqual(try channelCommand("picture_focus", ["sid": 3]), .pictureFocus(sid: 3, compose: false, voice: false))
        XCTAssertEqual(try channelCommand("picture_focus", ["sid": 3, "compose": true]),
                       .pictureFocus(sid: 3, compose: true, voice: false))
        XCTAssertEqual(try channelCommand("picture_focus", ["sid": 3, "compose": NSNull()]),
                       .pictureFocus(sid: 3, compose: false, voice: false))
        XCTAssertEqual(try channelCommand("picture_focus", ["sid": NSNull()]), .pictureFocus(sid: nil, compose: false, voice: false))
        XCTAssertThrowsError(try channelCommand("picture_focus", [:]))
        XCTAssertThrowsError(try channelCommand("picture_focus", ["sid": "3"]))
        XCTAssertEqual(try channelCommand("compose_replay", ["sid": 5]), .composeReplay(sid: 5))
        XCTAssertThrowsError(try channelCommand("compose_replay", [:]))
    }

    func testClipboardActive() throws {
        XCTAssertEqual(try channelCommand("clipboard_active", ["sid": 3, "carrier": 2, "keys": "windows", "clip_set": true]),
                       .clipboardActive(sid: 3, carrier: 2, keys: .windows, clipSet: true))
        XCTAssertEqual(try channelCommand("clipboard_active", ["sid": 3, "carrier": NSNull()]),
                       .clipboardActive(sid: 3, carrier: 3, keys: .mac, clipSet: false))
        XCTAssertEqual(try channelCommand("clipboard_active", ["sid": NSNull(), "carrier": NSNull(), "keys": "linux",
                                                               "clip_set": NSNull()]),
                       .clipboardActive(sid: nil, carrier: nil, keys: .linux, clipSet: false))
        XCTAssertThrowsError(try channelCommand("clipboard_active", ["sid": 3]))
        XCTAssertThrowsError(try channelCommand("clipboard_active", ["sid": 3, "carrier": 3, "keys": "amiga"]))
        XCTAssertThrowsError(try channelCommand("clipboard_active", ["sid": 3, "carrier": 3, "clip_set": "yes"]))
    }

    func testPictureFocusBarAndTheInlineBarsFocus() throws {
        XCTAssertEqual(try channelCommand("picture_focus", ["sid": 3, "bar": true]),
                       .pictureFocus(sid: 3, compose: false, voice: false, bar: true))
        XCTAssertEqual(try channelCommand("picture_focus", ["sid": 3, "bar": NSNull()]),
                       .pictureFocus(sid: 3, compose: false, voice: false))
        XCTAssertThrowsError(try channelCommand("picture_focus", ["sid": 3, "bar": "yes"]))
        XCTAssertEqual(try channelCommand("term_focus", ["sid": 7]), .termFocus(sid: 7))
        XCTAssertEqual(try channelCommand("term_focus", ["sid": NSNull()]), .termFocus(sid: nil))
        XCTAssertThrowsError(try channelCommand("term_focus", [:]))
        XCTAssertEqual(try channelCommand("bar_focus", ["sid": 7, "voice": true]), .barFocus(sid: 7, voice: true))
        XCTAssertEqual(try channelCommand("bar_focus", ["sid": 7]), .barFocus(sid: 7, voice: false))
        XCTAssertEqual(try channelCommand("bar_focus", ["sid": NSNull()]), .barFocus(sid: nil, voice: false))
        XCTAssertThrowsError(try channelCommand("bar_focus", [:]))
    }

    /// SF-261212-06: `clip_menu` (the host takes `clipHold`) defaults to false.
    func test_SF261212_06_clipboardActiveClipMenu() throws {
        XCTAssertEqual(try channelCommand("clipboard_active", ["sid": 3, "carrier": 3, "clip_set": true, "clip_menu": true]),
                       .clipboardActive(sid: 3, carrier: 3, keys: .mac, clipSet: true, clipMenu: true))
        XCTAssertEqual(try channelCommand("clipboard_active", ["sid": 3, "carrier": 3, "clip_set": true]),
                       .clipboardActive(sid: 3, carrier: 3, keys: .mac, clipSet: true, clipMenu: false))
        XCTAssertEqual(try channelCommand("clipboard_active", ["sid": 3, "carrier": 3, "clip_menu": NSNull()]),
                       .clipboardActive(sid: 3, carrier: 3, keys: .mac, clipSet: false, clipMenu: false))
        XCTAssertThrowsError(try channelCommand("clipboard_active", ["sid": 3, "carrier": 3, "clip_menu": "yes"]))
    }

    func testPictureFocusVoice() throws {
        XCTAssertEqual(try channelCommand("picture_focus", ["sid": 3, "compose": true, "voice": true]),
                       .pictureFocus(sid: 3, compose: true, voice: true))
        XCTAssertEqual(try channelCommand("picture_focus", ["sid": 3, "compose": true]),
                       .pictureFocus(sid: 3, compose: true, voice: false))
        XCTAssertEqual(try channelCommand("picture_focus", ["sid": 3, "voice": NSNull()]),
                       .pictureFocus(sid: 3, compose: false, voice: false))
        XCTAssertThrowsError(try channelCommand("picture_focus", ["sid": 3, "voice": 1]))
    }

    func testSetVoiceHotkey() throws {
        XCTAssertEqual(try channelCommand("set_voice_hotkey", ["hotkey": "off"]), .setVoiceHotkey(.off))
        XCTAssertEqual(try channelCommand("set_voice_hotkey", ["hotkey": 5]), .setVoiceHotkey(.standard))
        XCTAssertEqual(try channelCommand("set_voice_hotkey", ["hotkey": ["kind": "hold_modifier", "key_code": 58]]),
                       .setVoiceHotkey(.holdModifier(58)))
        XCTAssertEqual(try channelCommand("set_voice_hotkey", [:]), .setVoiceHotkey(.standard))
        XCTAssertEqual(try channelCommand("set_composer_hotkey", ["hotkey": ["key_code": 36, "modifiers": 1 << 19]]),
                       .setComposerHotkey(ComposerHotkey(keyCode: 36, flags: .option)))
        XCTAssertEqual(try channelCommand("set_composer_hotkey", [:]), .setComposerHotkey(.standard))
    }

    func testVoiceEnd() throws {
        XCTAssertEqual(try channelCommand("voice_end", ["sid": 3]), .voiceEnd(3))
        XCTAssertNil(try? channelCommand("voice_end", [:]))
    }

    func testSetLocked() throws {
        XCTAssertEqual(try channelCommand("set_locked", ["locked": true]), .setLocked(true))
        XCTAssertEqual(try channelCommand("set_locked", ["locked": false]), .setLocked(false))
        XCTAssertNil(try? channelCommand("set_locked", [:]))
        XCTAssertNil(try? channelCommand("set_locked", ["locked": "yes"]))
    }

    func testUnknownMethodIsNotImplemented() {
        XCTAssertThrowsError(try channelCommand("detach_everything", ["sid": 1])) { error in
            XCTAssertEqual(error as? ChannelError, .unknown("detach_everything"))
        }
        XCTAssertThrowsError(try channelCommand("start", [:])) { error in
            XCTAssertEqual(error as? ChannelError, .bad("start"))
        }
    }

    func testWindowsPayloadCarriesTextureAndVisible() throws {
        let info = WindowInfo(id: 7, parent: 3, kind: .menu, resizable: false, focused: true,
                              rect: CanvasRect(x: 10, y: 20, w: 300, h: 200), titleBar: 28, title: "Edit")
        let p = try XCTUnwrap(eventPayload(.windows([SessionWindow(info: info, visible: CGRect(x: 0, y: 0, width: 1, height: 0.5))]),
                                           sid: 1, textures: [7: 42]))
        XCTAssertEqual(p.method, "windows")
        XCTAssertEqual(p.args["sid"] as? Int64, 1)
        let windows = try XCTUnwrap(p.args["windows"] as? [[String: Any]])
        XCTAssertEqual(windows[0]["texture"] as? Int64, 42)
        XCTAssertEqual(windows[0]["visible"] as? [Double], [0, 0, 1, 0.5])
        XCTAssertEqual(windows[0]["kind"] as? String, "menu")
        XCTAssertEqual(windows[0]["id"] as? Int, 7)
        XCTAssertEqual(windows[0]["parent"] as? Int, 3)
        XCTAssertEqual(windows[0]["title"] as? String, "Edit")
        XCTAssertEqual(windows[0]["x"] as? Double, 10)
        XCTAssertEqual(windows[0]["h"] as? Double, 200)
        XCTAssertEqual(windows[0]["titleBar"] as? Double, 28)
        XCTAssertEqual(windows[0]["resizable"] as? Bool, false)
        XCTAssertEqual(windows[0]["focused"] as? Bool, true)
    }

    func testWindowWithoutTextureSendsNull() throws {
        let info = WindowInfo(id: 9, parent: 0, kind: .normal, resizable: true, focused: false,
                              rect: CanvasRect(x: 0, y: 0, w: 1, h: 1), titleBar: 0, title: "")
        let p = try XCTUnwrap(eventPayload(.windows([SessionWindow(info: info, visible: .zero)]), sid: 1, textures: [:]))
        let windows = try XCTUnwrap(p.args["windows"] as? [[String: Any]])
        XCTAssertTrue(windows[0]["texture"] is NSNull)
    }

    func testTrafficPayloadCarriesFrames() throws {
        let t2 = try XCTUnwrap(eventPayload(.traffic(bytesPerSecond: 10, frames: 2), sid: 2, textures: [:]))
        XCTAssertEqual(t2.method, "traffic"); XCTAssertEqual(t2.args["bytes"] as? Int, 10); XCTAssertEqual(t2.args["frames"] as? Int, 2)
    }

    func testDisconnectedPayload() throws {
        let dis = try XCTUnwrap(eventPayload(.disconnected(reason: "x"), sid: 3, textures: [:]))
        XCTAssertEqual(dis.method, "disconnected"); XCTAssertEqual(dis.args["reason"] as? String, "x")
    }

    func testOtherPayloads() throws {
        XCTAssertNil(eventPayload(.surfaces([1, 2]), sid: 1, textures: [:]))
        let ready = try XCTUnwrap(eventPayload(.ready(appName: "Calc"), sid: 2, textures: [:]))
        XCTAssertEqual(ready.method, "ready"); XCTAssertEqual(ready.args["appName"] as? String, "Calc")
        XCTAssertEqual(ready.args["sid"] as? Int64, 2)
        let traffic = try XCTUnwrap(eventPayload(.traffic(bytesPerSecond: 2048, frames: 0), sid: 2, textures: [:]))
        XCTAssertEqual(traffic.method, "traffic"); XCTAssertEqual(traffic.args["bytes"] as? Int, 2048)
        let clips = try XCTUnwrap(eventPayload(.clips([ClipRow(id: 5, title: "hi", pickable: false, kind: "files")]), sid: 2, textures: [:]))
        XCTAssertEqual(clips.method, "clipboard")
        let row = try XCTUnwrap((clips.args["clips"] as? [[String: Any]])?.first)
        XCTAssertEqual(row["id"] as? Int, 5); XCTAssertEqual(row["title"] as? String, "hi"); XCTAssertEqual(row["pickable"] as? Bool, false); XCTAssertEqual(row["kind"] as? String, "files")
        let menu = try XCTUnwrap(eventPayload(.menu([MenuItem(title: "File", children: [
            MenuItem(title: "New", key: "n", modifiers: MenuModifier.command), MenuItem(title: "", separator: true),
        ])]), sid: 2, textures: [:]))
        XCTAssertEqual(menu.method, "menu")
        let top = try XCTUnwrap((menu.args["items"] as? [[String: Any]])?.first)
        XCTAssertEqual(top["title"] as? String, "File"); XCTAssertEqual(top["shortcut"] as? String, "")
        let kids = try XCTUnwrap(top["children"] as? [[String: Any]])
        XCTAssertEqual(kids[0]["shortcut"] as? String, shortcutText(key: "n", modifiers: MenuModifier.command))
        XCTAssertEqual(kids[0]["enabled"] as? Bool, true); XCTAssertEqual(kids[0]["checked"] as? Bool, false)
        XCTAssertEqual(kids[1]["separator"] as? Bool, true)
        let transfer = try XCTUnwrap(eventPayload(.transferStatus("1/2"), sid: 2, textures: [:]))
        XCTAssertEqual(transfer.method, "transfer_status"); XCTAssertEqual(transfer.args["status"] as? String, "1/2")
        let idle = try XCTUnwrap(eventPayload(.transferStatus(nil), sid: 2, textures: [:]))
        XCTAssertTrue(idle.args["status"] is NSNull)
        let composer = try XCTUnwrap(eventPayload(.composer(.sending(true)), sid: 2, textures: [:]))
        XCTAssertEqual(composer.method, "composer"); XCTAssertEqual(composer.args["sending"] as? Bool, true)
        let closed = try XCTUnwrap(eventPayload(.closed(reason: "quit"), sid: 2, textures: [:]))
        XCTAssertEqual(closed.method, "closed"); XCTAssertEqual(closed.args["reason"] as? String, "quit")
    }

    func testTransferProgressPayloadAndCopyReply() throws {
        let p = TransferProgress(id: 3, dir: .down, name: "a.bin", kind: nil, done: 5, total: 10, state: .done,
                                 path: "/tmp/a.bin", error: nil)
        let e = try XCTUnwrap(eventPayload(.transferProgress(p), sid: 2, textures: [:]))
        XCTAssertEqual(e.method, "transfer")
        XCTAssertEqual(e.args["id"] as? Int, 3); XCTAssertEqual(e.args["dir"] as? String, "down")
        XCTAssertEqual(e.args["name"] as? String, "a.bin"); XCTAssertEqual(e.args["done"] as? Int, 5)
        XCTAssertEqual(e.args["total"] as? Int, 10); XCTAssertEqual(e.args["state"] as? String, "done")
        XCTAssertEqual(e.args["path"] as? String, "/tmp/a.bin"); XCTAssertNil(e.args["error"])
        let f = TransferProgress(id: 4, dir: .up, name: "b.txt", kind: .files, done: 0, total: 1, state: .failed, path: nil,
                                 error: "x")
        let g = try XCTUnwrap(eventPayload(.transferProgress(f), sid: 2, textures: [:]))
        XCTAssertNil(g.args["path"]); XCTAssertEqual(g.args["error"] as? String, "x")
        XCTAssertNil(e.args["kind"]); XCTAssertEqual(g.args["kind"] as? String, "files")
        XCTAssertEqual(clipCopyReply(.success(3)) as NSDictionary, ["copy": 3] as NSDictionary)
        XCTAssertEqual(clipCopyReply(.failure(TransferFailure(reason: "r"))) as NSDictionary, ["error": "r"] as NSDictionary)
    }

    func testTextureChangesDiffByWindowId() {
        func window(_ id: UInt32) -> SessionWindow {
            SessionWindow(info: WindowInfo(id: id, parent: 0, kind: .normal, resizable: true, focused: false,
                                           rect: CanvasRect(x: 0, y: 0, w: 1, h: 1), titleBar: 0, title: ""),
                          visible: CGRect(x: 0, y: 0, width: 1, height: 1))
        }
        let first = textureChanges(have: [], windows: [window(1), window(2)])
        XCTAssertEqual(first.register, [1, 2]); XCTAssertEqual(first.unregister, [])
        // The same ids again (the captured part changed): nothing to do.
        let repeated = textureChanges(have: [1, 2], windows: [window(2), window(1)])
        XCTAssertEqual(repeated.register, []); XCTAssertEqual(repeated.unregister, [])
        let next = textureChanges(have: [1, 2], windows: [window(2), window(3), window(3)])
        XCTAssertEqual(next.register, [3]); XCTAssertEqual(next.unregister, [1])
    }
}
