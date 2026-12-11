// The layout area at the top of the session dropdown (design §6.10, D4): a card per layout and 「新建布局 ▾」
// (whose menu also offers 「不用布局」 while a layout is loaded).
import 'dart:io';

import 'package:flutter/foundation.dart' show debugDefaultTargetPlatformOverride;
import 'package:flutter/gestures.dart' show PointerDeviceKind, kLongPressTimeout, kSecondaryButton;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_card.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/layout_stage.dart';
import 'package:rapp/layout/session_picker.dart';
import 'package:rapp/layout/layout_store.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart' show RappTokens;
import 'package:rapp/ui/top_bar.dart';
import 'package:rapp/ui/workspace_store.dart';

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

  testArea('no layouts: 新建布局 sits where the cards go, under 布局', (tester) async {
    await four(tester);
    await openList(tester);
    expect(find.byKey(const Key('layout-new')), findsOneWidget);
    expect(find.text('新建布局 ▾'), findsOneWidget);
    expect(find.byType(LayoutCard), findsNothing);
    expect(find.byKey(const Key('layout-off')), findsNothing);
    // A card-wide dashed tile under the group title, not a small button on its own.
    final title = tester.getRect(find.text('布局'));
    final tile = tester.getRect(find.byKey(const Key('layout-new')));
    expect(tile.top, greaterThanOrEqualTo(title.bottom));
    // As wide as the session cards under it (user 2026-11-30).
    final session = tester.getRect(find.byKey(const ValueKey('switch-111/Mail')));
    expect(tile.left, session.left);
    expect(tile.width, session.width);
    expect(tile.height, lessThanOrEqualTo(48));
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
    // The layout card and the session cards share one width and one left edge.
    final box = tester.getRect(find.byKey(Key('layout-${l.id}')));
    final session = tester.getRect(find.byKey(const ValueKey('switch-111/Mail')));
    expect((box.left, box.width), (session.left, session.width));
    expect(find.descendant(of: find.byKey(Key('layout-${l.id}')), matching: find.text('4 格 · mini')), findsOneWidget);
    // The thumbnail is the layout's own grid: four cells, two by two.
    Rect cell(int n) => tester.getRect(find.byKey(Key('layout-thumb-${l.id}-$n')));
    expect(cell(2).left, greaterThan(cell(1).right));
    expect(cell(3).top, greaterThan(cell(1).bottom));
    expect(cell(4).left, greaterThan(cell(3).right));
    expect(find.byKey(const Key('layout-off')), findsNothing);
  });

  testArea('with layouts, 新建布局 sits right-aligned on the 布局 title row and holds 不用布局 in its menu', (tester) async {
    await four(tester);
    final id = s.newLayout(LayoutPreset.leftRight);
    await tester.pump();
    await openList(tester);
    final title = tester.getRect(find.text('布局'));
    final add = tester.getRect(find.byKey(const Key('layout-new')));
    final area = tester.getRect(find.byKey(const Key('layout-area')));
    final card = tester.getRect(find.byKey(Key('layout-$id')));
    // One line: 新建布局 beside the title, right-aligned, above the cards; 不用布局 lives inside its menu.
    expect(find.byKey(const Key('layout-off')), findsNothing);
    final label = tester.getRect(find.descendant(of: find.byKey(const Key('layout-new')), matching: find.byType(Text)));
    expect(label.center.dy, closeTo(title.center.dy, 1));
    expect(add.bottom, lessThanOrEqualTo(card.top));
    expect(add.height, lessThan(48));
    expect(add.left, greaterThan(title.right));
    expect(add.right, closeTo(area.right, 1));
    // Nothing under the cards: the area ends with them.
    expect(area.bottom, closeTo(card.bottom, 1));
    // 新建布局 opens the presets and 不用布局 while a layout is loaded.
    await tester.tap(find.byKey(const Key('layout-new')));
    await tester.pumpAndSettle();
    expect(find.text('田字'), findsOneWidget);
    expect(find.byKey(const Key('layout-off')), findsOneWidget);
    expect(find.text('不用布局'), findsOneWidget);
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
    await tester.tap(find.byKey(const Key('layout-new')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('layout-off')));
    await tester.pumpAndSettle();
    expect(s.loadedLayout, isNull);
    expect(s.currentKey, '111/Mail');
    expect(s.corner, isNull);
    expect(find.byKey(const Key('cell-1')), findsNothing);
    // The layout is still there to load again, and 不用布局 is no longer in the menu.
    await openList(tester);
    expect(find.byType(LayoutCard), findsOneWidget);
    await tester.tap(find.byKey(const Key('layout-new')));
    await tester.pumpAndSettle();
    expect(find.text('田字'), findsOneWidget);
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
    await tester.tap(find.byKey(const Key('layout-new')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('layout-off')));
    await tester.pumpAndSettle();
    expect(s.loadedLayout, isNull);
    expect(s.corner, isNull);
    expect(find.byKey(const Key('cell-1')), findsNothing);
    // The layout stays, so the dropdown still opens to load it again.
    await openList(tester);
    expect(find.byType(LayoutCard), findsOneWidget);
  });

  /// Opens card [id]'s ⋯ menu.
  Future<void> more(WidgetTester tester, String id) async {
    await tester.tap(find.byKey(Key('more-layout-$id')));
    await tester.pumpAndSettle();
  }

  List<String> cardIds(WidgetTester tester) =>
      tester.widgetList<LayoutCard>(find.byType(LayoutCard)).map((c) => c.layout.id).toList();

  testArea('rename through the shared label dialog', (tester) async {
    await four(tester);
    final id = s.newLayout(LayoutPreset.leftRight);
    await tester.pump();
    await openList(tester);
    // Right-click opens the same menu as ⋯, with no 还原 while the layout has no title of its own.
    await tester.tap(find.byKey(Key('layout-$id')), buttons: kSecondaryButton);
    await tester.pumpAndSettle();
    for (final w in ['改标题和备注…', '复制一份', '删除…']) {
      expect(find.text(w), findsOneWidget);
    }
    expect(find.byKey(const Key('label-reset')), findsNothing);
    expect(find.text('加入项目'), findsNothing);
    await tester.tapAt(Offset.zero);
    await tester.pumpAndSettle();
    expect(s.corner, Corner.sessions);

    await more(tester, id);
    await tester.tap(find.byKey(const Key('label-edit')));
    await tester.pumpAndSettle();
    // The session cards' own dialog, its default being the rule-made name.
    expect(find.byType(LabelDialog), findsOneWidget);
    expect(find.text('留空用默认：布局 1'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('label-title')), '前端调试');
    await tester.enterText(find.byKey(const Key('label-note')), '看日志');
    await tester.tap(find.byKey(const Key('label-save')));
    await tester.pumpAndSettle();
    expect(find.byType(LabelDialog), findsNothing);
    final l = s.panes.layouts.single;
    expect((l.title, l.note), ('前端调试', '看日志'));
    expect(cardOf(tester, id).title, '前端调试');
    expect(cardOf(tester, id).note, '看日志');

    // Named now, so 还原 is offered; it goes back to the rule-made name.
    await more(tester, id);
    await tester.tap(find.byKey(const Key('label-reset')));
    await tester.pumpAndSettle();
    expect((s.panes.layouts.single.title, s.panes.layouts.single.note), ('', ''));
    expect(cardOf(tester, id).title, '布局 1');
    expect(s.hint, '已还原，标题回到 布局 1');
  });

  testArea('copy adds 副本 after the original', (tester) async {
    await four(tester);
    final a = s.newLayout(LayoutPreset.leftRight);
    s.placeInCell(2, '222/Notes');
    s.select('333/Maps');
    final b = s.newLayout(LayoutPreset.topBottom);
    await tester.pump();
    await openList(tester);
    await more(tester, a);
    await tester.tap(find.text('复制一份'));
    await tester.pumpAndSettle();

    final ids = cardIds(tester);
    expect(ids.length, 3);
    expect(ids.first, a);
    expect(ids.last, b);
    final copy = ids[1];
    expect(copy, isNot(anyOf(a, b)));
    expect(copy, matches(RegExp(r'^[A-Za-z0-9]{8}$')));
    expect(s.panes.order, ids);
    // Its title is the name the original showed, then 副本; the same sessions in the same cells; not loaded.
    expect(cardOf(tester, copy).title, '布局 1 副本');
    final c = s.panes.layouts.firstWhere((l) => l.id == copy);
    expect(c.title, '布局 1 副本');
    expect([for (final x in cellsOf(c.root)) (x.n, x.ref?.key)], [(1, '111/Mail'), (2, '222/Notes')]);
    expect(s.loadedLayout!.id, b);

    // A named one keeps its name.
    s.renameLayout(b, '发版', '');
    final bCopy = s.copyLayout(b);
    expect(s.panes.layouts.firstWhere((l) => l.id == bCopy).title, '发版 副本');
    expect(s.panes.order, [a, copy, b, bCopy]);
  });

  testArea('delete the loaded layout unloads it', (tester) async {
    await four(tester);
    final keep = s.newLayout(LayoutPreset.one);
    final id = s.newLayout(LayoutPreset.leftRight);
    s.renameLayout(id, '前端调试', '');
    s.placeInCell(2, '222/Notes');
    final old = s.panes.layouts.firstWhere((l) => l.id == id);
    final open = s.sessionCount;
    await tester.pump();
    await openList(tester);

    // 取消 keeps it.
    await more(tester, id);
    await tester.tap(find.text('删除…'));
    await tester.pumpAndSettle();
    expect(find.text('删除布局「前端调试」？'), findsOneWidget);
    expect(find.text('里面的会话不会关掉'), findsOneWidget);
    await tester.tap(find.byKey(const Key('layout-delete-cancel')));
    await tester.pumpAndSettle();
    expect(cardIds(tester), [keep, id]);
    expect(s.loadedLayout!.id, id);

    await more(tester, id);
    await tester.tap(find.text('删除…'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('layout-delete-ok')));
    await tester.pumpAndSettle();
    expect(cardIds(tester), [keep]);
    expect(s.panes.layouts.map((l) => l.id), [keep]);
    expect(s.panes.order, [keep]);
    expect(s.panes.gone.keys, [id]);
    // Back on the single stage; its sessions stay open.
    expect(s.loadedLayout, isNull);
    expect(find.byKey(const Key('cell-1')), findsNothing);
    expect(s.sessionCount, open);
    // A copy of it from elsewhere, from before the delete, does not bring it back.
    final merged = mergePanes(s.panes, PanesDoc(layouts: [old], order: [keep, id]));
    expect(merged.layouts.map((l) => l.id), [keep]);
    expect(merged.order, [keep]);
  });

  testArea('layout_menu_order', (tester) async {
    await four(tester);
    final id = s.newLayout(LayoutPreset.leftRight);
    s.renameLayout(id, '前端调试', '');
    await tester.pump();
    await openList(tester);
    await tester.longPress(find.byKey(Key('layout-$id')));
    await tester.pumpAndSettle();
    final rows = ['改标题和备注…', '复制一份', '还原', '详情…', '删除…'];
    final ys = [for (final w in rows) tester.getTopLeft(find.text(w)).dy];
    for (var i = 1; i < ys.length; i++) {
      expect(ys[i], greaterThan(ys[i - 1]), reason: rows[i]);
    }
    final t = RappTokens.of(tester.element(find.byKey(const Key('card-menu'))));
    expect(tester.widget<Text>(find.text('删除…')).style?.color, t.danger);
    expect(tester.widget<Text>(find.text('复制一份')).style?.color, isNot(t.danger));

    // 删除… asks first; 取消 keeps the layout.
    await tester.tap(find.text('删除…'));
    await tester.pumpAndSettle();
    expect(find.text('删除布局「前端调试」？'), findsOneWidget);
    await tester.tap(find.byKey(const Key('layout-delete-cancel')));
    await tester.pumpAndSettle();
    expect(s.panes.layouts.map((l) => l.id), [id]);
    expect(cardIds(tester), [id]);
  });

  testArea('a long-press on touch opens the card menu, and does not drag', (tester) async {
    await four(tester); // the tests' platform is Android: a finger
    final a = s.newLayout(LayoutPreset.one);
    final b = s.newLayout(LayoutPreset.leftRight);
    await tester.pump();
    await openList(tester);
    expect(find.byWidgetPredicate((w) => w is Draggable), findsNothing); // no drag of any kind under a finger

    // Held still: the menu, as on the session cards.
    await tester.longPress(find.byKey(Key('layout-$b')));
    await tester.pumpAndSettle();
    for (final w in ['改标题和备注…', '复制一份', '删除…']) {
      expect(find.text(w), findsOneWidget);
    }
    await tester.tapAt(Offset.zero);
    await tester.pumpAndSettle();

    // Held, then moved onto the other card: still no reorder, and nothing is loaded by it.
    final g = await tester.startGesture(tester.getCenter(find.byKey(Key('layout-$b'))));
    await tester.pump(kLongPressTimeout + const Duration(milliseconds: 100));
    await g.moveTo(tester.getCenter(find.byKey(Key('layout-$a'))));
    await tester.pump();
    await g.up();
    await tester.pumpAndSettle();
    expect(cardIds(tester), [a, b]);
    expect(s.panes.order, [a, b]);
    expect(s.loadedLayout!.id, b);
  });

  /// [body] with a mouse's platform (the desktop), the stage built under it.
  Future<void> onDesktop(WidgetTester tester, Future<void> Function() body) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    try {
      await four(tester);
      await body();
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  }

  testArea('a mouse click that moves a few pixels still loads the layout', (tester) async {
    await onDesktop(tester, () async {
      final a = s.newLayout(LayoutPreset.one);
      final b = s.newLayout(LayoutPreset.leftRight);
      await tester.pump();
      await openList(tester);
      expect(s.loadedLayout!.id, b);
      final m = await tester.startGesture(tester.getCenter(find.byKey(Key('layout-$a'))), kind: PointerDeviceKind.mouse);
      await m.moveBy(const Offset(3, 0));
      await tester.pump();
      await m.up();
      await tester.pumpAndSettle();
      expect(s.loadedLayout!.id, a);
      expect(s.panes.order, [a, b]);

      // Its ⋯ too: a jittered click opens the menu.
      await openList(tester);
      final more = await tester.startGesture(tester.getCenter(find.byKey(Key('more-layout-$b'))),
          kind: PointerDeviceKind.mouse);
      await more.moveBy(const Offset(0, 3));
      await tester.pump();
      await more.up();
      await tester.pumpAndSettle();
      expect(find.text('复制一份'), findsOneWidget);
      await tester.tapAt(Offset.zero);
      await tester.pumpAndSettle();
    });
  });

  testArea('reorder persists across restart', (tester) async {
    late String a, b, c;
    await onDesktop(tester, () async {
      a = s.newLayout(LayoutPreset.one);
      b = s.newLayout(LayoutPreset.leftRight);
      c = s.newLayout(LayoutPreset.topBottom);
      await tester.pump();
      await openList(tester);
      expect(cardIds(tester), [a, b, c]);

      // With a mouse a press-and-move past the slop drags: the last card onto the first takes its place.
      final m = await tester.startGesture(tester.getCenter(find.byKey(Key('layout-$c'))), kind: PointerDeviceKind.mouse);
      await m.moveBy(const Offset(0, 20));
      await tester.pump();
      await m.moveTo(tester.getCenter(find.byKey(Key('layout-$a'))));
      await tester.pump();
      await m.up();
      await tester.pumpAndSettle();
      expect(cardIds(tester), [c, a, b]);
      expect(s.panes.order, [c, a, b]);
      // A drag does not load what it moves.
      expect(s.loadedLayout!.id, c);
    });

    s.moveLayout(a, 2);
    expect(s.panes.order, [c, b, a]);

    // A fresh state on the same files (tearDown disposes it).
    await tester.pumpWidget(const SizedBox());
    s.dispose(); // writes the waiting saves
    s = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs());
    expect(s.panes.order, [c, b, a]);
    expect(s.panes.layouts.map((l) => l.id).toSet(), {a, b, c});
  });

  group('scope', () {
    /// Re-tags layout [id] with [projects] (the 「#」 list is a later step).
    void tag(String id, List<String> projects) {
      final ls = s.panes.layouts;
      final i = ls.indexWhere((l) => l.id == id);
      final l = ls[i];
      ls[i] = Layout(
          id: l.id,
          title: l.title,
          note: l.note,
          root: l.root,
          projects: projects,
          shapeAt: l.shapeAt,
          labelAt: l.labelAt);
    }

    testArea('in A the area lists A\'s layouts; the rest fold with the sessions into 其他 N; picking one goes there',
        (tester) async {
      await four(tester);
      final a = s.createProject('A')!;
      final b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('111', 'Mail', 'Mail'));
      s.addMember(b.id, const AppRef('111', 'Safari', 'Safari'));
      final x = s.newLayout(LayoutPreset.leftRight);
      final y = s.newLayout(LayoutPreset.topBottom);
      tag(x, [a.id]);
      tag(y, [b.id]);
      s.unloadLayout();
      s.switchProject(a.id);
      await tester.pump();
      await openList(tester);
      expect(find.byKey(Key('layout-$x')), findsOneWidget);
      expect(find.byKey(Key('layout-$y')), findsNothing);
      expect(find.byKey(const ValueKey('switch-111/Mail')), findsOneWidget);
      expect(find.byKey(const ValueKey('switch-111/Safari')), findsNothing);
      // Outside: Safari, Notes, Maps and layout Y.
      expect(find.text('其他 4'), findsOneWidget);
      expect(find.byKey(Key('other-layout-$y')), findsNothing);
      await tester.tap(find.byKey(const Key('other-fold')));
      await tester.pump();
      expect(find.byKey(Key('other-layout-$y')), findsOneWidget);
      expect(find.byKey(const ValueKey('other-switch-111/Safari')), findsOneWidget);
      // The layouts come before the sessions.
      expect(tester.getRect(find.byKey(Key('other-layout-$y'))).top,
          lessThan(tester.getRect(find.byKey(const ValueKey('other-switch-111/Safari'))).top));
      await tester.tap(find.byKey(Key('other-layout-$y')));
      await tester.pumpAndSettle();
      expect(s.scope, Scope.project(b.id));
      expect(s.loadedLayout?.id, y);
      expect(s.corner, isNull);
    });

    testArea('an outside session in the dropdown takes the scope to its project', (tester) async {
      await four(tester);
      final a = s.createProject('A')!;
      final b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('111', 'Mail', 'Mail'));
      s.addMember(b.id, const AppRef('111', 'Safari', 'Safari'));
      s.switchProject(a.id);
      await tester.pump();
      await openList(tester);
      expect(find.text('其他 3'), findsOneWidget);
      await tester.tap(find.byKey(const Key('other-fold')));
      await tester.pump();
      await tester.tap(find.byKey(const ValueKey('other-switch-111/Safari')));
      await tester.pumpAndSettle();
      expect(s.scope, Scope.project(b.id));
      expect(s.currentKey, '111/Safari');
      expect(s.corner, isNull);
    });

    testArea('the dropdown\'s 其他 stays open while a session in the scope opens', (tester) async {
      await four(tester);
      final a = s.createProject('A')!;
      s.addMember(a.id, const AppRef('111', 'Mail', 'Mail'));
      s.addMember(a.id, const AppRef('111', 'Calendar', 'Calendar'));
      s.switchProject(a.id);
      await tester.pump();
      await openList(tester);
      await tester.tap(find.byKey(const Key('other-fold')));
      await tester.pump();
      expect(find.byKey(const ValueKey('other-switch-111/Safari')), findsOneWidget);
      await tester.runAsync(() async {
        t.emit({'event': 'opened', 'sid': 5, 'id': '111', 'app': 'Calendar', 'path': 'lan'});
        await flush();
      });
      await tester.pump();
      expect(find.byKey(const ValueKey('switch-111/Calendar')), findsOneWidget);
      expect(find.byKey(const ValueKey('other-switch-111/Safari')), findsOneWidget);
    });

    testArea('全部 shows every layout and no 其他', (tester) async {
      await four(tester);
      final a = s.createProject('A')!;
      final x = s.newLayout(LayoutPreset.leftRight);
      tag(x, [a.id]);
      s.newLayout(LayoutPreset.topBottom);
      await tester.pump();
      await openList(tester);
      expect(find.byType(LayoutCard), findsNWidgets(2));
      expect(find.byKey(const Key('other-fold')), findsNothing);
    });

    testArea('the cell picker lists every session whatever the scope', (tester) async {
      await four(tester);
      final a = s.createProject('A')!;
      s.addMember(a.id, const AppRef('111', 'Mail', 'Mail'));
      s.switchProject(a.id);
      await tester.pumpWidget(wrap(Builder(
          builder: (context) =>
              TextButton(onPressed: () => showSessionPicker(context, s), child: const Text('pick')))));
      await tester.tap(find.text('pick'));
      await tester.pumpAndSettle();
      for (final k in ['111/Mail', '111/Safari', '222/Notes', '333/Maps']) {
        expect(find.byKey(Key('pick-$k')), findsOneWidget);
      }
      expect(find.byKey(const Key('other-fold')), findsNothing);
    });
  });
}
