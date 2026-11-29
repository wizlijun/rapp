# 直打（收起写字板留着软键盘）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On iPad / Android / iPhone without a hardware keyboard, the first 「收起」 folds the 写字板 and keeps the soft keyboard typing straight into the remote (串流窗口 and 文本终端); the button then reads 「收键盘」 and a second tap puts the keyboard away.

**Architecture:** `ComposerModel` gains a third state, `direct`, entered by a new user-fold entry `fold(softKeyboard:)`. While `direct`, `InputDock` mounts `DirectKeys`, a zero-size `TextInputClient` that holds the system keyboard and turns its edits and key events into `DirectStroke`s. A stroke goes to the same senders the hardware keyboard and the 快捷区 use: `port.key` / `composerSend` for apps, a new `session.termDirect` hook that runs TermStage's own key path for terminals. A native hardware-keyboard signal (`keyboardAttached`) decides whether a soft keyboard is really on screen.

**Tech Stack:** Flutter/Dart (gui/lib), Swift (ios/Runner/IosPlugin.swift), Kotlin (android/app/…/RappApplication.kt, MainActivity.kt).

**Spec:** `docs/superpowers/specs/2026-11-29-rapp-direct-keyboard-design.md`

## Global Constraints

- Touch platforms only (`touchPlatform(defaultTargetPlatform)`): macOS/Linux/Windows behaviour must not change.
- Button copy: 「输入」/「收起」/「收键盘」; phone reply bar keeps 「打字输入」 for 关. 收键盘 uses the same icon as 收起 (`Icons.keyboard_hide_outlined`) and stays `active`.
- Hint copy: 「键盘直接打到远端」, via `MainState.say`, once per app launch.
- Only user fold actions go to 直打: stack 收起 (`_openToggle`), corner 收起, ＋ menu 收起 (composer_plus.dart:352), pull-down (`onPullClose`), phone reply bar 收起. Everything else that calls `collapse()` (send auto-collapse in `_allSent`, Android back `closeComposer`, session close, `noComposer`) still goes straight to 关.
- 「屏幕上有软键盘」 = `MediaQuery.viewInsetsOf(context).bottom > 0 && !keyboardAttached.value`.
- The existing `hardwareKeyboard()` (platform_caps.dart:127) and its callers stay as they are; only 直打 reads the new signal.
- Catcher config: `TextInputType.visiblePassword`, `autocorrect: false`, `enableSuggestions: false`, `smartQuotesType: disabled`, `smartDashesType: disabled`, `textCapitalization: none`, `inputAction: TextInputAction.newline`.
- Latch: any non-modifier key sent from 直打 uses up the latch (`latch.used()`), as on the hardware path.
- Exited (`!_canInput`) or frozen terminal panes, and frozen pictures (`state.sendBlocked(sid)`), send nothing.
- Per CLAUDE.md: no version bump, tag, push; run `scripts/build-android.sh debug` before merging (this touches `gui/android/`).

## Review Focus

1. **One tap → two keys on Android.** An IME that sends both a Backspace/Enter `KeyEvent` and the matching text edit must send it once. → Task 4 test `key event then matching edit sends once`.
2. **Keyboard flicker on fold.** The editor letting go and the catcher taking over in different frames drops and re-raises the keyboard; the momentary `viewInsets` dip must not end 直打. → Task 4 test `a keyboard dip shorter than the grace does not end direct`.
3. **A tap on the picture or terminal steals focus** and the keyboard goes down. → Task 5 tests `tap on terminal while direct keeps the catcher focused` and the picture one.
4. **Session switch carries 直打 along.** The new session must start at 关, and the old one must not be left `direct` behind its back. → Task 4 test `disposing the catcher ends direct after the frame`.
5. **The 快捷区 folds itself.** Android soft ⌫/⏎ arrive as key events, and the auto-fold after a hardware key (`typedIntoPicture`) would hide the 快捷区 mid-typing. → Task 4 test `a soft key while direct does not fold the quick area`.
6. **Pinyin composing.** A candidate still composing must send nothing; once committed, the whole run goes as one text. → Task 2 test `composing sends nothing, commit sends DirectText`.

---

