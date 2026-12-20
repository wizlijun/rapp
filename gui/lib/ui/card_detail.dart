// The card in full (card-lines spec, 长按), which the card's menu opens with 「详情…」. The title unclipped, each part of
// the second line named and whole, the program's own message, the note. One button, 「关闭」.
import 'package:flutter/material.dart';

import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import 'card_lines.dart';
import 'controls.dart' show RappButton;
import 'tokens.dart';
import 'alert_marks.dart';
import 'popup_motion.dart';

/// What the detail shows: [lines] (title, kind, its facts, the message), then [facts] the caller adds (a device, a
/// program's own title under a label, the traffic), then the [note].
class CardDetail {
  const CardDetail({required this.lines, this.facts = const [], this.note = ''});
  final CardLines lines;
  final List<CardFact> facts;
  final String note;

  List<CardFact> get allFacts => [...lines.facts, ...facts, if (note.trim().isNotEmpty) CardFact(_words.cardDetailNote, note.trim())];

  /// The words of every row, for a test or a screen reader.
  String get spoken => [
        lines.title,
        ?lines.kind == null ? null : cardKindWord(lines.kind!),
        for (final f in allFacts) f.label == null ? f.value : '${f.label} ${f.value}',
        ?lines.message,
      ].join(_words.cardDetailSpokenJoin);
}

/// Words made outside a widget, in the app's language.
UiAL10n get _words => lookupUiAL10n(currentLanguage.locale);

/// Wider than this, the detail is a dialog; narrower (a phone), a sheet from the bottom.
const cardDetailSheetBelow = 600.0;

/// Shows [detail], with one button, 「关闭」; [at] (global) is where the card was pressed.
Future<void> showCardDetail(BuildContext context, CardDetail detail, {required Offset at}) async {
  final wide = MediaQuery.sizeOf(context).width >= cardDetailSheetBelow;
  Widget close(BuildContext c) => Align(
        alignment: Alignment.centerRight,
        child: RappButton.secondary(
          key: const Key('card-detail-close'),
          label: context.commonWords.close,
          onPressed: () => Navigator.pop(c),
        ),
      );
  if (wide) {
    await showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        key: const Key('card-detail'),
        scrollable: true,
        content: SizedBox(width: 380, child: CardDetailView(detail)),
        actions: [close(c)],
      ),
    );
  } else {
    await showModalBottomSheet<void>(
      context: context,
      sheetAnimationStyle: popupMotion(context),
      showDragHandle: true,
      isScrollControlled: true,
      builder: (c) => SafeArea(
        key: const Key('card-detail'),
        child: SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(20, 0, 20, 16),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [CardDetailView(detail), const SizedBox(height: 16), close(c)],
          ),
        ),
      ),
    );
  }
}

/// The detail's body: the kind with its glyph, the title (wraps, selectable), the named rows, the message.
class CardDetailView extends StatelessWidget {
  const CardDetailView(this.detail, {super.key});
  final CardDetail detail;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final theme = Theme.of(context).textTheme;
    final muted = theme.bodySmall?.copyWith(color: t.muted);
    final lines = detail.lines;
    final kind = lines.kind;
    Color? toneColor(CardTone tone) => switch (tone) {
          CardTone.plain => null,
          CardTone.attention => t.attention,
          CardTone.fault => Theme.of(context).colorScheme.error,
        };
    final facts = detail.allFacts;
    final message = lines.message;
    return Semantics(
      container: true,
      label: detail.spoken,
      child: ExcludeSemantics(
        child: SelectionArea(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (kind != null)
                Row(children: [
                  CardKindIcon(kind, size: 16, color: t.muted),
                  const SizedBox(width: 6),
                  Text(cardKindWord(kind, context.uiAWords), style: muted),
                ]),
              const SizedBox(height: 6),
              Text(
                lines.title,
                key: const Key('card-detail-title'),
                style: theme.titleMedium?.copyWith(fontWeight: FontWeight.w600),
              ),
              if (facts.isNotEmpty) const SizedBox(height: 12),
              for (final f in facts)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 3),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      SizedBox(width: 64, child: Text(f.label ?? '', style: muted)),
                      Expanded(
                        child: f.tone == CardTone.plain || !t.alertShapes
                            ? Text(
                                f.value,
                                style: TextStyle(color: toneColor(f.tone)),
                              )
                            // Bull: 需要你 on a yellow block with a bell, an error framed with ✕.
                            : Align(
                                alignment: Alignment.centerLeft,
                                child: f.tone == CardTone.attention
                                    ? needsBlock(context, f.value, maxLines: null)
                                    : alertText(context, f.value, kind: AlertKind.fault),
                              ),
                      ),
                    ],
                  ),
                ),
              if (message != null) ...[
                const SizedBox(height: 12),
                Container(
                  key: const Key('card-detail-message'),
                  width: double.infinity,
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    // Paper: a frame, not a see-through ground.
                    color: t.eink ? null : t.line.withValues(alpha: 0.25),
                    border: t.eink ? t.frame() : null,
                    borderRadius: BorderRadius.circular(t.r),
                  ),
                  child: Text(message),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
