// SF-261215-01: ended terminals do not stand as cards; pinned members stand once, after what is open; every card's
// 「⋯」 has 「退出」, which asks first while a program runs and takes the card, the device's terminal and its records away.
import 'dart:io';

import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_model.dart';
import 'package:rapp/ui/workspace_store.dart';
import 'package:rapp/ui/card_detail.dart' show CardDetail;
import 'package:rapp/ui/card_lines.dart' show cardLines;
import 'package:rapp/ui/card_menu.dart' show cardMenuGroups;
import 'package:rapp/ui/host_card_menu.dart' show hostCardMenu, hostQuitQuestion;

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late MainState s;
  late Directory tmp;
  late WidgetTester tt;
  var sid = 0;
  final epoch = DateTime(2026, 12, 15, 9);

  /// m1's terminals as its list says: id → (name, state of its program; null: idle shell; 'dead': listed dead).
  var rows = <String, (String, String?)>{};
  var labels = <String, Map<String, String>>{};

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('card_quit_test');
    sid = 0;
    rows = {};
    labels = {};
  });
  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() async {
      for (var i = 0; i < 10; i++) {
        await flush();
      }
    });
    await tester.pump();
  }

  Map<String, dynamic> termsEvent(Object? req) => {
        'event': 'terms',
        'req': req,
        'id': 'm1',
        'terms': [
          for (final MapEntry(key: id, value: (name, st)) in rows.entries)
            {
              'id': id,
              'name': name,
              'command': 'zsh',
              'panes': 1,
              'attached': 0,
              'activity': 1,
              'dead': st == 'dead',
              'shell': st == null,
              if (st != null && st != 'dead') 'fg': 'claude',
              if (st != null && st != 'dead') 'ps': {'state': st, 'msg': '改 overview'},
            },
        ],
        'hosts': [
          {
            'host': null,
            'launchers': ['Terminal'],
          },
        ],
      };

  /// m1 on line; its terminal list and label table answer from [rows] and [labels], and end / forget / reset act on them
  /// as the device would.
  Future<void> boot(WidgetTester tester, {List<String> apps = const []}) async {
    tt = tester;
    tester.view.physicalSize = const Size(1194, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    t = FakeTransport();
    t.onSend = (m) {
      switch (m['cmd']) {
        case 'hosts':
          t.emit({
            'event': 'hosts',
            'req': m['req'],
            'hosts': [
              {'id': 'm1', 'name': 'mini'},
            ],
          });
        case 'apps':
          t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
        case 'open':
          t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req']});
        case 'terms':
          t.emit(termsEvent(m['req']));
        case 'end_term':
          rows.remove(m['term']);
          t.emit({'event': 'term_ended', 'req': m['req'], 'id': m['id'], 'term': m['term']});
        case 'forget_terms':
          t.emit({'event': 'terms_forgotten', 'req': m['req'], 'id': m['id']});
        case 'reset_label':
          labels.remove(m['app']);
          t.emit({'event': 'label_reset', 'req': m['req'], 'id': m['id'], 'rev': 9});
          t.emit({'event': 'labels', 'id': 'm1', 'rev': 9, 'labels': labels});
      }
    };
    s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => epoch);
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
      for (final a in apps) {
        s.openOrSwitch('m1', a, a);
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      }
      await s.hub!.terms('m1');
    });
    t.emit({'event': 'labels', 'id': 'm1', 'rev': 1, 'labels': labels});
    await settle(tester);
  }

  /// The list comes again, as on a refresh, a reconnect or the device's service restarting.
  Future<void> refresh() async {
    await tt.runAsync(() => s.hub!.terms('m1'));
    t.emit({'event': 'labels', 'id': 'm1', 'rev': 2, 'labels': labels});
    await settle(tt);
  }

  Future<void> showOverview(WidgetTester tester) async {
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 1400, child: Overview(state: s))));
    await tester.pump();
  }

  /// The screenshot of 2026-12-15: five labelled terminals gone (two called 「~」), one listed dead (it exited by
  /// itself), and one that works.
  void screenshotState() {
    rows = {
      'term:pty:live': ('rapp', 'working'),
      'term:pty:crashed': ('~', 'dead'),
    };
    labels = {
      'term:pty:live': {'title': 'rapp 主仓', 'note': ''},
      'term:pty:g1': {'title': '~', 'note': ''},
      'term:pty:g2': {'title': '~', 'note': ''},
      'term:pty:g3': {'title': 'agy', 'note': ''},
      'term:pty:g4': {'title': '~/git/rapp', 'note': ''},
      'term:pty:g5': {'title': '..ent/250068177', 'note': ''},
      'term:pty:crashed': {'title': '~', 'note': ''},
    };
  }

  group('ended terminals', () {
    testWidgets('repro: labelled terminals that are gone stand as no 已停止 cards, on every list and after a refresh', (
      tester,
    ) async {
      screenshotState();
      await boot(tester);
      await showOverview(tester);
      final stopped = find.descendant(of: find.byKey(const Key('column-m1')), matching: find.textContaining('已停止'));
      expect(stopped.evaluate().length, 0, reason: 'cards that say 已停止 on the column');
      expect(s.standbyEntries.where((e) => e.standby == Standby.stopped), isEmpty);
      expect(s.wallEntries.map((e) => e.key), ['m1/term:pty:live']);
      expect(find.byKey(const Key('block-m1/term:pty:live')), findsOneWidget);
      await refresh();
      await tester.pump();
      expect(stopped.evaluate().length, 0, reason: 'after the list came again');
      expect([for (final g in s.groups) for (final e in g.entries) e.key], ['m1/term:pty:live']);
    });
  });

  group('pinned members', () {
    /// Project P on m1 with [live] running members (idle shells) and three gone ones: two called 「~」, one 「agy」.
    Future<Project> pinned(WidgetTester tester, {required int live}) async {
      rows = {for (var i = 0; i < live; i++) 'term:pty:r$i': ('run$i', null)};
      await boot(tester);
      final p = s.createProject('P')!;
      for (var i = 0; i < live; i++) {
        s.addMember(p.id, AppRef('m1', 'term:pty:r$i', 'run$i'));
      }
      s.addMember(p.id, const AppRef('m1', 'term:pty:g1', '~'));
      s.addMember(p.id, const AppRef('m1', 'term:pty:g2', '~'));
      s.addMember(p.id, const AppRef('m1', 'term:pty:g3', 'agy'));
      s.switchProject(p.id);
      return p;
    }

    testWidgets('same directory and name stand once, after everything that runs', (tester) async {
      await pinned(tester, live: 2);
      final stopped = [for (final e in s.memberEntries) if (e.standby == Standby.stopped) e.key];
      expect(stopped, ['m1/term:pty:g1', 'm1/term:pty:g3'], reason: 'the second 「~」 is no second card');
      expect(s.wallEntries.map((e) => e.key),
          ['m1/term:pty:r0', 'm1/term:pty:r1', 'm1/term:pty:g1', 'm1/term:pty:g3']);
      expect([for (final g in s.groups) for (final e in g.entries) e.key].last, 'm1/term:pty:g3');
      await showOverview(tester);
      double y(String k) => tester.getTopLeft(find.byKey(Key('block-m1/$k'))).dy;
      expect(y('term:pty:r1') < y('term:pty:g1') && y('term:pty:g1') < y('term:pty:g3'), isTrue);
      expect(find.byKey(const Key('block-m1/term:pty:g2')), findsNothing);
      expect(find.byKey(const Key('column-m1-term-more')), findsNothing, reason: 'the column has room');
    });

    testWidgets('a full column folds the placeholders into 还有 N 个, never what runs', (tester) async {
      await pinned(tester, live: 6);
      await showOverview(tester);
      for (var i = 0; i < 6; i++) {
        expect(find.byKey(Key('block-m1/term:pty:r$i')), findsOneWidget);
      }
      expect(find.byKey(const Key('block-m1/term:pty:g1')), findsNothing);
      expect(find.text('还有 2 个'), findsOneWidget);
      await tester.tap(find.text('还有 2 个'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('block-m1/term:pty:g1')), findsOneWidget);
      expect(find.byKey(const Key('block-m1/term:pty:g3')), findsOneWidget);
      expect(tester.getTopLeft(find.byKey(const Key('block-m1/term:pty:g1'))).dy,
          greaterThan(tester.getTopLeft(find.byKey(const Key('block-m1/term:pty:r5'))).dy));
    });
  });

  group('退出', () {
    // A working card's line runs for ever: never pumpAndSettle.
    Future<void> pumps(WidgetTester tester) async {
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
    }

    Future<void> openMenu(WidgetTester tester, String key) async {
      await tester.tap(find.byKey(Key('block-$key')), buttons: kSecondaryButton);
      await pumps(tester);
    }

    Future<void> pickQuit(WidgetTester tester, String key) async {
      await openMenu(tester, key);
      expect(find.byKey(const Key('menu-quit')), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('menu-quit')), matching: find.text('退出')), findsOneWidget);
      await tester.tap(find.byKey(const Key('menu-quit')));
      await settle(tester);
      await pumps(tester);
    }

    List<String> cmds() => [for (final m in t.sent) '${m['cmd']}'];

    testWidgets('an idle terminal goes at once: its device ends it, 恢复终端 and its label forget it, gone after a refresh', (
      tester,
    ) async {
      rows = {'term:pty:idle': ('~/git/rapp', null)};
      labels = {
        'term:pty:idle': {'title': '旧窗口', 'note': ''},
      };
      await boot(tester);
      final p = s.createProject('P')!;
      s.addMember(p.id, const AppRef('m1', 'term:pty:idle', '~/git/rapp'));
      await showOverview(tester);
      expect(find.byKey(const Key('block-m1/term:pty:idle')), findsOneWidget);
      await pickQuit(tester, 'm1/term:pty:idle');
      expect(find.byKey(const Key('quit-dialog')), findsNothing, reason: 'nothing runs: no question');
      expect(t.sent.singleWhere((m) => m['cmd'] == 'end_term')['term'], 'term:pty:idle');
      expect(t.sent.singleWhere((m) => m['cmd'] == 'forget_terms')['keys'], ['idle']);
      expect(t.sent.singleWhere((m) => m['cmd'] == 'reset_label')['app'], 'term:pty:idle');
      expect(s.projects.single.members, isEmpty);
      await refresh();
      await pumps(tester);
      expect(find.byKey(const Key('block-m1/term:pty:idle')), findsNothing);
      s.switchProject(p.id);
      expect(s.wallEntries, isEmpty, reason: 'not as a member either');
    });

    testWidgets('a running one asks first; 取消 does nothing; 退出 ends it', (tester) async {
      screenshotState();
      await boot(tester);
      await showOverview(tester);
      await pickQuit(tester, 'm1/term:pty:live');
      expect(find.byKey(const Key('quit-dialog')), findsOneWidget);
      expect(find.text('rapp 主仓 还在运行（在干活：改 overview），退出会停掉它。'), findsOneWidget);
      await tester.tap(find.byKey(const Key('quit-cancel')));
      await settle(tester);
      await pumps(tester);
      expect(cmds().where((c) => c == 'end_term' || c == 'forget_terms' || c == 'reset_label'), isEmpty);
      expect(find.byKey(const Key('block-m1/term:pty:live')), findsOneWidget);

      await pickQuit(tester, 'm1/term:pty:live');
      await tester.tap(find.byKey(const Key('quit-ok')));
      await settle(tester);
      await pumps(tester);
      expect(t.sent.singleWhere((m) => m['cmd'] == 'end_term')['term'], 'term:pty:live');
      expect(rows.containsKey('term:pty:live'), isFalse, reason: 'the device ended it');
      await refresh();
      await pumps(tester);
      expect(find.byKey(const Key('block-m1/term:pty:live')), findsNothing);
      expect(s.wallEntries, isEmpty);
    });

    testWidgets('a placeholder only goes: no question, nothing to end', (tester) async {
      await boot(tester);
      final p = s.createProject('P')!;
      s.addMember(p.id, const AppRef('m1', 'term:pty:g1', '~'));
      s.switchProject(p.id);
      await showOverview(tester);
      expect(find.byKey(const Key('block-m1/term:pty:g1')), findsOneWidget);
      await pickQuit(tester, 'm1/term:pty:g1');
      expect(find.byKey(const Key('quit-dialog')), findsNothing);
      expect(cmds(), isNot(contains('end_term')));
      expect(t.sent.singleWhere((m) => m['cmd'] == 'forget_terms')['keys'], ['g1']);
      expect(s.projects.single.members, isEmpty);
      expect(find.byKey(const Key('block-m1/term:pty:g1')), findsNothing);
    });

    testWidgets('a stream stops here only: it says the app stays open there, and asks the device to quit nothing', (
      tester,
    ) async {
      await boot(tester, apps: ['com.x.Notes']);
      await showOverview(tester);
      final before = t.sent.length;
      await pickQuit(tester, 'm1/com.x.Notes');
      expect(find.byKey(const Key('quit-dialog')), findsOneWidget);
      expect(find.textContaining('mini 上的 com.x.Notes 不会退出'), findsOneWidget);
      await tester.tap(find.byKey(const Key('quit-ok')));
      await settle(tester);
      await pumps(tester);
      final after = [for (final m in t.sent.skip(before)) '${m['cmd']}'];
      expect(after, contains('close'), reason: 'its stream here is closed');
      expect(after.where((c) => !{'close', 'terms', 'apps', 'hosts'}.contains(c)), isEmpty,
          reason: 'nothing else goes to the device: its app is not quit');
    });

    testWidgets('the Host card has 退出 too, last, and always warns it stops patrolling', (tester) async {
      await boot(tester);
      final m = hostCardMenu(s, 'm1', detail: CardDetail(lines: cardLines(title: '森·太一', kind: null)));
      expect([for (final a in cardMenuGroups(m).danger) a.label], ['下岗…', '退出']);
      expect(cardMenuGroups(m).danger.last.key, const Key('menu-quit'));
      expect(hostQuitQuestion('森·太一'), contains('退出后不再巡检，要重新上岗才回来'));
    });
  });
}