### Task 1: Native hardware-keyboard signal

**Files:**
- Create: `gui/lib/keyboard_attached.dart`
- Modify: `gui/lib/mobile_channel.dart` (abstract `Future<bool> hardwareKeyboardAttached()`; doc on `events` adds `keyboardChanged`)
- Modify: `gui/lib/ios_channel.dart`, `gui/lib/android_channel.dart` (implement it: `invokeMethod<bool>('hardwareKeyboard') ?? false`, `MissingPluginException` → false)
- Modify: `gui/ios/Runner/IosPlugin.swift` (`case "hardwareKeyboard": result(GCKeyboard.coalesced != nil)`; `import GameController`; observe `.GCKeyboardDidConnect` / `.GCKeyboardDidDisconnect` → `channel.invokeMethod("keyboardChanged", arguments: nil)`)
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/RappApplication.kt` (`"hardwareKeyboard" -> result.success(attachedOf(app.resources.configuration))`; `fun configChanged(c: Configuration)` pushes `keyboardChanged` when `attachedOf(c)` changes; `attachedOf(c) = c.keyboard == Configuration.KEYBOARD_QWERTY && c.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO`)
- Modify: `gui/android/app/src/main/kotlin/com/rapphub/rapp/MainActivity.kt` (`override fun onConfigurationChanged` → host `configChanged`; the manifest already lists `keyboard|keyboardHidden` in `configChanges`)
- Modify: `gui/lib/main_mobile.dart` (call `watchKeyboardAttached(mobileChannel)` next to `watchHardwareKeys()`)
- Test: `gui/test/keyboard_attached_test.dart`, `gui/test/ios_channel_test.dart`, `gui/test/android_channel_test.dart`

**Interfaces:**
- Produces: `final ValueNotifier<bool> keyboardAttached` (false until the first answer); `Future<void> watchKeyboardAttached(MobileChannel ch)` (asks once, then asks again on every `keyboardChanged` event; idempotent); `bool softKeyboardUp(BuildContext context)` = the Global Constraints formula.

- [ ] **Step 1: Write the failing tests**

`keyboard_attached_test.dart`, with a small fake `MobileChannel` (answers a settable bool, events from a `StreamController<String>`):
- `starts false, takes the first answer` — fake answers true; after `await watchKeyboardAttached(fake)` → `keyboardAttached.value == true`.
- `keyboardChanged asks again` — answer flips to false, emit `'keyboardChanged'`, pump → false.
- `other events do not ask` — emit `'pathChanged'` → ask count unchanged.
- `softKeyboardUp` widget test: `MediaQuery(viewInsets: bottom 300)` + `keyboardAttached.value = false` → true; with `keyboardAttached.value = true` → false; insets 0 → false.

Channel tests: mock handler answering `hardwareKeyboard` with true → `hardwareKeyboardAttached()` is true; no handler (`MissingPluginException`) → false.

- [ ] **Step 2: Run them to see them fail**

Run: `cd gui && ~/development/flutter/bin/flutter test test/keyboard_attached_test.dart test/ios_channel_test.dart test/android_channel_test.dart`
Expected: FAIL (`keyboard_attached.dart` missing, `hardwareKeyboardAttached` not defined).

- [ ] **Step 3: Implement the Dart side, then Swift and Kotlin as listed under Files**

- [ ] **Step 4: Run the tests again**

Same command. Expected: PASS.

- [ ] **Step 5: Build both natives**

Run: `cd gui && ~/development/flutter/bin/flutter build ios --debug --no-codesign` and `../scripts/build-android.sh debug` (from the repo root: `scripts/build-android.sh debug`).
Expected: both build.

- [ ] **Step 6: Commit**

```bash
git add gui/lib/keyboard_attached.dart gui/lib/mobile_channel.dart gui/lib/ios_channel.dart gui/lib/android_channel.dart gui/lib/main_mobile.dart gui/ios/Runner/IosPlugin.swift gui/android/app/src/main/kotlin/com/rapphub/rapp/ gui/test/
git commit -m "feat(gui): native hardware-keyboard signal for direct typing"
```

---

### Task 2: Strokes from the catcher's edits and keys (pure)

**Files:**
- Create: `gui/lib/embed/direct_input.dart`
- Modify: `gui/lib/embed/key_bar_keys.dart` (add `usKeyOf`)
- Test: `gui/test/embed/direct_input_test.dart`, `gui/test/embed/key_bar_keys_test.dart`

**Interfaces:**
- Produces:
  - `sealed class DirectStroke`; `DirectChar(String ch)` (one printable ASCII char, 0x20–0x7E), `DirectBack()`, `DirectEnter()`, `DirectText(String text)` (a run with no ASCII-printable or newline in it). All `==`-comparable (use `final class` + `operator ==`/`hashCode`, or records) so tests compare lists.
  - `const directSentinel = '​'`; `const directRest = TextEditingValue(text: directSentinel, selection: TextSelection.collapsed(offset: 1))`.
  - `List<DirectStroke> directStrokesOf(TextEditingValue now)`: the catcher always holds `directRest` before an edit. Composing range valid and non-empty → `[]`. Text not starting with the sentinel → a leading `DirectBack()`. The rest after the sentinel, in order: `\n` → `DirectEnter()`, each ASCII printable → `DirectChar`, each maximal run of other chars → `DirectText`. `now == directRest` → `[]`.
  - `DirectStroke? directStrokeOfKey(KeyEvent e)`: `KeyDownEvent`/`KeyRepeatEvent` of `LogicalKeyboardKey.backspace` → `DirectBack()`; of `enter`/`numpadEnter` → `DirectEnter()`; anything else (key ups, letters) → null.
  - `({int code, bool shift})? usKeyOf(String ch)`: US layout, macOS key codes. Letters from `macLetterCodes` (upper case → shift). Digits `1`18 `2`19 `3`20 `4`21 `5`23 `6`22 `7`26 `8`28 `9`25 `0`29. `-`27 `=`24 `[`33 `]`30 `\`42 `;`41 `'`39 `,`43 `.`47 `/`44 `` ` ``50, space 49. Shifted: `!@#$%^&*()` on 1…0's codes, `_`27 `+`24 `{`33 `}`30 `|`42 `:`41 `"`39 `<`43 `>`47 `?`44 `~`50. Anything else → null.

