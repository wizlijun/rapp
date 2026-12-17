import 'dart:async';

import 'package:rapp/hub_client.dart';
import 'package:rapp/service_client.dart';

/// This computer's service for the first-run card: never connects; the test sets what it says.
class FirstRunMon extends ServiceMonitor {
  FirstRunMon() : super(readToken: () async => null);

  /// What [connectString] gives; null is a service too old for it.
  String? connect = 'rapp-connect:v1:test';

  /// How many times [connectString] was asked.
  var connects = 0;

  /// How many times [checkPermissions] was asked, and what it puts in place when [grant] is set.
  var checks = 0;
  ServiceStatus? grant;
  final prompts = <bool>[];

  void set(List<ServiceSession> sessions) {
    final s = status;
    status = ServiceStatus(
        id: s?.id ?? 'me',
        screenRecording: s?.screenRecording ?? false,
        accessibility: s?.accessibility ?? false,
        relayAddr: s?.relayAddr,
        sessions: sessions);
    notifyListeners();
  }

  void setTerms(TermList? l) {
    localTerms = l;
    notifyListeners();
  }

  void setStatus(ServiceStatus s) {
    status = s;
    notifyListeners();
  }

  @override
  Future<String?> connectString() async {
    connects++;
    return connect;
  }

  @override
  Future<void> checkPermissions({bool prompt = false}) async {
    checks++;
    prompts.add(prompt);
    if (grant case final g?) {
      status = g;
      notifyListeners();
    }
  }

  @override
  Future<String> termOpen({String? shell, required String app, String? from, void Function(String app)? onInstead}) =>
      Completer<String>().future;
}
