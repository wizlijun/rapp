import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_keys.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/fullscreen.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import '../ui/helpers.dart';

/// A port whose picture takes every key it is given, as the worker port does on Windows / Linux.
class _KeyboardPort extends FakeSessionPort {
  final keys = <KeyEvent>[];
  @override
  bool handleKeyEvent(Object sid, KeyEvent event) {
    keys.add(event);
    return true;
  }
}

class _NoFullscreen implements FullscreenControl {
  @override
  Stream<bool> get changes => const Stream.empty();
  @override
  Future<bool> isFullScreen() async => false;
  @override
  Future<void> setFullScreen(bool on) async {}
}

const _mac = [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.metaLeft];
const _pc = [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.altLeft, LogicalKeyboardKey.shiftLeft];

void main() {
  late Directory tmp;
  late FakeTransport t;
  late HubClient hub;
  late DataDir data;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('layout_keys_test');
    data = DataDir(tmp.path);
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await flush();
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  /// A widget test that lets the layout's saves (a second's wait) run before it ends.
  void testKeys(String name, Future<void> Function(WidgetTester tester) body) => testWidgets(name, (tester) async {
        try {
          await body(tester);
        } finally {
          debugDefaultTargetPlatformOverride = null;
        }
        await tester.pump(const Duration(seconds: 2));
      });

  /// A hub-only state with 111/a..111/d open; with [layout], a 田字 layout of a, b, c (cell 4 empty), focus on 1.
  Future<MainState> state(WidgetTester tester, {bool layout = true}) async {
    final s = MainState(hub: hub, data: data, prefs: UiPrefs());
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      var sid = 0;
      for (final a in ['a', 'b', 'c', 'd']) {
        t.emit({'event': 'opened', 'sid': ++sid, 'id': '111', 'app': a, 'path': 'lan'});
      }
      await flush();
    });
    s.select('111/a');
    if (!layout) return s;
    s.newLayout(LayoutPreset.quad);
    s.placeInCell(2, '111/b');
    s.placeInCell(3, '111/c');
    s.focusCellN(1);
    return s;
  }

  /// [mods] held, a press of [key] given to [layoutShortcut]; what it said for the press and for the release.
  Future<(bool, bool)> chord(WidgetTester tester, MainState s, List<LogicalKeyboardKey> mods, PhysicalKeyboardKey key,
      LogicalKeyboardKey logical) async {
    for (final m in mods) {
      await tester.sendKeyDownEvent(m);
    }
    final down = layoutShortcut(KeyDownEvent(physicalKey: key, logicalKey: logical, timeStamp: Duration.zero), s);
    final up = layoutShortcut(KeyUpEvent(physicalKey: key, logicalKey: logical, timeStamp: Duration.zero), s);
    for (final m in mods.reversed) {
      await tester.sendKeyUpEvent(m);
    }
    return (down, up);
  }

  testKeys('ctrl-cmd-2 focuses cell 2 on mac', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    final s = await state(tester);
    final r = await chord(tester, s, _mac, PhysicalKeyboardKey.digit2, LogicalKeyboardKey.digit2);
    expect(r, (true, true));
    expect(s.focusCell, 2);
    expect(s.currentKey, '111/b');
    // Not the PC chord on a Mac.
    final pc = await chord(tester, s, _pc, PhysicalKeyboardKey.digit1, LogicalKeyboardKey.digit1);
    expect(pc, (false, false));
    expect(s.focusCell, 2);
  });

  testKeys('ctrl-alt-shift-3 focuses cell 3 on linux', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    final s = await state(tester);
    // The physical key: Shift+3 is '#' on the logical side.
    final r = await chord(tester, s, _pc, PhysicalKeyboardKey.digit3, LogicalKeyboardKey.numberSign);
    expect(r, (true, true));
    expect(s.focusCell, 3);
    expect(s.currentKey, '111/c');
    // Not ⌃⌘ off a Mac.
    final mac = await chord(tester, s, _mac, PhysicalKeyboardKey.digit1, LogicalKeyboardKey.digit1);
    expect(mac, (false, false));
    expect(s.focusCell, 3);
  });

  testKeys('altgr+3 is not a layout key on windows', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.windows;
    final s = await state(tester);
    // Windows reports AltGr as the left Ctrl and the right Alt.
    final r = await chord(tester, s,
        [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.altRight, LogicalKeyboardKey.shiftLeft],
        PhysicalKeyboardKey.digit3, LogicalKeyboardKey.numberSign);
    expect(r, (false, false));
    expect(s.focusCell, 1);
    // Linux and some Windows layouts say AltGraph on the right Alt key, the left Alt held too.
    HardwareKeyboard.instance.handleKeyEvent(const KeyDownEvent(
        physicalKey: PhysicalKeyboardKey.altRight, logicalKey: LogicalKeyboardKey.altGraph, timeStamp: Duration.zero));
    final g = await chord(tester, s, _pc, PhysicalKeyboardKey.digit3, LogicalKeyboardKey.numberSign);
    HardwareKeyboard.instance.handleKeyEvent(const KeyUpEvent(
        physicalKey: PhysicalKeyboardKey.altRight, logicalKey: LogicalKeyboardKey.altGraph, timeStamp: Duration.zero));
    expect(g, (false, false));
    expect(s.focusCell, 1);
  });

  testKeys('ctrl-cmd-enter toggles zoom', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    final s = await state(tester);
    expect(s.layoutZoom, isFalse);
    expect(await chord(tester, s, _mac, PhysicalKeyboardKey.enter, LogicalKeyboardKey.enter), (true, true));
    expect(s.layoutZoom, isTrue);
    // A held chord toggles once: its repeats are taken and do nothing.
    for (final m in _mac) {
      await tester.sendKeyDownEvent(m);
    }
    const enter = (PhysicalKeyboardKey.enter, LogicalKeyboardKey.enter);
    expect(layoutShortcut(KeyDownEvent(physicalKey: enter.$1, logicalKey: enter.$2, timeStamp: Duration.zero), s), isTrue);
    expect(layoutShortcut(KeyRepeatEvent(physicalKey: enter.$1, logicalKey: enter.$2, timeStamp: Duration.zero), s),
        isTrue);
    expect(layoutShortcut(KeyUpEvent(physicalKey: enter.$1, logicalKey: enter.$2, timeStamp: Duration.zero), s), isTrue);
    for (final m in _mac.reversed) {
      await tester.sendKeyUpEvent(m);
    }
    expect(s.layoutZoom, isFalse);
  });

  testKeys('ctrl-alt-shift-enter toggles zoom on linux', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    final s = await state(tester);
    expect(s.layoutZoom, isFalse);
    expect(await chord(tester, s, _pc, PhysicalKeyboardKey.enter, LogicalKeyboardKey.enter), (true, true));
    expect(s.layoutZoom, isTrue);
    // Mac chord does nothing on Linux.
    expect(await chord(tester, s, _mac, PhysicalKeyboardKey.enter, LogicalKeyboardKey.enter), (false, false));
    expect(s.layoutZoom, isTrue);
    // Held chord toggles once on Linux too; repeats are consumed.
    for (final m in _pc) {
      await tester.sendKeyDownEvent(m);
    }
    const enter = (PhysicalKeyboardKey.enter, LogicalKeyboardKey.enter);
    expect(layoutShortcut(KeyDownEvent(physicalKey: enter.$1, logicalKey: enter.$2, timeStamp: Duration.zero), s), isTrue);
    expect(layoutShortcut(KeyRepeatEvent(physicalKey: enter.$1, logicalKey: enter.$2, timeStamp: Duration.zero), s), isTrue);
    expect(layoutShortcut(KeyUpEvent(physicalKey: enter.$1, logicalKey: enter.$2, timeStamp: Duration.zero), s), isTrue);
    for (final m in _pc.reversed) {
      await tester.sendKeyUpEvent(m);
    }
    expect(s.layoutZoom, isFalse);
  });

  testKeys('keys do nothing without a layout', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    final s = await state(tester, layout: false);
    expect(await chord(tester, s, _mac, PhysicalKeyboardKey.digit2, LogicalKeyboardKey.digit2), (false, false));
    expect(await chord(tester, s, _mac, PhysicalKeyboardKey.enter, LogicalKeyboardKey.enter), (false, false));
    expect(s.currentKey, '111/a');
    expect(s.loadedLayout, isNull);
  });

  testKeys('ctrl-cmd-arrow is left alone', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    final s = await state(tester);
    for (final (p, l) in [
      (PhysicalKeyboardKey.arrowLeft, LogicalKeyboardKey.arrowLeft),
      (PhysicalKeyboardKey.arrowRight, LogicalKeyboardKey.arrowRight),
      (PhysicalKeyboardKey.arrowUp, LogicalKeyboardKey.arrowUp),
      (PhysicalKeyboardKey.arrowDown, LogicalKeyboardKey.arrowDown),
      (PhysicalKeyboardKey.digit5, LogicalKeyboardKey.digit5),
    ]) {
      expect(await chord(tester, s, _mac, p, l), (false, false));
    }
    expect(s.focusCell, 1);
    expect(s.layoutZoom, isFalse);
  });

  testKeys('step during a peek ends it and moves from the focus cell', (tester) async {
    final s = await state(tester);
    s.focusCellN(2);
    s.select('111/d');
    expect(s.peekKey, '111/d');
    s.step(1);
    expect(s.peekKey, isNull);
    expect(s.focusCell, 3);
    expect(s.currentKey, '111/c');
    s.select('111/d');
    s.step(-1);
    expect(s.peekKey, isNull);
    expect(s.focusCell, 2);
    expect(s.currentKey, '111/b');
  });

  group('while a picture has the keys', () {
    /// An embedding state whose port takes every key: a, b, c open as pictures, a and b in a left/right layout,
    /// focus on 1, and c peeked at on the stage of a MainWindow.
    Future<(MainState, _KeyboardPort)> peeking(WidgetTester tester) async {
      tester.view.physicalSize = const Size(1194, 834);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final port = _KeyboardPort();
      final s = MainState(hub: hub, data: data, prefs: UiPrefs(), port: port);
      addTearDown(s.dispose);
      const apps = ['a', 'b', 'c'];
      var sid = 0;
      await tester.runAsync(() async {
        t.onSend = (m) {
          if (m['cmd'] == 'open') {
            t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'port': 5001,
              'token': 'tk', 'req': m['req']});
          }
        };
        for (final a in apps) {
          s.openOrSwitch('111', a, a);
          for (var i = 0; i < 4; i++) {
            await flush();
          }
        }
      });
      for (var i = 0; i < apps.length; i++) {
        port.emit(ReadyEvent(i + 1, apps[i]));
        port.emit(WindowsEvent(i + 1, [
          RemoteWindow(
            id: 5 + i, parent: 0, kind: WindowKind.normal, title: 'w${5 + i}',
            rect: const Rect.fromLTWH(0, 0, 1000, 700), titleBar: 28, resizable: true, focused: true,
            texture: 42 + i, visible: const Rect.fromLTWH(0, 0, 1, 1),
          ),
        ]));
      }
      s.select('111/a');
      s.newLayout(LayoutPreset.leftRight);
      s.placeInCell(2, '111/b');
      s.focusCellN(1);
      s.select('111/c');
      await tester.pumpWidget(wrap(MainWindow(
        state: s,
        monitor: ServiceMonitor(readToken: () async => null),
        control: null,
        fullscreen: _NoFullscreen(),
      )));
      await tester.pump();
      await tester.pump();
      expect(s.peekKey, '111/c');
      expect(s.pictureFocused, 3);
      port.keys.clear();
      return (s, port);
    }

    Future<void> press(WidgetTester tester, List<LogicalKeyboardKey> mods, LogicalKeyboardKey key) async {
      for (final m in mods) {
        await tester.sendKeyDownEvent(m);
      }
      await tester.sendKeyEvent(key);
      for (final m in mods.reversed) {
        await tester.sendKeyUpEvent(m);
      }
      await tester.pump();
    }

    testKeys('ctrl-alt-shift-2 reaches the layout before the picture', (tester) async {
      final (s, port) = await peeking(tester);
      await press(tester, _pc, LogicalKeyboardKey.digit2);
      expect(s.peekKey, isNull);
      expect(s.focusCell, 2);
      expect(s.currentKey, '111/b');
      // Neither the press nor its release reached A; the modifiers did, as any held modifier does.
      expect(port.keys.where((e) => e.physicalKey == PhysicalKeyboardKey.digit2), isEmpty);
    });

    testKeys('other chords still go to the picture', (tester) async {
      final (s, port) = await peeking(tester);
      await press(tester, _pc, LogicalKeyboardKey.arrowLeft);
      expect(port.keys.where((e) => e.logicalKey == LogicalKeyboardKey.arrowLeft), hasLength(2));
      expect(s.peekKey, '111/c');
    });

    testKeys('esc while a picture has the keys during a peek does not end the peek', (tester) async {
      final (s, port) = await peeking(tester);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      expect(port.keys.map((e) => e.logicalKey), contains(LogicalKeyboardKey.escape));
      expect(s.peekKey, '111/c');
      // An Esc nobody took does end it: main_window_test 'a peek shows the peek bar above the stage; …'.
    });
  });
}