- [ ] **Step 1: Write the failing tests**

`direct_input_test.dart`:
- `typed letters`: `TextEditingValue(text: '​ab', selection: collapsed(3))` → `[DirectChar('a'), DirectChar('b')]`.
- `sentinel deleted is one back`: `TextEditingValue(text: '', selection: collapsed(0))` → `[DirectBack()]`.
- `newline is enter`: `'​\n'` → `[DirectEnter()]`.
- `mixed run`: `'​a你好b'` → `[DirectChar('a'), DirectText('你好'), DirectChar('b')]`.
- `composing sends nothing, commit sends DirectText`: `'​ni'` with `composing: TextRange(start: 1, end: 3)` → `[]`; `'​你'` with `TextRange.empty` → `[DirectText('你')]`.
- `rest is nothing`: `directRest` → `[]`.
- `directStrokeOfKey`: backspace down → `DirectBack()`, backspace repeat → `DirectBack()`, enter down → `DirectEnter()`, backspace up → null, `KeyA` down → null.

`key_bar_keys_test.dart`: `usKeyOf('a') == (code: 0, shift: false)`, `usKeyOf('A') == (code: 0, shift: true)`, `usKeyOf('1') == (code: 18, shift: false)`, `usKeyOf('!') == (code: 18, shift: true)`, `usKeyOf(' ') == (code: 49, shift: false)`, `usKeyOf('?') == (code: 44, shift: true)`, `usKeyOf('é') == null`; and every char 0x20–0x7E has a non-null answer.

- [ ] **Step 2: Run them to see them fail**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/direct_input_test.dart test/embed/key_bar_keys_test.dart`
Expected: FAIL (not defined).

- [ ] **Step 3: Implement as in Interfaces**

- [ ] **Step 4: Run them again**

Same command. Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add gui/lib/embed/direct_input.dart gui/lib/embed/key_bar_keys.dart gui/test/embed/direct_input_test.dart gui/test/embed/key_bar_keys_test.dart
git commit -m "feat(gui): direct-typing strokes from soft keyboard edits and keys"
```

