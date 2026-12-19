// The two lines every session card says (card-lines spec): the title, what it is about, on the first; on the
// second a CLI / GUI glyph, then `program · status · which terminal · the rest`, in that order. One builder for
// every card, so the overview, the lists, the 本机 column and the phone all read the same.
import 'package:flutter/material.dart';

import '../hub_client.dart' show TermPs;
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import 'lamp.dart';
import 'tokens.dart';
import 'alert_marks.dart';

/// A text terminal ([cli]) or a picture of windows ([gui]: an app, a desktop, a GUI terminal app).
enum CardKind { cli, gui }

/// How a part of the second line is coloured: most are grey; what waits for you takes the accent, a fault red.
enum CardTone { plain, attention, fault }

class CardPart {
  const CardPart(this.text, [this.tone = CardTone.plain]);
  final String text;
  final CardTone tone;

  @override
  bool operator ==(Object other) => other is CardPart && other.text == text && other.tone == tone;

  @override
  int get hashCode => Object.hash(text, tone);

  @override
  String toString() => tone == CardTone.plain ? text : '$text($tone)';
}

/// Words made outside a widget, in the app's language.
UiAL10n get _words => lookupUiAL10n(currentLanguage.locale);

/// What a screen reader says for each glyph.
String cardKindWord(CardKind k, [UiAL10n? words]) => switch (k) {
      CardKind.cli => (words ?? _words).cardLinesKindCli,
      CardKind.gui => (words ?? _words).cardLinesKindGui,
    };

/// A card's two lines. [parts] follow the glyph, joined by ` · `; [message] is the program's own words, for the
/// tooltip and the screen reader only, so the short status and the terminal's name always fit.
class CardLines {
  const CardLines({required this.title, required this.kind, required this.parts, this.message, this.facts = const []});
  final String title;
  final CardKind? kind;
  final List<CardPart> parts;
  final String? message;

  /// The same parts, each in full and named where a name helps (程序, 状态, 终端): the long-press detail's rows.
  /// Unlike [parts], none is dropped for repeating the title.
  final List<CardFact> facts;

  /// The second line as plain text, without the glyph.
  String get second => parts.map((p) => p.text).join(' · ');

  /// What a screen reader says: the title, the kind, the parts, the message.
  String get spoken => [
        title,
        ?kind == null ? null : cardKindWord(kind!),
        for (final p in parts) p.text,
        ?message,
      ].join(_words.cardLinesSpokenJoin);
}

/// Builds the lines. [title] is the first that is not empty of: the user's label, the program's own title, a GUI
/// window's title, the terminal's or the app's name (the caller picks: [firstTitle]). A part that says what the
/// title already says is left out ([program], [where]), and so is one that repeats the part before it.
CardLines cardLines({
  required String title,
  required CardKind? kind,
  String? program,
  CardPart? status,
  List<CardPart> extraStatus = const [],
  String? where,
  List<String> others = const [],
  String? message,
}) {
  bool fresh(String? s) => s != null && s.isNotEmpty && s != title;
  final parts = <CardPart>[
    if (fresh(program)) CardPart(program!),
    ?status,
    ...extraStatus,
    if (fresh(where) && where != program) CardPart(where!),
    for (final o in others)
      if (o.isNotEmpty) CardPart(o),
  ];
  final msg = message == null || message.trim().isEmpty ? null : message.trim();
  bool some(String? s) => s != null && s.trim().isNotEmpty;
  final said = [?status, ...extraStatus];
  final w = _words;
  final facts = <CardFact>[
    if (some(program)) CardFact(w.cardLinesFactProgram, program!.trim()),
    if (said.isNotEmpty) CardFact(w.cardLinesFactStatus, said.map((p) => p.text).join(' · '), said.first.tone),
    if (some(where) && where != program) CardFact(kind == CardKind.cli ? w.cardLinesFactTerminal : null, where!.trim()),
    for (final o in others)
      if (some(o)) CardFact(null, o.trim()),
  ];
  return CardLines(title: title, kind: kind, parts: parts, message: msg, facts: facts);
}

/// A row of the long-press detail: [label] in grey on the left (none: the value alone), [value] in full.
class CardFact {
  const CardFact(this.label, this.value, [this.tone = CardTone.plain]);
  final String? label;
  final String value;
  final CardTone tone;

  @override
  bool operator ==(Object other) =>
      other is CardFact && other.label == label && other.value == value && other.tone == tone;

  @override
  int get hashCode => Object.hash(label, value, tone);

  @override
  String toString() => label == null ? value : '$label: $value';
}

/// The first of [candidates] that is not empty after trimming; [fallback] when none is.
String firstTitle(List<String?> candidates, String fallback) {
  for (final c in candidates) {
    final t = c?.trim();
    if (t != null && t.isNotEmpty) return t;
  }
  return fallback;
}

