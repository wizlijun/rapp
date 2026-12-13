import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/ai_usage_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/load_model.dart';
import 'package:rapp/ui/device_os.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview_model.dart';
import 'package:rapp/ui/resources_state.dart';
import 'package:rapp/ui/session_model.dart';

SessionEntry se(String id, Lamp lamp, {String app = 'a', String path = ''}) => SessionEntry(
    sid: 1, id: id, app: app, appName: app, device: id, path: path, lamp: lamp);

ClipEntry clip(int n, {bool pinned = false}) =>
    ClipEntry(n, 'k', 1, n, ClipKind.text, 't', 's', DateTime(2026))..pinned = pinned;

TransferRow tr(bool down, String name, int done, int total) =>
    TransferRow(1, 1, 1, 'k', down, name, 's', done, total, TransferState.running);

void main() {
  test('counts each lamp', () {
    final c = overviewCounts(
        [for (final l in [Lamp.active, Lamp.active, Lamp.idle, Lamp.connecting, Lamp.disconnected]) se('m', l)],
        online: 2, devices: 3);
    expect((c.active, c.idle, c.connecting, c.disconnected, c.waiting), (2, 1, 1, 1, 0));
    expect((c.online, c.devices), (2, 3));
  });

  test('badgeName: two CJK characters, else initials up to four, else two letters', () {
    expect(badgeName('书房 Mac'), '书房');
    expect(badgeName('ゲーム機'), 'ゲー');
    expect(badgeName('MacBook Pro'), 'MBP');
    expect(badgeName("Bruce's MacBook Air"), 'BMBA');
    expect(badgeName('gpu-box-2'), 'GB2');
    expect(badgeName('mini'), 'MI');
    expect(badgeName('GPU'), 'GP');
    expect(badgeName('mac12'), 'M12');
    expect(badgeName('build server one two three'), 'BSOT');
    expect(badgeName('  '), '?');
  });

  test('busyDevices: devices with an active session, each once', () {
    expect(busyDevices([se('m1', Lamp.active), se('m1', Lamp.active), se('m2', Lamp.idle), se('m3', Lamp.active)]), 2);
    expect(busyDevices([se('m1', Lamp.waiting)]), 0);
  });

  test('tightestLoad: the lowest 余力; a load without one is skipped', () {
    const a = DeviceLoad(at: 1, headroom: 70, term: true);
    const b = DeviceLoad(at: 1, headroom: 30, term: true);
    const none = DeviceLoad(at: 1, term: true);
    expect(tightestLoad([a, none, b]), same(b));
    expect(tightestLoad([none]), isNull);
    expect(tightestLoad([]), isNull);
  });

  test('computeToday adds tasks, busy time and cost over devices', () {
    AiUsage u(int tasks, int busy, double equiv, {bool backfilling = false}) => AiUsage(
        backfilling: backfilling, today: AiPeriod(tasks: tasks, busyMin: busy, cost: AiCost(equiv: equiv)));
    expect(computeToday([]), (value: '—', sub: ''));
    expect(computeToday([u(3, 120, 10), u(4, 252, 31.3)]), (value: '6.2h', sub: '7 个任务 · ≈\$41.3'));
    expect(computeToday([u(3, 120, 10), u(0, 0, 0, backfilling: true)]), (value: '—', sub: '统计中…'));
  });

  test('waiting is counted when present', () {
    final c = overviewCounts([se('m', Lamp.waiting), se('m', Lamp.offline), se('m', Lamp.notOpened)],
        online: 1, devices: 1);
    expect(c.waiting, 1);
    expect(c.active + c.idle + c.connecting + c.disconnected, 0);
  });

  test('columns: local first, then hosts in add order, offline hosts too', () {
    final cols = deviceColumns(
      hosts: const [HubHost('m1', 'A'), HubHost('m2', 'B'), HubHost('m3', 'C')],
      probes: {'m1': DeviceProbe(Lamp.active, '在线'), 'm2': DeviceProbe(Lamp.offline, '离线')},
      entries: [],
      name: (id) => id,
    );
    expect(cols.map((c) => c.id), [null, 'm1', 'm2', 'm3']);
    expect(cols[0].name, '本机');
    expect(cols[0].entries, isEmpty);
    expect(cols[0].lamp, Lamp.active);
    expect(cols[0].word, '在线');
    expect(cols[2].offline, isTrue);
    expect(cols[2].word, '离线');
    expect(cols[3].lamp, Lamp.connecting);
    expect(cols[3].word, '连接中');
  });

  test('本机 goes by its name once the service gives one, and says 本机 beside its lamp', () {
    List<DeviceColumn> cols(String? localName) =>
        deviceColumns(hosts: const [], probes: const {}, entries: const [], name: (id) => id, localName: localName);
    expect((cols('书房 Mac')[0].name, cols('书房 Mac')[0].word), ('书房 Mac', '本机 · 在线'));
    // No service (iOS, Android) or no status yet: just 本机.
    for (final none in [null, '', '  ']) {
      expect((cols(none)[0].name, cols(none)[0].word), ('本机', '在线'), reason: '$none');
    }
  });

  test('sessions on an unknown device get their own column', () {
    final cols = deviceColumns(
      hosts: const [HubHost('m1', 'A')],
      probes: {'m1': DeviceProbe(Lamp.active, '在线')},
      entries: [se('gone', Lamp.disconnected)],
      name: (id) => 'N-$id',
    );
    expect(cols.last.id, 'gone');
    expect(cols.last.name, 'N-gone');
    expect(cols.last.offline, isTrue);
    expect(cols.last.word, '离线');
  });

  test('every entry lands in exactly one column', () {
    final es = [
      se('m1', Lamp.active, app: '1'),
      se('gone', Lamp.idle, app: '2'),
      se('m2', Lamp.idle, app: '3'),
      se('m1', Lamp.idle, app: '4'),
      se('gone', Lamp.idle, app: '5'),
      se('m2', Lamp.active, app: '6'),
    ];
    final cols = deviceColumns(
      hosts: const [HubHost('m1', 'A'), HubHost('m2', 'B')],
      probes: const {},
      entries: es,
      name: (id) => id,
    );
    expect(cols.map((c) => c.id), [null, 'm1', 'm2', 'gone']);
    expect(cols.expand((c) => c.entries).length, 6);
    expect(cols.expand((c) => c.entries).toSet(), es.toSet());
    expect(cols[1].entries.map((e) => e.app), ['1', '4']);
    expect(cols[3].entries.map((e) => e.app), ['2', '5']);
  });

  test('column path comes from its sessions and is empty without them', () {
    final cols = deviceColumns(
      hosts: const [HubHost('m1', 'A'), HubHost('m2', 'B')],
      probes: {'m1': DeviceProbe(Lamp.active, '在线')},
      entries: [se('m1', Lamp.active, path: ''), se('m1', Lamp.active, path: 'lan')],
      name: (id) => id,
    );
    expect(cols[1].path, '局域网');
    expect(cols[2].path, '');
    expect(cols[0].path, '');
  });

  test('windows word only from two', () {
    expect(windowsWord(0), isNull);
    expect(windowsWord(1), isNull);
    expect(windowsWord(2), '2 个窗口');
  });

  test('clip summary', () {
    expect(clipSummary([]), '还没有剪贴板条目');
    expect(clipSummary([for (var i = 0; i < 3; i++) clip(i)]), '剪贴板 3 条');
    expect(clipSummary([for (var i = 0; i < 12; i++) clip(i, pinned: i < 3)]), '剪贴板 12 条，固定 3 条');
  });

  test('transfer summary', () {
    expect(transferSummary([]), '没有进行中的传输');
    expect(transferSummary([tr(true, 'app.log', 429, 1000)]), '下载 app.log 42%');
    expect(transferSummary([tr(false, 'x.txt', 0, 0)]), '上传 x.txt 0%');
    expect(transferSummary([tr(true, 'a', 1, 2), tr(true, 'b', 1, 2), tr(false, 'c', 1, 2)]), '3 个传输');
  });

  test('each column carries its version: local from the hub, hosts from their app list, else none', () {
    final cols = deviceColumns(
      hosts: const [HubHost('m1', 'A'), HubHost('m2', 'B'), HubHost('m3', 'C')],
      probes: {
        'm1': DeviceProbe(Lamp.active, '在线', apps: const AppList('m1', 'lan', [], version: '0.14.8')),
        'm2': DeviceProbe(Lamp.active, '在线', apps: const AppList('m2', 'lan', [])),
      },
      entries: [se('gone', Lamp.disconnected)],
      name: (id) => id,
      localVersion: '0.14.7',
    );
    expect(cols.map((c) => c.version), ['0.14.7', '0.14.8', null, null, null]);
  });

  test('os: fresh probe first, then what the hub kept, else unknown', () {
    final cols = deviceColumns(
      hosts: const [HubHost('m1', 'A', os: 'macos'), HubHost('m2', 'B', os: 'linux'), HubHost('m3', 'C')],
      probes: {
        'm1': DeviceProbe(Lamp.active, '在线', apps: const AppList('m1', 'lan', [], os: 'omarchy')),
        'm2': DeviceProbe(Lamp.active, '在线', apps: const AppList('m2', 'lan', [])), // downgraded: no os
      },
      entries: [se('gone', Lamp.disconnected)],
      name: (id) => id,
      localOs: DeviceOs.ipad,
    );
    expect(cols.map((c) => c.os),
        [DeviceOs.ipad, DeviceOs.omarchy, DeviceOs.linux, DeviceOs.unknown, DeviceOs.unknown]);
  });

  group('device order (全景, dragged)', () {
    test('inDeviceOrder: the saved order first, the rest after in the order they came; none saved leaves them', () {
      String key(String k) => k;
      expect(inDeviceOrder(['local', 'a', 'b', 'c'], const [], key), ['local', 'a', 'b', 'c']);
      expect(inDeviceOrder(['local', 'a', 'b', 'c'], ['c', 'local', 'gone'], key), ['c', 'local', 'a', 'b']);
    });

    test('movedDeviceOrder: the dropped device takes the target\'s place, either way', () {
      const shown = ['local', 'a', 'b', 'c'];
      expect(movedDeviceOrder(const [], shown, 'c', 'a'), ['local', 'c', 'a', 'b']);
      expect(movedDeviceOrder(const [], shown, 'local', 'b'), ['a', 'b', 'local', 'c']);
      expect(movedDeviceOrder(const [], shown, 'a', 'a'), shown);
    });

    test('movedDeviceOrder: a device not on the wall now keeps its place; a new one joins at the end', () {
      // x is in another project, so not shown; d is new.
      expect(movedDeviceOrder(['a', 'x', 'b'], ['a', 'b', 'd'], 'd', 'a'), ['d', 'a', 'x', 'b']);
    });
  });
}
