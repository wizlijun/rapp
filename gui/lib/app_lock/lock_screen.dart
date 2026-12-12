import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../hub_client.dart';
import '../ui/tokens.dart';
import 'app_lock.dart';
import 'first_run.dart';
import 'lock_keypad.dart';
import 'pin_input.dart';
import 'wipe_flow.dart';

/// How long the doors take to part when the lock opens: none when the system asks for less motion.
Duration unlockDuration(BuildContext context) =>
    MediaQuery.disableAnimationsOf(context)
    ? Duration.zero
    : const Duration(milliseconds: 800);

/// Puts the lock screen over [child] while [lock] is blocked: [child] then takes no taps and no focus, and screen
/// readers do not read it. Sits above the
/// Navigator, so nothing in it needs an Overlay.
class LockGate extends StatelessWidget {
  const LockGate({
    super.key,
    required this.lock,
    required this.child,
    this.onForgot,
    this.onWipe,
  });

  final AppLock lock;
  final Widget child;

  /// 「忘了密码」 and 「清除并退出」 / 「清除本机数据」: the wipe flow is not here.
  final VoidCallback? onForgot, onWipe;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: lock,
    child: child,
    builder: (context, child) {
      final blocked = lock.blocked;
      return Stack(
        fit: StackFit.expand,
        children: [
          ExcludeFocus(
            excluding: blocked,
            child: IgnorePointer(
              ignoring: blocked,
              child: ExcludeSemantics(excluding: blocked, child: child),
            ),
          ),
          _Cover(
            lock: lock,
            blocked: blocked,
            onForgot: onForgot,
            onWipe: onWipe,
          ),
        ],
      );
    },
  );
}

/// The lock screen while blocked; the parting doors for a moment after.
class _Cover extends StatefulWidget {
  const _Cover({
    required this.lock,
    required this.blocked,
    this.onForgot,
    this.onWipe,
  });

  final AppLock lock;
  final bool blocked;
  final VoidCallback? onForgot, onWipe;

  @override
  State<_Cover> createState() => _CoverState();
}

class _CoverState extends State<_Cover> with SingleTickerProviderStateMixin {
  late final AnimationController _doors;

  @override
  void initState() {
    super.initState();
    _doors = AnimationController(vsync: this);
  }

  @override
  void didUpdateWidget(_Cover old) {
    super.didUpdateWidget(old);
    if (widget.blocked) {
      _doors.value = 0;
    } else if (old.blocked) {
      final d = unlockDuration(context);
      if (d > Duration.zero) {
        _doors.duration = d;
        _doors.forward(from: 0);
      }
    }
  }

  @override
  void dispose() {
    _doors.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (widget.blocked) {
      return LockScreen(
        lock: widget.lock,
        onForgot: widget.onForgot,
        onWipe: widget.onWipe,
      );
    }
    return AnimatedBuilder(
      animation: _doors,
      builder: (context, _) {
        if (!_doors.isAnimating) return const SizedBox.shrink();
        final t = RappTokens.of(context);
        final v = const Cubic(.7, 0, .2, 1).transform(_doors.value);
        Widget door(bool top) => FractionalTranslation(
          translation: Offset(0, top ? -1.01 * v : 1.01 * v),
          child: DecoratedBox(
            decoration: BoxDecoration(
              color: t.bg,
              border: top
                  ? Border(bottom: BorderSide(color: t.on, width: 2))
                  : Border(top: BorderSide(color: t.on, width: 2)),
            ),
          ),
        );
        return IgnorePointer(
          key: const ValueKey('lock-doors'),
          child: Column(
            children: [
              Expanded(child: door(true)),
              Expanded(child: door(false)),
            ],
          ),
        );
      },
    );
  }
}

/// The lock screen: the first-run question, the password, a wait, or an unreadable lock. Everything it shows comes
/// from [lock]; [onWipe] hands over to the wipe flow, and so does [onForgot] once 忘了密码's question is answered yes.
class LockScreen extends StatefulWidget {
  const LockScreen({super.key, required this.lock, this.onForgot, this.onWipe});

