import 'package:flutter/material.dart';

import '../hub_client.dart' show TermCard, TermNote, TermRow;
import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import 'command_fold.dart';
import 'tokens.dart';

/// The keys a person answers a card of rapp with: never sent to the terminal (exec-permission spec §4.7).
const rappAllowKeys = ['Rapp-Allow-Once'];
const rappDenyKeys = ['Rapp-Deny'];

/// The lines of a card of rapp, and the notes on any question: who asks, where, what kind, why, and what others said.
/// What a terminal said is marked as its words, never as rapp's judgement.
List<String> rappCardLines(TermRow row, {UiML10n? words}) {
  final w = words ?? uiMNow;
  final c = row.card;
  final out = <String>[];
  if (c != null && c.plain) {
    // Where and what kind go into the fold; the danger is in the headline.
    out.add(hostSays(c, words: w));
  } else if (c != null) {
    if (c.cwd case final cwd?) out.add(w.cardFolder(cwd));
    if (c.neverLabelWord case final never?) {
      out.add(w.cardAlwaysAsk(never));
    } else if (c.kinds.isNotEmpty) {
      out.add(_kindsLine(c, w));
    }
    if (c.noteWord case final note?) out.add(w.cardSays(c.byWord, note));
  }
  out.addAll(noteLines(row.notes, words: w));
  return out;
}

/// 「种类：…」: what kinds the command is, an unrecognised one said so.
String _kindsLine(TermCard c, UiML10n w) =>
    w.cardKinds(c.kinds.map((k) => k.startsWith('lit:') ? w.cardUnknownCommand : k).join(w.cardKindSeparator));

/// The lines folded with the command of a plain card: where, and what kind.
List<String> rappFoldMore(TermCard c, {UiML10n? words}) {
  final w = words ?? uiMNow;
  return [
    if (c.cwd case final cwd?) w.cardFolder(cwd),
    if (c.kinds.isNotEmpty) _kindsLine(c, w),
  ];
}

/// An unrecognised command opens its fold: the person has to read it.
bool rappFoldOpen(TermCard c) => c.unknown || c.kinds.any((k) => k.startsWith('lit:'));

/// Why, as the asker said it: `Host 说：「…」`; a note longer than 120 characters is cut.
String hostSays(TermCard c, {UiML10n? words}) {
  final w = words ?? uiMNow;
  final by = c.host ? 'Host' : c.byWord;
  final n = c.noteWord?.replaceAll(RegExp(r'\s+'), ' ').trim();
  if (n == null || n.isEmpty) return w.cardNoReason(by);
  final r = n.runes.toList();
  return w.cardSaysQuoted(by, r.length > 120 ? '${String.fromCharCodes(r.take(120))}…' : n);
}

List<String> noteLines(List<TermNote> notes, {UiML10n? words}) {
  final w = words ?? uiMNow;
  return [for (final n in notes) w.cardOpinion(n.by, n.text)];
}

/// A card of rapp on the computer: what is asked, and 「允许这一次」 (or the card's own word) and 「拒绝」.
class RappCardPanel extends StatelessWidget {
  const RappCardPanel({super.key, required this.row, required this.onAnswer});
  final TermRow row;

  /// Sends these keys as the answer to the card's question.
  final void Function(List<String> keys)? onAnswer;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodySmall ?? const TextStyle(fontSize: 12);
    final ask = row.card?.askText(row.ps?.ask?.text) ?? row.ps?.ask?.text ?? '';
    final msg = row.card?.headline(row.ps?.msg) ?? row.ps?.msg ?? '';
    final answer = onAnswer;
    final plain = row.card?.plain == true;
    final w = context.uiMWords;
    return Container(
      key: Key('rapp-card-${row.id}'),
      margin: const EdgeInsets.only(top: 4),
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(border: t.frame(t.attention), borderRadius: BorderRadius.circular(6)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        if (plain)
          Text(msg, style: style.copyWith(color: t.text, fontWeight: FontWeight.w600))
        else ...[
          Text(w.cardRappAsks(msg), style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
          const SizedBox(height: 4),
          SelectableText(ask, style: t.monoOf(style.copyWith(color: t.text))),
        ],
        for (final l in rappCardLines(row, words: w)) Text(l, style: style.copyWith(color: t.muted)),
        if (plain && ask.isNotEmpty)
          CommandFold(
              key: ValueKey(('rapp-fold', row.id, row.ps?.seq)),
              command: ask,
              open: rappFoldOpen(row.card!),
              more: rappFoldMore(row.card!, words: w),
              fontSize: style.fontSize),
        const SizedBox(height: 6),
        Row(mainAxisAlignment: MainAxisAlignment.end, children: [
          TextButton(
            key: Key('rapp-deny-${row.id}'),
            onPressed: answer == null ? null : () => answer(rappDenyKeys),
            child: Text(context.commonWords.deny),
          ),
          const SizedBox(width: 8),
          FilledButton(
            key: Key('rapp-allow-${row.id}'),
            onPressed: answer == null ? null : () => answer(rappAllowKeys),
            child: Text(row.card?.allowWord ?? context.commonWords.allowOnce),
          ),
        ]),
      ]),
    );
  }
}
