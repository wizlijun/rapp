import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/push/push_coordinator.dart';
import 'package:rapp/push/push_gateway.dart';
import 'package:rapp/push/push_native.dart';
import 'package:rapp/push/push_settings.dart';

/// Every call to the fakes, in order.
final log = <String>[];

class FakeNative implements PushNative {
  bool allowed = true;
  PushNativeError? tokenError;
  Map<String, Object?>? pending;
  final tapsOut = StreamController<Map<String, Object?>>.broadcast();
  final notified = <Map<String, Object?>>[];

  @override
  Future<bool> allow() async {
    log.add('native:allow');
    return allowed;
  }

  @override
  Future<PushToken> token() async {
    log.add('native:token');
    if (tokenError case final e?) throw e;
    return const PushToken('beef', 'dev');
  }

  @override
  Future<void> off() async => log.add('native:off');

  @override
  Future<Map<String, Object?>?> taken() async {
    log.add('native:taken');
    final p = pending;
    pending = null;
    return p;
  }

  @override
  Future<void> clear() async => log.add('native:clear');

  @override
  Stream<Map<String, Object?>> get taps => tapsOut.stream;

  @override
  Future<void> start(int count) async => log.add('native:start $count');

  @override
  Future<void> stop() async => log.add('native:stop');

  @override
  Future<void> notify(String id, int n, String term, int seq) async {
    log.add('native:notify $id');
    notified.add({'id': id, 'n': n, 'term': term, 'seq': seq});
  }

  @override
  Future<bool> vendor() async {
    log.add('native:vendor');
    return true;
  }
}

class FakeGateway implements PushGatewayApi {
  PushGatewayError? error;
  var n = 0;

  @override
  Future<String> ticket({required String token, required String env}) async {
    log.add('gateway:ticket $token $env');
    if (error case final e?) throw e;
    return 'T${++n}';
  }
}

class FakeHub implements PushHub {
  final regs = <(String, Map<String, Object?>)>[];
  final alertsSent = <Map<String, Object?>>[];
  final failing = <String>{};
  Map<String, dynamic> openAnswer = {'event': 'push_open', 'ok': false};
  final dueOut = StreamController<Map<String, dynamic>>.broadcast();

  @override
  Future<void> reg(String id, Map<String, Object?> body) async {
    log.add('hub:reg $id ${body['on']}');
    if (failing.contains(id)) throw Exception('offline');
    regs.add((id, body));
  }

  @override
  Future<Map<String, dynamic>> open(String key, String r) async {
    log.add('hub:open $r');
    return openAnswer;
  }

  @override
  Future<void> alerts(Map<String, Object?> body) async {
    log.add('hub:alerts ${body['on']}');
    alertsSent.add(body);
  }

  @override
  Stream<Map<String, dynamic>> get due => dueOut.stream;
}