  final AppLock lock;
  final VoidCallback? onForgot, onWipe;

  @override
  State<LockScreen> createState() => _LockScreenState();
}

class _LockScreenState extends State<LockScreen> {
  String? _note;
  Timer? _tick;
  bool _asking = false;
  bool _forgot = false; // 忘了密码's question is up
  bool _avail = false,
      _face =
          false; // the system can ask face or fingerprint (and it is a face)
  bool _autoDone = false; // the system's own prompt came up by itself once
  bool _quickBusy = false;

  AppLock get _lock => widget.lock;

  @override
  void initState() {
    super.initState();
    _lock.addListener(_changed);
    _syncTick();
    unawaited(_probe());
  }

  Future<void> _probe() async {
    final avail = await _lock.auth.available();
    final face = avail && await _lock.auth.hasFace();
    if (!mounted) return;
    setState(() {
      _avail = avail;
      _face = face;
    });
    _maybeAuto();
  }

  /// Face or fingerprint may open it now: on, not a public device, a password is asked for (not a wait, not a wipe).
  bool get _quickOk {
    final s = _lock.status;
    return _avail &&
        s != null &&
        s.quick &&
        s.state == 'locked' &&
        !(s.public || s.owner == 'public') &&
        !_lock.firstRun &&
        _lock.waitLeft == 0 &&
        _lock.wipe == null &&
        _lock.wipeError == null &&
        !_forgot;
  }

  void _maybeAuto() {
    if (_autoDone || !_quickOk) return;
    _autoDone = true;
    unawaited(_quick());
  }

  /// Asks the system. A yes goes to the hub, which opens it; no, cancel or failure leaves the password field (and is
  /// no wrong try).
  Future<void> _quick() async {
    if (_quickBusy || !_quickOk) return;
    _quickBusy = true;
    try {
      if (!await _lock.auth.confirm('解锁 rApp')) return;
      if (mounted) await _lock.quickPassed();
    } on HubException {
      // The password field stays.
    } finally {
      _quickBusy = false;
    }
  }

  @override
  void didUpdateWidget(LockScreen old) {
    super.didUpdateWidget(old);
    if (!identical(old.lock, _lock)) {
      _forgot = false;
      old.lock.removeListener(_changed);
      _lock.addListener(_changed);
      _syncTick();
    }
  }

  @override
  void dispose() {
    _tick?.cancel();
    _lock.removeListener(_changed);
    super.dispose();
  }

  void _changed() {
    _syncTick();
    if (mounted) setState(() {});
    _maybeAuto();
  }

  void _syncTick() {
    if (_lock.waitLeft > 0) {
      _tick ??= Timer.periodic(const Duration(seconds: 1), (_) => _onTick());
    } else {
      _tick?.cancel();
      _tick = null;
    }
  }

  /// One second of a wait gone; at 0 the hub says what comes next.
  void _onTick() {
    if (_lock.waitLeft == 0) {
      _tick?.cancel();
      _tick = null;
      _note = null;
      if (!_asking) {
        _asking = true;
        _lock.refresh().whenComplete(() => _asking = false);
      }
    }
    if (mounted) setState(() {});
  }

