// Sessions tab of the side panel: grouping switch and the session cards the overview uses. In a project or 自由区 only
// what is in the scope is listed; the rest (sessions, 别处开着, 常用) folds into one 「其他 N」 at the bottom. The
// switch's fourth chip, 盘点, lists them by tier instead ([InventoryList]).
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../term/term_id.dart' show isTermApp;
import 'inventory_list.dart';
import 'main_state.dart';
import 'other_fold.dart';
import 'session_block.dart';
import 'pinned_cards.dart';
import 'session_model.dart';
import 'session_row.dart' show SessionGroupTitle;
import 'tab_chip.dart';
import 'term_restore_dialog.dart' show showTermRestore;
import 'terms_entry.dart' show termsEntry;
import 'tokens.dart';

class SessionsTab extends StatelessWidget {
  const SessionsTab({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: state,
      builder: (context, _) {
        final allGroups = state.groups;
        final allOutside = state.outsideEntries;
        final allElsewhere = state.splitByScope(state.elsewhereEntries, (e) => e.key);
        // ★ pinned in 常用, in ★ order (SF-261213-21): an open one (here, 别处开着, labelled, a member) is its
        // session's card there, and that session is not once more in its group or under 别处开着.
        final stars = state.scopeStars;
        final inPins = pinFavorites(stars.inside, [for (final g in allGroups) ...g.entries, ...allElsewhere.inside]);
        final outPins = pinFavorites(stars.outside, [...allOutside, ...allElsewhere.outside]);
        final pinned = {
          for (final p in [...inPins.pins, ...outPins.pins])
            if (p.entry case final e?) e.key,
        };
        bool free(SessionEntry e) => !pinned.contains(e.key);
        final groups = [
          for (final g in allGroups)
            if (g.entries.where(free).toList() case final es when es.isNotEmpty)
              SessionGroup(g.title, es, projectId: g.projectId),
        ];
        final outside = allOutside.where(free).toList();
        final elsewhere = (inside: allElsewhere.inside.where(free).toList(), outside: allElsewhere.outside.where(free).toList());
        final others = outside.length + elsewhere.outside.length + outPins.pins.length;
        final waiting = others > 0 &&
            state.waitingOutside([
              for (final e in allOutside) e.key,
              for (final e in allElsewhere.outside) e.key,
            ]);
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
                      label: context.uiMWords.sessionsTabInventory,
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
                  if (allGroups.isEmpty && allOutside.isEmpty)
                    Padding(
                      padding: const EdgeInsets.all(2),
                      child: Text(noSessionsWords, style: TextStyle(color: t.muted)),
                    ),
                  ..._groups(groups, 'session'),
                  ..._elsewhere(context, elsewhere.inside, ''),
                  ..._favorites(context, inPins.pins, ''),
                  // Keyed: the list finds it by key whatever comes and goes above it, so it stays open.
                  OtherFold(
                    key: const ValueKey('other-fold-list'),
                    count: others,
                    waiting: waiting,
                    resetToken: state.scopeEpoch,
                    children: [
                      ..._groups(outsideGroups, 'other', outside: true),
                      ..._elsewhere(context, elsewhere.outside, 'other-', outside: true),
                      ..._favorites(context, outPins.pins, 'other-', outside: true),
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
  List<Widget> _elsewhere(BuildContext context, List<SessionEntry> entries, String prefix, {bool outside = false}) => [
        if (entries.isNotEmpty) ...[
          SessionGroupTitle(context.uiMWords.sessionsTabElsewhere, key: Key('${prefix}group-elsewhere')),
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
  /// scope to its session's first. Each ★ in ★ order; an open one is its session's card (SF-261213-21).
  List<Widget> _favorites(BuildContext context, List<Pin> pins, String prefix, {bool outside = false}) {
    bool term(Pin p) => p.favorite.bundle == termsEntry || isTermApp(p.favorite.bundle);
    return [
      ..._favoriteGroup(context, context.uiMWords.sessionsTabTermFavorites, 'term', [for (final p in pins) if (term(p)) p], prefix, outside),
      ..._favoriteGroup(context, context.uiMWords.sessionsTabDeskFavorites, 'desk', [for (final p in pins) if (!term(p)) p], prefix, outside),
    ];
  }

  List<Widget> _favoriteGroup(
          BuildContext context, String title, String kind, List<Pin> pins, String prefix, bool outside) =>
      [
        if (pins.isNotEmpty) ...[
          SessionGroupTitle(title, key: Key('${prefix}group-favorites-$kind')),
          for (final (favorite: f, :entry) in pins)
            Padding(
              padding: const EdgeInsets.only(bottom: 6),
              child: entry != null
                  ? SessionBlock(
                      state: state,
                      entry: entry,
                      keyPrefix: '${prefix}favorite',
                      showDevice: true,
                      outside: outside,
                    )
                  : FavoriteBlock(
                state: state,
                favorite: f,
                label: state.labelOf(f),
                verb: state.favoriteVerb(f),
                keyPrefix: '${prefix}favorite',
                device: state.deviceName(f.device),
                onTap: state.hubUsable
                    ? () {
                        if (outside) state.enterScopeOf(f.key);
                        state.favoriteAction(f) == FavoriteAction.restore
                            ? showTermRestore(context, state, f.device)
                            : state.openFavorite(f);
                      }
                    : null,
              ),
            ),
        ],
      ];
}