---

### Task 3: Sending a stroke (app and terminal)

**Files:**
- Create: `gui/lib/embed/direct_send.dart`
- Modify: `gui/lib/embed/remote_session.dart` (new hook `void Function(DirectStroke stroke)? termDirect;`, next to `termSent`)
- Modify: `gui/lib/term/term_stage.dart` (extract the part of `_termKey` after `termInputOf` — the `!_canInput || widget.frozen` guard, the latch block, the `switch (input)` — into `KeyEventResult _sendInput(TermInput? input, {bool repeat = false})`; `_termKey` calls it with `repeat: e is KeyRepeatEvent`. Install `widget.session.termDirect = _direct` in initState/didUpdateWidget/dispose exactly as `termSent` is. `_direct` maps `DirectChar(ch)`/`DirectText(t)` → `TermText`, `DirectBack` → `TermKeys(['Backspace'])`, `DirectEnter` → `TermKeys(['Enter'])` and calls `_sendInput`.)
- Test: `gui/test/embed/direct_send_test.dart`, `gui/test/term/term_stage_test.dart` (or the file there that already tests `_termKey` latches)

**Interfaces:**
- Consumes: Task 2 `DirectStroke`, `usKeyOf`; `keyLatchOf`, `appModifierCodes` (key_bar.dart); `SessionPort.key`, `SessionPort.composerSend`; `MainState.sendBlocked`, `MainState.termPort`.
- Produces: `void sendDirect(MainState state, RemoteSession session, SessionPort port, DirectStroke stroke)`.
  - Terminal (`state.termPort?.owns(session.sid) == true`): `session.termDirect?.call(stroke)`; nothing else.
  - App, `state.sendBlocked(session.sid)` → nothing.
  - App, `latch = keyLatchOf(state, session)`, `on = latch.flags`:
    - `DirectChar(ch)`: `k = usKeyOf(ch)`; null → as `DirectText(ch)`; else `port.key(sid, k.code, on | (k.shift ? latchShift : 0))`, then `if (on != 0) latch.used()`.
    - `DirectBack` → `port.key(sid, 51, on)`; `DirectEnter` → `port.key(sid, 36, on)`; then `if (on != 0) latch.used()`.
    - `DirectText(t)` → `port.composerSend(sid, [{'text': t}])`; latch untouched.

- [ ] **Step 1: Write the failing tests**

`direct_send_test.dart` (MainState with `FakeSessionPort`, app session as in `key_bar_test.dart`):
- `letter goes as its key`: `DirectChar('a')` → `calls` last is `('key', {sid, keyCode: 0, modifiers: 0})`.
- `capital adds shift`: `DirectChar('A')` → modifiers `latchShift`.
- `back and enter`: codes 51 and 36.
- `non-ASCII goes as text`: `DirectText('你好')` → `('composer_send', {sid, pieces: [{'text': '你好'}]})`.
- `latched ctrl rides the next key and is used up`: `state.appLatch` tapped ⌃ (as `modifier_latch_test.dart` does), `DirectChar('1')` → modifiers `latchCtrl`, then `appLatch.flags == 0`.
- `frozen sends nothing`: record frozen → no `key` call.
- `terminal goes through termDirect`: terminal session (FakeTermSessionPort seeded), `session.termDirect = log.add` → `sendDirect(..., DirectChar('x'))` puts `DirectChar('x')` in `log`, no port call.

TermStage tests (pumped as the existing ones are, focus not needed):
- `termDirect types text`: `session.termDirect!(DirectChar('l'))` → port `('type', {text: 'l'})`.
- `termDirect back and enter`: `('keys', {keys: ['Backspace']})`, `('keys', {keys: ['Enter']})`.
- `termDirect with ctrl latched`: latch ⌃, `DirectChar('c')` → `('keys', {keys: ['Ctrl-C']})`, latch used.
- `termDirect with cmd latched`: latch ⌘, `DirectChar('t')` → `termCommand` path runs (a new terminal is asked for, as the existing ⌘-latch test checks), nothing typed.
- `exited pane takes nothing`: pane exited → no `type`/`keys` call.

