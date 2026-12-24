// 卡片分组 (card-groups spec 2026-12-11): each of a column's three fixed cards heads its group, one level in under it:
// the Host's crew under the Host card, the other text terminals under 终端, the other apps under 桌面.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart' show DisconnectedEvent;
import 'package:rapp/host_presence.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/overview_model.dart' show WallFilter;
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/workspace_store.dart' show AppRef;

import '../fakes.dart';
import 'helpers.dart';

/// Presence by hand.
class _State extends MainState {
  _State({required super.hub, required super.data, required super.prefs, super.port, super.monitor, super.clock});
  final presence = <String, HostPresence>{};

  @override
  HostPresence? hostPresenceOf(String deviceId) => presence[deviceId];
}

class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null);

  void setTerms(TermList l) {
    status = const ServiceStatus(id: 'L1', name: 'Studio', sessions: []);
    localTerms = l;
    notifyListeners();
  }
}

/// A terminal on [dev]; [by]: the one that opened it (on the same device); [activity]: the larger, the more recent.
TermRow _row(String id,
        {String dev = 'm1', String? by, bool host = false, int activity = 1, bool waiting = false, bool adopted = false}) =>
    TermRow('term:pty:$id', id, 'zsh', null, 1, 0, activity, false, false,
        hostAgent: host,
        adopted: adopted,
        by: by == null ? null : TermBy(dev, 'term:pty:$by', by),
        ps: waiting ? const TermPs('blocked', kind: 'permission', msg: 'ok?', since: 1, seq: 1) : null);

