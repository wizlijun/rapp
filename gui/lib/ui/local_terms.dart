// 本机列「终端」卡片 (overview-local-terms spec §3): the text terminals rapp-term runs on this machine. Only these
// can be opened from other devices at the same time, so 新建 here opens one in the terminal app.
import 'package:flutter/material.dart';

import '../hub_client.dart' show TermRow;
import '../term/term_id.dart' show termDisplayName;
import 'controls.dart' show RappButton;
import 'fold_more.dart';
import 'main_state.dart' show MainState;
import 'card_detail.dart';
import 'card_lines.dart';
import 'session_block.dart' show SessionCard;
import 'tokens.dart';
import 'working_line.dart' show Strain, workingLineFor;

class LocalTerms extends StatelessWidget {
  const LocalTerms({
    super.key,
    required this.rows,
    this.folded = const [],
    required this.onNew,
    required this.onFront,
    this.strain = Strain.push,
    this.now,
    this.others = const [],
    this.foldKey = 'local-terms',
    this.moreOpen = false,
    this.onMore,
    this.otherOpen = false,
    this.onOther,
  });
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
          Expanded(child: Text('终端', style: small?.copyWith(color: t.muted, letterSpacing: t.labelSpacing * t.textSize))),
          RappButton.secondary(key: const Key('local-terms-new'), label: '新建', size: 32, onPressed: onNew),
        ]),
      ),
      if (rows.isEmpty && folded.isEmpty && others.isEmpty) Text('用 rapp 开的终端，其他设备也能打开', softWrap: true, style: muted),
      for (final (i, r) in rows.indexed) ...[
        if (i > 0) const SizedBox(height: 8),
        _row(r, muted),
      ],
      if (folded.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 4),
          child: FoldMore(
            foldKey: '$foldKey-more',
            label: '还有 ${folded.length} 个',
            closeLabel: '收起',
            open: moreOpen,
            onToggle: () => onMore?.call(!moreOpen),
            children: [
              for (final r in folded) ...[const SizedBox(height: 8), _row(r, muted)],
            ],
          ),
        ),
      if (others.isNotEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 8),
          child: FoldMore(
            foldKey: '$foldKey-other',
            label: '其他 ${others.length}',
            open: otherOpen,
            onToggle: () => onOther?.call(!otherOpen),
            dim: true,
            children: [
              for (final r in others) ...[const SizedBox(height: 8), _row(r, muted)],
            ],
          ),
        ),
    ]);
  }

  Widget _row(TermRow r, TextStyle? muted) {
    final ps = r.ps;
    final lines = cardLines(
      title: termDisplayName(r.shown, r.host),
      kind: CardKind.cli,
      program: r.fg ?? ps?.app,
      status: r.dead ? const CardPart('已退出') : (ps == null ? lampPart(MainState.localTermLamp(r)) : programPart(ps)),
      where: termDisplayName(r.name, r.host),
      others: [if (r.attached > 0) '${r.attached} 个在看'],
      message: programMessage(ps),
    );
    final front = onFront;
    return SessionCard(
      frameKey: Key('local-term-${r.id}'),
      lamp: MainState.localTermLamp(r),
      title: lines.title,
      titleWrap: true,
      second: CardSecondLine(lines, style: muted),
      spoken: lines.spoken,
      onTap: front == null ? null : () => front(r.id),
      working: workingLineFor(ps, up: !r.dead, strain: strain, now: now ?? DateTime.now()),
      detail: CardDetail(lines: lines),
    );
  }
}
