import 'package:flutter/material.dart';

import '../hub_client.dart';
import '../l10n/words.dart';
import '../ui/tokens.dart';
import 'app_lock.dart';
import 'lock_keypad.dart';
import 'pin_input.dart';

/// The first time (or the first run after an update): whose computer this is, then a password typed twice. 「以后再说」
/// sets no lock. Rules (length, the short-password reminder) are the hub's; this only asks and passes them on.
class FirstRun extends StatefulWidget {
  const FirstRun({super.key, required this.lock});

  final AppLock lock;

  @override
  State<FirstRun> createState() => _FirstRunState();
}

/// The hub's words when the device has no ID yet (its service is still starting): the hub sends them, not a code, so
/// they stay as the hub has them (rust/hub/src/lock.rs NO_ID). This screen then says lockFirstRunPreparing.
const _noId = '这台还没有设备 ID';

class _FirstRunState extends State<FirstRun> {
  String? _owner,
      _first,
      _note,
      _warn,
      _newPin; // _newPin: the password just set, kept for the face question
  bool _busy = false;
  bool _askQuick = false,
      _face = false; // face or fingerprint may be turned on now

  AppLock get _lock => widget.lock;

  /// Whose device: asked, except on a public one (its mark outlives a wipe), which is set up as public again without
  /// the question; only the password changes that later, in 设置.
  String? get _whose => _owner ?? (_lock.public ? 'public' : null);

  Future<void> _skip() async {
    if (_busy) return;
    _busy = true;
    try {
      await _lock.setup('skipped', null);
      _lock.finishFirstRun();
    } on HubException {
      // Stays on the question; the hub said why in its log.
    } finally {
      _busy = false;
    }
  }

  Future<bool> _pin(String pin) async {
    if (_first == null) {
      if (pin.runes.length < 4) {
        setState(() => _note = context.pagesWords.lockFirstRunSetPin);
        return true;
      }
      setState(() {
        _first = pin;
        _note = null;
      });
      return false;
    }
    if (pin != _first) {
      setState(() {
        _first = null;
        _note = context.pagesWords.lockFirstRunMismatch;
      });
      return true;
    }
    final w = context.pagesWords;
    try {
      final owner = _whose!;
      final s = await _lock.setup(owner, pin);
      // Not on a public computer; and only where the system has one to ask.
      final ask = owner != 'public' && await _lock.auth.available();
      final face = ask && await _lock.auth.hasFace();
      if (!mounted) return false;
      setState(() {
        _askQuick = ask;
        _face = face;
        _newPin = pin;
        _warn = s.warn;
      });
      if (s.warn == null) _afterWarn();
      return false;
    } on HubException catch (e) {
      if (mounted) {
        setState(() {
          _first = null;
          _note = e.code == 'lock_no_id' || e.message == _noId ? w.lockFirstRunPreparing : w.lockFirstRunSetPin;
        });
      }
      return true;
    }
  }

  /// The reminder (if any) is read: the face question, or done.
  void _afterWarn() {
    if (_askQuick) {
      setState(() => _warn = null);
    } else {
      _lock.finishFirstRun();
    }
  }

  Future<void> _quick(bool on) async {
    if (_busy) return;
    _busy = true;
    try {
      final pin = _newPin;
      _newPin = null; // not kept past the question
      if (on && pin != null) await _lock.setQuick(true, pin);
    } on HubException {
      // Stays off; 设置 can turn it on later.
    } finally {
      _busy = false;
    }
    _lock.finishFirstRun();
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.pagesWords;
    final style = t.monoOf(
      TextStyle(fontSize: 22, color: t.text, shadows: t.textGlow),
    );
    if (_warn case final warn?) {
      return Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(warn, style: style, textAlign: TextAlign.center),
            const SizedBox(height: 28),
            _Choice(w.lockFirstRunOk, onTap: _afterWarn),
          ],
        ),
      );
    }
    if (_askQuick && _newPin != null && _warn == null) {
      return Center(
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                w.lockFirstRunQuickAsk(_face ? 'face' : 'fingerprint'),
                style: style.copyWith(fontSize: 26),
                textAlign: TextAlign.center,
              ),
              const SizedBox(height: 32),
              _Choice(w.lockFirstRunOk, onTap: () => _quick(true)),
              const SizedBox(height: 14),
              _Choice(w.lockFirstRunNo, onTap: () => _quick(false)),
            ],
          ),
        ),
      );
    }
    if (_whose == null) {
      final kind = _lock.touch ? 'device' : 'computer';
      return Center(
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                w.lockFirstRunWhose(kind),
                style: style.copyWith(fontSize: 26),
                textAlign: TextAlign.center,
              ),
              const SizedBox(height: 32),
              _Choice(w.appLockMine, onTap: () => setState(() => _owner = 'mine')),
              const SizedBox(height: 14),
              _Choice(
                w.appLockNotMine(kind),
                onTap: () => setState(() => _owner = 'public'),
              ),
              const SizedBox(height: 8),
              LockLink(w.lockFirstRunLater, onTap: _skip),
            ],
          ),
        ),
      );
    }
    return PinInput(
      touch: _lock.touch,
      prompt: _first == null ? w.lockFirstRunSetPin : w.appLockAgain,
      note: _note,
      keepPrompt: true,
      onSubmit: _pin,
    );
  }
}

/// One answer: a framed box like the password field's, smaller.
class _Choice extends StatelessWidget {
  const _Choice(this.text, {required this.onTap});

  final String text;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onTap,
        child: Container(
          constraints: const BoxConstraints(
            minWidth: 280,
            maxWidth: 420,
            minHeight: 64,
          ),
          padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 12),
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: t.fade(t.bg, .8),
            border: Border.all(color: t.text, width: 2),
            borderRadius: BorderRadius.circular(t.r),
          ),
          child: Text(
            text,
            style: t.monoOf(
              TextStyle(fontSize: 20, color: t.text, shadows: t.textGlow),
            ),
          ),
        ),
      ),
    );
  }
}
