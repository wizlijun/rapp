// The top bar's session list: the layouts first (D4), then 最近 (the sessions viewed last, session overhaul step 4),
// then every open session grouped by device (in a project or 自由区 with its members that are not open, dashed), then
// 别处开着, each as its overview block; a tap switches to it. The session part is [SessionList], which the cell's session
// picker shows as well. In a project or 自由区 the dropdown lists only what is in the scope, the rest (layouts, then
// sessions and 别处开着) folded into 「其他 N」 at the bottom; the picker lists every open session (it places one in a
// cell, it does not go anywhere).
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../layout/layout_area.dart';
import '../layout/layout_card.dart';
import '../layout/layout_model.dart';
import 'main_state.dart';
import 'other_fold.dart';
import 'session_model.dart';
import 'session_block.dart';
import 'session_row.dart' show SessionGroupTitle;

class SessionSwitcher extends StatelessWidget {
  const SessionSwitcher({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) => SessionList(state, header: [LayoutArea(state)]);
}

/// The sessions as the dropdown lists them: by device whatever the side panel groups by (the list answers "what is
/// open where"), standby ones last. Those in the scope only, with its members that are not open
/// ([MainState.memberEntries]), or with [all] every one (the cell's picker).
List<SessionGroup> sessionListGroups(MainState state, {bool all = false}) => standLast(groupSessions(
    all ? state.listed : [...state.splitByScope(state.listed, (e) => e.key).inside, ...state.memberEntries],
    Grouping.device,
    projects: state.projects));

/// Every listed session, grouped by device, each as its overview block, under [header].
///
/// Without [onPick] it is the dropdown's: 最近 first (keys `recent-<key>`, the device on the second line; one outside
/// the scope takes the scope to it), then the scope's sessions, then its 别处开着 (`elsewhere-<key>`); a tap switches
/// to the session (or opens it) and closes the dropdown; keys `switch-<key>`. What the scope leaves out folds into
/// 「其他 N」 under them: the layouts (`other-layout-<id>`), then the sessions (`other-switch-<key>`), then 别处开着
/// (`other-elsewhere-<key>`); a tap on one takes the scope to it.
/// With [onPick], every session, and a tap only picks: [onPick] gets the key and nothing switches; keys `pick-<key>`.
class SessionList extends StatelessWidget {
  const SessionList(this.state, {super.key, this.onPick, this.header = const []});
  final MainState state;
  final void Function(String key)? onPick;
  final List<Widget> header;

  @override
  Widget build(BuildContext context) {
    final pick = onPick;
    final groups = sessionListGroups(state, all: pick != null);
    final recent = pick != null ? const <SessionEntry>[] : [for (final k in state.recentKeys) ?state.entryOfKey(k)];
    final recentOutside = {for (final e in state.splitByScope(recent, (e) => e.key).outside) e.key};
    final elsewhere = pick != null
        ? (inside: const <SessionEntry>[], outside: const <SessionEntry>[])
        : state.splitByScope(state.elsewhereEntries, (e) => e.key);
    return ListView(
      shrinkWrap: true,
      padding: const EdgeInsets.fromLTRB(10, 0, 10, 4),
      children: [
        ...header,
        if (recent.isNotEmpty) ...[
          SessionGroupTitle(context.uiMWords.sessionSwitcherRecent, key: const Key('group-recent')),
          for (final e in recent)
            Padding(
              key: ValueKey('recent-${e.key}'),
              padding: const EdgeInsets.only(bottom: 6),
              child: SessionBlock(
                state: state,
                entry: e,
                keyPrefix: 'recent-block',
                showDevice: true,
                outside: recentOutside.contains(e.key),
                // By time, so never under the one that opened it.
                by: entryByWord(state, e),
                onTap: state.closeCorner,
              ),
            ),
        ],
        for (final g in groups) ...[
          SessionGroupTitle(g.title),
          for (final (entry: e, :depth, :by) in nestEntries(state, g.entries))
            if (pick == null)
              Padding(
                key: ValueKey('switch-${e.key}'),
                padding: const EdgeInsets.only(bottom: 6),
                child: SessionBlock(
                  state: state,
                  entry: e,
                  keyPrefix: 'switch-block',
                  // Picking the current one changes no key, so nothing else closes the list.
                  onTap: state.closeCorner,
                  depth: depth,
                  by: by,
                ),
              )
            else
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                // The block's own tap switches to the session; here a tap only picks it.
                child: GestureDetector(
                  key: Key('pick-${e.key}'),
                  behavior: HitTestBehavior.opaque,
                  onTap: () => pick(e.key),
                  child: AbsorbPointer(
                      child: SessionBlock(state: state, entry: e, keyPrefix: 'pick-block', depth: depth, by: by)),
                ),
              ),
        ],
        ..._elsewhere(context, elsewhere.inside, ''),
        if (pick == null) _others(context, elsewhere.outside),
      ],
    );
  }

  /// 别处开着, under its title, keys `<prefix>elsewhere-<key>`; [outside] cards take the scope with them.
  List<Widget> _elsewhere(BuildContext context, List<SessionEntry> entries, String prefix, {bool outside = false}) => [
        if (entries.isNotEmpty) ...[
          SessionGroupTitle(context.uiMWords.sessionsTabElsewhere, key: Key('${prefix}group-elsewhere')),
          for (final (entry: e, :depth, :by) in nestEntries(state, entries))
            Padding(
              key: ValueKey('${prefix}elsewhere-${e.key}'),
              padding: const EdgeInsets.only(bottom: 6),
              child: SessionBlock(
                state: state,
                entry: e,
                keyPrefix: '${prefix}elsewhere-block',
                onTap: state.closeCorner,
                outside: outside,
                depth: depth,
                by: by,
              ),
            ),
        ],
      ];

  /// 「其他 N」: the layouts, sessions and [elsewhere] cards outside the scope, layouts first. Nothing in 全部.
  Widget _others(BuildContext context, List<SessionEntry> elsewhere) {
    final layouts = state.outsideLayouts;
    final entries = state.outsideEntries;
    final order = state.layoutsInOrder;
    final keys = [
      for (final e in entries) e.key,
      for (final e in elsewhere) e.key,
      for (final l in layouts)
        for (final c in cellsOf(l.root)) ?c.ref?.key,
    ];
    // Keyed: the list finds it by key whatever comes and goes above it, so it stays open.
    return OtherFold(
      key: const ValueKey('other-fold-list'),
      count: layouts.length + entries.length + elsewhere.length,
      waiting: keys.isNotEmpty && state.waitingOutside(keys),
      resetToken: state.scopeEpoch,
      children: [
        for (final l in layouts)
          Padding(
            key: Key('other-layout-${l.id}'),
            padding: const EdgeInsets.only(bottom: 6),
            child: LayoutCard(
                state: state, layout: l, index: order.indexOf(l), onTap: state.closeCorner, outside: true),
          ),
        for (final g in standLast(groupSessions(entries, Grouping.device, projects: state.projects))) ...[
          SessionGroupTitle(g.title),
          for (final (entry: e, :depth, :by) in nestEntries(state, g.entries))
            Padding(
              key: ValueKey('other-switch-${e.key}'),
              padding: const EdgeInsets.only(bottom: 6),
              child: SessionBlock(
                state: state,
                entry: e,
                keyPrefix: 'other-switch-block',
                onTap: state.closeCorner,
                outside: true,
                depth: depth,
                by: by,
              ),
            ),
        ],
        ..._elsewhere(context, elsewhere, 'other-', outside: true),
      ],
    );
  }
}
