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

/// [title] with the marks it has at the right end, side by side: [risk], [keep], [adopted], [model]. The title takes the
/// rest of the line and is cut first; the marks are never cut. No marks: [title] alone.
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
    final words = [
      if (risk case final r?) RiskMark(kind: r),
      if (keep) inked(const KeepMark()),
      if (adopted) inked(const AdoptMark()),
    ];
    final m = model;
    if (words.isEmpty && m == null) return title;
    final marks = Row(mainAxisSize: MainAxisSize.min, children: [
      for (final (i, w) in words.indexed) ...[if (i > 0) const SizedBox(width: titleMarkGap), w],
      if (m != null) ...[if (words.isNotEmpty) const SizedBox(width: modelMarkTitleGap), Semantics(label: m.spoken, child: ModelMark(m, onBlock: onBlock))],
    ]);
    return LayoutBuilder(builder: (context, box) {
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
}
