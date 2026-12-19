// 「退出」 on every card's menu (SF-261215-01): the same row, in the same place (last, in red), on every card. A text
// terminal or a crew ends on its device and leaves 恢复终端; a stream only stops here; a gone one only goes. Asked first
// while a program runs, and always for a stream (it says the app stays open on its computer).
import 'package:flutter/material.dart';

import '../hub_client.dart' show TermRow;
import '../term/term_id.dart' show termDisplayName;
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import 'card_menu.dart' show CardMenuAction;
import 'controls.dart';
import 'main_state.dart';
import 'popup_motion.dart';
import 'session_model.dart' show SessionEntry;

/// The row's key, on every card.
const quitKey = Key('menu-quit');

/// The row's word, made outside a widget, in the app's language.
String get _quitWord => lookupUiAL10n(currentLanguage.locale).cardQuitQuit;

/// 「退出」 of session card [e]: grey while its device cannot be reached.
CardMenuAction quitAction(MainState state, SessionEntry e) => CardMenuAction(
      key: quitKey,
      label: _quitWord,
      enabled: state.hubUsable && !state.deviceOffline(e.id),
      onPick: (c, _) => quitAsking(c, state, e),
    );

/// 「退出」 of 本机's terminal row [r].
CardMenuAction quitLocalAction(MainState state, String localId, TermRow r) => CardMenuAction(
      key: quitKey,
      label: _quitWord,
      onPick: (c, _) async {
        if (!r.dead && MainState.unfinished(r.ps)) {
          final q = MainState.quitRunningQuestion(termDisplayName(r.shown, r.host), r.ps!);
          if (!c.mounted || !await confirmQuit(c, q)) return;
        }
        await state.quitLocalTerm(localId, r);
      },
    );

/// Asks when [MainState.quitQuestion] has a question, then quits; 取消 leaves everything as it was.
Future<void> quitAsking(BuildContext context, MainState state, SessionEntry e) async {
  final q = await state.quitQuestion(e);
  if (q != null && (!context.mounted || !await confirmQuit(context, q))) return;
  await state.quitCard(e);
}

/// The question [question], [cancel] (focused: Return keeps it; 「取消」 when null) and [ok] (「退出」 when null). True: go
/// ahead.
Future<bool> confirmQuit(BuildContext context, String question, {String? ok, String? cancel}) async =>
    await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (_) => QuitDialog(question: question, ok: ok, cancel: cancel),
    ) ==
    true;

class QuitDialog extends StatefulWidget {
  const QuitDialog({super.key, required this.question, this.ok, this.cancel});
  final String question;

  /// Null: 「退出」 and 「取消」.
  final String? ok, cancel;

  @override
  State<QuitDialog> createState() => _QuitDialogState();
}

class _QuitDialogState extends State<QuitDialog> {
  final _cancel = FocusNode(debugLabel: 'quit-cancel');

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _cancel.requestFocus();
    });
  }

  @override
  void dispose() {
    _cancel.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        key: const Key('quit-dialog'),
        content: Text(widget.question),
        actions: [
          RappButton.quiet(
            key: const Key('quit-cancel'),
            label: widget.cancel ?? context.commonWords.cancel,
            focusNode: _cancel,
            onPressed: () => Navigator.pop(context, false),
          ),
          RappButton.danger(
            key: const Key('quit-ok'),
            label: widget.ok ?? context.uiAWords.cardQuitQuit,
            onPressed: () => Navigator.pop(context, true),
          ),
        ],
      );
}
