// Warnings, errors and 需要你 told apart by shape as well as colour, where the theme asks for it (Bull,
// SF-261213-11: red is the theme's own colour there, so none of these may be red). Every other theme gets
// exactly what it had: the words in the warning or error colour, nothing added.
import 'package:flutter/material.dart';

import 'tokens.dart';

enum AlertKind { warn, fault }

/// The icons, so a test can look for them.
const alertWarnIcon = Icons.warning_amber_rounded;
const alertFaultIcon = Icons.close;
const alertNeedsIcon = Icons.notifications;

/// The frame round an error in Bull.
const alertFaultFrame = 2.0;

/// The colour of [kind]'s words: the warning colour, or the colour scheme's error.
Color alertColor(BuildContext context, AlertKind kind) =>
    kind == AlertKind.warn ? RappTokens.of(context).warn : Theme.of(context).colorScheme.error;

/// [text] as a warning or an error. Without [RappTokens.alertShapes]: a [Text] in [plain] (default [alertColor])
/// and nothing else. With it: ⚠ before a warning; an error in bold with ✕ before it and a 2 px frame in the warning
/// colour round it. [key] stays on the [Text] either way.
///
/// [plain] is for words that read as a warning but were drawn in the error colour before shapes came (SF-261213-15):
/// the other themes keep that colour, Bull draws them as the warning they are.
Widget alertText(
  BuildContext context,
  String text, {
  AlertKind kind = AlertKind.warn,
  Key? key,
  TextStyle? style,
  int? maxLines,
  TextOverflow? overflow,
  TextAlign? textAlign,
  Color? plain,
}) {
  final t = RappTokens.of(context);
  final colour = alertColor(context, kind);
  if (!t.alertShapes) {
    final s = (style ?? const TextStyle()).copyWith(color: plain ?? colour);
    return Text(text, key: key, style: s, maxLines: maxLines, overflow: overflow, textAlign: textAlign);
  }
  final s = (style ?? const TextStyle()).copyWith(color: colour);
  final fault = kind == AlertKind.fault;
  final words = fault ? s.copyWith(fontWeight: FontWeight.w700) : s;
  // The icon's size from the words' size where the line is placed, not where it was made: a page that makes it
  // outside its Scaffold (trust_page) would read MaterialApp's 48 there (SF-261213-15).
  return Builder(builder: (here) => _shaped(here, t, text, fault, words, colour, key, maxLines, overflow, textAlign));
}

Widget _shaped(BuildContext context, RappTokens t, String text, bool fault, TextStyle words, Color colour, Key? key,
    int? maxLines, TextOverflow? overflow, TextAlign? textAlign) {
  final size = (DefaultTextStyle.of(context).style.merge(words).fontSize ?? 14) + 1;
  final line = Text.rich(
    TextSpan(children: [
      WidgetSpan(
        alignment: PlaceholderAlignment.middle,
        child: Padding(
          padding: const EdgeInsets.only(right: 4),
          child: Icon(fault ? alertFaultIcon : alertWarnIcon, size: size, color: colour),
        ),
      ),
      TextSpan(text: text),
    ]),
    key: key,
    style: words,
    maxLines: maxLines,
    overflow: overflow,
    textAlign: textAlign,
  );
  if (!fault) return line;
  return DecoratedBox(
    key: const Key('alert-fault-frame'),
    decoration: BoxDecoration(
      borderRadius: BorderRadius.circular(t.r),
      border: Border.all(color: t.warn, width: alertFaultFrame),
    ),
    child: Padding(padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2), child: line),
  );
}

/// 需要你 in Bull: [text] in bold [RappTokens.attentionInk] on a solid [RappTokens.attention] block, a bell before it.
/// [style] gives the size; its colour is not used.
Widget needsBlock(BuildContext context, String text, {Key? key, TextStyle? style, int? maxLines = 1}) {
  final t = RappTokens.of(context);
  final s = (style ?? const TextStyle()).copyWith(color: t.attentionInk, fontWeight: FontWeight.w700, shadows: const []);
  // The bell's size from where the block is placed (see alertText).
  return Builder(builder: (here) {
    final size = (DefaultTextStyle.of(here).style.merge(s).fontSize ?? 14) + 1;
    return DecoratedBox(
      key: const Key('alert-needs-block'),
      decoration: BoxDecoration(color: t.attention, borderRadius: BorderRadius.circular(t.r)),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
        // The words stay a plain Text (found by its words); the bell sits beside them.
        child: Row(mainAxisSize: MainAxisSize.min, children: [
          Padding(
            padding: const EdgeInsets.only(right: 4),
            child: Icon(alertNeedsIcon, size: size, color: t.attentionInk),
          ),
          Flexible(
            child: Text(text, key: key, style: s, maxLines: maxLines, overflow: maxLines == null ? null : TextOverflow.ellipsis),
          ),
        ]),
      ),
    );
  });
}

/// A part of a line of words as a warning, an error or 需要你, for a [Text.rich]: with [RappTokens.alertShapes] a
/// [WidgetSpan] holding [alertText] or [needsBlock]; without, the words in [colour].
InlineSpan alertSpan(BuildContext context, String text, {AlertKind? kind, required Color colour, TextStyle? style}) {
  final t = RappTokens.of(context);
  if (!t.alertShapes) return TextSpan(text: text, style: TextStyle(color: colour));
  final child = kind == null
      ? needsBlock(context, text, style: style)
      : alertText(context, text, kind: kind, style: style, maxLines: 1);
  return WidgetSpan(alignment: PlaceholderAlignment.middle, child: child);
}