// 立即上岗 / 重新上岗 (apply-now spec 2026-12-11 §4): the question before 重新上岗, the retry offer when one did not take
// effect, and the two as a menu runs them.
import 'package:flutter/material.dart';

import '../host_settings_model.dart';
import '../l10n/words.dart';
import 'controls.dart';
import 'main_state.dart';
import 'popup_motion.dart';

/// Asks before 重新上岗 ([hostRestartQuestion], with what the Host is doing that it cuts off); the focus starts on 取消.
Future<bool> confirmHostRestart(BuildContext context, String name, String? busy) async =>
    await showDialog<bool>(context: context, animationStyle: popupMotion(context), builder: (_) => _RestartDialog(question: hostRestartQuestion(name, busy))) == true;

/// [why] (「没生效：…」) with 「好」 and 「重试」; whether 重试 was picked.
Future<bool> askHostRetry(BuildContext context, String why) async =>
    await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        content: Text(why, key: const Key('host-act-problem')),
        actions: [
          RappButton.quiet(key: const Key('host-act-close'), label: c.uiAWords.hostActOk, onPressed: () => Navigator.pop(c, false)),
          RappButton.primary(key: const Key('host-act-retry'), label: c.uiAWords.hostActRetry, onPressed: () => Navigator.pop(c, true)),
        ],
      ),
    ) ==
    true;

/// 「立即上岗」 from a menu ([MainState.onboardHost]): says it is up, or why not with 「重试」.
Future<void> onboardHostFromMenu(BuildContext context, MainState state, String deviceId) async {
  final name = state.hostPresenceOf(deviceId)?.name ?? 'Host';
  final w = context.uiAWords;
  final nav = Navigator.of(context);
  while (true) {
    final r = await state.onboardHost(deviceId);
    if (r == null) return;
    if (r.ok) {
      state.say(hostOnboardedText(name));
      return;
    }
    if (!nav.mounted || !await askHostRetry(nav.context, hostNotAppliedText(r.error ?? w.hostActNoEffect))) return;
  }
}

/// 「重新上岗…」 from a menu: asks first ([confirmHostRestart]), then [MainState.restartHost]; says how it went, or why
/// not with 「重试」, which asks again (the Host may be back and at work by then). The settings stay as they are either way.
Future<void> restartHostFromMenu(BuildContext context, MainState state, String deviceId) async {
  final p = state.hostPresenceOf(deviceId);
  if (p == null) return;
  final w = context.uiAWords;
  final nav = Navigator.of(context);
  while (true) {
    if (!nav.mounted || !await confirmHostRestart(nav.context, p.name, state.hostBusy(deviceId))) return;
    final r = await state.restartHost(deviceId);
    if (r == null) return;
    if (r.ok) {
      state.say(hostRestartedText(p.name, r));
      return;
    }
    if (!nav.mounted || !await askHostRetry(nav.context, hostNotAppliedText(r.error ?? w.hostActNoEffect))) return;
  }
}

class _RestartDialog extends StatefulWidget {
  const _RestartDialog({required this.question});
  final String question;

  @override
  State<_RestartDialog> createState() => _RestartDialogState();
}

class _RestartDialogState extends State<_RestartDialog> {
  // The focus starts on 取消: Return keeps the Host as it is.
  final _cancel = FocusNode(debugLabel: 'host-restart-cancel');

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
        content: Text(widget.question, key: const Key('host-restart-question')),
        actions: [
          RappButton.quiet(
            key: const Key('host-restart-cancel'),
            label: context.commonWords.cancel,
            focusNode: _cancel,
            onPressed: () => Navigator.pop(context, false),
          ),
          RappButton.primary(
            key: const Key('host-restart-ok'),
            label: context.uiAWords.hostActRestartOk,
            onPressed: () => Navigator.pop(context, true),
          ),
        ],
      );
}
