// 写作面板快捷键 (gui.json `composer_hotkey`): the chord that opens the writing panel and moves the caret between it
// and the picture. Ctrl+Enter (⌃↩) unless the user records another in 全局设置. Keys are macOS virtual key codes and
// modifiers KeyFlags bits, as the voice hotkey's (voice_key_gate.dart), so the Swift twin
// (`Sources/RappSession/KeyRouting.swift` `ComposerHotkey`) reads the same value. ↩ and the keypad's enter are one key.
import 'package:flutter/foundation.dart' show TargetPlatform, defaultTargetPlatform;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' show ShortcutActivator;

import 'voice_key_gate.dart' show macFlags, macKeyCode, modifierCodes;

const int _shift = 1 << 17;
const int _control = 1 << 18;
const int _option = 1 << 19;
const int _command = 1 << 20;
const int _mask = _control | _option | _shift | _command;

/// ↩ and the keypad's enter.
const _enters = {36, 76};

/// Whether [code] with [mods] may be the writing panel's shortcut on this platform ([mac]): a non-modifier key other
/// than Esc and Tab, with ⌃, ⌥ or ⌘ (Ctrl, Alt; never Super/Win off macOS, which is the desktop's), and none of
/// rApp's own shortcuts (⌃⌘ anything and ⌘Q on macOS; Ctrl+[ Ctrl+] Ctrl+O elsewhere) or the editor's
/// select-all / copy / cut / paste / undo.
bool acceptsComposerCombo(int code, int mods, {required bool mac}) {
  final m = mods & _mask;
  if (modifierCodes.contains(code) || code == 53 || code == 48) return false;
  if (m & (_control | _option | _command) == 0) return false;
  if (m & (_control | _command) == (_control | _command)) return false;
  if (m == _command && code == 12) return false;
  if (!mac && m & _command != 0) return false;
  if (!mac && m == _control && const {33, 30, 31}.contains(code)) return false;
  // A, C, X, V, Z with the platform's edit modifier.
  if (m == (mac ? _command : _control) && const {0, 8, 7, 9, 6}.contains(code)) return false;
  return true;
}

class ComposerHotkey {
  const ComposerHotkey(this.keyCode, this.modifiers);

  /// Ctrl+Enter (⌃↩).
  static const standard = ComposerHotkey(36, _control);

  /// The macOS virtual key code.
  final int keyCode;

  /// KeyFlags bits within ⌃ ⌥ ⇧ ⌘.
  final int modifiers;

  /// Parses gui.json's value, `{"key_code":36,"modifiers":262144}`; anything missing, invalid or not allowed here
  /// gives [standard].
  factory ComposerHotkey.fromJson(Object? j, {bool? mac}) {
    if (j is! Map) return standard;
    final code = j['key_code'], mods = j['modifiers'];
    if (code is! int || mods is! int || code < 0 || code > 0xFFFF || mods < 0) return standard;
    final m = mods & _mask;
    return acceptsComposerCombo(code, m, mac: mac ?? defaultTargetPlatform == TargetPlatform.macOS)
        ? ComposerHotkey(code, m)
        : standard;
  }

  Map<String, Object?> toJson() => {'key_code': keyCode, 'modifiers': modifiers};

  /// A press of [code] with [flags] (KeyFlags) is this shortcut.
  bool matchesCode(int code, int flags) =>
      (code == keyCode || (_enters.contains(code) && _enters.contains(keyCode))) && flags & _mask == modifiers;

  /// [e] (a down, not a repeat, unless [anyPhase]: then its repeats and its up too) with what [hk] holds is this
  /// shortcut.
  bool matches(KeyEvent e, HardwareKeyboard hk, {bool anyPhase = false}) {
    if (!anyPhase && e is! KeyDownEvent) return false;
    final code = macKeyCode(e.physicalKey);
    return code != null && matchesCode(code, macFlags(hk));
  }

  /// The same for a key and the logical keys held ([termInputOf]'s view of the keyboard).
  bool matchesPressed(PhysicalKeyboardKey key, Set<LogicalKeyboardKey> pressed) {
    final code = macKeyCode(key);
    if (code == null) return false;
    bool any(List<LogicalKeyboardKey> ks) => ks.any(pressed.contains);
    var f = 0;
    if (any(const [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.controlRight])) f |= _control;
    if (any(const [LogicalKeyboardKey.altLeft, LogicalKeyboardKey.altRight])) f |= _option;
    if (any(const [LogicalKeyboardKey.shiftLeft, LogicalKeyboardKey.shiftRight])) f |= _shift;
    if (any(const [LogicalKeyboardKey.metaLeft, LogicalKeyboardKey.metaRight])) f |= _command;
    return matchesCode(code, f);
  }

  @override
  bool operator ==(Object other) => other is ComposerHotkey && other.keyCode == keyCode && other.modifiers == modifiers;

  @override
  int get hashCode => Object.hash(keyCode, modifiers);

  @override
  String toString() => 'ComposerHotkey(${toJson()})';
}

/// The shortcut in force, for the key handlers that have no MainState at hand (the window's shortcuts, the editor,
/// the picture's port, the terminal). MainState sets it from gui.json and on every change.
ComposerHotkey composerHotkey = ComposerHotkey.standard;

/// The window's binding for [composerHotkey] (a plain [SingleActivator] cannot follow a setting).
class ComposerActivator extends ShortcutActivator {
  const ComposerActivator();

  @override
  Iterable<LogicalKeyboardKey>? get triggers => null;

  @override
  bool accepts(KeyEvent event, HardwareKeyboard state) => composerHotkey.matches(event, state);

  @override
  String debugDescribeKeys() => 'composerHotkey';
}

sealed class ComposerRecord {
  const ComposerRecord();
}

/// A modifier alone so far: keep listening.
class ComposerRecordPending extends ComposerRecord {
  const ComposerRecordPending();
}

class ComposerRecordSet extends ComposerRecord {
  const ComposerRecordSet(this.hotkey);
  final ComposerHotkey hotkey;
}

/// Not allowed (see [acceptsComposerCombo]).
class ComposerRecordRejected extends ComposerRecord {
  const ComposerRecordRejected();
}

/// Esc.
class ComposerRecordAborted extends ComposerRecord {
  const ComposerRecordAborted();
}

/// One key down while recording a new shortcut.
ComposerRecord recordComposerKey(int code, int flags, {required bool mac}) {
  if (code == 53) return const ComposerRecordAborted();
  if (modifierCodes.contains(code)) return const ComposerRecordPending();
  final m = flags & _mask;
  return acceptsComposerCombo(code, m, mac: mac) ? ComposerRecordSet(ComposerHotkey(code, m)) : const ComposerRecordRejected();
}
