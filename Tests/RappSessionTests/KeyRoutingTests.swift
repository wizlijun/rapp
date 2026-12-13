import AppKit
import XCTest
@testable import RappSession

final class KeyRoutingTests: XCTestCase {
    func testComposerHotkeyFollowsTheSetting() {
        // ⌃↩ by default, either enter key.
        XCTAssertEqual(routeKey(keyCode: 36, flags: [.control], pictureFocused: true), .local)
        XCTAssertEqual(routeKey(keyCode: 76, flags: [.control, .numericPad], pictureFocused: true), .local)
        // Changed to ⌥↩: ⌃↩ goes to A now, ⌥↩ and ⌥⌤ stay.
        let alt = ComposerHotkey(keyCode: 36, flags: .option)
        XCTAssertEqual(routeKey(keyCode: 36, flags: [.control], pictureFocused: true, composer: alt), .remote)
        XCTAssertEqual(routeKey(keyCode: 36, flags: [.option], pictureFocused: true, composer: alt), .local)
        XCTAssertEqual(routeKey(keyCode: 76, flags: [.option], pictureFocused: true, composer: alt), .local)
        // ⌃⌥K: exact modifiers only.
        let k = ComposerHotkey(keyCode: 40, flags: [.control, .option])
        XCTAssertEqual(routeKey(keyCode: 40, flags: [.control, .option], pictureFocused: true, composer: k), .local)
        XCTAssertEqual(routeKey(keyCode: 40, flags: [.control, .option, .shift], pictureFocused: true, composer: k), .remote)
        // The tracker uses its own.
        var t = KeyTracker()
        t.composer = alt
        XCTAssertEqual(t.route(keyCode: 36, down: true, flags: [.option], pictureFocused: true).route, .local)
        XCTAssertEqual(t.route(keyCode: 36, down: true, flags: [.control], pictureFocused: true).route, .remote)
    }

    func testComposerHotkeyJSON() {
        XCTAssertEqual(ComposerHotkey(json: ["key_code": 40, "modifiers": 786432]), ComposerHotkey(keyCode: 40, flags: [.control, .option]))
        XCTAssertEqual(ComposerHotkey(json: nil), .standard)
        XCTAssertEqual(ComposerHotkey(json: ["key_code": 40, "modifiers": 1 << 17]), .standard)  // ⇧ alone
        XCTAssertEqual(ComposerHotkey(json: ["key_code": 53, "modifiers": 1 << 18]), .standard)  // Esc
        XCTAssertEqual(ComposerHotkey(json: ["key_code": 59, "modifiers": 1 << 18]), .standard)  // a modifier key
    }

    func testKeyFlagsMatchAppKit() {
        let ns = NSEvent.ModifierFlags([.command, .shift])
        XCTAssertEqual(KeyFlags(ns).rawValue, UInt64(ns.rawValue))
    }

    func testRouteKey() {
        XCTAssertEqual(routeKey(keyCode: 3, flags: [.control, .command], pictureFocused: true), .local)   // ⌃⌘F
        XCTAssertEqual(routeKey(keyCode: 2, flags: [.control, .command], pictureFocused: true), .local)   // ⌃⌘D
        XCTAssertEqual(routeKey(keyCode: 33, flags: [.control, .command], pictureFocused: true), .local)  // ⌃⌘[
        XCTAssertEqual(routeKey(keyCode: 12, flags: [.command], pictureFocused: true), .local)            // ⌘Q
        XCTAssertEqual(routeKey(keyCode: 53, flags: [], pictureFocused: true), .remote)                   // Esc
        XCTAssertEqual(routeKey(keyCode: 13, flags: [.command], pictureFocused: true), .remote)           // ⌘W
        XCTAssertEqual(routeKey(keyCode: 33, flags: [.command], pictureFocused: true), .remote)           // ⌘[
        XCTAssertEqual(routeKey(keyCode: 12, flags: [.command, .shift], pictureFocused: true), .remote)   // ⇧⌘Q
        XCTAssertEqual(routeKey(keyCode: 53, flags: [], pictureFocused: false), .local)
    }

