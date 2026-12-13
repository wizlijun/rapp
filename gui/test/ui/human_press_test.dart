import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/human_press.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/pages/trust_page.dart';
import 'package:rapp/trust_model.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/rapp_card.dart';
import 'package:rapp/ui/side_panel.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import 'platform_helpers.dart';

/// SF-261213-08: 「批准」「允许这一次」「放行」 act only on a person's press; the computer's 「放行」 reaches other devices.
void main() {
  tearDown(() => HumanPress.debugCheck = null);

  test('a press is a person\'s only right after a real event, with no posted one after it', () {
    expect(isHumanPress(realAgo: 0.05), isTrue);
    expect(isHumanPress(realAgo: 0.05, syntheticAgo: 30), isTrue);
    // A posted click after the last real event: the press is the posted one.
    expect(isHumanPress(realAgo: 1.0, syntheticAgo: 0.05), isFalse);
    // An accessibility press makes no event: the last real one is old, or there is none.
    expect(isHumanPress(realAgo: 2.5), isFalse);
    expect(isHumanPress(), isFalse);
    expect(isHumanPress(syntheticAgo: 0.1), isFalse);
  });

  group('the platform is asked on a computer only', () {
    const channel = MethodChannel('rapp/input_origin');
    Map<String, Object?>? answer;
    setUp(() {
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(channel, (call) async {
        expect(call.method, 'recent');
        return answer;
      });
    });
    tearDown(() {
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(channel, null);
      debugDefaultTargetPlatformOverride = null;
    });

    test('macOS and Windows: a posted click is refused, a real one goes', () async {
      for (final p in [TargetPlatform.macOS, TargetPlatform.windows]) {
        debugDefaultTargetPlatformOverride = p;
        // Each as if a pointer had just gone up on the button.
        answer = {'realAgo': 0.03, 'syntheticAgo': null};
        HumanPress.notePointerUp();
        expect(await HumanPress.check(), isTrue, reason: '$p real');
        answer = {'realAgo': 5.0, 'syntheticAgo': 0.02};
        HumanPress.notePointerUp();
        expect(await HumanPress.check(), isFalse, reason: '$p posted');
        answer = {'realAgo': null, 'syntheticAgo': null};
        HumanPress.notePointerUp();
        expect(await HumanPress.check(), isFalse, reason: '$p no event');
        // No pointer went up on the button: not even asked.
        answer = {'realAgo': 0.03, 'syntheticAgo': null};
        expect(await HumanPress.check(), isFalse, reason: '$p no pointer');
      }
    });

    test('a phone or a tablet cannot tell, and every press counts', () async {
      answer = {'realAgo': null, 'syntheticAgo': 0.01};
      for (final p in [TargetPlatform.iOS, TargetPlatform.android, TargetPlatform.linux]) {
        debugDefaultTargetPlatformOverride = p;
        expect(await HumanPress.check(), isTrue, reason: '$p');
      }
    });
  });

  testWidgets('on a computer only a pointer that went up on the button counts: no semantic tap, no key', (tester) async {
    const channel = MethodChannel('rapp/input_origin');
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, (call) async => {'realAgo': 0.01, 'syntheticAgo': null});
    addTearDown(() => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(channel, null));
    await onPlatform(TargetPlatform.macOS, () async {
      var pressed = 0;
      await tester.pumpWidget(MaterialApp(
        home: Scaffold(
          body: Builder(
            builder: (c) => Column(children: [
              HumanPressTarget(
                child: FilledButton(key: const Key('guarded'), onPressed: HumanPress.only(c, () => pressed++), child: const Text('批准')),
              ),
              TextButton(key: const Key('elsewhere'), onPressed: () {}, child: const Text('别处')),
            ]),
          ),
        ),
      ));
      final semantics = tester.ensureSemantics();
      // An accessibility press: no pointer at all.
      tester.semantics.tap(find.semantics.byLabel('批准'));
      await tester.pumpAndSettle();
      expect(pressed, 0);
      expect(find.text(humanPressText), findsOneWidget);
      // A real click somewhere else, then Space on the focused button: still no pointer on it.
      await tester.tap(find.byKey(const Key('elsewhere')));
      final button = tester.widget<FilledButton>(find.byKey(const Key('guarded')));
      button.onPressed!();
      await tester.pumpAndSettle();
      expect(pressed, 0);
      // A pointer that went up on it, with a real event behind it.
      await tester.tap(find.byKey(const Key('guarded')));
      await tester.pumpAndSettle();
      expect(pressed, 1);
      // The same up does not count twice.
      button.onPressed!();
      await tester.pumpAndSettle();
      expect(pressed, 1);
      semantics.dispose();
    });
  });

  testWidgets('a terminal card\'s 允许这一次 sends nothing on a posted click', (tester) async {
    final answered = <List<String>>[];
    final row = TermRow('d\nt1', 'n', 'zsh', null, 1, 0, 100, false, false,
        ps: TermPs('blocked', app: 'rapp', kind: 'permission', msg: 'Host 要在 n 里删 x', seq: 9,
            ask: TermAsk('command', 'rm -rf x', whole: true)),
        reply: true,
        card: TermCard('zsh-1', cwd: '/w', kinds: const ['rm'], host: true, plain: true));
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(body: RappCardPanel(row: row, onAnswer: answered.add)),
    ));
    HumanPress.debugCheck = () async => false;
    await tester.tap(find.byKey(const Key('rapp-allow-d\nt1')));
    await tester.pumpAndSettle();
    expect(answered, isEmpty);
    expect(find.text(humanPressText), findsOneWidget);
    // 拒绝 is never held back.
    await tester.tap(find.byKey(const Key('rapp-deny-d\nt1')));
    expect(answered, hasLength(1));
    HumanPress.debugCheck = () async => true;
    await tester.tap(find.byKey(const Key('rapp-allow-d\nt1')));
    await tester.pumpAndSettle();
    expect(answered.last, rappAllowKeys);
  });

  group('the computer\'s 放行', () {
    late FakeTransport t;
    late HubClient hub;
    late MainState s;
    late Directory tmp;
    Future<void> flush() => Future<void>.delayed(Duration.zero);

    setUp(() async {
      tmp = Directory.systemTemp.createTempSync('human_press_test');
      Directory('${tmp.path}/local').createSync();
      File('${tmp.path}/local/service.json').writeAsStringSync('{"id":"dev1"}');
      t = FakeTransport();
      hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini'},
        ],
      });
      await flush();
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    });

    tearDown(() {
      s.dispose();
      tmp.deleteSync(recursive: true);
    });

    /// Answers the hub's last `cmd` with an empty page.
    Future<Map<String, dynamic>> answerLast(WidgetTester tester, String cmd) async {
      await tester.runAsync(flush);
      final sent = t.sent.lastWhere((m) => m['cmd'] == cmd);
      t.emit({'event': 'trust', 'req': sent['req'], 'page': {'ok': true, 'open': <Object>[]}});
      await tester.runAsync(flush);
      await tester.pumpAndSettle();
      return sent;
    }

    testWidgets('with another device the hub knows, pick it first; opening a kind there goes through the hub',
        (tester) async {
      await onPlatform(TargetPlatform.macOS, () async {
        await tester.binding.setSurfaceSize(const Size(900, 1400));
        addTearDown(() => tester.binding.setSurfaceSize(null));
        await tester.pumpWidget(MaterialApp(
          theme: themeDataFor(RappTheme.matrix, platform: TargetPlatform.macOS),
          home: Scaffold(body: SidePanel(state: s, devicesTab: const Text('devices-body'))),
        ));
        final row = find.byKey(const Key('trust-settings'));
        await tester.ensureVisible(row);
        await tester.tap(row);
        await tester.pumpAndSettle();
        expect(find.byType(TrustDevicesPage), findsOneWidget);
        await tester.tap(find.byKey(const Key('trust-device-mini')));
        await tester.pumpAndSettle();
        await answerLast(tester, 'trust');
        final kind = trustBuiltin.first.$1;
        // A posted click opens nothing.
        HumanPress.debugCheck = () async => false;
        await tester.tap(find.byKey(Key('trust-builtin-$kind')));
        await tester.runAsync(flush);
        await tester.pumpAndSettle();
        expect(t.sent.where((m) => m['cmd'] == 'set_trust'), isEmpty);
        expect(find.text(humanPressText), findsOneWidget);
        // A person's press goes to that device through this app's hub.
        HumanPress.debugCheck = () async => true;
        await tester.tap(find.byKey(Key('trust-builtin-$kind')));
        final sent = await answerLast(tester, 'set_trust');
        expect((sent['id'], sent['kind'], sent['open']), ('111', kind, true));
      });
    });
  });
}
