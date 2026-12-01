import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/data_dir.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/mobile_id_change.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/state/device_names.dart';
import 'package:rapp/state/state_link.dart';

import 'fakes.dart';

/// A center with `devices` that keeps what it is told.
class _Center extends StateLink {
  _Center() : super(Uri.parse('http://127.0.0.1:1')) {
    devices = true;
    prefs = true;
  }
  final puts = <(String, String)>[];

  @override
  Future<Map<String, Object?>> prefsAll() async => {'store': 's1'};

  @override
  Future<Map<String, Object?>> devicesAll() async => {'devices': <String, Object?>{}};

  @override
  Future<void> putDeviceName(String id, {required String name, required int at}) async => puts.add((id, name));
}

void main() {
  late Directory tmp;
  late DataDir data;
  late DeviceNames names;
  late _Center center;
  late FakeHubSlot slot;
  late HubClient hub;
  late List<String> starts;
  late List<String> logs;

  HubTransport start(String name) {
    starts.add(name);
    return slot.start();
  }

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('idchange');
    data = DataDir(tmp.path);
    Directory(data.localDir).createSync(recursive: true);
    // Started as 'iPhone' (the system's name); renamed to 书房 since, so service.json has it.
    File('${data.localDir}/service.json').writeAsStringSync('{"id":"123456789","name":"书房"}');
    names = DeviceNames(
        localDir: data.localDir,
        selfId: '123456789',
        putSelf: true,
        selfName: () => savedDeviceName(data.localDir) ?? 'iPhone');
    center = _Center();
    await names.attach(center);
    slot = FakeHubSlot();
    hub = HubClient(slot.start());
    starts = [];
    logs = [];
  });

  tearDown(() {
    names.detach();
    tmp.deleteSync(recursive: true);
  });

  Future<void> change() => changeDeviceId('123456789',
      data: data, os: 'ios', name: 'iPhone', names: names, hub: hub, start: start, log: logs.add);

  test('a new id, its device.json, the name under it, and the hub started over with the name', () async {
    await change();
    await pumpEventQueue();
    final id = (jsonDecode(File('${data.localDir}/service.json').readAsStringSync()) as Map)['id'] as String;
    expect(isValidDeviceId(id), isTrue);
    expect(id, isNot('123456789'));
    expect(names.selfId, id);
    final dev = jsonDecode(File('${tmp.path}/devices/$id/device.json').readAsStringSync()) as Map;
    expect([dev['id'], dev['name'], dev['os']], [id, '书房', 'ios']);
    expect(center.puts.last, (id, '书房'));
    expect(starts, ['书房'], reason: 'the name in service.json, not the one the app started with');
    expect(slot.started.length, 2);
    expect(slot.started.first.closed, isTrue);
    expect(hub.alive, isTrue);
    expect(logs.single, contains('换成 $id'));
    expect(logs.single, isNot(contains('书房')));
  });

  test('past the cap nothing changes', () async {
    File('${data.localDir}/id-changed.json').writeAsStringSync('{"from":"111111111","to":"123456789","at":1,"n":3}');
    await change();
    expect(slot.started.length, 1);
    expect(hub.alive, isTrue);
    expect(names.selfId, '123456789');
    expect(logs.single, contains('不再换'));
  });

  test('onIdTaken: one change at a time; a hub that does not start is logged', () async {
    final taken = onIdTaken(data: data, os: 'ios', name: 'iPhone', names: names, hub: hub, start: start, log: logs.add);
    slot.fail = HubException('hub 的参数不对');
    taken('123456789');
    taken('123456789'); // while the first runs: dropped
    await pumpEventQueue();
    expect(starts.length, 1);
    expect(hub.alive, isFalse);
    expect(hub.lastError, isNotNull);
    expect(logs.last, contains('hub 的参数不对'), reason: 'the reason goes to the log');
    expect(logs.last, contains('换设备 id'));
    // Done: the next word is heard.
    slot.fail = null;
    final id = names.selfId!;
    taken(id);
    await pumpEventQueue();
    expect(starts.length, 2);
    expect(hub.alive, isTrue);
  });
}