- [ ] **Step 2: Run them to see them fail**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/direct_send_test.dart test/term/`
Expected: the new tests FAIL; the existing terminal tests still PASS.

- [ ] **Step 3: Implement as in Files and Interfaces**

The `_sendInput` extraction must not change `_termKey`'s behaviour: run the whole `test/term/` folder after it before adding `_direct`.

- [ ] **Step 4: Run them again**

Same command. Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add gui/lib/embed/direct_send.dart gui/lib/embed/remote_session.dart gui/lib/term/term_stage.dart gui/test/
git commit -m "feat(gui): send direct-typing strokes through the app and terminal key paths"
```

---

### Task 4: The 直打 state, the catcher, the buttons

**Files:**
- Modify: `gui/lib/embed/composer_model.dart` (`direct`, `fold`, `endDirect`; `_setOpen(true, …)` and `collapse()` clear `direct`)
- Create: `gui/lib/embed/direct_keys.dart`
- Modify: `gui/lib/embed/input_dock.dart` (`_changed` close branch: `if (!c.direct) c.releaseFocus();`; build mounts `DirectKeys(state, session, port, keyboard: widget.keyboard)` when `c.direct && !c.open`; `onPullClose: ios && _open ? () => s.composer.fold(softKeyboard: softKeyboardUp(context)) : null`)
- Modify: `gui/lib/embed/composer_panel.dart` (`_openToggle` ~858 and the corner button ~655 both use `composerToggle`)
- Modify: `gui/lib/embed/composer_plus.dart:352` (收起 → `fold(softKeyboard: softKeyboardUp(context))`)
- Modify: `gui/lib/embed/key_bar.dart` (`typedIntoPicture` adds `&& !session.composer.direct`: an Android soft ⌫/⏎ key event while 直打 must not fold the 快捷区 the way a hardware key does)
- Modify: `gui/lib/phone/session_view.dart:269` and `gui/lib/phone/reply_bar.dart` (label from `composerToggle(..., off: '打字输入')`)
- Test: `gui/test/embed/composer_model_test.dart`, `gui/test/embed/direct_keys_test.dart`, `gui/test/embed/input_dock_test.dart`, `gui/test/embed/key_bar_test.dart`, `gui/test/embed/composer_panel_test.dart`

**Interfaces:**
- Consumes: Task 1 `keyboardAttached`, `softKeyboardUp`; Task 2 `directRest`, `directStrokesOf`, `directStrokeOfKey`; Task 3 `sendDirect`.
- Produces:
  - `ComposerModel`: `bool get direct`; `void fold({required bool softKeyboard})` — open and `softKeyboard` → `direct = true` then `open = false`; otherwise `collapse()`. `void endDirect()` — no-op unless direct; clears it, notifies. Any `open = true` clears `direct` (the clip 「插入」 / `ComposerInsertEvent` exception in spec §4.1).
  - `({String label, IconData icon, bool active, VoidCallback onPressed}) composerToggle(BuildContext context, ComposerModel c, {String off = '输入'})` in composer_panel.dart: open → (`收起`, keyboard_hide_outlined, active, `c.fold(softKeyboard: softKeyboardUp(context))`); direct → (`收键盘`, keyboard_hide_outlined, active, `c.endDirect`); else → (`off`, keyboard_outlined, not active, `c.open = true`). Button `semanticLabel` = label.
  - `class DirectKeys extends StatefulWidget` (`state`, `session`, `port`, `double keyboard`). Zero-size; a `Focus` (its `onKeyEvent` handles `directStrokeOfKey`) around a raw `TextInputClient` attached with the Global Constraints config, value `directRest`, focused and shown in initState.
    - `updateEditingValue(v)`: `directStrokesOf(v)` each through `sendDirect`, except a `DirectBack`/`DirectEnter` swallowed by a key event of the same kind earlier in the same frame (the flag clears post-frame); then, unless composing, set the value back to `directRest`.
    - Ends 直打 (`session.composer.endDirect()`) on: `connectionClosed()`; the focus node losing focus; `keyboard` having been > 0 and then staying 0 for `directDipGrace = Duration(milliseconds: 300)`; `keyboardAttached` turning true; `state.sendBlocked(session.sid)`; app lifecycle leaving `resumed`. `dispose` closes the connection and calls `endDirect` in a post-frame callback (never during the unmount).
    - First mount after app launch: `state.say('键盘直接打到远端')` once (a top-level `bool _directHinted`).

