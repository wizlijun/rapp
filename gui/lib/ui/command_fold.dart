// 「看命令 ▾」: the command a card asks to run, folded under the plain words; it opens to the command in mono and
// the lines that go with it (where, what kind).
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import 'tokens.dart';

class CommandFold extends StatefulWidget {
  const CommandFold({super.key, required this.command, this.label, this.open = false, this.more = const [], this.fontSize});

  final String command;

  /// What the toggle says before its arrow: 看命令 (null), 看原文, 怎么改.
  final String? label;

  /// Starts open (a command rapp could not read).
  final bool open;
  final List<String> more;
  final double? fontSize;

  @override
  State<CommandFold> createState() => _CommandFoldState();
}

class _CommandFoldState extends State<CommandFold> {
  late bool _open = widget.open;

  // A new question on the same row: a command that must be read opens again; one that need not keeps the person's choice.
  @override
  void didUpdateWidget(CommandFold old) {
    super.didUpdateWidget(old);
    if (old.command != widget.command || old.label != widget.label || old.open != widget.open) _open = widget.open;
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final label = widget.label ?? context.uiAWords.commandFoldShow;
    final base = (Theme.of(context).textTheme.bodySmall ?? const TextStyle(fontSize: 12))
        .copyWith(fontSize: widget.fontSize);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      InkWell(
        key: const Key('command-fold-toggle'),
        onTap: () => setState(() => _open = !_open),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Text(_open ? '$label ▴' : '$label ▾', style: base.copyWith(color: t.muted)),
        ),
      ),
      if (_open) ...[
        SelectableText(widget.command, key: const Key('command-fold-command'), style: t.monoOf(base.copyWith(color: t.text))),
        for (final l in widget.more) Text(l, style: base.copyWith(color: t.muted)),
      ],
    ]);
  }
}
