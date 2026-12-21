// The marks of a card's title line, one row at its right end (from the right: model, 接管, 常驻, 外部风险), the same on the
// Mac's cards and the phone's.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../model_tier.dart' show ModelMarkInfo;
import 'keep_mark.dart';
import 'model_mark.dart';
import 'risk_mark.dart' show RiskKind, RiskMark;

/// The room between two marks; the model's keeps [modelMarkTitleGap] on its left, as the first mark does to the title.
const titleMarkGap = 6.0;

/// The room between two marks, the model's too, where they are signs.
const compactMarkGap = 4.0;

/// How many full-width characters (a 汉字; about two Latin letters each) a title keeps before the marks go compact:
/// counted, so a language with longer words gets there on a wider card.
const titleMinChars = 4;

/// [title] with the marks it has at the right end, side by side: [risk], [keep], [adopted], [model]. The title takes the
/// rest of the line and is cut first; the marks are never cut. Where that leaves the title less than [titleMinChars],
/// 外部风险, 常驻 and 接管 are signs without their words. No marks: [title] alone.
///
/// [line]: the title's style where it may wrap: the marks' middle is on its first line's; null: on the title's middle.
/// [onBlock]: on Paper's solid black block, where [ink] draws the framed words white (the warning keeps its colours, the
/// model's mark has its own white look). A screen reader hears them in the same order, where the card does not say its own label.
class TitleWithMarks extends StatelessWidget {
  const TitleWithMarks({
    super.key,
    required this.title,
    this.risk,
    this.keep = false,
    this.adopted = false,
    this.model,
    this.line,
    this.onBlock = false,
    this.ink,
  });
  final Widget title;
  final RiskKind? risk;
  final bool keep, adopted;
  final ModelMarkInfo? model;
  final TextStyle? line;
  final bool onBlock;
  final Widget Function(Widget mark)? ink;

  @override
  Widget build(BuildContext context) {
    Widget inked(Widget w) => ink?.call(w) ?? w;
    final m = model;
    final hasWords = risk != null || keep || adopted;
    if (!hasWords && m == null) return title;
    Widget marksRow({required bool compact}) {
      final words = [
        if (risk case final r?) RiskMark(kind: r, compact: compact),
        if (keep) inked(KeepMark(compact: compact)),
        if (adopted) inked(AdoptMark(compact: compact)),
      ];
      return Row(mainAxisSize: MainAxisSize.min, children: [
        for (final (i, w) in words.indexed) ...[if (i > 0) SizedBox(width: compact ? compactMarkGap : titleMarkGap), w],
        if (m != null) ...[if (words.isNotEmpty) SizedBox(width: compact ? compactMarkGap : modelMarkTitleGap), Semantics(label: m.spoken, child: ModelMark(m, onBlock: onBlock))],
      ]);
    }

    return LayoutBuilder(builder: (context, box) {
      final compact = hasWords && box.hasBoundedWidth && box.maxWidth - modelMarkTitleGap - _fullWidth(context) < _titleMin(context);
      final marks = marksRow(compact: compact);
      // Marks wider than the whole line shrink together: none is cut, and the last one keeps its place at the right end.
      Widget row = marks;
      if (box.hasBoundedWidth) {
        row = ConstrainedBox(
          constraints: BoxConstraints(maxWidth: math.max(0, box.maxWidth - modelMarkTitleGap)),
          child: FittedBox(fit: BoxFit.scaleDown, alignment: Alignment.centerRight, child: marks),
        );
      }
      final first = firstLineHeight(context, line);
      return Row(
        crossAxisAlignment: line == null ? CrossAxisAlignment.center : CrossAxisAlignment.start,
        children: [
          Expanded(
            // A title that wraps, with no room for a few characters a line, is cut on one line: not a letter a line down
            // a very tall card.
            child: line == null
                ? title
                : LayoutBuilder(
                    builder: (context, room) => room.maxWidth >= first * 2
                        ? title
                        : DefaultTextStyle.merge(maxLines: 1, overflow: TextOverflow.ellipsis, child: title)),
          ),
          const SizedBox(width: modelMarkTitleGap),
          if (line == null) row else ConstrainedBox(constraints: BoxConstraints(minHeight: first), child: Center(widthFactor: 1, heightFactor: 1, child: row)),
        ],
      );
    });
  }

  /// How wide the marks are with their words.
  double _fullWidth(BuildContext context) {
    final words = [
      if (risk case final r?) RiskMark(kind: r).widthOf(context),
      if (keep) KeepMark.widthOf(context),
      if (adopted) AdoptMark.widthOf(context),
    ];
    var w = titleMarkGap * (words.length - 1);
    for (final x in words) {
      w += x;
    }
    if (model case final m?) w += modelMarkTitleGap + modelMarkWidth(context, m);
    return w;
  }

  /// The room a title keeps: [titleMinChars] full-width characters in its size.
  double _titleMin(BuildContext context) =>
      titleMinChars * MediaQuery.textScalerOf(context).scale(DefaultTextStyle.of(context).style.merge(line).fontSize ?? 14);
}
