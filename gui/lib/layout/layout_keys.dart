import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../ui/main_state.dart';

/// The cell keys, by where they sit on the keyboard (Shift+3 is still the 3 key).
final _cellKeys = {
  PhysicalKeyboardKey.digit1: 1,
  PhysicalKeyboardKey.digit2: 2,
  PhysicalKeyboardKey.digit3: 3,
  PhysicalKeyboardKey.digit4: 4,
};

/// Keys whose press [layoutShortcut] took: their repeats and their release are taken too, so the remote never sees
/// half a key.
final _taken = <PhysicalKeyboardKey>{};

/// The layout's own keys (D15), true when [e] was one of them and was handled: the chord plus 1–4 focuses that
/// cell, plus ⏎ zooms in or out. The chord is ⌃⌘ on a Mac and Ctrl+Alt+Shift elsewhere (AltGr does not count).
/// Only while a layout is loaded; any other key, ⌃⌘ arrows included, is left to whoever has the keyboard.
bool layoutShortcut(KeyEvent e, MainState s) {
  final k = e.physicalKey;
  if (e is KeyUpEvent) return _taken.remove(k);
  if (e is KeyRepeatEvent) return _taken.contains(k);
  _taken.remove(k);
  if (s.loadedLayout == null) return false;
  final n = _cellKeys[k];
  if (n == null && k != PhysicalKeyboardKey.enter) return false;
  if (!rappChord()) return false;
  _taken.add(k);
  n == null ? s.toggleLayoutZoom() : s.focusCellN(n);
  return true;
}

/// rApp's chord (D15) is held: ⌃⌘ on a Mac, with ⇧ too when [shifted]; Ctrl+Alt+Shift elsewhere, where the chord
/// has its Shift already and [shifted] changes nothing. AltGr does not count as Alt.
bool rappChord({bool shifted = false}) {
  final hw = HardwareKeyboard.instance;
  if (defaultTargetPlatform == TargetPlatform.macOS) {
    return hw.isControlPressed && hw.isMetaPressed && !hw.isAltPressed && hw.isShiftPressed == shifted;
  }
  final logical = hw.logicalKeysPressed;
  final altGr = logical.contains(LogicalKeyboardKey.altGraph) ||
      logical.contains(LogicalKeyboardKey.altRight) ||
      hw.physicalKeysPressed.contains(PhysicalKeyboardKey.altRight);
  return hw.isControlPressed &&
      hw.isShiftPressed &&
      logical.contains(LogicalKeyboardKey.altLeft) &&
      !altGr &&
      !hw.isMetaPressed;
}
