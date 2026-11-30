// 「放进第 N 格」: a small dialog with the open sessions, as the top bar's list shows them; a pick goes into the cell.
// L1a's stand-in: Task 10 replaces it with the list shared with the dropdown.
import 'package:flutter/material.dart';

import '../ui/main_state.dart';
import '../ui/session_block.dart';
import '../ui/session_model.dart';
import '../ui/session_row.dart' show SessionGroupTitle;

/// Asks which open session goes into cell [n] and puts it there; nothing on a tap outside.
Future<void> pickIntoCell(BuildContext context, MainState state, int n) async {
  final key = await showDialog<String>(context: context, builder: (_) => _SessionPicker(state: state, n: n));
  if (key != null) state.placeInCell(n, key);
}

class _SessionPicker extends StatelessWidget {
  const _SessionPicker({required this.state, required this.n});
  final MainState state;
  final int n;

  @override
  Widget build(BuildContext context) {
    final groups = groupSessions(state.entries, Grouping.device, projects: state.projects);
    return AlertDialog(
      title: Text('放进第 $n 格'),
      contentPadding: const EdgeInsets.fromLTRB(14, 12, 14, 8),
      content: SizedBox(
        width: 360,
        child: groups.isEmpty
            ? const Text('还没有开着的会话')
            : ListView(
                shrinkWrap: true,
                children: [
                  for (final g in groups) ...[
                    SessionGroupTitle(g.title),
                    for (final e in g.entries)
                      Padding(
                        padding: const EdgeInsets.only(bottom: 6),
                        // The card's own tap switches to the session; here a tap only picks it.
                        child: GestureDetector(
                          key: Key('pick-${e.key}'),
                          behavior: HitTestBehavior.opaque,
                          onTap: () => Navigator.pop(context, e.key),
                          child: AbsorbPointer(child: SessionBlock(state: state, entry: e, keyPrefix: 'pick-block')),
                        ),
                      ),
                  ],
                ],
              ),
      ),
    );
  }
}