    func testRouteKeyIgnoresNonModifierBits() {
        // Caps lock and the numeric-pad bit do not stop ⌘Q being rApp's.
        XCTAssertEqual(routeKey(keyCode: 12, flags: [.command, .capsLock, .numericPad], pictureFocused: true), .local)
        XCTAssertEqual(routeKey(keyCode: 3, flags: [.control, .command, .shift], pictureFocused: true), .local)
    }

    func testKeyTrackerReleasesHeldKeys() {
        var k = KeyTracker(); k.down(0); k.down(56); k.down(0); k.up(0); k.down(11)
        XCTAssertEqual(k.releaseAll(), [11, 56]); XCTAssertEqual(k.releaseAll(), [])
    }

    func testKeyTrackerKnowsWhatIsHeld() {
        var k = KeyTracker()
        k.down(4)
        XCTAssertTrue(k.isDown(4))
        XCTAssertFalse(k.isDown(5))
        k.up(4)
        XCTAssertFalse(k.isDown(4))
    }

    func testModifierKeyDirectionFromFlags() {
        XCTAssertEqual(modifierKeyIsDown(keyCode: 56, flags: [.shift]), true)        // left shift down
        XCTAssertEqual(modifierKeyIsDown(keyCode: 60, flags: []), false)             // right shift up
        XCTAssertEqual(modifierKeyIsDown(keyCode: 55, flags: [.command]), true)      // left command
        XCTAssertEqual(modifierKeyIsDown(keyCode: 54, flags: [.shift]), false)       // right command up
        XCTAssertEqual(modifierKeyIsDown(keyCode: 58, flags: [.option]), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 61, flags: []), false)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 59, flags: [.control]), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 62, flags: [.control]), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 57, flags: [.capsLock]), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 63, flags: [.function]), true)
        XCTAssertNil(modifierKeyIsDown(keyCode: 0, flags: [.shift]))                 // not a modifier key
        XCTAssertNil(modifierKeyIsDown(keyCode: 64, flags: []))
    }

    func testControlReturnStaysLocal() {
        XCTAssertEqual(routeKey(keyCode: 36, flags: [.control], pictureFocused: true), .local)
        XCTAssertEqual(routeKey(keyCode: 76, flags: [.control], pictureFocused: true), .local)
        XCTAssertEqual(routeKey(keyCode: 36, flags: [], pictureFocused: true), .remote)        // plain Return goes to A
        XCTAssertEqual(routeKey(keyCode: 36, flags: [.command], pictureFocused: true), .remote) // ⌘↩ goes to A
        XCTAssertEqual(routeKey(keyCode: 36, flags: [.control, .shift], pictureFocused: true), .remote)
    }
}

final class KeyTrackerRouteTests: XCTestCase {
    private func flags(_ f: KeyFlags, device: UInt64) -> KeyFlags {
        KeyFlags(rawValue: f.rawValue | device)
    }

    func testPressesWhileFocusedGoToAAndTheirReleasesFollow() {
        var k = KeyTracker()
        XCTAssertEqual(k.route(keyCode: 0, down: true, flags: [], pictureFocused: true), KeyDecision(.remote))
        XCTAssertEqual(k.route(keyCode: 0, down: false, flags: [], pictureFocused: true), KeyDecision(.remote))
        XCTAssertEqual(k.releaseAll(), [])
    }

    func testAReleaseAHasNoPressForStaysLocal() {
        // Pressed before the picture had focus: Flutter saw the press, so it gets the release.
        var k = KeyTracker()
        XCTAssertEqual(k.route(keyCode: 55, down: false, flags: [], pictureFocused: true), KeyDecision(.local))
    }

