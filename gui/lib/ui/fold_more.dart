// The one quiet fold row a list uses: 「还有 N 个」 under a column's first few, 「其他 N」 for what a scope leaves out
// (overview columns, the side panel's 其他). Stateless: whoever holds the list keeps whether it is open.
import 'package:flutter/material.dart';

import 'tokens.dart';

class FoldMore extends StatelessWidget {
  const FoldMore({
    super.key,
    required this.foldKey,
    required this.label,
    required this.open,
    required this.onToggle,
    this.children = const [],
    this.closeLabel,
    this.waiting = false,
    this.dim = false,
    this.indent = 0,
  });

  /// The row's key.
  final String foldKey;

  /// What the row says (while folded; open too, without [closeLabel]).
  final String label;
  final bool open;
  final VoidCallback onToggle;

  /// What unfolds: under the row, or with [closeLabel] above it.
  final List<Widget> children;

  /// Open, the row goes under what it unfolded and says this (「收起」).
  final String? closeLabel;

  /// A dot in front: something folded in it waits for you.
  final bool waiting;

  /// What unfolds is dimmed one step (it is outside the scope).
  final bool dim;

  /// How far in the row goes (it closes a group under its card, card-groups spec); what unfolds places itself.
  final double indent;

  @override
  Widget build(BuildContext context) {
    final tk = Theme.of(context).extension<RappTokens>()!;
    final touch = touchPlatform(Theme.of(context).platform);
    final closing = open && closeLabel != null;
    final Widget inkRow = InkWell(
      key: Key(foldKey),
      onTap: onToggle,
      child: SizedBox(
        height: touch ? 44 : 36,
        child: Align(
          alignment: Alignment.centerLeft,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              if (waiting)
                Container(
                  key: Key('$foldKey-dot'),
                  width: 6,
                  height: 6,
                  margin: const EdgeInsets.only(right: 6),
                  decoration: BoxDecoration(color: tk.accent, shape: BoxShape.circle),
                ),
              Text(
                closing ? closeLabel! : label,
                style: TextStyle(fontSize: tk.textSize - 1, color: tk.muted),
              ),
            ]),
          ),
        ),
      ),
    );
    final row = indent == 0 ? inkRow : Padding(padding: EdgeInsets.only(left: indent), child: inkRow);
    Widget body() {
      final c = Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: children);
      // Paper draws nothing see-through: there the row's own words (「其他 N」) say it is outside the scope.
      return dim && !tk.eink ? Opacity(opacity: 0.6, child: c) : c;
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        if (closing) ...[body(), row] else ...[row, if (open) body()],
      ],
    );
  }
}
