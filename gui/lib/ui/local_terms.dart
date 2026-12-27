// 本机列「终端」卡片 (overview-local-terms spec §3): the text terminals rapp-term runs on this machine. Only these
// can be opened from other devices at the same time, so 新建 here opens one in the terminal app.
import 'package:flutter/material.dart';

import '../hub_client.dart' show TermBy, TermRow;
import '../l10n/words.dart';
import '../model_tier.dart' show ModelPolicy;
import '../term/term_id.dart' show termDisplayName;
import 'controls.dart' show RappButton;
import 'fold_more.dart';
import 'keep_mark.dart' show restartedWord;
import 'lamp.dart' show rowBackdrop, rowBorder;
import 'rapp_card.dart';
import 'main_state.dart' show MainState;
import 'model_mark.dart' show modelMarkOf;
import 'card_detail.dart';
import 'card_lines.dart';
import 'card_menu.dart' show CardMenu, CardMenuAction, detailAction, termResetAction;
import 'risk_mark.dart' show RiskKind;
import 'session_block.dart' show HostLook, SessionCard;
import 'term_tree.dart';
import 'tokens.dart';
import 'working_line.dart' show Strain, workingLineFor;

class LocalTerms extends StatelessWidget {
  const LocalTerms({
    super.key,
    required this.rows,
    this.folded = const [],
    required this.onNew,
    this.onClean,
    required this.onFront,
    this.strain = Strain.push,
    this.now,
    this.others = const [],
    this.foldKey = 'local-terms',
    this.moreOpen = false,
    this.onMore,
    this.otherOpen = false,
    this.onOther,
    this.device,
    this.byOf,
    this.parentLives,
    this.deviceName,
    this.onAnswer,
    this.onReset,
    this.modelPolicy,
    this.onQuit,
    this.onRisk,
    this.onAdopt,
    this.dragOf,
  });

  /// A row's card as it picks up to go to the Host or back (adopt-term spec §2.2.1); null: as it is.
  final Widget Function(TermRow row, Widget card)? dragOf;

  /// 「交给 Host」 / 「从 Host 收回」 of a row (adopt-term spec §2.2.2); null, or null for a row: the menu has no such row.
  final CardMenuAction? Function(TermRow row)? onAdopt;

  /// 「退出」 of a row (SF-261215-01); null: the menu has no such row.
  final CardMenuAction Function(TermRow row)? onQuit;

  /// 「标为外部风险」 / 「取消外部风险」 of a row (external-risk spec §3.3); null, or null for a row: the menu has no such row.
  final CardMenuAction? Function(TermRow row)? onRisk;

  /// The tiers of this machine's Host's 模型策略 for the rows' model marks; null: the table's own.
  final ModelPolicy? modelPolicy;

  /// 复位窗口 of a row's window (SF-261211-03); null: the menu has no such row.
  final void Function(String term)? onReset;

  /// Answers the card of rapp on a row with these keys; null: the card shows without buttons.
  final void Function(TermRow row, List<String> keys)? onAnswer;

  /// This machine's id; null before its service says it: nothing then shows who opened a terminal.
  final String? device;

  /// The terminal that opened a row's, whether it still runs, and what a device is called ([byWord]); without them the
  /// row's own `by`, not known, and the id.
  final TermBy? Function(TermRow)? byOf;
  final bool? Function(TermBy)? parentLives;
  final String Function(String)? deviceName;

  /// The terminals that show, in their order.
  final List<TermRow> rows;

  /// The ones under 「还有 N 个」 (the overview decides which: plan 2026-12-04-rapp-overview-fold-attention).
  final List<TermRow> folded;

  /// In a project or the free zone, the terminals outside it: folded into 「其他 N」 under the rows.
  final List<TermRow> others;

  /// The fold rows' keys: `<foldKey>-more` (「还有 N 个」 for [folded]) and `<foldKey>-other` (「其他 N」).
  final String foldKey;

  /// Whether 「还有 N 个」 is open, and what a tap on it asks for.
  final bool moreOpen;
  final ValueChanged<bool>? onMore;