  Future<bool> _submit(String pin) async {
    final LockChecked r;
    try {
      r = await _lock.submit(pin);
    } on HubException {
      return false;
    }
    if (mounted) {
      setState(() => _note = r.result == 'wrong' ? '密码不对，再试一次' : null);
    }
    return r.result == 'wrong' || r.result == 'waiting';
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final s = _lock.status;
    final Widget body;
    final failed = _lock.wipeError;
    if (failed != null || _lock.wipe != null) {
      // A wipe due or failed: no password any more, only the way out.
      body = _WayOut(
        failed == null ? '正在清除…' : '没清掉：$failed',
        onWipe: widget.onWipe,
      );
    } else if (s == null) {
      body = const SizedBox.expand();
    } else if (_lock.firstRun) {
      body = FirstRun(lock: _lock);
    } else if (s.state == 'broken') {
      body = _WayOut('锁的记录读不出来了', onWipe: widget.onWipe);
    } else if (_forgot) {
      body = WipeConfirm(
        onYes: widget.onForgot,
        onNo: () => setState(() => _forgot = false),
      );
    } else {
      final left = _lock.waitLeft;
      final public = s.public || s.owner == 'public';
      body = PinInput(
        key: const ValueKey('pin'),
        touch: _lock.touch,
        enabled: left == 0 && _lock.wipe == null,
        prompt: '输入密码',
        note: left > 0 ? '输错太多次，$left 秒后再试' : _note,
        drain: left > 0 && _lock.waitTotal > 0 ? left / _lock.waitTotal : null,
        links: [
          LockLink(
            '忘了密码',
            onTap: widget.onForgot == null
                ? null
                : () => setState(() => _forgot = true),
          ),
          if (public) LockLink('清除并退出', onTap: widget.onWipe),
          if (_quickOk) _QuickIcon(face: _face, onTap: _quick),
        ],
        onSubmit: _submit,
      );
    }
    return Material(
      color: t.bg,
      child: Stack(
        fit: StackFit.expand,
        children: [
          _Wall(tint: t.tint),
          body,
        ],
      ),
    );
  }
}

/// The small icon beside the links that asks the system for face or fingerprint again.
class _QuickIcon extends StatelessWidget {
  const _QuickIcon({required this.face, required this.onTap});

  final bool face;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        key: const ValueKey('lock-quick'),
        behavior: HitTestBehavior.opaque,
        onTap: onTap,
        child: SizedBox(
          height: 48,
          width: 48,
          child: Icon(
            face ? Icons.face : Icons.fingerprint,
            size: 22,
            color: t.muted,
            semanticLabel: face ? '用面容解锁' : '用指纹解锁',
          ),
        ),
      ),
    );
  }
}

/// The backdrop: a few faint patches of the theme's tint, nothing of the app.
class _Wall extends StatelessWidget {
  const _Wall({required this.tint});

  final Color tint;

  @override
  Widget build(BuildContext context) => IgnorePointer(
    child: Stack(
      fit: StackFit.expand,
      children: [
        for (final (x, y, r) in const [
          (-.52, -.44, .7),
          (.56, -.56, .7),
          (.16, .68, .8),
        ])
          DecoratedBox(
            decoration: BoxDecoration(
              gradient: RadialGradient(
                center: Alignment(x, y),
                radius: r,
                colors: [tint, tint.withValues(alpha: 0)],
              ),
            ),
          ),
      ],
    ),
  );
}

/// Nothing to type, only the way out: the lock record cannot be read, or a wipe is due or did not happen ([text]).
class _WayOut extends StatelessWidget {
  const _WayOut(this.text, {this.onWipe});

  final String text;
  final VoidCallback? onWipe;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return LayoutBuilder(
      builder: (context, box) {
        final phone = box.maxWidth < 600;
        return Center(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: math.max(
                  0.0,
                  math.min(phone ? 342.0 : 650.0, box.maxWidth - 48),
                ),
                constraints: BoxConstraints(minHeight: phone ? 68 : 100),
                alignment: Alignment.center,
                padding: const EdgeInsets.symmetric(
                  horizontal: 16,
                  vertical: 8,
                ),
                decoration: BoxDecoration(
                  color: t.bg.withValues(alpha: .8),
                  border: Border.all(color: t.danger, width: phone ? 3 : 4),
                  borderRadius: BorderRadius.circular(t.r),
                ),
                child: Text(
                  text,
                  textAlign: TextAlign.center,
                  style: t.monoOf(
                    TextStyle(
                      fontSize: phone ? 18 : 26,
                      color: t.danger,
                      fontStyle: FontStyle.italic,
                    ),
                  ),
                ),
              ),
              const SizedBox(height: 14),
              LockLink('清除本机数据', onTap: onWipe),
            ],
          ),
        );
      },
    );
  }
}