void main() {
  late FakeTransport t;
  late _State s;
  late _Mon m;
  late Directory tmp;
  late FakeSessionPort port;
  var sid = 0;
  var clockNow = DateTime(2026, 12, 11, 12);

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() => tmp = Directory.systemTemp.createTempSync('card_groups_test'));
  tearDown(() => tmp.deleteSync(recursive: true));

  /// m1 with [terms] listed (as standing cards), 桌面 among its apps, and [apps] (`id/app`) opened; its Host on.
  Future<void> boot(WidgetTester tester, {required List<TermRow> terms, List<String> apps = const [], bool host = true}) async {
    tester.view.physicalSize = const Size(1194, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    t = FakeTransport();
    sid = 0;
    t.onSend = (msg) {
      if (msg['cmd'] == 'hosts') {
        t.emit({
          'event': 'hosts', 'req': msg['req'],
          'hosts': [
            {'id': 'm1', 'name': 'mini'},
          ],
        });
      } else if (msg['cmd'] == 'apps') {
        t.emit({
          'event': 'apps', 'req': msg['req'], 'id': msg['id'], 'path': 'lan',
          'apps': [
            {'app': 'desktop:', 'name': '桌面'},
          ],
        });
      } else if (msg['cmd'] == 'open') {
        t.emit({'event': 'opened', 'sid': ++sid, 'id': msg['id'], 'app': msg['app'], 'path': 'lan', 'port': 5000 + sid, 'token': 'tk', 'req': msg['req']});
      }
    };
    m = _Mon();
    port = FakeSessionPort();
    clockNow = DateTime(2026, 12, 11, 12);
    s = _State(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), port: port, monitor: m, clock: () => clockNow);
    addTearDown(() {
      s.dispose();
      m.dispose();
    });
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
      s.prefs.termOpen['m1'] = 'text';
      s.hub!.termLists['m1'] = TermList('m1', hosts: const [TermHost(null, launchers: ['Terminal'])], terms: terms);
      for (final a in apps) {
        final p = a.split('/');
        s.openOrSwitch(p[0], p[1], p[1]);
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      }
    });
    if (host) s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 2400, child: Overview(state: s, monitor: m))));
    await tester.pump();
  }

  Finder slot(String id) => find.byKey(Key('host-slot-$id'));
  Finder block(String term) => find.byKey(Key('block-m1/term:pty:$term'));
  Finder app(String app) => find.byKey(Key('block-m1/$app'));
  Finder termCard() => find.byKey(const Key('ov-default-m1/terms:'));
  Finder deskCard() => find.byKey(const Key('ov-default-m1/desktop:'));
  Rect at(WidgetTester tester, Finder f) => tester.getRect(f);

  // The Host h; c1 it opened, c2 that c1 opened; p1 a person opened, p2 that p1 opened.
  List<TermRow> family() => [
        _row('h', host: true, activity: 5),
        _row('c1', by: 'h', activity: 4),
        _row('c2', by: 'c1', activity: 3),
        _row('p1', activity: 2),
        _row('p2', by: 'p1', activity: 1),
      ];

  testWidgets('groups_host_term_desk_in_order_one_level_in', (tester) async {
    await boot(tester, terms: family(), apps: ['m1/com.x.Safari']);
    expect(slot('m1'), findsOneWidget);
    final host = at(tester, slot('m1')), term = at(tester, termCard()), desk = at(tester, deskCard());
    // Top to bottom: Host, its crew, 终端, the terminals people opened, 桌面, the other apps.
    final order = [slot('m1'), block('c1'), block('c2'), termCard(), block('p1'), block('p2'), deskCard(), app('com.x.Safari')];
    final tops = [for (final f in order) at(tester, f).top];
    expect([...tops]..sort(), tops);
    // One level in under each card; what a crew or a terminal opened, one more (at most two in all).
    expect(at(tester, block('c1')).left, host.left + 16);
    expect(at(tester, block('c2')).left, host.left + 32);
    expect(at(tester, block('p1')).left, term.left + 16);
    expect(at(tester, block('p2')).left, term.left + 32);
    expect(at(tester, app('com.x.Safari')).left, desk.left + 16);
    expect((host.left, term.left), (desk.left, desk.left));
    // Groups 14 apart, cards in a group 8.
    expect(term.top, moreOrLessEquals(at(tester, block('c2')).bottom + 14));
    expect(desk.top, moreOrLessEquals(at(tester, block('p2')).bottom + 14));
    expect(at(tester, block('c1')).top, moreOrLessEquals(host.bottom + 8));
  });

  testWidgets('crew_under_host_without_opened_by_words', (tester) async {
    await boot(tester, terms: family());
    expect(find.textContaining(RegExp('由 .+ 开的')), findsNothing);
  });

  testWidgets('crew_whose_opener_ended_keeps_its_words', (tester) async {
    // c1, which the Host opened, has ended (its row stays, its card is gone): c2 is still crew, one level in under the
    // Host, and still says who opened it, since that one is not above it.
    await boot(tester, terms: [
      _row('h', host: true, activity: 3),
      TermRow('term:pty:c1', 'c1', 'zsh', null, 1, 0, 2, true, false, by: const TermBy('m1', 'term:pty:h', 'h')),
      _row('c2', by: 'c1', activity: 1),
      _row('p1'),
    ]);
    expect(block('c1'), findsNothing);
    expect(at(tester, block('c2')).left, at(tester, slot('m1')).left + 16);
    expect(at(tester, block('c2')).top, lessThan(at(tester, termCard()).top));
    expect(find.descendant(of: block('c2'), matching: find.textContaining('原来由 c1 开的')), findsOneWidget);
  });

  testWidgets('chain_that_leaves_the_host_is_a_terminal', (tester) async {
    // c2's opener is not listed at all: the way up to the Host breaks, so c2 is a terminal under 终端, with its words.
    await boot(tester, terms: [_row('h', host: true), _row('c2', by: 'c1')]);
    expect(at(tester, block('c2')).left, at(tester, termCard()).left + 16);
    expect(at(tester, block('c2')).top, greaterThan(at(tester, termCard()).top));
    expect(find.descendant(of: block('c2'), matching: find.textContaining('由 c1 开的')), findsOneWidget);
  });

  testWidgets('host_not_on_its_crew_are_terminals', (tester) async {
    await boot(tester, terms: family(), host: false);
    expect(slot('m1'), findsNothing);
    final term = at(tester, termCard());
    // No Host card: h and what it opened are terminals like the others, under 终端.
    expect(at(tester, block('h')).left, term.left + 16);
    expect(at(tester, block('c1')).left, term.left + 32);
    expect(at(tester, block('c1')).top, greaterThan(term.top));
  });

  testWidgets('filtered_no_cards_no_indent', (tester) async {
    await boot(tester, terms: [
      _row('h', host: true),
      _row('c1', by: 'h', waiting: true),
      _row('p1', waiting: true),
    ], apps: ['m1/term:pty:c1', 'm1/term:pty:p1']);
    // Open here and waiting: the counts row's filter keeps them, and only them.
    expect(at(tester, block('c1')).left, at(tester, slot('m1')).left + 16);
    s.toggleWallFilter(WallFilter.waiting);
    await tester.pump();
    expect(slot('m1'), findsNothing);
    expect(termCard(), findsNothing);
    final col = at(tester, find.byKey(const Key('column-m1')));
    expect(at(tester, block('c1')).left, col.left);
    expect(at(tester, block('p1')).left, col.left);
  });

  testWidgets('filtered_one_flat_list_in_its_old_order_one_more', (tester) async {
    // Under the counts row's filter the column is as it was before the groups: one list, terminals and apps mixed in
    // their kept order, one 「还有 N 个」 (column-m1-more).
    final opened = [
      for (var i = 1; i <= 6; i++) ...['m1/term:pty:p$i', 'm1/com.x.A$i'],
    ];
    await boot(tester, terms: [for (var i = 1; i <= 6; i++) _row('p$i', activity: i)], apps: opened);
    // All dropped (the filter keeps 已断开), and two days on: none looked at lately, only the 8 opened most matter.
    for (var i = 1; i <= opened.length; i++) {
      port.emit(DisconnectedEvent(i, 'network'));
    }
    clockNow = clockNow.add(const Duration(days: 2));
    await tester.pump();
    s.toggleWallFilter(WallFilter.waiting);
    await tester.pump();
    // 全景 comes back to the front: only then may a column fold what no longer matters.
    s.toggleOverview();
    await tester.pump();
    s.toggleOverview();
    await tester.pump();
    final more = find.byKey(const Key('column-m1-more'));
    expect(more, findsOneWidget);
    expect(find.descendant(of: more, matching: find.textContaining('还有')), findsOneWidget);
    expect(find.byKey(const Key('column-m1-term-more')), findsNothing);
    expect(find.byKey(const Key('column-m1-desk-more')), findsNothing);
    expect(find.byKey(const Key('column-m1-host-more')), findsNothing);
    s.openColumnMore('m1', true);
    await tester.pump();
    Finder of(String a) => find.byKey(Key('block-$a'));
    for (final a in opened) {
      expect(of(a), findsOneWidget, reason: a);
    }
    final col = at(tester, find.byKey(const Key('column-m1')));
    expect({for (final a in opened) at(tester, of(a)).left}, {col.left});
    // The order main had before the groups (checked against b87ad4a7): the column's one list as it comes, apps first
    // here; grouped, the terminals would come first.
    final order = [...opened]..sort((a, b) => at(tester, of(a)).top.compareTo(at(tester, of(b)).top));
    expect(order, [
      for (var i = 1; i <= 6; i++) 'm1/com.x.A$i',
      for (var i = 1; i <= 6; i++) 'm1/term:pty:p$i',
    ]);
  });

  testWidgets('each_group_its_own_more_at_its_end_one_level_in', (tester) async {
    await boot(tester, terms: [
      _row('h', host: true, activity: 100),
      for (var i = 1; i <= 8; i++) _row('c$i', by: 'h', activity: 50 + i),
      for (var i = 1; i <= 8; i++) _row('p$i', activity: i),
    ]);
    final hostMore = find.byKey(const Key('column-m1-host-more'));
    final termMore = find.byKey(const Key('column-m1-term-more'));
    expect(find.byKey(const Key('column-m1-more')), findsNothing);
    expect(find.descendant(of: hostMore, matching: find.text('还有 2 个')), findsOneWidget);
    expect(find.descendant(of: termMore, matching: find.text('还有 2 个')), findsOneWidget);
    expect(find.byKey(const Key('column-m1-desk-more')), findsNothing);
    final host = at(tester, slot('m1')), term = at(tester, termCard());
    // At the end of its group, one level in.
    expect(at(tester, hostMore).left, host.left + 16);
    expect(at(tester, termMore).left, term.left + 16);
    expect(at(tester, hostMore).top, lessThan(term.top));
    expect(at(tester, termMore).top, greaterThan(at(tester, block('p8')).top));
    // Each opens alone.
    expect(block('c1'), findsNothing);
    expect(block('p1'), findsNothing);
    s.openColumnMore('m1-host', true);
    await tester.pump();
    expect(block('c1'), findsOneWidget);
    expect(block('p1'), findsNothing);
    expect(s.columnMoreOpen('m1-term'), isFalse);
    expect(at(tester, block('c1')).left, host.left + 16);
    s.openColumnMore('m1-term', true);
    await tester.pump();
    expect(block('p1'), findsOneWidget);
    expect(at(tester, block('p1')).left, term.left + 16);
  });

  Finder inHost(Finder f) => find.descendant(of: find.byKey(const Key('column-m1-host')), matching: f);
  Finder other(int n) => find.descendant(of: find.byKey(const Key('column-m1-other')), matching: find.text('其他 $n'));

  // SF-261224-01: in a project only its own crew are under the Host; the others fold into 「其他 N」 like any card.
  testWidgets('crew_outside_the_project_folds_into_other', (tester) async {
    await boot(tester, terms: family());
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'term:pty:p1', 'p1'));
    s.switchProject(a.id);
    await tester.pump();
    // The Host's card stays (host-card spec §4.1); none of its crew is in 甲.
    expect(slot('m1'), findsOneWidget);
    expect(block('c1'), findsNothing);
    expect(block('c2'), findsNothing);
    // 「其他」: c1, c2 and p2.
    expect(other(3), findsOneWidget);
    s.openColumnOther('m1', true);
    await tester.pump();
    expect(block('c1'), findsOneWidget);
    expect(inHost(block('c1')), findsNothing);
    expect(at(tester, block('c1')).top, greaterThan(at(tester, termCard()).top));
  });

  testWidgets('two_projects_each_see_only_their_crew', (tester) async {
    await boot(tester, terms: [
      _row('h', host: true, activity: 5),
      _row('ca', by: 'h', activity: 4),
      _row('cb', by: 'h', activity: 3),
    ]);
    final a = s.createProject('甲')!, b = s.createProject('乙')!;
    s.addMember(a.id, const AppRef('m1', 'term:pty:ca', 'ca'));
    s.addMember(b.id, const AppRef('m1', 'term:pty:cb', 'cb'));
    s.switchProject(a.id);
    await tester.pump();
    expect(inHost(block('ca')), findsOneWidget);
    expect(block('cb'), findsNothing);
    expect(other(1), findsOneWidget);
    s.switchProject(b.id);
    await tester.pump();
    expect(inHost(block('cb')), findsOneWidget);
    expect(block('ca'), findsNothing);
    expect(other(1), findsOneWidget);
    s.leaveProject();
    await tester.pump();
    expect(inHost(block('ca')), findsOneWidget);
    expect(inHost(block('cb')), findsOneWidget);
    expect(find.byKey(const Key('column-m1-other')), findsNothing);
  });

  testWidgets('adopted_terminals_filter_by_project_too', (tester) async {
    await boot(tester, terms: [
      _row('h', host: true, activity: 5),
      _row('ta', adopted: true, activity: 4),
      _row('tb', adopted: true, activity: 3),
    ]);
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'term:pty:ta', 'ta'));
    s.leaveProject();
    await tester.pump();
    expect(inHost(block('ta')), findsOneWidget);
    expect(inHost(block('tb')), findsOneWidget);
    s.switchProject(a.id);
    await tester.pump();
    expect(inHost(block('ta')), findsOneWidget);
    expect(block('tb'), findsNothing);
    expect(other(1), findsOneWidget);
  });

  testWidgets('chain_middle_outside_the_project_is_left_out', (tester) async {
    // h → c1 → c2 → c3; only c2 is in 甲: it hangs under the Host one level in, c1 does not come along, nor c3.
    await boot(tester, terms: [...family(), _row('c3', by: 'c2', activity: 0)]);
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'term:pty:c2', 'c2'));
    s.switchProject(a.id);
    await tester.pump();
    final host = at(tester, slot('m1'));
    expect(inHost(block('c2')), findsOneWidget);
    expect(block('c1'), findsNothing);
    expect(block('c3'), findsNothing);
    // As deep as what shows: one level in, no gap left for c1, which is named on the card instead.
    expect(at(tester, block('c2')).left, host.left + 16);
    expect(find.descendant(of: block('c2'), matching: find.textContaining('c1')), findsWidgets);
    // c1, c3, p1, p2 fold into 「其他」.
    expect(other(4), findsOneWidget);
  });

  testWidgets('counts_match_the_crew_cards_in_a_project', (tester) async {
    await boot(tester,
        terms: [
          _row('h', host: true, activity: 5),
          _row('ca', by: 'h', activity: 4),
          _row('cb', by: 'h', activity: 3),
        ],
        apps: ['m1/term:pty:ca', 'm1/term:pty:cb']);
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'term:pty:ca', 'ca'));
    s.switchProject(a.id);
    await tester.pump();
    Finder inside(String key, Finder f) => find.descendant(of: find.byKey(Key(key)), matching: f);
    // One open session in 甲, and one crew card under the Host: the same one.
    expect(inside('count-project', find.text('1 个会话')), findsOneWidget);
    expect(inHost(block('ca')), findsOneWidget);
    expect(block('cb'), findsNothing);
    final shown = [
      for (final k in ['ca', 'cb'])
        if (inHost(block(k)).evaluate().isNotEmpty) k,
    ];
    expect(shown.length, s.splitByScope(s.listed, (e) => e.key).inside.length);
  });

  testWidgets('local_crew_under_host_not_in_local_terms', (tester) async {
    await boot(tester, terms: const []);
    m.setTerms(TermList('local', terms: [
      _row('l1', dev: 'L1', activity: 1),
      _row('l7', dev: 'L1', host: true, activity: 2),
      _row('l2', dev: 'L1', by: 'l7', activity: 3),
      _row('l3', dev: 'L1', by: 'l2', activity: 4),
    ]));
    s.presence['L1'] = const HostPresence(HostKind.on, '小明', termId: 'term:pty:l7');
    s.notifyListeners();
    await tester.pump();
    Finder row(String id) => find.byKey(Key('local-term-term:pty:$id'));
    final host = at(tester, slot('L1'));
    expect(row('l2'), findsOneWidget);
    expect(row('l3'), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('local-terms')), matching: row('l2')), findsNothing);
    expect(find.descendant(of: find.byKey(const Key('local-terms')), matching: row('l3')), findsNothing);
    expect(find.descendant(of: find.byKey(const Key('local-terms')), matching: row('l1')), findsOneWidget);
    expect(at(tester, row('l2')).left, host.left + 16);
    expect(at(tester, row('l3')).left, host.left + 32);
    expect(at(tester, row('l2')).top, greaterThan(host.bottom));
    expect(at(tester, row('l3')).top, lessThan(at(tester, find.byKey(const Key('local-terms'))).top));
    expect(find.textContaining(RegExp('由 .+ 开的')), findsNothing);
  });

  testWidgets('local_crew_outside_the_project_stays_out_of_the_host_group', (tester) async {
    await boot(tester, terms: const []);
    m.setTerms(TermList('local', terms: [
      _row('l7', dev: 'L1', host: true, activity: 2),
      _row('l2', dev: 'L1', by: 'l7', activity: 3),
      _row('l4', dev: 'L1', by: 'l7', activity: 4),
    ]));
    s.presence['L1'] = const HostPresence(HostKind.on, '小明', termId: 'term:pty:l7');
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('L1', 'term:pty:l2', 'l2'));
    s.switchProject(a.id);
    await tester.pump();
    Finder row(String id) => find.byKey(Key('local-term-term:pty:$id'));
    Finder inLocalHost(Finder f) => find.descendant(of: find.byKey(const Key('column-local-host')), matching: f);
    expect(slot('L1'), findsOneWidget);
    expect(inLocalHost(row('l2')), findsOneWidget);
    expect(inLocalHost(row('l4')), findsNothing);
    s.leaveProject();
    await tester.pump();
    expect(inLocalHost(row('l2')), findsOneWidget);
    expect(inLocalHost(row('l4')), findsOneWidget);
  });
}
