// The layout area at the top of the session dropdown (design §6.10, D4): a card per layout, 「新建布局 ▾」 and,
// while one is loaded, 「不用布局」.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_card.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/layout_stage.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/top_bar.dart';

import '../fakes.dart';
import '../ui/helpers.dart';

void main() {
  late FakeTransport t;
  late MainState s;
  late Directory tmp;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('layout_area_test');
    t = FakeTransport();
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
        {'id': '222', 'name': 'studio'},
        {'id': '333', 'name': 'air'},
      ],
    });
    await flush();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
  });

  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  /// A widget test that lets the layout's saves (a second's wait) run before it ends.
  void testArea(String name, Future<void> Function(WidgetTester tester) body) => testWidgets(name, (tester) async {
        await body(tester);
        await tester.pump(const Duration(seconds: 2));
      });

  /// The top bar over the layout stage, as the main window has them.
  Widget host() => SizedBox(
        width: 800,
        height: 600,
        child: Column(children: [
          TopBar(state: s, fullscreen: false, onToggleFullscreen: () {}),
          Expanded(child: LayoutStage(s)),
        ]),
      );

  /// mini/Mail (current), mini/Safari, studio/Notes, air/Maps open.
  Future<void> four(WidgetTester tester) async {
    await tester.runAsync(() async {
      t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'Mail', 'path': 'lan'});
      t.emit({'event': 'opened', 'sid': 2, 'id': '111', 'app': 'Safari', 'path': 'lan'});
      t.emit({'event': 'opened', 'sid': 3, 'id': '222', 'app': 'Notes', 'path': 'lan'});
      t.emit({'event': 'opened', 'sid': 4, 'id': '333', 'app': 'Maps', 'path': 'lan'});
      await flush();
    });
    s.select('111/Mail');
    await tester.pumpWidget(wrap(host()));
  }

  Future<void> openList(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('session-block')));
    await tester.pump();
    expect(s.corner, Corner.sessions);
  }

  SessionCard cardOf(WidgetTester tester, String id) => tester.widget<SessionCard>(
      find.descendant(of: find.byKey(Key('layout-$id')), matching: find.byType(SessionCard)));

  testArea('no layouts shows only 新建布局', (tester) async {
    await four(tester);
    await openList(tester);
    expect(find.byKey(const Key('layout-new')), findsOneWidget);
    expect(find.text('新建布局 ▾'), findsOneWidget);
    expect(find.byType(LayoutCard), findsNothing);
    expect(find.byKey(const Key('layout-off')), findsNothing);
    expect(find.text('布局'), findsNothing);
    // The sessions are still listed under it.
    expect(find.byKey(const ValueKey('switch-111/Mail')), findsOneWidget);
    expect(tester.getRect(find.byKey(const Key('layout-new'))).bottom,
        lessThanOrEqualTo(tester.getRect(find.byKey(const ValueKey('switch-111/Mail'))).top));
  });

  testArea('新建布局 → 田字 adds a card and loads it', (tester) async {
    await four(tester);
    await openList(tester);
    await tester.tap(find.byKey(const Key('layout-new')));
    await tester.pumpAndSettle();
    for (final w in ['一格', '左右', '上下', '田字', '左一右二']) {
      expect(find.text(w), findsOneWidget);
    }
    await tester.tap(find.text('田字'));
    await tester.pumpAndSettle();
    final l = s.loadedLayout!;
    expect(s.panes.layouts.map((x) => x.id), [l.id]);
    expect(cellsOf(l.root).length, 4);
    // What was on the stage is in cell 1 (§6.8); the list closed onto the grid.
    expect(cellOf(l, 1)?.ref?.key, '111/Mail');
    expect(s.corner, isNull);
    expect(find.byKey(const Key('cell-4')), findsOneWidget);

    await openList(tester);
    expect(find.byType(LayoutCard), findsOneWidget);
    expect(find.text('布局'), findsOneWidget);
    final card = cardOf(tester, l.id);
    expect(card.selected, isTrue);
    expect(card.title, '布局 1');
    expect(find.descendant(of: find.byKey(Key('layout-${l.id}')), matching: find.text('4 格 · mini')), findsOneWidget);
    // The thumbnail is the layout's own grid: four cells, two by two.
    Rect cell(int n) => tester.getRect(find.byKey(Key('layout-thumb-${l.id}-$n')));
    expect(cell(2).left, greaterThan(cell(1).right));
    expect(cell(3).top, greaterThan(cell(1).bottom));
    expect(cell(4).left, greaterThan(cell(3).right));
    expect(find.byKey(const Key('layout-off')), findsOneWidget);
  });

  testArea('the second line names the devices in cell order, … after two', (tester) async {
    await four(tester);
    s.select('222/Notes');
    final id = s.newLayout(LayoutPreset.quad);
    s.placeInCell(2, '111/Mail');
    s.placeInCell(3, '111/Safari');
    s.placeInCell(4, '333/Maps');
    s.select('111/Mail');
    final two = s.newLayout(LayoutPreset.leftRight);
    await tester.pump();
    await openList(tester);
    expect(find.descendant(of: find.byKey(Key('layout-$id')), matching: find.text('4 格 · studio、mini…')),
        findsOneWidget);
    // A left|right thumbnail for a 左右 layout: two cells side by side, not a fixed shape.
    expect(find.byKey(Key('layout-thumb-$two-3')), findsNothing);
    final a = tester.getRect(find.byKey(Key('layout-thumb-$two-1')));
    final b = tester.getRect(find.byKey(Key('layout-thumb-$two-2')));
    expect(b.left, greaterThan(a.right));
    expect(b.top, a.top);
    expect(find.descendant(of: find.byKey(Key('layout-$two')), matching: find.text('2 格 · mini')), findsOneWidget);
  });

  testArea('tapping a card loads that layout and closes the dropdown', (tester) async {
    await four(tester);
    final first = s.newLayout(LayoutPreset.leftRight);
    s.select('222/Notes');
    final second = s.newLayout(LayoutPreset.topBottom);
    expect(s.loadedLayout!.id, second);
    await tester.pump();
    await openList(tester);
    expect(cardOf(tester, first).selected, isFalse);
    expect(cardOf(tester, second).selected, isTrue);
    // In the panes order: the newest last.
    expect(tester.widgetList<LayoutCard>(find.byType(LayoutCard)).map((c) => c.layout.id), [first, second]);
    await tester.tap(find.byKey(Key('layout-$first')));
    await tester.pump();
    expect(s.loadedLayout!.id, first);
    expect(s.currentKey, '111/Mail');
    expect(s.corner, isNull);
    expect(find.byKey(const Key('sessions-scrim')), findsNothing);
  });

  testArea('不用布局 unloads and the stage is a single session again', (tester) async {
    await four(tester);
    s.newLayout(LayoutPreset.leftRight);
    await tester.pump();
    expect(find.byKey(const Key('cell-2')), findsOneWidget);
    await openList(tester);
    await tester.tap(find.byKey(const Key('layout-off')));
    await tester.pump();
    expect(s.loadedLayout, isNull);
    expect(s.currentKey, '111/Mail');
    expect(s.corner, isNull);
    expect(find.byKey(const Key('cell-1')), findsNothing);
    // The layout is still there to load again.
    await openList(tester);
    expect(find.byType(LayoutCard), findsOneWidget);
    expect(find.byKey(const Key('layout-off')), findsNothing);
  });
  testArea('with no session open, a loaded layout still opens the dropdown to 不用布局', (tester) async {
    await tester.runAsync(() async {
      t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'Mail', 'path': 'lan'});
      await flush();
    });
    s.select('111/Mail');
    s.newLayout(LayoutPreset.leftRight);
    await tester.runAsync(() async {
      t.emit({'event': 'closed', 'sid': 1});
      await flush();
    });
    expect(s.sessionCount, 0);
    expect(s.loadedLayout, isNotNull);
    await tester.pumpWidget(wrap(host()));
    await openList(tester);
    expect(find.byType(LayoutCard), findsOneWidget);
    await tester.tap(find.byKey(const Key('layout-off')));
    await tester.pump();
    expect(s.loadedLayout, isNull);
    expect(s.corner, isNull);
    expect(find.byKey(const Key('cell-1')), findsNothing);
    // The layout stays, so the dropdown still opens to load it again.
    await openList(tester);
    expect(find.byType(LayoutCard), findsOneWidget);
  });
}
