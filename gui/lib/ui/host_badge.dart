import 'package:flutter/material.dart';

import 'tokens.dart';

/// The mark of the Host Agent terminal: the one the Host component looks after. It only shows; it changes nothing.
class HostBadge extends StatelessWidget {
  const HostBadge({super.key});

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.labelSmall ?? const TextStyle(fontSize: 11);
    return Semantics(
      label: 'Host',
      excludeSemantics: true,
      child: Container(
        key: const Key('host-badge'),
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
        decoration: BoxDecoration(border: Border.all(color: t.muted), borderRadius: BorderRadius.circular(4)),
        child: Text('Host', maxLines: 1, style: style.copyWith(color: t.muted, fontWeight: FontWeight.w600)),
      ),
    );
  }
}
