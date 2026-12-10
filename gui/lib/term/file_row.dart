/// One row of a list of files: the files a session handed over, the folder page. Tokens only.
library;

import 'package:flutter/material.dart';

import '../phone/widgets.dart' show phoneTap;
import '../ui/tokens.dart';

/// The least height of a row on a computer.
const _computerRow = 40.0;

/// A file or folder: its [name], and under it, muted, what more is known of it ([detail]: size, time; empty: nothing).
class FileRow extends StatelessWidget {
  const FileRow({super.key, required this.name, required this.detail, this.onTap, this.greyed = false, this.phone = false});

  final String name, detail;
  final VoidCallback? onTap;

  /// Its name is muted too: it is there, but cannot be opened.
  final bool greyed;

  /// On a phone or tablet: [phoneTap] high at least.
  final bool phone;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    return InkWell(
      onTap: onTap,
      child: Container(
        constraints: BoxConstraints(minHeight: phone ? phoneTap : _computerRow),
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
        alignment: Alignment.centerLeft,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(name, style: style?.copyWith(color: greyed ? t.muted : t.text)),
            if (detail.isNotEmpty) Text(detail, style: style?.copyWith(color: t.muted)),
          ],
        ),
      ),
    );
  }
}
