// The cell's session picker (§6.8): a dialog with the dropdown's own session list ([SessionList]), without the
// layouts; a tap picks a session, nothing switches.
import 'package:flutter/material.dart';

import '../ui/main_state.dart';
import '../ui/session_switcher.dart';
import 'layout_model.dart';
import '../ui/popup_motion.dart';
import '../l10n/words.dart';

/// Asks for a session; its key, or null on a tap outside. [title] heads the dialog.
Future<String?> showSessionPicker(BuildContext context, MainState state, {String? title}) => showDialog<String>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (context) => AlertDialog(
        title: title == null ? null : Text(title),
        contentPadding: const EdgeInsets.fromLTRB(4, 12, 4, 8),
        content: SizedBox(
          width: 380,
          child: ListenableBuilder(
            listenable: state,
            builder: (context, _) => sessionListGroups(state, all: true).isEmpty
                ? Padding(padding: const EdgeInsets.symmetric(horizontal: 10), child: Text(context.phoneWords.sessionPickerNone))
                : SessionList(state, onPick: (key) => Navigator.pop(context, key)),
          ),
        ),
      ),
    );

/// 「放进第 N 格」: picks a session and puts it in cell [n]. A card that is not open (a labelled one) opens into the
/// cell, as 「重开」 does: the cell takes it while it is still as it was when picked.
Future<void> pickIntoCell(BuildContext context, MainState state, int n) async {
  final key = await showSessionPicker(context, state, title: context.phoneWords.sessionPickerInto('$n'));
  if (key == null) return;
  final l = state.loadedLayout;
  final standby = state.standbyEntries.where((e) => e.key == key).firstOrNull;
  if (l == null || standby == null) return state.placeInCell(n, key);
  await state.openStandby(standby, into: (layout: l.id, n: n, was: cellOf(l, n)?.ref?.key));
}
