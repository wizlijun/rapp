// A session card's long-press (card-lines spec, 长按): the card in full. The title unclipped, each part of the second
// line named and whole, the program's own message, the note; then what the card's menu offers, so a touch screen
// loses nothing it had on the long-press before. A right-click still opens the menu straight away.
import 'package:flutter/material.dart';

import 'card_lines.dart';
import 'controls.dart' show RappButton;
import 'tokens.dart';

/// What the detail shows: [lines] (title, kind, its facts, the message), then [facts] the caller adds (a device, a
/// program's own title under a label, the traffic), then the [note].
class CardDetail {
  const CardDetail({required this.lines, this.facts = const [], this.note = ''});
  final CardLines lines;
  final List<CardFact> facts;
  final String note;

  List<CardFact> get allFacts => [...lines.facts, ...facts, if (note.trim().isNotEmpty) CardFact('备注', note.trim())];

  /// The words of every row, for a test or a screen reader.
  String get spoken => [
        lines.title,
        ?lines.kind == null ? null : cardKindWord(lines.kind!),
        for (final f in allFacts) f.label == null ? f.value : '${f.label} ${f.value}',
        ?lines.message,
      ].join('，');
}

/// A button under the detail: the detail closes, then [onPick] runs with the card's context and where it was
/// pressed (a list opens there).
class CardDetailAction {
  const CardDetailAction({required this.label, required this.onPick, this.key, this.enabled = true});
  final String label;
  final Key? key;
  final bool enabled;
  final Future<void> Function(BuildContext context, Offset at) onPick;
}

/// Wider than this, the detail is a dialog; narrower (a phone), a sheet from the bottom.
const cardDetailSheetBelow = 600.0;

/// Shows [detail] with [actions] under it; [at] (global) is where the card was pressed.
Future<void> showCardDetail(
  BuildContext context,
  CardDetail detail, {
  required Offset at,
  List<CardDetailAction> actions = const [],
}) async {
  final wide = MediaQuery.sizeOf(context).width >= cardDetailSheetBelow;
  Widget buttons(BuildContext c) => Wrap(
        spacing: 8,
        runSpacing: 8,
        alignment: WrapAlignment.end,
        children: [
          for (final a in actions)
            RappButton.secondary(
              key: a.key,
              label: a.label,
              onPressed: a.enabled ? () => Navigator.pop(c, a) : null,
            ),
          RappButton.secondary(
            key: const Key('card-detail-close'),
            label: '关闭',
            onPressed: () => Navigator.pop(c),
          ),
        ],
      );
  final CardDetailAction? picked;
  if (wide) {
    picked = await showDialog<CardDetailAction>(
      context: context,
      builder: (c) => AlertDialog(
        key: const Key('card-detail'),
        scrollable: true,
        content: SizedBox(width: 380, child: CardDetailView(detail)),
        actions: [buttons(c)],
      ),
    );
  } else {
    picked = await showModalBottomSheet<CardDetailAction>(
      context: context,
      showDragHandle: true,
      isScrollControlled: true,
      builder: (c) => SafeArea(
        key: const Key('card-detail'),
        child: SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(20, 0, 20, 16),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [CardDetailView(detail), const SizedBox(height: 16), buttons(c)],
          ),
        ),
      ),
    );
  }
  if (picked != null && context.mounted) await picked.onPick(context, at);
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
          CardTone.attention => t.accent,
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
                  Text(cardKindWord(kind), style: muted),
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
                        child: Text(
                          f.value,
                          style: TextStyle(color: toneColor(f.tone)),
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
                    color: t.line.withValues(alpha: 0.25),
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
