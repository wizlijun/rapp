// The projects part of every card's menu (scope spec §5.1, card-menu spec §3.3), opened from the card's 「⋯」: a tick list of the projects and 自由区, ticks at once, 新项目…, the undo toast when
// the current project comes off, the same on a right-click; and the MainState calls under it.
import 'dart:async' show unawaited;
import 'dart:io';

import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_card.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/card_menu.dart' show CardMenu, CardMenuAction, showCardMenu;
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/project_tags.dart';
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/session_block.dart' show FavoriteBlock;
import 'package:rapp/ui/sessions_tab.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late MainState s;
  late Directory tmp;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() => tmp = Directory.systemTemp.createTempSync('project_tags_test'));
  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  /// t1, t2, t3, claude open on mini (111), its label table come (so the label items show). In 全部.
  Future<void> boot() async {
    t = FakeTransport();
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await flush();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    for (final (i, b) in ['t1', 't2', 't3', 'claude'].indexed) {
      t.emit({'event': 'opened', 'sid': i + 1, 'id': '111', 'app': b, 'path': 'lan'});
    }
    t.emit({'event': 'labels', 'id': '111', 'rev': 1, 'labels': <String, Object?>{}});
    await flush();
  }

  Project project(String name, List<String> bundles) {
    final p = s.createProject(name)!;
    for (final b in bundles) {
      s.addMember(p.id, AppRef('111', b, b));
    }
    return p;
  }

  /// [boot], then with [projects] A: t1, claude and B: t2, claude; the 会话 tab with the toast under it.
  Future<(Project?, Project?)> scoped(WidgetTester tester, {bool projects = true}) async {
    await tester.runAsync(boot);
    final a = projects ? project('A', ['t1', 'claude']) : null;
    final b = projects ? project('B', ['t2', 'claude']) : null;
    await tester.pumpWidget(wrap(SizedBox(
      width: 360,
      height: 700,
      child: Column(children: [
        Expanded(child: SessionsTab(state: s)),
        ScopeToast(state: s),
      ]),
    )));
    await tester.pump();
    return (a, b);
  }

  /// Lets the position saves, the cue and the toast run out before the test ends.
  Future<void> done(WidgetTester tester) => tester.pump(const Duration(seconds: 10));

  Finder more(String prefix, String app) => find.byKey(Key('more-$prefix-111/$app'));
  Finder card(String prefix, String app) => find.byKey(Key('$prefix-111/$app'));
  Finder row(Project p) => find.byKey(Key('tag-row-${p.id}'));
  Finder tick(Project p) => find.byKey(Key('tag-on-${p.id}'));

  group('the 「⋯」', () {
    testWidgets('no_hash_one_more: no 「#」 anywhere, one 44×44 「⋯」; with no project left it stays, its menu without 显示在',
        (tester) async {
      final (a!, b!) = await scoped(tester);
      expect(find.text('#'), findsNothing);
      expect(find.textContaining('#2'), findsNothing);
      expect(tester.getSize(more('session', 't3')), const Size(44, 44));
      s.deleteProject(a.id);
      s.deleteProject(b.id);
      await tester.pump();
      expect(more('session', 't3'), findsOneWidget);
      await tester.tap(more('session', 't3'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('menu-detail')), findsOneWidget);
      expect(find.text('显示在'), findsNothing);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      await done(tester);
    });

    testWidgets('a tap lists the projects in order, ticks at once and stays open; Esc closes it', (tester) async {
      final (a!, b!) = await scoped(tester);
      await tester.tap(more('session', 't3'));
      await tester.pump();
      expect(row(a), findsOneWidget);
      expect(row(b), findsOneWidget);
      expect(tester.getTopLeft(row(a)).dy, lessThan(tester.getTopLeft(row(b)).dy));
      expect(tick(a), findsNothing);
      expect(tick(b), findsNothing);
      expect(tester.getSize(row(a)).height, 44);
      await tester.tap(row(a));
      await tester.pump();
      expect(s.projectsOf('111/t3').map((p) => p.id), [a.id]);
      expect(row(a), findsOneWidget, reason: 'the list stays open');
      expect(tick(a), findsOneWidget);
      // and again: off
      await tester.tap(row(a));
      await tester.pump();
      expect(s.projectsOf('111/t3'), isEmpty);
      expect(tick(a), findsNothing);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      expect(row(a), findsNothing);
      await done(tester);
    });

    testWidgets('a tap outside closes it', (tester) async {
      final (a!, _) = await scoped(tester);
      await tester.tap(more('session', 't3'));
      await tester.pump();
      expect(row(a), findsOneWidget);
      await tester.tapAt(const Offset(2, 2));
      await tester.pump();
      expect(row(a), findsNothing);
      await done(tester);
    });

    testWidgets('自由区 ticks like a project: kept beside the first project, ticked and unticked on its own',
        (tester) async {
      final (a!, b!) = await scoped(tester);
      bool freeOn() => find.byKey(const Key('tag-on-free-zone')).evaluate().isNotEmpty;
      // t3 has no project: 自由区 is ticked and cannot come off (it would be nowhere but 全部).
      await tester.tap(more('session', 't3'));
      await tester.pump();
      expect(find.byKey(const Key('tag-row-free-zone')), findsOneWidget);
      expect(freeOn(), isTrue);
      await tester.tap(find.byKey(const Key('tag-row-free-zone')));
      await tester.pump();
      expect(freeOn(), isTrue);
      expect(s.tagsOfSession('111/t3'), isEmpty);
      // Ticking A keeps 自由区: t3 is in both.
      await tester.tap(row(a));
      await tester.pump();
      expect(freeOn(), isTrue);
      expect(s.tagsOfSession('111/t3'), [a.id, freeZoneTag]);
      expect(inScope(const Scope.freeZone(), s.tagsOfSession('111/t3'), s.projects), isTrue);
      // 自由区 off: only in A.
      await tester.tap(find.byKey(const Key('tag-row-free-zone')));
      await tester.pump();
      expect(freeOn(), isFalse);
      expect(s.tagsOfSession('111/t3'), [a.id]);
      // and on again, beside A.
      await tester.tap(find.byKey(const Key('tag-row-free-zone')));
      await tester.pump();
      expect(s.tagsOfSession('111/t3'), [a.id, freeZoneTag]);
      // Off its last project it is plain 自由区 again, nothing left over.
      await tester.tap(row(a));
      await tester.pump();
      expect(s.tagsOfSession('111/t3'), isEmpty);
      expect(freeOn(), isTrue);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();

      // claude is in A and B: ticking 自由区 keeps both projects.
      await tester.tap(more('session', 'claude'));
      await tester.pump();
      expect(freeOn(), isFalse);
      await tester.tap(find.byKey(const Key('tag-row-free-zone')));
      await tester.pump();
      expect(s.projectsOf('111/claude').map((p) => p.id), [a.id, b.id]);
      expect(tick(a), findsOneWidget);
      expect(tick(b), findsOneWidget);
      expect(freeOn(), isTrue);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      expect(s.tagsOfSession('111/claude'), [a.id, b.id, freeZoneTag]);
      await done(tester);
    });

    testWidgets('in 自由区, unticking 自由区 beside a project says so with 撤销', (tester) async {
      final (a!, _) = await scoped(tester);
      s.setSessionFreeZone('111/t1', true);
      s.switchFreeZone();
      await tester.pump();
      await tester.tap(more('session', 't1'));
      await tester.pump();
      await tester.tap(find.byKey(const Key('tag-row-free-zone')));
      await tester.pump();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      expect(s.tagsOfSession('111/t1'), [a.id]);
      expect(s.toast?.text, 't1 已移出 自由区');
      expect(find.byKey(const Key('toast')), findsOneWidget);
      await tester.tap(find.byKey(const Key('toast-undo')));
      await tester.pump();
      expect(s.tagsOfSession('111/t1'), [a.id, freeZoneTag]);
      await done(tester);
    });
  });

  group('in a project', () {
    testWidgets('ticking A on t3 from 其他 brings it into A once the list closes', (tester) async {
      final (a!, _) = await scoped(tester);
      s.switchProject(a.id);
      await tester.pump();
      await tester.tap(find.byKey(const Key('other-fold')));
      await tester.pump();
      await tester.tap(more('other', 't3'));
      await tester.pump();
      await tester.tap(row(a));
      await tester.pump();
      expect(card('other', 't3'), findsOneWidget, reason: 'it stays where it is while the list is open');
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      expect(card('session', 't3'), findsOneWidget);
      expect(card('other', 't3'), findsNothing);
      expect(find.byKey(const Key('toast')), findsNothing);
      await done(tester);
    });

    testWidgets('unticking A on t1 in A: it stays while open, then goes to 其他 with an undo', (tester) async {
      final (a!, _) = await scoped(tester);
      s.switchProject(a.id);
      s.select('111/t1');
      await tester.pump();
      final title = s.entryFor('111/t1')!.title;
      await tester.tap(more('session', 't1'));
      await tester.pump();
      await tester.tap(row(a));
      await tester.pump();
      expect(s.projectsOf('111/t1'), isEmpty);
      expect(card('session', 't1'), findsOneWidget, reason: 'it moves only once the list closes');
      expect(find.byKey(const Key('toast')), findsNothing);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      expect(card('session', 't1'), findsNothing);
      expect(find.text('其他 3'), findsOneWidget);
      // The session on the stage stays, and so does the scope.
      expect(s.scope, Scope.project(a.id));
      expect(s.currentKey, '111/t1');
      final toast = find.byKey(const Key('toast'));
      expect(toast, findsOneWidget);
      expect(find.descendant(of: toast, matching: find.text('$title 已移出 A · ')), findsOneWidget);
      expect(s.toast!.text, '$title 已移出 A');
      await tester.tap(find.byKey(const Key('toast-undo')));
      await tester.pump();
      expect(s.projectsOf('111/t1').map((p) => p.id), [a.id]);
      expect(card('session', 't1'), findsOneWidget);
      expect(find.byKey(const Key('toast')), findsNothing);
      await done(tester);
    });

    testWidgets('撤销 puts the member back as it was: its 备注, its place', (tester) async {
      final (a!, _) = await scoped(tester);
      s.setTask(a.id, '111/t1', '写周报');
      s.switchProject(a.id);
      await tester.pump();
      await tester.tap(more('session', 't1'));
      await tester.pump();
      await tester.tap(row(a));
      await tester.pump();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      expect(s.projects.first.members.map((m) => m.key), ['111/claude']);
      await tester.tap(find.byKey(const Key('toast-undo')));
      await tester.pump();
      final members = s.projects.firstWhere((p) => p.id == a.id).members;
      expect(members.map((m) => m.key), ['111/t1', '111/claude'], reason: 'back first, where it was');
      expect(members.first.task, '写周报');
      await done(tester);
    });

    testWidgets('新项目… makes a project, ticks it, and the scope stays', (tester) async {
      final (a!, _) = await scoped(tester);
      s.switchProject(a.id);
      await tester.pump();
      await tester.tap(find.byKey(const Key('other-fold')));
      await tester.pump();
      await tester.tap(more('other', 't3'));
      await tester.pump();
      expect(find.text('新项目…'), findsOneWidget);
      await tester.tap(find.byKey(const Key('tag-new')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('tag-new-name')), 'C');
      await tester.tap(find.byKey(const Key('tag-new-ok')));
      await tester.pumpAndSettle();
      final c = s.projects.singleWhere((p) => p.name == 'C');
      expect(s.projectsOf('111/t3').map((p) => p.id), [c.id]);
      expect(s.scope, Scope.project(a.id));
      expect(tick(c), findsOneWidget, reason: 'the list stays, the new one ticked');
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      await done(tester);
    });
  });

  group('right-click', () {
    testWidgets('with projects: the tick list, then the label items', (tester) async {
      final (a!, _) = await scoped(tester);
      await tester.tap(card('session', 't3'), buttons: kSecondaryButton);
      await tester.pump();
      expect(row(a), findsOneWidget);
      expect(find.byKey(const Key('label-edit')), findsOneWidget);
      expect(find.text('改标题和备注…'), findsOneWidget);
      await tester.tap(find.byKey(const Key('label-edit')));
      await tester.pumpAndSettle();
      expect(row(a), findsNothing);
      expect(find.textContaining('留空用默认'), findsOneWidget);
      await tester.tap(find.byKey(const Key('label-cancel')));
      await tester.pumpAndSettle();
      await done(tester);
    });

    testWidgets('with no project: the label menu as before', (tester) async {
      await scoped(tester, projects: false);
      await tester.tap(card('session', 't3'), buttons: kSecondaryButton);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('label-edit')), findsOneWidget);
      expect(find.byKey(const Key('tag-new')), findsNothing);
      await tester.tapAt(const Offset(2, 2));
      await tester.pumpAndSettle();
      await done(tester);
    });
  });

  group('常用', () {
    testWidgets('a 常用 tile not open has its 「⋯」; a tap on it or a right-click ticks it into a project', (tester) async {
      final (a!, b!) = await scoped(tester);
      s.toggleFavorite('111', 'notes', 'Notes');
      await tester.pump();
      final m = more('favorite', 'notes');
      expect(tester.getSize(m), const Size(44, 44));
      await tester.tap(m);
      await tester.pump();
      expect(s.favorites.single.key, '111/notes', reason: 'the tap on 「⋯」 did not open it');
      await tester.tap(row(a));
      await tester.pump();
      expect(s.projectsOf('111/notes').map((p) => p.id), [a.id]);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      await tester.tap(card('favorite', 'notes'), buttons: kSecondaryButton);
      await tester.pump();
      expect(tick(a), findsOneWidget);
      await tester.tap(row(b));
      await tester.pump();
      expect(s.projectsOf('111/notes').map((p) => p.id), [a.id, b.id]);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      // A and B, and 自由区 it kept when it got its first project.
      expect(s.tagsOfSession('111/notes'), [a.id, b.id, freeZoneTag]);
      await done(tester);
    });

    testWidgets('with a device line the 「⋯」 is on it, at its right end, and opens the menu', (tester) async {
      await scoped(tester, projects: false);
      s.toggleFavorite('111', 'notes', 'Notes');
      var taps = 0;
      await tester.pumpWidget(wrap(SizedBox(
        width: 300,
        child: FavoriteBlock(
          favorite: s.favorites.single,
          label: 'Notes',
          verb: '打开',
          onTap: () => taps++,
          keyPrefix: 'fav',
          device: 'mini',
          state: s,
        ),
      )));
      final line = tester.getRect(find.byKey(const Key('fav-second-111/notes')));
      final glyph = tester.getCenter(find.byIcon(Icons.more_horiz));
      expect(glyph.dy, inInclusiveRange(line.top, line.bottom));
      expect(tester.getCenter(find.text('mini')).dy, inInclusiveRange(line.top, line.bottom));
      expect(glyph.dy, greaterThan(tester.getRect(find.text('Notes')).bottom));
      final m = tester.getRect(find.byKey(const Key('more-fav-111/notes')));
      expect(m.size, const Size(44, 44));
      expect(m.contains(glyph), isTrue);
      await tester.tapAt(glyph);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('card-menu')), findsOneWidget);
      expect(taps, 0);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
    });

    testWidgets('with no project a 常用 tile still has its menu, with no 显示在', (tester) async {
      await scoped(tester, projects: false);
      s.toggleFavorite('111', 'notes', 'Notes');
      await tester.pump();
      expect(card('favorite', 'notes'), findsOneWidget);
      await tester.tap(more('favorite', 'notes'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('menu-open')), findsOneWidget);
      expect(find.text('显示在'), findsNothing);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      await done(tester);
    });
  });

  group('layouts', () {
    testWidgets('ticking B on a layout card puts B in its projects, saved', (tester) async {
      await tester.runAsync(boot);
      project('A', ['t1']);
      final b = project('B', ['t2']);
      final id = s.newLayout(LayoutPreset.leftRight);
      await tester.pumpWidget(wrap(SizedBox(
        width: 360,
        child: ListenableBuilder(
          listenable: s,
          builder: (context, _) => LayoutCard(state: s, layout: s.layoutsInOrder.single, index: 0),
        ),
      )));
      final m = find.byKey(Key('more-layout-$id'));
      await tester.tap(m);
      await tester.pump();
      await tester.tap(row(b));
      await tester.pump();
      // Its first project: it stays in 自由区 too.
      expect(s.layoutsInOrder.single.projects, [b.id, freeZoneTag]);
      await tester.tap(find.byKey(const Key('tag-row-free-zone')));
      await tester.pump();
      expect(s.layoutsInOrder.single.projects, [b.id]);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      await tester.runAsync(s.flushLayout);
      final s2 = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs());
      addTearDown(s2.dispose);
      expect(s2.layoutsInOrder.single.projects, [b.id]);
      await done(tester);
    });

    testWidgets('in A, 撤销 after unticking A on a layout puts A back in its place', (tester) async {
      await tester.runAsync(boot);
      final a = project('A', ['t1']);
      final b = project('B', ['t2']);
      final id = s.newLayout(LayoutPreset.leftRight);
      s.tagLayout(id, a.id, true);
      s.tagLayout(id, b.id, true);
      s.switchProject(a.id);
      await tester.pumpWidget(wrap(SizedBox(
        width: 360,
        child: Column(children: [
          ListenableBuilder(
            listenable: s,
            builder: (context, _) => LayoutCard(state: s, layout: s.layoutsInOrder.single, index: 0),
          ),
          ScopeToast(state: s),
        ]),
      )));
      await tester.tap(find.byKey(Key('more-layout-$id')));
      await tester.pump();
      await tester.tap(row(a));
      await tester.pump();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      expect(s.layoutsInOrder.single.projects, [b.id]);
      await tester.tap(find.byKey(const Key('toast-undo')));
      await tester.pump();
      expect(s.layoutsInOrder.single.projects, [a.id, b.id]);
      // Tapping 自由区 adds it beside A and B, and takes nothing off; again, and it goes.
      await tester.tap(find.byKey(Key('more-layout-$id')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('tag-row-free-zone')));
      await tester.pump();
      expect(s.layoutsInOrder.single.projects, [a.id, b.id, freeZoneTag]);
      expect(find.byKey(const Key('tag-on-free-zone')), findsOneWidget);
      await tester.tap(find.byKey(const Key('tag-row-free-zone')));
      await tester.pump();
      expect(s.layoutsInOrder.single.projects, [a.id, b.id]);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pump();
      expect(find.byKey(const Key('toast')), findsNothing);
      await tester.runAsync(s.flushLayout);
      await done(tester);
    });

    test('a layout made in project A is tagged A; in 全部 or 自由区 none', () async {
      await boot();
      final a = project('A', ['t1']);
      final inAll = s.newLayout(LayoutPreset.one);
      expect(s.layoutsInOrder.firstWhere((l) => l.id == inAll).projects, isEmpty);
      s.switchProject(a.id);
      final inA = s.newLayout(LayoutPreset.one);
      expect(s.layoutsInOrder.firstWhere((l) => l.id == inA).projects, [a.id]);
      expect(s.scopedLayouts.map((l) => l.id), contains(inA));
      s.switchFreeZone();
      final inFree = s.newLayout(LayoutPreset.one);
      expect(s.layoutsInOrder.firstWhere((l) => l.id == inFree).projects, isEmpty);
      await s.flushLayout();
    });
  });

  group('menu project section', () {
    ProjectTarget t3() => ProjectTarget.session(s, '111/t3', const AppRef('111', 't3', 't3'));
    Finder inMenu(Finder f) => find.descendant(of: find.byKey(const Key('card-menu')), matching: f);
    Finder anyRow() => find.byWidgetPredicate((w) => w.key is ValueKey<String> && (w.key! as ValueKey<String>).value.startsWith('tag-row-'));

    /// The window [width] wide: under 600 the menu is a sheet from the bottom.
    void window(WidgetTester tester, double width) {
      tester.view.physicalSize = Size(width, 700);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
    }

    Future<void> openMenu(WidgetTester tester, ProjectTarget target) async {
      unawaited(showCardMenu(tester.element(find.byType(SessionsTab)), const Offset(10, 10), CardMenu(projects: target)));
      await tester.pumpAndSettle();
    }

    Future<void> close(WidgetTester tester) async {
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('card-menu')), findsNothing);
    }

    testWidgets('either_or: 所有项目 hides the ticks and keeps them; 选中的项目 brings them back', (tester) async {
      window(tester, 360);
      final (a!, _) = await scoped(tester);
      await openMenu(tester, t3());
      expect(inMenu(find.byKey(const Key('menu-projects-title'))), findsOneWidget);
      expect(inMenu(find.text('显示在')), findsOneWidget);
      expect(inMenu(find.text('所有项目')), findsOneWidget);
      expect(inMenu(find.text('选中的项目')), findsOneWidget);
      expect(find.byKey(const Key('menu-chosen-on')), findsOneWidget);
      expect(find.byKey(const Key('menu-everywhere-on')), findsNothing);
      await tester.tap(row(a));
      await tester.pump();
      expect(tick(a), findsOneWidget);
      await tester.tap(find.byKey(const Key('menu-everywhere')));
      await tester.pump();
      expect(s.isEverywhere('111/t3'), isTrue);
      expect(find.byKey(const Key('menu-everywhere-on')), findsOneWidget);
      expect(find.byKey(const Key('menu-chosen-on')), findsNothing);
      expect(row(a), findsNothing);
      expect(find.byKey(const Key('tag-new')), findsNothing);
      expect(find.byKey(const Key('card-menu')), findsOneWidget, reason: 'a pick in the section keeps the menu');
      expect(s.projectsOf('111/t3').map((p) => p.id), [a.id]);
      await tester.tap(find.byKey(const Key('menu-chosen')));
      await tester.pump();
      expect(s.isEverywhere('111/t3'), isFalse);
      expect(tick(a), findsOneWidget);
      expect(s.projectsOf('111/t3').map((p) => p.id), [a.id]);
      await close(tester);
      await done(tester);
    });

    testWidgets('new_project_dialog: 新项目… asks for a name, makes it, ticks it; the menu and the scope stay',
        (tester) async {
      final (a!, _) = await scoped(tester);
      s.switchProject(a.id);
      await tester.pump();
      await openMenu(tester, t3());
      await tester.tap(find.byKey(const Key('tag-new')));
      await tester.pumpAndSettle();
      expect(find.byType(AlertDialog), findsOneWidget);
      expect(find.byKey(const Key('tag-new-name')), findsOneWidget);
      expect(find.text('新项目的名字'), findsOneWidget);
      // An empty name does not close it.
      await tester.tap(find.byKey(const Key('tag-new-ok')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('tag-new-name')), findsOneWidget);
      await tester.enterText(find.byKey(const Key('tag-new-name')), 'C');
      await tester.tap(find.byKey(const Key('tag-new-ok')));
      await tester.pumpAndSettle();
      expect(find.byType(AlertDialog), findsNothing);
      final c = s.projects.singleWhere((p) => p.name == 'C');
      expect(s.projectsOf('111/t3').map((p) => p.id), [c.id]);
      expect(tick(c), findsOneWidget);
      expect(find.byKey(const Key('card-menu')), findsOneWidget);
      expect(s.scope, Scope.project(a.id));
      // 取消 makes nothing; Enter makes it as 建立 does.
      await tester.tap(find.byKey(const Key('tag-new')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('tag-new-name')), 'X');
      await tester.tap(find.byKey(const Key('tag-new-cancel')));
      await tester.pumpAndSettle();
      expect(s.projects.where((p) => p.name == 'X'), isEmpty);
      await tester.tap(find.byKey(const Key('tag-new')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('tag-new-name')), 'D');
      await tester.testTextInput.receiveAction(TextInputAction.done);
      await tester.pumpAndSettle();
      final d = s.projects.singleWhere((p) => p.name == 'D');
      expect(s.projectsOf('111/t3').map((p) => p.id), [c.id, d.id]);
      await close(tester);
      await done(tester);
    });

    testWidgets('more_than_six_collapses: 7 projects fold into 「显示在 ▸」; a sheet turns a page, a window opens beside',
        (tester) async {
      window(tester, 360);
      final (a!, _) = await scoped(tester);
      for (final n in ['C', 'D', 'E', 'F']) {
        project(n, []);
      }
      await tester.pump();
      // Six: listed in the menu.
      await openMenu(tester, t3());
      expect(find.byKey(const Key('menu-projects-more')), findsNothing);
      expect(anyRow(), findsNWidgets(7), reason: 'six projects and 自由区');
      await close(tester);
      project('G', []);
      await tester.pump();
      await openMenu(tester, t3());
      final more = find.byKey(const Key('menu-projects-more'));
      expect(more, findsOneWidget);
      expect(find.descendant(of: more, matching: find.text('显示在 ▸')), findsOneWidget);
      expect(tester.widget<Text>(find.byKey(const Key('menu-projects-summary'))).data, '自由区');
      expect(anyRow(), findsNothing);
      expect(find.byKey(const Key('menu-everywhere')), findsNothing);
      // A sheet: the next page in it, a back arrow on top.
      await tester.tap(more);
      await tester.pumpAndSettle();
      expect(anyRow(), findsNWidgets(8));
      expect(more, findsNothing);
      final back = find.byTooltip(MaterialLocalizations.of(tester.element(anyRow().first)).backButtonTooltip);
      expect(back, findsOneWidget);
      await tester.tap(row(a));
      await tester.pump();
      expect(tick(a), findsOneWidget, reason: 'a tick keeps the page');
      await tester.tap(back);
      await tester.pumpAndSettle();
      expect(more, findsOneWidget);
      expect(tester.widget<Text>(find.byKey(const Key('menu-projects-summary'))).data, 'A');
      await close(tester);

      // A wide window: the right arrow opens it beside the row, the left arrow goes back; a tap opens it too.
      window(tester, 1000);
      await tester.pump();
      await openMenu(tester, t3());
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
      await tester.pumpAndSettle();
      expect(anyRow(), findsNWidgets(8));
      expect(more, findsOneWidget, reason: 'the menu stays under it');
      expect(tester.getTopLeft(row(a)).dx, greaterThanOrEqualTo(tester.getTopRight(more).dx - 1));
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
      await tester.pumpAndSettle();
      expect(anyRow(), findsNothing);
      expect(more, findsOneWidget);
      await tester.tap(more);
      await tester.pumpAndSettle();
      expect(anyRow(), findsNWidgets(8));
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowLeft);
      await tester.pumpAndSettle();
      expect(anyRow(), findsNothing);
      await close(tester);
      await done(tester);
    });

    test('summary_words: 所有项目, 自由区, the one project, N 个项目; a device in neither: 没选项目', () async {
      await boot();
      final a = project('A', []);
      final b = project('B', []);
      expect(projectsSummary([a.id, allProjectsTag], s.projects), '所有项目');
      expect(projectsSummary([], s.projects), '自由区');
      expect(projectsSummary(['gone'], s.projects), '自由区');
      expect(projectsSummary([a.id, freeZoneTag], s.projects), 'A');
      expect(projectsSummary([a.id, b.id], s.projects), '2 个项目');
      // A device's 自由区 is a tick of its own: in no project and not ticked, it is in neither.
      expect(projectsSummary([], s.projects, freeOn: () => false), '没选项目');
      expect(projectsSummary([freeZoneTag], s.projects, freeOn: () => true), '自由区');
      expect(projectsSummary([a.id], s.projects, freeOn: () => false), 'A');
    });

    testWidgets('back_to_chosen_leaves_scope_with_undo: 选中的项目 takes it out of A; 撤销 puts 所有项目 back',
        (tester) async {
      window(tester, 360);
      final (a!, _) = await scoped(tester);
      s.switchProject(a.id);
      s.setEverywhere('111/t3', true);
      await tester.pump();
      expect(card('session', 't3'), findsOneWidget);
      await openMenu(tester, t3());
      expect(find.byKey(const Key('menu-everywhere-on')), findsOneWidget);
      await tester.tap(find.byKey(const Key('menu-chosen')));
      await tester.pump();
      expect(s.isEverywhere('111/t3'), isFalse);
      expect(card('session', 't3'), findsOneWidget, reason: 'it moves only once the menu closes');
      await close(tester);
      expect(card('session', 't3'), findsNothing);
      expect(s.toast?.text, 't3 已移出 A');
      expect(find.byKey(const Key('toast')), findsOneWidget);
      await tester.tap(find.byKey(const Key('toast-undo')));
      await tester.pump();
      expect(s.isEverywhere('111/t3'), isTrue);
      expect(card('session', 't3'), findsOneWidget);
      await done(tester);
    });

    testWidgets('device_target: its own 自由区 tick, its own 所有项目; no toast', (tester) async {
      final (a!, _) = await scoped(tester);
      s.switchProject(a.id);
      await tester.pump();
      await openMenu(tester, ProjectTarget.device(s, '222'));
      expect(find.byKey(const Key('tag-on-free-zone')), findsNothing, reason: 'no project does not put a device in 自由区');
      await tester.tap(find.byKey(const Key('tag-row-free-zone')));
      await tester.pump();
      expect(s.deviceInFreeZone('222'), isTrue);
      expect(find.byKey(const Key('tag-on-free-zone')), findsOneWidget);
      await tester.tap(row(a));
      await tester.pump();
      expect(s.projectsOfDevice('222'), [a.id]);
      await tester.tap(find.byKey(const Key('tag-row-free-zone')));
      await tester.pump();
      expect(s.deviceInFreeZone('222'), isFalse);
      await tester.tap(find.byKey(const Key('menu-everywhere')));
      await tester.pump();
      expect(s.deviceEverywhere('222'), isTrue);
      expect(row(a), findsNothing);
      await tester.tap(find.byKey(const Key('menu-chosen')));
      await tester.pump();
      expect(s.deviceEverywhere('222'), isFalse);
      expect(tick(a), findsOneWidget);
      await tester.tap(row(a));
      await tester.pump();
      expect(s.projectsOfDevice('222'), isEmpty);
      await close(tester);
      expect(s.toast, isNull, reason: 'a device column says nothing as it leaves (as before)');
      await done(tester);
    });

    testWidgets('device_untick_leaves_scope_no_undo: unticking A on a device column in A shows no 撤销 (F1)',
        (tester) async {
      final (a!, _) = await scoped(tester);
      s.tagDevice('111', a.id, true);
      s.switchProject(a.id);
      await tester.pump();
      await openMenu(tester, ProjectTarget.device(s, '111'));
      expect(tick(a), findsOneWidget);
      await tester.tap(row(a));
      await tester.pump();
      expect(s.projectsOfDevice('111'), isEmpty);
      await close(tester);
      await tester.pump();
      expect(s.toast, isNull);
      expect(find.byKey(const Key('toast')), findsNothing);
      expect(find.text('撤销'), findsNothing);
      await done(tester);
    });

    testWidgets('a layout deleted from its menu in A: no 已移出 toast', (tester) async {
      final (a!, _) = await scoped(tester);
      s.switchProject(a.id);
      final id = s.newLayout(LayoutPreset.one);
      expect(s.layoutsInOrder.single.projects, [a.id]);
      await tester.pump();
      unawaited(showCardMenu(
        tester.element(find.byType(SessionsTab)),
        const Offset(10, 10),
        CardMenu(
          projects: ProjectTarget.layout(s, id),
          destructive: [
            CardMenuAction(key: const Key('delete'), label: '删除…', onPick: (_, _) async => s.deleteLayout(id)),
          ],
        ),
      ));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('delete')));
      await tester.pumpAndSettle();
      expect(s.layoutsInOrder, isEmpty);
      expect(s.toast, isNull);
      await tester.runAsync(s.flushLayout);
      await done(tester);
    });

    testWidgets('a layout: 所有项目 is its tag', (tester) async {
      await scoped(tester);
      final id = s.newLayout(LayoutPreset.one);
      await openMenu(tester, ProjectTarget.layout(s, id));
      await tester.tap(find.byKey(const Key('menu-everywhere')));
      await tester.pump();
      expect(s.layoutsInOrder.single.projects, [allProjectsTag]);
      expect(s.isEverywhere('layout:$id'), isTrue);
      await close(tester);
      await tester.runAsync(s.flushLayout);
      await done(tester);
    });
  });

  group('MainState', () {
    test('tagSession adds and removes membership', () async {
      await boot();
      final a = project('A', []);
      s.tagSession('111/t3', const AppRef('111', 't3', 't3'), a.id, true);
      expect(s.tagsOfSession('111/t3'), [a.id]);
      s.tagSession('111/t3', const AppRef('111', 't3', 't3'), a.id, false);
      expect(s.tagsOfSession('111/t3'), isEmpty);
    });

    test('tagLayout adds once and removes; an unknown project or layout changes nothing', () async {
      await boot();
      final a = project('A', []);
      final id = s.newLayout(LayoutPreset.one);
      s.tagLayout(id, a.id, true);
      s.tagLayout(id, a.id, true);
      expect(s.layoutsInOrder.single.projects, [a.id]);
      s.tagLayout(id, 'nope', true);
      s.tagLayout('nope', a.id, true);
      expect(s.layoutsInOrder.single.projects, [a.id]);
      s.tagLayout(id, a.id, false);
      expect(s.layoutsInOrder.single.projects, isEmpty);
      await s.flushLayout();
    });

    test('createAndTag makes the project and tags the card, no scope change; an empty name does nothing', () async {
      await boot();
      final a = project('A', ['t1']);
      s.switchProject(a.id);
      expect(s.createAndTag('  ', sessionKey: '111/t3', app: const AppRef('111', 't3', 't3')), isNull);
      expect(s.projects, hasLength(1));
      final c = s.createAndTag('C', sessionKey: '111/t3', app: const AppRef('111', 't3', 't3'))!;
      expect(s.tagsOfSession('111/t3'), [c]);
      final id = s.newLayout(LayoutPreset.one);
      final d = s.createAndTag('D', layoutId: id)!;
      expect(s.layoutsInOrder.single.projects, [a.id, d]);
      expect(s.scope, Scope.project(a.id));
      await s.flushLayout();
    });

    test('a held card stays where it was in every split until it is released', () async {
      await boot();
      final a = project('A', ['t1']);
      s.switchProject(a.id);
      s.holdInScope('111/t1');
      s.holdInScope('111/t3');
      s.tagSession('111/t1', const AppRef('111', 't1', 't1'), a.id, false);
      s.tagSession('111/t3', const AppRef('111', 't3', 't3'), a.id, true);
      List<String> inside() => [for (final g in s.groups) for (final e in g.entries) e.key];
      List<String> outside() => [for (final e in s.outsideEntries) e.key];
      expect(inside(), contains('111/t1'));
      expect(inside(), isNot(contains('111/t3')));
      expect(outside(), contains('111/t3'));
      expect([for (final e in s.splitByScope(s.listed, (e) => e.key).inside) e.key], contains('111/t1'));
      s.releaseHold('111/t1');
      s.releaseHold('111/t3');
      expect(outside(), contains('111/t1'));
      expect(inside(), contains('111/t3'));

      final id = s.newLayout(LayoutPreset.one);
      expect(s.scopedLayouts.map((l) => l.id), [id]);
      s.holdInScope('layout:$id');
      s.tagLayout(id, a.id, false);
      expect(s.scopedLayouts.map((l) => l.id), [id]);
      expect(s.outsideLayouts, isEmpty);
      s.releaseHold('layout:$id');
      expect(s.outsideLayouts.map((l) => l.id), [id]);
      await s.flushLayout();
    });

    testWidgets('the toast goes after 5 seconds; undo runs once and clears it', (tester) async {
      await tester.runAsync(boot);
      var undone = 0;
      s.showToast('t1 已移出 A', () => undone++);
      expect(s.toast!.text, 't1 已移出 A');
      await tester.pump(const Duration(seconds: 4));
      expect(s.toast, isNotNull);
      await tester.pump(const Duration(seconds: 2));
      expect(s.toast, isNull);
      s.showToast('t1 已移出 A', () => undone++);
      s.toast!.undo();
      expect(undone, 1);
      expect(s.toast, isNull);
    });
  });
}
