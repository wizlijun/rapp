import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/keyboard_attached.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/scope_keys.dart';

import '../fakes.dart';

const _mac = [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.metaLeft];
const _pc = [LogicalKeyboardKey.altLeft, LogicalKeyboardKey.shiftLeft];
const _left = (PhysicalKeyboardKey.arrowLeft, LogicalKeyboardKey.arrowLeft);
const _right = (PhysicalKeyboardKey.arrowRight, LogicalKeyboardKey.arrowRight);

void main() {
  late Directory tmp;
  late FakeTransport t;
  late HubClient hub;

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('scope_keys_test');
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await Future<void>.delayed(Duration.zero);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  void testKeys(String name, Future<void> Function(WidgetTester tester) body) => testWidgets(name, (tester) async {
        try {
          await body(tester);
        } finally {
          debugDefaultTargetPlatformOverride = null;
        }
      });

  /// Projects A and B (menu order: 自由区, A, B, 全部), in B. Without [projects], none.
  (MainState, String?, String?) state({bool projects = true}) {
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    addTearDown(s.dispose);
    if (!projects) return (s, null, null);
    final a = s.createProject('A')!;
    final b = s.createProject('B')!;
    s.switchProject(b.id);
    return (s, a.id, b.id);
  }

  /// [mods] held, a press of [key] given to [scopeShortcut]; what it said for the press, a repeat and the release.
  Future<(bool, bool, bool)> chord(WidgetTester tester, MainState s, List<LogicalKeyboardKey> mods,
      [(PhysicalKeyboardKey, LogicalKeyboardKey) key = _left]) async {
    for (final m in mods) {
      await tester.sendKeyDownEvent(m);
    }
    final down = scopeShortcut(KeyDownEvent(physicalKey: key.$1, logicalKey: key.$2, timeStamp: Duration.zero), s);
    final repeat = scopeShortcut(KeyRepeatEvent(physicalKey: key.$1, logicalKey: key.$2, timeStamp: Duration.zero), s);
    final up = scopeShortcut(KeyUpEvent(physicalKey: key.$1, logicalKey: key.$2, timeStamp: Duration.zero), s);
    for (final m in mods.reversed) {
      await tester.sendKeyUpEvent(m);
    }
    return (down, repeat, up);
  }

  testKeys('ctrl-cmd-left and right step through the menu order on mac, wrapping', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    final (s, a, b) = state();
    // ⌘← alone is the line start, and the PC chord is not it on a Mac.
    expect(await chord(tester, s, [LogicalKeyboardKey.metaLeft]), (false, false, false));
    expect(await chord(tester, s, _pc), (false, false, false));
    // With Shift too it is not it either.
    expect(await chord(tester, s, [..._mac, LogicalKeyboardKey.shiftLeft]), (false, false, false));
    expect(s.currentProject, b);
    // A held chord steps once: its repeat and its release are taken too.
    expect(await chord(tester, s, _mac), (true, true, true));
    expect(s.currentProject, a);
    expect(await chord(tester, s, _mac), (true, true, true));
    expect((s.freeZone, s.currentProject), (true, null));
    // Past 自由区 it wraps to 全部.
    expect(await chord(tester, s, _mac), (true, true, true));
    expect(s.scope, const Scope.all());
    // And → from 全部 wraps to 自由区, then A.
    expect(await chord(tester, s, _mac, _right), (true, true, true));
    expect(s.freeZone, isTrue);
    expect(await chord(tester, s, _mac, _right), (true, true, true));
    expect(s.currentProject, a);
    expect((scopeKeyLabel(-1), scopeKeyLabel(1)), ('⌃⌘←', '⌃⌘→'));
  });

  testKeys('ctrl-cmd arrows on an iPad too; the keys show only with a keyboard', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
    final (s, a, _) = state();
    expect(await chord(tester, s, _pc), (false, false, false));
    expect(await chord(tester, s, _mac), (true, true, true));
    expect(s.currentProject, a);
    expect(scopeKeyLabel(1), isNull);
    keyboardAttached.value = true;
    addTearDown(() => keyboardAttached.value = false);
    expect(scopeKeyLabel(1), '⌃⌘→');
  });

  testKeys('alt-shift arrows on linux and windows; AltGr and Ctrl do not count', (tester) async {
    for (final p in [TargetPlatform.linux, TargetPlatform.windows]) {
      debugDefaultTargetPlatformOverride = p;
      final (s, a, b) = state();
      expect((scopeKeyLabel(-1), scopeKeyLabel(1)), ('Alt+Shift+←', 'Alt+Shift+→'));
      // Not ⌃⌘ off Apple systems; Win/Super+← is the system's window snapping.
      expect(await chord(tester, s, _mac), (false, false, false));
      expect(await chord(tester, s, [LogicalKeyboardKey.metaLeft]), (false, false, false));
      // With Ctrl too (Windows' AltGr is Ctrl and the right Alt) it is not it.
      expect(await chord(tester, s, [LogicalKeyboardKey.controlLeft, ..._pc]), (false, false, false));
      expect(s.currentProject, b);
      expect(await chord(tester, s, _pc, _right), (true, true, true));
      expect(s.scope, const Scope.all());
      expect(await chord(tester, s, _pc), (true, true, true));
      expect(s.currentProject, b);
      expect(await chord(tester, s, _pc), (true, true, true));
      expect(s.currentProject, a);
    }
  });

  testKeys('android steps with alt-shift; the keys show only with a keyboard, as on an iPad (android-parity)', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    final (s, a, _) = state();
    expect(scopeKeyLabel(-1), isNull);
    expect(await chord(tester, s, _pc), (true, true, true));
    expect(s.currentProject, a);
    keyboardAttached.value = true;
    addTearDown(() => keyboardAttached.value = false);
    expect((scopeKeyLabel(-1), scopeKeyLabel(1)), ('Alt+Shift+←', 'Alt+Shift+→'));
  });

  testKeys('with no project the keys are left to whoever has the keyboard', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    final (s, _, _) = state(projects: false);
    expect(await chord(tester, s, _mac), (false, false, false));
    expect(await chord(tester, s, _mac, _right), (false, false, false));
    expect(s.scope, const Scope.all());
  });
}
