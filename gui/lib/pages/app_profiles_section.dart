// 本机 page: the app 配置 section: every profile (built-in, mine, changed) with edit,
// delete and restore, plus a way to make a new one and to open the folder holding apps.json.
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/app_profile_store.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import 'app_profile_page.dart';
import 'section_card.dart';

class AppProfilesSection extends StatelessWidget {
  const AppProfilesSection({super.key, required this.store, required this.openFolder});
  final AppProfileStore store;
  final Future<void> Function(String dir)? openFolder;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: store,
      builder: (context, _) {
        final t = RappTokens.of(context);
        final w = context.pagesWords;
        final problem = store.problem;
        return SectionCard(
          title: w.appProfilesTitle,
          action: Wrap(spacing: 8, children: [
            RappButton.quiet(label: w.appProfilesNew, onPressed: () => openAppProfilePage(context, store)),
            if (openFolder case final open?) RappButton.quiet(label: w.appProfilesOpenFolder, onPressed: () => open(store.dir)),
          ]),
          children: [
            if (problem != null)
              Padding(
                padding: const EdgeInsets.only(bottom: 8),
                child: Text(problem, style: TextStyle(color: t.accent)),
              ),
            for (final row in store.rows()) _row(context, t, row),
          ],
        );
      },
    );
  }

  Widget _row(BuildContext context, RappTokens t, ProfileRow row) {
    final w = context.pagesWords;
    final mono = TextStyle(fontFamily: t.mono, fontFamilyFallback: t.monoFallback, color: t.muted);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 4),
      child: Row(children: [
        Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(row.name, style: const TextStyle(fontWeight: FontWeight.w600)),
            Text(row.ids.join(', '), style: mono),
            Wrap(spacing: 8, children: [
              Text(sourceLabel(row.source), style: TextStyle(color: t.muted)),
              if (!row.tested) Text(w.appProfileUntested, style: TextStyle(color: t.muted)),
              if (row.duplicateOf != null)
                Text(w.appProfilesDuplicate(row.duplicateOf!), style: TextStyle(color: t.accent)),
            ]),
          ]),
        ),
        RappButton.quiet(
          label: w.appProfilesEdit,
          onPressed: () => openAppProfilePage(context, store, appId: row.ids.first, appName: row.name),
        ),
        if (row.source == ProfileSource.mine)
          ConfirmButton(label: w.appProfileDelete, onConfirmed: () => store.remove(row.mine!)),
        if (row.source == ProfileSource.changed)
          ConfirmButton(label: w.appProfilesRestoreBuiltin, onConfirmed: () => store.restoreBuiltin(row.builtin!)),
      ]),
    );
  }
}
