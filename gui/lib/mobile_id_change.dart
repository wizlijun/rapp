// The phone and pad side of a device id the relay says is taken (device-name spec §4.4). There is no service
// here: the hub runs in the app and never writes service.json, so the app takes the new id and starts the hub over.
import 'dart:async';

import 'data_dir.dart';
import 'hub_client.dart';
import 'paths.dart';
import 'state/device_names.dart';

/// The relay said [old] is taken: takes a new id (`id-changed.json` notes it for 本机 to show), gives it its
/// `devices/<id>/device.json`, has the center hear the name under the new id now (not at the next connect), and
/// starts the hub over with [start] so it registers the new id. The name is the one in `service.json` (a rename
/// since start) or else [name], the one the app started with. Past [maxIdChanges] changes nothing is done and the
/// relay's error stays.
Future<void> changeDeviceId(
  String old, {
  required DataDir data,
  required String os,
  required String name,
  required DeviceNames names,
  required HubClient hub,
  required HubTransport Function(String name) start,
  required void Function(String) log,
}) async {
  final id = regenerateDeviceId(data.localDir, old);
  if (id == null) {
    log('设备 id $old 被占用，已换过 $maxIdChanges 次，不再换');
    return;
  }
  names.selfId = id;
  final now = savedDeviceName(data.localDir) ?? name;
  ensureDeviceId(data.root, name: now, os: os); // devices/<id>/device.json for the new id
  log('设备 id $old 被占用，换成 $id');
  unawaited(names.putOwn());
  await hub.restart(() => start(now));
}

/// [HubClient.onIdTaken] for the phone: [changeDeviceId], one at a time (a second word while one runs is
/// dropped); a failure is logged.
void Function(String old) onIdTaken({
  required DataDir data,
  required String os,
  required String name,
  required DeviceNames names,
  required HubClient hub,
  required HubTransport Function(String name) start,
  required void Function(String) log,
}) {
  var changing = false;
  return (old) {
    if (changing) return;
    changing = true;
    unawaited(() async {
      try {
        await changeDeviceId(old, data: data, os: os, name: name, names: names, hub: hub, start: start, log: log);
      } catch (e) {
        log('换设备 id: $e');
      } finally {
        changing = false;
      }
    }());
  };
}
