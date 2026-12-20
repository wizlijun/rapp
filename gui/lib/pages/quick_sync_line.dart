// The gray line at the bottom of 按键 and 常用语: whether the 快捷区 settings follow a center service (quick-row spec §10.5).
import 'package:flutter/material.dart';

import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../quick/quick_sync.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart';

class QuickSyncLine extends StatelessWidget {
  const QuickSyncLine({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final sync = state.quickSync;
    final w = context.pagesWords;
    if (sync == null) return _line(t, _text(w, null));
    return ListenableBuilder(listenable: sync, builder: (_, _) => _line(t, _text(w, sync)));
  }

  Widget _line(RappTokens t, String text) => Padding(
        padding: const EdgeInsets.only(top: 16),
        child: Text(text, key: const Key('quick-sync-line'), style: TextStyle(color: t.muted, fontSize: t.textSize - 2)),
      );

  String _text(PagesL10n w, QuickSync? s) {
    switch (s?.status ?? QuickSyncStatus.local) {
      case QuickSyncStatus.local:
        return w.quickSyncLocal;
      case QuickSyncStatus.synced:
        final id = s!.hostId;
        return id == null ? w.quickSyncSynced : w.quickSyncSyncedOn(state.deviceName(id));
      case QuickSyncStatus.waiting:
        return w.quickSyncWaiting;
    }
  }
}
