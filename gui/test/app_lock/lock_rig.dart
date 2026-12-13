import 'package:clock/clock.dart';
import 'package:rapp/app_lock/app_lock.dart';
import 'package:rapp/app_lock/system_auth.dart';
import 'package:rapp/hub_client.dart';

import '../fakes.dart';

/// A `lock` event as the hub writes it. [idle] is 0 unless a test is about the idle lock: its timer would outlive
/// the widget tests that never close the lock.
Map<String, dynamic> lockEvent(
  String state, {
  String? owner = 'mine',
  int after = 300,
  int idle = 0,
  int wait = 0,
  bool public = false,
  bool wipeNeeded = false,
}) => {
  'event': 'lock',
  'state': state,
  'owner': ?owner,
  'fails': 0,
  'wait_secs': wait,
  'lock_after_secs': after,
  'idle_after_secs': idle,
  'quick': false,
  'public': public,
  'wipe_needed': wipeNeeded,
};

/// A hub that answers `lock_status`, `lock_setup`, the settings' changes (`lock_off`, `lock_change`, `lock_owner`: [pin]
/// is the password) and `wipe` at once, and holds every `lock_check` until [answer].
class LockRig {
  LockRig({Map<String, dynamic>? status})
    : status = status ?? lockEvent('locked') {
    t.onSend = (m) {
      switch (m['cmd']) {
        case 'lock_status':
          t.emit({...this.status, 'req': m['req']});
        case 'lock_check':
          checks.add(m);
        case 'lock_setup':
          setups.add(m);
          if (setupError case final e?) {
            t.emit({'event': 'error', 'error': e, 'req': m['req']});
            return;
          }
          final owner = m['owner'] as String;
          this.status = lockEvent(
            owner == 'skipped' ? 'skipped' : 'locked',
            owner: owner,
            after: owner == 'public' ? 60 : 300,
          );
          t.emit({...this.status, 'warn': ?setupWarn, 'req': m['req']});
        case 'lock_off' || 'lock_change' || 'lock_owner':
          changes.add(m);
          final ok = (m['pin'] ?? m['old']) == pin;
          // A wrong one counts as on the lock screen; the fifth on a public device is the wipe.
          wrong = ok ? 0 : wrong + 1;
          final wipe = !ok && this.status['owner'] == 'public' && wrong >= 5;
          if (ok) {
            switch (m['cmd']) {
              case 'lock_off':
                this.status = lockEvent('skipped', owner: 'skipped', after: 0);
              case 'lock_change':
                pin = m['new'] as String;
              case 'lock_owner':
                final owner = m['owner'] as String;
                this.status = lockEvent(
                  'locked',
                  owner: owner,
                  after: owner == 'public' ? 60 : 300,
                  public: owner == 'public',
                );
            }
          }
          t.emit({
            'event': 'lock_done',
            'ok': ok,
            'wipe': wipe,
            'status': this.status,
            'req': m['req'],
          });
        case 'lock_quick':
          quicks.add(m);
          final ok = m['pin'] == pin;
          if (ok) this.status = {...this.status, 'quick': m['on']};
          t.emit({
            'event': 'lock_done',
            'ok': ok,
            'wipe': false,
            'status': this.status,
            'req': m['req'],
          });
        case 'lock_quick_passed':
          passes++;
          t.emit({
            'event': 'lock_checked',
            'result': 'open',
            'wiped': false,
            'req': m['req'],
          });
        case 'wipe':
          wipes++;
          t.emit({'event': 'wiped', 'failed': <String>[], 'req': m['req']});
      }
    };
  }

  final t = FakeTransport();
  late final hub = HubClient(t);
  Map<String, dynamic> status;
  final checks = <Map<String, dynamic>>[];
  final setups = <Map<String, dynamic>>[];
  final changes = <Map<String, dynamic>>[];
  final quicks = <Map<String, dynamic>>[];
  var passes = 0;
  String pin = '1234';
  var wrong = 0;
  var wipes = 0;
  String? setupWarn;
  String? setupError;
  var now = DateTime(2026, 12, 13, 9);

  /// [clock]: the test's own (fake async's), for the idle count's timers; else [now].
  AppLock lock({bool touch = false, SystemAuth? auth, Clock? clock}) => AppLock(
    hub,
    touch: touch,
    clock: clock ?? Clock(() => now),
    auth: auth ?? const UnavailableSystemAuth(),
  );

  /// Answers the last `lock_check`.
  void answer(String result, {int? left, int? wait}) => t.emit({
    'event': 'lock_checked',
    'result': result,
    'left': ?left,
    'wait_secs': ?wait,
    'wiped': false,
    'req': checks.last['req'],
  });
}
