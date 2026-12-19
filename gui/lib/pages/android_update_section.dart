// 全局设置 › 版本与升级 on Android (spec §13.2): one line, one button, and the small print under 更新, 去设置 and 安装.
// Looks like pages/update_section.dart; no accent colour, an update never asks for attention.
import 'dart:async';

import 'package:flutter/material.dart';

import '../android_update.dart';
import '../l10n/words.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';

String _label(AndroidUpdateAction a, BuildContext context) {
  final w = context.pagesWords;
  return switch (a) {
    AndroidUpdateAction.check => w.updateCheck,
    AndroidUpdateAction.update => w.androidUpdateUpdate,
    AndroidUpdateAction.cancel => context.commonWords.cancel,
    AndroidUpdateAction.openSettings => w.androidUpdateOpenSettings,
    AndroidUpdateAction.install => w.androidUpdateInstall,
    AndroidUpdateAction.retry => w.androidUpdateRetry,
  };
}

class AndroidUpdateSection extends StatelessWidget {
  const AndroidUpdateSection({super.key, required this.update});

  final AndroidUpdate update;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: update,
      builder: (context, _) {
        final s = update.status;
        final view = androidUpdateView(s);
        // No version yet: start() has not read it, and the model takes no button until it has.
        final ready = s.current.isNotEmpty;
        return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
          Text(context.pagesWords.updateTitle, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
          const SizedBox(height: 4),
          Wrap(spacing: 8, runSpacing: 6, crossAxisAlignment: WrapCrossAlignment.center, children: [
            Text(view.line, style: TextStyle(color: t.text)),
            for (final a in view.actions)
              RappButton.secondary(
                key: ValueKey('android-update-${a.name}'),
                label: _label(a, context),
                onPressed: ready ? () => unawaited(update.run(a).catchError((Object e) => debugPrint('update: $a: $e'))) : null,
              ),
          ]),
          if (view.note case final note?)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Text(note, style: TextStyle(color: t.muted)),
            ),
        ]);
      },
    );
  }
}
