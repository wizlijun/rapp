import 'dart:async';
// A device the user folded on 全景 is left alone (SF-261212-11): no connection, nothing read, no window of it, no
// 需要你; opening it again is the device menu's 「重连」.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/devices_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/ui/devices_tab.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/lifecycle.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late FakeSessionPort port;
  late MainState s;
  late Directory tmp;
  var sid = 0;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('folded_test');
    sid = 0;
  });

  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> pump() async {
    for (var i = 0; i < 12; i++) {
      await Future<void>.delayed(Duration.zero);
    }
  }

  Future<void> boot({Set<String> folded = const {}, StateSync? sync}) async {
    t = FakeTransport();
    port = FakeSessionPort();
    t.onSend = (m) {
      switch (m['cmd']) {
        case 'hosts':
          t.emit({'event': 'hosts', 'req': m['req'], 'hosts': [
            {'id': 'm1', 'name': 'mini'},
            {'id': 'm2', 'name': 'box'},
          ]});
        case 'apps':
          t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
        case 'terms':
          t.emit({'event': 'terms', 'req': m['req'], 'id': m['id'], 'terms': [], 'hosts': []});
        case 'open':
          t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
              'port': 5000 + sid, 'token': 'tk', 'req': m['req']});
        case 'close':
          t.emit({'event': 'closed', 'sid': m['sid']});
      }
    };
    s = MainState(
      hub: HubClient(t),
      data: DataDir(tmp.path),
      prefs: UiPrefs(foldedDevices: {...folded}),
      port: port,
      stateSync: sync,
    );
    await pump();
  }

  /// What was sent about device [id] that dials it.
  Iterable<Object?> dials(String id, [int from = 0]) =>
      t.sent.skip(from).where((m) => m['id'] == id).map((m) => m['cmd']);

  Map<String, Object?> blocked(String id) => {
        'event': 'terms',
        'id': id,
        'terms': [
          {'id': 'term:pty:a', 'name': 'a', 'command': 'claude', 'activity': 1, 'dead': false,
            'ps': {'state': 'blocked', 'kind': 'permission', 'app': 'claude', 'seq': 1}},
        ],
        'hosts': [],
      };

  test('a device folded before start is never asked, and the hub hears it before anything else', () async {
    await boot(folded: {'m2'});
    expect(t.sent.first, {'cmd': 'folded', 'ids': ['m2']});
    expect(dials('m2'), isEmpty);
    expect(dials('m1'), contains('apps'), reason: 'the others connect as before');
    expect(s.probes['m2'], isNull);
    // A late word of it from the hub changes nothing.
    t.emit({'event': 'presence', 'id': 'm2', 'online': true});
    t.emit(blocked('m2'));
    await pump();
    expect(s.probes['m2'], isNull);
    expect(s.hub!.termLists.containsKey('m2'), isFalse);
    expect(s.needs, isEmpty);
    await s.refreshDevices();
    await pump();
    expect(dials('m2'), isEmpty);
  });

  test('folding tells the hub, closes its sessions, drops what was read and asks nothing more', () async {
    await boot();
    await s.openOrSwitch('m1', 'a', 'A');
    await pump();
    t.emit(blocked('m1'));
    await pump();
    expect(s.needs, isNotEmpty);
    final from = t.sent.length;
    s.foldDevice('m1', true);
    await pump();
    expect(t.sent.skip(from).first, {'cmd': 'folded', 'ids': ['m1']});
    expect(t.sent.skip(from).where((m) => m['cmd'] == 'close').map((m) => m['sid']), [1]);
    expect(s.recordFor('m1/a')!.phase, Phase.disconnected);
    expect(s.recordFor('m1/a')!.retry, isNull);
    expect(s.hub!.termLists.containsKey('m1'), isFalse);
    expect(s.probes['m1'], isNull);
    expect(s.needs, isEmpty, reason: 'neither its terminal nor its dropped session');
    // Nothing later brings it back: presence, its list, the relay link returning, a refresh.
    t.emit({'event': 'presence', 'id': 'm1', 'online': true});
    t.emit({'event': 'presence', 'id': 'm1', 'online': false});
    t.emit(blocked('m1'));
    await s.refreshDevices();
    await pump();
    expect(dials('m1', from), isEmpty);
    expect(s.needs, isEmpty);
  });

  test('opening it again is 「重连」: the hub hears it first, then a fresh connection, and its sessions come back',
      () async {
    await boot();
    await s.openOrSwitch('m1', 'a', 'A');
    await pump();
    s.foldDevice('m1', true);
    await pump();
    final from = t.sent.length;
    s.foldDevice('m1', false);
    await Future<void>.delayed(const Duration(milliseconds: 50));
    await pump();
    final after = t.sent.skip(from).toList();
    expect(after.first, {'cmd': 'folded', 'ids': <String>[]});
    expect(after.where((m) => m['cmd'] == 'apps' && m['id'] == 'm1').first['fresh'], isTrue);
    expect(after.where((m) => m['cmd'] == 'open').map((m) => m['app']), ['a']);
    expect(s.recordFor('m1/a')!.phase, Phase.live);
    expect(s.hint, startsWith('已重连 mini'));
  });

  test('what waits there shows again once opened', () async {
    await boot(folded: {'m1'});
    s.foldDevice('m1', false);
    await pump();
    t.emit(blocked('m1'));
    await pump();
    expect(s.needs.map((n) => n.device), ['m1']);
  });

  test('「重连」 on a folded device opens it', () async {
    await boot(folded: {'m1'});
    await s.reconnectDevice('m1');
    await pump();
    expect(s.deviceFolded('m1'), isFalse);
    expect(dials('m1'), contains('apps'));
  });

  test('opening one of its sessions by hand opens the device first', () async {
    await boot(folded: {'m1'});
    await s.openOrSwitch('m1', 'a', 'A');
    await pump();
    expect(s.deviceFolded('m1'), isFalse);
    final at = t.sent.indexWhere((m) => m['cmd'] == 'open');
    expect(t.sent.take(at).where((m) => m['cmd'] == 'folded').last['ids'], isEmpty);
  });

  test('本机 folded by itself holds nothing back', () async {
    await boot();
    s.openLocalColumn(false);
    await pump();
    expect(t.sent.where((m) => m['cmd'] == 'folded').map((m) => m['ids']), [<String>[]]);
    expect(dials('m1'), contains('apps'));
    expect(dials('m2'), contains('apps'));
  });

  test('a session still opening when the device is folded is closed as it arrives', () async {
    await boot();
    final answer = t.onSend!;
    Map<String, dynamic>? asked;
    t.onSend = (m) => m['cmd'] == 'open' ? asked = m : answer(m);
    final opening = s.openOrSwitch('m1', 'a', 'A');
    await pump();
    s.foldDevice('m1', true);
    await pump();
    final from = t.sent.length;
    answer(asked!);
    await opening;
    await pump();
    expect(t.sent.skip(from).where((m) => m['cmd'] == 'close').map((m) => m['sid']), [1]);
    expect(s.recordFor('m1/a')!.phase, Phase.disconnected);
    expect(port.calls.where((c) => c.$1 == 'start'), isEmpty);
    expect(dials('m1', from), isEmpty);
  });

  test('a new terminal still coming when the device is folded does not open it again', () async {
    await boot();
    s.hub!.termLists['m1'] = const TermList('m1', hosts: [TermHost(null, launchers: ['Terminal'])]);
    final answer = t.onSend!;
    Map<String, dynamic>? asked;
    t.onSend = (m) => m['cmd'] == 'open_term' ? asked = m : answer(m);
    final opening = s.openText('m1');
    await pump();
    s.foldDevice('m1', true);
    await pump();
    final from = t.sent.length;
    t.emit({'event': 'term_created', 'req': asked!['req'], 'id': 'm1', 'term': 'term:pty:n'});
    await opening;
    await pump();
    expect(s.deviceFolded('m1'), isTrue);
    expect(dials('m1', from).where((c) => c != 'terms'), isEmpty);
  });

  test('folded and opened again before an old read fails: the old failure is not heard', () async {
    await boot();
    final answer = t.onSend!;
    Map<String, dynamic>? old;
    t.onSend = (m) => m['cmd'] == 'apps' && m['id'] == 'm1' && old == null ? old = m : answer(m);
    unawaited(s.probe('m1'));
    await pump();
    s.foldDevice('m1', true);
    s.foldDevice('m1', false);
    await pump();
    t.emit({'event': 'error', 'req': old!['req'], 'error': 'connect timed out'});
    await pump();
    expect(s.probes['m1']!.lamp, Lamp.active);
    expect(s.needs.where((n) => n.target.contains('m1')), isEmpty);
  });

  test('folded while it is being reconnected: no failure is said', () async {
    await boot();
    final answer = t.onSend!;
    Map<String, dynamic>? asked;
    t.onSend = (m) => m['cmd'] == 'apps' ? asked = m : answer(m);
    final again = s.reconnectDevice('m1');
    await pump();
    s.foldDevice('m1', true);
    answer(asked!);
    await again;
    expect(s.hint, isNot(contains('没连上')));
  });

  test('opened while the device is off: its sessions wait for it, not for a press', () async {
    await boot();
    await s.openOrSwitch('m1', 'a', 'A');
    await pump();
    s.foldDevice('m1', true);
    await pump();
    final answer = t.onSend!;
    t.onSend = (m) => m['cmd'] == 'apps' || m['cmd'] == 'open'
        ? t.emit({'event': 'error', 'req': m['req'], 'error': 'host offline'})
        : answer(m);
    s.foldDevice('m1', false);
    await Future<void>.delayed(const Duration(milliseconds: 100));
    await pump();
    final r = s.recordFor('m1/a')!;
    expect(r.reason, isNot(deviceFoldedReason));
    expect(s.waitsForPeer(r), isTrue);
  });

  test('folding and opening each tell the listeners, which rebuild the tray and Dock menus', () async {
    await boot();
    var told = 0;
    s.addListener(() => told++);
    s.foldDevice('m1', true);
    expect(told, greaterThan(0));
    told = 0;
    s.foldDevice('m1', false);
    expect(told, greaterThan(0));
    await pump();
  });

  test('a restarted hub hears the folded devices first', () async {
    await boot(folded: {'m2'});
    final next = FakeTransport();
    await s.hub!.restart(() => next);
    expect(next.sent.first, {'cmd': 'folded', 'ids': ['m2']});
  });

  testWidgets('its badge says it is not connected, and its menu offers nothing that would need the device',
      (tester) async {
    await tester.runAsync(() => boot(folded: {'m1'}));
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 700, child: Overview(state: s))));
    await tester.pump();
    final badge = find.byKey(const Key('column-m1-folded'));
    expect(find.bySemanticsLabel('展开 mini，没连接'), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('column-m1')), matching: find.byType(CircularProgressIndicator)),
        findsNothing);
    await tester.longPress(badge);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('column-menu-reconnect-m1')), findsOneWidget);
    expect(find.byKey(const Key('column-menu-fold-m1')), findsOneWidget);
    expect(find.byKey(const Key('column-menu-components-m1')), findsNothing);
  });

  testWidgets('设备页 and the phone\'s 设备 page say it is not connected and offer 「重连」', (tester) async {
    await tester.runAsync(() => boot(folded: {'m1'}));
    Future<void> show(Widget page) async {
      await tester.pumpWidget(wrap(SizedBox(width: 420, height: 800, child: page)));
      await tester.pump();
      await tester.pump();
    }

    s.selectDevice('m1');
    await show(DevicesTab(state: s, local: const SizedBox()));
    expect(find.text('在总览里折叠了，没连接'), findsOneWidget);
    expect(dials('m1'), isEmpty, reason: 'looking at its page connects nothing');
    await tester.pumpWidget(const SizedBox());

    final nav = PhoneNav(s);
    addTearDown(nav.dispose);
    await show(DevicesPage(state: s, nav: nav));
    expect(find.text('在总览里折叠了，没连接'), findsOneWidget);
    expect(find.byType(CircularProgressIndicator), findsNothing);
    await tester.tap(find.byKey(const Key('folded-reconnect-m1')));
    await tester.runAsync(pump);
    await tester.pump();
    expect(s.deviceFolded('m1'), isFalse);
    expect(dials('m1'), contains('apps'));
    expect(find.text('在总览里折叠了，没连接'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  test('the center service\'s 需要你 and queued lines of a folded device are held back', () async {
    final sync = FakeStateSync(tmp.path)
      ..ids['F'] = 'm1'
      ..status = StateStatus.connected
      ..needs = [
        {'fp': 'F', 'id': 'm1', 'session': 'term:pty:z', 'kind': 'permission', 'app': 'claude', 'since': 1, 'seq': 1},
      ]
      ..rows = [
        {'t': 'state', 'eid': 'e1', 'fp': 'F', 'id': 'm1', 'session': 'term:pty:z', 'state': 'done', 'app': 'claude', 'at': 1},
        {'t': 'gap', 'eid': 'e2', 'fp': 'F', 'id': 'm1', 'at': 2},
      ];
    await boot(folded: {'m1'}, sync: sync);
    expect(s.needsFromService, isTrue);
    expect(s.needs, isEmpty);
    expect(s.queueRows.where((r) => r.eid != null), isEmpty);
    s.foldDevice('m1', false);
    await pump();
    expect(s.queueRows.where((r) => r.eid != null), hasLength(2));
  });
}
