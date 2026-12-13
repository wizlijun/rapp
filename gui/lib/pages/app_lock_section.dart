// 应用锁 in 全局设置 (computers, the Pad) and the phone's 设置 (app-lock spec §6): the switch, 改密码, whose computer
// this is, and on a public one 清除并退出. Every change asks the password in the lock's own field; the hub checks it.
import 'package:flutter/material.dart';

import '../app_lock/app_lock.dart';
import '../app_lock/lock_keypad.dart';
import '../app_lock/pin_input.dart';
import '../hub_client.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import 'section_card.dart';
import '../ui/popup_motion.dart';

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

const _newPrompt = '新密码（4 到 20 个字符）';
const _wrong = '密码不对，再试一次';

class AppLockSection extends StatefulWidget {
  const AppLockSection({super.key});

  @override
  State<AppLockSection> createState() => _AppLockSectionState();
}

class _AppLockSectionState extends State<AppLockSection> {
  AppLock get _lock => AppLockScope.maybeOf(context)!.lock;
  bool _avail = false,
      _face = false; // the system has a face or fingerprint to ask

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
      _ask('输入密码', (p) => _done(() => _lock.setQuick(on, p)));

  void _say(String text) {
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
    }
  }

  /// The password, checked by [check]: null takes it, a note keeps asking. Null when cancelled.
  Future<String?> _ask(
    String prompt,
    Future<String?> Function(String pin) check,
  ) => askPin(context, touch: _lock.touch, prompt: prompt, check: check);

  /// A wrong password (it counts, as on the lock screen), or one typed during a wait.
  String _no() {
    final left = _lock.waitLeft;
    return left > 0 ? '输错太多次，$left 秒后再试' : _wrong;
  }

  Future<String?> _done(Future<LockDone> Function() send) async {
    try {
      final d = await send();
      if (d.ok && d.warn != null) _say(d.warn!);
      return d.ok ? null : _no();
    } on HubException catch (e) {
      return e.message;
    }
  }

  /// A new password, typed twice; null when cancelled.
  Future<String?> _newPin() async {
    final first = await _ask(
      _newPrompt,
      (p) async =>
          p.runes.length < 4 || p.runes.length > 20 ? _newPrompt : null,
    );
    if (first == null) return null;
    return _ask('再输一遍', (p) async => p == first ? null : '两次不一样，再输一遍');
  }

  Future<void> _turnOn() async {
    final pin = await _newPin();
    if (pin == null) return;
    try {
      final s = await _lock.turnOn(pin);
      if (s.warn != null) _say(s.warn!);
    } on HubException catch (e) {
      _say('没设上：${e.message}');
    }
  }

  Future<void> _turnOff() => _ask('输入密码', (p) => _done(() => _lock.turnOff(p)));

  Future<void> _owner(String owner) =>
      _ask('输入密码', (p) => _done(() => _lock.setOwner(owner, p)));

  Future<void> _change() async {
    final old = await _ask('输入现在的密码', (_) async => null);
    if (old == null) return;
    final pin = await _newPin();
    if (pin == null) return;
    final note = await _done(() => _lock.change(old, pin));
    _say(note == null ? '密码改好了' : (note == _wrong ? '现在的密码不对，没改' : note));
  }

  Future<void> _wipe() async {
    final pc = _lock.touch ? '设备' : '电脑';
    final yes = await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        title: const Text('清除并退出？'),
        content: Text('会删掉这台$pc上的 rApp 数据，然后退出。'),
        actions: [
          RappButton.quiet(
            label: '取消',
            onPressed: () => Navigator.pop(c, false),
          ),
          RappButton.danger(
            label: '清除并退出',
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
        final pc = lock.touch ? '设备' : '电脑';
        final public = lock.public;
        return SectionCard(
          title: '应用锁',
          children: [
            RappSwitchRow(
              label: '打开 rApp 先输密码',
              value: lock.on,
              onChanged: known ? (on) => on ? _turnOn() : _turnOff() : null,
            ),
            if (lock.on) ...[
              const SizedBox(height: 8),
              Text('这是谁的$pc'),
              Wrap(
                spacing: 16,
                children: [
                  RappChoice(
                    label: '我自己的',
                    selected: !public,
                    onTap: public ? () => _owner('mine') : null,
                  ),
                  RappChoice(
                    label: '这不是我的$pc',
                    selected: public,
                    onTap: public ? null : () => _owner('public'),
                  ),
                ],
              ),
              if (_avail && !public)
                RappSwitchRow(
                  label: '用${_face ? '面容' : '指纹'}解锁',
                  value: lock.status?.quick ?? false,
                  onChanged: _quick,
                ),
            ],
            // A public mark with the lock off (set from the command line) still quits by wiping: so the button stays.
            if (public)
              Text(lock.touch ? '别人连不进来；离开超过 1 分钟就清除。' : '别人连不进来；关掉窗口就清除。'),
            const SizedBox(height: 8),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                if (lock.on)
                  RappButton.secondary(label: '改密码', onPressed: _change),
                if (public) RappButton.danger(label: '清除并退出', onPressed: _wipe),
              ],
            ),
            if (lock.wipeError case final why?)
              Text(
                '没清掉：$why',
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
        links: [LockLink('取消', onTap: () => Navigator.of(context).pop())],
        onSubmit: _submit,
      ),
    ),
  );
}
