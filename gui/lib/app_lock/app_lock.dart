import 'dart:async';
import 'dart:math' as math;

import 'package:clock/clock.dart';
import 'package:flutter/foundation.dart';

import '../hub_client.dart';
import 'system_auth.dart';

/// Whether the app is open or held behind the lock screen. Only this run's state lives here (open or not, when it went
/// away, the wait being counted down); every rule (the password, wrong tries, waits, how long away locks) is the
/// hub's, read through [refresh] and the answers of [submit].
class AppLock extends ChangeNotifier {
  AppLock(
    this._hub, {
    required this.touch,
    Clock? clock,
    this.auth = const UnavailableSystemAuth(),
  }) : _clock = clock ?? const Clock();

  final HubClient _hub;
  final Clock _clock;

  /// Face or fingerprint; the lock screen, the first-run question and 设置 ask it.
  final SystemAuth auth;

  /// A phone or tablet (on-screen number pad first, 「设备」 in the words); false on a computer.
  final bool touch;

  LockStatus? _status;
  bool _open = false;
  bool _firstRun = false;
  bool _settingUp =
      false; // a setup from the first-run screen is out or done, waiting for [finishFirstRun]
  Future<LockChecked>? _checking;
  DateTime? _awayAt, _lastTick, _waitUntil;
  int _waitTotal = 0;
  LockChecked? _wipe;

  /// The lock as the hub last said; null until it answered.
  LockStatus? get status => _status;

  /// The first-run question is up: the hub had no lock, and [finishFirstRun] has not been called yet.
  bool get firstRun => _firstRun;

  /// Nothing behind the lock screen may be used: the lock is unknown, not decided yet (first run), set and not opened,
  /// waiting, unreadable, or the hub said to wipe.
  bool get blocked {
    final s = _status;
    if (s == null || _firstRun || _wipe != null) return true;
    return switch (s.state) {
      'skipped' => false,
      'locked' || 'waiting' => !_open,
      _ => true,
    };
  }

  /// The wipe is due: the hub said `wipe` (the last wrong try on a public computer, on the lock screen or in 设置), its
  /// last run ended without the wipe, or a public phone or tablet was away past its time (that counts as quitting).
  /// The wipe flow takes it from here. Null otherwise.
  LockChecked? get wipe => _wipe;

  /// Why the last wipe did not happen, in words for the screen; null when none failed.
  String? get wipeError => _wipeError;
  String? _wipeError;

  /// The wipe flow could not wipe: the lock screen and 应用锁 say [why].
  void wipeFailed(String why) {
    _wipeError = why;
    notifyListeners();
  }

  void _wipeDue() => _wipe ??= const LockChecked('wipe');

  /// A lock is set (the app asks for a password): the switch in 设置.
  bool get on => switch (_status?.state) {
    'locked' || 'waiting' => true,
    _ => false,
  };

  /// This is a public computer: no remote passwords kept, nobody connects in, quitting wipes.
  bool get public {
    final s = _status;
    return s != null && (s.public || s.owner == 'public');
  }

  /// Whole seconds left of the current wait; 0 when there is none. Never more than the hub gave, whatever the clock does.
  int get waitLeft {
    final until = _waitUntil;
    if (until == null) return 0;
    final ms = until.difference(_clock.now()).inMilliseconds;
    if (ms <= 0) return 0;
    return math.min((ms / 1000).ceil(), _waitTotal);
  }

  /// How long the current wait was when it started, in seconds.
  int get waitTotal => _waitTotal;

  /// Asks the hub how the lock stands. A hub that does not answer leaves things as they were (unknown stays blocked).
  Future<void> refresh() async {
    final LockStatus s;
    try {
      s = await _hub.lockStatus();
    } on HubException {
      return;
    }
    _status = s;
    if (s.wipeNeeded) _wipeDue();
    if (s.state == 'none') {
      _firstRun = true;
    } else if (!_settingUp) {
      _firstRun =
          false; // set elsewhere meanwhile (`rapp lock set`): the lock screen asks for it
    }
    if (s.state == 'broken') _open = false;
    if (s.state == 'waiting') {
      _startWait(s.waitSecs);
    } else {
      _waitUntil = null;
    }
    notifyListeners();
  }

  /// A password check (or a face or fingerprint pass) is out with the hub, not answered yet.
  bool get checking => _checking != null;

