// AI 用量's card in a device column (device-tokens spec §11.1), right under the 余力 row: what is left of each
// subscription's quota, coloured by the tightest level, and today's tasks, busy time and cost. A tap opens the detail.
import 'dart:async';

import 'package:flutter/foundation.dart' show TargetPlatform, defaultTargetPlatform;
import 'package:flutter/material.dart';

import '../ai_usage_model.dart';
import '../l10n/words.dart';
import 'ai_usage_detail.dart';
import 'ai_usage_settings.dart' show openAiUsageSettings;
import 'ai_usage_source.dart';
import 'components_page.dart' show componentsSourceOf;
import 'main_state.dart';
import 'tokens.dart';

/// The two lines: 「额度 Claude 剩 38% · Codex 剩 71%」 and 「今天 7 个任务 · 工时 12.4h · 忙碌 6.2h · ≈$41.3」. Offline it shows no
/// quota (it would be out of date), only the last today's numbers with 「离线 · 截至 18:20」.
///
/// Numbers more than 30 minutes old are grey: a subscription whose quota reading is that old, and the whole card when
/// the device has sent nothing for that long (the detail says when it last did). It turns grey on its own as time
/// passes, without a new snapshot.
class AiUsageCard extends StatefulWidget {
  const AiUsageCard({super.key, required this.id, required this.usage, this.offline = false, this.onTap, this.now});

  /// The device id, or `local`, for the keys.
  final String id;
  final AiUsage usage;
  final bool offline;
  final VoidCallback? onTap;
  final DateTime Function()? now;

  @override
  State<AiUsageCard> createState() => _AiUsageCardState();
}

class _AiUsageCardState extends State<AiUsageCard> {
  Timer? _greying;

  @override
  void dispose() {
    _greying?.cancel();
    super.dispose();
  }

  /// Builds again when the next of the card's times goes out of date.
  void _scheduleGreying(DateTime now) {
    _greying?.cancel();
    _greying = null;
    final u = widget.usage;
    DateTime? next;
    for (final t in [u.at, for (final s in u.subs) s.quotaReadAt]) {
      final at = aiStaleAt(t, now);
      if (at != null && (next == null || at.isBefore(next))) next = at;
    }
    if (next == null) return;
    _greying = Timer(next.difference(now), () {
      if (mounted) setState(() {});
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    final small = Theme.of(context).textTheme.bodySmall;
    final now = (widget.now ?? DateTime.now)();
    _scheduleGreying(now);
    final usage = widget.usage, id = widget.id, onTap = widget.onTap;
    final stale = aiIsStale(usage.at, now);
    final quota = widget.offline ? null : aiQuotaLine(usage, now: now);
    final today = aiTodayLine(usage, offline: widget.offline);
    final label = [?quota?.text, today, if (stale) w.aiUsageCardStale(aiRefreshWord(usage.at, now))].join(w.aiUsageCardSep);
    final fresh = quota == null || quota.level == AiLevel.ok ? t.text : aiColour(t, quota.level);
    return Semantics(
      button: onTap != null,
      label: w.aiUsageCardSemantics(label),
      excludeSemantics: true,
      onTap: onTap,
      child: Material(
        type: MaterialType.transparency,
        child: InkWell(
          key: Key('ai-card-$id'),
          onTap: onTap,
          borderRadius: BorderRadius.circular(t.r),
          child: Container(
            decoration: t.panelBox(border: t.line),
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
            child: Opacity(
              key: Key('ai-card-body-$id'),
              // Paper draws nothing see-through: there the stale numbers are only in the secondary colour.
              opacity: stale && !t.eink ? 0.5 : 1,
              child: Row(children: [
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                    if (quota != null)
                      Text.rich(
                        TextSpan(children: [
                          TextSpan(text: '${w.aiUsageCardQuota} '),
                          for (final (i, p) in quota.parts.indexed) ...[
                            if (i > 0) const TextSpan(text: ' · '),
                            TextSpan(text: p.text, style: TextStyle(color: stale || p.stale ? t.muted : fresh)),
                          ],
                        ]),
                        key: Key('ai-quota-$id'),
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: small?.copyWith(color: stale ? t.muted : fresh),
                      ),
                    // Offline it has no quota line: today's numbers may take three (离线 · 截至, then 工时 and 忙碌 whole).
                    Text(today,
                        key: Key('ai-today-$id'),
                        maxLines: widget.offline ? 3 : 2,
                        overflow: TextOverflow.ellipsis,
                        style: small?.copyWith(color: t.muted)),
                  ]),
                ),
                if (onTap != null) Icon(Icons.chevron_right, size: 16, color: t.muted),
              ]),
            ),
          ),
        ),
      ),
    );
  }
}

/// Device [id]'s card (this machine's when null), or nothing while the component is off or has nothing to show.
/// [fullScreen]: the detail is a page (phone).
Widget aiUsageCardOf(BuildContext context, MainState state, String? id, {bool fullScreen = false}) {
  final view = state.aiUsageOf(id);
  final source = aiUsageSourceOf(state, id);
  if (view == null || source == null) return const SizedBox.shrink();
  return Padding(
    padding: const EdgeInsets.only(top: 4),
    child: AiUsageCard(
      id: id ?? 'local',
      usage: view.usage,
      offline: view.offline,
      now: state.now,
      onTap: () => openAiUsageDetail(context, state, id, fullScreen: fullScreen),
    ),
  );
}

/// Opens device [id]'s AI 用量 detail (this machine's when null): its card's tap, and the overview's 今日算力.
Future<void> openAiUsageDetail(BuildContext context, MainState state, String? id, {bool fullScreen = false}) async {
  final source = aiUsageSourceOf(state, id);
  if (source == null) return;
  await showAiUsageDetail(
        context,
        source,
        fullScreen: fullScreen,
        now: state.now,
        // A task running in a rapp terminal now: that terminal, opened or brought up (this machine's in its terminal app).
        onTerm: id != null
            ? (task) => state.openOrSwitch(id, task.term!, task.title.isEmpty ? task.term! : task.title)
            : (defaultTargetPlatform == TargetPlatform.macOS ||
                    defaultTargetPlatform == TargetPlatform.linux ||
                    defaultTargetPlatform == TargetPlatform.windows)
                ? (task) => state.frontLocalTerm(task.term!)
                : null,
        onSettings: switch (componentsSourceOf(state, id)) {
          final c? => () => openAiUsageSettings(context, c),
          null => null,
        },
      );
}
