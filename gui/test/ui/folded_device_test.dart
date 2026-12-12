// SF-261212-11: a device the user folds on 全景 is left alone — not connected, nothing read of it, nothing of it in
// 需要你, the queue or the menus — until it is opened, which is 「重连」. 本机 folding by itself is not that.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/devices_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/ui/devices_tab.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/lifecycle.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/overview_model.dart' show deviceColumns;
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late FakeSessionPort port;
  late MainState s;
  late Directory tmp;
  var sid = 0;
  var offline = <String>{};
  // Opens on these devices wait until the test answers them (`answerOpen`).
  var holdOpen = <String>{};
  final held = <Map<String, dynamic>>[];
  var now = DateTime(2026, 12, 12, 12);

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('folded_device_test');
    sid = 0;
    offline = {};
    holdOpen = {};
    held.clear();
    now = DateTime(2026, 12, 12, 12);
  });

  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  void answerOpen(Map<String, dynamic> m) => t.emit({
        'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
        'port': 5000 + sid, 'token': 'tk', 'req': m['req'],
      });

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() async {
      for (var i = 0; i < 10; i++) {
        await flush();
      }
    });
    await tester.pump();
  }

  /// The state over two devices, m1 (mini) and m2 (gpu), [folded] as gui.json had them; [apps] opened (`id/app`).
  Future<void> boot(WidgetTester tester, {Set<String> folded = const {}, List<String> apps = const []}) async {
    t = FakeTransport();
    port = FakeSessionPort();
    t.onSend = (m) {
      final id = m['id'];
      switch (m['cmd']) {
        case 'hosts':
          t.emit({'event': 'hosts', 'req': m['req'], 'hosts': [
            {'id': 'm1', 'name': 'mini'},
            {'id': 'm2', 'name': 'gpu'},
          ]});
        case 'apps':
          t.emit(offline.contains(id)
              ? {'event': 'error', 'req': m['req'], 'error': 'connect timed out'}
              : {'event': 'apps', 'req': m['req'], 'id': id, 'path': 'lan', 'apps': [], 'capabilities': {'installed': true}, 'os': 'macos'});
        case 'terms':
          t.emit({'event': 'terms', 'req': m['req'], 'id': id, 'terms': [], 'hosts': []});
        case 'open':
          if (offline.contains(id)) {
            t.emit({'event': 'error', 'req': m['req'], 'error': 'offline'});
          } else if (holdOpen.contains(id)) {
            held.add(m);
          } else {
            answerOpen(m);
          }
      }
    };
    s = MainState(
      hub: HubClient(t),
      data: DataDir(tmp.path),
      prefs: UiPrefs(foldedDevices: {...folded}),
      port: port,
      clock: () => now,
    );
    await settle(tester);
    for (final a in apps) {
      final p = a.split('/');
      unawaited(s.openOrSwitch(p[0], p[1], p[1]));
      await settle(tester);
    }
  }

  /// The commands that went to the hub about device [id], in order.
  List<String> about(String id) => [for (final m in t.sent) if (m['id'] == id) '${m['cmd']}'];

  /// The `folded` lists the hub was told, in order.
  List<List<Object?>> foldedSaid() => [for (final m in t.sent) if (m['cmd'] == 'folded') m['ids'] as List<Object?>];

  int indexOf(bool Function(Map<String, dynamic>) f) => t.sent.indexWhere(f);

  /// Lets [d] pass for the state's timers (retries, staggers), with the hub's answers in between.
  Future<void> realWait(WidgetTester tester, Duration d) async {
    for (var i = 0; i < 4; i++) {
      await tester.pump(d ~/ 4);
      await settle(tester);
    }
  }

  testWidgets('folded last time: the hub hears the list before anything else, and nothing is asked of that device',
      (tester) async {
    await boot(tester, folded: {'m2'});
    expect(t.sent.first['cmd'], 'folded', reason: 'the hub waits for this list before it dials anything by itself');
    expect(t.sent.first['ids'], ['m2']);
    expect(about('m1'), contains('apps'), reason: 'the other device is read as before');
    expect(about('m2'), isEmpty);
    expect(s.lampOf('m2'), Lamp.notOpened);
    // Late words of the hub about it, and the asks of the device page and of a probe round: still nothing.
    t.emit({'event': 'presence', 'id': 'm2', 'online': true});
    t.emit({'event': 'terms', 'id': 'm2', 'terms': [], 'hosts': []});
    t.emit({'event': 'load', 'id': 'm2', 'history': [], 'cpu': 50});
    await settle(tester);
    s.probeAll();
    unawaited(s.probe('m2'));
    s.loadInstalled('m2');
    s.readApps('m2');
    await settle(tester);
    expect(about('m2'), isEmpty);
    expect(s.probes['m2'], isNull);
    expect(s.hub!.termLists['m2'], isNull);
    expect(s.hub!.loads['m2'], isNull);
    expect(s.lampOf('m1'), Lamp.active);
  });

  testWidgets('folding: the hub hears it first, its sessions close and stay closed, what was read of it goes',
      (tester) async {
    await boot(tester, apps: ['m2/a', 'm1/b']);
    port.emit(const ReadyEvent(1, 'x'));
    port.emit(const ReadyEvent(2, 'x'));
    t.emit({'event': 'terms', 'id': 'm2', 'terms': [], 'hosts': []});
    await settle(tester);
    expect(s.recordFor('m2/a')!.phase, Phase.live);
    t.sent.clear();

    s.foldDevice('m2', true);
    await settle(tester);
    expect(t.sent.first, {'cmd': 'folded', 'ids': ['m2']});
    final close = indexOf((m) => m['cmd'] == 'close' && m['sid'] == 1);
    expect(close, greaterThan(0), reason: 'closed after the hub heard the list');
    expect(t.sent[close]['reason'], 'background');
    final r = s.recordFor('m2/a')!;
    expect((r.phase, r.reason), (Phase.disconnected, deviceFoldedReason));
    expect(disconnectWord(r.reason), '在总览里折叠了');
    expect(r.frozen, isTrue, reason: 'its last frame stays');
    expect(s.recordFor('m1/b')!.phase, Phase.live, reason: 'the other device is not touched');
    expect(s.probes['m2'], isNull);
    expect(s.hub!.termLists['m2'], isNull);
    expect(s.lampOf('m2'), Lamp.notOpened);

    // Nothing automatic opens it again: a presence round, the network coming back, an automatic retry, the app
    // back from the background, time passing.
    t.emit({'event': 'presence', 'id': 'm2', 'online': true});
    t.emit({'event': 'net', 'level': 'down'});
    t.emit({'event': 'net', 'level': 'ok'});
    await settle(tester);
    await s.reconnect('m2/a', auto: true);
    await tester.runAsync(() async {
      await s.enterBackground();
      await s.enterForeground();
    });
    await realWait(tester, const Duration(milliseconds: 1500));
    expect(about('m2'), isEmpty);
    expect(s.recordFor('m2/a')!.phase, Phase.disconnected);
  });

  testWidgets('folding stops the hub waiting for it: a session waiting for the device lets go of it', (tester) async {
    await boot(tester, apps: ['m2/a']);
    port.emit(const ReadyEvent(1, 'x'));
    await settle(tester);
    offline = {'m2'};
    port.emit(const DisconnectedEvent(1, 'offline'));
    await settle(tester);
    await realWait(tester, const Duration(milliseconds: 1300));
    expect(t.sent.where((m) => m['cmd'] == 'watch').map((m) => m['on']).lastOrNull, isTrue,
        reason: 'waits for the device: the hub watches it');
    t.sent.clear();
    s.foldDevice('m2', true);
    await settle(tester);
    expect(t.sent.where((m) => m['cmd'] == 'watch').map((m) => (m['id'], m['on'])), [('m2', false)]);
    expect(s.recordFor('m2/a')!.retry, isNull);
  });

  testWidgets('opening it is 「重连」: the hub hears it, it is read afresh and what the fold closed comes back',
      (tester) async {
    await boot(tester, apps: ['m2/a']);
    port.emit(const ReadyEvent(1, 'x'));
    await settle(tester);
    s.foldDevice('m2', true);
    await settle(tester);
    t.sent.clear();

    s.foldDevice('m2', false);
    await settle(tester);
    await realWait(tester, const Duration(milliseconds: 300));
    expect(s.deviceFolded('m2'), isFalse);
    expect(t.sent.first, {'cmd': 'folded', 'ids': []});
    expect(t.sent.where((m) => m['cmd'] == 'apps').map((m) => (m['id'], m['fresh'])), [('m2', true)],
        reason: 'the same as 「重连」 in its menu');
    expect(about('m2'), contains('open'));
    expect(s.recordFor('m2/a')!.phase, isNot(Phase.disconnected));
    expect(s.hint, '已重连 gpu · 局域网');
    expect(s.lampOf('m2'), Lamp.active);
  });

  testWidgets('opened while the device is away: what the fold closed tries once, then waits for it', (tester) async {
    await boot(tester, apps: ['m2/a']);
    port.emit(const ReadyEvent(1, 'x'));
    await settle(tester);
    s.foldDevice('m2', true);
    await settle(tester);
    offline = {'m2'};
    t.sent.clear();
    s.foldDevice('m2', false);
    await settle(tester);
    await realWait(tester, const Duration(milliseconds: 500));
    expect(s.hint, '没连上 gpu：连接超时');
    expect(about('m2'), containsAllInOrder(['apps', 'open', 'watch']));
    expect(s.recordFor('m2/a')!.reason, isNot(deviceFoldedReason));
    expect(s.waitsForPeer(s.recordFor('m2/a')!), isTrue);
  });

  testWidgets('an open that answers after the fold is closed at once; the record stays as the fold left it',
      (tester) async {
    await boot(tester);
    holdOpen = {'m2'};
    unawaited(s.openOrSwitch('m2', 'a', 'a'));
    await settle(tester);
    expect(held, hasLength(1));
    s.foldDevice('m2', true);
    await settle(tester);
    expect(s.recordFor('m2/a')!.reason, deviceFoldedReason);
    t.sent.clear();
    answerOpen(held.single);
    await settle(tester);
    expect(t.sent.where((m) => m['cmd'] == 'close').map((m) => (m['sid'], m['reason'])), [(sid, 'background')]);
    expect(s.recordFor('m2/a')!.phase, Phase.disconnected);
  });

  testWidgets('what the user opens on a folded device opens the device first', (tester) async {
    await boot(tester, folded: {'m2'});
    t.sent.clear();
    unawaited(s.openOrSwitch('m2', 'a', 'a'));
    await settle(tester);
    expect(s.deviceFolded('m2'), isFalse);
    final unfold = indexOf((m) => m['cmd'] == 'folded' && (m['ids'] as List).isEmpty);
    final open = indexOf((m) => m['cmd'] == 'open' && m['id'] == 'm2');
    expect((unfold >= 0, open > unfold), (true, true), reason: 'the hub hears it before the open');
    expect(about('m2'), contains('apps'), reason: 'read afresh, as 「重连」');
  });

  testWidgets('a session\'s own 「重连」 opens its folded device; an automatic one does not', (tester) async {
    await boot(tester, apps: ['m2/a']);
    port.emit(const ReadyEvent(1, 'x'));
    await settle(tester);
    s.foldDevice('m2', true);
    await settle(tester);
    t.sent.clear();
    await s.reconnect('m2/a', auto: true);
    await settle(tester);
    expect(t.sent, isEmpty);
    unawaited(s.reconnect('m2/a'));
    await settle(tester);
    expect(s.deviceFolded('m2'), isFalse);
    expect(about('m2'), contains('open'));
  });

  testWidgets('本机 folding by itself is not the user folding a device: the hub hears no change', (tester) async {
    await boot(tester);
    final before = foldedSaid();
    s.openLocalColumn(false);
    s.openLocalColumn(true);
    s.openLocalColumn(false);
    await settle(tester);
    expect(foldedSaid(), before);
    expect(foldedSaid().every((l) => l.isEmpty), isTrue);
    expect(s.prefs.foldedDevices, isEmpty);
  });

  testWidgets('需要你: a folded device\'s are not shown, not even under 已忽略; opened again they are, and what was '
      'ignored is still ignored however long it was folded', (tester) async {
    await boot(tester, apps: ['m2/a', 'm2/b']);
    port.emit(const ReadyEvent(1, 'x'));
    port.emit(const ReadyEvent(2, 'x'));
    await settle(tester);
    // Two sessions the device itself ended: neither comes back by itself, both are 需要你.
    port.emit(const DisconnectedEvent(1, 'host says: a quit'));
    port.emit(const DisconnectedEvent(2, 'host says: b quit'));
    await settle(tester);
    expect(s.needs.map((n) => n.target), containsAll(['m2/a', 'm2/b']));
    s.ignoreNeed(s.needs.firstWhere((n) => n.target == 'm2/a'));
    expect(s.quietNeeds.map((n) => n.target), ['m2/a']);

    s.foldDevice('m2', true);
    await settle(tester);
    bool aboutM2(NeedItem n) => n.target.startsWith('m2') || n.device == 'm2';
    expect(s.needs.where(aboutM2), isEmpty);
    expect(s.quietNeeds.where(aboutM2), isEmpty);
    // Long past the minute after which a situation that is away is over.
    now = now.add(const Duration(minutes: 5));
    s.needs;
    now = now.add(const Duration(minutes: 5));
    s.needs;
    await settle(tester);

    s.foldDevice('m2', false);
    await settle(tester);
    expect(s.needs.map((n) => n.target), contains('m2/b'));
    expect(s.quietNeeds.map((n) => n.target), ['m2/a'], reason: 'its 忽略 went with the fold');
  });

  testWidgets('需要你: a folded device going offline or asking in a terminal is not shown', (tester) async {
    await boot(tester);
    t.emit({'event': 'terms', 'id': 'm2', 'terms': [
      {'id': 'term:pty:x', 'name': 'x', 'command': 'claude', 'activity': 1, 'dead': false,
       'ps': {'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'app': 'claude', 'seq': 1, 'question': 1}},
    ], 'hosts': []});
    await settle(tester);
    expect(s.needs.where((n) => n.device == 'm2'), isNotEmpty);
    s.foldDevice('m2', true);
    t.emit({'event': 'presence', 'id': 'm2', 'online': false, 'error': 'connect timed out'});
    await settle(tester);
    expect(s.needs.where((n) => n.device == 'm2' || n.target == 'm2'), isEmpty);
    expect(s.needCount, 0);
  });

  testWidgets('the queue: a folded device\'s lines are not shown; opened again they are', (tester) async {
    await boot(tester);
    s.hintHistory
      ..add(HintRecord('mini 的一行', now, device: 'm1'))
      ..add(HintRecord('gpu 的一行', now, device: 'm2'))
      ..add(HintRecord('没有设备的一行', now));
    s.foldDevice('m2', true);
    expect(s.queueRows.map((r) => r.text), ['mini 的一行', '没有设备的一行']);
    s.foldDevice('m2', false);
    await settle(tester);
    expect(s.queueRows.map((r) => r.text), contains('gpu 的一行'));
  });

  testWidgets('全部打开 leaves a folded device alone and says so', (tester) async {
    await boot(tester, folded: {'m2'});
    final p = s.createProject('甲')!;
    s.addMember(p.id, const AppRef('m1', 'a', 'a'));
    s.addMember(p.id, const AppRef('m2', 'b', 'b'));
    t.sent.clear();
    s.openAll(p.id);
    await settle(tester);
    expect(about('m2'), isEmpty);
    expect(about('m1'), contains('open'));
    expect(s.deviceFolded('m2'), isTrue);
    expect(s.hint, contains('gpu 折叠着，跳过 1 个'));
    await tester.pump(const Duration(seconds: 30));
  });

  testWidgets('全景: a folded column says 没连接, and its menu offers 展开 (its 「重连」) but nothing that needs the device',
      (tester) async {
    tester.view.physicalSize = const Size(1194, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    await boot(tester, folded: {'m2'});
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 700, child: Overview(state: s))));
    await tester.pump();
    final strip = find.byKey(const Key('column-m2-folded'));
    expect(strip, findsOneWidget);
    await tester.tapAt(tester.getCenter(strip), buttons: kSecondaryMouseButton);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.descendant(of: find.byKey(const Key('column-menu-fold-m2')), matching: find.text('展开')), findsOneWidget);
    expect(find.byKey(const Key('column-menu-reconnect-m2')), findsNothing);
    expect(find.byKey(const Key('column-menu-components-m2')), findsNothing);
    final col = deviceColumns(hosts: s.hub!.hosts, probes: s.probes, entries: const [], name: s.deviceName, folded: s.prefs.foldedDevices)
        .firstWhere((c) => c.id == 'm2');
    expect((col.lamp, col.word), (Lamp.notOpened, '没连接'));
    await tester.tap(find.byKey(const Key('column-menu-fold-m2')));
    await tester.pump();
    await settle(tester);
    expect(s.deviceFolded('m2'), isFalse);
    expect(t.sent.where((m) => m['cmd'] == 'apps' && m['id'] == 'm2').map((m) => m['fresh']), [true]);
  });

  testWidgets('设备 page: a folded device says so and offers 「重连」, which opens it', (tester) async {
    await boot(tester, folded: {'m2'});
    s.selectDevice('m2');
    await tester.pumpWidget(wrap(SizedBox(width: 800, height: 700, child: DevicesTab(state: s, local: const Text('local')))));
    await tester.pump();
    await settle(tester);
    expect(find.byKey(const Key('folded-words-m2')), findsOneWidget);
    expect(about('m2'), isEmpty, reason: 'looking at its page reads nothing of it');
    await tester.tap(find.byKey(const Key('folded-reconnect-m2')));
    await settle(tester);
    expect(s.deviceFolded('m2'), isFalse);
    expect(about('m2'), contains('apps'));
  });

  testWidgets('phone 设备 page: a device folded on the pad form says so and opens from there', (tester) async {
    await boot(tester, folded: {'m2'});
    await tester.pumpWidget(wrap(SizedBox(width: 400, height: 800, child: DeviceList(state: s, nav: PhoneNav(s)))));
    await tester.pump();
    expect(find.byKey(const Key('phone-folded-m2')), findsOneWidget);
    expect(find.byKey(const Key('phone-folded-m1')), findsNothing);
    await tester.tap(find.byKey(const Key('phone-folded-reconnect-m2')));
    await settle(tester);
    expect(s.deviceFolded('m2'), isFalse);
    expect(about('m2'), contains('apps'));
  });

  test('HubClient: a folded device\'s pushed words are not kept, an answer to a request about it still comes; a hub '
      'started again hears the list first', () async {
    final t1 = FakeTransport();
    final h = HubClient(t1);
    s = MainState(hub: h, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort()); // for tearDown
    t1.emit({'event': 'terms', 'id': 'm2', 'terms': [], 'hosts': []});
    t1.emit({'event': 'load', 'id': 'm2', 'history': [], 'cpu': 1});
    await Future<void>.delayed(Duration.zero);
    expect((h.termLists['m2'], h.loads['m2']), isNot((null, null)));
    h.fold({'m2'});
    expect(t1.sent.last, {'cmd': 'folded', 'ids': ['m2']});
    expect((h.termLists['m2'], h.loads['m2']), (null, null), reason: 'what was kept of it goes with the fold');
    for (final e in ['presence', 'path', 'screen', 'terms', 'load', 'components', 'ai_usage', 'labels']) {
      t1.emit({'event': e, 'id': 'm2', 'online': true, 'path': 'lan', 'terms': [], 'hosts': [], 'components': [], 'labels': {}});
    }
    await Future<void>.delayed(Duration.zero);
    expect(h.takePresence(), isEmpty);
    expect(h.takePaths(), isEmpty);
    expect([h.termLists['m2'], h.loads['m2'], h.components['m2'], h.screens['m2'], h.hostPaths['m2']], everyElement(isNull));
    final asked = h.apps('m2');
    t1.emit({'event': 'apps', 'req': t1.sent.last['req'], 'id': 'm2', 'path': 'lan', 'apps': []});
    expect((await asked).apps, isEmpty, reason: 'the user\'s own request is answered');

    final t2 = FakeTransport();
    await h.restart(() => t2);
    expect(t2.sent.first, {'cmd': 'folded', 'ids': ['m2']});
    h.fold({});
    expect(t2.sent.last, {'cmd': 'folded', 'ids': []});
  });
}
