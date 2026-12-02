import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/scope_keys.dart';

import '../fakes.dart';

const _mac = [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.metaLeft, LogicalKeyboardKey.shiftLeft];
const _pc = [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.altLeft, LogicalKeyboardKey.shiftLeft];
const _bracket = PhysicalKeyboardKey.bracketLeft;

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

  /// Projects A and B, gone from A to B: A is the one to go back to. Without [back], nothing to go back to.
  (MainState, String, String) state({bool back = true}) {
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    addTearDown(s.dispose);
    final a = s.createProject('A')!;
    final b = s.createProject('B')!;
    if (back) s.switchProject(a.id);
    s.switchProject(b.id);
    return (s, a.id, b.id);
  }

  /// [mods] held, a press of [key] given to [scopeShortcut]; what it said for the press, a repeat and the release.
  Future<(bool, bool, bool)> chord(WidgetTester tester, MainState s, List<LogicalKeyboardKey> mods,
      {PhysicalKeyboardKey key = _bracket, LogicalKeyboardKey logical = LogicalKeyboardKey.braceLeft}) async {
    for (final m in mods) {
      await tester.sendKeyDownEvent(m);
    }
    final down = scopeShortcut(KeyDownEvent(physicalKey: key, logicalKey: logical, timeStamp: Duration.zero), s);
    final repeat = scopeShortcut(KeyRepeatEvent(physicalKey: key, logicalKey: logical, timeStamp: Duration.zero), s);
    final up = scopeShortcut(KeyUpEvent(physicalKey: key, logicalKey: logical, timeStamp: Duration.zero), s);
    for (final m in mods.reversed) {
      await tester.sendKeyUpEvent(m);
    }
    return (down, repeat, up);
  }

  testKeys('ctrl-cmd-shift-[ goes back to the previous project on mac', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    final (s, a, b) = state();
    // Without Shift it is the previous session's (step(-1)), not this.
    expect(await chord(tester, s, _mac.sublist(0, 2), logical: LogicalKeyboardKey.bracketLeft), (false, false, false));
    expect(s.currentProject, b);
    // Not the PC chord on a Mac.
    expect(await chord(tester, s, _pc), (false, false, false));
    expect(s.currentProject, b);
    // A held chord goes back once: its repeat and its release are taken too.
    expect(await chord(tester, s, _mac), (true, true, true));
    expect(s.currentProject, a);
    // Another key with the chord is not it.
    expect(await chord(tester, s, _mac, key: PhysicalKeyboardKey.bracketRight, logical: LogicalKeyboardKey.braceRight),
        (false, false, false));
    expect(s.currentProject, a);
    expect(scopeShortcutLabel, '⌃⌘⇧[');
  });

  testKeys('ctrl-alt-shift-[ goes back on linux; AltGr does not count', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    final (s, a, b) = state();
    expect(scopeShortcutLabel, 'Ctrl+Alt+Shift+[');
    // Not ⌃⌘⇧ off a Mac.
    expect(await chord(tester, s, _mac), (false, false, false));
    expect(s.currentProject, b);
    // AltGr: the left Ctrl and the right Alt.
    expect(
        await chord(tester, s,
            [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.altRight, LogicalKeyboardKey.shiftLeft]),
        (false, false, false));
    // AltGraph on the right Alt, the left Alt held too.
    HardwareKeyboard.instance.handleKeyEvent(const KeyDownEvent(
        physicalKey: PhysicalKeyboardKey.altRight, logicalKey: LogicalKeyboardKey.altGraph, timeStamp: Duration.zero));
    final g = await chord(tester, s, _pc);
    HardwareKeyboard.instance.handleKeyEvent(const KeyUpEvent(
        physicalKey: PhysicalKeyboardKey.altRight, logicalKey: LogicalKeyboardKey.altGraph, timeStamp: Duration.zero));
    expect(g, (false, false, false));
    expect(s.currentProject, b);
    expect(await chord(tester, s, _pc), (true, true, true));
    expect(s.currentProject, a);
  });

  testKeys('with no previous project the key is left to whoever has the keyboard', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    final (s, _, b) = state(back: false);
    expect(s.previousProject, isNull);
    expect(await chord(tester, s, _mac), (false, false, false));
    expect(s.currentProject, b);
  });
}
