// The side panel's 会话 tab: the 别处开着 group lists sessions other apps have open (rapp-state P3).
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/session_model.dart' show Grouping;
import 'package:rapp/ui/sessions_tab.dart';
import 'package:rapp/ui/tab_chip.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late MainState s;
  late FakeStateSync sync;
  late Directory tmp;
  var sid = 0;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('sessions_tab_test');
    sid = 0;
  });
  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
    });
    await tester.pump();
  }

  /// m1 (mini) online, nothing open, in an app whose own fingerprint is `appA`; [desks] from the state service.
  Future<void> boot(WidgetTester tester, List<Map<String, Object?>> desks, {StateStatus status = StateStatus.connected}) async {
    t = FakeTransport();
    t.onSend = (m) {
      switch (m['cmd']) {
        case 'hosts':
          t.emit({
            'event': 'hosts',
            'req': m['req'],
            'me': 'appA',
            'name': 'Mac',
            'hosts': [
              {'id': 'm1', 'name': 'mini', 'fp': 'devM'},
            ],
          });
        case 'apps':
          t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
        case 'open':
          t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req']});
      }
    };
    sync = FakeStateSync(tmp.path)
      ..status = status
      ..desks = desks;
    s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync);
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
    });
    await tester.pumpWidget(wrap(SizedBox(width: 360, height: 700, child: SessionsTab(state: s))));
    await settle(tester);
  }

  final macDesk = {
    'fp': 'appB',
    'device': 'Mac',
    'at': 200,
    'sessions': [
      {'id': 'm1', 'app': 'com.x', 'name': 'X'},
    ],
  };

  testWidgets('别处开着 lists a session open on another app and opens it on tap, never by itself', (tester) async {
    await boot(tester, [macDesk]);
    expect(find.text('别处开着'), findsOneWidget);
    final card = find.byKey(const Key('elsewhere-m1/com.x'));
    expect(card, findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('X')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.textContaining('mini · 在 Mac 上开着')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('打开')), findsOneWidget);
    // the device it runs on stays ahead of where it is open; 没有打开 gives way
    expect(find.descendant(of: card, matching: find.textContaining('mini')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.textContaining('没有打开')), findsNothing);
    expect(t.sent.where((m) => m['cmd'] == 'open'), isEmpty);

    await tester.tap(card);
    await settle(tester);
    final open = t.sent.where((m) => m['cmd'] == 'open').single;
    expect((open['id'], open['app']), ('m1', 'com.x'));
    // open here now: it leaves 别处开着 for the open sessions
    expect(find.byKey(const Key('elsewhere-m1/com.x')), findsNothing);
    expect(find.byKey(const Key('session-m1/com.x')), findsOneWidget);
    expect(find.text('别处开着'), findsNothing);
  });

  testWidgets('盘点 is a fourth chip: no grouping is chosen with it, and a grouping leaves it', (tester) async {
    await boot(tester, const []);
    await tester.tap(find.byKey(const Key('group-inventory')));
    await settle(tester);
    expect(s.inventory, isTrue);
    for (final g in ['device', 'app', 'project']) {
      expect(tester.widget<TabChip>(find.byKey(Key('group-$g'))).selected, isFalse, reason: g);
    }
    expect(tester.widget<TabChip>(find.byKey(const Key('group-inventory'))).selected, isTrue);
    expect(find.byKey(const ValueKey('other-fold-list')), findsNothing);

    await tester.tap(find.byKey(const Key('group-device')));
    await settle(tester);
    expect(s.inventory, isFalse);
    expect(tester.widget<TabChip>(find.byKey(const Key('group-device'))).selected, isTrue);
    expect(tester.widget<TabChip>(find.byKey(const Key('group-inventory'))).selected, isFalse);
    expect(find.byKey(const ValueKey('other-fold-list')), findsOneWidget);
  });

  testWidgets('no service, no 别处开着', (tester) async {
    await boot(tester, [macDesk], status: StateStatus.unreachable);
    expect(find.text('别处开着'), findsNothing);
    expect(find.byKey(const Key('elsewhere-m1/com.x')), findsNothing);
  });

  group('terminals opened by a command', () {
    Finder card(String name) => find.byKey(Key('session-m1/term:pty:$name'));

    /// a-kid, boss and c open on mini, a-kid opened by [by].
    Future<void> opened(WidgetTester tester, TermBy? by) async {
      await boot(tester, const []);
      s.hub!.termLists['m1'] = TermList('m1', terms: [
        for (final n in ['a-kid', 'boss', 'c'])
          TermRow('term:pty:$n', n, 'zsh', null, 1, 0, 1, false, false, by: n == 'a-kid' ? by : null),
      ]);
      await tester.runAsync(() async {
        for (final (i, n) in ['a-kid', 'boss', 'c'].indexed) {
          t.emit({'event': 'opened', 'sid': i + 1, 'id': 'm1', 'app': 'term:pty:$n', 'path': 'lan'});
        }
        await flush();
      });
      await settle(tester);
    }

    const boss = TermBy('m1', 'term:pty:boss', 'boss');

    testWidgets('one is right under the terminal that opened it, 16 further in; without by, by name as before',
        (tester) async {
      await opened(tester, null);
      Rect at(String n) => tester.getRect(card(n));
      final left = at('boss').left, top = at('a-kid').top;
      void follows(String n, String above) => expect(at(n).top, moreOrLessEquals(at(above).bottom + 6), reason: n);
      follows('boss', 'a-kid');
      follows('c', 'boss');
      expect((at('a-kid').left, at('c').left), (left, left));
      s.hub!.termLists['m1'] = TermList('m1', terms: [
        for (final r in s.hub!.termLists['m1']!.terms)
          TermRow(r.id, r.name, 'zsh', null, 1, 0, 1, false, false, by: r.name == 'a-kid' ? boss : null),
      ]);
      s.hub!.notifyListeners();
      await tester.pump();
      expect(at('boss').top, moreOrLessEquals(top));
      follows('a-kid', 'boss');
      follows('c', 'a-kid');
      expect((at('boss').left, at('a-kid').left, at('c').left), (left, left + 16, left));
      expect(find.textContaining(RegExp('由 .+ 开的')), findsNothing);
    });

    testWidgets('by project, only within the group; a group without its parent has the words', (tester) async {
      await opened(tester, boss);
      final a = s.createProject('A')!, b = s.createProject('B')!;
      for (final n in ['a-kid', 'boss']) {
        s.addMember(a.id, AppRef('m1', 'term:pty:$n', n));
      }
      s.addMember(b.id, const AppRef('m1', 'term:pty:a-kid', 'a-kid'));
      s.setGrouping(Grouping.project);
      await tester.pump();
      final kid = card('a-kid');
      expect(kid, findsNWidgets(2));
      final parent = tester.getRect(card('boss'));
      final at = [for (var i = 0; i < 2; i++) tester.getRect(kid.at(i))];
      expect(at.singleWhere((r) => r.left == parent.left + 16).top, moreOrLessEquals(parent.bottom + 6));
      final alone = find.ancestor(of: find.textContaining('由 boss 开的'), matching: kid);
      expect(alone, findsOneWidget);
      expect(tester.getTopLeft(alone).dx, parent.left);
      await tester.pump(const Duration(seconds: 10));
    });
  });

  group('scope', () {
    /// A: t1, claude; B: t2, claude; t3 in no project; all four open on mini (111), in 全部.
    Future<(Project, Project)> scoped(WidgetTester tester) async {
      t = FakeTransport();
      final hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini'},
        ],
      });
      await tester.runAsync(flush);
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
      await tester.runAsync(() async {
        for (final (i, b) in ['t1', 't2', 't3', 'claude'].indexed) {
          t.emit({'event': 'opened', 'sid': i + 1, 'id': '111', 'app': b, 'path': 'lan'});
        }
        await flush();
      });
      Project project(String name, List<String> bundles) {
        final p = s.createProject(name)!;
        for (final b in bundles) {
          s.addMember(p.id, AppRef('111', b, b));
        }
        return p;
      }

      final a = project('A', ['t1', 'claude']);
      final b = project('B', ['t2', 'claude']);
      await tester.pumpWidget(wrap(SizedBox(width: 360, height: 700, child: SessionsTab(state: s))));
      await tester.pump();
      return (a, b);
    }

    /// Lets the position saves and the cue run out before the test ends.
    Future<void> done(WidgetTester tester) => tester.pump(const Duration(seconds: 10));

    Finder card(String prefix, String app) => find.byKey(Key('$prefix-111/$app'));

    testWidgets('in A only A\'s sessions show; the rest fold into 其他 N, and opening one goes to its project',
        (tester) async {
      final (a, b) = await scoped(tester);
      s.switchProject(a.id);
      await tester.pump();
      expect(card('session', 't1'), findsOneWidget);
      expect(card('session', 'claude'), findsOneWidget);
      expect(card('session', 't2'), findsNothing);
      expect(card('session', 't3'), findsNothing);
      // Only A's group: the shared Claude is not listed again under B.
      expect(find.byKey(Key('group-${b.id}')), findsNothing);
      expect(find.text('其他 2'), findsOneWidget);
      expect(card('other', 't2'), findsNothing);
      await tester.tap(find.byKey(const Key('other-fold')));
      await tester.pump();
      expect(card('other', 't2'), findsOneWidget);
      expect(card('other', 't3'), findsOneWidget);
      await tester.tap(card('other', 't2'));
      await tester.pump();
      expect(s.scope, Scope.project(b.id));
      expect(s.currentKey, '111/t2');
      expect(card('session', 't2'), findsOneWidget);
      // B's outside: t1 and t3; folded again after the switch.
      expect(find.text('其他 2'), findsOneWidget);
      expect(card('other', 't1'), findsNothing);
      await done(tester);
    });

    testWidgets('全部 lists everything as before, with no 其他', (tester) async {
      await scoped(tester);
      expect(s.scope, const Scope.all());
      expect(find.byKey(const Key('other-fold')), findsNothing);
      expect(find.byType(SessionBlock), findsNWidgets(4));
      await done(tester);
    });

    testWidgets('a scope switch folds 其他 again', (tester) async {
      final (a, b) = await scoped(tester);
      s.switchProject(a.id);
      await tester.pump();
      await tester.tap(find.byKey(const Key('other-fold')));
      await tester.pump();
      expect(card('other', 't3'), findsOneWidget);
      s.switchProject(b.id);
      await tester.pump();
      s.switchProject(a.id);
      await tester.pump();
      expect(find.text('其他 2'), findsOneWidget);
      expect(card('other', 't3'), findsNothing);
      await done(tester);
    });

    testWidgets('其他 stays open while sessions in the scope come and go', (tester) async {
      final (a, _) = await scoped(tester);
      s.switchProject(a.id);
      await tester.pump();
      await tester.tap(find.byKey(const Key('other-fold')));
      await tester.pump();
      expect(card('other', 't3'), findsOneWidget);
      s.addMember(a.id, const AppRef('111', 't4', 't4'));
      await tester.runAsync(() async {
        t.emit({'event': 'opened', 'sid': 5, 'id': '111', 'app': 't4', 'path': 'lan'});
        await flush();
      });
      await tester.pump();
      expect(card('session', 't4'), findsOneWidget);
      expect(card('other', 't3'), findsOneWidget);
      await done(tester);
    });

    testWidgets('something waiting outside puts a dot on 其他', (tester) async {
      final (a, _) = await scoped(tester);
      s.switchProject(a.id);
      await tester.pump();
      expect(find.byKey(const Key('other-fold-dot')), findsNothing);
      s.hub!.termLists['111'] = TermList('111', terms: [
        TermRow('t2', 't2', 'claude', null, 1, 0, 0, false, false, ps: const TermPs('blocked', seq: 1)),
      ]);
      s.hub!.notifyListeners();
      await tester.pump();
      expect(find.byKey(const Key('other-fold-dot')), findsOneWidget);
      await done(tester);
    });

    testWidgets('自由区 shows t3; the project members fold into 其他', (tester) async {
      await scoped(tester);
      s.switchFreeZone();
      await tester.pump();
      expect(card('session', 't3'), findsOneWidget);
      expect(card('session', 't1'), findsNothing);
      expect(find.text('其他 3'), findsOneWidget);
      await done(tester);
    });
  });
}
