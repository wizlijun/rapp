import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/app_lock.dart';

import 'lock_rig.dart';

void main() {
  test(
    'blocked while unknown, unset, locked, waiting or broken; open after the right password; never when skipped',
    () async {
      final rig = LockRig();
      final lock = rig.lock();
      expect((lock.status, lock.blocked), (null, true));
      await lock.refresh();
      expect((lock.status!.state, lock.blocked), ('locked', true));

      final f = lock.submit('hunter22');
      await pumpEventQueue();
      rig.answer('open');
      expect((await f).open, true);
      expect(lock.blocked, false);

      for (final s in ['none', 'waiting', 'broken']) {
        rig.status = lockEvent(s, wait: s == 'waiting' ? 30 : 0);
        final l = rig.lock();
        await l.refresh();
        expect(l.blocked, true, reason: s);
        expect(l.firstRun, s == 'none', reason: s);
      }
      rig.status = lockEvent('skipped', owner: 'skipped');
      final skipped = rig.lock();
      await skipped.refresh();
      expect(skipped.blocked, false);
      skipped.lockNow();
      expect(skipped.blocked, false);
    },
  );

  test('a second submit before the answer sends no second check', () async {
    final rig = LockRig();
    final lock = rig.lock();
    await lock.refresh();
    final a = lock.submit('hunter22');
    final b = lock.submit('hunter22');
    await pumpEventQueue();
    expect(rig.checks, hasLength(1));
    rig.answer('wrong', left: 4);
    expect([(await a).result, (await b).result], ['wrong', 'wrong']);
    expect(lock.blocked, true);
    final c = lock.submit('hunter23');
    await pumpEventQueue();
    expect(rig.checks, hasLength(2));
    rig.answer('wrong', left: 3);
    await c;
  });

  Future<(LockRig, AppLock)> opened({int after = 300}) async {
    final rig = LockRig(
      status: lockEvent(
        'locked',
        owner: after == 60 ? 'public' : 'mine',
        after: after,
        public: after == 60,
      ),
    );
    final lock = rig.lock();
    await lock.refresh();
    final f = lock.submit('hunter22');
    await pumpEventQueue();
    rig.answer('open');
    await f;
    expect(lock.blocked, false);
    return (rig, lock);
  }

  test('away 299 s stays open, 300 s locks', () async {
    final (rig, lock) = await opened();
    lock.away();
    rig.now = rig.now.add(const Duration(seconds: 299));
    lock.back();
    expect(lock.blocked, false);
    lock.away();
    rig.now = rig.now.add(const Duration(seconds: 300));
    lock.back();
    expect(lock.blocked, true);
  });

  test('a public computer locks after 60 s away', () async {
    final (rig, lock) = await opened(after: 60);
    lock.away();
    rig.now = rig.now.add(const Duration(seconds: 59));
    lock.back();
    expect(lock.blocked, false);
    lock.away();
    rig.now = rig.now.add(const Duration(seconds: 60));
    lock.back();
    expect(lock.blocked, true);
  });

  test('the wall clock jumping past the timeout between ticks locks', () async {
    final (rig, lock) = await opened();
    lock.tick();
    rig.now = rig.now.add(const Duration(seconds: 10));
    lock.tick();
    expect(lock.blocked, false);
    rig.now = rig.now.add(const Duration(seconds: 300));
    lock.tick();
    expect(lock.blocked, true);
  });

  test('lockNow locks an open lock', () async {
    final (_, lock) = await opened();
    lock.lockNow();
    expect(lock.blocked, true);
  });

  test('a wait counts down from the hub\'s seconds and never grows', () async {
    final rig = LockRig();
    final lock = rig.lock();
    await lock.refresh();
    final f = lock.submit('bad');
    await pumpEventQueue();
    rig.answer('waiting', wait: 30);
    await f;
    expect(lock.waitLeft, 30);
    rig.now = rig.now.add(const Duration(seconds: 10));
    expect(lock.waitLeft, 20);
    rig.now = rig.now.subtract(const Duration(hours: 1));
    expect(lock.waitLeft, 30);
    rig.now = rig.now.add(const Duration(hours: 2));
    expect(lock.waitLeft, 0);
  });

  test(
    'the hub saying wipe is kept for the wipe flow and stays blocked',
    () async {
      final rig = LockRig(
        status: lockEvent('locked', owner: 'public', after: 60, public: true),
      );
      final lock = rig.lock();
      await lock.refresh();
      final f = lock.submit('bad');
      await pumpEventQueue();
      rig.answer('wipe');
      await f;
      expect(lock.wipe?.result, 'wipe');
      expect(lock.blocked, true);
    },
  );

  test(
    'a lock set elsewhere while the first-run question is up ends the question: the lock screen asks',
    () async {
      final rig = LockRig(status: lockEvent('none', owner: null, after: 0));
      final lock = rig.lock();
      await lock.refresh();
      expect(lock.firstRun, true);
      rig.status = lockEvent('locked');
      await lock.refresh();
      expect((lock.firstRun, lock.blocked), (false, true));
    },
  );

  test(
    'a refresh between setup and finishFirstRun keeps the first-run screen',
    () async {
      final rig = LockRig(status: lockEvent('none', owner: null, after: 0));
      final lock = rig.lock();
      await lock.refresh();
      await lock.setup('mine', 'hunter22');
      await lock.refresh();
      expect(lock.firstRun, true);
      lock.finishFirstRun();
      expect(lock.blocked, false);
    },
  );

  test(
    'first run: setup keeps the first-run screen until finishFirstRun, then opens',
    () async {
      final rig = LockRig(status: lockEvent('none', owner: null, after: 0));
      final lock = rig.lock();
      await lock.refresh();
      expect(lock.firstRun, true);
      final s = await lock.setup('mine', 'hunter22');
      expect(s.state, 'locked');
      expect((lock.firstRun, lock.blocked), (true, true));
      lock.finishFirstRun();
      expect((lock.firstRun, lock.blocked), (false, false));
      expect(rig.setups.single, {
        'cmd': 'lock_setup',
        'owner': 'mine',
        'pin': 'hunter22',
        'req': anything,
      });
    },
  );
}