  /// Whether 「其他 N」 is open, and what a tap on it asks for.
  final bool otherOpen;
  final ValueChanged<bool>? onOther;

  /// How hard this machine is pushed, for a working row's line.
  final Strain strain;

  /// The time a working row's pace counts from; null: the clock.
  final DateTime? now;

  /// Null while a 新建 waits: the button is disabled.
  final VoidCallback? onNew;

  /// 「清理」 beside 新建 (term-clean spec §7.1); null where this machine cannot clean: no button.
  final VoidCallback? onClean;

  /// Brings a row's window to the front; null where that cannot be done (e.g. Linux): the rows are not buttons.
  final void Function(String term)? onFront;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall;
    final muted = small?.copyWith(color: t.muted);
    return Column(key: const Key('local-terms'), crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: Row(children: [
          Expanded(child: Text(context.uiAWords.localTermsTitle, style: small?.copyWith(color: t.muted, letterSpacing: t.labelSpacing * t.textSize))),
          if (onClean case final clean?) ...[
            RappButton.secondary(key: const Key('local-terms-clean'), label: context.uiMWords.cleanButton, size: 32, onPressed: clean),
            const SizedBox(width: 8),
          ],
          RappButton.secondary(key: const Key('local-terms-new'), label: context.uiAWords.localTermsNew, size: 32, onPressed: onNew),
        ]),
      ),
      if (rows.isEmpty && folded.isEmpty && others.isEmpty) Text(context.uiAWords.localTermsEmpty, softWrap: true, style: muted),
      for (final (i, w) in _cards(context, rows).indexed) ...[
        if (i > 0) const SizedBox(height: 8),
        w,
      ],
      if (folded.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 4),
          child: FoldMore(
            foldKey: '$foldKey-more',
            label: context.uiAWords.localTermsMore(folded.length),
            closeLabel: context.commonWords.hide,
            open: moreOpen,
            onToggle: () => onMore?.call(!moreOpen),
            children: [
              for (final w in _cards(context, folded)) ...[const SizedBox(height: 8), w],
            ],
          ),
        ),
      if (others.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 8),
          child: FoldMore(
            foldKey: '$foldKey-other',
            label: context.uiAWords.localTermsOthers(others.length),
            open: otherOpen,
            onToggle: () => onOther?.call(!otherOpen),
            dim: true,
            children: [
              for (final w in _cards(context, others)) ...[const SizedBox(height: 8), w],
            ],
          ),
        ),
    ]);
  }

  /// The cards of [part], each terminal a command opened under the one that opened it.
  List<Widget> _cards(BuildContext context, List<TermRow> part) {
    final own = device;
    if (own == null) return [for (final r in part) _row(context, r, null)];
    TermBy? by(TermRow r) => byOf == null ? r.by : byOf!(r);
    bool? lives(TermBy? b) => b == null ? null : parentLives?.call(b);
    return [
      for (final (item: r, :depth) in nestTerms(part, keyOf: (r) => '$own/${r.id}', byOf: (r) {
        final b = by(r);
        return nestBy(b, device: own, parentLives: lives(b));
      }))
        if (by(r) case final b)
          Padding(
            padding: EdgeInsets.only(left: termIndent * depth),
            child: _row(
                context,
                r,
                byWord(b,
                    device: own, nested: depth > 0, parentLives: lives(b), deviceName: deviceName ?? (id) => id)),
          ),
    ];
  }

  Widget _row(BuildContext context, TermRow r, String? by) {
    final card = _card(context, r, by);
    return dragOf?.call(r, card) ?? card;
  }

  Widget _card(BuildContext context, TermRow r, String? by) {
    final front = onFront;
    final answer = onAnswer, reset = onReset;
    return termRowCard(
      context,
      r,
      quit: onQuit?.call(r),
      risk: onRisk?.call(r),
      adopt: onAdopt?.call(r),
      by: by,
      onTap: front == null ? null : () => front(r.id),
      onReset: reset == null ? null : () => reset(r.id),
      strain: strain,
      now: now,
      onAnswer: answer == null ? null : (keys) => answer(r, keys),
      policy: modelPolicy,
    );
  }
}

