import 'dart:async';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../hub_client.dart';
import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../ui/native_cover.dart';
import '../ui/tokens.dart';
import 'app_lock.dart';
import 'first_run.dart';
import 'idle.dart';
import 'lock_keypad.dart';
import 'pin_input.dart';
import 'wipe_flow.dart';

/// What the lock screen says when the hub never answers: no status after [noStatusAfter], or a check out longer than
/// [slowCheckAfter]. Nothing opens then; only 退出. The screen says it in the app's language; this is the Chinese, what
/// a test without the delegates sees.
String get hubStuckText => lookupPagesL10n(const Locale('zh')).lockScreenHubStuck;
const noStatusAfter = Duration(seconds: 5);
const slowCheckAfter = Duration(seconds: 10);

/// How long the doors take to part when the lock opens: none when the system asks for less motion.
Duration unlockDuration(BuildContext context) =>
    MediaQuery.disableAnimationsOf(context)
    ? Duration.zero
    : const Duration(milliseconds: 800);

/// Puts the lock screen over [child] while [lock] is blocked: [child] then takes no taps and no focus, and screen
/// readers do not read it. Shows the idle lock's notice ([IdleNotice]) while it counts down. Sits above the
/// Navigator, so nothing in it needs an Overlay.
class LockGate extends StatelessWidget {
  const LockGate({
    super.key,
    required this.lock,
    required this.child,
    this.onForgot,
    this.onWipe,
    this.onQuit,
  });

  final AppLock lock;
  final Widget child;

  /// 「忘了密码」 and 「清除并退出」 / 「清除本机数据」: the wipe flow is not here.
  final VoidCallback? onForgot, onWipe;

  /// 「退出」 when the hub does not answer; null: the process exits.
  final VoidCallback? onQuit;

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
              child: ExcludeSemantics(
                excluding: blocked,
                // A native view over Flutter (the Windows and Linux canvas) hides under the lock and its countdown.
                child: ValueListenableBuilder<int?>(
                  valueListenable: lock.idleNotice,
                  child: child,
                  builder: (context, notice, child) =>
                      NativeCover(covered: blocked || notice != null, child: child!),
                ),
              ),
            ),
          ),
          IdleNotice(lock: lock),
          _Cover(
            lock: lock,
            blocked: blocked,
            onForgot: onForgot,
            onWipe: onWipe,
            onQuit: onQuit,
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
    this.onQuit,
  });

  final AppLock lock;
  final bool blocked;
  final VoidCallback? onForgot, onWipe, onQuit;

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
        onQuit: widget.onQuit,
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
  const LockScreen({
    super.key,
    required this.lock,
    this.onForgot,
    this.onWipe,
    this.onQuit,
  });

  final AppLock lock;
  final VoidCallback? onForgot, onWipe;

  /// 「退出」 when the hub does not answer ([hubStuckText]); null: the process exits.
  final VoidCallback? onQuit;

  @override
  State<LockScreen> createState() => _LockScreenState();
}

class _LockScreenState extends State<LockScreen> {
  String? _note;
  Timer? _tick;
  // Paper: the minutes of a wait last shown; the screen is redrawn only when they change.
  int? _waitMinutes;
  bool _asking = false;
  bool _forgot = false; // 忘了密码's question is up
  bool _avail = false,
      _face =
          false; // the system can ask face or fingerprint (and it is a face)
  bool _autoDone = false; // the system's own prompt came up by itself once
  bool _quickBusy = false;
  // The hub has not answered for a while: no status since the screen came up, or a check out too long.
  bool _noStatusLong = false, _checkLong = false;
  Timer? _noStatus, _slowCheck;

  AppLock get _lock => widget.lock;

  /// The hub is not answering: nothing can open the lock, only 退出 helps.
  bool get _stuck =>
      (_noStatusLong && _lock.status == null) || (_checkLong && _lock.checking);

  @override
  void initState() {
    super.initState();
    _lock.addListener(_changed);
    _syncTick();
    _noStatus = Timer(noStatusAfter, () {
      if (mounted) setState(() => _noStatusLong = true);
    });
    unawaited(_probe());
  }