    func testCommandQReleasesTheCommandAHolds() {
        var k = KeyTracker()
        XCTAssertEqual(k.route(keyCode: 55, down: true, flags: [.command], pictureFocused: true), KeyDecision(.remote))
        XCTAssertEqual(k.route(keyCode: 12, down: true, flags: [.command], pictureFocused: true),
                       KeyDecision(.local, release: [55]))
        XCTAssertEqual(k.route(keyCode: 12, down: true, flags: [.command], pictureFocused: true), KeyDecision(.local))
        XCTAssertFalse(k.isDown(55))
    }

    func testAReservedChordReleasesWhatAHoldsThenStaysLocal() {
        var k = KeyTracker()
        XCTAssertEqual(k.route(keyCode: 59, down: true, flags: [.control], pictureFocused: true), KeyDecision(.remote))   // ⌃ to A
        XCTAssertEqual(k.route(keyCode: 55, down: true, flags: [.control, .command], pictureFocused: true),
                       KeyDecision(.local, release: [59]))
        XCTAssertEqual(k.route(keyCode: 3, down: true, flags: [.control, .command], pictureFocused: true), KeyDecision(.local))
        XCTAssertEqual(k.route(keyCode: 3, down: false, flags: [.control, .command], pictureFocused: true), KeyDecision(.local))
        XCTAssertEqual(k.route(keyCode: 55, down: false, flags: [.control], pictureFocused: true), KeyDecision(.local))
        // A already had its release; this one is Flutter's.
        XCTAssertEqual(k.route(keyCode: 59, down: false, flags: [], pictureFocused: true), KeyDecision(.local))
        XCTAssertEqual(k.releaseAll(), [])
    }

    func testUnfocusedPressesStayLocal() {
        var k = KeyTracker()
        XCTAssertEqual(k.route(keyCode: 0, down: true, flags: [], pictureFocused: false), KeyDecision(.local))
        XCTAssertEqual(k.releaseAll(), [])
    }

