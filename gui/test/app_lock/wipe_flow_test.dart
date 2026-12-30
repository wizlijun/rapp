import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/lock_screen.dart';
import 'package:rapp/app_lock/wipe_flow.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/unlock.dart';

import 'lock_rig.dart';

/// Records [forgetAll] in [calls]; [fail] makes it throw like a keychain that said no.
class _Store extends UnlockStore {
  _Store(this.calls, {this.fail = false})
    : super(supported: true, memory: false);
  final List<String> calls;
  final bool fail;

  @override
  Future<void> forgetAll() async {
    calls.add('forgetAll');
    if (fail) throw StateError('keychain');
  }
}

void main() {
  group('takeWipeResult', () {
    late Directory dir;
    setUp(() => dir = Directory.systemTemp.createTempSync('wipe-result'));
    tearDown(() => dir.deleteSync(recursive: true));
    File result() =>
        File('${dir.path}${Platform.pathSeparator}wipe-result.json');

    test('none, or a finished one: nothing to say', () {
      expect(takeWipeResult(dir.path), isNull);
      result().writeAsStringSync('{"ok":true,"failures":[]}');
      expect(takeWipeResult(dir.path), isNull);
      expect(result().existsSync(), isFalse, reason: 'read once');
    });

    test('one that did not finish: what was left, said once', () {
      result().writeAsStringSync(
        '{"ok":false,"failures":["先退出 rApp 再清除","钥匙串没删掉"]}',
      );
      final left = takeWipeResult(dir.path);
      expect(left, ['先退出 rApp 再清除', '钥匙串没删掉']);
      expect(lastWipeText(left!), '上次没清完：先退出 rApp 再清除；钥匙串没删掉');
      expect(result().existsSync(), isFalse);
      expect(takeWipeResult(dir.path), isNull);
    });

    test('an unreadable one goes and says nothing', () {
      result().writeAsStringSync('{half');
      expect(takeWipeResult(dir.path), isNull);
      expect(result().existsSync(), isFalse);
    });
  });

  group('startWipe', () {
    test(
      'a computer: forgets the passwords, stops, hands over to rapp wipe --yes, then quits',
      () async {
        final calls = <String>[];
        await startWipe(
          unlock: _Store(calls),
          wipe: handOverWipe(
            cli: '/app/rapp-cli',
            stop: () async => calls.add('stop'),
            start: (exe, args) async =>
                calls.add('start $exe ${args.join(' ')}'),
            log: (_) => calls.add('log'),
          ),
          exit: () => calls.add('exit'),
        );
        expect(calls, [
          'forgetAll',
          'stop',
          'start /app/rapp-cli wipe --yes',
          'exit',
        ]);
      },
    );

    test(
      'a phone: forgets the passwords and the web data, the hub wipes, then the app ends',
      () async {
        final calls = <String>[];
        final rig = LockRig();
        await startWipe(
          unlock: _Store(calls),
          clearWebData: () async => calls.add('web'),
          wipe: () async {
            await rig.hub.wipe();
            calls.add('wiped');
          },
          exit: () => calls.add('exit'),
        );
        expect(calls, ['forgetAll', 'web', 'wiped', 'exit']);
        expect(rig.wipes, 1);
      },
    );

    test('a keychain that says no does not stop the wipe', () async {
      final calls = <String>[];
      final logged = <String>[];
      await startWipe(
        unlock: _Store(calls, fail: true),
        wipe: () async => calls.add('wipe'),
        exit: () => calls.add('exit'),
        log: logged.add,
      );
      expect(calls, ['forgetAll', 'wipe', 'exit']);
      expect(logged, hasLength(1));
    });

    test(
      'no rapp command: nothing stops, nothing starts, the app stays',
      () async {
        final calls = <String>[];
        await expectLater(
          startWipe(
            unlock: _Store(calls),
            wipe: handOverWipe(
              cli: null,
              stop: () async => calls.add('stop'),
              start: (_, _) async => calls.add('start'),
              log: calls.add,
            ),
            exit: () => calls.add('exit'),
          ),
          throwsA(isA<WipeError>()),
        );
        expect(calls, ['forgetAll']);
      },
    );

    test(
      'once stopped, a command that does not start is logged and the app still ends',
      () async {
        final calls = <String>[];
        await startWipe(
          unlock: _Store(calls),
          wipe: handOverWipe(
            cli: '/app/rapp-cli',
            stop: () async => calls.add('stop'),
            start: (_, _) async =>
                throw const ProcessException('/app/rapp-cli', [], 'denied'),
            log: (s) => calls.add('log'),
          ),
          exit: () => calls.add('exit'),
        );
        expect(calls, ['forgetAll', 'stop', 'log', 'exit']);
      },
    );

    test('wipeWhy: the words of a WipeError or a hub error', () {
      expect(wipeWhy(const WipeError('找不到')), '找不到');
      expect(wipeWhy(HubException('hub 不在')), 'hub 不在');
    });
  });

  test(
    'findWipeCli: rapp-cli beside the app, else a rapp that is not the app itself',
    () {
      expect(
        findWipeCli(
          '/b',
          'macos',
          self: '/b/rapp',
          exists: (p) => p == '/b/rapp-cli' || p == '/b/rapp',
        ),
        '/b/rapp-cli',
      );
      expect(
        findWipeCli(
          '/b',
          'linux',
          self: '/b/rapp-gui',
          exists: (p) => p == '/b/rapp',
        ),
        '/b/rapp',
      );
      expect(
        findWipeCli(
          '/b',
          'macos',
          self: '/b/rapp',
          exists: (p) => p == '/b/rapp',
        ),
        isNull,
      );
      expect(
        findWipeCli(
          r'C:\a',
          'windows',
          exists: (p) => p == r'C:\a\rapp-cli.exe',
        ),
        r'C:\a\rapp-cli.exe',
      );
    },
  );

  test(
    'closing the window: a public computer wipes, your own hides to the tray',
    () {
      final calls = <String>[];
      closeWindow(
        public: true,
        hide: () => calls.add('hide'),
        wipe: () async => calls.add('wipe'),
      );
      closeWindow(
        public: false,
        hide: () => calls.add('hide'),
        wipe: () async => calls.add('wipe'),
      );
      expect(calls, ['wipe', 'hide']);
    },
  );

  test(
    'closing the window with no tray to bring it back (linux-parity #3): it quits, as hiding would leave no way out',
    () {
      final calls = <String>[];
      closeWindow(
        public: false,
        hide: () => calls.add('hide'),
        wipe: () async => calls.add('wipe'),
        quit: () async => calls.add('quit'),
      );
      closeWindow(
        public: true,
        hide: () => calls.add('hide'),
        wipe: () async => calls.add('wipe'),
        quit: () async => calls.add('quit'),
      );
      expect(calls, ['quit', 'wipe']);
    },
  );

  test(
    'oneWipe: a call while one is out gets that one; a failure is told once; then it can try again',
    () async {
      var runs = 0;
      final failed = <Object>[];
      final wipe = oneWipe(() async {
        runs++;
        await Future<void>.delayed(Duration.zero);
        throw const WipeError('no');
      }, failed: failed.add);
      await Future.wait([wipe(), wipe()]);
      expect(runs, 1);
      expect(failed, hasLength(1));
      await wipe();
      expect(runs, 2);
    },
  );

  test(
    'a public device whose last run ended unwiped: the wipe is due at once, before anything opens',
    () async {
      final rig = LockRig(
        status: lockEvent(
          'locked',
          owner: 'public',
          after: 60,
          public: true,
          wipeNeeded: true,
        ),
      );
      final lock = rig.lock();
      await lock.refresh();
      expect(lock.wipe?.result, 'wipe');
      expect(lock.blocked, isTrue);
    },
  );

  testWidgets(
    'a wipe due or failed: no password field, only 清除本机数据, and why it failed',
    (tester) async {
      final rig = LockRig(
        status: lockEvent(
          'locked',
          owner: 'public',
          after: 60,
          public: true,
          wipeNeeded: true,
        ),
      );
      final lock = rig.lock();
      await lock.refresh();
      var wipes = 0;
      await tester.pumpWidget(
        MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          builder: (context, nav) =>
              LockGate(lock: lock, onWipe: () => wipes++, child: nav!),
          home: const SizedBox(),
        ),
      );
      await tester.pump();
      expect(find.byKey(const ValueKey('lock-field')), findsNothing);
      expect(find.text('正在清除…'), findsOneWidget);
      lock.wipeFailed('找不到 rapp 命令，没法清除');
      await tester.pump();
      expect(find.text('没清掉：找不到 rapp 命令，没法清除'), findsOneWidget);
      expect(find.byKey(const ValueKey('lock-field')), findsNothing);
      await tester.tap(find.text('清除本机数据'));
      expect(wipes, 1);
    },
  );

  test(
    'wipeWhenDue: once as the wipe falls due, at once when it already is',
    () async {
      final rig = LockRig(
        status: lockEvent('locked', owner: 'public', after: 60, public: true),
      );
      final lock = rig.lock();
      await lock.refresh();
      var wipes = 0;
      wipeWhenDue(lock, () async => wipes++);
      expect(wipes, 0);
      final checked = lock.submit('0000');
      await Future<void>.delayed(Duration.zero);
      rig.answer('wipe');
      await checked;
      expect(wipes, 1);
      await lock.refresh(); // more changes while due: no second run
      lock.wipeFailed('no');
      expect(wipes, 1);

      final due = LockRig(
        status: lockEvent(
          'locked',
          owner: 'public',
          after: 60,
          public: true,
          wipeNeeded: true,
        ),
      ).lock();
      await due.refresh();
      var early = 0;
      wipeWhenDue(due, () async => early++);
      expect(early, 1);
    },
  );

  group('a phone away', () {
    test(
      'a public one away a minute or more counts as quitting: the wipe is asked for',
      () async {
        final rig = LockRig(
          status: lockEvent('locked', owner: 'public', after: 60, public: true),
        );
        final lock = rig.lock(touch: true);
        await lock.refresh();
        lock.away();
        rig.now = rig.now.add(const Duration(seconds: 59));
        lock.back();
        expect(lock.wipe, isNull);
        lock.away();
        rig.now = rig.now.add(const Duration(seconds: 60));
        lock.back();
        expect(lock.wipe?.result, 'wipe');
        expect(lock.blocked, isTrue);
      },
    );

    test('your own one only locks; a public computer only locks too', () async {
      for (final (touch, owner, after) in [
        (true, 'mine', 300),
        (false, 'public', 60),
      ]) {
        final rig = LockRig(
          status: lockEvent(
            'locked',
            owner: owner,
            after: after,
            public: owner == 'public',
          ),
        );
        final lock = rig.lock(touch: touch);
        await lock.refresh();
        lock.away();
        rig.now = rig.now.add(Duration(seconds: after));
        lock.back();
        expect(lock.wipe, isNull, reason: '$owner touch=$touch');
        expect(lock.blocked, isTrue);
      }
    });
  });

  group('忘了密码 on the lock screen', () {
    Future<void> pump(WidgetTester tester, VoidCallback onForgot) async {
      final rig = LockRig();
      final lock = rig.lock();
      await lock.refresh();
      await tester.pumpWidget(
        MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          builder: (context, nav) =>
              LockGate(lock: lock, onForgot: onForgot, child: nav!),
          home: const SizedBox(),
        ),
      );
      await tester.pump();
    }

    testWidgets('asks first; 清除 wipes, 取消 goes back to the password', (
      tester,
    ) async {
      var forgot = 0;
      await pump(tester, () => forgot++);
      await tester.tap(find.text('忘了密码'));
      await tester.pump();
      expect(find.text(forgotWipeText), findsOneWidget);
      expect(forgot, 0);
      await tester.tap(find.text('取消'));
      await tester.pump();
      expect(find.text(forgotWipeText), findsNothing);
      expect(find.text('输入密码'), findsOneWidget);
      await tester.tap(find.text('忘了密码'));
      await tester.pump();
      await tester.tap(find.text('清除'));
      await tester.pump();
      expect(forgot, 1);
    });

    testWidgets('typing on the question does not reach a password field', (
      tester,
    ) async {
      await pump(tester, () {});
      await tester.tap(find.text('忘了密码'));
      await tester.pump();
      await tester.sendKeyEvent(LogicalKeyboardKey.keyA, character: 'a');
      await tester.pump();
      expect(find.byKey(const ValueKey('lock-dot')), findsNothing);
    });
  });
}
