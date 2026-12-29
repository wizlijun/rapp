// The round table's way to S3's chat page (gui/lib/chat/chat_page.dart) and to the bars (metric_ls): one thin place, so
// what the page takes changes here only.
import 'dart:async';

import 'package:flutter/widgets.dart';

import '../chat/chat_drafts.dart';
import '../chat/chat_model.dart';
import '../chat/chat_page.dart';
import '../chat/chat_source.dart';
import '../chat/metric_bar.dart';
import '../chat/metric_source.dart' show metricLsArgs;
import '../service_client.dart';
import 'roundtable_controller.dart' show RtMetrics;

/// Makes the chat page that comes in over the table.
typedef RtChatPageBuilder = Widget Function({
  Key? key,
  required ChatSource source,
  required String device,
  ChatHost? host,
  Widget? top,
  VoidCallback? onClose,
  String? draft,
  String? draftWhy,
  Widget Function(BuildContext context, ChatHost host)? askCard,
  Future<bool> Function(ChatHost host, String text)? answer,
  bool Function()? onTerminal,
  MetricBoard? metrics,
  bool Function()? queueFirst,
  Widget Function(BuildContext context, void Function(String text) say)? hold,
  int? turnAt,
});

/// S3's [ChatPage] with the round table's slots: [top] is the row of the Hosts it covers and the summary button; [hold] is
/// hold to talk on its reply bar (a Pad's, sketch 06).
Widget rtChatPage({
  Key? key,
  required ChatSource source,
  required String device,
  ChatHost? host,
  Widget? top,
  VoidCallback? onClose,
  String? draft,
  String? draftWhy,
  Widget Function(BuildContext context, ChatHost host)? askCard,
  Future<bool> Function(ChatHost host, String text)? answer,
  bool Function()? onTerminal,
  MetricBoard? metrics,
  bool Function()? queueFirst,
  Widget Function(BuildContext context, void Function(String text) say)? hold,
  int? turnAt,
  ChatDrafts? drafts,
}) =>
    ChatPage(
      key: key,
      source: source,
      device: device,
      host: host,
      top: top,
      onClose: onClose,
      draft: draft,
      draftWhy: draftWhy,
      askCard: askCard,
      answer: answer,
      onTerminal: onTerminal,
      metrics: metrics,
      queueFirst: queueFirst,
      hold: hold,
      turnAt: turnAt,
      drafts: drafts,
      // Over the table the round table's bar has its own back on the left: the chat's close is the × on its right
      // (sketch 06), so the two never sit one over the other.
      closeAtEnd: true,
    );

/// [rtChatPage] whose input waits in [drafts] while the app lives (phone-offline spec).
RtChatPageBuilder rtChatPageKeeping(ChatDrafts drafts) => ({key, required source, required device, host, top, onClose, draft,
        draftWhy, askCard, answer, onTerminal, metrics, queueFirst, hold, turnAt}) =>
    rtChatPage(
        key: key, source: source, device: device, host: host, top: top, onClose: onClose, draft: draft, draftWhy: draftWhy,
        askCard: askCard, answer: answer, onTerminal: onTerminal, metrics: metrics, queueFirst: queueFirst, hold: hold,
        turnAt: turnAt, drafts: drafts);

/// The bars by this computer's service (metric_ls), on a connection of its own for each ask.
RtMetrics serviceMetrics(Future<ServiceConnection> Function() connect) => () async {
      final c = await connect();
      try {
        final m = await c.requestRaw({'cmd': 'metric_ls', ...metricLsArgs});
        if (m['ok'] == false) throw ChatException('${m['error'] ?? 'unknown'}');
        return MetricBoard.fromJson(m);
      } finally {
        unawaited(c.close());
      }
    };

/// No way to the bars (no service and no hub): two empty places over each avatar.
Future<MetricBoard> noMetrics() async => const MetricBoard();
