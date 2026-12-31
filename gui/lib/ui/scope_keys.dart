// The keys that step through the project menu's scopes in its order (自由区, the projects, 全部), wrapping: ⌃⌘← and
// ⌃⌘→ on a Mac and an iPad, Alt+Shift+← and Alt+Shift+→ on Windows, Linux and Android. ⌘← is the line start on Apple
// systems and Win/Super+← snaps the window elsewhere, so neither is used; ⌃⌘ is rApp's chord, which the remote
// picture already leaves to rApp. Each device shows its own keys, and none where it has no keyboard to press them.
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../keyboard_attached.dart';
import 'main_state.dart';

bool get _apple => defaultTargetPlatform == TargetPlatform.macOS || defaultTargetPlatform == TargetPlatform.iOS;

/// What the project menu shows on the row [delta] (-1 or 1) steps to: this device's key, or null where it shows none
/// (a phone or tablet with no keyboard attached).
String? scopeKeyLabel(int delta) {
  final arrow = delta < 0 ? '←' : '→';
  return switch (defaultTargetPlatform) {
    TargetPlatform.macOS => '⌃⌘$arrow',
    TargetPlatform.iOS => keyboardAttached.value ? '⌃⌘$arrow' : null,
    TargetPlatform.windows || TargetPlatform.linux => 'Alt+Shift+$arrow',
    TargetPlatform.android => keyboardAttached.value ? 'Alt+Shift+$arrow' : null,
    _ => null,
  };
}

/// Keys whose press [scopeShortcut] took: their repeats and their release are taken too.
final _taken = <PhysicalKeyboardKey>{};

/// True when [e] was a scope key and it stepped: the chord plus ← or → (by where the key sits). A held chord steps
/// once. With no project (no menu) the key is left to whoever has the keyboard.
bool scopeShortcut(KeyEvent e, MainState s) {
  final k = e.physicalKey;
  if (e is KeyUpEvent) return _taken.remove(k);
  if (e is KeyRepeatEvent) return _taken.contains(k);
  _taken.remove(k);
  final delta = k == PhysicalKeyboardKey.arrowLeft
      ? -1
      : k == PhysicalKeyboardKey.arrowRight
          ? 1
          : 0;
  if (delta == 0 || s.projects.isEmpty || !_chord()) return false;
  _taken.add(k);
  s.stepScope(delta);
  return true;
}

/// ⌃⌘ alone on Apple systems; Alt+Shift alone elsewhere, AltGr not counting as Alt.
bool _chord() {
  final hw = HardwareKeyboard.instance;
  if (_apple) return hw.isControlPressed && hw.isMetaPressed && !hw.isAltPressed && !hw.isShiftPressed;
  return hw.isAltPressed &&
      hw.isShiftPressed &&
      !hw.isControlPressed &&
      !hw.isMetaPressed &&
      !hw.logicalKeysPressed.contains(LogicalKeyboardKey.altGraph);
}
