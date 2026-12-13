import 'package:clock/clock.dart';
import 'package:fake_async/fake_async.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/app_lock.dart';
import 'package:rapp/app_lock/idle.dart';
import 'package:rapp/app_lock/lock_screen.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/user_input.dart';

import 'lock_rig.dart';

const _s = Duration(seconds: 1);

/// A lock as the hub says it: mine (300 s away, 600 s idle), public (60, 180) or skipped.
Map<String, dynamic> _status(String owner) => switch (owner) {
  'public' => lockEvent('locked', owner: 'public', after: 60, idle: 180, public: true),
  'skipped' => lockEvent('skipped', owner: 'skipped', after: 0),
  _ => lockEvent('locked', after: 300, idle: 600),
};

/// Inside fake async: a lock that is open (or skipped), on the zone's clock.
AppLock _open(FakeAsync a, String owner, {bool touch = false}) {
  final rig = LockRig(status: _status(owner));
  final lock = rig.lock(touch: touch, clock: clock);
  lock.refresh();
  a.flushMicrotasks();
  if (owner != 'skipped') {
    lock.submit('1234');
    a.flushMicrotasks();
    rig.answer('open');
    a.flushMicrotasks();
  }
  expect(lock.blocked, false);
  return lock;
}

void main() {
  test('mine: nothing at 569 s, the countdown at 570 s, locked at 600 s', () {
    fakeAsync((a) {
      final lock = _open(a, 'mine');
      a.elapse(const Duration(seconds: 569));
      expect(lock.idleNotice.value, null);
      a.elapse(_s);
      expect(lock.idleNotice.value, 30);
      a.elapse(_s);
      expect(lock.idleNotice.value, 29);
      a.elapse(const Duration(seconds: 28));
      expect((lock.idleNotice.value, lock.blocked), (1, false));
      a.elapse(_s);
      expect((lock.idleNotice.value, lock.blocked), (null, true));
      expect(lock.wipe, null);
      // Locked, the count is over: nothing more comes up.
      a.elapse(const Duration(hours: 1));
      expect(lock.idleNotice.value, null);
    });
  });

  test('input during the countdown takes it away and the count starts again', () {
    fakeAsync((a) {
      final lock = _open(a, 'mine');
      a.elapse(const Duration(seconds: 575));
      expect(lock.idleNotice.value, 25);
      lock.touched();
      expect(lock.idleNotice.value, null);
      a.elapse(const Duration(seconds: 569));
      expect((lock.idleNotice.value, lock.blocked), (null, false));
      a.elapse(_s);
      expect(lock.idleNotice.value, 30);
      a.elapse(const Duration(seconds: 30));
      expect(lock.blocked, true);
    });
  });

  test('input before the countdown moves it back', () {
    fakeAsync((a) {
      final lock = _open(a, 'mine');
      a.elapse(const Duration(seconds: 300));
      lock.touched();
      a.elapse(const Duration(seconds: 569));
      expect(lock.idleNotice.value, null);
      a.elapse(_s);
      expect(lock.idleNotice.value, 30);
    });
  });

  test('public: the countdown at 150 s, locked at 180 s', () {
    fakeAsync((a) {
      final lock = _open(a, 'public');
      a.elapse(const Duration(seconds: 149));
      expect(lock.idleNotice.value, null);
      a.elapse(_s);
      expect(lock.idleNotice.value, 30);
      a.elapse(const Duration(seconds: 29));
      expect(lock.blocked, false);
      a.elapse(_s);
      expect(lock.blocked, true);
    });
  });

  test('a public phone left idle locks and does not wipe', () {
    fakeAsync((a) {
      final lock = _open(a, 'public', touch: true);
      a.elapse(const Duration(seconds: 180));
      expect((lock.blocked, lock.wipe), (true, null));
    });
  });

  test('no lock (以后再说): never', () {
    fakeAsync((a) {
      final lock = _open(a, 'skipped');
      a.elapse(const Duration(hours: 2));
      expect((lock.idleNotice.value, lock.blocked), (null, false));
    });
  });

  test('away stops the count, the away rules stay, and coming back starts it again', () {
    fakeAsync((a) {
      final lock = _open(a, 'mine');
      a.elapse(const Duration(seconds: 580));
      expect(lock.idleNotice.value, 20);
      lock.away();
      expect(lock.idleNotice.value, null);
      a.elapse(const Duration(seconds: 299));
      lock.back();
      expect(lock.blocked, false, reason: '299 s away is under the 300 s rule; idle did not run meanwhile');
      a.elapse(const Duration(seconds: 569));
      expect(lock.idleNotice.value, null);
      a.elapse(_s);
      expect(lock.idleNotice.value, 30);
      lock.away();
      a.elapse(const Duration(seconds: 300));
      lock.back();
      expect(lock.blocked, true, reason: 'away 300 s locks as before');
    });
  });

  test('locked by hand: the count stops; opened again it starts from then', () {
    fakeAsync((a) {
      final rig = LockRig(status: _status('mine'));
      final lock = rig.lock(clock: clock);
      lock.refresh();
      a.flushMicrotasks();
      a.elapse(const Duration(seconds: 900));
      expect(lock.idleNotice.value, null, reason: 'the lock screen itself is not counted');
      lock.submit('1234');
      a.flushMicrotasks();
      rig.answer('open');
      a.flushMicrotasks();
      a.elapse(const Duration(seconds: 100));
      lock.lockNow();
      a.elapse(const Duration(seconds: 600));
      expect(lock.idleNotice.value, null);
      lock.submit('1234');
      a.flushMicrotasks();
      rig.answer('open');
      a.flushMicrotasks();
      a.elapse(const Duration(seconds: 569));
      expect((lock.idleNotice.value, lock.blocked), (null, false));
      a.elapse(_s);
      expect(lock.idleNotice.value, 30);
    });
  });

  testWidgets('the notice dims the app, lets a tap through, and input from anywhere takes it away', (tester) async {
    final rig = LockRig(status: _status('mine'));
    final lock = rig.lock(clock: clock);
    var taps = 0;
    await tester.pumpWidget(
      MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        builder: (_, child) => LockGate(lock: lock, child: child!),
        home: Scaffold(
          body: Center(child: TextButton(onPressed: () => taps++, child: const Text('beneath'))),
        ),
      ),
    );
    await lock.refresh();
    final f = lock.submit('1234');
    await tester.pump();
    rig.answer('open');
    await f;
    await tester.pump();

    final said = tester.ensureSemantics();
    await tester.pump(const Duration(seconds: 570));
    expect(find.text(idleNoticeText(30)), findsOneWidget);
    expect(find.bySemanticsLabel(idleNoticeText(30)), findsOneWidget);
    await tester.pump(_s);
    expect(find.text(idleNoticeText(29)), findsOneWidget);
    // Said once: what a screen reader has stays the same while the number counts down.
    expect(find.bySemanticsLabel(idleNoticeText(30)), findsOneWidget);
    expect(find.bySemanticsLabel(idleNoticeText(29)), findsNothing);
    said.dispose();

    // Only to look at: the tap reaches the button beneath, the notice stays (nothing listens yet).
    await tester.tap(find.text('beneath'));
    await tester.pump();
    expect(taps, 1);
    expect(find.byKey(const ValueKey('idle-notice')), findsOneWidget);

    final unwatch = watchInput(lock);
    addTearDown(unwatch);
    await tester.tap(find.text('beneath'));
    await tester.pump();
    expect(taps, 2);
    expect(find.byKey(const ValueKey('idle-notice')), findsNothing);

    // A key counts; a mouse moving over the app counts.
    await tester.pump(const Duration(seconds: 575));
    expect(find.byKey(const ValueKey('idle-notice')), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyA);
    await tester.pump();
    expect(find.byKey(const ValueKey('idle-notice')), findsNothing);
    await tester.pump(const Duration(seconds: 575));
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: const Offset(10, 10));
    await mouse.moveTo(const Offset(20, 20));
    await tester.pump();
    expect(find.byKey(const ValueKey('idle-notice')), findsNothing);
    await mouse.removePointer();

    // What a runner or a native window reports counts too.
    await tester.pump(const Duration(seconds: 575));
    expect(find.byKey(const ValueKey('idle-notice')), findsOneWidget);
    userInput();
    await tester.pump();
    expect(find.byKey(const ValueKey('idle-notice')), findsNothing);

    // Nobody: it locks, and the lock screen is up.
    await tester.pump(const Duration(seconds: 600));
    expect(lock.blocked, true);
    expect(find.byKey(const ValueKey('idle-notice')), findsNothing);
    unwatch();
    expect(onUserInput, null);
  });
}
