/// The sheet of the ＋ beside 按住说话 (session-resources spec §15): 照片, 拍照, 文件. Tokens only.
library;

import 'package:flutter/material.dart';

import '../embed/composer_plus.dart' show attachKindWord, attachTooOld;
import '../term/attach_source.dart';
import '../ui/tokens.dart';
import 'widgets.dart';
import '../ui/popup_motion.dart';

/// Which of [kinds] to take attachments from; null when it was closed without a choice. [tooOld]: the device takes none, so
/// the rows are greyed and say so.
Future<AttachKind?> showAttachSheet(BuildContext context, {required List<AttachKind> kinds, bool tooOld = false}) {
  return showModalBottomSheet<AttachKind>(
    context: context,
    sheetAnimationStyle: popupMotion(context),
    backgroundColor: RappTokens.of(context).float.first,
    elevation: 0,
    builder: (sheet) {
      final t = RappTokens.of(sheet);
      final style = Theme.of(sheet).textTheme.bodyMedium;
      Widget row(AttachKind kind) => Semantics(
            button: true,
            enabled: !tooOld,
            child: InkWell(
              key: Key('attach-${kind.name}'),
              onTap: tooOld ? null : () => Navigator.of(sheet).pop(kind),
              child: Container(
                constraints: const BoxConstraints(minHeight: phoneTap),
                padding: const EdgeInsets.symmetric(horizontal: 16),
                child: Row(children: [
                  Text(attachKindWord(kind), style: style?.copyWith(color: tooOld ? t.muted : t.text)),
                  if (tooOld) ...[
                    const SizedBox(width: 12),
                    Expanded(
                      child: Text(attachTooOld, textAlign: TextAlign.end, style: style?.copyWith(color: t.muted)),
                    ),
                  ],
                ]),
              ),
            ),
          );
      return SafeArea(
        child: DecoratedBox(
          decoration: t.floatBox().copyWith(
              border: Border(top: t.side(t.line)), borderRadius: BorderRadius.zero),
          child: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (final (i, kind) in kinds.indexed) ...[
                  if (i > 0) const SizedBox(height: 12), // Q2
                  row(kind),
                ],
              ],
            ),
          ),
        ),
      );
    },
  );
}
