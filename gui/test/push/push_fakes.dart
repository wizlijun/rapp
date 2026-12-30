// Fakes of the phone, the gateway and the hub for the push tests.
import 'dart:async';

import 'package:rapp/push/push_coordinator.dart';
import 'package:rapp/push/push_gateway.dart';
import 'package:rapp/push/push_native.dart';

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
  Future<void> notifySec(int n) async {
    log.add('native:notify sec');
    notified.add({'sec': n});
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

