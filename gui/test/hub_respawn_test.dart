import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';

import 'fakes.dart';

/// A hub that exits by itself is started again (awake spec §3.2 A).
void main() {
  Future<void> until(bool Function() ok) async {
    for (var i = 0; i < 400 && !ok(); i++) {
      await Future<void>.delayed(const Duration(milliseconds: 5));
    }
    expect(ok(), isTrue);
  }

  test('the waits double from 1 s to 30 s', () {
    expect([for (var n = 0; n < 8; n++) HubClient.respawnDelay(n).inSeconds], [1, 2, 4, 8, 16, 30, 30, 30]);
  });

  test('a hub that exits is started again, each time a longer wait', () async {
    final slot = FakeHubSlot();
    final waits = <int>[];
    final hub = HubClient(slot.start())
      ..respawn = slot.start
      ..respawnWait = (n) {
        waits.add(n);
        return const Duration(milliseconds: 5);
      };
    await slot.started.last.die();
    expect(hub.alive, isFalse);
    await until(() => slot.started.length == 2 && hub.alive);
    expect(hub.lastError, isNull);
    hub.netChanged();
    expect(slot.started.last.sent.last['cmd'], 'net_changed', reason: 'the new hub is the one spoken to');
    await slot.started.last.die();
    await until(() => slot.started.length == 3 && hub.alive);
    expect(waits, [0, 1]);
  });

  test('a start that fails is tried again', () async {
    final slot = FakeHubSlot();
    final waits = <int>[];
    final hub = HubClient(slot.start())
      ..respawn = slot.start
      ..respawnWait = (n) {
        waits.add(n);
        return const Duration(milliseconds: 5);
      };
    slot.fail = HubException('no hub');
    await slot.started.last.die();
    await until(() => waits.length >= 3);
    expect(hub.alive, isFalse);
    slot.fail = null;
    await until(() => hub.alive);
    expect(slot.started.length, 2);
  });

  test('no hub is started once the app shut it down', () async {
    final slot = FakeHubSlot();
    final hub = HubClient(slot.start())
      ..respawn = slot.start
      ..respawnWait = (_) => const Duration(milliseconds: 1);
    await hub.shutdown();
    await slot.started.last.die();
    await Future<void>.delayed(const Duration(milliseconds: 50));
    expect(slot.started.length, 1);
    expect(hub.alive, isFalse);
  });

  test('without respawn a hub that exits stays down, as before', () async {
    final slot = FakeHubSlot();
    final hub = HubClient(slot.start())..respawnWait = (_) => const Duration(milliseconds: 1);
    await slot.started.last.die();
    await Future<void>.delayed(const Duration(milliseconds: 50));
    expect(slot.started.length, 1);
    expect((hub.alive, hub.lastError), (false, 'rapp-hub exited'));
  });
}