- [ ] **Step 1: Write the failing tests**

`composer_model_test.dart`:
- `fold with a soft keyboard goes direct`: open, `fold(softKeyboard: true)` → `open == false`, `direct == true`.
- `fold without one is collapse`: `fold(softKeyboard: false)` → `direct == false`, `open == false`.
- `collapse never goes direct`: open, `collapse()` → `direct == false`.
- `opening clears direct`: direct, `open = true` → `direct == false`.
- `endDirect`: direct → false, one notify; not direct → no notify.

`direct_keys_test.dart` (`DirectKeys` pumped over a MainState with `FakeSessionPort`, an app session in `direct`):
- `typing sends keys`: `tester.testTextInput.updateEditingValue(TextEditingValue(text: '​hi', selection: collapsed(3)))` → `key` calls with codes 4 and 34; the client's value is back to `directRest` (`tester.testTextInput.editingState`).
- `key event then matching edit sends once`: `tester.sendKeyEvent(LogicalKeyboardKey.backspace)` then `updateEditingValue(TextEditingValue(text: '', selection: collapsed(0)))` in the same frame → exactly one `key` call with code 51.
- `edit without key event still sends`: a bare `''` edit → one code-51 call.
- `connection closed ends direct`: `tester.testTextInput.closeConnection()` → `composer.direct == false`.
- `keyboard gone ends direct`: pump with `keyboard: 300`, then `keyboard: 0`, pump 350 ms → `direct == false`.
- `a keyboard dip shorter than the grace does not end direct`: 300 → 0 → (100 ms) → 300, pump 400 ms → still `direct`.
- `hardware keyboard ends direct`: `keyboardAttached.value = true` → false.
- `disposing the catcher ends direct after the frame`: unmount → `direct` still true inside the frame, false after `pump()`; no FlutterError.
- `hint once per launch`: mount twice (end and re-enter) → `state.hint` was `键盘直接打到远端` once (count `say` via `hintHistory` or a listener).

`input_dock_test.dart`:
- `folding to direct keeps focus off releaseFocus`: open then `fold(softKeyboard: true)` → `composer.releaseTick` unchanged, a `DirectKeys` is in the tree.
- `collapse still releases`: open then `collapse()` → `releaseTick` +1, no `DirectKeys`.
- `stack stands above the keyboard while direct`: `keyboard: 300`, direct → the `composer-open` button's bottom is above `size.height - 300` (same check the open-panel tests use with `restStackBottom`).

`key_bar_test.dart`:
- `a soft key while direct does not fold the quick area`: app session, `pictureFocused == sid`, `quickAutoHide` on, direct → `tester.sendKeyEvent(LogicalKeyboardKey.backspace)` → `quickHidden` still false.

`composer_panel_test.dart`:
- `button reads 收起 then 收键盘 then 输入`: with `MediaQuery(viewInsets: bottom 300)`, `keyboardAttached.value = false`: open → tap `composer-open` → text `收键盘`, `direct`; tap again → `输入`, not direct.
- `with a hardware keyboard one tap is enough`: `keyboardAttached.value = true` → open, tap → `输入`.

- [ ] **Step 2: Run them to see them fail**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed/composer_model_test.dart test/embed/direct_keys_test.dart test/embed/input_dock_test.dart test/embed/composer_panel_test.dart`
Expected: the new tests FAIL.

- [ ] **Step 3: Implement as in Files and Interfaces**

The catcher must take focus in the same frame the panel lets go (FlutterEditor on iOS and Android): Flutter's `TextInput` defers the hide to the end of the frame and cancels it when another client attaches, so the keyboard stays up. Mount `DirectKeys` from the same `_changed` notification and attach in `initState`, not post-frame.

- [ ] **Step 4: Run them again, then the whole embed and phone folders**

Run: `cd gui && ~/development/flutter/bin/flutter test test/embed test/phone`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add gui/lib/embed/ gui/lib/phone/ gui/test/
git commit -m "feat(gui): 收起 keeps the soft keyboard typing into the remote (直打)"
```

