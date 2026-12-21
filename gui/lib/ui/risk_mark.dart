// 外部风险 (external-risk spec §3.3): a terminal marked so carries one warning mark, the same on every card and at the top
// of its session, on every device; a Host handling words that came so marked carries the same mark, 「在处理外部的话」.
// The card's menu marks it and takes the mark off (off asks first).
import 'package:flutter/material.dart';

import '../hub_client.dart' show TermRow;
import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import 'card_menu.dart' show CardMenuAction;
import 'card_quit.dart' show confirmQuit;
import 'main_state.dart';
import 'mark_frame.dart';
import 'model_mark.dart' show lineWidth;
import 'tokens.dart';

/// What the mark says of a card.
enum RiskKind {
  /// The terminal is marked 外部风险.
  card,

  /// A Host handles words that came marked 外部风险 (its `external_round`).
  round,
}

/// The warning colours, one pair for every theme: a solid orange-red block (between the theme's 注意 and 危险) with the
/// page's ground for the words. Paper: its red (no blends on e-ink); Bull, where red is the theme's own colour: its
/// warning yellow, the ⚠ telling it apart from 需要你's bell.
({Color fill, Color ink}) riskColors(RappTokens t) => (
      fill: t.eink
          ? t.danger
          : t.alertShapes
              ? t.warn
              : Color.lerp(t.warn, t.danger, .5)!,
      ink: t.bg,
    );

/// The width of a marked card's frame: wider than any other card's, so it shows from across the room.
const riskFrameWidth = 2.0;

/// The mark: ⚠ and the words, in [riskColors]. [large]: the size of body text (the top of a session). [compact]: ⚠ alone.
class RiskMark extends StatelessWidget {
  const RiskMark({super.key, this.kind = RiskKind.card, this.large = false, this.compact = false});
  final RiskKind kind;
  final bool large, compact;

  /// What the mark says, and what a screen reader says of it.
  static String get word => uiMNow.riskWord;
  static String get roundWord => uiMNow.riskRoundWord;

  /// The keys, so a test can find them.
  static const cardKey = Key('risk-mark');
  static const roundKey = Key('risk-round-mark');

  String get text => textOf(uiMNow);

  /// [text] in [w]'s language.
  String textOf(UiML10n w) => kind == RiskKind.card ? w.riskWord : w.riskRoundWord;

  static const icon = Icons.warning_amber_rounded;

  TextStyle _style(BuildContext context) {
    final theme = Theme.of(context).textTheme;
    final base = (large ? theme.bodyMedium : theme.labelSmall) ?? TextStyle(fontSize: large ? 14 : 11);
    return base.copyWith(color: riskColors(RappTokens.of(context)).ink, fontWeight: FontWeight.w700, height: 1.3, shadows: const []);
  }

  /// How wide a card's mark is with its words.
  double widthOf(BuildContext context) {
    final style = _style(context);
    return 2 * markPad + (style.fontSize ?? 12) + 1 + 2 + lineWidth(context, textOf(context.uiMWords), style);
  }

  @override
  Widget build(BuildContext context) {
    final c = riskColors(RappTokens.of(context));
    final style = _style(context);
    final size = (style.fontSize ?? 12) + 1;
    return Container(
      key: kind == RiskKind.card ? cardKey : roundKey,
      padding: EdgeInsets.symmetric(horizontal: compact ? markSignPad : (large ? 8 : markPad), vertical: large ? 2 : 0),
      decoration: BoxDecoration(color: c.fill, borderRadius: BorderRadius.circular(4)),
      child: compact
          ? MarkSign(icon: icon, word: textOf(context.uiMWords), style: style)
          : Row(mainAxisSize: MainAxisSize.min, children: [
              Icon(icon, size: size, color: c.ink),
              SizedBox(width: large ? 4 : 2),
              Flexible(child: Text(textOf(context.uiMWords), maxLines: 1, overflow: TextOverflow.ellipsis, style: style)),
            ]),
    );
  }
}

/// Across the top of a session marked 外部风险 (or a Host's in its round): the mark and what it means, in one line.
class RiskBar extends StatelessWidget {
  const RiskBar({super.key, this.kind = RiskKind.card});
  final RiskKind kind;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final c = riskColors(t);
    final style = (Theme.of(context).textTheme.bodySmall ?? const TextStyle(fontSize: 12))
        .copyWith(color: c.ink, fontWeight: FontWeight.w600, shadows: const []);
    final mark = RiskMark(kind: kind, large: true);
    // What it says after the mark.
    final w = context.uiMWords;
    final line = kind == RiskKind.card ? w.riskCardLine : w.riskRoundLine;
    return Semantics(
      container: true,
      label: w.riskBarLabel(mark.textOf(w), line),
      excludeSemantics: true,
      child: Container(
        key: const Key('risk-bar'),
        width: double.infinity,
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
        decoration: BoxDecoration(color: c.fill),
        child: Row(children: [
          // On the bar's own fill the mark needs no block of its own: a frame in the words' colour sets it off.
          DecoratedBox(
            decoration: BoxDecoration(border: Border.all(color: c.ink, width: 1.5), borderRadius: BorderRadius.circular(4)),
            child: mark,
          ),
          const SizedBox(width: 8),
          Expanded(child: Text(line, maxLines: 1, overflow: TextOverflow.ellipsis, style: style)),
        ]),
      ),
    );
  }
}

/// What the session on show is marked (null: nothing): [RiskKind.card] for a terminal marked 外部风险, else
/// [RiskKind.round] for a Host handling words so marked.
RiskKind? riskOfCurrent(MainState state) {
  final cur = state.current;
  return cur == null ? null : riskOfTerm(state, cur.id, cur.app);
}

/// What text terminal [term] on [device] is marked, as [riskOfCurrent]; null: nothing, or not a listed terminal.
RiskKind? riskOfTerm(MainState state, String device, String term) {
  if (state.termRiskOf(device, term)) return RiskKind.card;
  if (state.termExternalRoundOf(device, term)) return RiskKind.round;
  return null;
}

/// The menu row's key, on every card.
const riskMenuKey = Key('menu-risk');

/// The question before the mark comes off.
String get riskOffQuestion => uiMNow.riskOffQuestion;

/// 「标为外部风险」 / 「取消外部风险」 of text terminal [row] on [device], by whether it is marked now; null without a
/// row (not listed) or for one that has ended. [offOnly]: only 「取消外部风险」, and only while it is marked (the Host's
/// card: a Host is not marked from its card, but a mark put on it another way can come off). Marking takes effect at
/// once; taking it off asks first. Grey while the device cannot be reached.
CardMenuAction? riskAction(MainState state, String device, TermRow? row, {bool offOnly = false}) {
  if (row == null || row.dead) return null;
  final marked = row.risk;
  if (offOnly && !marked) return null;
  final term = row.id;
  return CardMenuAction(
    key: riskMenuKey,
    label: marked ? uiMNow.riskOff : uiMNow.riskOn,
    enabled: state.hubUsable && !state.deviceOffline(device),
    onPick: (c, _) async {
      if (marked && (!c.mounted || !await confirmQuit(c, c.uiMWords.riskOffQuestion, ok: c.uiMWords.riskOff, cancel: c.uiMWords.riskKeep))) {
        return;
      }
      await state.setTermRisk(device, term, on: !marked);
    },
  );
}