    func testLeftAndRightModifiersAreToldApart() {
        var k = KeyTracker()
        let both = flags(.shift, device: 0x2 | 0x4)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 56, flags: flags(.shift, device: 0x2)), true)
        XCTAssertEqual(k.route(keyCode: 56, down: modifierKeyIsDown(keyCode: 56, flags: flags(.shift, device: 0x2))!,
                               flags: flags(.shift, device: 0x2), pictureFocused: true), KeyDecision(.remote))
        XCTAssertEqual(modifierKeyIsDown(keyCode: 60, flags: both), true)
        XCTAssertEqual(k.route(keyCode: 60, down: true, flags: both, pictureFocused: true), KeyDecision(.remote))
        // Right shift up: the shift bit stays (left still held), the right device bit goes.
        let leftOnly = flags(.shift, device: 0x2)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 60, flags: leftOnly), false)
        XCTAssertEqual(k.route(keyCode: 60, down: false, flags: leftOnly, pictureFocused: true), KeyDecision(.remote))
        XCTAssertTrue(k.isDown(56))
        XCTAssertFalse(k.isDown(60))
    }

    func testDeviceBitsForEveryPair() {
        XCTAssertEqual(modifierKeyIsDown(keyCode: 59, flags: flags(.control, device: 0x2000)), false)  // only right ctrl
        XCTAssertEqual(modifierKeyIsDown(keyCode: 62, flags: flags(.control, device: 0x2000)), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 59, flags: flags(.control, device: 0x1)), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 55, flags: flags(.command, device: 0x10)), false)    // only right cmd
        XCTAssertEqual(modifierKeyIsDown(keyCode: 54, flags: flags(.command, device: 0x10)), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 55, flags: flags(.command, device: 0x8)), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 58, flags: flags(.option, device: 0x40)), false)     // only right option
        XCTAssertEqual(modifierKeyIsDown(keyCode: 61, flags: flags(.option, device: 0x40)), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 58, flags: flags(.option, device: 0x20)), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 60, flags: flags(.shift, device: 0x4)), true)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 56, flags: flags(.shift, device: 0x4)), false)
        XCTAssertEqual(modifierKeyIsDown(keyCode: 63, flags: [.function]), true)                       // fn: no device bit
        XCTAssertEqual(modifierKeyIsDown(keyCode: 63, flags: []), false)
    }

    func testCapsLockIsNeverHeld() {
        var k = KeyTracker()
        k.down(57)
        XCTAssertFalse(k.isDown(57))
        XCTAssertEqual(k.route(keyCode: 57, down: true, flags: [.capsLock], pictureFocused: true), KeyDecision(.remote))
        XCTAssertEqual(k.releaseAll(), [])
        // Its toggle-off still goes to A while focused, and stays local without focus.
        XCTAssertEqual(k.route(keyCode: 57, down: false, flags: [], pictureFocused: true), KeyDecision(.remote))
        XCTAssertEqual(k.route(keyCode: 57, down: true, flags: [.capsLock], pictureFocused: false), KeyDecision(.local))
        XCTAssertEqual(k.releaseAll(), [])
    }

    // MARK: type-to-compose

    func testComposeKeyLetters() {
        XCTAssertTrue(isComposeKey(characters: "a", flags: [], isRepeat: false))
        XCTAssertTrue(isComposeKey(characters: "A", flags: [.shift], isRepeat: false))
        XCTAssertTrue(isComposeKey(characters: "a", flags: [.capsLock], isRepeat: false))
        XCTAssertTrue(isComposeKey(characters: "é", flags: [], isRepeat: false))
        XCTAssertTrue(isComposeKey(characters: "я", flags: [], isRepeat: false))
    }

    func testComposeKeyRejects() {
        XCTAssertFalse(isComposeKey(characters: "a", flags: [.command], isRepeat: false))
        XCTAssertFalse(isComposeKey(characters: "a", flags: [.control], isRepeat: false))
        XCTAssertFalse(isComposeKey(characters: "å", flags: [.option], isRepeat: false))
        XCTAssertFalse(isComposeKey(characters: "a", flags: [], isRepeat: true))
        XCTAssertFalse(isComposeKey(characters: "1", flags: [], isRepeat: false))
        XCTAssertFalse(isComposeKey(characters: " ", flags: [], isRepeat: false))
        XCTAssertFalse(isComposeKey(characters: "\r", flags: [], isRepeat: false))
        XCTAssertFalse(isComposeKey(characters: "ab", flags: [], isRepeat: false))
        XCTAssertFalse(isComposeKey(characters: "", flags: [], isRepeat: false))
        XCTAssertFalse(isComposeKey(characters: nil, flags: [], isRepeat: false))
        XCTAssertFalse(isComposeKey(characters: "\u{F700}", flags: [], isRepeat: false))  // up arrow
    }

    // MARK: inline bar (inline-ime §4.3 rule 6)

    private func bar(_ c: String?, _ flags: KeyFlags = [], repeat r: Bool = false, terminal: Bool = false,
                     secure: Bool = false, reserved: Bool = false, ascii: Bool = false, on: Bool = true,
                     down: Bool = true) -> Bool {
        inlineBarStart(keyDown: down, barOn: on, characters: c, flags: flags, isRepeat: r, terminal: terminal,
                       remoteSecure: secure, reserved: reserved, localASCII: { ascii })
    }

    func testInlineBarOpensOnPrintableKeysWithAChineseSource() {
        XCTAssertTrue(bar("x"))
        XCTAssertTrue(bar("X", [.shift]))
        XCTAssertTrue(bar("x", [.capsLock]))
        XCTAssertTrue(bar(","))
        XCTAssertTrue(bar("2"))
        XCTAssertTrue(bar("≈", [.option]), "⌥ on a picture: only ⌘ and ⌃ are chords (spec rule 2)")
        XCTAssertTrue(bar("x", terminal: true))
    }

    func testInlineBarLeavesEnglishAndChordsAlone() {
        // G6: an ASCII source sends the key as today; the source is not even asked otherwise.
        XCTAssertFalse(bar("y", ascii: true))
        XCTAssertFalse(bar("x", [.command]))
        XCTAssertFalse(bar("x", [.control]))
        XCTAssertFalse(bar("x", [.function]))
        XCTAssertFalse(bar("x", [.option], terminal: true), "a terminal's Alt-letter is a key")
        XCTAssertFalse(bar("x", repeat: true))
        XCTAssertFalse(bar("x", secure: true))
        XCTAssertFalse(bar("x", reserved: true))
        XCTAssertFalse(bar("x", on: false))
        XCTAssertFalse(bar("x", down: false))
        XCTAssertFalse(bar(" "))
        XCTAssertFalse(bar("\r"))
        XCTAssertFalse(bar("\u{1b}"))
        XCTAssertFalse(bar("\u{7f}"))
        XCTAssertFalse(bar("\u{F700}"))  // up arrow
        XCTAssertFalse(bar("\u{F704}"))  // F1
        XCTAssertFalse(bar("ab"))
        XCTAssertFalse(bar(""))
        XCTAssertFalse(bar(nil))
    }

    func testInlineBarAsksTheSourceLast() {
        var asked = 0
        _ = inlineBarStart(keyDown: true, barOn: true, characters: "x", flags: [.command], isRepeat: false,
                           localASCII: { asked += 1; return false })
        _ = inlineBarStart(keyDown: true, barOn: false, characters: "x", flags: [], isRepeat: false,
                           localASCII: { asked += 1; return false })
        XCTAssertEqual(asked, 0)
        XCTAssertTrue(inlineBarStart(keyDown: true, barOn: true, characters: "x", flags: [], isRepeat: false,
                                     localASCII: { asked += 1; return false }))
        XCTAssertEqual(asked, 1)
    }

    func testHoldQueuesLaterEventsInOrder() {
        var h = ComposeHold<String>()
        h.start(sid: 7, "n", now: 0)
        XCTAssertTrue(h.holding)
        XCTAssertEqual(h.add("i", now: 0.1), .held)
        XCTAssertEqual(h.add("h", now: 0.2), .held)
        XCTAssertEqual(h.take(sid: 7, now: 0.3), ["n", "i", "h"])
        XCTAssertFalse(h.holding)
    }

    func testComposeKeyUpIsNotSentToA() {
        // The compose press never reached A, so its release stays with rapp.
        var k = KeyTracker()
        XCTAssertEqual(k.route(keyCode: 45, down: false, flags: [], pictureFocused: true), KeyDecision(.local))
    }

    func testSlowFirstOpenStillReplays() {
        // The first panel open can take longer than a frame; the letters typed meanwhile are kept.
        var h = ComposeHold<String>()
        h.start(sid: 7, "n", now: 0)
        XCTAssertEqual(h.add("i", now: 0.3), .held)
        XCTAssertEqual(h.add("h", now: 0.7), .held)
        XCTAssertEqual(h.take(sid: 7, now: 0.9), ["n", "i", "h"])
    }

    func testExpiredHoldIsDropped() {
        var h = ComposeHold<String>()
        h.start(sid: 7, "n", now: 0)
        XCTAssertEqual(h.add("i", now: 1.6), .dropped)
        XCTAssertFalse(h.holding)
        XCTAssertEqual(h.take(sid: 7, now: 1.6), [])
    }

    func testExpiredHoldIsNotReplayed() {
        var h = ComposeHold<String>()
        h.start(sid: 7, "n", now: 0)
        XCTAssertEqual(h.take(sid: 7, now: 1.6), [])
    }

    func testTakeClearsTheHold() {
        var h = ComposeHold<String>()
        h.start(sid: 7, "n", now: 0)
        XCTAssertEqual(h.take(sid: 8, now: 0.1), [])
        XCTAssertFalse(h.holding)
        XCTAssertEqual(h.take(sid: 7, now: 0.1), [])
    }

    func testFnGlobeLetterIsNotACompose() {
        // Globe+E (emoji), Globe+F (full screen) are A's shortcuts.
        XCTAssertFalse(isComposeKey(characters: "e", flags: [.function], isRepeat: false))
    }

    func testFocusOnAnotherPictureDropsTheHold() {
        var h = ComposeHold<String>()
        h.start(sid: 7, "n", now: 0)
        h.focus(7)
        h.focus(nil)  // the panel's blur, before the replay: the hold stays
        XCTAssertTrue(h.holding)
        h.focus(8)
        XCTAssertFalse(h.holding)
        XCTAssertEqual(h.add("i", now: 0.1), .notHolding)
    }

    func testComposeTurnedOffDropsTheHold() {
        // The tab became a noComposer one before the panel opened: Dart ignores the compose_key, so
        // the keys after the letter must not sit in the hold for 1.5 s.
        var h = ComposeHold<String>()
        h.start(sid: 7, "n", now: 0)
        h.focus(7, compose: true)
        XCTAssertTrue(h.holding)
        h.focus(7, compose: false)
        XCTAssertFalse(h.holding)
    }

    func testAddReportsADroppedHold() {
        var h = ComposeHold<String>()
        XCTAssertEqual(h.add("x", now: 0), .notHolding)
        h.start(sid: 7, "n", now: 0)
        XCTAssertEqual(h.add("i", now: 0.1), .held)
        XCTAssertEqual(h.add("h", now: 1.6), .dropped)  // the caller lets go of what A holds
        XCTAssertEqual(h.add("a", now: 1.7), .notHolding)
    }

    func testComposeStartsOnlyForAFocusedComposePicture() {
        func start(_ down: Bool = true, composeOn: Bool = true, sid: Int64? = 3, c: String = "a") -> Int64? {
            composeStart(keyDown: down, composeOn: composeOn, targetSid: sid, characters: c, flags: [], isRepeat: false)
        }
        XCTAssertEqual(start(), 3)
        XCTAssertNil(start(composeOn: false))  // switch off, terminal, noComposer window
        XCTAssertNil(start(sid: nil))          // picture not focused
        XCTAssertNil(start(false))             // a release
        XCTAssertNil(start(c: "1"))             // not a letter
    }

    func testComposeNeverStartsInARemotePasswordField() {
        XCTAssertNil(composeStart(keyDown: true, composeOn: true, targetSid: 3, characters: "a", flags: [], isRepeat: false,
                                  remoteSecure: true))
        XCTAssertEqual(composeStart(keyDown: true, composeOn: true, targetSid: 3, characters: "a", flags: [], isRepeat: false,
                                    remoteSecure: false), 3)
    }

    func testHoldCap() {
        var h = ComposeHold<String>(cap: 3)
        h.start(sid: 7, "a", now: 0)
        XCTAssertEqual(h.add("b", now: 0), .held)
        XCTAssertEqual(h.add("c", now: 0), .held)
        XCTAssertEqual(h.add("d", now: 0), .dropped)
        XCTAssertFalse(h.holding)
    }

    func testWithSidedModifierBitsFillsMissingDeviceBits() {
        // Synthetic ⌘V with only the device-independent command bit (0x100000) gets left-command (0x8).
        XCTAssertEqual(withSidedModifierBits(.command).rawValue, KeyFlags.command.rawValue | 0x8)
        // All four sided modifiers get their left device bit when missing.
        let all: KeyFlags = [.command, .shift, .option, .control]
        XCTAssertEqual(withSidedModifierBits(all).rawValue, all.rawValue | 0x8 | 0x2 | 0x20 | 0x1)
        // Existing right-side bits are preserved without adding the left bit.
        let rightCmd = KeyFlags(rawValue: KeyFlags.command.rawValue | 0x10)
        XCTAssertEqual(withSidedModifierBits(rightCmd), rightCmd)
        let rightCtrl = KeyFlags(rawValue: KeyFlags.control.rawValue | 0x2000)
        XCTAssertEqual(withSidedModifierBits(rightCtrl), rightCtrl)
        // Plain events stay untouched.
        XCTAssertEqual(withSidedModifierBits([]), [])
    }
}
