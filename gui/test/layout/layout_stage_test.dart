import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/layout_stage.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/backdrop.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../ui/helpers.dart';

void main() {
  late Directory tmp;
  late FakeTransport t;
  late HubClient hub;
  late DataDir data;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('layout_stage_test');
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
  void testStage(String name, Future<void> Function(WidgetTester tester) body) => testWidgets(name, (tester) async {
        await body(tester);
        await tester.pump(const Duration(seconds: 2));
      });

  Finder inCell(int n, Finder f) => find.descendant(of: find.byKey(Key('cell-$n')), matching: f);

  /// A hub-only state (no embedding) with 111/a..111/d open, in a 田字 layout: cell k holds the k-th, focus on 1.
  Future<MainState> quad(WidgetTester tester, {List<String> apps = const ['a', 'b', 'c', 'd']}) async {
    final s = MainState(hub: hub, data: data, prefs: UiPrefs());
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      for (var i = 0; i < apps.length; i++) {
        t.emit({'event': 'opened', 'sid': i + 1, 'id': '111', 'app': apps[i], 'path': 'lan'});
      }
      await flush();
    });
    s.select('111/${apps.first}');
    s.newLayout(LayoutPreset.quad);
    for (var i = 1; i < apps.length; i++) {
      s.placeInCell(i + 1, '111/${apps[i]}');
    }
    s.focusCellN(1);
    return s;
  }

  Future<void> show(WidgetTester tester, MainState s, {Size size = const Size(800, 600)}) async {
    await tester.pumpWidget(wrap(SizedBox(
      width: size.width,
      height: size.height,
      child: Backdrop(theme: RappTheme.matrix, child: LayoutStage(s)),
    )));
    await tester.pump();
  }

  testStage('quad paints four cells with numbers 1..4', (tester) async {
    final s = await quad(tester);
    await show(tester, s);
    for (var n = 1; n <= 4; n++) {
      expect(find.byKey(Key('cell-$n')), findsOneWidget);
      expect(inCell(n, find.text('$n')), findsOneWidget);
    }
    // Each cell is titled after its session.
    expect(find.descendant(of: inCell(2, find.byKey(const Key('cell-title'))), matching: find.text(s.entryFor('111/b')!.title)),
        findsOneWidget);
    // The cells sit in a 2×2 grid.
    final one = tester.getRect(find.byKey(const Key('cell-1')));
    final four = tester.getRect(find.byKey(const Key('cell-4')));
    expect(four.left, greaterThan(one.right));
    expect(four.top, greaterThan(one.bottom));
  });

  testStage('focus cell has the accent border, others are dimmed', (tester) async {
    final s = await quad(tester);
    await show(tester, s);
    final accent = RappTokens.of(tester.element(find.byKey(const Key('cell-1')))).accent;
    BoxDecoration frame(int n) => tester.widget<DecoratedBox>(find.byKey(Key('cell-$n'))).decoration as BoxDecoration;
    expect(frame(1).border, Border.all(color: accent, width: 2));
    expect(frame(2).border, isNull);
    final number = tester.widget<Text>(inCell(1, find.text('1')));
    expect(number.style?.color, accent);
    expect(number.style?.fontWeight, FontWeight.w700);
    expect(find.byKey(const Key('cell-dim-1')), findsNothing);
    for (final n in [2, 3, 4]) {
      final dim = tester.widget<ColoredBox>(find.descendant(of: find.byKey(Key('cell-dim-$n')), matching: find.byType(ColoredBox)));
      expect(dim.color, Colors.black.withValues(alpha: .25));
    }
  });

  testStage('needs-you lamp shows on a dimmed cell', (tester) async {
    final s = await quad(tester, apps: const ['a', 'term:pty:b']);
    await tester.runAsync(() async {
      t.emit({
        'event': 'terms',
        'id': '111',
        'terms': [
          {
            'id': 'term:pty:b',
            'name': 'zsh',
            'title': '~/git/rapp',
            'command': 'claude',
            'activity': 1,
            'dead': false,
            'ps': {'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'seq': 2},
          },
        ],
        'hosts': [],
      });
      await flush();
    });
    await show(tester, s);
    expect(find.byKey(const Key('cell-dim-2')), findsOneWidget);
    final lamp = tester.widget<StatusLamp>(inCell(2, find.byType(StatusLamp)));
    expect(lamp.kind, Lamp.waiting);
    // The lamp stands in the title strip, over no dimming.
    expect(find.descendant(of: find.byKey(const Key('cell-dim-2')), matching: find.byType(StatusLamp)), findsNothing);
  });

  testStage('tap on a dimmed cell focuses it', (tester) async {
    final s = await quad(tester);
    await show(tester, s);
    await tester.tap(find.byKey(const Key('cell-3')));
    await tester.pump();
    expect(s.focusCell, 3);
    expect(s.currentKey, '111/c');
    expect(find.byKey(const Key('cell-dim-3')), findsNothing);
    expect(find.byKey(const Key('cell-dim-1')), findsOneWidget);
  });

  testStage('small scale shows the 缩小了 badge', (tester) async {
    final port = FakeSessionPort();
    final s = MainState(hub: hub, data: data, prefs: UiPrefs(), port: port);
    addTearDown(s.dispose);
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
    port.emit(const ReadyEvent(1, 'Safari'));
    // A big window: 2000×1500 of content into a cell about 400×280.
    port.emit(WindowsEvent(1, [
      RemoteWindow(
        id: 5, parent: 0, kind: WindowKind.normal, title: 'w5', rect: const Rect.fromLTWH(0, 0, 2000, 1528), titleBar: 28,
        resizable: true, focused: true, texture: 42, visible: const Rect.fromLTWH(0, 0, 1, 1),
      ),
    ]));
    s.newLayout(LayoutPreset.quad);
    s.placeInCell(2, '111/Safari');
    s.focusCellN(1);
    await show(tester, s);
    // The focus cell is empty; cell 2 shows the picture shrunk.
    expect(inCell(1, find.text('缩小了 · 点一下看清')), findsNothing);
    expect(inCell(2, find.text('缩小了 · 点一下看清')), findsOneWidget);
    await tester.tap(inCell(2, find.text('缩小了 · 点一下看清')));
    await tester.pump();
    expect(s.focusCell, 2);
    expect(s.layoutZoom, isTrue);
    expect(port.calls.where((c) => c.$1 == 'mouse'), isEmpty);
    await tester.pump(const Duration(seconds: 1));
  });

  testStage('empty cell shows 放一个会话', (tester) async {
    final s = await quad(tester, apps: const ['a', 'b']);
    await show(tester, s);
    expect(inCell(3, find.text('放一个会话')), findsOneWidget);
    expect(inCell(3, find.text('＋')), findsOneWidget);
    expect(inCell(2, find.text('放一个会话')), findsNothing);
    // The picker lists the open sessions; picking one puts it in the cell.
    await tester.tap(inCell(3, find.text('放一个会话')));
    await tester.pumpAndSettle();
    expect(find.text('放进第 3 格'), findsOneWidget);
    await tester.tap(find.byKey(const Key('pick-111/b')));
    await tester.pumpAndSettle();
    expect(cellOf(s.loadedLayout!, 3)?.ref?.key, '111/b');
    expect(cellOf(s.loadedLayout!, 2)?.ref, isNull);
    expect(inCell(2, find.text('放一个会话')), findsOneWidget);
  });

  testStage('narrow stage paints only the focus cell', (tester) async {
    final s = await quad(tester);
    s.focusCellN(2);
    await show(tester, s, size: const Size(500, 600));
    expect(find.byKey(const Key('cell-2')), findsOneWidget);
    for (final n in [1, 3, 4]) {
      expect(find.byKey(Key('cell-$n')), findsNothing);
    }
    expect(inCell(2, find.text('2')), findsOneWidget);
    expect(tester.getSize(find.byKey(const Key('cell-2'))), const Size(500, 600));
    expect(find.byKey(const Key('cell-dim-2')), findsNothing);
  });

  testStage('zoom paints only the focus cell', (tester) async {
    final s = await quad(tester);
    s.focusCellN(4);
    s.toggleLayoutZoom();
    await show(tester, s);
    expect(find.byKey(const Key('cell-4')), findsOneWidget);
    for (final n in [1, 2, 3]) {
      expect(find.byKey(Key('cell-$n')), findsNothing);
    }
    expect(tester.getSize(find.byKey(const Key('cell-4'))), const Size(800, 600));
    s.toggleLayoutZoom();
    await tester.pump();
    expect(find.byKey(const Key('cell-1')), findsOneWidget);
  });

  testStage('an ended terminal shows 已结束 · 重开, and ⋯ 清空 empties the cell', (tester) async {
    final s = await quad(tester, apps: const ['a', 'term:pty:b']);
    await tester.runAsync(() async {
      t.emit({'event': 'closed', 'sid': 2});
      // The device's list has it no more.
      t.emit({'event': 'terms', 'id': '111', 'terms': [], 'hosts': []});
      await flush();
    });
    await show(tester, s);
    expect(inCell(2, find.text('已结束 · ')), findsOneWidget);
    expect(inCell(2, find.text('重开')), findsOneWidget);
    // Not wired yet (Task 9): the button is there, disabled.
    await tester.tap(inCell(2, find.text('重开')));
    await tester.pump();
    expect(cellOf(s.loadedLayout!, 2)?.ref?.key, '111/term:pty:b');
    await tester.tap(inCell(2, find.byKey(const Key('cell-more'))));
    await tester.pumpAndSettle();
    await tester.tap(find.text('清空'));
    await tester.pumpAndSettle();
    expect(cellOf(s.loadedLayout!, 2)?.ref, isNull);
    expect(inCell(2, find.text('放一个会话')), findsOneWidget);
  });

  testStage('a tiny stage lays out without asserting', (tester) async {
    final s = await quad(tester);
    await show(tester, s, size: const Size(2, 2));
    expect(tester.takeException(), isNull);
  });
}
