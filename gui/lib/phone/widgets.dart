/// Shared building blocks of the phone shell (V1b Task 5). Tokens only (T1).
library;

import 'package:flutter/material.dart';

import '../ui/command_fold.dart';
import '../ui/host_badge.dart';
import '../ui/lamp.dart';
import '../model_tier.dart' show ModelMarkInfo;
import '../ui/main_state.dart' show NeedKind;
import '../ui/model_mark.dart' show ModelMark, modelMarkOnLine, modelMarkTitleGap;
import '../ui/risk_mark.dart' show RiskKind, RiskMark, riskColors, riskFrameWidth;
import '../ui/tokens.dart';
import 'home_model.dart';
import '../ui/alert_marks.dart';
import '../l10n/words.dart';
import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';

/// The reply stack of a session (pinned card, outcome line, 按住说话) stays this wide at most, centred: a hold
/// button across a landscape phone reads as a banner, not a button. The pages and the picture use the whole width
/// (phone fit-and-voice 7a, 7e, 2026-12-04).
const phoneStackMaxWidth = 480.0;
const phoneTap = 56.0;
const phonePrimaryTap = 64.0;


/// The page frame: background, safe area, the content across the whole width (7e, 2026-12-04; F4's 480 cap is gone).
class PhonePage extends StatelessWidget {
  const PhonePage({super.key, required this.child, this.title, this.onBack, this.offline = false, this.trailing});
  final Widget child;

  /// At the right end of the 返回 row.
  final Widget? trailing;
  final String? title;
  final VoidCallback? onBack;
  final bool offline;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    return ColoredBox(
      color: t.bg,
      child: SafeArea(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (offline)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 8, horizontal: 16),
                child: Text(context.phoneWords.widgetsOffline, style: style?.copyWith(color: t.muted)),
              ),
            if (onBack != null || title != null)
              SizedBox(
                height: phoneTap,
                child: Row(
                  children: [
                    if (onBack != null)
                      InkWell(
                        onTap: onBack,
                        child: Container(
                          constraints: const BoxConstraints(minWidth: phoneTap),
                          height: phoneTap,
                          alignment: Alignment.center,
                          padding: const EdgeInsets.symmetric(horizontal: 16),
                          child: Text(context.phoneWords.widgetsBack, style: style?.copyWith(color: t.text)),
                        ),
                      ),
                    if (title != null)
                      Expanded(
                        child: Padding(
                          padding: const EdgeInsets.symmetric(horizontal: 16),
                          child: Text(title!, style: style?.copyWith(color: t.text, fontWeight: FontWeight.w600)),
                        ),
                      ),
                    if (title == null && trailing != null) const Spacer(),
                    ?trailing,
                  ],
                ),
              ),
            // Q2: the back button and what is under it are 12 apart.
            if (onBack != null || title != null) const SizedBox(height: 12),
            Expanded(child: child),
          ],
        ),
      ),
    );
  }
}

/// A small button floating over a session's picture (返回, 看原样, ⋯, ⌨; 7c, 8b): a [phoneTap] hit area whose face is a
/// 40 high pill on the float background, so the picture shows around it. [icon] alone draws an icon face, [label]
/// still names it for a screen reader.
class PhoneFloatButton extends StatelessWidget {
  const PhoneFloatButton({super.key, required this.label, required this.onPressed, this.icon, this.active = false});
  final String label;
  final IconData? icon;
  final VoidCallback? onPressed;

  /// Drawn lit (the ⌨ while the text area is open).
  final bool active;

  static const face = 40.0;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium?.copyWith(color: active ? t.bg : t.text);
    final deco = active
        ? BoxDecoration(color: t.text, borderRadius: BorderRadius.circular(face / 2))
        : t.floatBox().copyWith(borderRadius: BorderRadius.circular(face / 2));
    return Semantics(
      button: true,
      label: label,
      excludeSemantics: true,
      onTap: onPressed,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onPressed,
        child: Container(
          constraints: const BoxConstraints(minWidth: phoneTap, minHeight: phoneTap),
          alignment: Alignment.center,
          child: Container(
            height: face,
            constraints: const BoxConstraints(minWidth: face),
            padding: EdgeInsets.symmetric(horizontal: icon == null ? 14 : 8),
            alignment: Alignment.center,
            decoration: deco,
            child: icon == null
                ? Text(label, style: style)
                : Icon(icon, size: 22, color: active ? t.bg : t.text),
          ),
        ),
      ),
    );
  }
}

class PhoneButton extends StatelessWidget {
  const PhoneButton({super.key, required this.label, this.onPressed, this.primary = false, this.tall = false});
  final String label;
  final VoidCallback? onPressed;
  final bool primary;

