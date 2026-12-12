import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:local_auth/local_auth.dart';
import 'package:rapp/app_lock/app_lock.dart';
import 'package:rapp/app_lock/lock_screen.dart';
import 'package:rapp/app_lock/system_auth.dart';
import 'package:rapp/pages/app_lock_section.dart';
import 'package:rapp/ui/tokens.dart';

import 'lock_rig.dart';

class FakeAuth implements SystemAuth {
  FakeAuth({this.isAvailable = true, this.face = true, this.result = true});

  bool isAvailable, face, result;
  int asked = 0;

  @override
  Future<bool> available() async => isAvailable;

  @override
  Future<bool> hasFace() async => face;

  @override
  Future<bool> confirm(String reason) async {
    asked++;
    return result;
  }
}

Widget _gate(AppLock lock) => MaterialApp(
  theme: themeDataFor(RappTheme.matrix),
  builder: (context, nav) => MediaQuery(
    data: MediaQuery.of(context).copyWith(disableAnimations: true),
    child: LockGate(lock: lock, child: nav!),
  ),
  home: const Scaffold(body: Text('里面')),
);

Future<void> _pump(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 200));
  }
}

/// Types [s] into the focused password field and presses Enter.
Future<void> _enter(WidgetTester tester, String s) async {
  for (final ch in s.split('')) {
    await tester.sendKeyEvent(
      LogicalKeyboardKey.findKeyByKeyId(ch.codeUnitAt(0)) ??
          LogicalKeyboardKey.keyA,
      character: ch,
    );
  }
  await tester.sendKeyEvent(LogicalKeyboardKey.enter);
  await _pump(tester);
}

final _icon = find.byKey(const ValueKey('lock-quick'));

Map<String, dynamic> _locked({
  bool quick = true,
  String owner = 'mine',
  int wait = 0,
}) => {
  ...lockEvent(
    wait > 0 ? 'waiting' : 'locked',
    owner: owner,
    wait: wait,
    public: owner == 'public',
  ),
  'quick': quick,
};

class _Spy extends LocalAuthentication {
  bool? biometricOnly;

  @override
  Future<bool> authenticate({
    required String localizedReason,
    Iterable<Object?> authMessages = const <Object?>[],
    bool biometricOnly = false,
    bool sensitiveTransaction = true,
    bool persistAcrossBackgrounding = false,
  }) async {
    this.biometricOnly = biometricOnly;
    return true;
  }
}

