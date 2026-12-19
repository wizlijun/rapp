import 'package:flutter/material.dart';

import '../l10n/words.dart';
import 'fold_more.dart';

/// The 「其他 N」 row at the bottom of a scoped list: what the scope hides, folded to one quiet line.
/// A tap unfolds it in place (dimmed one step), another folds it. A dot in front says something
/// outside is waiting for you. Folds again whenever [resetToken] changes (a scope switch).
class OtherFold extends StatefulWidget {
  const OtherFold({
    super.key,
    required this.count,
    required this.children,
    this.waiting = false,
    this.label,
    this.resetToken = 0,
    this.foldKey = 'other-fold',
    this.onToggle,
  });

  final int count;
  final List<Widget> children;
  final bool waiting;
  final String? label;
  final Object resetToken;
  final String foldKey;

  /// Told each unfold (true) and fold (false) by a tap.
  final void Function(bool open)? onToggle;

  @override
  State<OtherFold> createState() => _OtherFoldState();
}

class _OtherFoldState extends State<OtherFold> {
  bool _open = false;

  @override
  void didUpdateWidget(OtherFold old) {
    super.didUpdateWidget(old);
    if (old.resetToken != widget.resetToken) _open = false;
  }

  @override
  Widget build(BuildContext context) {
    if (widget.count == 0) return const SizedBox.shrink();
    return FoldMore(
      foldKey: widget.foldKey,
      label: widget.label ?? context.uiMWords.otherFoldCount(widget.count),
      open: _open,
      waiting: widget.waiting,
      dim: true,
      onToggle: () {
        setState(() => _open = !_open);
        widget.onToggle?.call(_open);
      },
      children: widget.children,
    );
  }
}
