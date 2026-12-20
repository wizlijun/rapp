// The 公共服务连不上 bar (spec 2026-12-18-rapp-service-down-banner §3.4): one line in the warning colour with ⚠ per
// service that is down, its details under it on a tap (never a dialog), 「重试」 and 「收起」; put away, a small mark;
// back, a plain 「中继恢复了」 for a few seconds. On the overview (computer, iPad) and the phone's home, at the top.
import 'package:flutter/material.dart';

import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import '../state/service_watch.dart';
import 'alert_marks.dart' show alertWarnIcon;
import 'controls.dart';
import 'tokens.dart';

/// Every bar, mark and 「恢复了」 line the watch has now; nothing at all when it has none.
class ServiceBars extends StatelessWidget {
  const ServiceBars({super.key, required this.watch, this.padding = EdgeInsets.zero});
  final ServiceWatch watch;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: watch,
      builder: (context, _) {
        final bars = watch.bars, marks = watch.marks, back = watch.recovered;
        if (bars.isEmpty && marks.isEmpty && back.isEmpty) return const SizedBox.shrink();
        final now = watch.now();
        return Padding(
          padding: padding,
          child: Column(
            key: const Key('service-bars'),
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final s in bars) ...[_Bar(watch: watch, service: s, now: now), const SizedBox(height: 6)],
              if (marks.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(bottom: 6),
                  child: Wrap(spacing: 6, runSpacing: 4, children: [for (final s in marks) ServiceDownMark(watch: watch, service: s)]),
                ),
              for (final s in back)
                Padding(
                  padding: const EdgeInsets.only(bottom: 6, left: 4),
                  child: Text(serviceRecoveredLine(s),
                      key: Key('service-recovered-${s.name}'), style: TextStyle(color: RappTokens.of(context).muted)),
                ),
            ],
          ),
        );
      },
    );
  }
}

class _Bar extends StatelessWidget {
  const _Bar({required this.watch, required this.service, required this.now});
  final ServiceWatch watch;
  final PublicService service;
  final DateTime now;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiMWords;
    final o = watch.of(service);
    final line = serviceDownLine(service, addr: o.addr, error: o.error, effect: o.effect);
    final style = Theme.of(context).textTheme.bodyMedium ?? const TextStyle();
    return Container(
      key: Key('service-bar-${service.name}'),
      decoration: BoxDecoration(
        color: Color.alphaBlend(t.warn.withValues(alpha: 0.12), t.bg),
        borderRadius: BorderRadius.circular(t.r),
        border: Border.all(color: t.warn, width: 1.5),
      ),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        InkWell(
          key: Key('service-bar-tap-${service.name}'),
          // A tap opens or closes the details; it takes no focus from where the user is typing.
          canRequestFocus: false,
          borderRadius: BorderRadius.circular(t.r),
          onTap: () => watch.expand(service, !o.expanded),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Padding(
                padding: const EdgeInsets.only(top: 1, right: 8),
                child: Icon(alertWarnIcon, key: Key('service-warn-${service.name}'), size: (style.fontSize ?? 14) + 4, color: t.warn),
              ),
              Expanded(
                child: Text(line,
                    key: Key('service-line-${service.name}'),
                    style: style.copyWith(color: t.warn, fontWeight: FontWeight.w600)),
              ),
              Icon(o.expanded ? Icons.expand_less : Icons.expand_more, size: 18, color: t.muted),
            ]),
          ),
        ),
        if (o.expanded)
          Padding(
            key: Key('service-detail-${service.name}'),
            padding: const EdgeInsets.fromLTRB(38, 0, 12, 10),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              for (final l in serviceDetailLines(service, o, now))
                Padding(padding: const EdgeInsets.only(bottom: 2), child: Text(l, style: style.copyWith(color: t.text))),
              const SizedBox(height: 6),
              Wrap(spacing: 8, runSpacing: 6, children: [
                RappButton.secondary(
                    key: Key('service-retry-${service.name}'),
                    label: w.serviceBarRetry,
                    size: 32,
                    oneLine: true,
                    onPressed: () => watch.retry(service)),
                RappButton.secondary(
                    key: Key('service-collapse-${service.name}'),
                    label: context.commonWords.hide,
                    size: 32,
                    oneLine: true,
                    onPressed: () => watch.collapse(service)),
              ]),
            ]),
          ),
      ]),
    );
  }
}

/// What stays of a bar put away: ⚠ and the service's name; a tap brings the bar back, open.
class ServiceDownMark extends StatelessWidget {
  const ServiceDownMark({super.key, required this.watch, required this.service});
  final ServiceWatch watch;
  final PublicService service;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Tooltip(
      message: context.uiMWords.serviceBarMarkTip(serviceName(service)),
      child: InkWell(
        key: Key('service-mark-${service.name}'),
        canRequestFocus: false,
        borderRadius: BorderRadius.circular(t.r),
        onTap: () => watch.expand(service),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
          decoration: BoxDecoration(borderRadius: BorderRadius.circular(t.r), border: Border.all(color: t.warn)),
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            Icon(alertWarnIcon, size: 14, color: t.warn),
            const SizedBox(width: 4),
            Text(serviceName(service), style: TextStyle(color: t.warn, fontSize: 12)),
          ]),
        ),
      ),
    );
  }
}

/// The tray menu's first line while a service is down (bar up or put away); null when none is.
String? serviceTrayLine(ServiceWatch w) {
  final down = [for (final s in PublicService.values) if (w.down(s)) serviceName(s)];
  final words = uiMNow;
  return down.isEmpty ? null : words.serviceBarTrayLine(down.join(words.serviceBarListSeparator));
}
