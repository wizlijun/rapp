// The cell's session picker (§6.8): a dialog with the dropdown's own session list ([SessionList]), without the
// layouts; a tap picks a session, nothing switches.
import 'package:flutter/material.dart';

import '../ui/main_state.dart';
import '../ui/session_switcher.dart';

/// Asks for a session; its key, or null on a tap outside. [title] heads the dialog.
Future<String?> showSessionPicker(BuildContext context, MainState state, {String? title}) => showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: title == null ? null : Text(title),
        contentPadding: const EdgeInsets.fromLTRB(4, 12, 4, 8),
        content: SizedBox(
          width: 380,
          child: ListenableBuilder(
            listenable: state,
            builder: (context, _) => sessionListGroups(state).isEmpty
                ? const Padding(padding: EdgeInsets.symmetric(horizontal: 10), child: Text('还没有开着的会话'))
                : SessionList(state, onPick: (key) => Navigator.pop(context, key)),
          ),
        ),
      ),
    );

/// 「放进第 N 格」: picks a session and puts it in cell [n].
Future<void> pickIntoCell(BuildContext context, MainState state, int n) async {
  final key = await showSessionPicker(context, state, title: '放进第 $n 格');
  if (key != null) state.placeInCell(n, key);
}
