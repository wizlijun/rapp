// 「看命令 ▾」: the command a card asks to run, folded under the plain words; it opens to the command in mono and
// the lines that go with it (where, what kind).
import 'package:flutter/material.dart';

import 'tokens.dart';

class CommandFold extends StatefulWidget {
  const CommandFold({super.key, required this.command, this.open = false, this.more = const [], this.fontSize});

  final String command;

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
    if (old.command != widget.command || old.open != widget.open) _open = widget.open;
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final base = (Theme.of(context).textTheme.bodySmall ?? const TextStyle(fontSize: 12))
        .copyWith(fontSize: widget.fontSize);
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      InkWell(
        key: const Key('command-fold-toggle'),
        onTap: () => setState(() => _open = !_open),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Text(_open ? '看命令 ▴' : '看命令 ▾', style: base.copyWith(color: t.muted)),
        ),
      ),
      if (_open) ...[
        SelectableText(widget.command, key: const Key('command-fold-command'), style: t.monoOf(base.copyWith(color: t.text))),
        for (final l in widget.more) Text(l, style: base.copyWith(color: t.muted)),
      ],
    ]);
  }
}