/// What a program says it is doing, short: the state's word with its progress, never its message (that goes to
/// [CardLines.message]).
CardPart programPart(TermPs ps) {
  final w = _words;
  // The state and kind are the program's own codes; only the words are the app's.
  return switch (ps.state) {
    'blocked' => CardPart(switch (ps.kind) {
        'permission' => w.cardLinesPermission,
        'question' => w.cardLinesQuestion,
        'auth' => w.cardLinesAuth,
        _ => w.cardLinesWaiting,
      }, CardTone.attention),
    'working' => CardPart(switch (ps.progress) { final p? => w.cardLinesWorkingProgress(p), _ => w.cardLinesWorking }),
    'error' => CardPart(w.cardLinesError, CardTone.fault),
    'done' => CardPart(w.cardLinesDone),
    'idle' => CardPart(w.cardLinesIdle),
    _ => CardPart(w.cardLinesWorking),
  };
}

/// The status of a session with no program status: its lamp's word, the waiting one in the accent.
CardPart lampPart(Lamp l) => CardPart(lampWord(l), l == Lamp.waiting ? CardTone.attention : CardTone.plain);

/// The program's message, when it gave one.
String? programMessage(TermPs? ps) {
  final m = ps?.msg;
  return m == null || m.trim().isEmpty ? null : m.trim();
}

/// The second line: the glyph, then the parts, then [tail] (the traffic of a stream) as its last part, so it is
/// the first that the ellipsis takes when the card is narrow. A tooltip holds the program's message.
class CardSecondLine extends StatelessWidget {
  const CardSecondLine(this.lines, {super.key, this.tail = const [], this.style});
  final CardLines lines;

  /// More spans after the parts, with a ` · ` before them (the stream's bars and rate).
  final List<InlineSpan> tail;

  /// The line's style; the muted small text when null.
  final TextStyle? style;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = style ?? Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final size = base?.fontSize ?? 12;
    final kind = lines.kind;
    Color? toneColor(CardTone tone) => switch (tone) {
          CardTone.plain => null,
          CardTone.attention => t.attention,
          CardTone.fault => Theme.of(context).colorScheme.error,
        };
    final spans = <InlineSpan>[];
    for (final (i, p) in lines.parts.indexed) {
      if (i > 0) spans.add(const TextSpan(text: ' · '));
      final c = toneColor(p.tone);
      spans.add(c == null
          ? TextSpan(text: p.text)
          // Bull: 需要你 on a yellow block with a bell, an error framed with ✕; elsewhere only the colour.
          : alertSpan(context, p.text,
              kind: p.tone == CardTone.fault ? AlertKind.fault : null, colour: c, style: base?.copyWith(fontSize: size)));
    }
    if (tail.isNotEmpty) {
      if (lines.parts.isNotEmpty) spans.add(const TextSpan(text: ' · '));
      spans.addAll(tail);
    }
    Widget line = Text.rich(
      TextSpan(style: base, children: spans),
      maxLines: 1,
      overflow: TextOverflow.ellipsis,
    );
    if (kind != null) {
      line = Row(children: [
        Padding(padding: const EdgeInsets.only(right: 4), child: CardKindIcon(kind, size: size + 2, color: base?.color)),
        Flexible(child: line),
      ]);
    }
    final msg = lines.message;
    // Hover only: on a touch screen a long-press belongs to the card, whose detail holds the message in full.
    if (msg != null) line = Tooltip(message: msg, triggerMode: TooltipTriggerMode.manual, child: line);
    return line;
  }
}

/// The CLI / GUI glyph: a terminal prompt, or a window. Monochrome, in the colour of the text beside it.
class CardKindIcon extends StatelessWidget {
  const CardKindIcon(this.kind, {super.key, this.size = 14, this.color});
  final CardKind kind;
  final double size;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final c = color ?? t.muted;
    final key = Key('card-kind-${kind.name}');
    if (kind == CardKind.gui) return Icon(Icons.web_asset, key: key, size: size, color: c);
    // CLI is the bare prompt `>_` in the mono face: lighter than a framed terminal icon, same box as the GUI one
    // so both kinds of row start their text at the same x. The spoken line names the kind, so this stays silent.
    return ExcludeSemantics(
      child: SizedBox(
        key: key,
        width: size,
        height: size,
        child: Center(
          child: Text(
            '>_',
            maxLines: 1,
            softWrap: false,
            overflow: TextOverflow.visible,
            textScaler: TextScaler.noScaling,
            style: TextStyle(
              fontFamily: t.mono,
              fontFamilyFallback: t.monoFallback,
              fontSize: size * 0.72,
              fontWeight: FontWeight.w700,
              height: 1,
              letterSpacing: -0.5,
              color: c,
            ),
          ),
        ),
      ),
    );
  }
}
