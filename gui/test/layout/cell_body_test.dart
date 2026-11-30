import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/picture.dart';
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/cell_body.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/term/term_model.dart';
import 'package:rapp/term/term_painter.dart';
import 'package:rapp/term/term_stage.dart';
import 'package:rapp/ui/backdrop.dart';
import 'package:rapp/ui/disconnected_stage.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../term/term_stage_test.dart' show pane, scr;
import '../ui/helpers.dart';

void main() {
  late Directory tmp;
  late FakeTransport t;
  late MainState s;
  late FakeSessionPort port;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('cell_body_test');
    t = FakeTransport();
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await flush();
    port = FakeSessionPort();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
  });
  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  RemoteWindow rw(int id) => RemoteWindow(
        id: id,
        parent: 0,
        kind: WindowKind.normal,
        title: 'w$id',
        rect: const Rect.fromLTWH(0, 0, 400, 328),
        titleBar: 28,
        resizable: true,
        focused: true,
        texture: 42,
        visible: const Rect.fromLTWH(0, 0, 1, 1),
      );

  Future<void> openPicture(WidgetTester tester, Widget Function() body) async {
    await tester.runAsync(() async {
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'port': 5001, 'token': 'tk', 'req': m['req']});
        }
      };
      s.openOrSwitch('111', 'Safari', 'Safari');
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    await tester.pump();
    port.emit(const ReadyEvent(1, 'Safari'));
    port.emit(WindowsEvent(1, [rw(5)]));
    await tester.pump();
    await tester.pumpWidget(wrap(SizedBox(width: 800, height: 600, child: Backdrop(theme: RappTheme.matrix, child: body()))));
    await tester.pump();
  }

  List<String> mice() => [for (final c in port.calls) if (c.$1 == 'mouse') c.$1];

  testWidgets('asleep picture swallows the first press and calls onWake', (tester) async {
    var woke = 0;
    await openPicture(tester, () => CellBody(s, s.currentKey!, focused: false, onWake: () => woke++));
    port.calls.clear();
    final at = tester.getCenter(find.byKey(const Key('stage')));
    final p = TestPointer(1, PointerDeviceKind.mouse);
    await tester.sendEventToBinding(p.down(at));
    await tester.sendEventToBinding(p.move(at + const Offset(5, 5)));
    await tester.sendEventToBinding(p.up());
    await tester.pump();
    expect(woke, 1);
    expect(mice(), isEmpty);
    await tester.pump(const Duration(seconds: 1));
    expect(port.calls.where((c) => c.$1 == 'picture_focus'), isEmpty);
  });

  testWidgets('awake picture still sends the press', (tester) async {
    await openPicture(tester, () => CellBody(s, s.currentKey!));
    port.calls.clear();
    final at = tester.getCenter(find.byKey(const Key('stage')));
    final p = TestPointer(1, PointerDeviceKind.mouse);
    await tester.sendEventToBinding(p.down(at));
    await tester.sendEventToBinding(p.up());
    await tester.pump();
    expect(mice().length, 2);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('asleep picture still forwards wheel', (tester) async {
    await openPicture(tester, () => CellBody(s, s.currentKey!, focused: false, onWake: () {}));
    port.calls.clear();
    final at = tester.getCenter(find.byKey(const Key('stage')));
    await tester.sendEventToBinding(PointerScrollEvent(position: at, scrollDelta: const Offset(0, 40)));
    await tester.pump();
    expect(port.calls.where((c) => c.$1 == 'scroll'), isNotEmpty);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('asleep Disconnected cell: a tap wakes, 重连 does not run', (tester) async {
    var woke = 0;
    await openPicture(tester, () => CellBody(s, s.currentKey!, focused: false, onWake: () => woke++));
    port.emit(const DisconnectedEvent(1, 'user'));
    await tester.pump();
    await tester.pump();
    expect(find.byType(DisconnectedStage), findsOneWidget);
    t.sent.clear();
    await tester.tap(find.byKey(const Key('reconnect-button')), warnIfMissed: false);
    await tester.pump();
    expect(woke, 1);
    expect(t.sent.where((m) => m['cmd'] == 'open' || m['cmd'] == 'close'), isEmpty);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('asleep frozen picture: a tap wakes', (tester) async {
    var woke = 0;
    await openPicture(tester, () => CellBody(s, s.currentKey!, focused: false, onWake: () => woke++));
    port.emit(const DisconnectedEvent(1, 'connection closed'));
    await tester.pump();
    expect(find.byType(Picture), findsOneWidget);
    port.calls.clear();
    await tester.tap(find.byKey(const Key('stage')));
    await tester.pump();
    expect(woke, 1);
    expect(mice(), isEmpty);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('asleep picture does not take keyboard focus', (tester) async {
    await openPicture(tester, () => CellBody(s, s.currentKey!, focused: false, onWake: () {}));
    s.focusPicture(1);
    await tester.pump();
    await tester.pump();
    final nodes = tester.widgetList<Focus>(find.descendant(of: find.byType(Picture), matching: find.byType(Focus)));
    expect(nodes.where((f) => f.focusNode?.hasFocus ?? false), isEmpty);
    expect(nodes.where((f) => f.canRequestFocus && f.focusNode != null && f.focusNode!.canRequestFocus), isEmpty);
    await tester.pump(const Duration(seconds: 1));
  });

  group('term stage', () {
    late RemoteSession session;
    late FakeTermSessionPort tport;
    late TermModel model;

    setUp(() {
      session = RemoteSession(1, 'term')..apply(WindowsEvent(1, [pane(3)]));
      model = TermModel()..expect('%3');
      tport = FakeTermSessionPort()..seed(1, model: model);
    });

    TermPainter painter(WidgetTester t) =>
        t.widget<CustomPaint>(find.byKey(const Key('term-grid'))).painter! as TermPainter;

    testWidgets('asleep term stage does not start a selection', (tester) async {
      var woke = 0;
      model.apply(scr(['abcdef']));
      await tester.pumpWidget(wrap(SizedBox(
        width: 800,
        height: 480,
        child: TermStage(state: s, session: session, port: tport, asleep: true, onWake: () => woke++),
      )));
      final m = painter(tester).metrics;
      final o = tester.getTopLeft(find.byKey(const Key('term-grid')));
      final p = TestPointer(2, PointerDeviceKind.mouse);
      await tester.sendEventToBinding(p.down(o + Offset(1.5 * m.cellW, .5 * m.cellH)));
      await tester.sendEventToBinding(p.move(o + Offset(4.5 * m.cellW, .5 * m.cellH)));
      await tester.sendEventToBinding(p.up());
      await tester.pump();
      expect(woke, 1);
      expect(painter(tester).selection, isNull);
    });
  });

  testWidgets('CellBody shows the detached placeholder for a detached session', (tester) async {
    await openPicture(tester, () => CellBody(s, s.currentKey!));
    port.emit(const DetachedEvent(1, true));
    await tester.pump();
    expect(find.byType(Texture), findsNothing);
    expect(find.text('Safari 在单独的窗口里 · mini · 局域网'), findsOneWidget);
  });
}
