// The computer's first-run card on the overview (first-run spec 5.4): a code to add another device, the first
// terminal, the permissions last (macOS); then one line, and never again.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/connect_qr.dart' show QrShown, qrShownFor;
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/permissions.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/device_os.dart';
import 'package:rapp/ui/first_run_card.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:window_manager/window_manager.dart' show WindowListener;

import '../connect_qr_test.dart' show readShownQr;
import '../fakes.dart';
import 'first_run_fakes.dart';
import 'first_run_words.dart';
import 'helpers.dart';

const _peer = ServiceSession(1, '10.0.0.5', 'term:pty:a', 'lan', 0, id: 'phone1');
const _granted = ServiceStatus(id: 'me', screenRecording: true, accessibility: true);
const card = Key('first-run');
const qr = Key('first-run-qr');

TermList _watched() => termListFromJson({
      'terms': [
        {'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'attached': 1},
      ],
    }, 'local');

void main() {
  late PlatformCaps was;
  late Directory tmp;
  late FirstRunMon mon;
  late FakeTransport t;
  late MainState s;
  MainState? state;
  late List<Permission> opened;
  late List<String> copied;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    was = caps;
    caps = PlatformCaps.forOs('macos');
    tmp = Directory.systemTemp.createTempSync('first_run_card');
    mon = FirstRunMon()..setStatus(const ServiceStatus(id: 'me'));
    opened = [];
    copied = [];
  });
  tearDown(() {
    state?.dispose();
    state = null;
    caps = was;
    tmp.deleteSync(recursive: true);
  });

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 4; i++) {
      await tester.runAsync(flush);
      await tester.pump();
    }
  }

  Future<void> show(WidgetTester tester) async {
    await tester.pumpWidget(wrap(SizedBox(
        width: 1280,
        height: 800,
        child: Overview(state: s, monitor: mon),
      )));
    await settle(tester);
  }

  /// A new start of the app on this computer: [hosts] from the hub, [prefs] as read from disk; [front]: this app is the
  /// one in front.
  Future<void> boot(WidgetTester tester,
      {DeviceOs os = DeviceOs.macos,
      UiPrefs? prefs,
      List<Map<String, Object?>> hosts = const [],
      bool front = true}) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    tester.binding.handleAppLifecycleStateChanged(front ? AppLifecycleState.resumed : AppLifecycleState.inactive);
    if (state != null) {
      await tester.pumpWidget(const SizedBox());
      state!.dispose();
    }
    t = FakeTransport();
    final hub = HubClient(t);
    t.emit({'event': 'hosts', 'hosts': hosts});
    await tester.runAsync(flush);
    s = state = MainState(hub: hub, data: DataDir(tmp.path), prefs: prefs ?? UiPrefs(), monitor: mon, localOs: os);
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied.add('${(call.arguments as Map)['text']}');
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await show(tester);
  }

  Finder inCard(String w) => find.descendant(of: find.byKey(card), matching: find.text(w));

  /// Another device connected in, and a terminal here watched from it: the card at the permissions (step 3).
  Future<void> toStep3(WidgetTester tester) async {
    mon.set([_peer]);
    mon.setTerms(_watched());
    await settle(tester);
  }

  Future<void> end(WidgetTester tester) => tester.pumpWidget(const SizedBox());

  Finder mark(Permission p, String m) =>
      find.descendant(of: find.byKey(Key('first-run-perm-${p.name}')), matching: find.text(m));

  testWidgets('a new Mac: the card on the overview, 1/3, step 1 加上你的另一台设备 open with its code', (tester) async {
    await boot(tester);
    expect(find.byKey(card), findsOneWidget);
    expect(inCard('1/3'), findsOneWidget);
    for (final w in ['加上你的另一台设备', '开第一个终端', '让这台电脑可以被连', '用手机上的 rApp 扫一下', '它等同于密码，别让别人拍到', '复制连接串',
      '另一台是电脑？在它的「添加设备」里粘贴']) {
      expect(inCard(w), findsOneWidget, reason: w);
    }
    expect(find.byKey(qr), findsOneWidget);
    expect(await readShownQr(tester), mon.connect);
    // The steps in the owner's order (2026-12-18): the permissions last.
    final y = [for (final k in ['addDevice', 'firstTerm', 'connectable']) tester.getTopLeft(find.byKey(Key('first-run-step-$k'))).dy];
    expect(y[0] < y[1] && y[1] < y[2], isTrue, reason: '$y');
    for (final w in ['屏幕录制', '辅助功能', '打开系统设置', '授权后这里会自动变成 ✓']) {
      expect(inCard(w), findsNothing, reason: 'only the step on now is open: $w');
    }
    for (final w in ['上手', '第 1 步，共 3 步', '还没开', '已开']) {
      expect(find.text(w), findsNothing, reason: w);
    }
    expect(tester.getSize(find.byKey(card)).width, lessThanOrEqualTo(600));
    await end(tester);
  });

  testWidgets('permissions already given: step 3 has its ✓ from the start, step 1 is still the one on', (tester) async {
    mon.setStatus(_granted);
    await boot(tester);
    expect(find.byKey(const Key('first-run-done-connectable')), findsOneWidget);
    expect(inCard('1/3'), findsOneWidget);
    expect(find.byKey(qr), findsOneWidget);
    expect(mon.checks, 0, reason: 'nothing missing: no looking');
    await end(tester);
  });

  testWidgets('the code folds after 60 s, then 显示二维码 brings a fresh one', (tester) async {
    await boot(tester);
    expect(find.byKey(qr), findsOneWidget);
    final asked = mon.connects;
    await tester.pump(qrShownFor - const Duration(seconds: 1));
    expect(find.byKey(qr), findsOneWidget);
    await tester.pump(const Duration(seconds: 2));
    expect(find.byKey(qr), findsNothing);
    expect(inCard('显示二维码'), findsOneWidget);
    await tester.tap(find.byKey(const Key('first-run-show-qr')));
    await settle(tester);
    expect(find.byKey(qr), findsOneWidget);
    expect(mon.connects, asked + 1, reason: 'asked again on the press');
    await end(tester);
  });

  testWidgets('the code folds at once when the app goes inactive, and does not come back by itself', (tester) async {
    await boot(tester);
    expect(find.byKey(qr), findsOneWidget);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    await tester.pump();
    expect(find.byKey(qr), findsNothing);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await settle(tester);
    expect(find.byKey(qr), findsNothing);
    expect(inCard('显示二维码'), findsOneWidget);
    await end(tester);
  });

  testWidgets('the code folds when the window loses focus or is minimized', (tester) async {
    await boot(tester);
    for (final away in [(WindowListener w) => w.onWindowBlur(), (WindowListener w) => w.onWindowMinimize()]) {
      expect(find.byKey(qr), findsOneWidget);
      away(tester.state(find.byType(QrShown)) as WindowListener);
      await tester.pump();
      expect(find.byKey(qr), findsNothing);
      await tester.tap(find.byKey(const Key('first-run-show-qr')));
      await settle(tester);
    }
    await end(tester);
  });

  testWidgets('the card comes up with the app not in front: no code until 显示二维码', (tester) async {
    await boot(tester, front: false);
    expect(find.byKey(qr), findsNothing);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await settle(tester);
    expect(find.byKey(qr), findsNothing, reason: 'coming back does not bring it');
    await tester.tap(find.byKey(const Key('first-run-show-qr')));
    await settle(tester);
    expect(find.byKey(qr), findsOneWidget);
    await end(tester);
  });

  testWidgets('the card came up away, then back in front and the service says more: still no code by itself',
      (tester) async {
    await boot(tester, front: false);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    mon.setStatus(const ServiceStatus(id: 'me')); // the service tells something again (a load line, say)
    await settle(tester);
    expect(find.byKey(qr), findsNothing);
    expect(inCard('显示二维码'), findsOneWidget);
    await end(tester);
  });

  testWidgets('a code drawn after the app left the front folds at once', (tester) async {
    await boot(tester, front: false);
    await tester.tap(find.byKey(const Key('first-run-show-qr')), warnIfMissed: false);
    await settle(tester);
    expect(find.byKey(qr), findsNothing);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await end(tester);
  });

  testWidgets('the code comes by itself once a run: not again when the overview is built anew', (tester) async {
    await boot(tester);
    expect(find.byKey(qr), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
    await show(tester);
    expect(find.byKey(qr), findsNothing);
    expect(inCard('显示二维码'), findsOneWidget);
    await end(tester);
  });

  testWidgets('an older service: step 1 says 先升级本机的 rApp 服务 and draws no code', (tester) async {
    mon.connect = null;
    await boot(tester);
    expect(find.byKey(qr), findsNothing);
    expect(inCard('先升级本机的 rApp 服务'), findsOneWidget);
    await end(tester);
  });

  testWidgets('复制连接串 copies it and says 已复制连接串。它等同于密码，只发给本人', (tester) async {
    await boot(tester);
    await tester.tap(find.byKey(const Key('first-run-copy')));
    await settle(tester);
    expect(copied, [mon.connect]);
    expect(find.text('已复制连接串。它等同于密码，只发给本人'), findsOneWidget);
    await end(tester);
  });

  testWidgets('another device connects: step 1 ✓, the code goes, step 2 open', (tester) async {
    await boot(tester);
    mon.set([_peer]);
    await settle(tester);
    expect(find.byKey(const Key('first-run-done-addDevice')), findsOneWidget);
    expect(inCard('2/3'), findsOneWidget);
    expect(find.byKey(qr), findsNothing);
    expect(inCard('在手机上点这台电脑的「终端」，再点「新建」'), findsOneWidget);
    await end(tester);
  });

  testWidgets('a terminal watched from it: step 2 ✓, step 3 open with both ✗; no permission guide meanwhile', (tester) async {
    await boot(tester);
    await toStep3(tester);
    expect(find.byKey(const Key('first-run-done-firstTerm')), findsOneWidget);
    expect(inCard('3/3'), findsOneWidget);
    for (final w in ['屏幕录制', '辅助功能', '打开系统设置', '授权后这里会自动变成 ✓']) {
      expect(inCard(w), findsOneWidget, reason: w);
    }
    expect(mark(Permission.screenRecording, '✗'), findsOneWidget);
    expect(mark(Permission.accessibility, '✗'), findsOneWidget);
    expect(find.byKey(qr), findsNothing);
    expect(inCard('上手完成：已连上 1 台设备，开了 1 个终端'), findsNothing, reason: 'not done until the permissions');
    expect(s.firstRunCard, isTrue, reason: 'the card is up, so 本机 holds its permission guide');
    await end(tester);
  });

  testWidgets('打开系统设置 opens the first one still missing', (tester) async {
    await boot(tester);
    await toStep3(tester);
    await tester.pumpWidget(wrap(SizedBox(
        width: 1280,
        height: 800,
        child: FirstRunCard(state: s, monitor: mon, openSettings: (p) async => opened.add(p)),
      )));
    await tester.tap(find.byKey(const Key('first-run-settings')));
    await settle(tester);
    expect(opened, [Permission.screenRecording]);
    expect(mon.prompts, contains(true), reason: 'asked first, so rApp is already in the list');
    mon.setStatus(const ServiceStatus(id: 'me', screenRecording: true, sessions: [_peer]));
    await settle(tester);
    expect(mark(Permission.screenRecording, '✓'), findsOneWidget);
    await tester.tap(find.byKey(const Key('first-run-settings')));
    await settle(tester);
    expect(opened.last, Permission.accessibility);
    await end(tester);
  });

  testWidgets('no looking for the permissions before step 3; then every 3 s until both are given', (tester) async {
    await boot(tester);
    await tester.pump(const Duration(seconds: 7));
    expect(mon.checks, 0, reason: 'step 1 is on');
    await toStep3(tester);
    await tester.pump(const Duration(seconds: 3));
    await settle(tester);
    expect(mon.checks, greaterThanOrEqualTo(1));
    await end(tester);
  });

  testWidgets('both granted at step 3: ✓ by itself, the card folds into one line with the counts', (tester) async {
    await boot(tester);
    await toStep3(tester);
    mon.grant = const ServiceStatus(id: 'me', screenRecording: true, accessibility: true, sessions: [_peer]);
    await tester.pump(const Duration(seconds: 3));
    await settle(tester);
    expect(inCard('上手完成：已连上 1 台设备，开了 1 个终端'), findsOneWidget);
    expect(inCard('让这台电脑可以被连'), findsNothing);
    expect(inCard('离开 Wi-Fi 也想连？'), findsOneWidget); // no relay set
    expect(find.byKey(const Key('first-run-hide')), findsOneWidget);
    final checks = mon.checks;
    await tester.pump(const Duration(seconds: 7));
    expect(mon.checks, checks, reason: 'nothing missing: no more looking');
    mon.set([]);
    await settle(tester);
    expect(inCard('上手完成：已连上 1 台设备，开了 1 个终端'), findsOneWidget, reason: 'the counts of that moment');
    await tester.tap(find.byKey(const Key('first-run-away')));
    await settle(tester);
    expect(s.panel, PanelTab.devices);
    await end(tester);
  });

  testWidgets('permissions given before: a watched terminal is the last step, the card folds at once', (tester) async {
    mon.setStatus(_granted);
    await boot(tester);
    await toStep3(tester);
    expect(inCard('上手完成：已连上 1 台设备，开了 1 个终端'), findsOneWidget);
    await end(tester);
  });

  testWidgets('with a relay set: no 离开 Wi-Fi 也想连？ on the done line', (tester) async {
    mon.setStatus(_granted);
    await boot(tester);
    s.setRelaySet(true);
    await toStep3(tester);
    expect(inCard('上手完成：已连上 1 台设备，开了 1 个终端'), findsOneWidget);
    expect(find.text('离开 Wi-Fi 也想连？'), findsNothing);
    await end(tester);
  });

  testWidgets('收起, then a restart (prefs read back): no card', (tester) async {
    await boot(tester);
    await tester.tap(find.byKey(const Key('first-run-hide')));
    await settle(tester);
    expect(find.byKey(card), findsNothing);
    s.prefs.save(tmp.path);
    await boot(tester, prefs: UiPrefs.load(tmp.path));
    expect(find.byKey(card), findsNothing);
    await end(tester);
  });

  testWidgets('a Mac that has added a device, or is being connected in, after an update: no card', (tester) async {
    await boot(tester, hosts: [
      {'id': 'm1', 'name': 'mini'},
    ]);
    expect(find.byKey(card), findsNothing);
    expect(s.prefs.firstRunDone, isTrue);
    mon.set([_peer]);
    await boot(tester);
    expect(find.byKey(card), findsNothing);
    expect(s.prefs.firstRunDone, isTrue);
    await end(tester);
  });

  testWidgets('Windows: two steps, 1/2, no 让这台电脑可以被连; a watched terminal finishes it', (tester) async {
    caps = PlatformCaps.forOs('windows');
    await boot(tester, os: DeviceOs.windows);
    expect(find.byKey(card), findsOneWidget);
    expect(inCard('1/2'), findsOneWidget);
    expect(inCard('让这台电脑可以被连'), findsNothing);
    expect(inCard('加上你的另一台设备'), findsOneWidget);
    expect(find.byKey(qr), findsOneWidget);
    mon.set([_peer]);
    await settle(tester);
    expect(inCard('2/2'), findsOneWidget);
    mon.setTerms(_watched());
    await settle(tester);
    expect(inCard('上手完成：已连上 1 台设备，开了 1 个终端'), findsOneWidget);
    await end(tester);
  });

  testWidgets('no jargon on the card, at every step and done', (tester) async {
    await boot(tester);
    expectNoJargon(tester, find.byKey(card));
    mon.set([_peer]);
    await settle(tester);
    expectNoJargon(tester, find.byKey(card));
    mon.setTerms(_watched());
    await settle(tester);
    expectNoJargon(tester, find.byKey(card));
    mon.setStatus(const ServiceStatus(id: 'me', screenRecording: true, accessibility: true, sessions: [_peer]));
    await settle(tester);
    expect(inCard('上手完成：已连上 1 台设备，开了 1 个终端'), findsOneWidget);
    expectNoJargon(tester, find.byKey(card));
    await end(tester);
  });
}
