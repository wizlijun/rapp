// 盘点 (session history part 3): what it lists, and parking and resuming from it.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_model.dart' show Grouping;
import 'package:rapp/ui/workspace_store.dart' show AppRef;

import '../fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late MainState s;
  late Directory tmp;
  late FakeTermSessionPort term;
  var sid = 0;

  /// The device's live rows; what park_term and resume_term answer (null: their usual answer).
  var liveRows = <Map<String, dynamic>>[];
  String? parkError, resumeError;

  /// The state that goes with a busy park_term refusal (null: none, its terminal did not answer).
  String? parkState;
  var convo = 'id';

  Future<void> pump() => Future<void>.delayed(Duration.zero);
  Future<void> settle() async {
    for (var i = 0; i < 8; i++) {
      await pump();
    }
  }

  Map<String, dynamic> row(String key, {String? first, int started = 0}) =>
      {'id': 'term:pty:$key', 'name': key, 'command': 'zsh', 'activity': 1, 'first': ?first, 'started': started};

  Map<String, dynamic> termsEvent([Object? req]) => {
        'event': 'terms',
        'req': ?req,
        'id': '111',
        'path': 'lan',
        'terms': liveRows,
        'hosts': [
          {'host': null, 'launchers': ['Terminal'], 'records': {'parked': 1, 'ended': 2}},
        ],
      };

  setUp(() async {
    sid = 0;
    parkError = resumeError = parkState = null;
    convo = 'id';
    liveRows = [row('a', first: '修崩溃', started: 100), row('b')];
    tmp = Directory.systemTemp.createTempSync('inventory_state_test');
    t = FakeTransport();
    hub = HubClient(t);
    t.onSend = (m) {
      final req = m['req'];
      switch (m['cmd']) {
        case 'open':
          t.emit({
            'event': 'opened', 'req': req, 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
            'port': 5001, 'token': 'tk',
          });
        case 'terms':
          t.emit(termsEvent(req));
        case 'park_term':
          if (parkError != null) {
            return t.emit({'event': 'error', 'req': req, 'error': parkError, 'state': ?parkState});
          }
          liveRows = [for (final r in liveRows) if (r['id'] != m['term']) r];
          t.emit({'event': 'term_parked', 'req': req, 'id': m['id'], 'term': m['term']});
        case 'resume_term':
          if (resumeError != null) return t.emit({'event': 'error', 'req': req, 'error': resumeError});
          final key = (m['term'] as String).substring('term:pty:'.length);
          liveRows = [...liveRows, row(key, first: '修 $key')];
          t.emit({'event': 'term_resumed', 'req': req, 'id': m['id'], 'term': m['term'], 'convo': convo});
      }
    };
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
        {'id': '222', 'name': 'gpu'},
      ],
    });
    // 222 is too old to tell its records.
    t.emit({'event': 'terms', 'id': '222', 'path': 'lan', 'terms': [], 'hosts': [{'host': null, 'launchers': ['Terminal']}]});
    t.emit(termsEvent());
    await pump();
    term = FakeTermSessionPort();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort(), termPort: term);
    await settle();
  });

  tearDown(() {
    s.dispose();
    term.dispose();
    tmp.deleteSync(recursive: true);
  });

  /// Opens 111/term:pty:a here, embedded as text terminals are.
  Future<void> openA() async {
    s.openOrSwitch('111', 'term:pty:a', 'a');
    await settle();
    expect(s.entries.map((e) => e.key), ['111/term:pty:a']);
  }

  test('inventory_entries_cover_what_is_not_open_here', () async {
    await openA();
    expect(s.inventoryEntries.map((e) => e.key).toSet(), {'111/term:pty:a', '111/term:pty:b'});
    final p = s.createProject('P')!;
    s.addMember(p.id, const AppRef('111', 'term:pty:b', 'b'));
    s.switchProject(p.id);
    expect(s.inventoryEntries.map((e) => e.key), ['111/term:pty:b']);
  });

  test('records_only_from_devices_that_tell_them', () async {
    expect((s.recordsOf('111')?.parked, s.recordsOf('111')?.ended), (1, 2));
    expect(s.recordsOf('222'), isNull);
    expect(s.recordsOf('333'), isNull);
    expect(s.recordDevices, ['111']);
  });

  test('parking_an_open_one_takes_its_card_away', () async {
    await openA();
    final out = await s.parkTerm('111', 'term:pty:a');
    await settle();
    expect(out, ParkOutcome.done);
    expect(t.sent.where((m) => m['cmd'] == 'park_term').single,
        {'cmd': 'park_term', 'id': '111', 'term': 'term:pty:a', 'req': anything});
    expect(s.entries.map((e) => e.key), isNot(contains('111/term:pty:a')));
    expect(s.inventoryEntries.map((e) => e.key), ['111/term:pty:b']);
    expect(s.hint, '已收起 修崩溃');
  });

  test('parking_one_not_open_here_says_its_name', () async {
    expect(await s.parkTerm('111', 'term:pty:b'), ParkOutcome.done);
    expect(s.hint, '已收起 b');
  });

  test('a_busy_park_says_busy', () async {
    await openA();
    s.hint = '原来的提示';
    parkError = 'busy';
    parkState = 'working';
    expect(await s.parkTerm('111', 'term:pty:a'), ParkOutcome.busy);
    await settle();
    expect(s.entries.map((e) => e.key), ['111/term:pty:a']);
    expect(s.hint, '原来的提示');
    parkError = null;
    expect(await s.parkTerm('111', 'term:pty:a', force: true), ParkOutcome.done);
    expect(t.sent.where((m) => m['cmd'] == 'park_term').last['force'], true);
  });

  test('a_busy_park_without_a_state_says_no_answer', () async {
    // Its terminal did not answer: nothing to ask about, it is said.
    parkError = 'busy';
    expect(await s.parkTerm('111', 'term:pty:b'), ParkOutcome.failed);
    expect(s.hint, parkNoAnswerWords);
    // Idle but being put away already: the same.
    s.hint = '';
    parkState = 'idle';
    expect(await s.parkTerm('111', 'term:pty:b'), ParkOutcome.failed);
    expect(s.hint, parkNoAnswerWords);
    // Still busy when forced: said, not asked again.
    s.hint = '';
    parkState = 'working';
    expect(await s.parkTerm('111', 'term:pty:b', force: true), ParkOutcome.failed);
    expect(s.hint, parkNoAnswerWords);
  });

  test('a_failed_park_says_why', () async {
    parkError = 'unknown op';
    expect(await s.parkTerm('111', 'term:pty:b'), ParkOutcome.failed);
    expect(s.hint, '这台设备的 rApp 太旧，不能收起终端');
    parkError = 'unsupported';
    expect(await s.parkTerm('111', 'term:pty:b'), ParkOutcome.failed);
    expect(s.hint, '这台设备的 rApp 太旧，不能收起终端');
    parkError = 'not found';
    expect(await s.parkTerm('111', 'term:pty:b'), ParkOutcome.failed);
    expect(s.hint, 'not found');
  });

  test('resume_says_latest', () async {
    convo = 'latest';
    await s.resumeTerm('111', 'k1');
    await settle();
    expect(t.sent.where((m) => m['cmd'] == 'resume_term').single,
        {'cmd': 'resume_term', 'id': '111', 'term': 'term:pty:k1', 'app': 'Terminal', 'req': anything});
    expect(t.sent.where((m) => m['cmd'] == 'open').map((m) => m['app']), ['term:pty:k1']);
    expect(s.currentKey, '111/term:pty:k1');
    expect(s.hint, '已接回 修 k1；接的是这个目录最近一次对话，可能不是原来那次');

    convo = 'id';
    await s.resumeTerm('111', 'term:pty:k2');
    expect(t.sent.where((m) => m['cmd'] == 'resume_term').last['term'], 'term:pty:k2');
    expect(s.hint, '已接回 修 k2');

    resumeError = 'live';
    await s.resumeTerm('111', 'k3');
    expect(s.hint, '这个终端还开着');
    resumeError = 'unknown op';
    await s.resumeTerm('111', 'k3');
    expect(s.hint, '这台设备的 rApp 太旧，不能接回终端');
    resumeError = 'no shell to start';
    await s.resumeTerm('111', 'k3');
    expect(s.hint, 'no shell to start');
  });

  test('park_and_resume_send_once_while_on_their_way', () async {
    final first = s.parkTerm('111', 'term:pty:b');
    expect(s.inventoryActing('111', 'term:pty:b'), isTrue);
    expect(s.inventoryActing('111', 'b'), isTrue);
    expect(await s.parkTerm('111', 'term:pty:b'), ParkOutcome.failed);
    expect(await first, ParkOutcome.done);
    expect(s.inventoryActing('111', 'term:pty:b'), isFalse);
    expect(t.sent.where((m) => m['cmd'] == 'park_term'), hasLength(1));

    final resume = s.resumeTerm('111', 'k1');
    expect(s.inventoryActing('111', 'k1'), isTrue);
    await s.resumeTerm('111', 'term:pty:k1');
    await resume;
    await settle();
    expect(s.inventoryActing('111', 'k1'), isFalse);
    expect(t.sent.where((m) => m['cmd'] == 'resume_term'), hasLength(1));
  });

  test('a_record_by_its_bare_key', () async {
    t.onSend = (m) {
      if (m['cmd'] == 'term_record') {
        t.emit({'event': 'term_record', 'req': m['req'], 'id': m['id'], 'term': m['term'], 'row': {'key': 'k1', 'name': 'n'}});
      }
    };
    final r = await s.termRecord('111', 'k1');
    expect(t.sent.last['term'], 'term:pty:k1');
    expect(r.row.key, 'k1');
  });

  test('parking_without_the_hub_says_so', () async {
    await t.die();
    await settle();
    expect(s.hubUsable, isFalse);
    expect(await s.parkTerm('111', 'term:pty:b'), ParkOutcome.failed);
    expect(s.hint, 'rapp-hub 没有在运行');
    expect(t.sent.where((m) => m['cmd'] == 'park_term'), isEmpty);
    s.hint = '';
    await s.resumeTerm('111', 'k1');
    expect(s.hint, 'rapp-hub 没有在运行');
    expect(t.sent.where((m) => m['cmd'] == 'resume_term'), isEmpty);
  });

  test('set_grouping_leaves_the_inventory', () async {
    expect(s.inventory, isFalse);
    s.setInventory(true);
    expect(s.inventory, isTrue);
    s.setGrouping(Grouping.app);
    expect(s.inventory, isFalse);
    expect(s.grouping, Grouping.app);
  });
}
