import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/pages/sec_model.dart';
import 'package:rapp/pages/sec_source.dart';
import 'package:rapp/service_client.dart';

import '../fakes.dart';
import 'sec_fixture.dart';

/// A service that answers the 安全巡检 commands as the plan's 「数据约定」 says.
class _SecService {
  late ServerSocket server;
  final received = <Map<String, dynamic>>[];
  Map<String, dynamic> Function(Map<String, dynamic> cmd)? answer;

  Future<void> start() async {
    server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((s) {
      var authed = false;
      s.cast<List<int>>().transform(utf8.decoder).transform(const LineSplitter()).listen((line) {
        final m = jsonDecode(line) as Map<String, dynamic>;
        if (!authed) {
          authed = true;
          return;
        }
        received.add(m);
        s.write('${jsonEncode(answer?.call(m) ?? {'ok': false, 'error': 'unknown cmd'})}\n');
      }, onError: (_) {});
    });
  }
}

void main() {
  group('the service', () {
    late _SecService svc;
    late ServiceMonitor m;
    // Who sums up, as this computer's service says: `me`, `elsewhere` (Brece M4, 123456789) or `nobody`.
    var here = 'me';
    Map<String, dynamic> statusOf() => switch (here) {
          'me' => secLsFixture()['status'] as Map<String, dynamic>,
          'elsewhere' => secLsFixture(me: false)['status'] as Map<String, dynamic>,
          _ => {...(secLsFixture(me: false)['status'] as Map<String, dynamic>)}..remove('summarizer'),
        };
    setUp(() async {
      here = 'me';
      svc = _SecService();
      await svc.start();
      m = ServiceMonitor(readToken: () async => 'tok', port: svc.server.port, retry: const Duration(milliseconds: 50));
      svc.answer = (c) => switch (c['cmd']) {
            'status' => {'ok': true, 'id': '123456789', 'name': 'Brece M4'},
            'subscribe' => {'ok': true},
            'sec_status' => {'ok': true, ...(secLsFixture()['status'] as Map<String, dynamic>)},
            'sec_ls' when c['device'] == null => {...secLsFixture(), 'status': statusOf()},
            'sec_ls' => secLsFixture(),
            // Not summed up here: phase 1's report of the relay only.
            'sec_scan' when c['device'] == null && here != 'me' =>
              {'ok': true, 'report': {'findings': [], 'coverage': []}, 'relay_only': true, 'status': statusOf()},
            'sec_show' => {'ok': true, 'finding': (secLsFixture()['findings'] as List).first},
            'sec_scan' when c['device'] == 'away' => {'ok': false, 'error': 'not_summarizer', 'summarizer': {'device': '1', 'name': 'PodcastMan'}},
            'sec_scan' => {'ok': true, 'report': {'findings': [], 'coverage': []}, 'status': secLsFixture()['status']},
            'sec_on' when c['take'] != true => {'ok': false, 'error': 'held', 'summarizer': {'device': '2', 'name': 'PodcastMan'}},
            'sec_on' || 'sec_off' => {'ok': true, ...(secLsFixture()['status'] as Map<String, dynamic>)},
            'sec_act' => {'ok': true, 'finding': {...((secLsFixture()['findings'] as List).first as Map), 'state': '正常'}},
            'sec_revoke' when c['target'] == 'deadbeef00112233' =>
              {'ok': true, 'changed': true, 'fp': 'deadbeef00112233', 'msg': '已吊销 deadbeef00112233。它要重新添加才能再用'},
            'sec_revoke' => {'ok': false, 'error': 'own_device', 'msg': '这是本机，不能吊销自己'},
            'host_send' when c['text'] == 'queued' => {'ok': true, 'queued': true, 'id': 1, 'pos': 1},
            'host_send' when c['text'] == 'none' => {'ok': false, 'error': 'no host', 'code': 'no host'},
            'host_send' => {'ok': true, 'term': 'term:pty:00000000000000bb', 'name': 'Host'},
            _ => {'ok': false, 'error': 'unknown cmd'},
          };
      m.start();
      final end = DateTime.now().add(const Duration(seconds: 5));
      while (m.status == null && DateTime.now().isBefore(end)) {
        await Future<void>.delayed(const Duration(milliseconds: 10));
      }
    });
    tearDown(() async {
      m.dispose();
      await svc.server.close();
    });

    Map<String, dynamic> last(String cmd) => svc.received.lastWhere((r) => r['cmd'] == cmd);

    test('each command sends its fields, and reads its reply', () async {
      expect((await m.secStatus()).summarizer!.name, 'Brece M4');
      expect((await m.secLs(days: 90, device: '123456789')).findings.length, 3);
      expect(last('sec_ls'), {'cmd': 'sec_ls', 'days': 90, 'device': '123456789'});
      expect((await m.secShow('6f04830ce915'))!.from!.ip, '27.38.10.20');
      expect(last('sec_show'), {'cmd': 'sec_show', 'id': '6f04830ce915'});
      expect((await m.secScan()).status!.me, isTrue);
      expect((await m.secScan(device: 'away')).elsewhere!.name, 'PodcastMan');
      expect(last('sec_scan'), {'cmd': 'sec_scan', 'device': 'away'});
      expect((await m.secOn()).heldBy!.name, 'PodcastMan');
      expect(last('sec_on'), {'cmd': 'sec_on'});
      expect((await m.secOn(take: true, everyH: 6, daily: '08:30')).status!.me, isTrue);
      expect(last('sec_on'), {'cmd': 'sec_on', 'every_h': 6, 'daily': '08:30', 'take': true});
      expect((await m.secOff()).on, isTrue);
      final f = await m.secAct(device: '123456789', id: '6f04830ce915', act: 'ok');
      expect(f!.state, '正常');
      expect(last('sec_act'), {'cmd': 'sec_act', 'device': '123456789', 'id': '6f04830ce915', 'act': 'ok'});
      await m.secAct(id: '6f04830ce915', act: 'ok');
      expect(last('sec_act'), {'cmd': 'sec_act', 'id': '6f04830ce915', 'act': 'ok'}, reason: 'no device: this one');
    });

    test('交给 Host: host_send with the words only; queued is taken, no Host throws', () async {
      final src = LocalSecSource(m);
      await src.handToHost(secHandWords);
      expect(last('host_send'), {'cmd': 'host_send', 'text': secHandWords}, reason: 'no caller, no device: this computer\'s Host');
      await m.hostSend('queued');
      await expectLater(m.hostSend('none'), throwsA(isA<ServiceException>()));
      expect(() => HubSecSource(HubClient(FakeTransport()), devices: () => []).handToHost('x'), throwsUnsupportedError);
    });

    test('吊销: sec_revoke from this computer even when another sums up; a refusal is an answer; done reads the devices again', () async {
      here = 'elsewhere';
      var after = 0;
      final s = LocalSecSource(m, onRevoked: () async => after++);
      await s.list();
      final ok = await s.revoke('deadbeef00112233');
      expect((ok.ok, ok.changed, ok.fp), (true, true, 'deadbeef00112233'));
      final sent = svc.received.where((c) => c['cmd'] == 'sec_revoke').toList();
      expect(sent.single, {'cmd': 'sec_revoke', 'target': 'deadbeef00112233', 'req': ?sent.single['req']});
      expect(after, 1);
      final no = await s.revoke('123456789');
      expect((no.ok, no.error, no.msg), (false, 'own_device', '这是本机，不能吊销自己'));
      expect(after, 1, reason: 'nothing changed');
      expect(() => HubSecSource(HubClient(FakeTransport()), devices: () => const []).revoke('x'), throwsUnsupportedError);
    });

    test('summing up here, nothing names a device', () async {
      final src = LocalSecSource(m);
      await src.list();
      expect(svc.received.where((r) => r['cmd'] == 'sec_ls').map((r) => r['device']), [null]);
      expect((await src.scan()).status!.me, isTrue);
      expect(last('sec_scan').containsKey('device'), isFalse);
      await src.act('6f04830ce915', 'ok');
      expect(last('sec_act').containsKey('device'), isFalse, reason: 'a blank device is no name');
    });

    test('another sums up: the list, the run and the buttons go there', () async {
      here = 'elsewhere';
      final src = LocalSecSource(m);
      expect((await src.list()).findings.length, 3);
      expect(last('sec_ls')['device'], '123456789');
      expect((await src.scan()).status!.me, isTrue, reason: 'run there');
      expect(last('sec_scan')['device'], '123456789');
      await src.act('6f04830ce915', 'quiet');
      expect(last('sec_act')['device'], '123456789');
    });

    test('a relay-only reply is not a run here', () async {
      here = 'elsewhere';
      final src = LocalSecSource(m);
      final r = await src.scan();
      expect(svc.received.where((c) => c['cmd'] == 'sec_scan').map((c) => c['device']), [null, '123456789']);
      expect(r.status!.me, isTrue, reason: 'asked again where it sums up');
      here = 'nobody';
      final none = await LocalSecSource(m).scan();
      expect(none.elsewhere, isNotNull);
      expect(none.error, 'not_summarizer');
      expect(none.findings, isEmpty);
    });
  });

  group('the hub', () {
    late FakeTransport t;
    late HubClient hub;
    setUp(() {
      t = FakeTransport();
      hub = HubClient(t);
    });

    test('sec_ls, sec_scan and sec_act go to the device named', () async {
      t.onSend = (c) {
        final req = c['req'];
        switch (c['cmd']) {
          case 'sec_ls':
            t.emit({...secLsFixture()..remove('ok'), 'event': 'sec_ls', 'req': req, 'id': c['id']});
          case 'sec_scan' when c['id'] == 'away':
            t.emit({'event': 'error', 'req': req, 'error': 'not_summarizer', 'name': 'Brece M4'});
          case 'sec_scan':
            t.emit({'event': 'sec_scan', 'req': req, 'id': c['id'], 'report': {'findings': [], 'coverage': ['x']}});
          case 'sec_act':
            t.emit({'event': 'sec_act', 'req': req, 'id': c['id'], 'finding': {'id': c['fid'], 'state': '正常'}});
        }
      };
      expect((await hub.secLs('m1', days: 7)).status.summarizer!.device, '123456789');
      expect(t.sent.last, containsPair('days', 7));
      expect((await hub.secScan('m1')).coverage, ['x']);
      expect((await hub.secScan('away')).elsewhere!.name, 'Brece M4');
      expect((await hub.secAct('m1', 'f1', 'ok', days: 90))!.state, '正常');
      final act = t.sent.lastWhere((c) => c['cmd'] == 'sec_act');
      expect((act['id'], act['fid'], act['act'], act['days']), ('m1', 'f1', 'ok', 90));
    });

    test('the phone asks a device; told who sums up, it reads, checks and acts there', () async {
      t.onSend = (c) {
        final req = c['req'];
        switch (c['cmd']) {
          case 'sec_ls' when c['id'] == 'off':
            t.emit({'event': 'error', 'req': req, 'error': 'offline'});
          case 'sec_ls':
            final l = secLsFixture(me: c['id'] == '123456789')..remove('ok');
            if (c['id'] != '123456789') l['findings'] = [];
            t.emit({...l, 'event': 'sec_ls', 'req': req, 'id': c['id']});
          case 'sec_scan':
            t.emit({'event': 'sec_scan', 'req': req, 'id': c['id'], 'report': {'findings': [], 'coverage': []}});
          case 'sec_act':
            t.emit({'event': 'sec_act', 'req': req, 'id': c['id']});
        }
      };
      final src = HubSecSource(hub, devices: () => ['off', 'm2', '123456789']);
      expect(src.canSwitch, isFalse);
      final l = await src.list();
      expect(l.findings.length, 3, reason: 'read from the one that sums up');
      expect(t.sent.where((c) => c['cmd'] == 'sec_ls').map((c) => c['id']), ['off', 'm2', '123456789']);
      await src.scan();
      await src.act('6f04830ce915', 'quiet');
      expect(t.sent.lastWhere((c) => c['cmd'] == 'sec_scan')['id'], '123456789');
      expect(t.sent.lastWhere((c) => c['cmd'] == 'sec_act')['id'], '123456789');
      t.sent.clear();
      await src.list(days: 90);
      expect(t.sent.where((c) => c['cmd'] == 'sec_ls').map((c) => c['id']), ['123456789'], reason: 'asked first next time');
    });
  });
}
