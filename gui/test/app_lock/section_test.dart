import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/app_lock.dart';
import 'package:rapp/pages/app_lock_section.dart';
import 'package:rapp/pages/global_sections.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/settings_page.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/unlock.dart';

import 'lock_rig.dart';

Widget _app(Widget home, {AppLock? lock, Future<void> Function()? wipe}) =>
    MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      // The pin page's running frame stands still, so the tests can settle.
      builder: (context, nav) => MediaQuery(
        data: MediaQuery.of(context).copyWith(disableAnimations: true),
        child: lock == null
            ? nav!
            : AppLockScope(lock: lock, wipe: wipe ?? () async {}, child: nav!),
      ),
      home: Scaffold(body: SingleChildScrollView(child: home)),
    );

Future<void> _settle(WidgetTester tester) async {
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
  await _settle(tester);
}

bool _switchOn(WidgetTester tester) =>
    tester.widget<Switch>(find.byType(Switch)).value;

Future<(LockRig, AppLock)> _section(
  WidgetTester tester, {
  Map<String, dynamic>? status,
  Future<void> Function()? wipe,
}) async {
  final rig = LockRig(status: status);
  final lock = rig.lock();
  await lock.refresh();
  lock.finishFirstRun(); // open, as it is when 设置 can be reached
  await tester.pumpWidget(_app(const AppLockSection(), lock: lock, wipe: wipe));
  await tester.pump();
  return (rig, lock);
}

