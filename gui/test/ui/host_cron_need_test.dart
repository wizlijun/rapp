import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart' show phoneHomeModel;
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late Directory tmp;
  late MainState st;

  Future<void> pump() => Future<void>.delayed(Duration.zero);

  void host(List<Map<String, dynamic>> pending, {bool on = true}) {
    hub.components['111'] = [
      {
        'id': 'host',
        'name': 'Host',
        'on': on,
        'supported': true,
        'status': on ? 'running' : 'off',
        if (pending.isNotEmpty) 'detail': {'cron_pending': pending},
      },
    ];
  }

  // What any device sees of a job that waits: never what it runs.
  final backup = {'id': 'backup', 'name': '备份', 'when': '每天 03:00', 'sig': 's1'};

  List<NeedItem> rows() => st.needs.where((n) => n.kind == NeedKind.hostCron).toList();

  setUp(() async {
    final saved = caps;
    addTearDown(() => caps = saved);
    caps = PlatformCaps.forOs('ios');
    tmp = Directory.systemTemp.createTempSync('host_cron_need');
    addTearDown(() => tmp.deleteSync(recursive: true));
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await pump();
    st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    addTearDown(st.dispose);
  });

  test('a command the Host added waits in 需要你 and on the phone', () {
    host([]);
    expect(rows(), isEmpty);
    host([backup, {'no': 'id'}]);
    final n = rows().single;
    expect((n.target, n.device, n.title), ('hostcron\n111\nbackup', '111', 'backup'));
    expect(n.text, 'Host 加了一条定时命令「备份」（每天 03:00），等你看过再批准');
    expect(st.hostCronSig('111', 'backup'), 's1');
    final card = phoneHomeModel(st, PhoneNav(st)).items.where((i) => i.need?.kind == NeedKind.hostCron).single;
    expect(card.device, 'mini');
    // A Host that is off waits for nothing.
    host([backup], on: false);
    expect(rows(), isEmpty);
  });

  test('批准 on a phone goes through the hub with what was seen; the row goes at once', () async {
    host([backup]);
    final f = st.approveHostCron('111', 'backup', 's1');
    await pump();
    final sent = t.sent.lastWhere((m) => m['cmd'] == 'host_cron');
    expect((sent['id'], sent['act'], sent['job'], sent['rev']), ('111', 'approve', 'backup', 's1'));
    t.emit({'event': 'host_cron', 'req': sent['req'], 'ok': true});
    expect(await f, isNull);
    expect(rows(), isEmpty);
    // The command changed since: it waits again.
    host([{...backup, 'sig': 's2'}]);
    expect(rows(), hasLength(1));
  });

  test('不要 stops it; a failure says why and keeps the row', () async {
    host([backup]);
    var f = st.rejectHostCron('111', 'backup');
    await pump();
    var sent = t.sent.lastWhere((m) => m['cmd'] == 'host_cron');
    expect((sent['act'], sent['job']), ('reject', 'backup'));
    t.emit({'event': 'host_cron', 'req': sent['req'], 'ok': false, 'error': 'old version'});
    expect(await f, isNotNull);
    expect(rows(), hasLength(1));
    f = st.rejectHostCron('111', 'backup');
    await pump();
    sent = t.sent.lastWhere((m) => m['cmd'] == 'host_cron');
    t.emit({'event': 'host_cron', 'req': sent['req'], 'ok': true});
    expect(await f, isNull);
    expect(rows(), isEmpty);
  });

  test("a computer approves another device's job through its own hub, as a phone does, and says it is a computer", () async {
    caps = PlatformCaps.forOs('macos');
    host([backup]);
    final f = st.approveHostCron('111', 'backup', 's1');
    await pump();
    final sent = t.sent.lastWhere((m) => m['cmd'] == 'host_cron');
    expect((sent['id'], sent['act'], sent['job'], sent['rev'], sent['ui']), ('111', 'approve', 'backup', 's1', 'desktop'));
    t.emit({'event': 'host_cron', 'req': sent['req'], 'ok': true});
    expect(await f, isNull);
    expect(rows(), isEmpty);
    // Nothing was written into this machine's own records for it.
    expect(Directory('${tmp.path}/local/host-cron').existsSync(), isFalse);
  });

  test('a refusal there is said, and the row stays', () async {
    caps = PlatformCaps.forOs('macos');
    host([backup]);
    final f = st.approveHostCron('111', 'backup', 's1');
    await pump();
    final sent = t.sent.lastWhere((m) => m['cmd'] == 'host_cron');
    t.emit({'event': 'host_cron', 'req': sent['req'], 'ok': false, 'error': '这条任务的命令刚改过，再看一眼'});
    expect(await f, '没批准成：这条任务的命令刚改过，再看一眼');
    expect(rows(), hasLength(1));
  });

  test('a phone or tablet says which it is; never a computer', () async {
    host([backup]);
    final f = st.approveHostCron('111', 'backup', 's1');
    await pump();
    final sent = t.sent.lastWhere((m) => m['cmd'] == 'host_cron');
    expect(sent['ui'], st.phoneForm ? 'phone' : 'tablet');
    t.emit({'event': 'host_cron', 'req': sent['req'], 'ok': true});
    expect(await f, isNull);
  });

  test("this machine's approval: one file a job in the service's own folder, private", () {
    final local = '${tmp.path}/local';
    Directory(local).createSync(recursive: true);
    approveLocalHostCron(local, 'a', 'x1');
    approveLocalHostCron(local, 'b', 'y1');
    approveLocalHostCron(local, 'a', 'x2');
    expect(File('$local/host-cron/a').readAsStringSync(), 'x2');
    expect(File('$local/host-cron/b').readAsStringSync(), 'y1');
    if (!Platform.isWindows) {
      expect(File('$local/host-cron/a').statSync().mode & 0x3f, 0, reason: 'no one else reads it');
      expect(Directory('$local/host-cron').statSync().mode & 0x3f, 0);
    }
    expect(() => approveLocalHostCron(local, '../x', 's'), throwsArgumentError);
  });
}
