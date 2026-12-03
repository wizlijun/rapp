import 'package:flutter/material.dart';

import 'tokens.dart';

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
    final tk = Theme.of(context).extension<RappTokens>()!;
    final touch = touchPlatform(Theme.of(context).platform);
    final row = InkWell(
      key: Key(widget.foldKey),
      onTap: () {
        setState(() => _open = !_open);
        widget.onToggle?.call(_open);
      },
      child: SizedBox(
        height: touch ? 44 : 36,
        child: Align(
          alignment: Alignment.centerLeft,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 12),
            child: Row(mainAxisSize: MainAxisSize.min, children: [
              if (widget.waiting)
                Container(
                  key: Key('${widget.foldKey}-dot'),
                  width: 6,
                  height: 6,
                  margin: const EdgeInsets.only(right: 6),
                  decoration: BoxDecoration(color: tk.accent, shape: BoxShape.circle),
                ),
              Text(
                widget.label ?? '其他 ${widget.count}',
                style: TextStyle(fontSize: tk.textSize - 1, color: tk.muted),
              ),
            ]),
          ),
        ),
      ),
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        row,
        if (_open) Opacity(opacity: 0.6, child: Column(mainAxisSize: MainAxisSize.min, children: widget.children)),
      ],
    );
  }
}