void main() {
  group('three places', () {
    testWidgets(
      '全局设置 (computers) has 应用锁 when the app has a lock, nothing without',
      (tester) async {
        final monitor = ServiceMonitor(readToken: () async => null);
        addTearDown(monitor.dispose);
        final rig = LockRig();
        final lock = rig.lock();
        await lock.refresh();
        Widget sections() => GlobalSections(
          platform: TargetPlatform.macOS,
          monitor: monitor,
          data: DataDir('/unused'),
        );
        await tester.pumpWidget(_app(sections(), lock: lock));
        await tester.pump();
        expect(find.text('应用锁'), findsOneWidget);
        await tester.pumpWidget(_app(sections()));
        await tester.pump();
        expect(find.text('应用锁'), findsNothing);
      },
    );

    testWidgets('the phone settings page has 应用锁', (tester) async {
      tester.view.physicalSize = const Size(390, 844);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final tmp = Directory.systemTemp.createTempSync('app_lock_section');
      addTearDown(() => tmp.deleteSync(recursive: true));
      final rig = LockRig();
      final lock = rig.lock(touch: true);
      await lock.refresh();
      final s = MainState(
        hub: rig.hub,
        data: DataDir(tmp.path),
        prefs: UiPrefs(),
      );
      final nav = PhoneNav(s);
      addTearDown(() {
        nav.dispose();
        s.dispose();
      });
      await tester.pumpWidget(
        MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          builder: (context, child) =>
              AppLockScope(lock: lock, wipe: () async {}, child: child!),
          home: Scaffold(
            body: SettingsPage(state: s, nav: nav),
          ),
        ),
      );
      await tester.pump();
      await tester.scrollUntilVisible(
        find.text('应用锁'),
        200,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text('应用锁'), findsOneWidget);
      expect(find.text('这是谁的设备'), findsOneWidget);
    });
  });

  testWidgets(
    'a wrong password leaves the switch as it was; the right one turns the lock off',
    (tester) async {
      final (rig, lock) = await _section(tester);
      expect(_switchOn(tester), isTrue);
      await tester.tap(find.byType(Switch));
      await _settle(tester);
      await _enter(tester, '9999');
      expect(find.text('密码不对，再试一次'), findsOneWidget);
      expect(rig.changes.single['cmd'], 'lock_off');
      await tester.tap(find.text('取消'));
      await _settle(tester);
      expect(_switchOn(tester), isTrue);
      expect(lock.on, isTrue);

      await tester.tap(find.byType(Switch));
      await _settle(tester);
      await _enter(tester, '1234');
      expect(find.text('输入密码'), findsNothing); // the page closed
      expect(_switchOn(tester), isFalse);
      expect(lock.blocked, isFalse);
      expect(find.text('改密码'), findsNothing);
    },
  );

  testWidgets(
    'turning it on asks for a new password twice and sets it as your own',
    (tester) async {
      final (rig, lock) = await _section(
        tester,
        status: lockEvent('skipped', owner: 'skipped', after: 0),
      );
      expect(_switchOn(tester), isFalse);
      await tester.tap(find.byType(Switch));
      await _settle(tester);
      await _enter(tester, '5678');
      expect(find.text('再输一遍'), findsWidgets);
      await _enter(tester, '5679');
      expect(find.text('两次不一样，再输一遍'), findsOneWidget);
      await _enter(tester, '5678');
      expect(rig.setups.single, containsPair('owner', 'mine'));
      expect(rig.setups.single, containsPair('pin', '5678'));
      expect(_switchOn(tester), isTrue);
      expect(lock.blocked, isFalse);
    },
  );

  testWidgets(
    'turning it on where the public mark is sets it up as public, not as your own',
    (tester) async {
      final (rig, _) = await _section(
        tester,
        status: lockEvent('skipped', owner: 'skipped', after: 0, public: true),
      );
      await tester.tap(find.byType(Switch));
      await _settle(tester);
      await _enter(tester, '5678');
      await _enter(tester, '5678');
      expect(rig.setups.single, containsPair('owner', 'public'));
    },
  );

  testWidgets('改密码: the old one, then the new one twice', (tester) async {
    final (rig, _) = await _section(tester);
    await tester.tap(find.text('改密码'));
    await _settle(tester);
    await _enter(tester, '1234');
    await _enter(tester, '4321');
    await _enter(tester, '4321');
    expect(rig.changes.single, containsPair('old', '1234'));
    expect(rig.changes.single, containsPair('new', '4321'));
    expect(rig.pin, '4321');
  });

  testWidgets(
    'your own computer has no 清除并退出; making it public asks the password and adds it',
    (tester) async {
      var wipes = 0;
      final (rig, lock) = await _section(tester, wipe: () async => wipes++);
      expect(find.text('清除并退出'), findsNothing);
      await tester.tap(find.text('这不是我的电脑'));
      await _settle(tester);
      await _enter(tester, '0000');
      expect(find.text('密码不对，再试一次'), findsOneWidget);
      await _enter(tester, '1234');
      expect(rig.changes.last, containsPair('owner', 'public'));
      expect(lock.public, isTrue);
      expect(find.text('清除并退出'), findsOneWidget);

      await tester.tap(find.text('清除并退出'));
      await _settle(tester);
      expect(find.byType(AlertDialog), findsOneWidget);
      await tester.tap(
        find.descendant(
          of: find.byType(AlertDialog),
          matching: find.text('清除并退出'),
        ),
      );
      await _settle(tester);
      expect(wipes, 1);
    },
  );

  testWidgets(
    'a wrong password in 设置 counts: the fifth on a public computer is the wipe',
    (tester) async {
      final (rig, lock) = await _section(
        tester,
        status: lockEvent('locked', owner: 'public', after: 60, public: true),
      );
      for (var i = 0; i < 5; i++) {
        await tester.tap(find.byType(Switch));
        await _settle(tester);
        await _enter(tester, '0000');
        if (i < 4) {
          await tester.tap(find.text('取消'));
          await _settle(tester);
        }
      }
      expect(rig.changes, hasLength(5));
      expect(lock.wipe?.result, 'wipe');
    },
  );

  testWidgets(
    'a public mark with the lock off still has 清除并退出, and a failed wipe is said',
    (tester) async {
      final (_, lock) = await _section(
        tester,
        status: lockEvent('skipped', owner: 'skipped', after: 0, public: true),
      );
      expect(_switchOn(tester), isFalse);
      expect(find.text('清除并退出'), findsOneWidget);
      expect(find.text('改密码'), findsNothing);
      lock.wipeFailed('找不到 rapp 命令，没法清除');
      await tester.pump();
      expect(find.text('没清掉：找不到 rapp 命令，没法清除'), findsOneWidget);
    },
  );

  group('a public computer keeps no remote passwords', () {
    const channel = MethodChannel('rapp/unlock');
    tearDown(
      () => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, null),
    );

    testWidgets(
      'marked public, the store forgets every one and the dialog has no 记住密码',
      (tester) async {
        final calls = <String>[];
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, (call) async {
              calls.add(call.method);
              return null;
            });
        final store = UnlockStore(supported: true, memory: false);
        await store.setPublic(true);
        await store.setPublic(true);
        expect(calls, ['forgetAll']);
        expect(store.supported, isFalse);
        await tester.pumpWidget(
          MaterialApp(
            theme: themeDataFor(RappTheme.matrix),
            home: Scaffold(
              body: UnlockDialog(store: store, device: 'm1'),
            ),
          ),
        );
        await tester.pump();
        expect(find.text('记住密码'), findsNothing);
        expect(find.text('连上时自动输入'), findsNothing);
        expect(calls, ['forgetAll']); // nothing read either
        await store.setPublic(false);
        expect(store.supported, isTrue);
      },
    );

    test('a memory store forgets its own', () async {
      final store = UnlockStore(supported: true, memory: true);
      await store.save('m1', 'pw', auto: true);
      await store.forgetAll();
      expect(await store.read('m1'), isNull);
    });
  });
}
