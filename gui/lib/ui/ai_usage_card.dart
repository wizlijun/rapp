// AI 用量's card in a device column (device-tokens spec §11.1), right under the 余力 row: what is left of each
// subscription's quota, coloured by the tightest level, and today's tasks, busy time and cost. A tap opens the detail.
import 'package:flutter/foundation.dart' show TargetPlatform, defaultTargetPlatform;
import 'package:flutter/material.dart';

import '../ai_usage_model.dart';
import 'ai_usage_detail.dart';
import 'ai_usage_settings.dart' show openAiUsageSettings;
import 'ai_usage_source.dart';
import 'components_page.dart' show componentsSourceOf;
import 'main_state.dart';
import 'tokens.dart';

/// The two lines: 「额度 Claude 剩 38% · Codex 剩 71%」 and 「今天 7 个任务 · 忙碌 6.2h · ≈$41.3」. Offline it shows no
/// quota (it would be out of date), only the last today's numbers with 「离线 · 截至 18:20」.
class AiUsageCard extends StatelessWidget {
  const AiUsageCard({super.key, required this.id, required this.usage, this.offline = false, this.onTap});

  /// The device id, or `local`, for the keys.
  final String id;
  final AiUsage usage;
  final bool offline;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall;
    final quota = offline ? null : aiQuotaLine(usage);
    final today = aiTodayLine(usage, offline: offline);
    final label = [?quota?.text, today].join('，');
    return Semantics(
      button: onTap != null,
      label: 'AI 用量，$label',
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
            child: Row(children: [
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                  if (quota != null)
                    Text(quota.text,
                        key: Key('ai-quota-$id'),
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: small?.copyWith(color: quota.level == AiLevel.ok ? t.text : aiColour(t, quota.level))),
                  Text(today,
                      key: Key('ai-today-$id'), maxLines: 2, overflow: TextOverflow.ellipsis, style: small?.copyWith(color: t.muted)),
                ]),
              ),
              if (onTap != null) Icon(Icons.chevron_right, size: 16, color: t.muted),
            ]),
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
            : (defaultTargetPlatform == TargetPlatform.macOS || defaultTargetPlatform == TargetPlatform.windows)
                ? (task) => state.frontLocalTerm(task.term!)
                : null,
        onSettings: switch (componentsSourceOf(state, id)) {
          final c? => () => openAiUsageSettings(context, c),
          null => null,
        },
      );
}
