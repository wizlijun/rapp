// Sessions tab of the side panel: grouping switch and the session cards the overview uses. In a project or 自由区 only
// what is in the scope is listed; the rest (sessions, 别处开着, 常用) folds into one 「其他 N」 at the bottom. The
// switch's fourth chip, 盘点, lists them by tier instead ([InventoryList]).
import 'package:flutter/material.dart';

import '../term/term_id.dart' show isTermApp;
import 'inventory_list.dart';
import 'main_state.dart';
import 'other_fold.dart';
import 'session_block.dart';
import 'session_model.dart';
import 'session_row.dart' show SessionGroupTitle;
import 'tab_chip.dart';
import 'term_restore_dialog.dart' show showTermRestore;
import 'terms_entry.dart' show termsEntry;
import 'tokens.dart';
import 'workspace_store.dart' show AppRef;

class SessionsTab extends StatelessWidget {
  const SessionsTab({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final groups = state.groups;
        final outside = state.outsideEntries;
        final elsewhere = state.splitByScope(state.elsewhereEntries, (e) => e.key);
        final idle = state.scopeFavorites;
        final others = outside.length + elsewhere.outside.length + idle.outside.length;
        final waiting = others > 0 &&
            state.waitingOutside([for (final e in outside) e.key, for (final e in elsewhere.outside) e.key]);
        final outsideGroups = standLast(groupSessions(outside, state.grouping, projects: state.projects));
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(10, 10, 10, 4),
              child: Row(
                children: [
                  for (final g in Grouping.values) ...[
                    if (g != Grouping.values.first) const SizedBox(width: 6),
                    Expanded(
                      child: TabChip(
                        key: Key('group-${g.name}'),
                        label: groupingLabel(g),
                        selected: !state.inventory && state.grouping == g,
                        onTap: () => state.setGrouping(g),
                      ),
                    ),
                  ],
                  const SizedBox(width: 6),
                  Expanded(
                    child: TabChip(
                      key: const Key('group-inventory'),
                      label: '盘点',
                      selected: state.inventory,
                      onTap: () => state.setInventory(true),
                    ),
                  ),
                ],
              ),
            ),
            Expanded(
              child: state.inventory ? InventoryList(state: state) : ListView(
                padding: const EdgeInsets.fromLTRB(10, 4, 10, 10),
                children: [
                  if (groups.isEmpty && outside.isEmpty)
                    Padding(
                      padding: const EdgeInsets.all(2),
                      child: Text(noSessionsWords, style: TextStyle(color: t.muted)),
                    ),
                  ..._groups(groups, 'session'),
                  ..._elsewhere(elsewhere.inside, ''),
                  ..._favorites(context, idle.inside, ''),
                  // Keyed: the list finds it by key whatever comes and goes above it, so it stays open.
                  OtherFold(
                    key: const ValueKey('other-fold-list'),
                    count: others,
                    waiting: waiting,
                    resetToken: state.scopeEpoch,
                    children: [
                      ..._groups(outsideGroups, 'other', outside: true),
                      ..._elsewhere(elsewhere.outside, 'other-', outside: true),
                      ..._favorites(context, idle.outside, 'other-', outside: true),
                    ],
                  ),
                ],
              ),
            ),
          ],
        );
      },
    );
  }

  /// The session groups, each card keyed `<prefix>-<key>`; [outside] cards take the scope with them.
  List<Widget> _groups(List<SessionGroup> groups, String prefix, {bool outside = false}) => [
        for (final g in groups) ...[
          g.projectId == null
              ? SessionGroupTitle(g.title)
              : SessionGroupTitle(g.title,
                  key: Key('${outside ? 'other-' : ''}group-${g.projectId}'),
                  onTap: () => state.switchProject(g.projectId!)),
          for (final (entry: e, :depth, :by) in nestEntries(state, g.entries))
            Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: SessionBlock(
                state: state,
                entry: e,
                keyPrefix: prefix,
                showDevice: state.grouping != Grouping.device,
                outside: outside,
                depth: depth,
                by: by,
              ),
            ),
        ],
      ];

  /// 别处开着, under its title; keys start with [prefix].
  List<Widget> _elsewhere(List<SessionEntry> entries, String prefix, {bool outside = false}) => [
        if (entries.isNotEmpty) ...[
          SessionGroupTitle('别处开着', key: Key('${prefix}group-elsewhere')),
          for (final (entry: e, :depth, :by) in nestEntries(state, entries))
            Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: SessionBlock(
                  state: state, entry: e, keyPrefix: '${prefix}elsewhere', outside: outside, depth: depth, by: by),
            ),
        ],
      ];

  /// 常用, split by how it opens as the overview's groups are (SF-261212-13): 「终端 · 常用」 (the 终端 entry's ★,
  /// text terminals), then 「桌面 · 常用」 (what opens streamed). Keys start with [prefix]. An [outside] one takes the
  /// scope to its session's first.
  List<Widget> _favorites(BuildContext context, List<AppRef> favorites, String prefix, {bool outside = false}) {
    bool term(AppRef f) => f.bundle == termsEntry || isTermApp(f.bundle);
    return [
      ..._favoriteGroup(context, '终端 · 常用', 'term', [for (final f in favorites) if (term(f)) f], prefix, outside),
      ..._favoriteGroup(context, '桌面 · 常用', 'desk', [for (final f in favorites) if (!term(f)) f], prefix, outside),
    ];
  }

  List<Widget> _favoriteGroup(
          BuildContext context, String title, String kind, List<AppRef> favorites, String prefix, bool outside) =>
      [
        if (favorites.isNotEmpty) ...[
          SessionGroupTitle(title, key: Key('${prefix}group-favorites-$kind')),
          for (final f in favorites)
            Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: FavoriteBlock(
                state: state,
                favorite: f,
                label: state.labelOf(f),
                verb: state.favoriteVerb(f),
                keyPrefix: '${prefix}favorite',
                device: state.deviceName(f.device),
                onTap: state.hubUsable
                    ? () {
                        if (outside) state.enterScopeOf(f.key);
                        state.favoriteVerb(f) == '恢复'
                            ? showTermRestore(context, state, f.device)
                            : state.openFavorite(f);
                      }
                    : null,
              ),
            ),
        ],
      ];
}
