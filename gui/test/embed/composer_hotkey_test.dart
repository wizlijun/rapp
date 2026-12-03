import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/composer_hotkey.dart';
import 'package:rapp/embed/voice_hotkey.dart';

const ctrl = 1 << 18, alt = 1 << 19, shift = 1 << 17, cmd = 1 << 20;

void main() {
  test('what may be the shortcut', () {
    expect(acceptsComposerCombo(36, ctrl, mac: true), isTrue);
    expect(acceptsComposerCombo(36, alt, mac: false), isTrue);
    expect(acceptsComposerCombo(40, ctrl | alt, mac: false), isTrue); // Ctrl+Alt+K
    expect(acceptsComposerCombo(36, shift, mac: true), isFalse); // ⇧ alone types
    expect(acceptsComposerCombo(36, 0, mac: true), isFalse);
    expect(acceptsComposerCombo(53, ctrl, mac: true), isFalse); // Esc
    expect(acceptsComposerCombo(48, ctrl, mac: true), isFalse); // Tab
    expect(acceptsComposerCombo(59, ctrl, mac: true), isFalse); // a modifier key
    expect(acceptsComposerCombo(36, ctrl | cmd, mac: true), isFalse); // ⌃⌘ is rApp's
    expect(acceptsComposerCombo(12, cmd, mac: true), isFalse); // ⌘Q
    expect(acceptsComposerCombo(36, cmd, mac: true), isTrue); // ⌘↩
    expect(acceptsComposerCombo(36, cmd, mac: false), isFalse); // Super/Win is the desktop's
    expect(acceptsComposerCombo(31, ctrl, mac: false), isFalse); // Ctrl+O: 全景
    expect(acceptsComposerCombo(33, ctrl, mac: false), isFalse); // Ctrl+[
    expect(acceptsComposerCombo(31, ctrl, mac: true), isTrue); // ⌃O is free on macOS
    expect(acceptsComposerCombo(9, cmd, mac: true), isFalse); // ⌘V
    expect(acceptsComposerCombo(9, ctrl, mac: false), isFalse); // Ctrl+V
  });

  test('json: round trip; bad or not allowed is Ctrl+Enter', () {
    const k = ComposerHotkey(40, ctrl | alt);
    expect(ComposerHotkey.fromJson(k.toJson(), mac: false), k);
    expect(ComposerHotkey.fromJson(null, mac: true), ComposerHotkey.standard);
    expect(ComposerHotkey.fromJson({'key_code': 'x'}, mac: true), ComposerHotkey.standard);
    expect(ComposerHotkey.fromJson({'key_code': 36, 'modifiers': cmd}, mac: false), ComposerHotkey.standard);
    expect(ComposerHotkey.fromJson({'key_code': 36, 'modifiers': cmd}, mac: true), const ComposerHotkey(36, cmd));
    // Bits outside ⌃ ⌥ ⇧ ⌘ are dropped.
    expect(ComposerHotkey.fromJson({'key_code': 36, 'modifiers': ctrl | (1 << 23)}, mac: true), ComposerHotkey.standard);
  });

  test('↩ and the keypad enter are one key; modifiers must be exact', () {
    expect(ComposerHotkey.standard.matchesCode(36, ctrl), isTrue);
    expect(ComposerHotkey.standard.matchesCode(76, ctrl), isTrue);
    expect(ComposerHotkey.standard.matchesCode(36, ctrl | shift), isFalse);
    expect(ComposerHotkey.standard.matchesCode(36, ctrl | (1 << 23)), isTrue); // fn does not count
    expect(const ComposerHotkey(40, alt).matchesCode(36, alt), isFalse);
    final pressed = {LogicalKeyboardKey.altLeft};
    expect(const ComposerHotkey(36, alt).matchesPressed(PhysicalKeyboardKey.enter, pressed), isTrue);
    expect(const ComposerHotkey(36, alt).matchesPressed(PhysicalKeyboardKey.numpadEnter, pressed), isTrue);
    expect(ComposerHotkey.standard.matchesPressed(PhysicalKeyboardKey.enter, pressed), isFalse);
  });

  test('recording: Esc gives up, a modifier waits, a refused key says so', () {
    expect(recordComposerKey(53, 0, mac: true), isA<ComposerRecordAborted>());
    expect(recordComposerKey(59, ctrl, mac: true), isA<ComposerRecordPending>());
    expect(recordComposerKey(36, shift, mac: true), isA<ComposerRecordRejected>());
    final set = recordComposerKey(36, alt | (1 << 23), mac: true);
    expect((set as ComposerRecordSet).hotkey, const ComposerHotkey(36, alt));
  });

  test('names', () {
    expect(comboName(36, ctrl), '⌃↩');
    expect(comboName(36, ctrl, linux: true), 'Ctrl+Enter');
    expect(comboName(36, ctrl | alt, windows: true), 'Ctrl+Alt+Enter');
    expect(comboName(40, ctrl | alt), '⌃⌥K');
  });
}
