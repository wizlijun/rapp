// 「输入 X 的密码」: the one dialog every 「输入密码」 button opens (device-password spec §5.6).
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import 'controls.dart';
import 'lifecycle.dart' show SessionRecord, disconnectWord, needsPassword;
import 'main_state.dart';
import 'secure_text_field.dart';
import 'alert_marks.dart';
import 'popup_motion.dart';

/// 「输入密码」 for device [id] while its last refusal was about the password; null otherwise (or without the hub).
/// Logging in reads the device again.
VoidCallback? enterDevicePassword(BuildContext context, MainState state, String id) {
  if (!needsPassword(state.probes[id]?.error) || !state.hubUsable) return null;
  return () => askDevicePassword(context, device: state.deviceName(id), login: (pw) => state.loginDevice(id, pw));
}

/// 「输入密码」 for a disconnected session whose device wants its password; null otherwise. Logging in reconnects
/// it, with every other session on the device that dropped for the password ([MainState.loginDevice]).
VoidCallback? enterPasswordFor(BuildContext context, MainState state, SessionRecord rec) {
  if (!needsPassword(rec.reason) || !state.hubUsable) return null;
  return () => askDevicePassword(context, device: state.deviceName(rec.id), login: (pw) => state.loginDevice(rec.id, pw));
}

/// Asks for [device]'s password and hands it to [login]. A refusal keeps the dialog open with its words
/// (「密码不对」); success closes it. An empty password is never sent.
Future<void> askDevicePassword(
  BuildContext context, {
  required String device,
  required Future<void> Function(String password) login,
}) =>
    showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (_) => _PasswordDialog(device: device, login: login),
    );

class _PasswordDialog extends StatefulWidget {
  const _PasswordDialog({required this.device, required this.login});
  final String device;
  final Future<void> Function(String password) login;

  @override
  State<_PasswordDialog> createState() => _PasswordDialogState();
}

class _PasswordDialogState extends State<_PasswordDialog> {
  final _pw = TextEditingController();
  String? _error;
  bool _busy = false;

  @override
  void dispose() {
    _pw.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final pw = _pw.text;
    if (pw.isEmpty || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.login(pw);
      if (mounted) Navigator.pop(context);
    } catch (e) {
      if (mounted) {
        setState(() {
          _busy = false;
          _error = disconnectWord('$e');
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final w = context.uiMWords;
    return AlertDialog(
      title: Text(w.passwordTitle(widget.device)),
      content: Column(mainAxisSize: MainAxisSize.min, children: [
        SecureTextField(
          key: const Key('device-password'),
          controller: _pw,
          autofocus: true,
          decoration: InputDecoration(labelText: w.passwordLabel),
          onChanged: (_) => setState(() {}),
          onSubmitted: (_) => _submit(),
        ),
        if (_error != null)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: alertText(context, _error!, kind: AlertKind.fault),
          ),
      ]),
      actions: [
        RappButton.quiet(label: context.commonWords.cancel, onPressed: () => Navigator.pop(context)),
        RappButton.primary(label: w.passwordOk, onPressed: _pw.text.isEmpty || _busy ? null : _submit),
      ],
    );
  }
}
