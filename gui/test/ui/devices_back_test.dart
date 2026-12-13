// SF-261213-25: back in front (the app from the background, the window restored, the screen or the system awake, the
// app lock opened), the devices that dropped connect again without a word: 「连接中」 first, offline and why only when a
// device is still not there after 15 s. Folded devices, connected ones and open sessions are left as they are; one
// round per 10 s; one connect per device at a time; the sessions the network took down open again, after the lock.
import 'dart:io';

import 'package:fake_async/fake_async.dart';
import 'package:flutter/widgets.dart' show AppLifecycleState;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/away.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/lifecycle.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../app_lock/lock_rig.dart';
import '../fakes.dart';

void main() {
  late Directory tmp;

  setUp(() => tmp = Directory.systemTemp.createTempSync('devices_back_test'));
  tearDown(() => tmp.deleteSync(recursive: true));

  /// What the fake hub does about each device: answers at once, fails with [why] (offline), or holds the `apps` ask.
  final offline = <String, String>{};
  final holdApps = <String>{};

  /// Three devices: m1 (mini) online, m2 (gpu) as [offline] says, m3 (box) folded. [opens]: sessions opened (`id/app`).
  void env(
    void Function(FakeAsync a, FakeTransport t, FakeSessionPort port, MainState st, List<String> hints) body, {
    Map<String, String> down = const {},
    List<String> opens = const [],
  }) {
    offline
      ..clear()
      ..addAll(down);
    holdApps.clear();
    fakeAsync((a) {
      final t = FakeTransport();
      final port = FakeSessionPort();
      var sid = 0;
      t.onSend = (m) {
        final id = m['id'];
        switch (m['cmd']) {
          case 'hosts':
            t.emit({'event': 'hosts', 'req': m['req'], 'hosts': [
              {'id': 'm1', 'name': 'mini'},
              {'id': 'm2', 'name': 'gpu'},
              {'id': 'm3', 'name': 'box'},
            ]});
          case 'apps':
            if (holdApps.contains(id)) return;
            final why = offline[id];
            t.emit(why != null
                ? {'event': 'error', 'req': m['req'], 'error': why}
                : {'event': 'apps', 'req': m['req'], 'id': id, 'path': 'lan', 'apps': [], 'os': 'macos'});
          case 'terms':
            t.emit({'event': 'terms', 'req': m['req'], 'id': id, 'terms': [], 'hosts': []});
          case 'open':
            final why = offline[id];
            t.emit(why != null
                ? {'event': 'error', 'req': m['req'], 'error': why}
                : {'event': 'opened', 'sid': ++sid, 'id': id, 'app': m['app'], 'path': 'lan', 'port': 5000 + sid,
                    'token': 'tk', 'req': m['req']});
          case 'close':
            t.emit({'event': 'closed', 'sid': m['sid'], 'reason': ?m['reason']});
        }
      };
      final start = DateTime(2026, 12, 13, 9);
      final st = MainState(
        hub: HubClient(t),
        data: DataDir(tmp.path),
        prefs: UiPrefs(foldedDevices: {'m3'}),
        port: port,
        clock: () => start.add(a.elapsed),
      );
      a.flushMicrotasks();
      for (final o in opens) {
        final p = o.split('/');
        st.openOrSwitch(p[0], p[1], p[1]);
        a.flushMicrotasks();
      }
      final hints = <String>[];
      var last = st.hint;
      st.addListener(() {
        if (st.hint != last) {
          last = st.hint;
          if (last.isNotEmpty) hints.add(last);
        }
      });
      // Past the start's own round of automatic tries, so what follows is the test's.
      a.elapse(const Duration(seconds: 1));
      body(a, t, port, st, hints);
      st.dispose();
      a.flushTimers();
    });
  }

  /// The `apps` asks about [id] since [from] (an index into `t.sent`); [fresh]: only the new connections.
  int asks(FakeTransport t, String id, {int from = 0, bool fresh = false}) => t.sent
      .skip(from)
      .where((m) => m['cmd'] == 'apps' && m['id'] == id && (!fresh || m['fresh'] == true))
      .length;

  List<String> cmdsAbout(FakeTransport t, String id, int from) =>
      [for (final m in t.sent.skip(from)) if (m['id'] == id) '${m['cmd']}'];

  List<String> opened(FakeTransport t, int from) =>
      [for (final m in t.sent.skip(from)) if (m['cmd'] == 'open') '${m['id']}/${m['app']}'];

  test('back: a dropped device connects again; a folded one is not touched, a connected one not asked, an open session '
      'goes on', () {
    env((a, t, port, st, hints) {
      expect(st.lampOf('m2'), Lamp.offline);
      expect(st.lampOf('m1'), Lamp.active);
      final r1 = st.recordFor('m1/a')!;
      final (phase, sid) = (r1.phase, r1.sid);
      offline.clear(); // m2 is back on the network
      final n = t.sent.length;
      st.devicesBack();
      expect(st.lampOf('m2'), Lamp.connecting, reason: '「连接中」 at once, not offline');
      a.flushMicrotasks();
      expect(st.lampOf('m2'), Lamp.active);
      expect(asks(t, 'm2', from: n, fresh: true), 1, reason: 'a new connection, as 「重连」');
      expect(cmdsAbout(t, 'm1', n), isEmpty, reason: 'connected: not asked again, its session not touched');
      expect(cmdsAbout(t, 'm3', n), isEmpty, reason: 'folded: left alone');
      expect(st.lampOf('m3'), Lamp.notOpened);
      expect((r1.phase, r1.sid), (phase, sid));
      expect(t.sent.skip(n).where((m) => m['cmd'] == 'close'), isEmpty);
      expect(hints, isEmpty);
    }, down: {'m2': 'connect timed out'}, opens: ['m1/a']);
  });

  test('switching away and back three times within 10 s starts one round; the next one only after 10 s', () {
    env((a, t, port, st, hints) {
      // A refusal is not the network: each round asks once and is done, so the asks count the rounds.
      final n = t.sent.length;
      st.devicesBack();
      a.flushMicrotasks();
      a.elapse(const Duration(seconds: 3));
      st.devicesBack();
      a.elapse(const Duration(seconds: 3));
      st.devicesBack();
      a.flushMicrotasks();
      expect(asks(t, 'm2', from: n), 1);
      a.elapse(const Duration(seconds: 4)); // 10 s after the first
      st.devicesBack();
      a.flushMicrotasks();
      expect(asks(t, 'm2', from: n), 2);
      expect(hints, isEmpty);
    }, down: {'m2': 'password required'});
  });

  test('a device being connected is not connected again: not by a new round, not by presence', () {
    env((a, t, port, st, hints) {
      holdApps.add('m2');
      final n = t.sent.length;
      st.devicesBack();
      a.flushMicrotasks();
      expect(asks(t, 'm2', from: n), 1);
      a.elapse(const Duration(seconds: 11));
      st.devicesBack(); // a new round: m2 is still being connected
      t.emit({'event': 'presence', 'id': 'm2', 'online': false});
      a.flushMicrotasks();
      expect(asks(t, 'm2', from: n), 1);
      st.reconnectDevice('m2'); // nor by the user's 「重连」 meanwhile (as before: one at a time)
      a.flushMicrotasks();
      expect(asks(t, 'm2', from: n), 1);
    }, down: {'m2': 'connect timed out'});
  });

  test('quiet: no hint, 「连接中」 until 15 s, then offline and why; the user\'s 「重连」 still speaks', () {
    env((a, t, port, st, hints) {
      final n = t.sent.length;
      st.devicesBack();
      a.flushMicrotasks();
      expect(st.lampOf('m2'), Lamp.connecting);
      a.elapse(const Duration(seconds: 14));
      expect(st.lampOf('m2'), Lamp.connecting, reason: 'still trying at 14 s');
      expect(asks(t, 'm2', from: n), greaterThan(1), reason: 'a failed try is tried again');
      a.elapse(const Duration(seconds: 1));
      expect(st.lampOf('m2'), Lamp.offline);
      expect(disconnectWord(st.probes['m2']!.error), '连接超时');
      expect(hints, isEmpty, reason: 'no hint at all');
      expect(st.hintHistory, isEmpty);

      st.reconnectDevice('m2');
      a.flushMicrotasks();
      expect(hints, ['正在重连 gpu…', '没连上 gpu：连接超时']);
    }, down: {'m2': 'connect timed out'});
  });

  test('just back, a device presence finds gone is connected quietly first; later presence counts as before', () {
    env((a, t, port, st, hints) {
      holdApps.add('m1');
      st.devicesBack();
      a.flushMicrotasks();
      t.emit({'event': 'presence', 'id': 'm1', 'online': false, 'error': 'connect timed out'});
      a.flushMicrotasks();
      expect(st.lampOf('m1'), Lamp.connecting, reason: 'not offline while the network may be coming up');
      holdApps.clear();
      a.elapse(const Duration(seconds: 15));
      expect(st.lampOf('m1'), Lamp.offline, reason: 'the held ask never came back');
      a.elapse(const Duration(seconds: 1));
      t.emit({'event': 'presence', 'id': 'm1', 'online': true});
      a.flushMicrotasks();
      expect(st.lampOf('m1'), Lamp.active);
      t.emit({'event': 'presence', 'id': 'm1', 'online': false, 'error': 'connect timed out'});
      a.flushMicrotasks();
      expect(st.lampOf('m1'), Lamp.offline, reason: 'past the 15 s after the round: as before');
      expect(hints, isEmpty);
    });
  });

  group('sessions', () {
    /// m2 with three sessions, then dropped: a by the network, b taken over by another device, c closed by the user;
    /// then the device went offline.
    void dropThree(FakeAsync a, FakeTransport t, FakeSessionPort port, MainState st) {
      final sa = st.recordFor('m2/a')!.sid!, sb = st.recordFor('m2/b')!.sid!;
      st.select('m2/c');
      st.disconnectCurrent();
      a.flushMicrotasks();
      offline['m2'] = 'offline';
      port.emit(DisconnectedEvent(sa, 'offline'));
      port.emit(DisconnectedEvent(sb, 'host says: taken over by mini'));
      t.emit({'event': 'presence', 'id': 'm2', 'online': false, 'error': 'offline'});
      a.elapse(const Duration(seconds: 20));
      expect([for (final k in ['m2/a', 'm2/b', 'm2/c']) st.recordFor(k)!.phase], everyElement(Phase.disconnected));
      expect(st.lampOf('m2'), Lamp.offline);
      offline.clear();
    }

    test('those the network took down open again; one closed by the user or taken over does not', () {
      env((a, t, port, st, hints) {
        dropThree(a, t, port, st);
        final n = t.sent.length;
        st.devicesBack();
        a.elapse(const Duration(seconds: 1));
        expect(st.lampOf('m2'), Lamp.active);
        expect(opened(t, n), ['m2/a']);
        expect(st.recordFor('m2/a')!.phase, isNot(Phase.disconnected));
        expect(st.recordFor('m2/b')!.phase, Phase.disconnected);
        expect(st.recordFor('m2/c')!.phase, Phase.disconnected);
        expect(hints.where((h) => h.contains('重连')), isEmpty);
      }, opens: ['m2/a', 'm2/b', 'm2/c']);
    });

    test('with the app lock up the device connects but nothing opens; opening the lock opens them', () {
      env((a, t, port, st, hints) {
        dropThree(a, t, port, st);
        st.setAppLocked(true);
        final n = t.sent.length;
        st.devicesBack();
        a.elapse(const Duration(seconds: 30));
        expect(st.lampOf('m2'), Lamp.active, reason: 'the device connects behind the lock');
        expect(opened(t, n), isEmpty, reason: 'no session opens behind the lock');
        st.setAppLocked(false);
        a.elapse(const Duration(seconds: 1));
        expect(opened(t, n), ['m2/a']);
      }, opens: ['m2/a', 'm2/b', 'm2/c']);
    });

    test('a session the network takes down while the lock is up waits for the lock to open', () {
      env((a, t, port, st, hints) {
        final sa = st.recordFor('m1/a')!.sid!;
        st.setAppLocked(true);
        final n = t.sent.length;
        port.emit(DisconnectedEvent(sa, 'connection closed'));
        a.elapse(const Duration(seconds: 30));
        expect(opened(t, n), isEmpty);
        expect(st.recordFor('m1/a')!.phase, Phase.disconnected);
        st.setAppLocked(false);
        a.elapse(const Duration(seconds: 1));
        expect(opened(t, n), ['m1/a']);
      }, opens: ['m1/a']);
    });
  });

  group('what starts a round', () {
    test('the app back from the background (phones and tablets)', () {
      env((a, t, port, st, hints) {
        st.enterBackground();
        a.elapse(const Duration(seconds: 5));
        offline.clear();
        final n = t.sent.length;
        st.enterForeground();
        a.flushMicrotasks();
        expect(asks(t, 'm2', from: n, fresh: true), 1);
        expect(st.lampOf('m2'), Lamp.active);
        expect(cmdsAbout(t, 'm3', n), isEmpty);
      }, down: {'m2': 'connect timed out'});
    });

    test('the window restored from minimized, and the system awake (AwayWatch)', () {
      env((a, t, port, st, hints) {
        final rig = LockRig(status: lockEvent('skipped', owner: 'skipped', after: 0));
        final away = AwayWatch(rig.lock(), onBack: st.devicesBack);
        a.flushMicrotasks();
        final n = t.sent.length;
        away.set('window', true);
        a.elapse(const Duration(seconds: 2));
        expect(asks(t, 'm2', from: n), 0, reason: 'nothing while minimized');
        offline.clear();
        away.set('window', false);
        a.flushMicrotasks();
        expect(asks(t, 'm2', from: n, fresh: true), 1);
        expect(st.lampOf('m2'), Lamp.active);
        // The system asleep and awake later: another round.
        offline['m2'] = 'connect timed out';
        a.elapse(const Duration(seconds: 16)); // past the 15 s after the round: presence counts as before
        t.emit({'event': 'presence', 'id': 'm2', 'online': false, 'error': 'connect timed out'});
        a.flushMicrotasks();
        expect(st.lampOf('m2'), Lamp.offline);
        away.set('sleep', true);
        offline.clear();
        away.set('sleep', false);
        a.flushMicrotasks();
        expect(asks(t, 'm2', from: n, fresh: true), 2);
        expect(st.lampOf('m2'), Lamp.active);
        away.dispose();
      }, down: {'m2': 'connect timed out'});
    });

    test('the app lock opened', () {
      env((a, t, port, st, hints) {
        st.setAppLocked(true);
        offline.clear();
        final n = t.sent.length;
        st.setAppLocked(false);
        a.flushMicrotasks();
        expect(asks(t, 'm2', from: n, fresh: true), 1);
        expect(st.lampOf('m2'), Lamp.active);
      }, down: {'m2': 'connect timed out'});
    });

    test('the phone\'s lifecycle reaches AwayWatch the same way', () {
      env((a, t, port, st, hints) {
        final rig = LockRig(status: lockEvent('skipped', owner: 'skipped', after: 0));
        final away = AwayWatch(rig.lock(), onBack: st.devicesBack);
        offline.clear();
        final n = t.sent.length;
        away.lifecycle(AppLifecycleState.hidden);
        away.lifecycle(AppLifecycleState.resumed);
        a.flushMicrotasks();
        expect(asks(t, 'm2', from: n, fresh: true), 1);
        away.dispose();
      }, down: {'m2': 'connect timed out'});
    });
  });
}