void main() {
  late Directory dir;
  late FakeNative native;
  late FakeGateway gateway;
  late FakeHub hub;
  late Set<String> online;
  late Map<String, List<String>> muted;
  late DateTime now;
  late List<(String, String)> went;
  late int needsShown;
  late Completer<void>? lock;

  String file() => '${dir.path}/push-phone.json';
  int tz() => now.timeZoneOffset.inMinutes;

  PushCoordinator make({bool ios = true}) => PushCoordinator(
        ios: ios,
        file: file(),
        native: native,
        gateway: gateway,
        hub: hub,
        online: () => online,
        muted: () => muted,
        go: (d, t) async {
          log.add('go $d $t');
          went.add((d, t));
        },
        needsList: () {
          log.add('needs');
          needsShown++;
        },
        unlocked: () => lock?.future ?? Future.value(),
        clock: () => now,
      );

  setUp(() {
    log.clear();
    dir = Directory.systemTemp.createTempSync('push-coord');
    native = FakeNative();
    gateway = FakeGateway();
    hub = FakeHub();
    online = {'d1', 'd2'};
    muted = {
      'd1': ['t-9'],
    };
    now = DateTime(2026, 12, 27, 10);
    went = [];
    needsShown = 0;
    lock = null;
  });
  tearDown(() => dir.deleteSync(recursive: true));

  group('iOS', () {
    test('while off nothing happens: no permission, no token, no gateway, no push_reg', () async {
      final c = make();
      await c.start();
      await c.sync();
      c.front(true);
      c.front(false);
      await c.sync();
      expect(log, isEmpty);
      expect(c.status, PushStatus.off);
      expect(File(file()).existsSync(), isFalse);
    });

    test('turning on: permission, token, ticket, a new key, then push_reg to every online device', () async {
      final c = make();
      await c.start();
      await c.setOn(true);
      expect(log, ['native:allow', 'native:token', 'gateway:ticket beef dev', 'hub:reg d1 true', 'hub:reg d2 true']);
      expect(c.status, PushStatus.on);
      final key = c.settings.key!;
      expect(key, hasLength(43));
      expect(hub.regs.map((r) => r.$1), ['d1', 'd2']);
      expect(hub.regs[0].$2, {'on': true, 'ticket': 'T1', 'key': key, 'tz': tz(), 'muted': ['t-9']});
      expect(hub.regs[1].$2, {'on': true, 'ticket': 'T1', 'key': key, 'tz': tz(), 'muted': <String>[]});
      final kept = PushSettings.load(file());
      expect((kept.on, kept.ticket, kept.key, kept.issued), (true, 'T1', key, now));
      expect(kept.registered, {'d1', 'd2'});
    });

    test('permission refused: stays off, nothing else', () async {
      native.allowed = false;
      final c = make();
      await c.setOn(true);
      expect(log, ['native:allow']);
      expect((c.settings.on, c.status), (false, PushStatus.denied));
    });

    test('no push entitlement in this build: says so, stays off', () async {
      native.tokenError = const PushNativeError('no_entitlement');
      final c = make();
      await c.setOn(true);
      expect(log, ['native:allow', 'native:token']);
      expect((c.settings.on, c.status), (false, PushStatus.noEntitlement));
    });

    test('the gateway is not set up: says so, stays off and lets go of the token', () async {
      gateway.error = const PushGatewayError('push_not_set_up');
      final c = make();
      await c.setOn(true);
      expect(log, ['native:allow', 'native:token', 'gateway:ticket beef dev', 'native:off']);
      expect((c.settings.on, c.settings.key, c.status), (false, null, PushStatus.notSetUp));
      expect(hub.regs, isEmpty);
    });

    test('a device that comes online later gets it once; again when quiet hours or muted sessions change', () async {
      online = {'d1'};
      final c = make();
      await c.setOn(true);
      await c.sync();
      expect(hub.regs.map((r) => r.$1), ['d1']);
      online = {'d1', 'd2'};
      await c.sync();
      await c.sync();
      expect(hub.regs.map((r) => r.$1), ['d1', 'd2']);
      await c.setQuiet(on: true);
      expect(hub.regs.skip(2).map((r) => r.$1), ['d1', 'd2']);
      expect(hub.regs.last.$2['quiet'], [23 * 60, 8 * 60]);
      muted = {
        'd2': ['t-1'],
      };
      await c.sync();
      expect(hub.regs.skip(4).map((r) => r.$1), ['d1', 'd2']);
      expect(hub.regs.skip(4).map((r) => r.$2['muted']), [<String>[], ['t-1']]);
    });

    test('a device that did not take it is tried again, not at once', () async {
      hub.failing.add('d2');
      final c = make();
      await c.setOn(true);
      hub.failing.clear();
      await c.sync();
      expect(hub.regs.map((r) => r.$1), ['d1']);
      now = now.add(const Duration(seconds: 31));
      await c.sync();
      expect(hub.regs.map((r) => r.$1), ['d1', 'd2']);
    });

    test('turning off: push_reg off to those online, the others once they come online, the token let go, key and ticket gone', () async {
      final c = make();
      await c.setOn(true);
      log.clear();
      online = {'d1'};
      await c.setOn(false);
      expect(log, ['native:off', 'native:clear', 'hub:reg d1 false']);
      expect(hub.regs.last.$1, 'd1');
      expect(hub.regs.last.$2, {'on': false});
      expect((c.settings.on, c.settings.key, c.settings.ticket, c.status), (false, null, null, PushStatus.off));
      expect(PushSettings.load(file()).offPending, {'d2'});
      // The next run of the app: d2 is back.
      log.clear();
      online = {'d1', 'd2'};
      final again = make();
      await again.start();
      await again.sync();
      expect(log, ['hub:reg d2 false']);
      expect(PushSettings.load(file()).offPending, isEmpty);
    });

    test('a ticket older than 7 days is got again at start and sent again; a newer one is only sent', () async {
      final c = make();
      await c.setOn(true);
      c.dispose();
      log.clear();
      now = now.add(const Duration(days: 6));
      final a = make();
      await a.start();
      expect(log, ['native:taken', 'hub:reg d1 true', 'hub:reg d2 true']);
      expect(a.settings.ticket, 'T1');
      a.dispose();
      log.clear();
      now = now.add(const Duration(days: 2));
      final b = make();
      await b.start();
      expect(log, ['native:token', 'gateway:ticket beef dev', 'native:taken', 'hub:reg d1 true', 'hub:reg d2 true']);
      expect((b.settings.ticket, b.settings.issued), ('T2', now));
      expect(hub.regs.last.$2['ticket'], 'T2');
    });

    test('a tap opens with the key; it opens: that session, after the app lock', () async {
      final c = make();
      await c.start();
      await c.setOn(true);
      hub.openAnswer = {'event': 'push_open', 'ok': true, 'device': 'd1', 'term': 't-3', 'seq': 1};
      lock = Completer<void>();
      log.clear();
      final f = c.tap({'r': 'R1'});
      await Future<void>.delayed(Duration.zero);
      expect(went, isEmpty, reason: 'not before the lock opens');
      lock!.complete();
      await f;
      expect(log, ['hub:open R1', 'go d1 t-3']);
    });

    test('a tap that does not open: the 需要你 list', () async {
      final c = make();
      await c.setOn(true);
      log.clear();
      await c.tap({'r': 'R1'});
      expect(log, ['hub:open R1', 'needs']);
      await c.tap({'x': 1});
      expect(needsShown, 2);
    });

    test('the tap that started the app is taken once the app is ready, and taps come in as they happen', () async {
      final c = make();
      await c.setOn(true);
      c.dispose();
      hub.openAnswer = {'event': 'push_open', 'ok': true, 'device': 'd2', 'term': 't-1', 'seq': 4};
      native.pending = {'r': 'R0'};
      final a = make();
      await a.start();
      expect(went, [('d2', 't-1')]);
      native.tapsOut.add({'r': 'R2'});
      await Future<void>.delayed(const Duration(milliseconds: 10));
      expect(went, [('d2', 't-1'), ('d2', 't-1')]);
    });

    test('in front: what was delivered is cleared', () async {
      final c = make();
      await c.setOn(true);
      log.clear();
      c.front(true);
      expect(log, ['native:clear']);
    });
  });

  group('Android', () {
    test('while off nothing happens', () async {
      final c = make(ios: false);
      await c.start();
      await c.sync();
      hub.dueOut.add({'event': 'push_due', 'id': 'd1', 'n': 1, 'term': 't', 'seq': 1});
      await Future<void>.delayed(Duration.zero);
      expect(log, isEmpty);
    });

    test('on: permission, the service, alerts with the app in front; behind: fg false', () async {
      final c = make(ios: false);
      await c.start();
      await c.setOn(true);
      expect(log, ['native:allow', 'native:start 2', 'hub:alerts true']);
      expect(hub.alertsSent.last, {
        'on': true,
        'fg': true,
        'quiet': null,
        'tz': tz(),
        'muted': {
          'd1': ['t-9'],
        },
      });
      c.front(false);
      await c.sync();
      expect(hub.alertsSent.last['fg'], false);
      await c.sync();
      expect(hub.alertsSent, hasLength(2), reason: 'sent only when it changes');
      online = {'d1'};
      await c.sync();
      expect(log.last, 'native:start 1');
      expect(c.settings.key, isNull, reason: 'no key, no ticket on Android');
      expect(gateway.n, 0);
    });

    test('a due need is a notification; a tap on it goes to that session', () async {
      final c = make(ios: false);
      await c.start();
      await c.setOn(true);
      hub.dueOut.add({'event': 'push_due', 'id': 'd1', 'n': 2, 'term': 't-5', 'seq': 7});
      await Future<void>.delayed(Duration.zero);
      expect(native.notified, [
        {'id': 'd1', 'n': 2, 'term': 't-5', 'seq': 7},
      ]);
      await c.tap({'id': 'd1', 'term': 't-5'});
      expect(went, [('d1', 't-5')]);
    });

    test('refused: stays off', () async {
      native.allowed = false;
      final c = make(ios: false);
      await c.setOn(true);
      expect(log, ['native:allow']);
      expect(c.status, PushStatus.denied);
    });

    test('off: alerts off and the service stopped', () async {
      final c = make(ios: false);
      await c.setOn(true);
      log.clear();
      await c.setOn(false);
      expect(log, ['hub:alerts false', 'native:stop', 'native:clear']);
      expect(PushSettings.load(file()).on, isFalse);
    });

    test('on at start: the service and alerts again', () async {
      final c = make(ios: false);
      await c.setOn(true);
      c.dispose();
      log.clear();
      final a = make(ios: false);
      await a.start();
      expect(log, ['native:taken', 'native:start 2', 'hub:alerts true']);
    });
  });
}
