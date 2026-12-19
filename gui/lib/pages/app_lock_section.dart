// 应用锁 in 全局设置 (computers, the Pad) and the phone's 设置 (app-lock spec §6): the switch, 改密码, whose computer
// this is, and on a public one 清除并退出. Every change asks the password in the lock's own field; the hub checks it.
import 'package:flutter/material.dart';

import '../app_lock/app_lock.dart';
import '../app_lock/lock_keypad.dart';
import '../app_lock/pin_input.dart';
import '../hub_client.dart';
import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import 'section_card.dart';
import '../ui/popup_motion.dart';
import '../ui/say_bar.dart';

/// The app's lock and its wipe, for the settings below the root Navigator. Absent (tests, 看演示): no 应用锁.
class AppLockScope extends InheritedWidget {
  const AppLockScope({
    super.key,
    required this.lock,
    required this.wipe,
    required super.child,
  });

  final AppLock lock;

  /// Wipes this device and quits (the entry's [startWipe]).
  final Future<void> Function() wipe;

  static AppLockScope? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<AppLockScope>();

  @override
  bool updateShouldNotify(AppLockScope old) =>
      old.lock != lock || old.wipe != wipe;
}

class AppLockSection extends StatefulWidget {
  const AppLockSection({super.key});

  @override
  State<AppLockSection> createState() => _AppLockSectionState();
}

class _AppLockSectionState extends State<AppLockSection> {
  AppLock get _lock => AppLockScope.maybeOf(context)!.lock;
  bool _avail = false,
      _face = false; // the system has a face or fingerprint to ask
  // The last [_done] was turned down as a wrong password (not a wait, not the hub's own words).
  bool _wrong = false;

  @override
  void initState() {
    super.initState();
    // The scope is above this section; its lock is read once the first frame has it.
    WidgetsBinding.instance.addPostFrameCallback((_) => _probe());
  }

  Future<void> _probe() async {
    final scope = AppLockScope.maybeOf(context);
    if (scope == null) return;
    final avail = await scope.lock.auth.available();
    final face = avail && await scope.lock.auth.hasFace();
    if (mounted) {
      setState(() {
        _avail = avail;
        _face = face;
      });
    }
  }

  /// Turning it on or off asks the password; face or fingerprint never stands in for it.
  Future<void> _quick(bool on) =>
      _ask(context.pagesWords.appLockEnterPin, (p) => _done(() => _lock.setQuick(on, p)));

  void _say(String text) {
    if (mounted) {
      sayBar(ScaffoldMessenger.of(context), text);
    }
  }

  /// The password, checked by [check]: null takes it, a note keeps asking. Null when cancelled.
  Future<String?> _ask(
    String prompt,
    Future<String?> Function(String pin) check,
  ) => askPin(context, touch: _lock.touch, prompt: prompt, check: check);

  /// A wrong password (it counts, as on the lock screen), or one typed during a wait.
  String _no(PagesL10n w) {
    final left = _lock.waitLeft;
    _wrong = left <= 0;
    return left > 0 ? w.appLockWait(left) : w.appLockWrong;
  }

  Future<String?> _done(Future<LockDone> Function() send) async {
    final w = context.pagesWords;
    _wrong = false;
    try {
      final d = await send();
      if (d.ok && d.warn != null) _say(d.warn!);
      return d.ok ? null : _no(w);
    } on HubException catch (e) {
      return e.message;
    }
  }

  /// A new password, typed twice; null when cancelled.
  Future<String?> _newPin() async {
    final w = context.pagesWords;
    final first = await _ask(
      w.appLockNewPin,
      (p) async =>
          p.runes.length < 4 || p.runes.length > 20 ? w.appLockNewPin : null,
    );
    if (first == null) return null;
    return _ask(w.appLockAgain, (p) async => p == first ? null : w.appLockMismatch);
  }

  Future<void> _turnOn() async {
    final w = context.pagesWords;
    final pin = await _newPin();
    if (pin == null) return;
    try {
      final s = await _lock.turnOn(pin);
      if (s.warn != null) _say(s.warn!);
    } on HubException catch (e) {
      _say(w.appLockNotSet(e.message));
    }
  }

  Future<void> _turnOff() => _ask(context.pagesWords.appLockEnterPin, (p) => _done(() => _lock.turnOff(p)));

  Future<void> _owner(String owner) =>
      _ask(context.pagesWords.appLockEnterPin, (p) => _done(() => _lock.setOwner(owner, p)));