  void _checkDone() {
    _slowCheck?.cancel();
    _slowCheck = null;
    if (_checkLong && mounted) setState(() => _checkLong = false);
  }

  /// A check went out: after [slowCheckAfter] still out, the hub is not answering.
  void _watchCheck() {
    _slowCheck?.cancel();
    _checkLong = false;
    _slowCheck = Timer(slowCheckAfter, () {
      if (mounted) setState(() => _checkLong = true);
    });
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
    final reason = context.pagesWords.lockScreenUnlockReason;
    try {
      if (!await _lock.auth.confirm(reason)) return;
      if (mounted) {
        _watchCheck();
        try {
          await _lock.quickPassed();
        } finally {
          _checkDone();
        }
      }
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
    _noStatus?.cancel();
    _slowCheck?.cancel();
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
      _waitMinutes = null;
      if (!_asking) {
        _asking = true;
        _lock.refresh().whenComplete(() => _asking = false);
      }
    }
    if (!mounted) return;
    final left = _lock.waitLeft;
    if (RappTokens.of(context).eink && left > 0) {
      // An e-ink screen redraws slowly: the wait is shown in minutes and redrawn once a minute.
      final m = _minutes(left);
      if (m == _waitMinutes) return;
      _waitMinutes = m;
    }
    setState(() {});
  }

  static int _minutes(int seconds) => (seconds / 60).ceil();

  Future<bool> _submit(String pin) async {
    final LockChecked r;
    _watchCheck();
    try {
      r = await _lock.submit(pin);
    } on HubException {
      return false;
    } finally {
      _checkDone();
    }
    if (mounted) {
      setState(() => _note = r.result == 'wrong' ? context.pagesWords.appLockWrong : null);
    }
    return r.result == 'wrong' || r.result == 'waiting';
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.pagesWords;
    final s = _lock.status;
    final Widget body;
    final failed = _lock.wipeError;
    if (failed != null || _lock.wipe != null) {
      // A wipe due or failed: no password any more, only the way out.
      body = _WayOut(
        failed == null ? w.lockScreenWiping : w.appLockWipeFailed(failed),
        action: w.lockScreenWipeData,
        onTap: widget.onWipe,
      );
    } else if (_stuck) {
      body = _WayOut(
        w.lockScreenHubStuck,
        action: w.lockScreenQuit,
        onTap: widget.onQuit ?? () => exit(0),
      );
    } else if (s == null) {
      body = const SizedBox.expand();
    } else if (_lock.firstRun) {
      body = FirstRun(lock: _lock);
    } else if (s.state == 'broken') {
      body = _WayOut(w.lockScreenBroken, action: w.lockScreenWipeData, onTap: widget.onWipe);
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
        prompt: w.appLockEnterPin,
        note: left > 0
            ? (t.eink ? w.lockScreenWaitMinutes(_minutes(left)) : w.appLockWait(left))
            : _note,
        // Paper: no bar shrinking every second.
        drain: left > 0 && _lock.waitTotal > 0 && !t.eink ? left / _lock.waitTotal : null,
        links: [
          LockLink(
            w.lockScreenForgot,
            onTap: widget.onForgot == null
                ? null
                : () => setState(() => _forgot = true),
          ),
          if (public) LockLink(w.appLockWipeQuit, onTap: widget.onWipe),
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
          if (!t.eink) _Wall(tint: t.tint),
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
            semanticLabel: context.pagesWords.appLockQuick(face ? 'face' : 'fingerprint'),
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

/// Nothing to type, only the way out ([action]): the lock record cannot be read, a wipe is due or did not happen, or
/// the hub does not answer ([text]).
class _WayOut extends StatelessWidget {
  const _WayOut(this.text, {required this.action, this.onTap});

  final String text, action;
  final VoidCallback? onTap;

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
                  color: t.fade(t.bg, .8),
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
              LockLink(action, onTap: onTap),
            ],
          ),
        );
      },
    );
  }
}
