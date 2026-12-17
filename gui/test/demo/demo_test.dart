import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/demo/demo_hub.dart';
import 'package:rapp/demo/demo_mode.dart';
import 'package:rapp/demo/demo_term.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/phone_shell.dart';
import 'package:rapp/term/term_session_port.dart';
import 'package:rapp/ui/lan_start.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart' show FakeTransport;
import '../ui/main_window_test.dart' show FakeFullscreen;

const mac = '900000001', linux = '900000002';
const never = Duration(days: 1);

Future<void> until(bool Function() ok) async {
  for (var i = 0; i < 300 && !ok(); i++) {
    await Future<void>.delayed(const Duration(milliseconds: 10));
  }
  expect(ok(), isTrue, reason: 'timed out');
}

String shown(Map<String, Object?> screen) => (screen['lines'] as List).map((l) => (l as List)[1]).join('\n');

void main() {
  group('terminals', () {
    test('the shell answers its sample commands and runs nothing else', () {
      final t = DemoShell('x', since: 0)..type('echo 你好')..key('Enter');
      expect(t.lines.last, '你好');
      t..type('rm -rf /')..key('Enter');
      expect(t.lines.last, '演示里没有这个命令：rm');
    });

    test('a screen has every row, wraps wide text and puts the cursor after the input', () {
      final t = DemoShell('x', since: 0)..type('中' * 20);
      final s = t.screen(1, 30, 12);
      expect((s['lines'] as List).length, 12);
      for (final l in shown(s).split('\n').where((l) => !l.contains('\x1b'))) {
        expect(textWidth(l), lessThanOrEqualTo(30));
      }
      expect(s['cx'], 20); // 10 cells of prompt and 40 of text over rows of 30
    });

    test('the test run ends', () {
      final t = DemoTests('x', since: 0);
      expect(t.ps['state'], 'working');
      while (t.tick()) {}
      expect(t.ps['state'], 'done');
    });

    test('the question takes y or n', () {
      final t = DemoDeploy('x', since: 0)..type('啊\n');
      expect(t.ps['state'], 'blocked');
      t.type('y\n');
      expect(t.ps['state'], 'working');
      while (t.tick()) {}
      expect(t.ps['state'], 'done');
      expect((DemoDeploy('x', since: 0)..type('n\n')).ps['state'], 'idle');
    });
  });

  group('hub', () {
    late DemoHub d;
    late HubClient hub;
    setUp(() => hub = HubClient(d = DemoHub(every: never)));
    tearDown(() async {
      await hub.shutdown();
      hub.dispose();
    });

    test('lists the devices with their terminals; what it has not is refused, not left waiting', () async {
      expect((await hub.refreshHosts()).map((h) => h.id), [mac, linux]);
      expect((await hub.apps(mac)).apps, isEmpty);
      expect((await hub.terms(mac)).terms.map((t) => t.ps?.state), ['blocked', 'working']);
      await expectLater(hub.installed(mac), throwsA(isA<HubException>()));
      await expectLater(hub.addHost('123456789', 'x'), throwsA(isA<HubException>()));
    });

    test('its terminals hand over no files', () async {
      final id = (await hub.terms(mac)).terms.first.id;
      expect(await HubFiles(hub).list(mac, id), isNull);
    });

    test('终端 opens a new one, which can be ended', () async {
      await hub.refreshHosts();
      final id = await hub.openTerm(linux, app: 'Terminal');
      expect((await hub.terms(linux)).terms.map((t) => t.id), contains(id));
      await hub.endTerm(linux, id);
      expect((await hub.terms(linux)).terms.map((t) => t.id), isNot(contains(id)));
    });

    test('the load keeps coming', () async {
      await hub.refreshHosts();
      hub.loads.clear();
      d.tick();
      await until(() => hub.loads.length == 2);
    });

    test('a reply to an old question is refused, one to this question goes in', () async {
      final t = (await hub.terms(mac)).terms.first;
      await expectLater(hub.replyTerm(mac, t.id, seq: 99, text: 'y', enter: true), throwsA(isA<HubException>()));
      await hub.replyTerm(mac, t.id, seq: t.ps!.seq, text: 'y', enter: true);
      expect((await hub.terms(mac)).terms.first.ps!.state, 'working');
    });

    test('a session is typed in over the real terminal port', () async {
      final port = TermSessionPort();
      addTearDown(port.dispose);
      final id = (await hub.terms(linux)).terms.single.id;
      final s = await hub.open(linux, id, embed: true);
      await port.start(StartArgs(s.sid, s.port!, s.token!, 'x', 0, 'x'));
      await until(() => port.panes(s.sid).isNotEmpty);
      port.view(s.sid, 1, 60, 20, fit: true);
      await until(() => port.model(s.sid)!.cols == 60);
      expect(await port.paste(s.sid, 'echo 收到'), isNull);
      port.sendKeys(s.sid, ['Enter']);
      await until(() => d.devices.last.terms.single.lines.last == '收到');
    });
  });

  testWidgets('the card offers the demo only where there is one', (tester) async {
    var opened = 0;
    Widget card(VoidCallback? demo) =>
        MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Scaffold(body: LanStart(hub: HubClient(FakeTransport()), onManual: () {}, onAdded: (_) {}, onDemo: demo)));
    await tester.pumpWidget(card(null));
    expect(find.text('看演示'), findsNothing);
    await tester.pumpWidget(card(() => opened++));
    await tester.tap(find.byKey(const Key('lan-start-demo')));
    expect(opened, 1);
  });

  for (final (what, size) in [('phone', const Size(390, 844)), ('pad', const Size(1194, 834))]) {
    testWidgets('$what: shows the sample devices under its bar, and leaves nothing behind', (tester) async {
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final tmp = Directory.systemTemp.createTempSync('demo_test');
      addTearDown(() => tmp.deleteSync(recursive: true));
      late Demo demo;
      await tester.runAsync(() async {
        demo = Demo.start(tmp: tmp, transport: DemoHub(every: never));
        await until(() => demo.state.hub!.termLists.length == 2);
      });
      final nav = PhoneNav(demo.state);
      var out = 0;
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: DemoFrame(
          onExit: () => out++,
          child: phoneFormSwitch(
              state: demo.state, nav: nav, data: demo.state.data,
              pad: (_) => MainWindow(state: demo.state, monitor: null, control: null, fullscreen: FakeFullscreen())),
        ),
      ));
      await tester.pump(const Duration(seconds: 1));
      expect(tester.takeException(), isNull);
      expect(find.textContaining('工作室 Mac'), findsWidgets);
      // The program's question is in the card's tooltip (card-lines spec), or in words where a page shows it.
      expect(
          find.byWidgetPredicate((w) =>
              (w is Tooltip && (w.message ?? '').contains('要发布到测试环境吗')) ||
              (w is Text && (w.data ?? w.textSpan?.toPlainText() ?? '').contains('要发布到测试环境吗'))),
          findsWidgets);
      expect(find.byType(LanStart), findsNothing);
      await tester.tap(find.byKey(const Key('demo-exit')));
      expect(out, 1);
      await tester.pumpWidget(const SizedBox());
      nav.replies.dispose();
      nav.dispose();
      await tester.runAsync(demo.stop);
      expect(tmp.listSync(), isEmpty);
      await tester.pump(const Duration(seconds: 5));
    });
  }
}