  Future<void> _change() async {
    final w = context.pagesWords;
    final old = await _ask(w.appLockEnterCurrent, (_) async => null);
    if (old == null) return;
    final pin = await _newPin();
    if (pin == null) return;
    final note = await _done(() => _lock.change(old, pin));
    _say(note == null ? w.appLockChanged : (_wrong ? w.appLockCurrentWrong : note));
  }

  Future<void> _wipe() async {
    final w = context.pagesWords;
    final kind = _lock.touch ? 'device' : 'computer';
    final yes = await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        title: Text(w.appLockWipeAsk),
        content: Text(w.appLockWipeBody(kind)),
        actions: [
          RappButton.quiet(
            label: context.commonWords.cancel,
            onPressed: () => Navigator.pop(c, false),
          ),
          RappButton.danger(
            label: w.appLockWipeQuit,
            onPressed: () => Navigator.pop(c, true),
          ),
        ],
      ),
    );
    if (yes == true && mounted) await AppLockScope.maybeOf(context)!.wipe();
  }

  @override
  Widget build(BuildContext context) {
    final scope = AppLockScope.maybeOf(context);
    if (scope == null) return const SizedBox.shrink();
    return ListenableBuilder(
      listenable: scope.lock,
      builder: (context, _) {
        final lock = scope.lock;
        final known = lock.status != null && lock.status!.state != 'broken';
        final w = context.pagesWords;
        final kind = lock.touch ? 'device' : 'computer';
        final public = lock.public;
        return SectionCard(
          title: w.appLockTitle,
          children: [
            RappSwitchRow(
              label: w.appLockAskFirst,
              value: lock.on,
              onChanged: known ? (on) => on ? _turnOn() : _turnOff() : null,
            ),
            if (lock.on) ...[
              const SizedBox(height: 8),
              Text(w.appLockWhose(kind)),
              Wrap(
                spacing: 16,
                children: [
                  RappChoice(
                    label: w.appLockMine,
                    selected: !public,
                    onTap: public ? () => _owner('mine') : null,
                  ),
                  RappChoice(
                    label: w.appLockNotMine(kind),
                    selected: public,
                    onTap: public ? null : () => _owner('public'),
                  ),
                ],
              ),
              if (_avail && !public)
                RappSwitchRow(
                  label: w.appLockQuick(_face ? 'face' : 'fingerprint'),
                  value: lock.status?.quick ?? false,
                  onChanged: _quick,
                ),
            ],
            // A public mark with the lock off (set from the command line) still quits by wiping: so the button stays.
            if (public)
              Text(w.appLockPublicNote(kind)),
            const SizedBox(height: 8),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                if (lock.on)
                  RappButton.secondary(label: w.appLockChangePin, onPressed: _change),
                if (public) RappButton.danger(label: w.appLockWipeQuit, onPressed: _wipe),
              ],
            ),
            if (lock.wipeError case final why?)
              Text(
                w.appLockWipeFailed(why),
                style: TextStyle(color: RappTokens.of(context).danger),
              ),
          ],
        );
      },
    );
  }
}

/// Asks for a password in the lock's own field, on a page of its own. [check] gets each one entered: null takes it
/// (the page closes with it), a note stays up and says it. 取消 closes with null.
Future<String?> askPin(
  BuildContext context, {
  required bool touch,
  required String prompt,
  required Future<String?> Function(String pin) check,
}) => Navigator.of(context).push<String>(
  MaterialPageRoute(
    fullscreenDialog: true,
    builder: (_) => _PinPage(touch: touch, prompt: prompt, check: check),
  ),
);

class _PinPage extends StatefulWidget {
  const _PinPage({
    required this.touch,
    required this.prompt,
    required this.check,
  });

  final bool touch;
  final String prompt;
  final Future<String?> Function(String pin) check;

  @override
  State<_PinPage> createState() => _PinPageState();
}

class _PinPageState extends State<_PinPage> {
  String? _note;

  Future<bool> _submit(String pin) async {
    final note = await widget.check(pin);
    if (!mounted) return false;
    if (note == null) {
      Navigator.of(context).pop(pin);
      return false;
    }
    setState(() => _note = note);
    return true;
  }

  @override
  Widget build(BuildContext context) => Material(
    color: RappTokens.of(context).bg,
    child: SafeArea(
      child: PinInput(
        touch: widget.touch,
        prompt: widget.prompt,
        note: _note,
        keepPrompt: true,
        links: [LockLink(context.commonWords.cancel, onTap: () => Navigator.of(context).pop())],
        onSubmit: _submit,
      ),
    ),
  );
}
