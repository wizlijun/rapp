import 'package:clock/clock.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/app_lock.dart';
import 'package:rapp/app_lock/lock_screen.dart';
import 'package:rapp/ui/native_cover.dart';
import 'package:rapp/ui/tokens.dart';

import '../ui/helpers.dart';
import 'lock_rig.dart';

/// The gate where the app puts it: above the Navigator, so no Overlay.
Widget _app(
  AppLock lock, {
  bool disableAnimations = false,
  VoidCallback? onForgot,
  VoidCallback? onWipe,
  VoidCallback? onInside,
}) => MaterialApp(
  theme: themeDataFor(RappTheme.matrix),
  builder: (context, nav) => MediaQuery(
    data: MediaQuery.of(context).copyWith(disableAnimations: disableAnimations),
    child: LockGate(
      lock: lock,
      onForgot: onForgot,
      onWipe: onWipe,
      child: nav!,
    ),
  ),
  home: Scaffold(
    body: Center(
      child: ElevatedButton(onPressed: onInside, child: const Text('里面的按钮')),
    ),
  ),
);

void _phone(WidgetTester tester) {
  tester.view.physicalSize = const Size(390 * 3, 844 * 3);
  tester.view.devicePixelRatio = 3;
  addTearDown(tester.view.reset);
}

/// The hub's answer lands while a frame is being made: the change shows in the frame after.
Future<void> _answered(WidgetTester tester) async {
  await tester.pump();
  await tester.pump();
}

final _dots = find.byKey(const ValueKey('lock-dot'));
final _field = find.byKey(const ValueKey('lock-field'));

Future<void> _type(WidgetTester tester, String s) async {
  for (final ch in s.split('')) {
    final key =
        LogicalKeyboardKey.findKeyByKeyId(ch.codeUnitAt(0)) ??
        LogicalKeyboardKey.keyA;
    await tester.sendKeyEvent(key, character: ch);
  }
}

Future<(LockRig, AppLock)> _locked(
  WidgetTester tester, {
  bool touch = false,
  Map<String, dynamic>? status,
  VoidCallback? onForgot,
  VoidCallback? onWipe,
  VoidCallback? onInside,
  bool disableAnimations = false,
}) async {
  final rig = LockRig(status: status);
  final lock = rig.lock(touch: touch);
  await lock.refresh();
  await tester.pumpWidget(
    _app(
      lock,
      onForgot: onForgot,
      onWipe: onWipe,
      onInside: onInside,
      disableAnimations: disableAnimations,
    ),
  );
  await tester.pump();
  return (rig, lock);
}

