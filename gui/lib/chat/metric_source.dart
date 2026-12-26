// Where the bars over the avatars come from (round-table spec §10): `rapp metric ls`, by the hub on a phone or tablet (the
// device request `chat` with the act `metric_ls`, to the device that answers for all, as [HubChatSource] asks it) or by
// this computer's service (the IPC `metric_ls`). The data only: the bars are [MetricBars] (metric_bar.dart).
import 'dart:async';

import '../hub_client.dart';
import '../service_client.dart';
import 'metric_bar.dart';

abstract class MetricSource {
  /// Every Host's two bars and the owner's, as `rapp metric ls` lists them on the device asked: [MetricBoard.slots] of a
  /// device id for a Host, of `me` for the owner. Never throws: a device that does not know `metric_ls` (an older one),
  /// none online, or a failed ask is an empty board, every bar 「还没接入」. Each ask says somebody is looking
  /// (`watch`): while one keeps asking, every device writes its two once a minute, else far less often (rt-now).
  Future<MetricBoard> ls();
}

/// What [MetricSource.ls] asks with: the board is on screen, the 「有人在看」 signal (rt-now).
const metricLsArgs = <String, Object?>{'watch': true};

/// By the hub: [via] is the device that answers for all (the one [HubChatSource] asks for the list); null while none is
/// online.
class HubMetricSource implements MetricSource {
  HubMetricSource(this.hub, {required this.via});
  final HubClient hub;
  final String? Function() via;

  @override
  Future<MetricBoard> ls() async {
    final id = via();
    if (id == null) return const MetricBoard();
    try {
      final m = await hub.chat(id, 'metric_ls', metricLsArgs);
      // `unknown cmd` from a device of before `metric_ls` went by the hub, `old version` from one before `chat`.
      return m['ok'] == false ? const MetricBoard() : MetricBoard.fromJson(m);
    } catch (_) {
      return const MetricBoard();
    }
  }
}

/// By this computer's service (`rapp metric ls`'s IPC).
class ServiceMetricSource implements MetricSource {
  ServiceMetricSource(this.connect);

  /// A connection for one command; closed after it.
  final Future<ServiceConnection> Function() connect;

  @override
  Future<MetricBoard> ls() async {
    try {
      final c = await connect();
      try {
        final m = await c.requestRaw({'cmd': 'metric_ls', ...metricLsArgs});
        return m['ok'] == false ? const MetricBoard() : MetricBoard.fromJson(m);
      } finally {
        unawaited(c.close());
      }
    } catch (_) {
      return const MetricBoard();
    }
  }
}
