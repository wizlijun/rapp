// 公共服务连不上的提示条 (spec 2026-12-18-rapp-service-down-banner): the relay down 30 s shows the bar with its cause and
// no dialog; back sooner shows nothing; back later says 「中继恢复了」; a LAN-only user never sees it; the devices the
// relay keeps away say 「中继连不上」; the center service and the share link service use the same bar.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/service_client.dart' show ServiceException, ServiceStatus;
import 'package:rapp/shares.dart' show shareErrorHidesInput, shareErrorText;
import 'package:rapp/state/service_watch.dart';
import 'package:rapp/state/state_link.dart' show StateLinkError;
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/term/files_api.dart' show FileError;
import 'package:rapp/term/link_api.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/overview_model.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/service_bar.dart';
import 'package:rapp/ui/service_feed.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

const _relay = 'relay.example.com:22028';
const _line = '中继连不上（relay.example.com:22028，连接超时），走中继的设备暂时连不上；同一局域网的照常用';

Future<void> _flush() async {
  for (var i = 0; i < 4; i++) {
    await Future<void>.delayed(Duration.zero);
  }
}

class _Link implements LinkApi {
  Object? fail;
  int calls = 0;
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    calls++;
    final f = fail;
    if (f != null) throw f;
    return const Linked('https://share.example.com/s/abc');
  }
}

