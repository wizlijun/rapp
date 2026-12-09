import 'package:flutter/material.dart';

import '../hub_client.dart' show TermNote, TermRow;
import 'tokens.dart';

/// The keys a person answers a card of rapp with: never sent to the terminal (exec-permission spec §4.7).
const rappAllowKeys = ['Rapp-Allow-Once'];
const rappDenyKeys = ['Rapp-Deny'];

/// The lines of a card of rapp, and the notes on any question: who asks, where, what kind, why, and what others said.
/// What a terminal said is marked as its words, never as rapp's judgement.
List<String> rappCardLines(TermRow row) {
  final c = row.card;
  final out = <String>[];
  if (c != null) {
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

List<String> noteLines(List<TermNote> notes) => [for (final n in notes) '${n.by} 的意见：${n.text}'];

/// A card of rapp on the computer: what is asked, and 「允许这一次」 and 「拒绝」.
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
    return Container(
      key: Key('rapp-card-${row.id}'),
      margin: const EdgeInsets.only(top: 4),
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(border: Border.all(color: t.accent), borderRadius: BorderRadius.circular(6)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        Text('rapp 在问：${row.ps?.msg ?? ''}', style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
        const SizedBox(height: 4),
        SelectableText(ask, style: t.monoOf(style.copyWith(color: t.text))),
        for (final l in rappCardLines(row)) Text(l, style: style.copyWith(color: t.muted)),
        const SizedBox(height: 6),
        Row(mainAxisAlignment: MainAxisAlignment.end, children: [
          TextButton(
            key: Key('rapp-deny-${row.id}'),
            onPressed: answer == null ? null : () => answer(rappDenyKeys),
            child: const Text('拒绝'),
          ),
          const SizedBox(width: 8),
          FilledButton(
            key: Key('rapp-allow-${row.id}'),
            onPressed: answer == null ? null : () => answer(rappAllowKeys),
            child: const Text('允许这一次'),
          ),
        ]),
      ]),
    );
  }
}