  /// A button on a card (and a primary one) is [phonePrimaryTap] high, others [phoneTap].
  final bool tall;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    // Paper draws nothing faded: an off button is grey words in a grey frame.
    final off = t.eink && onPressed == null;
    final deco = off
        ? t.raiseBox(border: t.muted)
        : primary
            ? BoxDecoration(color: t.text, borderRadius: BorderRadius.circular(t.r), border: t.frame(t.text))
            : t.raiseBox();
    return Opacity(
      opacity: onPressed == null && !t.eink ? 0.4 : 1,
      child: Semantics(
        button: true,
        enabled: onPressed != null,
        label: label,
        excludeSemantics: true,
        onTap: onPressed,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: onPressed,
          child: Container(
            constraints: BoxConstraints(minHeight: primary || tall ? phonePrimaryTap : phoneTap),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
            alignment: Alignment.center,
            decoration: deco,
            child: Text(
              label,
              textAlign: TextAlign.center,
              softWrap: true,
              style: style?.copyWith(color: off ? t.muted : (primary ? t.bg : t.text), fontWeight: FontWeight.w600),
            ),
          ),
        ),
      ),
    );
  }
}

/// When a message was sent ([at] in Unix seconds): today the time, yesterday 「昨天」, earlier the date.
String phoneWhen(int at, DateTime now, {PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  String two(int v) => v.toString().padLeft(2, '0');
  final d = DateTime.fromMillisecondsSinceEpoch(at * 1000);
  final hm = '${two(d.hour)}:${two(d.minute)}';
  bool on(DateTime day) => d.year == day.year && d.month == day.month && d.day == day.day;
  if (on(now)) return hm;
  if (on(DateTime(now.year, now.month, now.day - 1))) return w.widgetsYesterday(hm);
  return d.year == now.year
      ? w.widgetsDate('${d.month}', '${d.day}', hm)
      : w.widgetsDateYear('${d.year}', '${d.month}', '${d.day}', hm);
}

/// Only a message has a time to show: the others are about now.
String? _sent(HomeItem i, PhoneL10n w) =>
    i.kind == HomeKind.message && i.since > 0 ? phoneWhen(i.since, DateTime.now(), words: w) : null;

String _source(HomeItem i, PhoneL10n w) =>
    [i.what, i.program, i.term, i.device, ?_sent(i, w)].where((s) => s.isNotEmpty).join(' · ');

String _spoken(HomeItem i, PhoneL10n w, [ModelMarkInfo? model, RiskKind? risk]) {
  final sep = w.widgetsSpokenSeparator;
  final said = model == null ? _said(i, w) : '${_said(i, w)}$sep${model.spoken}';
  final whose = i.hostAgent ? 'Host$sep$said' : said;
  return risk == null ? whose : '${risk == RiskKind.card ? RiskMark.word : RiskMark.roundWord}$sep$whose';
}

String _said(HomeItem i, PhoneL10n w) {
  final sep = w.widgetsSpokenSeparator;
  if (i.kind == HomeKind.message) return [i.what, if (i.device.isNotEmpty) i.device, ?_sent(i, w), i.line].join(sep);
  final who = '${i.what}$sep${i.program}${i.term.isEmpty ? '' : '$sep${i.term}'}';
  return ['${w.widgetsSpokenOn(who, i.device)}$sep${i.line}', ?i.by].join(sep);
}

String buttonLabel(HomeButton b, {PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  return switch (b) {
    HomeButton.goLook => w.widgetsGoLook,
    HomeButton.reconnect => w.widgetsReconnect,
    HomeButton.gotIt => w.widgetsGotIt,
    HomeButton.enterPassword => w.widgetsEnterPassword,
  };
}

/// A compact list row: lamp, `what · program · terminal · device`, then the line, then who opened the terminal.
class PhoneRow extends StatelessWidget {
  const PhoneRow({super.key, required this.item, required this.onTap, this.model, this.risk});
  final HomeItem item;
  final VoidCallback onTap;

  /// Its terminal is marked 外部风险, or a Host handles words so marked: [RiskMark] first on the first line.
  final RiskKind? risk;

  /// The model mark of the terminal's AI CLI (model-tier spec §4), at the first line's right end; null: none.
  final ModelMarkInfo? model;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    final w = context.phoneWords;
    // Bull: a row that waits for you shows its source on a yellow block with a bell (SF-261213-11).
    Widget source() => item.kind == HomeKind.waiting && t.alertShapes
        ? Align(alignment: Alignment.centerLeft, child: needsBlock(context, _source(item, w), style: style, maxLines: null))
        : Text(_source(item, w), style: style?.copyWith(color: t.text));
    // Q2: two rows to tap are 12 apart.
    return Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: Semantics(
        button: true,
        excludeSemantics: true,
        label: _spoken(item, w, model, risk),
        onTap: onTap,
        child: InkWell(
          onTap: onTap,
          child: Container(
            constraints: const BoxConstraints(minHeight: phoneTap),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
            decoration: BoxDecoration(border: Border(bottom: t.side(t.fade(t.line, 0.5)))),
            child: Row(
              children: [
                StatusLamp(item.lamp),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                        if (risk case final r?) ...[RiskMark(kind: r), const SizedBox(width: 6)],
                        if (item.hostAgent) ...[HostBadge(deviceId: item.termAt?.device), const SizedBox(width: 6)],
                        if (model case final m?) ...[
                          Expanded(child: source()),
                          const SizedBox(width: modelMarkTitleGap),
                          modelMarkOnLine(context, m, style),
                        ] else
                          Flexible(child: source()),
                      ]),
                      if (item.line.isNotEmpty) Text(item.line, style: style?.copyWith(color: t.muted)),
                      if (item.by case final words?) Text(words, style: style?.copyWith(color: t.muted)),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// One thing that needs a look: source line (C1), the line, who opened the terminal, at most one button (C3).
class PhoneCard extends StatelessWidget {
  const PhoneCard(
      {super.key, required this.item, required this.onOpen, required this.onButton, this.actions, this.onFiles, this.model, this.risk});
  final HomeItem item;

  /// Its terminal is marked 外部风险, or a Host handles words so marked: [RiskMark] first on the first line, and a card
  /// that does not wait for you takes its frame in the warning colour.
  final RiskKind? risk;

  /// The model mark of the terminal's AI CLI (model-tier spec §4), at the first line's right end; null: none.
  final ModelMarkInfo? model;
  final VoidCallback? onOpen;
  final VoidCallback? onButton;

  /// A tap on the line that says how many files the session handed over; null: the line is only text.
  final VoidCallback? onFiles;

  /// Replaces the single button (the reply area); null keeps it.
  final Widget? actions;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    final w = context.phoneWords;
    final waiting = item.kind == HomeKind.waiting;
    final deco = BoxDecoration(
      // Paper: no pale fill; a card that needs you has a 3 px red frame (its source line is red too).
      color: waiting && !t.eink ? t.tint : t.panel.first,
      borderRadius: BorderRadius.circular(t.r),
      border: t.eink && waiting
          ? Border.all(color: t.accent, width: 3)
          : (waiting && t.alertShapes
              ? Border.all(color: t.attention, width: 2)
              : (!waiting && risk != null
                  ? Border.all(color: riskColors(t).fill, width: riskFrameWidth)
                  : t.frame(waiting ? t.attention : t.line))),
    );
    final open = item.sessionKey == null && item.need?.kind != NeedKind.hostSuggest && item.need?.kind != NeedKind.hostCron ? null : onOpen;
    return Semantics(
      container: true,
      label: _spoken(item, w, model, risk),
      onTap: open,
      child: DecoratedBox(
        decoration: deco,
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              ExcludeSemantics(
                child: InkWell(
                  onTap: open,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      mainAxisAlignment: MainAxisAlignment.center,
                      children: [
                        Row(
                          children: [
                            StatusLamp(item.lamp),
                            const SizedBox(width: 12),
                            if (risk case final r?) ...[RiskMark(kind: r), const SizedBox(width: 6)],
                            if (item.hostAgent) ...[HostBadge(deviceId: item.termAt?.device), const SizedBox(width: 6)],
                            Expanded(
                              // Bull: what waits for you is a solid yellow block with a bell, not the theme's red.
                              child: waiting && t.alertShapes
                                  ? Align(alignment: Alignment.centerLeft, child: needsBlock(context, _source(item, w), style: style, maxLines: null))
                                  : Text(
                                      _source(item, w),
                                      style: style?.copyWith(color: waiting ? t.attention : t.text, fontWeight: FontWeight.w600),
                                    ),
                            ),
                            if (model case final m?) ...[const SizedBox(width: modelMarkTitleGap), ModelMark(m)],
                          ],
                        ),
                        if (item.line.isNotEmpty)
                          Padding(
                            padding: const EdgeInsets.only(top: 8),
                            child: Text(item.line, style: style?.copyWith(color: t.text)),
                          ),
                        if (item.raw case final raw?)
                          CommandFold(key: const Key('card-raw'), label: w.widgetsShowRaw, command: raw, fontSize: style?.fontSize),
                        if (item.by case final words?)
                          Padding(
                            padding: const EdgeInsets.only(top: 4),
                            child: Text(words, style: style?.copyWith(color: t.muted)),
                          ),
                      ],
                    ),
                  ),
                ),
              ),
              if (item.files > 0 && onFiles != null)
                InkWell(
                  key: const Key('card-files'),
                  onTap: onFiles,
                  child: Container(
                    constraints: const BoxConstraints(minHeight: phoneTap),
                    alignment: Alignment.centerLeft,
                    child: Text(w.widgetsFiles(item.files), style: style?.copyWith(color: t.muted)),
                  ),
                ),
              const SizedBox(height: 12),
              actions ?? PhoneButton(label: buttonLabel(item.button, words: w), onPressed: onButton, tall: true),
            ],
          ),
        ),
      ),
    );
  }
}