---

### Task 5: Focus guards, reading view, terminal rows

**Files:**
- Modify: `gui/lib/term/term_stage.dart` (`_onDown` :636, `twoDown` :761, `_focusIfWanted` :474: skip `_focus.requestFocus()` while `widget.session.composer.direct`; the tap itself still goes through)
- Modify: `gui/lib/embed/picture.dart` (:167, :211, :454: skip `_focus.requestFocus()` while direct; `state.focusPicture` still runs so the remote gets the focus)
- Modify: `gui/lib/phone/session_view.dart` (listen to `rs.composer`; when it turns `direct` and `reading`, `setState(() => _raw = true)`)
- Test: `gui/test/term/` (the file that tests `_onDown` focus), `gui/test/embed/` picture focus test (`focus_gray_test.dart` or `pointer_test.dart`, whichever pumps `Picture`), `gui/test/phone/session_view_test.dart`

**Interfaces:**
- Consumes: Task 4 `ComposerModel.direct`, `DirectKeys`.

- [ ] **Step 1: Write the failing tests**

- `tap on terminal while direct keeps the catcher focused`: terminal stage + composer layer, direct, `DirectKeys` focused; tap the grid → `DirectKeys`' focus node still `hasFocus`, `composer.direct` still true.
- `tap on terminal off direct takes focus` (unchanged behaviour): not direct → the stage's focus node has focus.
- `tap on picture while direct keeps the catcher focused`: same for `Picture`; `state.pictureFocused == sid` still set.
- `reading view switches to 看原样 on direct`: phone `SessionView` on a terminal with a reading model (`reading` true), `composer.fold(softKeyboard: true)` from open → `find.text('看阅读视图')` (the toggle now offers going back), and the TermStage is no longer under `Offstage(offstage: true)`.
- `unzoomed terminal keeps the cursor row above the keyboard`: TermStage with `keyboard: 300`, unzoomed, cursor on the last grid row → the row count it reports for reading (`_rowsSeen`, through whatever the existing keyboard tests at :549/:701 observe) excludes the rows under the keyboard, and the view follows the cursor there. If it already passes, keep it as a guard; if not, make the unzoomed case follow the cursor too (spec §4.4).

- [ ] **Step 2: Run them to see them fail**

Run: `cd gui && ~/development/flutter/bin/flutter test test/term test/embed test/phone`
Expected: the new direct tests FAIL; the others PASS.

- [ ] **Step 3: Implement as in Files**

- [ ] **Step 4: Run the full Dart gate**

Run: `cd gui && ~/development/flutter/bin/flutter analyze && ~/development/flutter/bin/flutter test`
Expected: no issues, all PASS. Revert `pubspec.lock` if flutter touched it (memory: flutter-path).

- [ ] **Step 5: Commit**

```bash
git add gui/lib/ gui/test/
git commit -m "feat(gui): direct typing keeps focus on taps; phone reading view shows the terminal"
```

---

### Task 6: Builds, checklist, merge

**Files:**
- Modify: `tasks/todo.md` (new section 「直打（收起留键盘）实机检查」 with spec §8 checks 1–14 verbatim, plus one follow-up line: 「`hardwareKeyboard()` 的现有调用方要不要改用新信号」)

- [ ] **Step 1: Build iOS and Android**

Run: `cd gui && ~/development/flutter/bin/flutter build ios --debug --no-codesign` and, from the repo root, `scripts/build-android.sh debug`.
Expected: both succeed.

- [ ] **Step 2: Write the todo section and commit**

```bash
git add tasks/todo.md
git commit -m "docs(todo): 直打 real-device checks"
```

- [ ] **Step 3: Merge into local main (CLAUDE.md)**

`git merge main` on feat/direct-keyboard, rerun `flutter analyze && flutter test` if anything came in, then in `/Users/bruce/git/rapp`: `git merge --no-ff feat/direct-keyboard -m "merge: 收起写字板后软键盘留着，直接打到远端（feat/direct-keyboard）"`. No version bump, tag or push.