/// A rapp terminal's card from its row (a [TermRow]), as the 本机 column shows it: keyed `local-term-<id>` unless
/// [frameKey] says otherwise. [by]: who opened it, in words. [onAnswer]: answers the card of rapp on it; null: the
/// card shows without buttons. [onReset]: 复位窗口 in the menu. [risk]: its 外部风险 row in the menu. [menu]: the card's menu for its detail; null: 「详情…」 and
/// [onReset]'s row (a 本机 row keeps no label
/// and joins projects with its session, card-menu spec §4). With [host] it is the Host's card (host-card spec §4): the
/// overview's Host slot and the phone home show it so.
Widget termRowCard(
  BuildContext context,
  TermRow r, {
  String? by,
  VoidCallback? onTap,
  Strain strain = Strain.push,
  DateTime? now,
  void Function(List<String> keys)? onAnswer,
  Key? frameKey,
  HostLook? host,
  CardMenu Function(CardDetail detail)? menu,
  VoidCallback? onReset,
  ModelPolicy? policy,
  CardMenuAction? quit,
  CardMenuAction? risk,
  CardMenuAction? adopt,
}) {
  final t = RappTokens.of(context);
  final w = context.uiAWords;
  final muted = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
  final ps = r.ps;
  final lamp = MainState.localTermLamp(r);
  final lines = cardLines(
    title: termDisplayName(r.shown, r.host),
    kind: CardKind.cli,
    program: r.fg ?? ps?.app,
    status: r.dead ? CardPart(w.localTermsExited) : (ps == null ? lampPart(lamp) : programPart(ps)),
    where: termDisplayName(r.name, r.host),
    others: [if (r.attached > 0) w.localTermsWatching(r.attached), ?restartedWord(r.restarted, now ?? DateTime.now())],
    message: programMessage(ps),
  );
  // The AI CLI in front and the model it is on (model-tier spec §4), in [policy]'s tiers.
  final model = r.dead ? null : modelMarkOf(r.ai, policy: policy);
  final detail = CardDetail(lines: lines, facts: [
    if (model != null) CardFact(w.localTermsModel, model.spoken),
    if (by != null) CardFact(null, by),
  ]);
  final card = SessionCard(
    frameKey: frameKey ?? Key('local-term-${r.id}'),
    lamp: lamp,
    title: lines.title,
    titleWrap: true,
    second: CardSecondLine(lines, style: muted),
    by: by,
    spoken: lines.spoken,
    onTap: onTap,
    working: workingLineFor(ps, up: !r.dead, strain: strain, now: now ?? DateTime.now()),
    menu: menu?.call(detail) ??
        CardMenu(
            detail: detail,
            primary: detailAction(detail),
            actions: [if (onReset != null) termResetAction(onReset), ?adopt, ?risk],
            destructive: [?quit]),
    host: host,
    model: model,
    keep: r.keep,
    adopted: r.adopted,
    // 外部风险 (external-risk spec §3.3): the mark, or on a Host handling words so marked, 「在处理外部的话」.
    risk: r.risk ? RiskKind.card : (r.externalRound ? RiskKind.round : null),
    // The Host's card waits as the overview's cards do (边框、底色 in the warning colour); the 本机 rows keep their
    // plain frame.
    border: host == null ? null : rowBorder(lamp, t),
    backdrop: host == null ? null : rowBackdrop(lamp, t),
  );
  final notes = r.card == null ? noteLines(r.notes) : const <String>[];
  if (r.card == null && notes.isEmpty) return card;
  return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
    card,
    if (r.card != null) RappCardPanel(row: r, onAnswer: onAnswer),
    for (final l in notes) Padding(padding: const EdgeInsets.only(left: 10, top: 2), child: Text(l, style: muted)),
  ]);
}
