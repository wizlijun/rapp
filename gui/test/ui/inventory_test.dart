// 盘点 in the side panel's 会话 (session history part 3, spec §9, §11 part 3): tiers, 收起, 接回, the two folds and
// 看记录, through a fake hub.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/session_model.dart' show noSessionsWords;
import 'package:rapp/ui/sessions_tab.dart';
import 'package:rapp/ui/workspace_store.dart' show AppRef;

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late MainState s;
  late Directory tmp;
  late FakeTermSessionPort term;
  var sid = 0;
  const now = 10000;

  /// Each device's live rows and its records (null: an old or Windows device, which tells none).
  late Map<String, List<Map<String, dynamic>>> rows;
  late Map<String, Map<String, int>?> records;

  /// What `ended_terms` answers, by device and parked: rows, or a String for an error.
  late Map<(String, bool), Object> ended;

  /// The next `park_term` without force answers busy, its program working.
  var busy = false;

  /// Every `park_term` answers busy with no state (its terminal does not answer).
  var stuck = false;

  Map<String, dynamic> row(String key, {String? state, int started = 0, String? first}) => {
        'id': 'term:pty:$key',
        'name': key,
        'command': 'zsh',
        'activity': 1,
        'started': started,
        'first': ?first,
        if (state != null) 'ps': {'state': state, 'app': 'claude'},
      };

  Map<String, dynamic> termsEvent(String id, [Object? req]) => {
        'event': 'terms',
        'req': ?req,
        'id': id,
        'path': 'lan',
        'terms': rows[id] ?? const [],
        'hosts': [
          {'host': null, 'launchers': ['Terminal'], 'records': ?records[id]},
        ],
      };

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
    });
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
  }

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('inventory_test');
    sid = 0;
    busy = stuck = false;
    rows = {'111': [], '222': []};
    records = {'111': {'parked': 0, 'ended': 0}, '222': null};
    ended = {};
  });

  tearDown(() {
    s.dispose();
    term.dispose();
    tmp.deleteSync(recursive: true);
  });

  Iterable<Map<String, dynamic>> sentOf(String cmd) => t.sent.where((m) => m['cmd'] == cmd);

  Future<void> boot(WidgetTester tester) async {
    tester.view.physicalSize = const Size(800, 1600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    t = FakeTransport();
    t.onSend = (m) {
      final req = m['req'];
      final id = m['id'] as String?;
      switch (m['cmd']) {
        case 'open':
          t.emit({
            'event': 'opened', 'req': req, 'sid': ++sid, 'id': id, 'app': m['app'], 'path': 'lan',
            'port': 5001, 'token': 'tk',
          });
        case 'terms':
          t.emit(termsEvent(id!, req));
        case 'park_term':
          if (stuck) return t.emit({'event': 'error', 'req': req, 'error': 'busy'});
          if (busy && m['force'] != true) {
            busy = false;
            return t.emit({'event': 'error', 'req': req, 'error': 'busy', 'state': 'working'});
          }
          rows[id!] = [for (final r in rows[id]!) if (r['id'] != m['term']) r];
          final r = records[id]!;
          records[id] = {'parked': r['parked']! + 1, 'ended': r['ended']!};
          t.emit({'event': 'term_parked', 'req': req, 'id': id, 'term': m['term']});
        case 'resume_term':
          final key = (m['term'] as String).substring('term:pty:'.length);
          rows[id!] = [...rows[id]!, row(key)];
          final r = records[id]!;
          records[id] = {'parked': r['parked']! - 1, 'ended': r['ended']!};
          t.emit({'event': 'term_resumed', 'req': req, 'id': id, 'term': m['term'], 'convo': 'latest'});
        case 'ended_terms':
          final a = ended[(id!, m['parked'] == true)] ?? const <Map<String, dynamic>>[];
          if (a is String) return t.emit({'event': 'error', 'req': req, 'error': a});
          t.emit({'event': 'ended_terms', 'req': req, 'id': id, 'rows': a});
        case 'term_record':
          final from = m['from'] as int? ?? 0;
          t.emit({
            'event': 'term_record', 'req': req, 'id': id, 'term': m['term'], 'live': true,
            'row': {'key': 'd1', 'name': 'd1', 'first': '修崩溃'},
            'lines': from == 0
                ? [
                    {'t': 'open', 'at': now - 100},
                    {'t': 'in', 'src': 'text', 'text': '修崩溃', 'at': now - 90},
                    {'t': 'stop', 'state': 'done', 'text': 'make: ok 屏幕', 'at': now - 50},
                  ]
                : [
                    {'t': 'end', 'how': 'parked', 'at': now - 10},
                  ],
            'next': ?(from == 0 ? 100 : null),
          });
      }
    };
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
        {'id': '222', 'name': 'gpu'},
      ],
    });
    for (final id in ['111', '222']) {
      t.emit(termsEvent(id));
    }
    term = FakeTermSessionPort();
    await tester.runAsync(() async {
      await flush();
      s = MainState(
        hub: HubClient(t),
        data: DataDir(tmp.path),
        prefs: UiPrefs(),
        port: FakeSessionPort(),
        termPort: term,
        clock: () => DateTime.fromMillisecondsSinceEpoch(now * 1000),
      );
    });
    await tester.pumpWidget(wrap(SizedBox(width: 360, height: 1500, child: SessionsTab(state: s))));
    await settle(tester);
  }

  /// What a device's rows look like now: the hub's list asked again, as its watch would push it.
  Future<void> push(WidgetTester tester, String id) async {
    t.emit(termsEvent(id));
    await settle(tester);
  }

  Future<void> tap(WidgetTester tester, Finder f) async {
    await tester.tap(f);
    await settle(tester);
  }

  Finder key(String k) => find.byKey(Key(k));

  testWidgets('inventory_orders_by_tier_and_follows_the_project', (tester) async {
    rows['111'] = [
      row('w', state: 'working', started: now - 60),
      row('bl', state: 'blocked', started: now - 60),
      row('d1', state: 'done', started: 100, first: '修崩溃'),
      row('er', state: 'error', started: now - 60),
      row('n', started: now - 60),
      row('d2', state: 'done', started: 200),
    ];
    await boot(tester);
    await tap(tester, key('group-inventory'));
    final tiers = [for (final x in ['waiting', 'fault', 'done', 'working', 'idle']) key('inventory-tier-$x')];
    for (final f in tiers) {
      expect(f, findsOneWidget);
    }
    final ys = [for (final f in tiers) tester.getTopLeft(f).dy];
    expect([...ys]..sort(), ys);
    final d1 = key('inventory-111/term:pty:d1'), d2 = key('inventory-111/term:pty:d2');
    expect(tester.getTopLeft(d2).dy, lessThan(tester.getTopLeft(d1).dy));
    expect(tester.getTopLeft(d1).dy, lessThan(tester.getTopLeft(tiers[3]).dy));
    // The first line: what it is for, else its name; the second ends in how long it has been open.
    expect(find.descendant(of: d1, matching: find.text('修崩溃')), findsOneWidget);
    expect(find.descendant(of: d2, matching: find.text('d2')), findsOneWidget);
    expect(find.descendant(of: d1, matching: find.textContaining('开了 ')), findsOneWidget);
    expect(find.descendant(of: key('inventory-111/term:pty:w'), matching: find.textContaining('开了 1 分钟')),
        findsOneWidget);
    expect(find.byType(SessionBlock), findsNWidgets(6));

    final p = s.createProject('P')!;
    s.addMember(p.id, const AppRef('111', 'term:pty:d1', 'd1'));
    s.addMember(p.id, const AppRef('111', 'term:pty:w', 'w'));
    s.switchProject(p.id);
    await settle(tester);
    expect(s.inventory, isTrue);
    expect(find.byType(SessionBlock), findsNWidgets(2));
    expect(d1, findsOneWidget);
    expect(key('inventory-111/term:pty:w'), findsOneWidget);
    s.leaveProject();
    await settle(tester);
    expect(find.byType(SessionBlock), findsNWidgets(6));
  });

  testWidgets('parking_moves_a_row_to_the_parked_fold', (tester) async {
    rows['111'] = [row('a', started: now - 60, first: '修崩溃'), row('b', state: 'working')];
    ended[('111', true)] = [
      {'key': 'a', 'name': 'a', 'first': '修崩溃', 'how': 'parked', 'at': now - 120, 'state': 'done', 'prog': 'claude'},
    ];
    await boot(tester);
    await tap(tester, key('group-inventory'));
    expect(key('inventory-fold-parked'), findsNothing);
    expect(key('inventory-fold-history'), findsNothing);

    await tap(tester, key('inventory-park-111/term:pty:a'));
    final park = sentOf('park_term').single;
    expect((park['id'], park['term'], park.containsKey('force')), ('111', 'term:pty:a', false));
    // The device pushes its list without it, one parked.
    await push(tester, '111');
    expect(key('inventory-111/term:pty:a'), findsNothing);
    expect(find.descendant(of: key('inventory-fold-parked'), matching: find.text('已收起 1 ›')), findsOneWidget);
    expect(sentOf('ended_terms'), isEmpty);

    await tap(tester, key('inventory-fold-parked'));
    final ask = sentOf('ended_terms').single;
    expect((ask['id'], ask['parked']), ('111', true));
    final parked = key('inventory-ended-111/a');
    expect(parked, findsOneWidget);
    expect(find.descendant(of: parked, matching: find.text('修崩溃')), findsOneWidget);
    expect(find.descendant(of: parked, matching: find.textContaining('mini · 2 分钟前收起')), findsOneWidget);

    await tap(tester, key('inventory-resume-111/a'));
    final resume = sentOf('resume_term').single;
    expect((resume['id'], resume['term'], resume['app']), ('111', 'term:pty:a', 'Terminal'));
    expect(s.hint, contains('接的是这个目录最近一次对话'));
    expect(sentOf('open').map((m) => m['app']), ['term:pty:a']);

    // Busy: asked first; 取消 sends nothing more, 收起 sends it again with force.
    busy = true;
    await tap(tester, key('inventory-park-111/term:pty:b'));
    expect(sentOf('park_term'), hasLength(2));
    expect(key('inventory-park-cancel'), findsOneWidget);
    expect(find.text('程序还在干活或在等你，收起会打断它。还要收起吗？'), findsOneWidget);
    await tap(tester, key('inventory-park-cancel'));
    expect(key('inventory-park-cancel'), findsNothing);
    expect(sentOf('park_term'), hasLength(2));
    busy = true;
    await tap(tester, key('inventory-park-111/term:pty:b'));
    expect(sentOf('park_term'), hasLength(3));
    await tap(tester, key('inventory-park-force'));
    expect(sentOf('park_term'), hasLength(4));
    expect(sentOf('park_term').last['force'], true);
    expect(sentOf('park_term').last['term'], 'term:pty:b');
  });

  testWidgets('a_park_its_terminal_does_not_answer_is_said_not_asked', (tester) async {
    rows['111'] = [row('a', state: 'working')];
    await boot(tester);
    await tap(tester, key('group-inventory'));
    stuck = true;
    await tap(tester, key('inventory-park-111/term:pty:a'));
    expect(sentOf('park_term'), hasLength(1));
    expect(key('inventory-park-cancel'), findsNothing);
    expect(s.hint, parkNoAnswerWords);
    // Asked, forced, and still busy: said once, not asked again.
    stuck = false;
    busy = true;
    s.hint = '';
    await tap(tester, key('inventory-park-111/term:pty:a'));
    stuck = true;
    await tap(tester, key('inventory-park-force'));
    expect(sentOf('park_term'), hasLength(3));
    expect(key('inventory-park-cancel'), findsNothing);
    expect(s.hint, parkNoAnswerWords);
  });

  testWidgets('a_new_user_sees_only_the_extra_chip', (tester) async {
    await boot(tester);
    expect(key('group-inventory'), findsOneWidget);
    bool inventoryKey(Widget w) => w.key is ValueKey<String> && (w.key! as ValueKey<String>).value.startsWith('inventory-');
    expect(find.byWidgetPredicate(inventoryKey), findsNothing);
    expect(find.textContaining('已收起'), findsNothing);
    expect(find.textContaining('历史'), findsNothing);

    await tap(tester, key('group-inventory'));
    expect(find.text(noSessionsWords), findsOneWidget);
    expect(find.byWidgetPredicate(inventoryKey), findsNothing);
  });

  testWidgets('old_and_windows_devices_get_no_folds_or_buttons', (tester) async {
    rows['111'] = [row('a')];
    rows['222'] = [row('z', state: 'working')];
    records['111'] = {'parked': 2, 'ended': 0};
    ended[('111', true)] = [
      {'key': 'p1', 'name': 'p1', 'how': 'parked', 'at': now - 60},
      {'key': 'p2', 'name': 'p2', 'how': 'parked', 'at': now - 30},
    ];
    await boot(tester);
    await tap(tester, key('group-inventory'));
    // 222's card is in its tier, without buttons.
    expect(key('inventory-222/term:pty:z'), findsOneWidget);
    final z = tester.getTopLeft(key('inventory-222/term:pty:z')).dy;
    expect(z, greaterThan(tester.getTopLeft(key('inventory-tier-working')).dy));
    expect(z, lessThan(tester.getTopLeft(key('inventory-tier-idle')).dy));
    expect(key('inventory-park-222/term:pty:z'), findsNothing);
    expect(key('inventory-record-222/term:pty:z'), findsNothing);
    expect(key('inventory-park-111/term:pty:a'), findsOneWidget);
    expect(key('inventory-record-111/term:pty:a'), findsOneWidget);
    // The folds count 111 only.
    expect(find.text('已收起 2 ›'), findsOneWidget);
    expect(key('inventory-fold-history'), findsNothing);
    await tap(tester, key('inventory-fold-parked'));
    // Newest end first.
    expect(tester.getTopLeft(key('inventory-ended-111/p2')).dy,
        lessThan(tester.getTopLeft(key('inventory-ended-111/p1')).dy));
    await tap(tester, key('inventory-record-111/term:pty:a'));
    for (final cmd in ['park_term', 'ended_terms', 'term_record', 'resume_term']) {
      expect(sentOf(cmd).where((m) => m['id'] == '222'), isEmpty, reason: cmd);
    }
    expect(sentOf('ended_terms').single['id'], '111');
  });

  testWidgets('in_a_project_the_folds_carry_no_number', (tester) async {
    records['111'] = {'parked': 2, 'ended': 0};
    ended[('111', true)] = [
      {'key': 'p1', 'name': 'p1', 'how': 'parked', 'at': now - 60},
      {'key': 'p2', 'name': 'p2', 'how': 'parked', 'at': now - 30},
    ];
    await boot(tester);
    await tap(tester, key('group-inventory'));
    expect(find.text('已收起 2 ›'), findsOneWidget);
    final p = s.createProject('P')!;
    s.addMember(p.id, const AppRef('111', 'term:pty:p1', 'p1'));
    s.switchProject(p.id);
    await settle(tester);
    expect(find.descendant(of: key('inventory-fold-parked'), matching: find.text('已收起 ›')), findsOneWidget);
    await tap(tester, key('inventory-fold-parked'));
    expect(key('inventory-ended-111/p1'), findsOneWidget);
    expect(key('inventory-ended-111/p2'), findsNothing);
    expect(find.descendant(of: key('inventory-fold-parked'), matching: find.text('已收起 ›')), findsOneWidget);
    expect(find.textContaining('已收起 1'), findsNothing);
    expect(find.textContaining('已收起 2'), findsNothing);
  });

  testWidgets('a_device_that_fails_keeps_the_others', (tester) async {
    records['111'] = {'parked': 1, 'ended': 0};
    records['222'] = {'parked': 1, 'ended': 0};
    ended[('111', true)] = [
      {'key': 'p1', 'name': 'p1', 'how': 'parked', 'at': now - 60},
    ];
    ended[('222', true)] = 'timed out';
    await boot(tester);
    await tap(tester, key('group-inventory'));
    expect(find.text('已收起 2 ›'), findsOneWidget);
    await tap(tester, key('inventory-fold-parked'));
    expect(sentOf('ended_terms').map((m) => m['id']).toSet(), {'111', '222'});
    expect(key('inventory-ended-111/p1'), findsOneWidget);
    expect(find.text('gpu：timed out · 点一下再试'), findsOneWidget);

    // 111's number changes while the fold is open: only 111 is asked again.
    records['111'] = {'parked': 2, 'ended': 0};
    ended[('111', true)] = [
      {'key': 'p2', 'name': 'p2', 'how': 'parked', 'at': now - 10},
      {'key': 'p1', 'name': 'p1', 'how': 'parked', 'at': now - 60},
    ];
    await push(tester, '111');
    expect(sentOf('ended_terms').where((m) => m['id'] == '111'), hasLength(2));
    expect(sentOf('ended_terms').where((m) => m['id'] == '222'), hasLength(1));
    expect(key('inventory-ended-111/p2'), findsOneWidget);
    expect(key('inventory-ended-111/p1'), findsOneWidget);
    expect(find.text('gpu：timed out · 点一下再试'), findsOneWidget);

    // A tap on the grey line asks that device again, and only it.
    ended[('222', true)] = [
      {'key': 'q1', 'name': 'q1', 'how': 'parked', 'at': now - 20},
    ];
    await tap(tester, key('inventory-error-parked-222'));
    expect(sentOf('ended_terms').where((m) => m['id'] == '222'), hasLength(2));
    expect(sentOf('ended_terms').where((m) => m['id'] == '111'), hasLength(2));
    expect(sentOf('ended_terms').last['from'], isNull);
    expect(key('inventory-ended-222/q1'), findsOneWidget);
    expect(key('inventory-error-parked-222'), findsNothing);
  });

  testWidgets('ended_card_menu_detail', (tester) async {
    records['111'] = {'parked': 1, 'ended': 0};
    ended[('111', true)] = [
      {'key': 'p1', 'name': 'p1', 'first': '修崩溃', 'how': 'parked', 'at': now - 60},
    ];
    await boot(tester);
    await tap(tester, key('group-inventory'));
    await tap(tester, key('inventory-fold-parked'));
    await tester.longPressAt(tester.getTopLeft(key('inventory-ended-111/p1')) + const Offset(40, 12));
    await tester.pumpAndSettle();
    final rows = [
      for (final w in tester.widgetList<InkWell>(
          find.descendant(of: find.byKey(const Key('card-menu')), matching: find.byType(InkWell))))
        w.key,
    ];
    expect(rows, [const Key('menu-detail')]);
    expect(find.text('详情…'), findsOneWidget);
  });

  testWidgets('the_record_dialog_pages', (tester) async {
    rows['111'] = [row('d1', state: 'done', first: '修崩溃')];
    await boot(tester);
    await tap(tester, key('group-inventory'));
    await tap(tester, key('inventory-record-111/term:pty:d1'));
    final ask = sentOf('term_record').single;
    expect((ask['id'], ask['term'], ask.containsKey('from')), ('111', 'term:pty:d1', false));
    final dialog = find.byType(AlertDialog);
    expect(find.descendant(of: dialog, matching: find.text('修崩溃')), findsOneWidget);
    expect(find.descendant(of: dialog, matching: find.text('开着')), findsOneWidget);
    expect(find.descendant(of: dialog, matching: find.textContaining('说：修崩溃')), findsOneWidget);
    expect(find.descendant(of: dialog, matching: find.textContaining('停下：做完')), findsOneWidget);
    expect(find.descendant(of: dialog, matching: find.text('make: ok 屏幕')), findsOneWidget);
    expect(find.descendant(of: dialog, matching: find.textContaining('收起')), findsNothing);

    await tap(tester, key('record-next'));
    expect(sentOf('term_record').last['from'], 100);
    // The next page goes under the first.
    expect(find.descendant(of: dialog, matching: find.textContaining('说：修崩溃')), findsOneWidget);
    expect(find.descendant(of: dialog, matching: find.textContaining(' 收起')), findsOneWidget);
    expect(key('record-next'), findsNothing);
  });
}
