// Task 8 of the app lock: locked, nothing in the app reaches a remote; when the app counts as away.
import 'dart:convert';
import 'dart:io';

import 'package:fake_async/fake_async.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/app_lock.dart';
import 'package:rapp/app_lock/away.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/voice_button.dart' show sendVoice, voiceBlocked;
import 'package:rapp/embed/voice_input.dart';
import 'package:rapp/embed/voice_key_gate.dart';
import 'package:rapp/embed/worker_session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/tray_menu.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/workspace_store.dart' show AppRef;

import '../embed/fake_session_link.dart';
import '../fakes.dart';
import '../ui/helpers.dart';
import 'lock_rig.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('gate_state_test'));
  tearDown(() => tmp.deleteSync(recursive: true));

  /// A MainState with [sessions] live app sessions on device 111: sid n is app 'a' × n.
  void env(
    void Function(FakeAsync a, FakeSessionPort port, MainState st) body, {
    int sessions = 1,
  }) {
    fakeAsync((a) {
      final t = FakeTransport();
      final port = FakeSessionPort();
      final st = MainState(
        hub: HubClient(t),
        data: DataDir(tmp.path),
        prefs: UiPrefs(),
        port: port,
      );
      t.onSend = (m) {
        if (m['cmd'] != 'open') return;
        final n = (m['app'] as String).length;
        t.emit({
          'event': 'opened',
          'sid': n,
          'id': m['id'],
          'app': m['app'],
          'path': 'lan',
          if (m['embed'] == true) ...{'port': 5000 + n, 'token': 'tk'},
          'req': m['req'],
        });
      };
      a.flushMicrotasks();
      for (var i = 1; i <= sessions; i++) {
        st.openOrSwitch('111', 'a' * i, i == 1 ? 'Calculator' : 'Notes');
        a.flushMicrotasks();
      }
      body(a, port, st);
    });
  }

  List<String> names(FakeSessionPort port, int from) => [
    for (final c in port.calls.skip(from)) c.$1,
  ];

  test(
    'locked: a session\'s own voice path takes nothing; the words wait in its draft',
    () {
      env((a, port, st) {
        var own = 0;
        st.voiceSends[1] = (t, v) {
          own++;
          return null;
        };
        st.setAppLocked(true);
        expect(
          sendVoice(
            state: st,
            session: st.remote[1]!,
            port: port,
            text: '密码 1234',
          ),
          voiceBlocked,
        );
        a.flushMicrotasks();
        expect(own, 0);
        expect(st.remote[1]!.composer.draftText, contains('密码 1234'));
        st.setAppLocked(false);
        expect(
          sendVoice(state: st, session: st.remote[1]!, port: port, text: '好'),
          isNull,
        );
        expect(own, 1);
      });
    },
  );

  test('the terminal port is locked and opened with the app port', () {
    fakeAsync((a) {
      final term = FakeTermSessionPort();
      final st = MainState(
        hub: HubClient(FakeTransport()),
        data: DataDir(tmp.path),
        prefs: UiPrefs(),
        port: FakeSessionPort(),
        termPort: term,
      );
      st.setAppLocked(true);
      st.setAppLocked(false);
      a.flushMicrotasks();
      expect(
        [
          for (final c in term.calls)
            if (c.$1 == 'set_locked') c.$2['locked'],
        ],
        [true, false],
      );
      st.dispose();
    });
  });

  test(
    'tray and Dock: while locked every item but 退出 only shows the window',
    () {
      env((a, port, st) {
        port.emit(const DetachedEvent(2, true));
        st.select('111/a');
        a.flushMicrotasks();
        var shown = 0, quits = 0;
        void click(String key) =>
            menuClick(st, key, show: () => shown++, quit: () => quits++);
        st.setAppLocked(true);
        final n = port.calls.length;
        final opens = st.entries.length;
        click('${sessionKeyPrefix}111/aa');
        click('${sessionKeyPrefix}111/a');
        click('${favKeyPrefix}111/x');
        click('show');
        a.flushMicrotasks();
        expect((shown, quits), (4, 0));
        expect(names(port, n), isNot(contains('raise_detached')));
        expect(names(port, n), isNot(contains('set_detached_hidden')));
        expect((st.currentKey, st.entries.length), ('111/a', opens));
        click('quit');
        expect(quits, 1);
        st.setAppLocked(false);
        click('${sessionKeyPrefix}111/aa');
        expect(
          port.calls.last.$1,
          'raise_detached',
          reason: 'open again: the tray raises it as before',
        );
      }, sessions: 2);
    },
  );

  group('MainState.setAppLocked', () {
    test(
      'locked: the picture lets go first, then nothing typed, pressed or said reaches any session',
      () {
        env((a, port, st) {
          st.select('111/a');
          st.focusPicture(1);
          expect(
            (port.calls.last.$1, port.calls.last.$2['sid']),
            ('picture_focus', 1),
          );
          final n = port.calls.length;
          st.setAppLocked(true);
          a.flushMicrotasks();
          final told = names(
            port,
            n,
          ).where((m) => m == 'picture_focus' || m == 'set_locked').toList();
          expect(told, [
            'picture_focus',
            'set_locked',
          ], reason: 'the keys leave the picture before the port locks');
          expect(port.calls.lastWhere((c) => c.$1 == 'picture_focus').$2, {
            'sid': null,
          });
          expect(port.calls.lastWhere((c) => c.$1 == 'set_locked').$2, {
            'locked': true,
          });
          expect(
            (
              st.appLocked,
              st.sendBlocked(1),
              st.sendBlocked(2),
              st.pictureFocused,
            ),
            (true, true, true, null),
          );

          // The picture cannot take the keys back while locked.
          final m = port.calls.length;
          st.focusPicture(1);
          expect(st.pictureFocused, isNull);
          expect(names(port, m), isNot(contains('picture_focus')));

          // Words (typed or said) stay in the draft; presses never go; releases still do.
          expect(
            sendVoice(
              state: st,
              session: st.remote[1]!,
              port: port,
              text: '密码 1234',
            ),
            voiceBlocked,
          );
          port.key(1, 0, 0);
          port.keyEvent(1, 56, 0, down: true);
          port.mouse(1, 0, 'down', 'left', 1, 1, 1);
          port.scroll(1, 0, 1, 1, 0, 3);
          port.clipPick(1, 4, true);
          port.unlock(1, 'secret');
          port.keyEvent(1, 56, 0, down: false);
          port.mouse(1, 0, 'up', 'left', 1, 1, 1);
          a.flushMicrotasks();
          expect(names(port, m), ['key_event', 'mouse']);
          expect(
            [
              port.calls[port.calls.length - 2].$2['down'],
              port.calls.last.$2['kind'],
            ],
            [false, 'up'],
          );

          st.setAppLocked(false);
          a.flushMicrotasks();
          expect(
            [port.calls.last.$1, port.calls.last.$2],
            [
              'set_locked',
              {'locked': false},
            ],
          );
          expect((st.sendBlocked(1), st.appLocked), (false, false));
          port.key(1, 0, 0);
          a.flushMicrotasks();
          expect(port.calls.last.$1, 'key');
        }, sessions: 2);
      },
    );

    test('the clipboard is as with the app out of front while locked', () {
      env((a, port, st) {
        st.select('111/a');
        a.flushMicrotasks();
        expect(port.clipboardCalls.last['sid'], 1);
        st.setAppLocked(true);
        a.flushMicrotasks();
        expect(port.clipboardCalls.last['sid'], isNull);
        st.setAppLocked(false);
        a.flushMicrotasks();
        expect(port.clipboardCalls.last['sid'], 1);
      });
    });

    group('detached windows', () {
      List<bool> hides(FakeSessionPort port, int sid) => [
        for (final c in port.calls)
          if (c.$1 == 'set_detached_hidden' && c.$2['sid'] == sid)
            c.$2['hidden'] as bool,
      ];

      test(
        'hide when it locks, stay hidden when raised, come back when it opens',
        () {
          env((a, port, st) {
            port.emit(const DetachedEvent(2, true));
            st.setAppLocked(true);
            expect(hides(port, 2), [true]);
            final n = port.calls.length;
            st.raiseIfDetached('111/aa');
            st.openOrSwitch('111', 'aa', 'Notes');
            a.flushMicrotasks();
            expect(names(port, n), isNot(contains('raise_detached')));
            expect(hides(port, 2), [true]);
            st.setAppLocked(false);
            expect(hides(port, 2), [true, false]);
          }, sessions: 2);
        },
      );

      test(
        'one the scope hid stays hidden when it opens; one detached while locked hides at once',
        () {
          env((a, port, st) {
            final p = st.createProject('P')!.id;
            st.addMember(p, const AppRef('111', 'a', 'Calculator'));
            st.addMember(p, const AppRef('111', 'aaa', 'Notes'));
            port.emit(const DetachedEvent(2, true));
            st.switchProject(p);
            expect(hides(port, 2), [true]);
            st.setAppLocked(true);
            expect(hides(port, 2), [true], reason: 'already hidden');
            port.emit(const DetachedEvent(3, true));
            expect(hides(port, 3), [
              true,
            ], reason: 'a window that comes out while locked hides');
            st.setAppLocked(false);
            expect(hides(port, 2), [true], reason: 'still outside the scope');
            expect(hides(port, 3), [true, false]);
          }, sessions: 3);
        },
      );
    });

    test('a voice input under way is cancelled when it locks', () async {
      const channel = MethodChannel('rapp/test-speech');
      final calls = <String>[];
      final messenger =
          TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
      messenger.setMockMethodCallHandler(channel, (c) async {
        calls.add(c.method);
        return c.method == 'start' ? 'ok' : null;
      });
      addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
      final voice = VoiceInput(channel: channel);
      final st = MainState(
        hub: HubClient(FakeTransport()),
        data: DataDir(tmp.path),
        prefs: UiPrefs(),
        voice: voice,
      );
      addTearDown(st.dispose);
      await voice.start();
      expect(voice.phase, isNot(VoicePhase.idle));
      st.setAppLocked(true);
      await pumpEventQueue();
      expect(voice.phase, VoicePhase.idle);
      expect(calls, contains('cancel'));
    });
  });

  group('WorkerSessionPort.setLocked', () {
    List<Map<String, dynamic>> keys(FakeLink link) => [
      for (final l in link.sent) jsonDecode(l) as Map<String, dynamic>,
    ].where((m) => m['cmd'] == 'key').toList();

    testWidgets(
      'a key held when it locks gets one release; then keys and detached windows send nothing',
      (t) async {
        final link = FakeLink();
        final host = _CaptureHost();
        final port = WorkerSessionPort(
          OneLink(link),
          host,
          framePresented: () async {},
        );
        await port.init();
        port.seedSessionForTest(3, link);
        bool route(KeyEvent e) => port.handleKeyEvent(3, e);
        HardwareKeyboard.instance.addHandler(route);
        addTearDown(() => HardwareKeyboard.instance.removeHandler(route));

        await t.sendKeyDownEvent(LogicalKeyboardKey.keyA);
        expect(keys(link).map((m) => m['down']), [true]);
        final code = keys(link).single['keyCode'];

        port.setLocked(true);
        await t.pump();
        expect(keys(link).map((m) => (m['keyCode'], m['down'])), [
          (code, true),
          (code, false),
        ]);

        await t.sendKeyUpEvent(LogicalKeyboardKey.keyA);
        await t.sendKeyEvent(LogicalKeyboardKey.keyB);
        expect(
          port.handleKeyEvent(
            3,
            const KeyDownEvent(
              physicalKey: PhysicalKeyboardKey.keyC,
              logicalKey: LogicalKeyboardKey.keyC,
              character: 'c',
              timeStamp: Duration.zero,
            ),
          ),
          false,
        );
        // A detached window's own input: a press and a drop stay; a release goes.
        await host.native!(
          const MethodCall('mouse', {
            'sid': 3,
            'window': 1,
            'kind': 'down',
            'button': 'left',
            'x': 1.0,
            'y': 1.0,
            'clicks': 1,
          }),
        );
        await host.native!(
          const MethodCall('key', {
            'sid': 3,
            'keyCode': 0,
            'modifiers': 0,
            'down': true,
          }),
        );
        await host.native!(
          const MethodCall('drop_files', {
            'sid': 3,
            'files': ['/tmp/x'],
          }),
        );
        await host.native!(
          const MethodCall('key', {
            'sid': 3,
            'keyCode': 0,
            'modifiers': 0,
            'down': false,
          }),
        );
        final sent = [
          for (final l in link.sent) jsonDecode(l) as Map<String, dynamic>,
        ];
        expect(sent.where((m) => m['cmd'] == 'mouse'), isEmpty);
        expect(keys(link).map((m) => (m['keyCode'], m['down'])), [
          (code, true),
          (code, false),
          (0, false),
        ]);
        port.dispose();
      },
    );

    testWidgets('a voice hold on the hotkey is interrupted when it locks', (
      t,
    ) async {
      final link = FakeLink();
      final port = WorkerSessionPort(
        OneLink(link),
        FakeHost(),
        framePresented: () async {},
      );
      port.seedSessionForTest(3, link);
      final phases = <VoiceKeyPhase>[];
      final sub = (await t.runAsync(
        () async => port.events
            .where((e) => e is VoiceKeyEvent)
            .listen((e) => phases.add((e as VoiceKeyEvent).phase)),
      ))!;
      bool route(KeyEvent e) => port.handleKeyEvent(3, e);
      HardwareKeyboard.instance.addHandler(route);
      addTearDown(() => HardwareKeyboard.instance.removeHandler(route));
      await port.invoke('picture_focus', {'sid': 3, 'voice': true});
      await t.sendKeyDownEvent(LogicalKeyboardKey.altRight);
      await t.pump(const Duration(milliseconds: 301));
      expect(phases, [VoiceKeyPhase.start]);
      port.setLocked(true);
      await t.pump();
      expect(phases, [VoiceKeyPhase.start, VoiceKeyPhase.interrupt]);
      await t.sendKeyUpEvent(LogicalKeyboardKey.altRight);
      await t.runAsync(sub.cancel);
      port.dispose();
    });
  });

  group('AwayWatch', () {
    Future<(LockRig, AppLock)> opened() async {
      final rig = LockRig();
      final lock = rig.lock();
      await lock.refresh();
      final f = lock.submit('hunter22');
      await pumpEventQueue();
      rig.answer('open');
      await f;
      return (rig, lock);
    }

    test(
      'minimised 300 s locks on the way back, 299 s does not; away runs from the first reason to the last',
      () async {
        final (rig, lock) = await opened();
        final away = AwayWatch(lock);
        addTearDown(away.dispose);
        away.set('window', true);
        rig.now = rig.now.add(const Duration(seconds: 299));
        away.set('window', false);
        expect(lock.blocked, false);

        away.set('window', true);
        rig.now = rig.now.add(const Duration(seconds: 200));
        away.set('screen', true);
        away.set('window', false);
        rig.now = rig.now.add(const Duration(seconds: 100));
        expect(lock.blocked, false, reason: 'the screen is still locked');
        away.set('screen', false);
        expect(lock.blocked, true);
      },
    );

    test(
      'the runner\'s away calls and the phone\'s background count',
      () async {
        final (rig, lock) = await opened();
        final away = AwayWatch(lock)..listen();
        addTearDown(away.dispose);
        Future<void> call(String why, bool on) =>
            TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
                .handlePlatformMessage(
                  'rapp/system_lock',
                  const StandardMethodCodec().encodeMethodCall(
                    MethodCall('away', {'why': why, 'on': on}),
                  ),
                  (_) {},
                );
        await call('sleep', true);
        rig.now = rig.now.add(const Duration(seconds: 300));
        await call('sleep', false);
        expect(lock.blocked, true);

        final (rig2, lock2) = await opened();
        final phone = AwayWatch(lock2);
        addTearDown(phone.dispose);
        phone.lifecycle(AppLifecycleState.inactive);
        rig2.now = rig2.now.add(const Duration(seconds: 400));
        phone.lifecycle(AppLifecycleState.resumed);
        expect(lock2.blocked, false, reason: 'inactive is not away');
        phone.lifecycle(AppLifecycleState.inactive);
        phone.lifecycle(AppLifecycleState.hidden);
        phone.lifecycle(AppLifecycleState.paused);
        rig2.now = rig2.now.add(const Duration(seconds: 300));
        phone.lifecycle(AppLifecycleState.hidden);
        phone.lifecycle(AppLifecycleState.inactive);
        expect(lock2.blocked, true);
      },
    );

    testWidgets(
      'every 10 s: the wall clock, and the hub asked again while it has not answered',
      (t) async {
        final rig = LockRig();
        var answer = false;
        final hubAnswer = rig.t.onSend!;
        rig.t.onSend = (m) {
          if (answer || m['cmd'] != 'lock_status') hubAnswer(m);
        };
        final lock = rig.lock();
        final away = AwayWatch(lock);
        int asked() =>
            rig.t.sent.where((m) => m['cmd'] == 'lock_status').length;
        await t.pump(const Duration(seconds: 10));
        expect(asked(), 1);
        answer = true;
        await t.pump(const Duration(seconds: 10));
        expect((asked(), lock.status?.state), (2, 'locked'));
        await t.pump(const Duration(seconds: 10));
        expect(asked(), 2, reason: 'answered: not asked again');
        away.dispose();
      },
    );
  });

  group('AwayCover', () {
    Future<AppLock> lockOf({
      required bool touch,
      String state = 'locked',
    }) async {
      final rig = LockRig(
        status: lockEvent(
          state,
          owner: state == 'skipped' ? 'skipped' : 'mine',
        ),
      );
      final lock = rig.lock(touch: touch);
      await lock.refresh();
      return lock;
    }

    Finder cover() => find.byKey(const ValueKey('away-cover'));

    testWidgets('a phone out of front is covered; back in front it is not', (
      t,
    ) async {
      final lock = (await t.runAsync(() => lockOf(touch: true)))!;
      await t.pumpWidget(
        wrap(AwayCover(lock: lock, child: const Text('远端画面'))),
      );
      expect(cover(), findsNothing);
      t.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await t.pump();
      expect(cover(), findsOneWidget);
      t.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await t.pump();
      expect(cover(), findsNothing);
    });

    testWidgets('a computer, or a phone without a lock, is never covered', (
      t,
    ) async {
      for (final lock in [
        (await t.runAsync(() => lockOf(touch: false)))!,
        (await t.runAsync(() => lockOf(touch: true, state: 'skipped')))!,
      ]) {
        await t.pumpWidget(
          wrap(AwayCover(lock: lock, child: const Text('远端画面'))),
        );
        t.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
        await t.pump();
        expect(cover(), findsNothing);
        t.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
        await t.pump();
      }
    });
  });
}

/// A host that hands the test the port's handler for its native windows' calls.
class _CaptureHost extends FakeHost {
  Future<Object?> Function(MethodCall call)? native;

  @override
  Future<void> init(
    Future<Object?> Function(MethodCall call) onDetachCall,
  ) async {
    native = onDetachCall;
  }
}