void main() {
  test(
    'biometricOnly everywhere but Windows, where Hello throws on it',
    () async {
      for (final windows in [false, true]) {
        final spy = _Spy();
        expect(
          await LocalAuthSystemAuth(auth: spy, windows: windows).confirm('x'),
          isTrue,
        );
        expect(spy.biometricOnly, !windows);
      }
    },
  );

  test('the Linux one is never available', () async {
    const a = UnavailableSystemAuth();
    expect(await a.available(), isFalse);
    expect(await a.hasFace(), isFalse);
    expect(await a.confirm('x'), isFalse);
  });

  group('lock screen', () {
    testWidgets('asks the system by itself and opens on a yes', (tester) async {
      final rig = LockRig(status: _locked());
      final auth = FakeAuth();
      final lock = rig.lock(auth: auth);
      await lock.refresh();
      await tester.pumpWidget(_gate(lock));
      await _pump(tester);
      expect(auth.asked, 1);
      expect(rig.passes, 1);
      expect(lock.blocked, isFalse);
    });

    testWidgets(
      'a no leaves the password field and a way to retry; no wrong try, no hub call',
      (tester) async {
        final rig = LockRig(status: _locked());
        final auth = FakeAuth(result: false);
        final lock = rig.lock(auth: auth);
        await lock.refresh();
        await tester.pumpWidget(_gate(lock));
        await _pump(tester);
        expect(auth.asked, 1);
        expect(rig.passes, 0);
        expect(rig.checks, isEmpty);
        expect(lock.blocked, isTrue);
        expect(lock.status!.fails, 0);
        expect(_icon, findsOneWidget);
        auth.result = true;
        await tester.tap(_icon);
        await _pump(tester);
        expect(auth.asked, 2);
        expect(lock.blocked, isFalse);
      },
    );

    testWidgets(
      'not while waiting, not with it off, not on a public computer, no icon either',
      (tester) async {
        for (final status in [
          _locked(wait: 30),
          _locked(quick: false),
          _locked(owner: 'public'),
        ]) {
          final rig = LockRig(status: status);
          final auth = FakeAuth();
          final lock = rig.lock(auth: auth);
          await lock.refresh();
          await tester.pumpWidget(_gate(lock));
          await _pump(tester);
          expect(auth.asked, 0);
          expect(_icon, findsNothing);
          await tester.pumpWidget(const SizedBox());
        }
      },
    );

    testWidgets('a device without it shows no icon and asks nothing', (
      tester,
    ) async {
      final rig = LockRig(status: _locked());
      final auth = FakeAuth(isAvailable: false);
      final lock = rig.lock(auth: auth);
      await lock.refresh();
      await tester.pumpWidget(_gate(lock));
      await _pump(tester);
      expect(auth.asked, 0);
      expect(_icon, findsNothing);
    });
  });

  group('first run', () {
    Future<(LockRig, AppLock)> setUp(
      WidgetTester tester,
      FakeAuth auth, {
      String owner = '我自己的',
    }) async {
      final rig = LockRig(status: lockEvent('none', owner: null));
      final lock = rig.lock(auth: auth);
      await lock.refresh();
      await tester.pumpWidget(_gate(lock));
      await _pump(tester);
      await tester.tap(find.text(owner));
      await _pump(tester);
      return (rig, lock);
    }

    Future<void> typePin(WidgetTester tester) async {
      for (var i = 0; i < 2; i++) {
        await _enter(tester, '1234');
      }
    }

    testWidgets('asks once after the password; 好 turns it on', (tester) async {
      final (rig, lock) = await setUp(tester, FakeAuth());
      await typePin(tester);
      expect(find.text('以后用面容解锁？'), findsOneWidget);
      await tester.tap(find.text('好'));
      await _pump(tester);
      expect(rig.quicks.single['on'], true);
      expect(rig.quicks.single['pin'], '1234');
      expect(lock.firstRun, isFalse);
    });

    testWidgets('says 指纹 when there is no face; 不用 sets nothing', (
      tester,
    ) async {
      final (rig, lock) = await setUp(tester, FakeAuth(face: false));
      await typePin(tester);
      expect(find.text('以后用指纹解锁？'), findsOneWidget);
      await tester.tap(find.text('不用'));
      await _pump(tester);
      expect(rig.quicks, isEmpty);
      expect(lock.firstRun, isFalse);
    });

    testWidgets('not asked on a public computer or where the system has none', (
      tester,
    ) async {
      final (_, lock) = await setUp(tester, FakeAuth(), owner: '这不是我的电脑');
      await typePin(tester);
      expect(find.textContaining('解锁？'), findsNothing);
      expect(lock.firstRun, isFalse);
    });

    testWidgets('not asked where the system has none', (tester) async {
      final (_, lock) = await setUp(tester, FakeAuth(isAvailable: false));
      await typePin(tester);
      expect(find.textContaining('解锁？'), findsNothing);
      expect(lock.firstRun, isFalse);
    });
  });

  group('设置', () {
    Future<(LockRig, AppLock)> section(
      WidgetTester tester,
      FakeAuth auth, {
      bool quick = false,
      String owner = 'mine',
    }) async {
      final rig = LockRig(
        status: _locked(quick: quick, owner: owner),
      );
      final lock = rig.lock(auth: auth);
      await lock.refresh();
      lock.finishFirstRun();
      await tester.pumpWidget(
        MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          home: Scaffold(
            body: AppLockScope(
              lock: lock,
              wipe: () async {},
              child: const AppLockSection(),
            ),
          ),
        ),
      );
      await _pump(tester);
      return (rig, lock);
    }

    testWidgets('the row turns it on with the password', (tester) async {
      final (rig, lock) = await section(tester, FakeAuth());
      expect(find.text('用面容解锁'), findsOneWidget);
      await tester.tap(find.text('用面容解锁'));
      await _pump(tester);
      await _enter(tester, '1234');
      expect(rig.quicks.single['on'], true);
      expect(lock.status!.quick, isTrue);
    });

    testWidgets('no row without the hardware or on a public computer', (
      tester,
    ) async {
      await section(tester, FakeAuth(isAvailable: false));
      expect(find.textContaining('解锁'), findsNothing);
      await section(tester, FakeAuth(), owner: 'public');
      expect(find.text('用面容解锁'), findsNothing);
    });
  });
}
