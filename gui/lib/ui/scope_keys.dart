// The key back to 上一个项目: ⌃⌘⇧[ on a Mac, Ctrl+Alt+Shift+[ elsewhere (layout spec D15's chord). ⌃⌘[ stays the
// previous session's.
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../layout/layout_keys.dart';
import 'main_state.dart';

/// What the scope menu's ↩ row shows for the key.
String get scopeShortcutLabel => defaultTargetPlatform == TargetPlatform.macOS ? '⌃⌘⇧[' : 'Ctrl+Alt+Shift+[';

/// Keys whose press [scopeShortcut] took: their repeats and their release are taken too.
final _taken = <PhysicalKeyboardKey>{};

/// True when [e] was the key back to the previous project and it went there: the chord with Shift plus the [ key
/// (by where it sits: Shift makes it { on the logical side). With no previous project the key is left to whoever
/// has the keyboard.
bool scopeShortcut(KeyEvent e, MainState s) {
  final k = e.physicalKey;
  if (e is KeyUpEvent) return _taken.remove(k);
  if (e is KeyRepeatEvent) return _taken.contains(k);
  _taken.remove(k);
  if (k != PhysicalKeyboardKey.bracketLeft || s.previousProject == null) return false;
  if (!rappChord(shifted: true)) return false;
  _taken.add(k);
  s.backToPreviousProject();
  return true;
}
