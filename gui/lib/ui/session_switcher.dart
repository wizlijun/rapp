// The top bar's session list: the layouts first (D4), then every open session, grouped by device, each as its overview
// block; a tap switches to it. The session part is [SessionList], which the cell's session picker shows as well.
import 'package:flutter/material.dart';

import '../layout/layout_area.dart';
import 'main_state.dart';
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
/// open where"), standby ones last.
List<SessionGroup> sessionListGroups(MainState state) =>
    standLast(groupSessions(state.listed, Grouping.device, projects: state.projects));

/// Every listed session, grouped by device, each as its overview block, under [header].
///
/// Without [onPick] it is the dropdown's: a tap switches to the session and closes the dropdown; keys `switch-<key>`.
/// With it, a tap only picks: [onPick] gets the key and nothing switches; keys `pick-<key>`.
class SessionList extends StatelessWidget {
  const SessionList(this.state, {super.key, this.onPick, this.header = const []});
  final MainState state;
  final void Function(String key)? onPick;
  final List<Widget> header;

  @override
  Widget build(BuildContext context) {
    final groups = sessionListGroups(state);
    final pick = onPick;
    return ListView(
      shrinkWrap: true,
      padding: const EdgeInsets.fromLTRB(10, 0, 10, 4),
      children: [
        ...header,
        for (final g in groups) ...[
          SessionGroupTitle(g.title),
          for (final e in g.entries)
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
                  child: AbsorbPointer(child: SessionBlock(state: state, entry: e, keyPrefix: 'pick-block')),
                ),
              ),
        ],
      ],
    );
  }
}
