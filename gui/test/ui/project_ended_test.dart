// SF-261218-04: a project's ended terminals stand as no cards. The column ends in one grey line 「已结束 N 个」 that opens
// the project's own 恢复终端 list (接回, 清掉, 全部清掉); the side panel and the switcher list none of them. A member whose
// terminal is gone stays (接回 brings it back into the project) until it is cleared or its device keeps no record of it.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_switcher.dart' show SessionList, sessionListGroups;
import 'package:rapp/ui/sessions_tab.dart' show SessionsTab;
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late MainState s;
  late Directory tmp;
  late WidgetTester tt;
  var sid = 0;
  final epoch = DateTime(2026, 12, 18, 9);

  /// m1's live terminals: id → name.
  var rows = <String, String>{};

  /// The keys m1 keeps a record of (ended, not live): what ended_terms answers.
  var records = <String>{};

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('project_ended_test');
    sid = 0;
    rows = {};
    records = {};
  });
  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() async {
      for (var i = 0; i < 12; i++) {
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
          for (final MapEntry(key: id, value: name) in rows.entries)
            {
              'id': id,
              'name': name,
              'command': 'zsh',
              'panes': 1,
              'attached': 0,
              'activity': 1,
              'dead': false,
              'shell': true,
            },
        ],
        'hosts': [
          {
            'host': null,
            'launchers': ['Terminal'],
            'records': {'parked': 0, 'ended': records.length},
          },
        ],
      };

  /// m1 on line; its terminal list answers from [rows], its ended terminals from [records]; resume, forget act on them
  /// as the device would.
  Future<void> boot(WidgetTester tester) async {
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
        case 'ended_terms':
          t.emit({
            'event': 'ended_terms',
            'req': m['req'],
            'id': m['id'],
            'rows': [
              if (m['parked'] != true)
                for (final k in records) {'key': k, 'name': k, 'how': 'ended', 'at': 1},
            ],
          });
        case 'resume_term':
          final key = '${m['term']}'.replaceFirst('term:pty:', '');
          records.remove(key);
          rows['term:pty:$key'] = key;
          t.emit({'event': 'term_resumed', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:$key', 'convo': 'id'});
        case 'forget_terms':
          t.emit({'event': 'terms_forgotten', 'req': m['req'], 'id': m['id']});
      }
    };
    s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => epoch);
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
    });
    await settle(tester);
  }

  /// The list comes again, as on a refresh, a reconnect or the device's service restarting.
  Future<void> refresh() async {
    await tt.runAsync(() => s.hub!.terms('m1'));
    await settle(tt);
  }

  Future<void> showOverview(WidgetTester tester) async {
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 1400, child: Overview(state: s))));
    await tester.pump();
  }

  /// Project P on m1: one terminal that runs (「rapp 主仓」) and ten that ended, each opened in P (so each a member), m1
  /// keeping a record of every one of them.
  Future<Project> tenEnded(WidgetTester tester) async {
    rows = {'term:pty:live': 'rapp'};
    records = {for (var i = 0; i < 10; i++) 'e$i'};
    await boot(tester);
    final p = s.createProject('P')!;
    s.addMember(p.id, const AppRef('m1', 'term:pty:live', 'rapp'));
    for (var i = 0; i < 10; i++) {
      s.addMember(p.id, AppRef('m1', 'term:pty:e$i', 'dir$i'));
    }
    s.switchProject(p.id);
    await refresh();
    return p;
  }

  final column = find.byKey(const Key('column-m1'));
  Finder endedCards() => find.descendant(
      of: column,
      matching: find.byWidgetPredicate(
          (w) => w.key is ValueKey<String> && RegExp(r'^block-m1/term:pty:e\d+$').hasMatch((w.key as ValueKey<String>).value)));

  Finder line(int n) => find.descendant(of: column, matching: find.text('已结束 $n 个'));
  List<String> memberKeys(Project p) => [for (final m in p.members) m.key];
  List<String> cmds(String cmd) => [for (final m in t.sent) if (m['cmd'] == cmd) '${m['keys'] ?? m['term']}'];

  Future<void> openList(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('column-m1-ended')));
    await settle(tester);
    await tester.pumpAndSettle();
  }

  testWidgets('repro: 10 ended members of the project stand as no cards on its column', (tester) async {
    await tenEnded(tester);
    await showOverview(tester);
    final ended = [for (final e in s.wallEntries) if (e.key.contains('term:pty:e')) e.key];
    expect(ended, isEmpty, reason: 'ended members on the wall');
    expect(endedCards().evaluate().length, 0, reason: 'ended member cards on the column');
  });

  testWidgets('10 ended: no cards, one line 已结束 10 个; 接回 one: its card is back, the line says 9', (tester) async {
    final p = await tenEnded(tester);
    await showOverview(tester);
    expect(endedCards().evaluate().length, 0);
    expect(find.byKey(const Key('block-m1/term:pty:live')), findsOneWidget);
    expect(line(10), findsOneWidget);
    expect(find.descendant(of: column, matching: find.textContaining('已结束')), findsOneWidget, reason: 'one line only');
    expect(find.descendant(of: column, matching: find.textContaining('已停止')), findsNothing);
    // The line comes after the running card.
    expect(tester.getTopLeft(line(10)).dy, greaterThan(tester.getTopLeft(find.byKey(const Key('block-m1/term:pty:live'))).dy));
    await openList(tester);
    expect(find.byKey(const Key('project-ended')), findsOneWidget);
    expect(find.textContaining('恢复终端 · P · mini'), findsOneWidget);
    for (var i = 0; i < 10; i++) {
      expect(find.byKey(Key('ended-row-term:pty:e$i')), findsOneWidget);
    }
    await tester.tap(find.byKey(const Key('ended-resume-term:pty:e3')));
    await settle(tester);
    await tester.pumpAndSettle();
    expect(cmds('resume_term'), ['term:pty:e3']);
    expect(find.byKey(const Key('ended-row-term:pty:e3')), findsNothing, reason: 'it left the list');
    await tester.tap(find.byKey(const Key('ended-close')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('block-m1/term:pty:e3')), findsOneWidget, reason: '接回: its card is back');
    expect(memberKeys(p), contains('m1/term:pty:e3'), reason: 'still in the project');
    expect(line(9), findsOneWidget);
    expect(line(10), findsNothing);
    expect(endedCards().evaluate().length, 1, reason: 'only the one that runs again');
    // The open view's follow timer.
    await tester.pump(const Duration(seconds: 2));
  });

  testWidgets('全部清掉: the line goes, the members leave; switching projects and a reconnect bring nothing back', (
    tester,
  ) async {
    final p = await tenEnded(tester);
    final q = s.createProject('Q')!;
    await showOverview(tester);
    // Before: back and forth, and the list coming again, change nothing.
    s.switchProject(q.id);
    await tester.pump();
    expect(line(10), findsNothing);
    s.switchProject(p.id);
    await refresh();
    await tester.pump();
    expect(endedCards().evaluate().length, 0, reason: 'after switching back and a reconnect');
    expect(line(10), findsOneWidget);
    await openList(tester);
    await tester.tap(find.byKey(const Key('ended-forget-all')));
    await settle(tester);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('project-ended')), findsNothing, reason: 'nothing left: the list closed');
    expect(cmds('forget_terms').single, '[e0, e1, e2, e3, e4, e5, e6, e7, e8, e9]');
    expect(memberKeys(p), ['m1/term:pty:live'], reason: 'the ended members left the project');
    expect(find.descendant(of: column, matching: find.textContaining('已结束')), findsNothing);
    s.switchProject(q.id);
    await tester.pump();
    s.switchProject(p.id);
    await refresh();
    await tester.pump();
    expect(find.descendant(of: column, matching: find.textContaining('已结束')), findsNothing, reason: 'not back');
    expect(endedCards().evaluate().length, 0, reason: 'not back as cards either');
    expect(memberKeys(p), ['m1/term:pty:live']);
  });

  testWidgets('清掉 one: it leaves the list and the project, the line counts one less', (tester) async {
    final p = await tenEnded(tester);
    await showOverview(tester);
    await openList(tester);
    await tester.tap(find.byKey(const Key('ended-forget-term:pty:e0')));
    await settle(tester);
    await tester.pumpAndSettle();
    expect(cmds('forget_terms').single, '[e0]');
    expect(memberKeys(p), isNot(contains('m1/term:pty:e0')));
    expect(find.byKey(const Key('ended-row-term:pty:e0')), findsNothing);
    await tester.tap(find.byKey(const Key('ended-close')));
    await tester.pumpAndSettle();
    expect(line(9), findsOneWidget);
  });

  testWidgets('after the update: members whose record is gone leave by themselves; those with one stay', (tester) async {
    // As an earlier version left them: ten members, only five of which the device still keeps a record of.
    rows = {'term:pty:live': 'rapp'};
    records = {for (var i = 0; i < 5; i++) 'e$i'};
    await boot(tester);
    final p = s.createProject('P')!;
    s.addMember(p.id, const AppRef('m1', 'term:pty:live', 'rapp'));
    for (var i = 0; i < 10; i++) {
      s.addMember(p.id, AppRef('m1', 'term:pty:e$i', 'dir$i'));
    }
    s.switchProject(p.id);
    // The first load of this run: the list comes, and the check with it.
    await refresh();
    expect(memberKeys(p), [
      'm1/term:pty:live',
      for (var i = 0; i < 5; i++) 'm1/term:pty:e$i',
    ]);
    await showOverview(tester);
    expect(line(5), findsOneWidget);
    expect(endedCards().evaluate().length, 0);
  });

  testWidgets('a device that keeps no records: its ended members leave by themselves (nothing to 接回)', (tester) async {
    rows = {'term:pty:live': 'rapp'};
    await boot(tester);
    // No records tally on its own row: an old device, or Windows.
    final onSend = t.onSend!;
    t.onSend = (m) {
      if (m['cmd'] == 'terms') {
        final e = termsEvent(m['req']);
        (e['hosts'] as List).first.remove('records');
        t.emit(e);
        return;
      }
      onSend(m);
    };
    final p = s.createProject('P')!;
    s.addMember(p.id, const AppRef('m1', 'term:pty:live', 'rapp'));
    s.addMember(p.id, const AppRef('m1', 'term:pty:e0', 'dir0'));
    s.switchProject(p.id);
    await refresh();
    expect(memberKeys(p), ['m1/term:pty:live']);
    expect(cmds('ended_terms'), isEmpty, reason: 'nothing to ask it');
  });

  testWidgets('the side panel and the switcher list no ended member, and have no 已结束 line', (tester) async {
    await tenEnded(tester);
    final inGroups = [for (final g in s.groups) for (final e in g.entries) e.key];
    expect(inGroups.where((k) => k.contains('term:pty:e')), isEmpty);
    final inSwitcher = [for (final g in sessionListGroups(s)) for (final e in g.entries) e.key];
    expect(inSwitcher.where((k) => k.contains('term:pty:e')), isEmpty);
    await tester.pumpWidget(wrap(SizedBox(width: 360, height: 1000, child: SessionsTab(state: s))));
    await tester.pump();
    expect(find.byWidgetPredicate((w) => '${w.key}'.contains('term:pty:e')), findsNothing, reason: 'side panel');
    expect(find.textContaining('已结束'), findsNothing, reason: 'side panel');
    expect(find.textContaining('已停止'), findsNothing, reason: 'side panel');
    await tester.pumpWidget(wrap(SizedBox(width: 360, height: 1000, child: Material(child: SessionList(s)))));
    await tester.pump();
    expect(find.byWidgetPredicate((w) => '${w.key}'.contains('term:pty:e')), findsNothing, reason: 'switcher');
    expect(find.textContaining('已结束'), findsNothing, reason: 'switcher');
    expect(find.textContaining('已停止'), findsNothing, reason: 'switcher');
  });

  testWidgets('自由区: its ended members are one line too', (tester) async {
    rows = {};
    records = {'f0', 'f1'};
    await boot(tester);
    final p = s.createProject('P')!;
    s.addMember(p.id, const AppRef('m1', 'term:pty:f0', 'a'));
    s.addMember(p.id, const AppRef('m1', 'term:pty:f1', 'b'));
    for (final m in p.members) {
      m.free = true;
    }
    s.switchFreeZone();
    await refresh();
    await showOverview(tester);
    expect(line(2), findsOneWidget);
    expect(endedCards().evaluate().length, 0);
  });
}
