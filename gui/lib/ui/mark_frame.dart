// What the marks of a card's title line are made of: a framed word, or on a narrow card a sign in the word's place.
import 'package:flutter/material.dart';

import 'model_mark.dart' show lineWidth;
import 'tokens.dart';

/// The room on the left and right of a mark's word or sign, inside its frame.
const markPad = 5.0;

/// The same around a sign, which is there only to save room.
const markSignPad = 3.0;

/// [icon] alone, in place of [word]: as tall as a line of [style], so the mark is as tall as with the word; the word is
/// what a pointer over it and a screen reader get.
class MarkSign extends StatelessWidget {
  const MarkSign({super.key, required this.icon, required this.word, required this.style});
  final IconData icon;
  final String word;
  final TextStyle style;

  @override
  Widget build(BuildContext context) {
    final size = MediaQuery.textScalerOf(context).scale(style.fontSize ?? 11);
    return Tooltip(
      message: word,
      excludeFromSemantics: true,
      // A finger on it is the card's own.
      triggerMode: TooltipTriggerMode.manual,
      child: Semantics(
        label: word,
        child: SizedBox(
          height: size * (style.height ?? 1.3),
          child: Center(widthFactor: 1, child: Icon(icon, size: size, color: style.color)),
        ),
      ),
    );
  }
}

/// [word] in a thin frame, both muted; [compact]: [icon] in the same frame.
class FramedMark extends StatelessWidget {
  const FramedMark({super.key, required this.word, required this.icon, this.compact = false});
  final String word;
  final IconData icon;
  final bool compact;

  static TextStyle _style(BuildContext context) => (Theme.of(context).textTheme.labelSmall ?? const TextStyle(fontSize: 11))
      .copyWith(color: RappTokens.of(context).muted, fontWeight: FontWeight.w600, height: 1.3);

  /// How wide the mark is with its [word].
  static double widthOf(BuildContext context, String word) =>
      lineWidth(context, word, _style(context)) + 2 * (markPad + RappTokens.of(context).stroke);

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = _style(context);
    return Container(
      padding: EdgeInsets.symmetric(horizontal: compact ? markSignPad : markPad),
      decoration: BoxDecoration(border: t.frame(t.muted), borderRadius: BorderRadius.circular(4)),
      child: compact ? MarkSign(icon: icon, word: word, style: style) : Text(word, maxLines: 1, style: style),
    );
  }
}
