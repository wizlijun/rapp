import 'package:clock/clock.dart';
import 'package:rapp/app_lock/app_lock.dart';
import 'package:rapp/hub_client.dart';

import '../fakes.dart';

/// A `lock` event as the hub writes it.
Map<String, dynamic> lockEvent(String state, {String? owner = 'mine', int after = 300, int wait = 0, bool public = false}) => {
      'event': 'lock',
      'state': state,
      'owner': ?owner,
      'fails': 0,
      'wait_secs': wait,
      'lock_after_secs': after,
      'quick': false,
      'public': public,
    };

/// A hub that answers `lock_status` and `lock_setup` at once and holds every `lock_check` until [answer].
class LockRig {
  LockRig({Map<String, dynamic>? status}) : status = status ?? lockEvent('locked') {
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
          this.status = lockEvent(owner == 'skipped' ? 'skipped' : 'locked', owner: owner, after: owner == 'public' ? 60 : 300);
          t.emit({...this.status, 'warn': ?setupWarn, 'req': m['req']});
      }
    };
  }

  final t = FakeTransport();
  late final hub = HubClient(t);
  Map<String, dynamic> status;
  final checks = <Map<String, dynamic>>[];
  final setups = <Map<String, dynamic>>[];
  String? setupWarn;
  String? setupError;
  var now = DateTime(2026, 12, 13, 9);

  AppLock lock({bool touch = false}) => AppLock(hub, touch: touch, clock: Clock(() => now));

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
