import 'dart:io';

import 'package:flutter/material.dart' hide Split;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/layout_stage.dart';
import 'package:rapp/layout/layout_store.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/backdrop.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/project_tags.dart' show ScopeToast;
import 'package:rapp/ui/session_model.dart';
import 'package:rapp/ui/session_switcher.dart';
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
    tmp = Directory.systemTemp.createTempSync('cell_menu_test');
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
  void testMenu(String name, Future<void> Function(WidgetTester tester) body) => testWidgets(name, (tester) async {
        await body(tester);
        await tester.pump(const Duration(seconds: 2));
      });

  Finder inCell(int n, Finder f) => find.descendant(of: find.byKey(Key('cell-$n')), matching: f);

  /// A hub-only state with 111/a..111/d open, in layout [p]; cell k holds the k-th app, focus on 1.
  Future<MainState> layout(WidgetTester tester, LayoutPreset p, {List<String> apps = const ['a', 'b', 'c', 'd']}) async {
    final s = MainState(hub: hub, data: data, prefs: UiPrefs());
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      for (var i = 0; i < apps.length; i++) {
        t.emit({'event': 'opened', 'sid': i + 1, 'id': '111', 'app': apps[i], 'path': 'lan'});
      }
      await flush();
    });
    s.select('111/${apps.first}');
    s.newLayout(p);
    final cells = cellsOf(s.loadedLayout!.root).length;
    for (var i = 1; i < cells && i < apps.length; i++) {
      s.placeInCell(i + 1, '111/${apps[i]}');
    }
    s.focusCellN(1);
    return s;
  }

  /// The stage at [size]: the test window (800×600) unless [size] is bigger, when the window grows to it.
  Future<void> show(WidgetTester tester, MainState s, {Size size = const Size(800, 600)}) async {
    if (size.width > 800 || size.height > 600) {
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
    }
    await tester.pumpWidget(wrap(SizedBox(
      width: size.width,
      height: size.height,
      child: Backdrop(theme: RappTheme.matrix, child: LayoutStage(s)),
    )));
    await tester.pump();
  }

  Future<void> openMenu(WidgetTester tester, int n) async {
    await tester.tap(inCell(n, find.byKey(const Key('cell-more'))));
    await tester.pumpAndSettle();
  }

  bool enabled(WidgetTester tester, String key) => tester.widget<PopupMenuItem<String>>(find.byKey(Key(key))).enabled;

  testMenu('split from menu adds cell with lowest free number', (tester) async {
    final s = await layout(tester, LayoutPreset.quad);
    // 1 takes 2's room: the cells are 1, 3, 4 and 2 is free.
    s.mergeCell(1);
    expect([for (final c in cellsOf(s.loadedLayout!.root)) c.n], [1, 3, 4]);
    await show(tester, s);
    await openMenu(tester, 4);
    expect(find.text('左右切开'), findsOneWidget);
    await tester.tap(find.text('左右切开'));
    await tester.pumpAndSettle();
    final l = s.loadedLayout!;
    expect([for (final c in cellsOf(l.root)) c.n], [1, 2, 3, 4]);
    // 4 keeps its half (the left) and its session; the new cell 2 is empty, on the right, and has the focus.
    expect(cellOf(l, 4)?.ref?.key, '111/d');
    expect(cellOf(l, 2)?.ref, isNull);
    expect(s.focusCell, 2);
    expect(s.currentKey, isNull);
    final four = tester.getRect(find.byKey(const Key('cell-4')));
    final two = tester.getRect(find.byKey(const Key('cell-2')));
    expect(two.left, greaterThan(four.right - 1));
    expect(two.top, four.top);
    expect(inCell(2, find.text('放一个会话')), findsOneWidget);
  });

  testMenu('split greyed at 4 cells', (tester) async {
    final s = await layout(tester, LayoutPreset.quad);
    await show(tester, s);
    await openMenu(tester, 1);
    // Shown, never hidden; greyed.
    expect(find.text('左右切开'), findsOneWidget);
    expect(find.text('上下切开'), findsOneWidget);
    expect(enabled(tester, 'cell-split-row'), isFalse);
    expect(enabled(tester, 'cell-split-col'), isFalse);
    expect(enabled(tester, 'cell-merge'), isTrue);
    await tester.tap(find.text('上下切开'), warnIfMissed: false);
    await tester.pumpAndSettle();
    expect(cellsOf(s.loadedLayout!.root).length, 4);
    // A greyed item leaves the menu open; a tap outside closes it.
    await tester.tapAt(Offset.zero);
    await tester.pumpAndSettle();
    // One cell: no merge either, and both splits are open.
    final one = await layout(tester, LayoutPreset.one);
    await show(tester, one);
    await openMenu(tester, 1);
    expect(enabled(tester, 'cell-split-row'), isTrue);
    expect(enabled(tester, 'cell-split-col'), isTrue);
    expect(enabled(tester, 'cell-merge'), isFalse);
  });

  testMenu('merge keeps the lower number', (tester) async {
    final s = await layout(tester, LayoutPreset.leftOneRightTwo);
    await show(tester, s);
    // 1's sibling is a split (2 over 3): merging there is greyed.
    await openMenu(tester, 1);
    expect(find.text('合并到旁边'), findsOneWidget);
    expect(enabled(tester, 'cell-merge'), isFalse);
    await tester.tapAt(Offset.zero);
    await tester.pumpAndSettle();
    // From 3, with 2 beside it: 2 stays, with its session, and the focus goes there.
    s.focusCellN(3);
    await tester.pump();
    await openMenu(tester, 3);
    expect(enabled(tester, 'cell-merge'), isTrue);
    await tester.tap(find.text('合并到旁边'));
    await tester.pumpAndSettle();
    final l = s.loadedLayout!;
    expect([for (final c in cellsOf(l.root)) c.n], [1, 2]);
    expect(cellOf(l, 2)?.ref?.key, '111/b');
    expect(s.focusCell, 2);
    expect(s.currentKey, '111/b');
    expect(find.byKey(const Key('cell-3')), findsNothing);
    // Cell 2 takes the whole right half.
    expect(tester.getSize(find.byKey(const Key('cell-2'))).height, 600);
  });

  testMenu('删掉这一格: under 合并到旁边, the neighbour block takes the room, 撤销 puts it back', (tester) async {
    final s = await layout(tester, LayoutPreset.leftOneRightTwo);
    await show(tester, s);
    await openMenu(tester, 1);
    // Right under 合并到旁边, which is greyed here (1's neighbour is a split); this one is not.
    final merge = tester.getRect(find.byKey(const Key('cell-merge')));
    final remove = tester.getRect(find.byKey(const Key('cell-remove')));
    expect(remove.top, greaterThanOrEqualTo(merge.bottom - 1));
    expect(find.text('删掉这一格'), findsOneWidget);
    expect(enabled(tester, 'cell-merge'), isFalse);
    expect(enabled(tester, 'cell-remove'), isTrue);
    await tester.tap(find.text('删掉这一格'));
    await tester.pumpAndSettle();
    final l = s.loadedLayout!;
    expect([for (final c in cellsOf(l.root)) c.n], [2, 3]);
    expect(find.byKey(const Key('cell-1')), findsNothing);
    // 2 over 3, the whole width.
    expect(tester.getSize(find.byKey(const Key('cell-2'))).width, 800);
    expect(s.focusCell, 2);
    expect(s.currentKey, '111/b');
    expect(s.toast?.text, '已删掉第 1 格');
    // The toast's 撤销 brings cell 1 back with its session.
    await tester.pumpWidget(wrap(SizedBox(
      width: 800,
      height: 600,
      child: Backdrop(theme: RappTheme.matrix, child: Stack(children: [LayoutStage(s), Align(alignment: Alignment.bottomCenter, child: ScopeToast(state: s))])),
    )));
    await tester.pump();
    expect(find.text('已删掉第 1 格 · '), findsOneWidget);
    await tester.tap(find.byKey(const Key('toast-undo')));
    await tester.pumpAndSettle();
    expect([for (final c in cellsOf(s.loadedLayout!.root)) c.n], [1, 2, 3]);
    expect(cellOf(s.loadedLayout!, 1)?.ref?.key, '111/a');
    expect(find.byKey(const Key('cell-1')), findsOneWidget);
    expect(find.byKey(const Key('toast')), findsNothing);
  });

  testMenu('删掉这一格 greyed with one cell, never hidden', (tester) async {
    final s = await layout(tester, LayoutPreset.one);
    await show(tester, s);
    await openMenu(tester, 1);
    expect(find.text('删掉这一格'), findsOneWidget);
    expect(enabled(tester, 'cell-remove'), isFalse);
    await tester.tap(find.text('删掉这一格'), warnIfMissed: false);
    await tester.pumpAndSettle();
    expect(s.loadedLayout!.root, isA<Cell>());
    expect(s.toast, isNull);
  });

  testMenu('drag divider then release saves the ratio', (tester) async {
    final s = await layout(tester, LayoutPreset.leftRight);
    await show(tester, s);
    final divider = find.byKey(const Key('divider-root'));
    expect(divider, findsOneWidget);
    final w0 = tester.getSize(find.byKey(const Key('cell-1'))).width;
    final g = await tester.startGesture(tester.getCenter(divider));
    await g.moveBy(const Offset(20, 0));
    await g.moveBy(const Offset(60, 0));
    await g.moveBy(const Offset(80, 0));
    await tester.pump();
    // Live: the cells follow, nothing is stored yet.
    expect(tester.getSize(find.byKey(const Key('cell-1'))).width, closeTo(w0 + 160, 1));
    expect((s.loadedLayout!.root as Split).ratio, .5);
    await g.up();
    await tester.pump();
    expect((s.loadedLayout!.root as Split).ratio, closeTo(.7, .001));
    expect(tester.getSize(find.byKey(const Key('cell-1'))).width, closeTo(w0 + 160, 1));
    // Past the edge it stops at 0.9.
    final g2 = await tester.startGesture(tester.getCenter(divider));
    await g2.moveBy(const Offset(50, 0));
    await g2.moveBy(const Offset(400, 0));
    await g2.up();
    await tester.pump();
    expect((s.loadedLayout!.root as Split).ratio, closeTo(.9, .001));
    // Saved after the second's wait.
    await tester.pump(const Duration(seconds: 2));
    final saved = PanesDoc.load(data.prefsDir() ?? data.localDir).layouts.single;
    expect((saved.root as Split).ratio, closeTo(.9, .001));
  });

  testMenu('double-click divider resets to 0.5', (tester) async {
    final s = await layout(tester, LayoutPreset.topBottom);
    s.setLayoutRatio(const [], .3);
    await show(tester, s);
    final divider = find.byKey(const Key('divider-root'));
    expect(tester.getSize(find.byKey(const Key('cell-1'))).height, closeTo(600 * .3 - 2, 1));
    await tester.tap(divider);
    await tester.pump(const Duration(milliseconds: 50));
    await tester.tap(divider);
    await tester.pumpAndSettle();
    expect((s.loadedLayout!.root as Split).ratio, .5);
    expect(tester.getSize(find.byKey(const Key('cell-1'))).height, closeTo(298, 1));
    await tester.pump(const Duration(seconds: 2));
    final saved = PanesDoc.load(data.prefsDir() ?? data.localDir).layouts.single;
    expect((saved.root as Split).ratio, .5);
  });

  testMenu('narrow stage: ⋯ has 换一个 and 清空 only, and no dividers', (tester) async {
    final s = await layout(tester, LayoutPreset.leftRight);
    await show(tester, s, size: const Size(500, 900));
    expect(find.byKey(const Key('divider-root')), findsNothing);
    await openMenu(tester, 1);
    expect(find.text('换一个…'), findsOneWidget);
    expect(find.text('清空这格'), findsOneWidget);
    expect(find.text('左右切开'), findsNothing);
    expect(find.text('合并到旁边'), findsNothing);
    expect(find.text('删掉这一格'), findsNothing);
  });

  testMenu('picker reuses the dropdown list', (tester) async {
    final s = await layout(tester, LayoutPreset.leftRight, apps: const ['a', 'b', 'c']);
    // The dropdown's list is a SessionList.
    await tester.pumpWidget(wrap(SizedBox(width: 400, height: 600, child: SessionSwitcher(state: s))));
    expect(find.descendant(of: find.byType(SessionSwitcher), matching: find.byType(SessionList)), findsOneWidget);
    await show(tester, s);
    await openMenu(tester, 2);
    expect(find.text('换一个…'), findsOneWidget);
    await tester.tap(find.text('换一个…'));
    await tester.pumpAndSettle();
    // The same list in the picker: every session the dropdown lists, and no layouts.
    expect(find.byType(SessionList), findsOneWidget);
    for (final e in s.listed) {
      expect(find.byKey(Key('pick-${e.key}')), findsOneWidget);
    }
    expect(find.text('新建布局'), findsNothing);
    await tester.tap(find.byKey(const Key('pick-111/c')));
    await tester.pumpAndSettle();
    expect(find.byType(SessionList), findsNothing);
    expect(cellOf(s.loadedLayout!, 2)?.ref?.key, '111/c');
    // The press on 2's ⋯ focused 2; what it now holds is current, and 2's old session left the layout.
    expect(s.focusCell, 2);
    expect(s.currentKey, '111/c');
    expect(s.layoutKeys, {'111/a', '111/c'});
  });

  testMenu('picking a labelled session that is not open opens it into the cell', (tester) async {
    final s = await layout(tester, LayoutPreset.leftRight, apps: const ['a', 'b']);
    await tester.runAsync(() async {
      t.emit({
        'event': 'labels',
        'id': '111',
        'rev': 1,
        'labels': {
          'e': {'title': '查资料', 'note': ''},
        },
      });
      await flush();
    });
    expect(s.standbyEntries.single.key, '111/e');
    expect(s.standbyEntries.single.standby, Standby.open);
    await show(tester, s);
    await openMenu(tester, 2);
    await tester.tap(find.text('换一个…'));
    await tester.pumpAndSettle();
    t.sent.clear();
    await tester.tap(find.byKey(const Key('pick-111/e')));
    await tester.pump();
    // It is asked for, and cell 2 holds it from the pick on (never peeked at, never put by the open's routing).
    expect(t.sent.where((m) => m['cmd'] == 'open' && m['id'] == '111' && m['app'] == 'e'), hasLength(1));
    expect(cellOf(s.loadedLayout!, 2)?.ref?.key, '111/e');
    await tester.runAsync(() async {
      t.emit({'event': 'opened', 'sid': 9, 'id': '111', 'app': 'e', 'path': 'lan'});
      await flush();
    });
    await tester.pump();
    expect(cellOf(s.loadedLayout!, 2)?.ref?.key, '111/e');
    expect(s.layoutKeys, {'111/a', '111/e'});
    expect(s.focusCell, 2);
    expect(s.currentKey, '111/e');
  });

  testMenu('a small cell shrinks its placeholder instead of overflowing', (tester) async {
    // Four cells in the 800×600 test window, the bottom row a quarter of it high and cell 4 a quarter wide: ~200×150.
    final s = await layout(tester, LayoutPreset.quad);
    s.setLayoutRatio(const [], .75);
    s.setLayoutRatio(const [1], .75);
    await show(tester, s);
    expect(tester.getSize(find.byKey(const Key('cell-4'))), within(distance: 8, from: const Size(200, 150)));
    // The hub-only body (在单独的窗口里 with its buttons) and an empty cell both fit.
    s.clearCell(3);
    await tester.pump();
    expect(inCell(3, find.text('放一个会话')), findsOneWidget);
    expect(inCell(4, find.textContaining('在单独的窗口里')), findsOneWidget);
    expect(tester.takeException(), isNull);
  });
}