void main() {
  group('serviceCause', () {
    test('tells the five kinds apart', () {
      expect(serviceCause('relay unreachable: timed out'), causeTimeout);
      expect(serviceCause('no reply'), causeTimeout);
      expect(serviceCause(const StateLinkError(0)), causeTimeout);
      expect(serviceCause(TimeoutException('x')), causeTimeout);
      expect(serviceCause('relay unreachable: Connection refused (os error 61)'), causeRefused);
      expect(serviceCause(const SocketException('Connection refused', osError: OSError('Connection refused', 61))), causeRefused);
      expect(serviceCause('relay identity mismatch'), causeKey);
      expect(serviceCause('bad key'), causeKey);
      expect(serviceCause('key changed'), causeKey);
      expect(serviceCause(const HandshakeException('CERTIFICATE_VERIFY_FAILED')), causeKey);
      expect(serviceCause('relay unreachable: failed to lookup address information: nodename nor servname provided'), causeDns);
      expect(serviceCause(const SocketException("Failed host lookup: 'center.example'")), causeDns);
      // Anything else: as it is, without its prefix.
      expect(serviceCause('relay unreachable: invalid remote address: 10.0.0.2:0'), 'invalid remote address: 10.0.0.2:0');
      expect(serviceCause('no worker'), '没有回应');
      expect(serviceCause(const StateLinkError(502)), '服务回了 HTTP 502');
      expect(serviceCause(null), causeUnknown);
    });

    test('the line names the service, the address, the cause and what still works', () {
      expect(serviceDownLine(PublicService.relay, addr: _relay, error: 'relay unreachable: timed out'), _line);
      expect(serviceDownLine(PublicService.center, addr: '10.0.0.5:8102', error: 'Connection refused'),
          '中心服务连不上（10.0.0.5:8102，拒绝连接），设置和记录暂时不同步；本机的照常用');
      expect(serviceDownLine(PublicService.shareLink, addr: 'share.example.com', error: 'no worker'),
          '分享外链服务连不上（share.example.com，没有回应），暂时生成不了外链；其他照常用');
    });
  });

  group('ServiceWatch', () {
    late DateTime now;
    late ServiceWatch w;
    setUp(() {
      now = DateTime(2026, 12, 18, 14);
      w = ServiceWatch(clock: () => now);
    });
    tearDown(() => w.dispose());

    const down = ServiceReading(needed: true, ok: false, error: 'relay unreachable: timed out', addr: _relay);
    const up = ServiceReading(needed: true, ok: true, addr: _relay);

    test('down 30 s on end shows the bar; 29 s does not', () {
      w.feed(PublicService.relay, down);
      now = now.add(const Duration(seconds: 29));
      w.tick();
      expect(w.bars, isEmpty);
      now = now.add(const Duration(seconds: 1));
      w.tick();
      expect(w.bars, [PublicService.relay]);
    });

    test('back within 30 s: no bar, nothing said', () {
      w.feed(PublicService.relay, down);
      now = now.add(const Duration(seconds: 20));
      w.feed(PublicService.relay, up);
      now = now.add(const Duration(seconds: 20));
      w.tick();
      expect(w.bars, isEmpty);
      expect(w.recovered, isEmpty);
      // A new failure starts the count again.
      w.feed(PublicService.relay, down);
      now = now.add(const Duration(seconds: 29));
      w.tick();
      expect(w.bars, isEmpty);
    });

    test('back after the bar: it goes, 「中继恢复了」 for 8 s', () {
      w.feed(PublicService.relay, down);
      now = now.add(const Duration(seconds: 31));
      w.tick();
      w.collapse(PublicService.relay);
      expect(w.marks, [PublicService.relay]);
      w.feed(PublicService.relay, up);
      expect(w.bars, isEmpty);
      expect(w.marks, isEmpty);
      expect(w.recovered, [PublicService.relay]);
      expect(serviceRecoveredLine(PublicService.relay), '中继恢复了');
      now = now.add(const Duration(seconds: 8));
      w.tick();
      expect(w.recovered, isEmpty);
    });

    test('not needed: no bar however long it is down, and none said back', () {
      w.feed(PublicService.relay, const ServiceReading(needed: false, ok: false, error: 'timed out'));
      now = now.add(const Duration(minutes: 5));
      w.tick();
      expect(w.bars, isEmpty);
      w.feed(PublicService.relay, down);
      now = now.add(const Duration(seconds: 31));
      w.tick();
      expect(w.bars, [PublicService.relay]);
      w.feed(PublicService.relay, const ServiceReading(needed: false));
      expect([...w.bars, ...w.recovered], isEmpty);
    });

    test('the details say since when, the last success, who is cut off and the next try', () {
      w.feed(PublicService.relay, up);
      now = now.add(const Duration(seconds: 5));
      w.feed(
          PublicService.relay,
          ServiceReading(
              needed: true, ok: false, error: 'timed out', addr: _relay, affected: const ['书房 Mac'], nextTry: now.add(const Duration(seconds: 40))));
      now = now.add(const Duration(seconds: 30));
      expect(serviceDetailLines(PublicService.relay, w.of(PublicService.relay), now), [
        '从 14:00:05 起连不上',
        '最后一次连上：14:00:00',
        '受影响的设备：书房 Mac',
        '正在重试，下一次 14:00:45（10 秒后）',
      ]);
    });

    test('its own timer puts the bar up when the time comes, with no one feeding it', () async {
      final real = ServiceWatch(downAfter: const Duration(milliseconds: 50));
      addTearDown(real.dispose);
      var told = 0;
      real.addListener(() => told++);
      real.feed(PublicService.relay, down);
      expect(real.bars, isEmpty);
      await Future<void>.delayed(const Duration(milliseconds: 150));
      expect(real.bars, [PublicService.relay]);
      expect(told, greaterThan(0));
    });

    test('the share link service is forgotten 10 minutes after the last link', () {
      w.feed(PublicService.shareLink, shareLinkReading(made: false, why: 'no worker', base: 'https://share.example.com')!);
      now = now.add(const Duration(seconds: 30));
      w.tick();
      expect(w.bars, [PublicService.shareLink]);
      now = now.add(shareLinkForgetAfter);
      w.tick();
      expect([...w.bars, ...w.marks, ...w.recovered], isEmpty);
    });
  });

  group('who needs the relay', () {
    const lan = HubHost('m1', '书房 Mac', lan: ['192.168.1.5:22028']);
    const far = HubHost('m2', '公司 Mac');
    ServiceReading read({required Set<String> offline, bool relaySet = true, Map<String, String> paths = const {}, bool computer = false,
            List<HubHost> hosts = const [lan, far], Set<String> folded = const {}}) =>
        relayReading(
          relaySet: relaySet,
          computer: computer,
          net: const NetStatus(NetLevel.down, null, 0, error: 'relay unreachable: timed out'),
          accessRelay: _relay,
          hosts: hosts,
          offline: offline.contains,
          folded: folded.contains,
          paths: paths,
          name: (id) => hosts.firstWhere((h) => h.id == id).name,
        );

    test('LAN only: no relay set, or every device connected on the LAN', () {
      expect(read(offline: {'m2'}, relaySet: false).needed, isFalse);
      expect(read(offline: const {}, paths: const {'m1': 'lan', 'm2': 'lan'}).needed, isFalse);
      // A folded device is left alone: it needs nothing.
      expect(read(offline: {'m2'}, folded: {'m2'}, paths: const {'m1': 'lan'}).needed, isFalse);
      // A phone with no devices needs no relay; a computer does (others reach it through the relay).
      expect(read(offline: const {}, hosts: const []).needed, isFalse);
      expect(read(offline: const {}, hosts: const [], computer: true).needed, isTrue);
    });

    test("only this computer's way out fails (2026-12-18): the bar says so, sessions are not cut off", () {
      const svc = ServiceStatus(
          relayAddr: _relay,
          relay: 'connected',
          hasKey: true,
          relayOut: 'error',
          relayOutError: 'relay unreachable: timed out');
      const hubOk = NetStatus(NetLevel.ok, 40, 0);
      expect(relayOk(svc, hubOk), isFalse);
      final r = relayReading(
        relaySet: true,
        computer: true,
        service: svc,
        net: hubOk,
        hosts: const [lan, far],
        offline: (id) => false,
        folded: (id) => false,
        paths: const {'m1': 'lan', 'm2': 'relay'},
        name: (id) => id,
      );
      expect((r.needed, r.ok, r.effect), (true, false, relayOutEffect));
      expect(r.affected, isEmpty);
      expect(serviceDownLine(PublicService.relay, addr: r.addr, error: r.error, effect: r.effect),
          '本机的服务连不上中继（relay.example.com:22028，连接超时），端口映射和读别的设备的端口暂时用不了；远程桌面和终端照常');
      expect(relayCutIds(relaySet: true, service: svc, net: hubOk, hosts: const [lan, far], offline: (id) => true, folded: (id) => false),
          isEmpty);
      // The relay itself down too: the usual words.
      final both = relayReading(
        relaySet: true,
        computer: true,
        service: svc,
        net: const NetStatus(NetLevel.down, null, 1, error: 'relay unreachable: timed out'),
        hosts: const [far],
        offline: (id) => true,
        folded: (id) => false,
        name: (id) => id,
      );
      expect(both.effect, isNull);
    });

    test("a port list that ran out of time while the way out failed says 中继连不上, not 离线", () {
      expect(shareErrorText(ServiceException('relay unreachable')), '中继连不上，读不到它的端口');
      expect(shareErrorHidesInput(ServiceException('relay unreachable')), isTrue);
      expect(shareErrorText(ServiceException('offline')), '离线，读不到它的端口');
    });

    test('a device not connected needs it, and is the one cut off', () {
      final r = read(offline: {'m2'}, paths: const {'m1': 'lan'});
      expect((r.needed, r.ok), (true, false));
      expect(r.affected, ['公司 Mac']);
    });

    test('the service and the hub each have a say', () {
      const svc = ServiceStatus(relayAddr: _relay, relay: 'error', relayError: 'relay unreachable: timed out', hasKey: true);
      expect(relayOk(svc, const NetStatus(NetLevel.strong, 20, 0)), isFalse);
      expect(relayOk(const ServiceStatus(relayAddr: _relay, relay: 'connected', hasKey: true), null), isTrue);
      expect(relayOk(const ServiceStatus(relayAddr: _relay, relay: 'connecting', hasKey: true), null), isNull);
      expect(relayOk(null, const NetStatus(NetLevel.down, null, 0)), isFalse);
    });

    test('the device column says 「中继连不上」, not 「离线」, and a device off with the relay fine says 离线', () {
      final probes = {'m1': DeviceProbe(Lamp.offline, '离线'), 'm2': DeviceProbe(Lamp.offline, '离线')};
      final cut = relayCutIds(
          relaySet: true,
          net: const NetStatus(NetLevel.down, null, 0),
          hosts: const [lan, far],
          offline: (id) => true,
          folded: (id) => false);
      expect(cut, {'m1', 'm2'});
      final cols = deviceColumns(hosts: const [lan, far], probes: probes, entries: const [], name: (id) => id, relayCut: {'m2'});
      expect([for (final c in cols) (c.word, c.lamp)], [
        (cols.first.word, Lamp.active),
        ('离线', Lamp.offline),
        ('中继连不上', Lamp.disconnected),
      ]);
      // As out of reach as an offline one: nothing on it can be opened.
      expect([for (final c in cols.skip(1)) (c.offline, c.relayCut)], [(true, false), (true, true)]);
      expect(
          relayCutIds(
              relaySet: true,
              net: const NetStatus(NetLevel.ok, 30, 0),
              hosts: const [lan, far],
              offline: (id) => true,
              folded: (id) => false),
          isEmpty);
    });
  });

  group('on the overview', () {
    late Directory tmp;
    late FakeTransport t;
    late MainState s;
    late DateTime now;

    setUp(() {
      tmp = Directory.systemTemp.createTempSync('service_down_test');
      now = DateTime(2026, 12, 18, 14);
    });
    tearDown(() {
      s.dispose();
      tmp.deleteSync(recursive: true);
    });

    Future<void> emit(WidgetTester tester, Map<String, dynamic> m) async {
      t.emit(m);
      await tester.runAsync(_flush);
      await tester.pump();
    }

    Future<void> boot(WidgetTester tester, {FakeStateSync? sync, bool phone = false}) async {
      tester.view.physicalSize = phone ? const Size(390, 844) : const Size(1400, 900);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      t = FakeTransport();
      final hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': 'm1', 'name': '书房 Mac'},
          {'id': 'm2', 'name': '公司 Mac'},
        ],
      });
      await tester.runAsync(_flush);
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync, clock: () => now);
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(body: phone ? HomeScreen(state: s, nav: PhoneNav(s)) : Overview(state: s)),
      ));
      await emit(tester, {'event': 'access', 'relay': _relay, 'has_key': true, 'name': 'me'});
    }

    /// The relay down from now: m2 (outside) offline for it, m1 on the LAN.
    Future<void> relayDown(WidgetTester tester) async {
      s.setRelaySet(true);
      await emit(tester, {'event': 'presence', 'id': 'm1', 'online': true});
      await emit(tester, {'event': 'path', 'id': 'm1', 'path': 'lan'});
      await emit(tester, {'event': 'presence', 'id': 'm2', 'online': false, 'error': 'relay unreachable: timed out'});
      await emit(tester, {'event': 'net', 'level': 'down', 'loss': 1, 'error': 'relay unreachable: timed out', 'retry_in_ms': 4000});
    }

    /// Lets the watch's own timers (「恢复了」 going) run out before the test ends.
    Future<void> settle(WidgetTester tester) async {
      now = now.add(const Duration(minutes: 11));
      s.serviceWatch.tick();
      await tester.pump(const Duration(minutes: 11));
    }

    Future<void> later(WidgetTester tester, int secs) async {
      now = now.add(Duration(seconds: secs));
      s.serviceWatch.tick();
      await tester.pump();
    }

    testWidgets('relay down 30 s: the bar at the top with its cause, no dialog; details, retry; back: 「中继恢复了」',
        (tester) async {
      await boot(tester);
      await relayDown(tester);
      await later(tester, 29);
      expect(find.byKey(const Key('service-bar-relay')), findsNothing);
      await later(tester, 1);
      expect(find.byKey(const Key('service-bar-relay')), findsOneWidget);
      expect(find.text(_line), findsOneWidget);
      expect(find.byKey(const Key('service-warn-relay')), findsOneWidget);
      // The first thing in the overview, at its top.
      expect(tester.getTopLeft(find.byKey(const Key('service-bar-relay'))).dy, lessThan(40));
      expect(find.byType(Dialog), findsNothing);
      expect(find.byType(AlertDialog), findsNothing);
      expect(find.byType(BottomSheet), findsNothing);
      // The device it keeps away says so.
      expect(s.relayCut, contains('m2'));
      expect(find.text('中继连不上'), findsWidgets);

      // The hub dialed again and failed again: its next dial is in 4 s.
      await emit(tester, {'event': 'net', 'level': 'down', 'loss': 1, 'error': 'relay unreachable: timed out', 'retry_in_ms': 4000});
      await tester.tap(find.byKey(const Key('service-bar-tap-relay')));
      await tester.pump();
      expect(find.text('正在重试，下一次 14:00:34（4 秒后）'), findsOneWidget);
      expect(find.text('从 14:00:00 起连不上'), findsOneWidget);
      expect(find.text('这次打开 rApp 以后还没连上过'), findsOneWidget);
      expect(find.text('受影响的设备：公司 Mac'), findsOneWidget);
      expect(find.byType(Dialog), findsNothing);
      t.sent.clear();
      await tester.tap(find.byKey(const Key('service-retry-relay')));
      await tester.pump();
      expect(t.sent.map((m) => m['cmd']), contains('net_changed'));

      await tester.tap(find.byKey(const Key('service-collapse-relay')));
      await tester.pump();
      expect(find.byKey(const Key('service-bar-relay')), findsNothing);
      expect(find.byKey(const Key('service-mark-relay')), findsOneWidget);
      expect(serviceTrayLine(s.serviceWatch), '⚠ 中继连不上');

      await emit(tester, {'event': 'net', 'level': 'ok', 'rtt_ms': 40, 'loss': 0});
      expect(find.byKey(const Key('service-bar-relay')), findsNothing);
      expect(find.byKey(const Key('service-mark-relay')), findsNothing);
      expect(find.text('中继恢复了'), findsOneWidget);
      expect(serviceTrayLine(s.serviceWatch), isNull);
      await later(tester, 8);
      expect(find.text('中继恢复了'), findsNothing);
      expect(find.byType(Dialog), findsNothing);
      await settle(tester);
    });

    testWidgets('relay back within 30 s: no bar, nothing said', (tester) async {
      await boot(tester);
      await relayDown(tester);
      await later(tester, 20);
      await emit(tester, {'event': 'net', 'level': 'ok', 'rtt_ms': 40, 'loss': 0});
      await later(tester, 30);
      expect(find.byKey(const Key('service-bars')), findsNothing);
      expect(find.text('中继恢复了'), findsNothing);
      await settle(tester);
    });

    testWidgets('LAN only: no relay set, or every device on the LAN: no bar however long', (tester) async {
      await boot(tester);
      await emit(tester, {'event': 'presence', 'id': 'm1', 'online': true});
      await emit(tester, {'event': 'path', 'id': 'm1', 'path': 'lan'});
      await emit(tester, {'event': 'presence', 'id': 'm2', 'online': true});
      await emit(tester, {'event': 'path', 'id': 'm2', 'path': 'lan'});
      await emit(tester, {'event': 'net', 'level': 'down', 'loss': 1, 'error': 'relay unreachable: timed out'});
      await later(tester, 120);
      expect(find.byKey(const Key('service-bars')), findsNothing);
      // With the relay set, still nothing: both are on the LAN.
      s.setRelaySet(true);
      await later(tester, 120);
      expect(find.byKey(const Key('service-bars')), findsNothing);
      expect(s.relayCut, isEmpty);
      await settle(tester);
    });

    testWidgets('center service unreachable 30 s: the same bar, its own cause', (tester) async {
      final sync = FakeStateSync(tmp.path);
      await boot(tester, sync: sync);
      sync
        ..url = Uri.parse('http://10.0.0.5:8102')
        ..status = StateStatus.unreachable
        ..lastError = const SocketException('Connection refused', osError: OSError('Connection refused', 61))
        ..nextTry = now.add(const Duration(seconds: 8))
        ..notifyListeners();
      await tester.pump();
      await later(tester, 30);
      expect(find.text('中心服务连不上（10.0.0.5:8102，拒绝连接），设置和记录暂时不同步；本机的照常用'), findsOneWidget);
      expect(find.byKey(const Key('service-bar-center')), findsOneWidget);
      expect(find.byKey(const Key('service-warn-center')), findsOneWidget);
      expect(find.byType(Dialog), findsNothing);
      sync
        ..status = StateStatus.connected
        ..notifyListeners();
      await tester.pump();
      expect(find.byKey(const Key('service-bar-center')), findsNothing);
      expect(find.text('中心服务恢复了'), findsOneWidget);
      await settle(tester);
    });

    testWidgets('share link service not answering 30 s: the same bar, its own cause; 重试 makes the link again', (tester) async {
      await boot(tester);
      final inner = _Link()..fail = const LinkError('no worker');
      final api = WatchedLinkApi(inner, s.serviceWatch, base: () => 'https://share.example.com', copy: (_) async {});
      await expectLater(api.link('m1', path: '/a.md', settings: const {}), throwsA(isA<FileError>()));
      await later(tester, 30);
      expect(find.text('分享外链服务连不上（share.example.com，没有回应），暂时生成不了外链；其他照常用'), findsOneWidget);
      expect(find.byKey(const Key('service-warn-shareLink')), findsOneWidget);
      expect(find.byType(Dialog), findsNothing);
      // A wrong key says nothing about whether it answers.
      inner.fail = const LinkError('bad key');
      await expectLater(api.link('m1', path: '/a.md', settings: const {}), throwsA(isA<FileError>()));
      expect(find.byKey(const Key('service-bar-shareLink')), findsOneWidget);
      inner.fail = null;
      await tester.tap(find.byKey(const Key('service-bar-tap-shareLink')));
      await tester.pump();
      await tester.runAsync(() => s.serviceWatch.retry(PublicService.shareLink));
      await tester.pump();
      expect(inner.calls, 3);
      expect(find.byKey(const Key('service-bar-shareLink')), findsNothing);
      expect(find.text('分享外链服务恢复了'), findsOneWidget);
      await settle(tester);
    });

    testWidgets('on the phone: the bar at the top of home, the plain offline line gives way', (tester) async {
      await boot(tester, phone: true);
      await relayDown(tester);
      await later(tester, 30);
      expect(find.text(_line), findsOneWidget);
      expect(find.text('连不上，通了自动恢复'), findsNothing);
      // 我的设备 says it in words too.
      expect(find.byKey(const Key('phone-relay-cut-m2')), findsOneWidget);
      expect(tester.getTopLeft(find.byKey(const Key('service-bar-relay'))).dy, lessThan(80));
      expect(find.byType(Dialog), findsNothing);
    });
  });
}
