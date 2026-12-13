import 'package:flutter/material.dart';

import 'tokens.dart';

/// The word a terminal opened to stay carries (`rapp term open --keep`): one that is not among the 8 its opener may have
/// at work. A small framed word, as the Host's mark has, not a pin: a pin is what a starred card has.
class KeepMark extends StatelessWidget {
  const KeepMark({super.key});

  /// What the mark says, and what a screen reader says of it.
  static const word = '常驻';

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.labelSmall ?? const TextStyle(fontSize: 11);
    return Container(
      key: const Key('keep-mark'),
      padding: const EdgeInsets.symmetric(horizontal: 5),
      decoration: BoxDecoration(border: t.frame(t.muted), borderRadius: BorderRadius.circular(4)),
      child: Text(word, maxLines: 1, style: style.copyWith(color: t.muted, fontWeight: FontWeight.w600, height: 1.3)),
    );
  }
}
