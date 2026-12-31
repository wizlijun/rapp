import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/chat/chat_l10n_zh.dart';
import 'package:rapp/roundtable/knights_window.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('where the round table is looked for (rt-mac-pack §4.1)', () {
    test('macOS: the one inside rapp.app first (it updates with rApp, rt-update), then copies put in by hand', () {
      expect(knightsCandidates(os: 'macos', exe: '/Applications/rapp.app/Contents/MacOS/rapp', home: '/Users/x'), [
        '/Applications/rapp.app/Contents/Helpers/rapp-roundtable.app',
        '/Users/x/Applications/rapp-roundtable.app',
        '/Applications/rapp-roundtable.app',
      ]);
    });

    test('macOS outside an app (flutter run from a build folder) has no carried copy', () {
      expect(knightsCandidates(os: 'macos', exe: '/tmp/rapp', home: null), ['/Applications/rapp-roundtable.app']);
      expect(macAppOf('/x/rapp.app/Contents/MacOS/rapp'), '/x/rapp.app');
      expect(macAppOf('/x/Contents/MacOS/rapp'), isNull);
    });

    test('Windows and Linux: roundtable/ beside rapp', () {
      expect(knightsCandidates(os: 'windows', exe: r'C:\Program Files\rApp\app-0.15.300\rapp.exe'),
          [r'C:\Program Files\rApp\app-0.15.300\roundtable\rapp-roundtable.exe']);
      expect(knightsCandidates(os: 'linux', exe: '/opt/rapp/rapp'), ['/opt/rapp/roundtable/rapp-roundtable']);
      expect(knightsCandidates(os: 'ios', exe: '/x'), isEmpty);
    });

    test('the rapp the window uses is the one rApp carries', () {
      expect(knightsRappOf(os: 'macos', exe: '/Applications/rapp.app/Contents/MacOS/rapp'),
          '/Applications/rapp.app/Contents/MacOS/rapp-cli');
      expect(knightsRappOf(os: 'windows', exe: r'C:\r\rapp.exe'), r'C:\r\rapp-cli.exe');
      expect(knightsRappOf(os: 'linux', exe: '/opt/rapp/rapp'), '/opt/rapp/rapp-cli');
    });
  });

  test('the window never runs rapp as a Host\'s terminal (§6)', () {
    final env = knightsEnv({'HOME': '/h', 'RAPP_TERM': 'term:pty:1', 'RAPP_HOST_DIR': '/h/rapp/agent/1', 'PATH': '/bin'},
        rapp: '/a/rapp-cli');
    expect(env, {'HOME': '/h', 'PATH': '/bin', 'RAPP_ROUNDTABLE_RAPP': '/a/rapp-cli'});
    expect(knightsEnv({'RAPP_TERM': 'x'}), isEmpty);
  });

  group('which copy a tap opens on macOS (rt-update)', () {
    const helpers = '/Applications/rapp.app/Contents/Helpers/rapp-roundtable.app';
    const mine = '/Users/x/Applications/rapp-roundtable.app';
    KnightsRunning run(String path, {String? v}) => KnightsRunning(pid: 7, path: path, version: v);

    test('nothing open: the carried one; none anywhere: missing', () {
      expect(knightsPlan(helpers, []), KnightsPlan.open);
      expect(knightsPlan(null, []), KnightsPlan.missing);
    });

    test('the carried one open: to the front (any case, a trailing slash)', () {
      expect(knightsPlan(helpers, [run(helpers)]), KnightsPlan.focus);
      expect(knightsPlan(helpers, [run('/Applications/rApp.app/Contents/Helpers/rapp-roundtable.app/')]), KnightsPlan.focus);
    });

    test('a copy put in by hand, or the old one an update moved aside, or one gone from disk: ask', () {
      expect(knightsPlan(helpers, [run(mine)]), KnightsPlan.ask);
      expect(knightsPlan(helpers, [run('/Users/x/rapp/previous/rapp.backup/Contents/Helpers/rapp-roundtable.app')]),
          KnightsPlan.ask);
      expect(knightsPlan(helpers, [run('')]), KnightsPlan.ask);
    });

    test('rApp carries none (a build of its own): whichever is open', () {
      expect(knightsPlan(null, [run(mine)]), KnightsPlan.focus);
    });

    test('what the runner says about a running copy', () {
      final r = KnightsRunning.from({'pid': 9, 'path': mine, 'version': '0.3.5'})!;
      expect((r.pid, r.path, r.version), (9, mine, '0.3.5'));
      final gone = KnightsRunning.from({'pid': 9})!;
      expect((gone.path, gone.version), ('', null));
      expect(KnightsRunning.from({'path': mine}), isNull);
      expect(KnightsRunning.from('x'), isNull);
    });
  });

  group('macOS asks the runner', () {
    const ch = MethodChannel('test/knights');
    const helpers = '/Applications/rapp.app/Contents/Helpers/rapp-roundtable.app';
    const cli = '/Applications/rapp.app/Contents/MacOS/rapp-cli';
    late List<MethodCall> calls;
    late List<Object?> running;
    late Map<String, Object?> versions;
    Object? openAnswer;
    Object? quitAnswer;
    setUp(() {
      calls = [];
      running = [];
      versions = {helpers: '0.3.6'};
      openAnswer = {'how': 'opened'};
      quitAnswer = {'ok': true};
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(ch, (c) async {
        calls.add(c);
        final a = c.arguments as Map;
        Object? answer = switch (c.method) {
          'running' => running,
          'version' => versions[a['path']],
          'open' => openAnswer,
          'front' => {'how': 'focused'},
          'quit' => quitAnswer,
          _ => null,
        };
        if (answer is PlatformException) throw answer;
        return answer;
      });
      addTearDown(() => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(ch, null));
    });

    KnightsWindow mac({bool withCli = true, bool carried = true}) => KnightsWindow(
          channel: ch,
          os: 'macos',
          exe: '/Applications/rapp.app/Contents/MacOS/rapp',
          env: const {'HOME': '/Users/x', 'RAPP_TERM': 'term:pty:9'},
          exists: (p) => (withCli && p == cli) || (carried && p == helpers) || p == '/Users/x/Applications/rapp-roundtable.app',
        );

    test('nothing open: the carried one, with its bundle id asked and the carried rapp', () async {
      final r = await mac().open();
      expect(r.how, KnightsHow.opened);
      expect(r.path, helpers);
      expect(calls.map((c) => c.method), ['running', 'open']);
      expect((calls.first.arguments as Map)['bundleId'], 'app.rapp.roundtable');
      expect(calls.last.arguments, {'path': helpers, 'env': {'RAPP_ROUNDTABLE_RAPP': cli}});
    });

    test('a copy put in by hand is not opened while rApp carries one', () async {
      final r = await mac().open();
      expect(r.path, helpers);
      expect(calls.where((c) => c.method == 'open').single.arguments, containsPair('path', helpers));
    });

    test('rApp carries none: the copy put in by hand; no carried rapp: no RAPP_ROUNDTABLE_RAPP', () async {
      final r = await mac(withCli: false, carried: false).open();
      expect(r.path, '/Users/x/Applications/rapp-roundtable.app');
      expect((calls.last.arguments as Map)['env'], isEmpty);
    });

    test('the carried one open: reopened there, focused', () async {
      running = [
        {'pid': 5, 'path': helpers, 'version': '0.3.6'},
      ];
      final r = await mac().open();
      expect(r.how, KnightsHow.focused);
      expect(calls.last.method, 'open');
    });

    test('the old one open after an update: nothing opened, both versions to ask with', () async {
      const old = '/Users/x/rapp/previous/rapp.backup/Contents/Helpers/rapp-roundtable.app';
      running = [
        {'pid': 5, 'path': old, 'version': '0.3.5'},
      ];
      final r = await mac().open();
      expect(r.how, KnightsHow.other);
      expect((r.path, r.version, r.running!.version, r.running!.pid), (helpers, '0.3.6', '0.3.5', 5));
      expect(calls.map((c) => c.method), ['running', 'version']);
      expect((await mac().look())?.running?.path, old, reason: 'the start-up look finds it too');

      // 「先用开着的」: set aside by the update, so by its pid, not its path.
      calls.clear();
      expect((await mac().keep(r.running!)).how, KnightsHow.focused);
      expect(calls.single.method, 'front');
      expect(calls.single.arguments, {'pid': 5});

      // 「关掉，换成新的」: quit, then the carried one.
      calls.clear();
      final s = await mac().switchTo(r);
      expect(s.how, KnightsHow.opened);
      expect(calls.map((c) => c.method), ['quit', 'open']);
      expect(calls.last.arguments, containsPair('path', helpers));
    });

    test('a copy put in by hand kept: by its path, so a minimized window comes back', () async {
      const mine = '/Users/x/Applications/rapp-roundtable.app';
      running = [
        {'pid': 6, 'path': mine, 'version': '0.3.6'},
      ];
      final r = await mac().open();
      expect(r.how, KnightsHow.other);
      calls.clear();
      expect((await mac().keep(r.running!)).how, KnightsHow.focused);
      expect(calls.single.method, 'open');
      expect(calls.single.arguments, containsPair('path', mine));
    });

    test('the open one does not quit: nothing started, notClosed', () async {
      quitAnswer = {'ok': false};
      final r = await mac().switchTo(const KnightsResult(KnightsHow.other, path: helpers));
      expect(r.how, KnightsHow.notClosed);
      expect(calls.map((c) => c.method), ['quit']);
    });

    test('at the start nothing to say when the carried one or nothing is open', () async {
      expect(await mac().look(), isNull);
      running = [
        {'pid': 5, 'path': helpers},
      ];
      expect(await mac().look(), isNull);
      expect(await KnightsWindow(os: 'linux', exe: '/o/rapp', env: const {}).look(), isNull);
    });

    test('failed comes back with the system\'s words', () async {
      openAnswer = {'how': 'failed', 'why': 'damaged'};
      final r = await mac().open();
      expect(r.how, KnightsHow.failed);
      expect(r.why, 'damaged');
      openAnswer = PlatformException(code: 'x', message: 'boom');
      expect((await mac().open()).why, 'boom');
    });
  });

  testWidgets('after a start: a line about the old copy, 「换成新的」 asks, then closes it and opens the carried one',
      (tester) async {
    const ch = MethodChannel('test/knights-start');
    const helpers = '/Applications/rapp.app/Contents/Helpers/rapp-roundtable.app';
    final calls = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(ch, (c) async {
      calls.add(c.method);
      return switch (c.method) {
        'running' => [
            {'pid': 5, 'path': '/Users/x/rapp/previous/rapp.backup/Contents/Helpers/rapp-roundtable.app', 'version': '0.3.5'},
          ],
        'version' => '0.3.6',
        'quit' => {'ok': true},
        'open' => {'how': 'opened'},
        _ => null,
      };
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(ch, null));
    final was = knightsWindow;
    knightsWindow = KnightsWindow(
        channel: ch, os: 'macos', exe: '/Applications/rapp.app/Contents/MacOS/rapp', env: const {}, exists: (p) => p == helpers);
    addTearDown(() => knightsWindow = was);
    final nav = GlobalKey<NavigatorState>();
    await tester.pumpWidget(MaterialApp(navigatorKey: nav, home: const Scaffold(body: SizedBox())));
    unawaited(checkKnightsOnStart(() => nav.currentContext, after: Duration.zero));
    await tester.pump();
    await tester.pumpAndSettle();
    final w = ChatL10nZh();
    expect(find.text(w.charTableOtherLine), findsOneWidget);
    expect(calls, ['running', 'version'], reason: 'nothing is closed without asking');

    await tester.tap(find.text(w.charTableSwitchShort));
    await tester.pumpAndSettle();
    expect(find.text(w.charTableOldBody('0.3.5', '0.3.6')), findsOneWidget);
    await tester.tap(find.text(w.charTableSwitch));
    await tester.pumpAndSettle();
    expect(calls, ['running', 'version', 'quit', 'open']);
  });

  test('the question names both versions only when they are known and differ', () {
    final w = ChatL10nZh();
    KnightsResult r(String? old, String? now) => KnightsResult(KnightsHow.other,
        path: '/a', version: now, running: KnightsRunning(pid: 1, path: '/b', version: old));
    expect(knightsSwitchBody(w, r('0.3.5', '0.3.6')), w.charTableOldBody('0.3.5', '0.3.6'));
    expect(knightsSwitchBody(w, r('0.3.5', '0.3.6')), contains('0.3.5'));
    expect(knightsSwitchBody(w, r('0.3.6', '0.3.6')), w.charTableOtherBody);
    expect(knightsSwitchBody(w, r(null, '0.3.6')), w.charTableOtherBody);
  });

  group('Windows and Linux start it themselves', () {
    test('the first copy that is there, with the cleaned environment', () async {
      final started = <(String, Map<String, String>)>[];
      final w = KnightsWindow(
        os: 'linux',
        exe: '/opt/rapp/rapp',
        env: const {'HOME': '/h', 'RAPP_HOST_DIR': '/h/x'},
        exists: (p) => true,
        start: (p, env) async => started.add((p, env)),
      );
      final r = await w.open();
      expect(r.how, KnightsHow.opened);
      expect(started.single.$1, '/opt/rapp/roundtable/rapp-roundtable');
      expect(started.single.$2, {'HOME': '/h', 'RAPP_ROUNDTABLE_RAPP': '/opt/rapp/rapp-cli'});
    });

    test('nothing there: missing, nothing started', () async {
      var n = 0;
      final w = KnightsWindow(os: 'windows', exe: r'C:\r\rapp.exe', env: const {}, exists: (_) => false,
          start: (_, _) async => n++);
      expect((await w.open()).how, KnightsHow.missing);
      expect(n, 0);
    });

    test('a start that throws is failed with its words', () async {
      final w = KnightsWindow(os: 'linux', exe: '/o/rapp', env: const {}, exists: (p) => p.endsWith('roundtable'),
          start: (_, _) async => throw const ProcessExceptionLike('no webkit'));
      final r = await w.open();
      expect(r.how, KnightsHow.failed);
      expect(r.why, contains('no webkit'));
    });

    test('a phone or a tablet has no window', () {
      expect(KnightsWindow(os: 'ios').supported, isFalse);
      expect(KnightsWindow(os: 'android').supported, isFalse);
      expect(KnightsWindow(os: 'macos').supported, isTrue);
    });

    test('Linux offers 「圆桌骑士 ›」 only with the window in the package (linux-parity #7): no tap that only says 找不到', () {
      const exe = '/opt/rapp/rapp-gui';
      expect(KnightsWindow(os: 'linux', exe: exe, exists: (_) => false).supported, isFalse);
      expect(KnightsWindow(os: 'linux', exe: exe, exists: (p) => p == '/opt/rapp/roundtable/rapp-roundtable').supported, isTrue);
    });
  });
}

class ProcessExceptionLike implements Exception {
  const ProcessExceptionLike(this.message);
  final String message;
  @override
  String toString() => message;
}
