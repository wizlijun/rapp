import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/chat/metric_source.dart';
import 'package:rapp/hub_client.dart';

class _NoWire implements HubTransport {
  final _in = StreamController<String>();
  @override
  Stream<String> get lines => _in.stream;
  @override
  void send(String line) {}
  @override
  Future<void> close() => _in.close();
}

/// A hub whose `chat` gives [reply] (a map, or what it throws); what it was asked, as `id act`.
class _Hub extends HubClient {
  _Hub(this.reply) : super(_NoWire());
  final Object Function(String id, String act) reply;
  final asked = <String>[];
  final args = <Map<String, Object?>>[];
  @override
  Future<Map<String, dynamic>> chat(String id, String act, Map<String, Object?> args) async {
    asked.add('$id $act');
    this.args.add(args);
    final r = reply(id, act);
    if (r is Exception) throw r;
    return r as Map<String, dynamic>;
  }
}

void main() {
  test('the metrics come from the device that answers for all, as rapp metric ls lists them', () async {
    final hub = _Hub((_, _) => <String, dynamic>{
          'ok': true,
          'event': 'chat',
          'act': 'metric_ls',
          'metrics': [
            {'who': 'me', 'name': 'hp', 'abbr': 'HP', 'value': 62, 'level': 'warn', 'at': 1, 'ttl': 60, 'from': 'push'},
            {'who': 'me', 'name': 'at', 'abbr': 'AT', 'value': 80, 'at': 1, 'ttl': 60, 'from': 'push'},
            {'who': 'mac2', 'name': 'load', 'abbr': 'LD', 'value': 72, 'at': 1, 'ttl': 300, 'from': 'builtin'},
          ],
          'pick': {'me': ['hp', 'at'], 'mac2': ['load', 'quota']},
        });
    final b = await HubMetricSource(hub, via: () => 'mac2').ls();
    expect(hub.asked, ['mac2 metric_ls']);
    expect(hub.args, [
      {'watch': true}
    ], reason: 'somebody is looking: every device writes its two once a minute while this keeps asking (rt-now)');
    expect(b.slots('me').map((s) => (s.abbr, s.metric?.value)), [('HP', 62.0), ('AT', 80.0)]);
    expect(b.slots('me').first.metric?.level, MetricLevel.warn);
    expect(b.slots('mac2').map((s) => (s.abbr, s.metric?.value)), [('LD', 72.0), ('TK', null)]);
  });

  test('an older device, none online or a failed ask: every bar not connected yet, no error', () async {
    Future<MetricBoard> ls(Object Function(String, String) reply, {String? via = 'mac2'}) =>
        HubMetricSource(_Hub(reply), via: () => via).ls();
    for (final b in [
      await ls((_, _) => <String, dynamic>{'ok': false, 'act': 'metric_ls', 'error': 'unknown cmd'}),
      await ls((_, _) => HubException('old version')),
      await ls((_, _) => <String, dynamic>{'ok': true}, via: null),
    ]) {
      expect(b.metrics, isEmpty);
      expect(b.slots('me').every((s) => s.metric == null), isTrue);
      expect(b.slots('mac2').map((s) => s.abbr), ['LD', 'TK'], reason: 'empty slots still named');
    }
  });
}
