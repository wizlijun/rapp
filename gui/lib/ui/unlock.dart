import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/words.dart';
import '../platform_caps.dart';
import 'controls.dart';
import 'secure_text_field.dart';
import 'tokens.dart' show shortWindowDialogActions, shortWindowDialogInset;
import 'popup_motion.dart';

class UnlockCredential {
  const UnlockCredential(this.password, {required this.auto});
  final String password;
  final bool auto;
}

/// The macOS, iOS and Windows runners keep both fields in a local, non-syncing system credential store, the Android
/// shell in a file sealed with an AndroidKeyStore key. Linux keeps them in memory for this run only; other platforms
/// have no backend. A public computer keeps none ([setPublic]).
class UnlockStore {
  UnlockStore({bool? supported, MethodChannel? channel, bool? memory})
    : memory = memory ?? caps.secretStore == SecretStore.memory,
      _channel = channel ?? const MethodChannel('rapp/unlock') {
    _supported = supported ?? caps.secretStore != SecretStore.none;
  }
  late final bool _supported;
  bool _public = false;

  /// Passwords can be remembered here: there is a backend and this is not a public computer.
  bool get supported => _supported && !_public;

  /// Passwords live in this object only (never the channel, never disk).
  final bool memory;
  final MethodChannel _channel;
  final Map<String, UnlockCredential> _mem = {};

  Future<UnlockCredential?> read(String device) async {
    if (!supported) return null;
    if (memory) return _mem[device];
    final value = await _channel.invokeMapMethod<String, dynamic>('read', {
      'device': device,
    });
    if (value == null) return null;
    final password = value['password'];
    final auto = value['auto'];
    if (password is! String ||
        auto is! bool ||
        utf8.encode(password).length > 1024) {
      throw FormatException('bad password record in $secretStoreName');
    }
    return UnlockCredential(password, auto: auto);
  }

  Future<void> save(
    String device,
    String password, {
    required bool auto,
  }) async {
    if (!supported) throw UnsupportedError('remembering the password is not supported on this platform');
    if (utf8.encode(password).length > 1024) {
      throw const FormatException('password too long');
    }
    if (memory) {
      _mem[device] = UnlockCredential(password, auto: auto);
      return;
    }
    await _channel.invokeMethod<void>('save', {
      'device': device,
      'password': password,
      'auto': auto,
    });
  }

  Future<void> forget(String device) async {
    if (memory) {
      _mem.remove(device);
    } else if (supported) {
      await _channel.invokeMethod<void>('forget', {'device': device});
    }
  }

  /// Forgets every remembered password (a wipe, a public computer).
  Future<void> forgetAll() async {
    _mem.clear();
    if (!memory && _supported) await _channel.invokeMethod<void>('forgetAll');
  }

  /// A public computer remembers no remote passwords: marked [on], the store reads as unsupported (no 记住密码, nothing
  /// read or saved) and forgets every one it had.
  Future<void> setPublic(bool on) async {
    if (on == _public) return;
    _public = on;
    if (on) await forgetAll();
  }
}

class UnlockRequest {
  const UnlockRequest(
    this.password, {
    required this.remember,
    required this.auto,
  });
  final String password;
  final bool remember;
  final bool auto;
}

Future<UnlockRequest?> showUnlockDialog(
  BuildContext context, {
  required UnlockStore store,
  required String device,
  String? name,
  bool windows = false,
}) => showDialog<UnlockRequest>(
  context: context,
  animationStyle: popupMotion(context),
  // Named, with its device: the phone form switch closes the old form's dialogs and asks this one again.
  routeSettings: RouteSettings(name: unlockDialogRoute, arguments: device),
  builder: (_) => UnlockDialog(store: store, device: device, name: name, windows: windows),
);

/// The route name of [showUnlockDialog]; its arguments are the device id.
const unlockDialogRoute = 'unlock';

class UnlockDialog extends StatefulWidget {
  const UnlockDialog({
    super.key,
    required this.store,
    required this.device,
    this.name,
    this.windows = false,
  });
  final UnlockStore store;
  final String device;

  /// What the device is called (`MainState.deviceName`); null: [device] itself.
  final String? name;
  final bool windows;