void main() {
  group('desktop', () {
    testWidgets(
      'no on-screen keys; typed characters and Enter check once; Backspace removes one',
      (tester) async {
        final (rig, _) = await _locked(tester);
        expect(find.text('输入密码'), findsOneWidget);
        expect(find.text('✓'), findsNothing);
        expect(find.text('ABC'), findsNothing);
        expect(find.text('1'), findsNothing);
        await _type(tester, 'ab1');
        await tester.pump();
        expect(_dots, findsNWidgets(3));
        await tester.sendKeyEvent(LogicalKeyboardKey.backspace);
        await tester.pump();
        expect(_dots, findsNWidgets(2));
        await _type(tester, 'z');
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
        expect(rig.checks.map((m) => m['pin']), ['abz']);
        rig.answer('wrong', left: 4);
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 500));
        expect(find.text('密码不对，再试一次'), findsOneWidget);
        expect(_dots, findsNothing);
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
        expect(
          rig.checks,
          hasLength(1),
          reason: 'nothing typed: nothing to check',
        );
      },
    );

    testWidgets(
      'the child under the lock takes no taps; after the right password it does',
      (tester) async {
        var taps = 0;
        final (rig, _) = await _locked(
          tester,
          onInside: () => taps++,
          disableAnimations: true,
        );
        await tester.tap(find.text('里面的按钮'), warnIfMissed: false);
        expect(taps, 0);
        await _type(tester, 'hunter22');
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
        rig.answer('open');
        await _answered(tester);
        await tester.tap(find.text('里面的按钮'));
        expect(taps, 1);
      },
    );
  });

  testWidgets(
    'AltGr (Ctrl+Alt on Windows) types its character; Ctrl and ⌘ shortcuts type nothing',
    (tester) async {
      final (rig, _) = await _locked(tester);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.altRight);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyQ, character: '@');
      await tester.sendKeyUpEvent(LogicalKeyboardKey.altRight);
      await tester.pump();
      expect(_dots, findsOneWidget);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyA, character: 'a');
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyV, character: 'v');
      await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
      await tester.pump();
      expect(_dots, findsOneWidget);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      expect(rig.checks.single['pin'], '@');
    },
  );

  testWidgets('screen readers do not read the locked app', (tester) async {
    final semantics = tester.ensureSemantics();
    final (rig, _) = await _locked(tester, disableAnimations: true);
    expect(find.bySemanticsLabel('里面的按钮'), findsNothing);
    await _type(tester, 'hunter22');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    rig.answer('open');
    await _answered(tester);
    expect(find.bySemanticsLabel('里面的按钮'), findsOneWidget);
    semantics.dispose();
  });

  testWidgets(
    'a lock set elsewhere while the first-run question is up: a refresh brings the lock screen',
    (tester) async {
      final (rig, lock) = await _locked(
        tester,
        status: lockEvent('none', owner: null, after: 0),
      );
      expect(find.text('这是谁的电脑？'), findsOneWidget);
      rig.status = lockEvent('locked');
      await lock.refresh();
      await tester.pump();
      expect(find.text('这是谁的电脑？'), findsNothing);
      expect(find.text('输入密码'), findsOneWidget);
    },
  );

  group('phone', () {
    testWidgets(
      'number pad first with ✓ and ABC; ABC brings the system keyboard and 123; a real key folds the pad; the field brings it back',
      (tester) async {
        _phone(tester);
        final (rig, _) = await _locked(tester, touch: true);
        expect(find.text('✓'), findsOneWidget);
        expect(find.text('ABC'), findsOneWidget);
        for (final d in ['1', '2', '3', '4']) {
          await tester.tap(find.text(d));
        }
        await tester.pump();
        expect(_dots, findsNWidgets(4));
        await tester.tap(find.text('✓'));
        await tester.pump();
        expect(rig.checks.single['pin'], '1234');
        rig.answer('wrong', left: 4);
        await tester.pump();

        await tester.tap(find.text('ABC'));
        await tester.pump();
        expect(find.text('123'), findsOneWidget);
        expect(find.text('✓'), findsNothing);
        expect(tester.testTextInput.isVisible, true);
        tester.testTextInput.enterText('ab');
        await tester.pump();
        expect(_dots, findsNWidgets(2));
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.pump();
        expect(rig.checks.last['pin'], 'ab');
        rig.answer('wrong', left: 3);
        await tester.pump();

        await tester.tap(find.text('123'));
        await tester.pump();
        expect(find.text('✓'), findsOneWidget);
        expect(tester.testTextInput.isVisible, false);

        await _type(tester, '7');
        await tester.pump();
        expect(
          find.text('✓'),
          findsNothing,
          reason: 'a real keyboard: the pad steps aside',
        );
        expect(_dots, findsOneWidget);
        await tester.tap(_field);
        await tester.pump();
        expect(find.text('✓'), findsOneWidget);
      },
    );
  });

  testWidgets(
    'waiting shows the seconds left; keys and Enter do nothing; at 0 it asks the hub again',
    (tester) async {
      _phone(tester);
      final (rig, lock) = await _locked(
        tester,
        touch: true,
        status: lockEvent('waiting', wait: 30),
      );
      expect(find.text('输错太多次，30 秒后再试'), findsOneWidget);
      await tester.tap(find.text('1'), warnIfMissed: false);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      expect(_dots, findsNothing);
      rig.now = rig.now.add(const Duration(seconds: 1));
      await tester.pump(const Duration(seconds: 1));
      expect(find.text('输错太多次，29 秒后再试'), findsOneWidget);
      await _type(tester, '12');
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      expect(rig.checks, isEmpty);
      rig.status = lockEvent('locked');
      rig.now = rig.now.add(const Duration(seconds: 29));
      await tester.pump(const Duration(seconds: 1));
      await tester.pump();
      expect(lock.status!.state, 'locked');
      expect(find.text('输入密码'), findsOneWidget);
    },
  );

  testWidgets('a desk computer ignores keys while waiting too', (tester) async {
    final (rig, _) = await _locked(
      tester,
      status: lockEvent('waiting', wait: 30),
    );
    await _type(tester, 'ab');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(_dots, findsNothing);
    expect(rig.checks, isEmpty);
  });

  testWidgets('broken offers only 清除本机数据', (tester) async {
    _phone(tester);
    var wipes = 0;
    await _locked(
      tester,
      touch: true,
      status: lockEvent('broken', owner: null),
      onWipe: () => wipes++,
    );
    expect(find.text('锁的记录读不出来了'), findsOneWidget);
    expect(find.text('忘了密码'), findsNothing);
    expect(find.text('✓'), findsNothing);
    expect(find.text('1'), findsNothing);
    await tester.tap(find.text('清除本机数据'));
    expect(wipes, 1);
  });

  testWidgets('忘了密码 always, 清除并退出 on a public computer', (tester) async {
    var forgot = 0, wipes = 0;
    await _locked(tester, onForgot: () => forgot++, onWipe: () => wipes++);
    expect(find.text('清除并退出'), findsNothing);
    await tester.tap(find.text('忘了密码'));
    await tester.pump();
    expect(forgot, 0); // it asks first (wipe_flow_test)
    await tester.tap(find.text('清除'));
    expect(forgot, 1);

    await _locked(
      tester,
      status: lockEvent('locked', owner: 'public', after: 60, public: true),
      onForgot: () => forgot++,
      onWipe: () => wipes++,
    );
    await tester.tap(find.text('清除并退出'));
    expect(wipes, 1);
  });

  group('a hub that does not answer', () {
    testWidgets('no status for 5 s: only 退出, and an answer brings it back', (
      tester,
    ) async {
      var quits = 0;
      final rig = LockRig();
      final lock = rig.lock();
      await tester.pumpWidget(
        MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          builder: (context, nav) =>
              LockGate(lock: lock, onQuit: () => quits++, child: nav!),
          home: const Scaffold(body: Text('里面')),
        ),
      );
      await tester.pump(const Duration(seconds: 4));
      expect(find.text(hubStuckText), findsNothing);
      await tester.pump(const Duration(seconds: 2));
      expect(find.text(hubStuckText), findsOneWidget);
      expect(find.text('输入密码'), findsNothing);
      await tester.tap(find.text('退出'));
      expect(quits, 1);
      expect(lock.blocked, true, reason: 'nothing opens');
      await lock.refresh();
      await tester.pump();
      expect(find.text(hubStuckText), findsNothing);
      expect(find.text('输入密码'), findsOneWidget);
    });

    testWidgets('a check out for 10 s: only 退出, until the hub answers', (
      tester,
    ) async {
      final (rig, lock) = await _locked(tester);
      await _type(tester, '9999');
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump(const Duration(seconds: 9));
      expect(find.text(hubStuckText), findsNothing);
      await tester.pump(const Duration(seconds: 2));
      expect(find.text(hubStuckText), findsOneWidget);
      expect(find.text('退出'), findsOneWidget);
      expect(lock.blocked, true);
      rig.answer('wrong', left: 4);
      await _answered(tester);
      expect(find.text(hubStuckText), findsNothing);
      expect(find.byKey(const ValueKey('pin')), findsOneWidget);
      expect(find.text('密码不对，再试一次'), findsOneWidget);
    });
  });

  group('first run', () {
    testWidgets(
      'a public device (its mark outlives the wipe) asks no question and sets up as public',
      (tester) async {
        final (rig, _) = await _locked(
          tester,
          status: lockEvent('none', owner: null, after: 0, public: true),
          disableAnimations: true,
        );
        expect(find.text('这是谁的电脑？'), findsNothing);
        expect(find.text('以后再说'), findsNothing);
        expect(find.text('设一个密码（4 到 20 个字符）'), findsOneWidget);
        for (var i = 0; i < 2; i++) {
          await _type(tester, '5678');
          await tester.sendKeyEvent(LogicalKeyboardKey.enter);
          await tester.pump();
        }
        await tester.pump();
        expect(rig.setups.single, containsPair('owner', 'public'));
      },
    );

    testWidgets('no device ID yet: says to wait a few seconds', (tester) async {
      final (rig, _) = await _locked(
        tester,
        status: lockEvent('none', owner: null, after: 0),
      );
      rig.setupError = '这台还没有设备 ID';
      await tester.tap(find.text('我自己的'));
      await tester.pump();
      for (var i = 0; i < 2; i++) {
        await _type(tester, '5678');
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
      }
      await _answered(tester);
      expect(find.text('这台还在准备，稍等几秒再试'), findsOneWidget);
      expect(find.text('这台还没有设备 ID'), findsNothing);
    });

    testWidgets(
      'asks whose computer; 以后再说 sets skipped and the lock never shows again',
      (tester) async {
        var taps = 0;
        final (rig, lock) = await _locked(
          tester,
          status: lockEvent('none', owner: null, after: 0),
          onInside: () => taps++,
          disableAnimations: true,
        );
        expect(find.text('这是谁的电脑？'), findsOneWidget);
        expect(find.text('我自己的'), findsOneWidget);
        expect(find.text('这不是我的电脑'), findsOneWidget);
        await tester.tap(find.text('以后再说'));
        await tester.pump();
        await tester.pump();
        expect(rig.setups.single, {
          'cmd': 'lock_setup',
          'owner': 'skipped',
          'req': anything,
        });
        expect(find.byType(LockScreen), findsNothing);
        await lock.refresh();
        await tester.pump();
        expect(find.byType(LockScreen), findsNothing);
        await tester.tap(find.text('里面的按钮'));
        expect(taps, 1);
      },
    );

    testWidgets('a touch device says 设备', (tester) async {
      _phone(tester);
      await _locked(
        tester,
        touch: true,
        status: lockEvent('none', owner: null, after: 0),
      );
      expect(find.text('这是谁的设备？'), findsOneWidget);
      expect(find.text('这不是我的设备'), findsOneWidget);
    });

    testWidgets(
      'a password twice: too short stays, a mismatch starts over, a match sets it and shows the hub\'s reminder',
      (tester) async {
        final (rig, lock) = await _locked(
          tester,
          status: lockEvent('none', owner: null, after: 0),
          disableAnimations: true,
        );
        rig.setupWarn = '这么短的密码容易被试出来';
        await tester.tap(find.text('这不是我的电脑'));
        await tester.pump();
        expect(find.text('设一个密码（4 到 20 个字符）'), findsOneWidget);
        await _type(tester, '123');
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
        expect(find.text('再输一遍'), findsNothing);
        await _type(tester, '1234');
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
        expect(find.text('再输一遍'), findsOneWidget);
        await _type(tester, '1235');
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
        expect(find.text('两次不一样，重新设'), findsOneWidget);
        for (var i = 0; i < 2; i++) {
          await _type(tester, '1234');
          await tester.sendKeyEvent(LogicalKeyboardKey.enter);
          await tester.pump();
        }
        await tester.pump();
        expect(rig.setups.single, {
          'cmd': 'lock_setup',
          'owner': 'public',
          'pin': '1234',
          'req': anything,
        });
        expect(find.text('这么短的密码容易被试出来'), findsOneWidget);
        expect(lock.blocked, true);
        await tester.tap(find.text('好'));
        await tester.pump();
        expect(lock.blocked, false);
        expect(find.byType(LockScreen), findsNothing);
      },
    );
  });

  group('unlock animation', () {
    Future<LockRig> open(
      WidgetTester tester, {
      required bool disableAnimations,
    }) async {
      final (rig, _) = await _locked(
        tester,
        disableAnimations: disableAnimations,
      );
      await _type(tester, 'hunter22');
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      rig.answer('open');
      await _answered(tester);
      return rig;
    }

    testWidgets('the doors part when animations are on', (tester) async {
      await open(tester, disableAnimations: false);
      expect(find.byKey(const ValueKey('lock-doors')), findsOneWidget);
      await tester.pump(const Duration(milliseconds: 1100));
      expect(find.byKey(const ValueKey('lock-doors')), findsNothing);
      expect(find.byType(LockScreen), findsNothing);
    });

    testWidgets('no animation at all when the system asks for less motion', (
      tester,
    ) async {
      await open(tester, disableAnimations: true);
      expect(
        unlockDuration(tester.element(find.byType(LockGate))),
        Duration.zero,
      );
      expect(find.byKey(const ValueKey('lock-doors')), findsNothing);
      expect(find.byType(LockScreen), findsNothing);
    });
  });

  testWidgets('wrap() hosts the lock screen alone too', (tester) async {
    final rig = LockRig();
    final lock = rig.lock();
    await lock.refresh();
    await tester.pumpWidget(
      wrap(
        SizedBox(width: 800, height: 600, child: LockScreen(lock: lock)),
        disableAnimations: true,
      ),
    );
    expect(find.text('输入密码'), findsOneWidget);
  });

  testWidgets('LockGate covers native views while blocked or counting down', (tester) async {
    bool? covered;
    final rig = LockRig(status: lockEvent('locked', after: 300, idle: 600));
    final lock = rig.lock(clock: clock);
    await lock.refresh();
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      builder: (context, nav) => LockGate(lock: lock, child: nav!),
      home: Builder(builder: (context) {
        covered = NativeCover.of(context);
        return const SizedBox();
      }),
    ));
    await tester.pump();
    expect(covered, isTrue, reason: 'locked');

    lock.submit('1234');
    await tester.pump();
    rig.answer('open');
    await _answered(tester);
    expect(lock.blocked, isFalse);
    expect(covered, isFalse, reason: 'open, no countdown');

    await tester.pump(const Duration(seconds: 580));
    expect(lock.idleNotice.value, isNotNull);
    expect(covered, isTrue, reason: 'counting down to the idle lock');

    lock.touched();
    await tester.pump();
    expect(lock.idleNotice.value, isNull);
    expect(covered, isFalse, reason: 'the countdown went');
    lock.dispose();
  });
}
