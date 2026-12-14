import 'package:flutter/material.dart';

import '../hub_client.dart' show TermCard, TermNote, TermRow;
import 'command_fold.dart';
import '../human_press.dart';
import 'tokens.dart';

/// The keys a person answers a card of rapp with: never sent to the terminal (exec-permission spec §4.7).
const rappAllowKeys = ['Rapp-Allow-Once'];
const rappDenyKeys = ['Rapp-Deny'];

/// The lines of a card of rapp, and the notes on any question: who asks, where, what kind, why, and what others said.
/// What a terminal said is marked as its words, never as rapp's judgement.
List<String> rappCardLines(TermRow row) {
  final c = row.card;
  final out = <String>[];
  if (c != null && c.plain) {
    // Where and what kind go into the fold; the danger is in the headline.
    out.add(hostSays(c));
  } else if (c != null) {
    if (c.cwd != null) out.add('目录：${c.cwd}');
    if (c.neverLabel != null) {
      out.add('永远要问：${c.neverLabel}');
    } else if (c.kinds.isNotEmpty) {
      out.add('种类：${c.kinds.map((k) => k.startsWith('lit:') ? '认不出的命令' : k).join('、')}');
    }
    if (c.note != null) out.add('${c.by} 说：${c.note}');
  }
  out.addAll(noteLines(row.notes));
  return out;
}

/// The lines folded with the command of a plain card: where, and what kind.
List<String> rappFoldMore(TermCard c) => [
      if (c.cwd != null) '目录：${c.cwd}',
      if (c.kinds.isNotEmpty) '种类：${c.kinds.map((k) => k.startsWith('lit:') ? '认不出的命令' : k).join('、')}',
    ];

/// An unrecognised command opens its fold: the person has to read it.
bool rappFoldOpen(TermCard c) => c.unknown || c.kinds.any((k) => k.startsWith('lit:'));

/// Why, as the asker said it: `Host 说：「…」`; a note longer than 120 characters is cut.
String hostSays(TermCard c) {
  final by = c.host ? 'Host' : c.by;
  final n = c.note?.replaceAll(RegExp(r'\s+'), ' ').trim();
  if (n == null || n.isEmpty) return '$by 没说为什么';
  final r = n.runes.toList();
  return '$by 说：「${r.length > 120 ? '${String.fromCharCodes(r.take(120))}…' : n}」';
}

List<String> noteLines(List<TermNote> notes) => [for (final n in notes) '${n.by} 的意见：${n.text}'];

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
    final ask = row.ps?.ask?.text ?? '';
    final answer = onAnswer;
    final plain = row.card?.plain == true;
    return Container(
      key: Key('rapp-card-${row.id}'),
      margin: const EdgeInsets.only(top: 4),
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(border: t.frame(t.attention), borderRadius: BorderRadius.circular(6)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        if (plain)
          Text(row.ps?.msg ?? '', style: style.copyWith(color: t.text, fontWeight: FontWeight.w600))
        else ...[
          Text('rapp 在问：${row.ps?.msg ?? ''}', style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
          const SizedBox(height: 4),
          SelectableText(ask, style: t.monoOf(style.copyWith(color: t.text))),
        ],
        for (final l in rappCardLines(row)) Text(l, style: style.copyWith(color: t.muted)),
        if (plain && ask.isNotEmpty)
          CommandFold(
              key: ValueKey(('rapp-fold', row.id, row.ps?.seq)),
              command: ask,
              open: rappFoldOpen(row.card!),
              more: rappFoldMore(row.card!),
              fontSize: style.fontSize),
        const SizedBox(height: 6),
        Row(mainAxisAlignment: MainAxisAlignment.end, children: [
          TextButton(
            key: Key('rapp-deny-${row.id}'),
            onPressed: answer == null ? null : () => answer(rappDenyKeys),
            child: const Text('拒绝'),
          ),
          const SizedBox(width: 8),
          HumanPressTarget(child: FilledButton(
            key: Key('rapp-allow-${row.id}'),
            // Only a person's press allows (SF-261213-08).
            onPressed: answer == null ? null : HumanPress.only(context, () => answer(rappAllowKeys)),
            child: Text(row.card?.allow ?? '允许这一次'),
          )),
        ]),
      ]),
    );
  }
}