  @override
  State<UnlockDialog> createState() => _UnlockDialogState();
}

class _UnlockDialogState extends State<UnlockDialog> {
  final _password = TextEditingController();
  final _focus = FocusNode();
  bool _loading = true, _remember = false, _auto = false, _stored = false;
  /// The field still holds the remembered password exactly as loaded. It is masked, so a caret at
  /// its end would quietly add new typing to the old (maybe wrong) password: keep it all selected.
  bool _savedText = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final saved = widget.store.supported
          ? await widget.store.read(widget.device)
          : null;
      if (!mounted) return;
      if (saved != null) {
        _password.text = saved.password;
        _remember = _stored = _savedText = true;
        _auto = saved.auto;
      }
    } catch (_) {
      if (!mounted) return;
      _error = context.uiMWords.unlockReadFailed(secretStoreName);
    }
    if (!mounted) return;
    setState(() => _loading = false);
    // The field was disabled while loading, so its autofocus came to nothing: focus it once it
    // has rebuilt enabled (a disabled field ignores the request).
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _focus.requestFocus();
      _selectSaved();
    });
  }

  void _selectSaved() {
    if (!_savedText) return;
    _password.selection = TextSelection(baseOffset: 0, extentOffset: _password.text.length);
  }

  Future<void> _forget() async {
    setState(() => _loading = true);
    try {
      await widget.store.forget(widget.device);
      if (!mounted) return;
      _password.clear();
      _stored = _remember = _auto = _savedText = false;
      _error = null;
    } catch (_) {
      if (!mounted) return;
      _error = context.uiMWords.unlockForgetFailed(secretStoreName);
    }
    if (mounted) setState(() => _loading = false);
  }

  void _submit() {
    if (_loading) return;
    if (utf8.encode(_password.text).length > 1024) {
      setState(() => _error = context.uiMWords.unlockTooLong);
      return;
    }
    Navigator.of(context).pop(
      UnlockRequest(
        _password.text,
        remember: widget.store.supported && _remember,
        auto: widget.store.supported && _remember && _auto,
      ),
    );
  }

  @override
  void dispose() {
    _password.clear();
    _password.dispose();
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final w = context.uiMWords;
    return AlertDialog(
      title: Text(w.unlockTitle),
      // Short windows with the keyboard up: the content scrolls rather than overflowing.
      scrollable: true,
      insetPadding: shortWindowDialogInset(context),
      actionsPadding: shortWindowDialogActions(context),
      content: SizedBox(
        width: 360,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(w.unlockPrompt(widget.name ?? widget.device)),
            const SizedBox(height: 12),
            SecureTextField(
              controller: _password,
              focusNode: _focus,
              autofocus: true,
              enabled: !_loading,
              // Any edit makes the text the user's own; a click on the untouched one selects it again.
              onChanged: (_) => _savedText = false,
              onTap: _selectSaved,
              decoration: InputDecoration(
                labelText: widget.windows ? w.unlockPasswordOrPin : w.unlockSystemPassword,
                errorText: _error,
              ),
              onSubmitted: (_) => _submit(),
            ),
            if (widget.store.supported) ...[
              RappCheckRow(
                label: widget.store.memory ? w.unlockRememberThisRun : w.unlockRemember,
                value: _remember,
                onChanged: _loading
                    ? null
                    : (v) => setState(() {
                        _remember = v;
                        if (!_remember) _auto = false;
                      }),
              ),
              RappCheckRow(
                label: w.unlockAutoEnter,
                value: _auto,
                onChanged: _loading || !_remember
                    ? null
                    : (v) => setState(() => _auto = v),
              ),
              if (_stored)
                RappButton.quiet(
                  label: w.unlockForget,
                  onPressed: _loading ? null : _forget,
                ),
            ],
          ],
        ),
      ),
      actions: [
        RappButton.quiet(
          label: context.commonWords.cancel,
          onPressed: () => Navigator.of(context).pop(),
        ),
        RappButton.primary(
          label: w.unlockTitle,
          onPressed: _loading ? null : _submit,
        ),
      ],
    );
  }
}