  /// Checks [pin] with the hub. While one check is out, another submit gets that same answer and sends nothing.
  Future<LockChecked> submit(String pin) =>
      _checking ??= _check(pin).whenComplete(() => _checking = null);

  Future<LockChecked> _check(String pin) async =>
      _apply(await _hub.lockCheck(pin));

  /// Face or fingerprint passed: the hub opens it (or says no for a public device or with it off). Never a wrong try.
  Future<LockChecked> quickPassed() =>
      _checking ??= _quick().whenComplete(() => _checking = null);

  Future<LockChecked> _quick() async => _apply(await _hub.lockQuickPassed());

  LockChecked _apply(LockChecked r) {
    switch (r.result) {
      case 'open':
        _open = true;
        _waitUntil = null;
      case 'waiting':
        _startWait(r.waitSecs ?? 0);
      case 'wipe':
        _wipe = r;
      case 'broken' || 'not_allowed':
        unawaited(refresh());
    }
    notifyListeners();
    return r;
  }

  /// First setup (Task 6's `lock_setup`): [owner] is mine | public | skipped, [pin] null for skipped. The first-run
  /// screen stays up until [finishFirstRun], so it can still say something about the new password.
  Future<LockStatus> setup(String owner, String? pin) async {
    _settingUp = true;
    final LockStatus s;
    try {
      s = await _hub.lockSetup(owner, pin);
    } on HubException {
      _settingUp = false;
      rethrow;
    }
    _status = s;
    notifyListeners();
    return s;
  }

  /// The first-run screen is done: the lock just set is open (a skipped one never closes).
  void finishFirstRun() {
    _firstRun = false;
    _settingUp = false;
    _open = true;
    notifyListeners();
  }

  // ---- 设置. Each takes the password; a wrong one (or one during a wait) answers `ok` false and changes nothing.
  // Face or fingerprint never stands in for it.

  /// Sets a lock where there was none (「以后再说」 before), as your own, or as a public one where the public mark is (it
  /// only goes with the password); it is open, since 设置 is.
  Future<LockStatus> turnOn(String pin) async {
    final s = await _hub.lockSetup(public ? 'public' : 'mine', pin);
    _open = true;
    await refresh();
    return s;
  }

  /// Turns face or fingerprint on or off; needs the password.
  Future<LockDone> setQuick(bool on, String pin) =>
      _changed(_hub.lockQuick(on, pin));

  Future<LockDone> turnOff(String pin) => _changed(_hub.lockOff(pin));

  Future<LockDone> change(String oldPin, String newPin) =>
      _changed(_hub.lockChange(oldPin, newPin));

  /// [owner] is mine | public.
  Future<LockDone> setOwner(String owner, String pin) =>
      _changed(_hub.lockOwner(owner, pin));

  Future<LockDone> _changed(Future<LockDone> sent) async {
    final d = await sent;
    if (d.wipe) _wipeDue();
    await refresh();
    return d;
  }

  /// Locks now, if there is a lock that is open.
  void lockNow() {
    final state = _status?.state;
    if (!_open || (state != 'locked' && state != 'waiting')) return;
    _open = false;
    notifyListeners();
  }

  /// The app went away (background, minimised, the system locked or slept).
  void away() => _awayAt ??= _clock.now();

  /// The app is back: away as long as [LockStatus.lockAfterSecs] or longer locks it.
  void back() {
    final at = _awayAt;
    _awayAt = null;
    if (at != null) _lockIfPast(at);
  }

  /// Called every few seconds while the app runs: a wall clock that jumped past the timeout since the last tick (a
  /// sleep the app was not told about) locks too.
  void tick() {
    final last = _lastTick;
    _lastTick = _clock.now();
    if (last != null) _lockIfPast(last);
  }

  void _lockIfPast(DateTime since) {
    final secs = _status?.lockAfterSecs ?? 0;
    if (secs <= 0 || _clock.now().difference(since) < Duration(seconds: secs)) {
      return;
    }
    if (touch && public) {
      // A public phone or tablet away this long has been left: that is quitting, which wipes.
      _wipeDue();
      notifyListeners();
    } else {
      lockNow();
    }
  }

  void _startWait(int secs) {
    _waitTotal = secs;
    _waitUntil = secs > 0 ? _clock.now().add(Duration(seconds: secs)) : null;
  }
}
