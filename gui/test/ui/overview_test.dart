import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' show Tristate;

import 'package:rapp/paths.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_controller.dart' show CanvasReport, OpenReport;
import 'package:rapp/canvas/canvas_page.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/term/term_session_port.dart';
import 'package:rapp/embed/traffic_label.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/labels.dart';
import 'package:rapp/load_model.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/device_apps.dart' show subGroupIndent;
import 'package:rapp/ui/device_os.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/os_mark.dart';
import 'package:rapp/ui/workspace_store.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/fullscreen.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/state/state_sync.dart';
import 'dart:async';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/overview_model.dart' show WallFilter;
import 'package:rapp/ui/ai_usage_detail.dart' show AiUsageDetail;
import 'package:rapp/ai_usage_model.dart' show aiUnix;
import 'package:rapp/ui/native_cover.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_block.dart' show sessionBlockHeight, sessionBlockNoteHeight;
import 'package:rapp/ui/term_tree.dart' show termIndent;
import 'package:rapp/ui/terms_entry.dart';
import 'package:rapp/ui/tokens.dart';

import '../ai_usage_fixture.dart';
import '../canvas/fake_canvas.dart' show FakePane;
import '../fakes.dart';
import 'helpers.dart';
import 'pm_center.dart';

void main() {
  late FakeTransport t;
  late FakeSessionPort port;
  late MainState s;
  late Directory tmp;
  var hosts = <Map<String, String>>[];
  var sid = 0;
  var offline = <String>{};
  String? hubVersion;
  var versions = <String, String>{};
  var appsOf = <String, List<Map<String, String>>>{};
  var capsOf = <String, Map<String, Object>>{};
  var osOf = <String, String>{};
  var installedOf = <String, List<Map<String, Object>>>{};

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('overview_test');
    hosts = [
      {'id': 'm1', 'name': 'mini'},
    ];
    sid = 0;
    offline = {};
    hubVersion = null;
    versions = {};
    appsOf = {};
    capsOf = {};
    osOf = {};
    installedOf = {};
  });

  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  /// Builds the state, opens [apps] (`id/app`) in order and shows the overview.
  Future<void> boot(WidgetTester tester,
      {List<String> apps = const [],
      bool embed = true,
      TermSessionPort? termPort,
      String? stateRules,
      DeviceOs? localOs,
      StateSync? stateSync,
      ServiceMonitor? monitor}) async {
    tester.view.physicalSize = const Size(1194, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    t = FakeTransport();
    port = FakeSessionPort();
    t.onSend = (m) {
      if (m['cmd'] == 'hosts') {
        t.emit({'event': 'hosts', 'req': m['req'], 'hosts': hosts, 'version': ?hubVersion});
      } else if (m['cmd'] == 'apps') {
        t.emit(offline.contains(m['id'])
            ? {'event': 'error', 'req': m['req'], 'error': 'connect timed out'}
            : {'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': appsOf[m['id']] ?? [], 'capabilities': ?capsOf[m['id']], 'version': ?versions[m['id']], 'os': ?osOf[m['id']]});
      } else if (m['cmd'] == 'installed') {
        t.emit({'event': 'installed', 'req': m['req'], 'id': m['id'], 'apps': installedOf[m['id']] ?? []});
      } else if (m['cmd'] == 'open') {
        t.emit({
          'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
          if (m['embed'] == true) ...{'port': 5000 + sid, 'token': 'tk'},
          'req': m['req'],
        });
      }
    };
    final epoch = DateTime(2026, 11, 13, 12);
    s = MainState(
      hub: HubClient(t),
      data: DataDir(tmp.path),
      prefs: UiPrefs(),
      port: embed ? port : null,
      termPort: termPort,
      clock: () => epoch,
      builtinStateRules: stateRules,
      localOs: localOs,
      stateSync: stateSync,
      monitor: monitor,
    );
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
      for (final a in apps) {
        final p = a.split('/');
        s.openOrSwitch(p[0], p[1], p[1]);
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      }
    });
  }

  Future<void> show(WidgetTester tester, {RappTheme theme = RappTheme.matrix}) async {
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 700, child: Overview(state: s)), theme: theme));
    await tester.pump();
  }

  void frame(int sidN, {int bytes = 0}) {
    port.emit(ReadyEvent(sidN, 'x'));
    port.emit(TrafficEvent(sidN, bytes, 1));
  }

  Finder inside(String key, Finder f) => find.descendant(of: find.byKey(Key(key)), matching: f);

  Text valueOf(WidgetTester tester, String key) => tester.widget<Text>(find.byKey(Key('$key-value')));

  String titleOf(WidgetTester tester, String key) => tester.widget<Text>(find.byKey(Key('$key-title'))).data!;

  BoxDecoration deco(WidgetTester tester, String key) =>
      tester.widget<Container>(find.byKey(Key(key))).decoration! as BoxDecoration;

  RappTokens tokens(WidgetTester tester) => RappTokens.of(tester.element(find.byType(Overview)));

  testWidgets('two sessions, one disconnected: counts and blocks', (tester) async {
    await boot(tester, apps: ['m1/a', 'm1/b']);
    frame(1, bytes: 48000);
    port.emit(const DisconnectedEvent(2, 'user'));
    await show(tester);
    expect(valueOf(tester, 'count-busy').data, '1/0');
    expect(valueOf(tester, 'count-waiting').data, '0');
    expect(inside('count-waiting', find.text('已断开 1')), findsOneWidget);
    expect(find.byKey(const Key('block-m1/a')), findsOneWidget);
    expect(find.byKey(const Key('block-m1/b')), findsOneWidget);
    expect(inside('block-m1/a', find.textContaining('48.0 KB/s')), findsOneWidget);
    final reason = s.entries.firstWhere((e) => e.app == 'b').reason!;
    expect(inside('block-m1/b', find.text('已断开：$reason')), findsOneWidget);
  });

  testWidgets('an inferred app state shows the word and 推断', (tester) async {
    await boot(tester,
        apps: ['m1/a'], stateRules: '{"version":1,"packs":[{"format":"1.0","id":"t","rev":1,"ids":["a"]}]}');
    frame(1);
    port.emit(const AppStateEvent(1, '{"state":"working","health":"ok","sure":false,"pack":"t","rev":1}'));
    await show(tester);
    expect(inside('block-m1/a', find.textContaining('在干活')), findsOneWidget);
    expect(inside('block-m1/a', find.textContaining('推断')), findsOneWidget);
  });

  testWidgets('an opened terminal shows its program status in place of the traffic, every state', (tester) async {
    final term = FakeTermSessionPort();
    await boot(tester, apps: ['m1/term:pty:a'], termPort: term);
    term.play(const ReadyEvent(1, 'x'));
    term.play(const TrafficEvent(1, 48000, 1));
    Future<void> report(Map<String, Object?> ps) async {
      await tester.runAsync(() async {
        t.emit({
          'event': 'terms',
          'id': 'm1',
          'terms': [
            {'id': 'term:pty:a', 'name': 'a', 'command': 'claude', 'activity': 1, 'dead': false, 'ps': ps},
          ],
          'hosts': [],
        });
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await tester.pump();
    }

    await show(tester);
    expect(inside('block-m1/term:pty:a', find.textContaining('48.0 KB/s')), findsOneWidget);
    // The short word on the card; the program's message in the tooltip and the screen reader (card-lines spec).
    for (final (ps, word, msg) in [
      ({'state': 'working', 'progress': 42}, 'claude · 在干活 42%', null),
      ({'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls'}, 'claude · 等确认', 'approve Bash: ls'),
      ({'state': 'error', 'msg': 'API Error: 400'}, 'claude · 出错', 'API Error: 400'),
      ({'state': 'done'}, 'claude · 完成', null),
      ({'state': 'idle'}, 'claude · 空闲', null),
    ]) {
      await report({...ps, 'app': 'claude', 'seq': 1});
      expect(inside('block-m1/term:pty:a', find.text(word)), findsOneWidget, reason: word);
      expect(inside('block-m1/term:pty:a', find.textContaining('48.0 KB/s')), findsNothing, reason: word);
      if (msg != null) expect(inside('block-m1/term:pty:a', find.byTooltip(msg)), findsOneWidget, reason: msg);
    }
    expect(find.bySemanticsLabel(RegExp('^a，命令行，claude，空闲')), findsOneWidget);
  });

  testWidgets('favourites with no session sit in the 桌面 group, after what is open, and open on a tap', (tester) async {
    await boot(tester, apps: ['m1/a']);
    s.toggleFavorite('m1', 'a', 'a'); // open already: not listed again
    s.toggleFavorite('m1', 'com.apple.Notes', 'Notes');
    await show(tester);
    // No 常用 title of their own any more (SF-261212-13): they are parts of 桌面.
    expect(find.text('常用'), findsNothing);
    expect(find.byKey(const Key('ov-favorite-m1/a')), findsNothing);
    expect(inside('column-m1-desk', find.byKey(const Key('ov-favorite-m1/com.apple.Notes'))), findsOneWidget);
    double y(String k) => tester.getTopLeft(find.byKey(Key(k))).dy;
    expect(y('block-m1/a'), lessThan(y('ov-favorite-m1/com.apple.Notes')));
    await tester.tap(find.byKey(const Key('ov-favorite-m1/com.apple.Notes')));
    await tester.runAsync(() async {
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    await tester.pump();
    expect(s.entries.map((e) => e.app), contains('com.apple.Notes'));
  });

  testWidgets('常用 · 终端 says 新建 and opens a new terminal each tap', (tester) async {
    await boot(tester);
    TermList list() => TermList('m1',
        terms: [TermRow('term:pty:a', 'a', 'zsh', null, 1, 0, 1, true, false)], hosts: [TermHost(null, launchers: const ['Terminal'])]);
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists['m1'] = list();
    final inner = t.onSend!;
    var n = 0;
    t.onSend = (m) {
      if (m['cmd'] == 'open_term') {
        t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:n${++n}'});
      } else if (m['cmd'] == 'terms') {
        t.emit({'event': 'terms', 'req': m['req'], 'id': m['id'], 'terms': [], 'hosts': [{'host': null, 'launchers': ['Terminal']}]});
      } else {
        inner(m);
      }
    };
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    await show(tester);
    const key = Key('ov-default-m1/terms:');
    expect(find.descendant(of: find.byKey(key), matching: find.text('新建')), findsOneWidget);
    expect(find.bySemanticsLabel('终端，命令行，点按新建'), findsOneWidget);
    for (var i = 0; i < 2; i++) {
      if (!s.overview) s.toggleOverview();
      await tester.pump();
      await tester.tap(find.byKey(key));
      await tester.runAsync(() async {
        for (var j = 0; j < 6; j++) {
          await flush();
        }
      });
      await tester.pump();
    }
    expect(t.sent.where((m) => m['cmd'] == 'open_term').length, 2);
  });

  testWidgets('常用 · 终端 says 恢复 when only terminals saved before boot are left, and opens the list', (tester) async {
    await boot(tester);
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists['m1'] = TermList('m1', hosts: [
      TermHost(null, launchers: const ['Terminal'], saved: const [TermSaved('a', 'rapp', prog: 'claude', saved: 1, boot: true)]),
    ]);
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    await show(tester);
    const key = Key('ov-default-m1/terms:');
    expect(find.descendant(of: find.byKey(key), matching: find.text('恢复')), findsOneWidget);
    await tester.tap(find.byKey(key));
    await tester.pumpAndSettle();
    expect(find.textContaining('恢复上次的终端'), findsOneWidget);
    expect(t.sent.where((m) => m['cmd'] == 'open_term'), isEmpty);
  });

  testWidgets('常用 · 终端 新建 tapped again while the host is still opening sends nothing and says 请稍候', (tester) async {
    await boot(tester);
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists['m1'] = TermList('m1',
        terms: [TermRow('term:pty:a', 'a', 'zsh', null, 1, 0, 1, true, false)], hosts: [TermHost(null, launchers: const ['Terminal'])]);
    final inner = t.onSend!;
    final gate = Completer<void>();
    var n = 0;
    t.onSend = (m) {
      if (m['cmd'] == 'open_term') {
        final reply = {'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:n${++n}'};
        if (n == 1) {
          gate.future.then((_) => t.emit(reply));
        } else {
          t.emit(reply);
        }
      } else if (m['cmd'] == 'terms') {
        t.emit({'event': 'terms', 'req': m['req'], 'id': m['id'], 'terms': [], 'hosts': [{'host': null, 'launchers': ['Terminal']}]});
      } else {
        inner(m);
      }
    };
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    await show(tester);
    const key = Key('ov-default-m1/terms:');
    Future<void> tap() async {
      if (!s.overview) s.toggleOverview();
      await tester.pump();
      await tester.tap(find.byKey(key));
      await tester.runAsync(() async {
        for (var j = 0; j < 6; j++) {
          await flush();
        }
      });
      await tester.pump();
    }

    await tap();
    await tap();
    await tap();
    expect(t.sent.where((m) => m['cmd'] == 'open_term').length, 1);
    expect(s.hint, '正在新建终端，请稍候');
    // new_terms_from_overview_shows_wait: the one being made is on the wait card.
    await tester.pump(const Duration(milliseconds: 400));
    expect(s.waits.shown.single.what, '正在新建终端…');
    await tester.runAsync(() async {
      gate.complete();
      for (var j = 0; j < 6; j++) {
        await flush();
      }
    });
    await tester.pump();
    await tap();
    expect(t.sent.where((m) => m['cmd'] == 'open_term').length, 2);
  });

  testWidgets('a cut-off Terminal script on the host says no window came and what to allow, not a prompt (SF-261213-33)',
      (tester) async {
    await boot(tester);
    final cut = MainState.newTermWords(HubException('Terminal did not answer: on that Mac, allow rApp to control Terminal and System Events'));
    expect(cut, contains('「终端」没有回应，窗口没开出来'));
    expect(cut, contains('打开 rApp 下面的「终端」和「System Events」'));
    expect(cut, isNot(contains('授权')));
    expect(MainState.newTermWords(HubException('device offline')), 'device offline');
    expect(MainState.newTermWords(HubException('text terminal busy')), '这台设备上有终端没有回应：等一会再试');
    expect(MainState.newTermWords(HubException('the records could not be changed')), '没有成功，可能只清掉了一部分：再试一次');
    expect(MainState.newTermWords(TimeoutException('x')), '新建终端还没开出来，不知道卡在哪');
  });

  const asking = 'macOS is asking on that Mac whether rApp may control Terminal: answer it there, then open again';

  const ghosttyAsking = 'macOS is asking on that Mac whether rApp may control Ghostty: answer it there, then open again';
  const ghosttyNoAnswer = 'Ghostty did not answer: on that Mac, allow rApp to control Ghostty';
  const ghosttyDenied = 'rApp may not control Ghostty on that Mac: allow it in System Settings › Privacy & Security › Automation';

  testWidgets('the words name the app the host reported', (tester) async {
    await boot(tester);
    expect(MainState.isConsentAsk(ghosttyAsking), isTrue);
    expect(MainState.isConsentAsk(ghosttyNoAnswer), isFalse);
    expect(MainState.consentApp(ghosttyAsking), 'Ghostty');
    expect(MainState.consentApp(ghosttyNoAnswer), 'Ghostty');
    expect(MainState.consentApp(asking), '终端');
    expect(MainState.consentApp('device offline'), isNull);
    final ask = MainState.newTermWords(HubException(ghosttyAsking));
    expect(ask, contains('「“rApp”想要控制“Ghostty”」'));
    expect(ask, isNot(contains('可能连着两个')));
    expect(MainState.newTermWords(HubException(asking)), contains('可能连着两个'));
    expect(MainState.newTermWords(HubException(ghosttyNoAnswer)), contains('「Ghostty」没有回应'));
    final denied = MainState.newTermWords(HubException(ghosttyDenied));
    expect(denied, contains('系统设置 › 隐私与安全性 › 自动化'));
    expect(denied, contains('Ghostty'));
    final local = MainState.localTermWords(ServiceException(ghosttyAsking));
    expect(local, contains('“Ghostty”'));
    expect(local, isNot(contains('被控 Mac')));
    expect(local, isNot(contains('可能连着两个')));
    expect(MainState.localTermWords(ServiceException(ghosttyNoAnswer)), contains('「Ghostty」没有回应'));
  });

  const offScreen =
      'this account is not on the screen of that Mac, so macOS cannot ask for permission: log in to it there, then open again';

  testWidgets('an account off the host\'s screen is told to log in, not to answer a prompt it cannot see', (tester) async {
    await boot(tester);
    expect(MainState.isOffScreen(offScreen), isTrue);
    expect(MainState.isOffScreen(asking), isFalse);
    expect(MainState.isConsentAsk(offScreen), isFalse);
    final far = MainState.newTermWords(HubException(offScreen));
    expect(far, contains('登录这个账户'));
    expect(far, isNot(contains('点「允许」')));
    final local = MainState.localTermWords(ServiceException(offScreen));
    expect(local, contains('登录这个账户'));
    expect(local, isNot(contains('被控 Mac')));
  });

  testWidgets('a permission prompt on the host is said at once', (tester) async {
    await boot(tester);
    expect(MainState.newTermWords(HubException(asking)), contains('授权框'));
    expect(MainState.newTermWords(HubException(asking)), contains('点「允许」'));
  });

  Future<void> newTermAsked(WidgetTester tester, {Future<void> Function()? go, String error = asking}) async {
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists['m1'] = TermList('m1', hosts: [TermHost(null, launchers: const ['Terminal'])]);
    final inner = t.onSend!;
    t.onSend = (m) {
      if (m['cmd'] == 'open_term') {
        t.emit({'event': 'error', 'req': m['req'], 'error': error});
      } else if (m['cmd'] == 'terms') {
        t.emit({'event': 'terms', 'req': m['req'], 'id': m['id'], 'terms': [], 'hosts': [{'host': null, 'launchers': ['Terminal']}]});
      } else {
        inner(m);
      }
    };
    await tester.runAsync(() async {
      final done = go?.call() ?? s.newTermFromRestore('m1');
      for (var j = 0; j < 6; j++) {
        await flush();
      }
      await done;
      for (var j = 0; j < 6; j++) {
        await flush();
      }
    });
    await tester.pump();
  }

  testWidgets('a permission prompt on the host brings up its desktop to answer it', (tester) async {
    await boot(tester);
    await newTermAsked(tester);
    expect(s.hint, contains('授权框'));
    expect(s.hint, endsWith('已切到它的桌面'));
    expect(t.sent.where((m) => m['cmd'] == 'open').map((m) => m['app']), ['desktop:']);
  });

  testWidgets('an account off the host\'s screen brings up its desktop, where the login window is', (tester) async {
    await boot(tester);
    await newTermAsked(tester, error: offScreen);
    expect(s.hint, contains('登录这个账户'));
    expect(s.hint, endsWith('已切到它的桌面'));
    expect(t.sent.where((m) => m['cmd'] == 'open').map((m) => m['app']), ['desktop:']);
  });

  testWidgets('new_term_from_consent_shows_desktop: ⌘T into a permission prompt says so on the card and shows the desktop',
      (tester) async {
    await boot(tester);
    await newTermAsked(tester, go: () => s.newTermFrom('m1', 'last'));
    expect(s.waits.outcome!.asks, isTrue);
    expect(s.waits.outcome!.text, startsWith('被控 Mac 上弹出了授权框'));
    expect(s.hint, contains('授权框'));
    expect(s.hint, endsWith('已切到它的桌面'));
    expect(t.sent.where((m) => m['cmd'] == 'open').map((m) => m['app']), ['desktop:']);
  });

  const dialogUp = 'a system dialog is up on that Mac (UserNotificationCenter): “System Events”想要访问… 「不允许」「允许」';
  const dialogBlank = 'a system dialog is up on that Mac (CoreServicesUIAgent)';

  testWidgets('a system dialog on the host is named with what it says', (tester) async {
    await boot(tester);
    expect(MainState.isDialogUp(dialogUp), isTrue);
    expect(MainState.isDialogUp(asking), isFalse);
    final words = MainState.newTermWords(HubException(dialogUp));
    expect(words, startsWith('被控 Mac 上弹出了系统框「“System Events”想要访问… 「不允许」「允许」」'));
    expect(words, contains('到那台 Mac 的桌面上处理'));
    expect(MainState.newTermWords(HubException(dialogBlank)), contains('打开前的安全确认框'));
    expect(MainState.newTermWords(HubException('a system dialog is up on that Mac (UserNotificationCenter)')),
        contains('一个系统提示框'));
    final local = MainState.localTermWords(ServiceException(dialogUp));
    expect(local, startsWith('屏幕上弹出了系统框「'));
    expect(local, isNot(contains('被控 Mac')));
    expect(MainState.consentError(HubException(dialogUp)), isTrue);
    expect(MainState.consentError(ServiceException(dialogBlank)), isTrue);
  });

  testWidgets('new_term_into_a_system_dialog: ⌘T held up by a system dialog says what it is and shows the desktop',
      (tester) async {
    await boot(tester);
    await newTermAsked(tester, go: () => s.newTermFrom('m1', 'last'), error: dialogUp);
    expect(s.waits.outcome!.asks, isTrue);
    expect(s.waits.outcome!.text, startsWith('被控 Mac 上弹出了系统框「'));
    expect(s.hint, contains('“System Events”想要访问…'));
    expect(s.hint, endsWith('已切到它的桌面'));
    expect(t.sent.where((m) => m['cmd'] == 'open').map((m) => m['app']), ['desktop:']);
  });

  testWidgets('a permission prompt while the host desktop is on the stage stays on that screen', (tester) async {
    await boot(tester);
    await tester.runAsync(() async {
      await s.openOrSwitch('m1', 'desktop:', '桌面');
      for (var j = 0; j < 6; j++) {
        await flush();
      }
    });
    expect(s.currentKey, 'm1/desktop:');
    s.toggleOverview();
    await newTermAsked(tester);
    expect(s.hint, endsWith('不在这块屏上就换一块屏看看'));
    expect(t.sent.where((m) => m['cmd'] == 'open'), hasLength(1));
    expect(s.currentKey, 'm1/desktop:');
    expect(s.overview, isFalse);
  });

  testWidgets('a permission prompt on a host without a desktop is only said', (tester) async {
    capsOf['m1'] = {'graphical': false};
    await boot(tester);
    await newTermAsked(tester);
    expect(s.hint, contains('授权框'));
    expect(s.hint, isNot(contains('桌面')));
    expect(t.sent.where((m) => m['cmd'] == 'open'), isEmpty);
  });

  testWidgets('常用 · 终端 says 新建 and makes a new terminal even while some run; they are listed under it', (tester) async {
    final term = FakeTermSessionPort();
    await boot(tester, termPort: term);
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists['m1'] = TermList('m1',
        terms: [
          TermRow('term:pty:a', 'a', 'zsh', null, 1, 0, 1, false, false),
          TermRow('term:pty:b', 'b', 'zsh', null, 1, 0, 9, false, false),
          TermRow('term:pty:c', 'c', 'zsh', null, 1, 0, 5, true, false),
        ],
        hosts: [TermHost(null, launchers: const ['Terminal'])]);
    final inner = t.onSend!;
    t.onSend = (m) {
      if (m['cmd'] == 'open_term') {
        t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:n'});
      } else if (m['cmd'] == 'terms') {
        t.emit({'event': 'terms', 'req': m['req'], 'id': m['id'], 'terms': [], 'hosts': [{'host': null, 'launchers': ['Terminal']}]});
      } else {
        inner(m);
      }
    };
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    await show(tester);
    const key = Key('ov-default-m1/terms:');
    expect(find.descendant(of: find.byKey(key), matching: find.text('新建')), findsOneWidget);
    // The running ones are right there, one card each.
    expect(find.byKey(const Key('block-m1/term:pty:a')), findsOneWidget);
    expect(find.byKey(const Key('block-m1/term:pty:b')), findsOneWidget);
    await tester.tap(find.byKey(key));
    await tester.runAsync(() async {
      for (var j = 0; j < 8; j++) {
        await flush();
      }
    });
    await tester.pump();
    expect(t.sent.where((m) => m['cmd'] == 'open_term'), hasLength(1));
    expect(s.entries.map((e) => e.app), isNot(contains('term:pty:a')));
    expect(s.entries.map((e) => e.app), isNot(contains('term:pty:b')));
  });

  testWidgets('常用 · 终端 tapped before the terminal list arrives waits for it, then makes a new one, not the pixel Terminal', (tester) async {
    final term = FakeTermSessionPort();
    await boot(tester, termPort: term);
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists.remove('m1');
    final inner = t.onSend!;
    t.onSend = (m) {
      if (m['cmd'] == 'open_term') {
        t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:n'});
      } else if (m['cmd'] == 'terms') {
        t.emit({
          'event': 'terms', 'req': m['req'], 'id': m['id'],
          'terms': [
            {'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'activity': 1, 'dead': false},
          ],
          'hosts': [{'host': null, 'launchers': ['Terminal']}],
        });
      } else {
        inner(m);
      }
    };
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    await show(tester);
    await tester.tap(find.byKey(const Key('ov-default-m1/terms:')));
    await tester.runAsync(() async {
      for (var j = 0; j < 8; j++) {
        await flush();
      }
    });
    await tester.pump();
    expect(t.sent.where((m) => m['cmd'] == 'open_term'), hasLength(1));
    expect(t.sent.where((m) => m['cmd'] == 'open').map((m) => m['app']), ['term:pty:n'],
        reason: 'the new one only: not the pixel Terminal, not the running one');
  });

  testWidgets('常用 · 终端 says 新建 when every running terminal is already open', (tester) async {
    final term = FakeTermSessionPort();
    await boot(tester, apps: ['m1/term:pty:a'], termPort: term);
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists['m1'] = TermList('m1',
        terms: [TermRow('term:pty:a', 'a', 'zsh', null, 1, 0, 1, false, false)], hosts: [TermHost(null, launchers: const ['Terminal'])]);
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    await show(tester);
    expect(find.descendant(of: find.byKey(const Key('ov-default-m1/terms:')), matching: find.text('新建')), findsOneWidget);
  });

  testWidgets('常用 · 终端 says 打开 in pixels mode', (tester) async {
    await boot(tester);
    s.prefs.termOpen['m1'] = 'pixels';
    s.hub!.termLists['m1'] = TermList('m1', hosts: [TermHost(null, launchers: const ['Terminal'])]);
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    await show(tester);
    expect(find.descendant(of: find.byKey(const Key('ov-default-m1/terms:')), matching: find.text('打开')), findsOneWidget);
  });

  testWidgets('zero counts are muted', (tester) async {
    await boot(tester, apps: ['m1/a']);
    frame(1, bytes: 1000);
    await show(tester);
    expect(valueOf(tester, 'count-waiting').style!.color, tokens(tester).muted);
    expect(valueOf(tester, 'count-busy').style!.color, tokens(tester).text);
  });

  testWidgets('a nonzero disconnected count lights the 等你 block: accent with backdrop', (tester) async {
    await boot(tester, apps: ['m1/a', 'm1/b']);
    port.emit(const DisconnectedEvent(2, 'user'));
    await show(tester);
    final tk = tokens(tester);
    expect(deco(tester, 'frame-count-waiting').border!.top.color, tk.accent);
    expect(
      inside('count-waiting', find.byType(DecoratedBox))
          .evaluate()
          .any((e) => (e.widget as DecoratedBox).decoration is! BoxDecoration),
      isTrue,
    );
    expect(deco(tester, 'frame-count-busy').border!.top.color, tk.line);
    expect(deco(tester, 'frame-count-devices').border!.top.color, tk.line);
  });

  testWidgets('the current block is outlined in text colour, not accent', (tester) async {
    await boot(tester, apps: ['m1/a', 'm1/b']);
    frame(1);
    frame(2);
    s.select('m1/b');
    await show(tester);
    final tk = tokens(tester);
    final cur = deco(tester, 'frame-block-m1/b').border!.top;
    expect((cur.color, cur.width), (tk.text, 2.0));
    final other = deco(tester, 'frame-block-m1/a').border!.top;
    expect((other.color, other.width), (tk.line, 1.0));
  });

  testWidgets('one click on a block enters it', (tester) async {
    await boot(tester, apps: ['m1/a', 'm1/b']);
    frame(1);
    frame(2);
    s.select('m1/a');
    await show(tester);
    expect(s.overview, true);
    await tester.tap(find.byKey(const Key('block-m1/b')));
    await tester.pump();
    expect(s.overview, false);
    expect(s.currentKey, 'm1/b');
  });

  testWidgets('windows count shows from two', (tester) async {
    await boot(tester, apps: ['m1/a']);
    frame(1);
    RemoteWindow rw(int id) => RemoteWindow(
          id: id,
          parent: 0,
          kind: WindowKind.normal,
          title: 'w$id',
          rect: const Rect.fromLTWH(0, 0, 400, 328),
          titleBar: 28,
          resizable: true,
          focused: false,
          texture: id,
          visible: const Rect.fromLTWH(0, 0, 1, 1),
        );
    port.emit(WindowsEvent(1, [rw(1)]));
    await show(tester);
    expect(find.textContaining('个窗口'), findsNothing);
    port.emit(WindowsEvent(1, [rw(1), rw(2)]));
    await tester.pump();
    expect(inside('block-m1/a', find.textContaining('活动 · 2 个窗口')), findsOneWidget);
  });

  testWidgets('columns follow the device panel order; offline is grey', (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
    ];
    offline = {'m2'};
    await boot(tester, apps: ['m1/a']);
    await show(tester);
    double x(String k) => tester.getTopLeft(find.byKey(Key(k))).dx;
    expect(x('column-local'), lessThan(x('column-m1')));
    expect(x('column-m1'), lessThan(x('column-m2')));
    final title = tester.widget<Text>(inside('column-m2', find.text('air')));
    expect(title.style!.color, tokens(tester).muted);
    expect(inside('column-m2', find.text('离线')), findsOneWidget);
  });

  testWidgets('a column dragged by its name onto another takes its place; kept here only, the hub never hears of it',
      (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
      {'id': 'm3', 'name': 'studio'},
    ];
    await boot(tester);
    await show(tester);
    double x(String k) => tester.getTopLeft(find.byKey(Key(k))).dx;
    expect(x('column-m1'), lessThan(x('column-m3')));
    final before = t.sent.length;
    final g = await tester.startGesture(tester.getCenter(inside('column-m3', find.text('studio'))));
    await g.moveBy(const Offset(-30, 0));
    await tester.pump();
    await g.moveTo(tester.getCenter(find.byKey(const Key('column-m1'))));
    await tester.pump();
    expect(find.byKey(const Key('wall-drop-m1')), findsOneWidget, reason: 'the target is outlined');
    await g.up();
    await tester.pumpAndSettle();
    expect(s.prefs.deviceOrder, ['local', 'm3', 'm1', 'm2']);
    expect(x('column-m3'), lessThan(x('column-m1')));
    expect(x('column-m1'), lessThan(x('column-m2')));
    expect(t.sent.skip(before).where((m) => '$m'.contains('m3')), isEmpty, reason: 'a setting of this screen only');
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  testWidgets('on a touch screen a sideways drag moves a column; the page still scrolls under an upward one',
      (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
    ];
    await boot(tester);
    await show(tester);
    final name = inside('column-m2', find.text('air'));
    await tester.drag(name, const Offset(0, -40));
    await tester.pumpAndSettle();
    expect(s.prefs.deviceOrder, isEmpty, reason: 'not a move');
    final g = await tester.startGesture(tester.getCenter(name));
    await g.moveBy(const Offset(-30, 0));
    await tester.pump();
    await g.moveTo(tester.getCenter(find.byKey(const Key('column-m1'))));
    await tester.pump();
    await g.up();
    await tester.pumpAndSettle();
    expect(s.prefs.deviceOrder, ['local', 'm2', 'm1']);
  }, variant: TargetPlatformVariant.only(TargetPlatform.iOS));

  testWidgets('each column shows its system mark left of the lamp, offline too', (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'A', 'os': 'windows'},
    ];
    offline = {'m1'};
    await boot(tester, localOs: DeviceOs.macos);
    await show(tester);
    OsMark mark(String k) => tester.widget<OsMark>(find.byKey(Key(k)));
    expect(mark('os-mark-local').os, DeviceOs.macos);
    expect(mark('os-mark-m1').os, DeviceOs.windows);
    final lamp = find.descendant(of: find.byKey(const Key('column-m1')), matching: find.byType(StatusLamp));
    expect(tester.getTopLeft(find.byKey(const Key('os-mark-m1'))).dx, lessThan(tester.getTopLeft(lamp.first).dx));
    expect(find.descendant(of: find.byKey(const Key('column-m1')), matching: find.byKey(const Key('os-mark-m1'))),
        findsOneWidget);
  });

  testWidgets('each column shows its version at the bottom in muted text; none when unknown', (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
    ];
    hubVersion = '0.14.7';
    versions = {'m1': '0.14.8'};
    await boot(tester, apps: ['m1/a']);
    await show(tester);
    // No local service here: 本机 starts folded, so open it to see its version.
    await tester.tap(find.byKey(const Key('column-local-folded')));
    await tester.pump();
    final m1 = tester.widget<Text>(find.byKey(const Key('version-m1')));
    expect(m1.data, '0.14.8');
    expect(m1.style!.color, tokens(tester).muted);
    expect(tester.widget<Text>(find.byKey(const Key('version-local'))).data, '0.14.7');
    expect(find.byKey(const Key('version-m2')), findsNothing);
    // At the bottom: below the column's session block.
    expect(tester.getTopLeft(find.byKey(const Key('version-m1'))).dy,
        greaterThan(tester.getBottomLeft(inside('column-m1', find.byType(Text)).first).dy));
  });

  // ---- 打开应用 ----
  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() async {
      for (var i = 0; i < 6; i++) {
        await flush();
      }
    });
    await tester.pump();
  }

  Future<void> openMenu(WidgetTester tester, [String id = 'm1']) async {
    await tester.tap(find.byKey(Key('open-apps-$id')));
    await tester.pump();
    await settle(tester);
  }

  const menu = Key('open-apps-menu');

  void twoApps() => appsOf = {
        'm1': [
          {'app': 'desktop:', 'name': '桌面'},
          {'app': 'com.x.Notes', 'name': 'Notes'},
          {'app': 'com.x.Safari', 'name': 'Safari'},
        ],
      };

  // ---- what is open on each device, listed on its column (session overhaul step 2) ----
  TermList liveTerms(int n, {String id = 'm1', Set<int> dead = const {}}) => TermList(id,
      terms: [for (var i = 1; i <= n; i++) TermRow('term:pty:t$i', 't$i', 'zsh', null, 1, 0, i, dead.contains(i), false)],
      hosts: [TermHost(null, launchers: const ['Terminal'])]);

  List<String?> counts(WidgetTester tester) =>
      [for (final k in ['count-waiting', 'count-busy', 'count-devices']) valueOf(tester, k).data];

  testWidgets('a device\'s running text terminals are listed as dashed cards; a tap opens one; ended ones are not',
      (tester) async {
    final term = FakeTermSessionPort();
    await boot(tester, apps: ['m1/term:pty:t1'], termPort: term);
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists['m1'] = TermList('m1', hosts: [TermHost(null, launchers: const ['Terminal'])]);
    await show(tester);
    final before = counts(tester);
    s.hub!.termLists['m1'] = liveTerms(3, dead: {3});
    s.notifyListeners();
    await tester.pump();
    // t1 is open here: listed once, as itself.
    expect(find.byKey(const Key('block-m1/term:pty:t1')), findsOneWidget);
    final t2 = find.byKey(const Key('block-m1/term:pty:t2'));
    expect(t2, findsOneWidget);
    expect(find.descendant(of: t2, matching: find.text('打开')), findsOneWidget);
    expect(find.byKey(const Key('block-m1/term:pty:t3')), findsNothing, reason: 'ended');
    // Under the pinned 终端 card.
    expect(tester.getTopLeft(find.byKey(const Key('ov-default-m1/terms:'))).dy, lessThan(tester.getTopLeft(t2).dy));
    // The counts row counts sessions, not these.
    expect(counts(tester), before);
    // The counts row's filter keeps only what it counts.
    s.toggleWallFilter(WallFilter.busy);
    await tester.pump();
    expect(t2, findsNothing);
    s.clearWallFilter();
    await tester.pump();
    await tester.tap(t2);
    await tester.runAsync(() async {
      for (var j = 0; j < 8; j++) {
        await flush();
      }
    });
    await tester.pump();
    expect(s.entries.map((e) => e.app), contains('term:pty:t2'));
    expect(t.sent.where((m) => m['cmd'] == 'open_term'), isEmpty);
  });

  testWidgets('a session open on another app stands on its device\'s column, dashed: 在 X 上开着', (tester) async {
    final sync = FakeStateSync(tmp.path)
      ..status = StateStatus.connected
      ..desks = [
        {
          'fp': 'appB',
          'device': 'Mac',
          'at': 200,
          'sessions': [
            {'id': 'm1', 'app': 'com.x', 'name': 'X'},
          ],
        },
      ];
    await boot(tester, stateSync: sync);
    await show(tester);
    final card = inside('column-m1', find.byKey(const Key('block-m1/com.x')));
    expect(card, findsOneWidget);
    expect(find.descendant(of: card, matching: find.textContaining('mini · 在 Mac 上开着')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('打开')), findsOneWidget);
    expect(t.sent.where((m) => m['cmd'] == 'open'), isEmpty);
    await tester.tap(card);
    await settle(tester);
    final open = t.sent.where((m) => m['cmd'] == 'open').single;
    expect((open['id'], open['app']), ('m1', 'com.x'));
  });

  testWidgets('a device shows one 桌面 card however its desktop is had: elsewhere, 常用, 其他', (tester) async {
    twoApps();
    final sync = FakeStateSync(tmp.path)
      ..status = StateStatus.connected
      ..desks = [
        {
          'fp': 'appB',
          'device': 'Mac',
          'at': 200,
          'sessions': [
            {'id': 'm1', 'app': 'desktop:', 'name': '桌面'},
          ],
        },
      ];
    await boot(tester, stateSync: sync);
    s.toggleFavorite('m1', 'desktop:', '桌面');
    await show(tester);
    final column = find.byKey(const Key('column-m1'));
    final desks = find.descendant(of: column, matching: find.text('桌面'));
    void one() {
      expect(desks, findsOneWidget);
      expect(find.byKey(const Key('ov-default-m1/desktop:')), findsNothing);
      expect(find.byKey(const Key('ov-favorite-m1/desktop:')), findsNothing);
    }

    // It is the card in the 桌面 place, and still says who has it open.
    one();
    final card = inside('column-m1', find.byKey(const Key('block-m1/desktop:')));
    expect(find.descendant(of: card, matching: find.textContaining('在 Mac 上开着')), findsOneWidget);
    // Before the device has said its apps.
    final probe = s.probes['m1']!;
    s.probes['m1'] = DeviceProbe(probe.lamp, probe.word);
    s.notifyListeners();
    await tester.pump();
    one();
    s.probes['m1'] = probe;
    // In a project it is not in: still the pinned place, not once more under 「其他」.
    final p = s.createProject('P')!;
    s.addMember(p.id, const AppRef('m1', 'com.x.Notes', 'Notes'));
    s.switchProject(p.id);
    await tester.pump();
    one();
    expect(find.byKey(const Key('column-m1-other')), findsNothing);
    await tester.tap(card);
    await settle(tester);
    final open = t.sent.where((m) => m['cmd'] == 'open').single;
    expect((open['id'], open['app']), ('m1', 'desktop:'));
    // Ends it (its desktop refresh is on a timer), and lets the position saves and the cue run out.
    s.endSession('m1/desktop:');
    await settle(tester);
    await tester.pump(const Duration(seconds: 10));
  });

  testWidgets('打开应用 → 终端 does what the 终端 card does: 新建 while some run, 恢复 opens the list', (tester) async {
    await boot(tester);
    s.prefs.termOpen['m1'] = 'text';
    var restore = false;
    Map<String, Object?> termsOf(Object? req) => {
          'event': 'terms',
          'req': ?req,
          'id': 'm1',
          'terms': [
            if (!restore) {'id': 'term:pty:t1', 'name': 't1', 'command': 'zsh', 'activity': 1, 'dead': false},
          ],
          'hosts': [
            {
              'host': null,
              'launchers': ['Terminal'],
              'saved': [
                if (restore) {'key': 'a', 'name': 'rapp', 'prog': 'claude', 'saved': 1, 'boot': true},
              ],
            },
          ],
        };
    final inner = t.onSend!;
    t.onSend = (m) {
      if (m['cmd'] == 'open_term') {
        t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:n'});
      } else if (m['cmd'] == 'terms') {
        t.emit(termsOf(m['req']));
      } else {
        inner(m);
      }
    };
    await tester.runAsync(() async {
      t.emit(termsOf(null));
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    await show(tester);
    expect(find.byKey(const Key('block-m1/term:pty:t1')), findsOneWidget);
    await openMenu(tester);
    await tester.tap(find.byKey(const Key('open-apps-row-terms:')));
    await settle(tester);
    expect(t.sent.where((m) => m['cmd'] == 'open_term'), hasLength(1));
    expect(s.entries.map((e) => e.app), isNot(contains('term:pty:t1')));
    // Nothing running, some saved before the device started: the restore list, as from the card.
    restore = true;
    await tester.runAsync(() async {
      t.emit(termsOf(null));
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    if (!s.overview) s.toggleOverview();
    await tester.pump();
    await openMenu(tester);
    await tester.tap(find.byKey(const Key('open-apps-row-terms:')));
    await tester.pumpAndSettle();
    expect(find.textContaining('恢复上次的终端'), findsOneWidget);
    expect(t.sent.where((m) => m['cmd'] == 'open_term'), hasLength(1));
  });

  testWidgets('more than 6 open things: 6, then 还有 N 个 unfolds the rest and 收起 folds them; it stays open',
      (tester) async {
    await boot(tester);
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists['m1'] = liveTerms(8);
    await show(tester);
    int shown() => inside(
            'column-m1',
            find.byWidgetPredicate(
                (w) => w.key is ValueKey<String> && (w.key! as ValueKey<String>).value.startsWith('block-m1/term:')))
        .evaluate()
        .length;
    expect(shown(), 6);
    // The most recently active first.
    expect(find.byKey(const Key('block-m1/term:pty:t8')), findsOneWidget);
    expect(find.byKey(const Key('block-m1/term:pty:t1')), findsNothing);
    final more = find.byKey(const Key('column-m1-term-more'));
    expect(find.descendant(of: more, matching: find.text('还有 2 个')), findsOneWidget);
    await tester.ensureVisible(more);
    await tester.pump();
    await tester.tap(more);
    await tester.pump();
    expect(shown(), 8);
    expect(find.descendant(of: more, matching: find.text('收起')), findsOneWidget);
    // The terminals' own 「还有 N 个」, under 终端 (card-groups spec: each group folds alone).
    expect(s.columnMoreOpen('m1-term'), isTrue);
    s.notifyListeners();
    await tester.pump();
    expect(shown(), 8, reason: 'it stays open');
    await tester.ensureVisible(more);
    await tester.pump(); // lay out at the new scroll offset before tapping
    await tester.tap(more);
    await tester.pump();
    expect(shown(), 6);
    expect(find.descendant(of: more, matching: find.text('还有 2 个')), findsOneWidget);
  });

  group('fold by attention', () {
    TermList hot(int n, Map<int, String> ps) => TermList('m1',
        terms: [
          for (var i = 1; i <= n; i++)
            TermRow('term:pty:t$i', 't$i', 'zsh', null, 1, 0, i, false, false,
                ps: ps[i] == null ? null : TermPs(ps[i]!)),
        ],
        hosts: [TermHost(null, launchers: const ['Terminal'])]);
    Finder card(int i) => find.byKey(Key('block-m1/term:pty:t$i'));
    String moreText(WidgetTester tester) => tester
        .widgetList<Text>(find.descendant(of: find.byKey(const Key('column-m1-term-more')), matching: find.byType(Text)))
        .first
        .data!;

    testWidgets('a working terminal past the first 6 shows without unfolding', (tester) async {
      await boot(tester);
      s.prefs.termOpen['m1'] = 'text';
      s.hub!.termLists['m1'] = hot(8, {1: 'working'});
      await show(tester);
      // It shows with the 5 newest; the 2 oldest idle ones fold.
      expect(card(1), findsOneWidget);
      expect(card(2), findsNothing);
      expect(card(3), findsNothing);
      expect(moreText(tester), '还有 2 个');
    });

    testWidgets('one that stops working stays while 全景 is looked at, and folds when it comes back', (tester) async {
      await boot(tester);
      s.prefs.termOpen['m1'] = 'text';
      // t2..t7 were looked at today: with them 6 matter, so t1 has no filler place to keep once it stops.
      for (var i = 2; i <= 7; i++) {
        s.cardMemory.noteViewed('m1/term:pty:t$i', s.now().millisecondsSinceEpoch);
      }
      s.hub!.termLists['m1'] = hot(8, {1: 'working'});
      await show(tester);
      expect(card(1), findsOneWidget);
      expect(moreText(tester), '还有 1 个');
      s.hub!.termLists['m1'] = hot(8, {});
      s.notifyListeners();
      await tester.pump();
      expect(card(1), findsOneWidget, reason: 'nothing leaves while it is looked at');
      s.toggleOverview();
      await tester.pump();
      s.toggleOverview();
      await tester.pump();
      expect(s.overview, isTrue);
      expect(card(1), findsNothing);
      expect(moreText(tester), '还有 2 个');
    });

    testWidgets('a card keeps its place when another becomes busier', (tester) async {
      await boot(tester);
      s.prefs.termOpen['m1'] = 'text';
      s.hub!.termLists['m1'] = hot(6, {});
      await show(tester);
      double y(int i) => tester.getTopLeft(card(i)).dy;
      final before = [for (var i = 1; i <= 6; i++) y(i)];
      // t1 starts working and has the newest output: it does not jump to the top.
      s.hub!.termLists['m1'] = TermList('m1',
          terms: [
            for (var i = 1; i <= 6; i++)
              TermRow('term:pty:t$i', 't$i', 'zsh', null, 1, 0, i == 1 ? 99 : i, false, false,
                  ps: i == 1 ? const TermPs('working') : null),
          ],
          hosts: [TermHost(null, launchers: const ['Terminal'])]);
      s.toggleOverview();
      await tester.pump();
      s.toggleOverview();
      await tester.pump();
      expect([for (var i = 1; i <= 6; i++) y(i)], before);
    });

    testWidgets('a terminal looked at in the last 24 hours stays out of the fold', (tester) async {
      await boot(tester);
      s.prefs.termOpen['m1'] = 'text';
      s.cardMemory.noteViewed('m1/term:pty:t1', s.now().millisecondsSinceEpoch);
      s.hub!.termLists['m1'] = hot(8, {});
      await show(tester);
      expect(card(1), findsOneWidget);
      expect(moreText(tester), '还有 2 个');
    });
  });

  group('terminals opened by a command', () {
    /// t1 … t[n] on m1, the last the most recently active; [by]: which one opened which.
    TermList opened(int n, Map<int, TermBy> by) => TermList('m1',
        terms: [
          for (var i = 1; i <= n; i++) TermRow('term:pty:t$i', 't$i', 'zsh', null, 1, 0, i, false, false, by: by[i]),
        ],
        hosts: [TermHost(null, launchers: const ['Terminal'])]);
    TermBy on(int i, {String dev = 'm1', String? name}) => TermBy(dev, 'term:pty:t$i', name ?? 't$i');
    Finder card(int i) => find.byKey(Key('block-m1/term:pty:t$i'));
    Finder says(int i, String word) => find.descendant(of: card(i), matching: find.textContaining(word));

    testWidgets('one is right under the terminal that opened it, 16 further in', (tester) async {
      await boot(tester);
      s.prefs.termOpen['m1'] = 'text';
      s.hub!.termLists['m1'] = opened(3, {});
      await show(tester);
      Rect at(int i) => tester.getRect(card(i));
      final left = at(1).left, right = at(1).right;
      // No by: the most recently active first, all in line.
      expect(at(3).top, lessThan(at(2).top));
      expect(at(2).top, lessThan(at(1).top));
      expect({for (var i = 1; i <= 3; i++) at(i).left}, {left});
      s.hub!.termLists['m1'] = opened(3, {3: on(1)});
      s.notifyListeners();
      await tester.pump();
      expect(at(2).top, lessThan(at(1).top));
      expect(at(3).top, moreOrLessEquals(at(1).bottom + 8));
      expect((at(1).left, at(3).left, at(3).right), (left, left + 16, right));
      expect(find.textContaining(RegExp('由 .+ 开的')), findsNothing);
      // The places kept for the cards are as they were.
      s.hub!.termLists['m1'] = opened(3, {});
      s.notifyListeners();
      await tester.pump();
      expect(at(3).top, lessThan(at(2).top));
      expect(at(2).top, lessThan(at(1).top));
    });

    testWidgets('its parent under 还有 N 个: in line with the others, and the words, with the name it has now',
        (tester) async {
      await boot(tester);
      s.prefs.termOpen['m1'] = 'text';
      s.hub!.termLists['m1'] = opened(8, {8: on(1, name: 'old name')});
      await show(tester);
      expect(card(1), findsNothing);
      expect(tester.getTopLeft(card(8)).dx, tester.getTopLeft(card(7)).dx);
      expect(says(8, '由 t1 开的'), findsOneWidget);
      // Unfolded, the two are still in two parts.
      // The terminals fold under 终端 on their own (card-groups spec).
      s.openColumnMore('m1-term', true);
      await tester.pump();
      expect(card(1), findsOneWidget);
      expect(tester.getTopLeft(card(8)).dx, tester.getTopLeft(card(1)).dx);
      expect(says(8, '由 t1 开的'), findsOneWidget);
    });

    // The cards under 终端 are one level in (card-groups spec): 204 wide, not 220.
    testWidgets('the words are whole on a 204 card beside program, status and name; the others are as tall as before',
        (tester) async {
      await boot(tester);
      s.prefs.termOpen['m1'] = 'text';
      // The six that work show; t1 and t2 fold.
      s.hub!.termLists['m1'] = TermList('m1', terms: [
        for (var i = 1; i <= 8; i++)
          TermRow('term:pty:t$i', i == 1 ? 'boss' : 'terminal $i', 'zsh', null, 1, 0, i, false, false,
              fg: 'claude',
              title: 'Task $i',
              ps: i > 2 ? const TermPs('working', progress: 42) : null,
              by: switch (i) { 8 => on(1), 7 => on(9, name: 'boss'), _ => null }),
      ], hosts: [
        TermHost(null, launchers: const ['Terminal']),
      ]);
      await show(tester);
      expect(card(1), findsNothing);
      for (final (i, word) in [(8, '由 boss 开的'), (7, '原来由 boss 开的')]) {
        // One level in: 16 narrower than its column (220 at the least; the wall stretches it).
        expect(tester.getSize(card(i)).width, tester.getSize(find.byKey(const Key('column-m1'))).width - 16);
        expect(tester.getSize(card(i)).width, greaterThanOrEqualTo(204));
        expect(find.descendant(of: card(i), matching: find.text('claude · 在干活 42% · terminal $i')), findsOneWidget);
        final words = find.descendant(of: card(i), matching: find.text(word));
        expect(tester.renderObject<RenderParagraph>(words).didExceedMaxLines, isFalse, reason: word);
        expect(tester.getBottomLeft(words).dy, lessThanOrEqualTo(tester.getBottomLeft(card(i)).dy));
        expect(tester.getSize(card(i)).height, greaterThan(sessionBlockHeight));
      }
      expect(tester.getSize(card(6)).height, sessionBlockHeight);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a note and the words: a line each, both spoken, the words in the long-press detail too', (tester) async {
      await boot(tester);
      s.prefs.termOpen['m1'] = 'text';
      s.hub!.labels['m1'] = const LabelTable(1, {
        'term:pty:t2': SessionLabel(note: '只有备注'),
        'term:pty:t3': SessionLabel(note: '周五前'),
      });
      s.hub!.termLists['m1'] = opened(3, {3: on(9, name: 'boss')});
      await show(tester);
      final c = tester.getRect(card(3));
      final note = tester.getRect(find.text('周五前')), words = tester.getRect(find.text('原来由 boss 开的'));
      expect(words.top, greaterThanOrEqualTo(note.bottom));
      expect(words.bottom, lessThanOrEqualTo(c.bottom));
      expect(c.height, greaterThan(sessionBlockNoteHeight));
      expect((tester.getSize(card(2)).height, tester.getSize(card(1)).height), (sessionBlockNoteHeight, sessionBlockHeight));
      expect(tester.takeException(), isNull);
      expect(find.bySemanticsLabel(RegExp('^t3，.*周五前，原来由 boss 开的')), findsOneWidget);
      await tester.longPress(card(3));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      await tester.tap(find.byKey(const Key('menu-detail')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(inside('card-detail', find.text('原来由 boss 开的')), findsOneWidget);
    });

    testWidgets('the parent goes by its label, else its name now, else its name then; not by its program\'s title',
        (tester) async {
      await boot(tester);
      TermList list({required bool boss}) => TermList('m1', terms: [
            if (boss) TermRow('term:pty:t1', 'boss', 'zsh', null, 1, 0, 1, false, false, title: 'Fix the login'),
            TermRow('term:pty:t2', 't2', 'zsh', null, 1, 0, 1, false, false, by: on(1, name: 'old name')),
          ]);
      String? name() => s.termByOf('m1', 'term:pty:t2')?.name;
      s.hub!.termLists['m1'] = list(boss: true);
      expect(name(), 'boss');
      s.hub!.labels['m1'] = const LabelTable(1, {'term:pty:t1': SessionLabel(note: '周五前')});
      expect(name(), 'boss');
      s.hub!.termLists['m1'] = list(boss: false);
      expect(name(), 'old name');
      s.hub!.labels['m1'] = const LabelTable(2, {'term:pty:t1': SessionLabel(title: '发版')});
      expect(name(), '发版');
      s.hub!.termLists['m1'] = list(boss: true);
      expect(name(), '发版');
    });

    testWidgets('its parent in another project: the words; its parent gone: 原来由', (tester) async {
      await boot(tester);
      s.prefs.termOpen['m1'] = 'text';
      s.hub!.termLists['m1'] = opened(3, {2: on(1), 3: on(9, name: 'boss')});
      final a = s.createProject('甲')!;
      s.addMember(a.id, const AppRef('m1', 'term:pty:t2', 't2'));
      s.addMember(a.id, const AppRef('m1', 'term:pty:t3', 't3'));
      s.switchProject(a.id);
      await show(tester);
      expect(card(1), findsNothing);
      expect(says(2, '由 t1 开的'), findsOneWidget);
      expect(says(3, '原来由 boss 开的'), findsOneWidget);
      expect(tester.getTopLeft(card(2)).dx, tester.getTopLeft(card(3)).dx);
      // Lets the position saves and the cue run out.
      await tester.pump(const Duration(seconds: 10));
    });

    testWidgets('a list that is not there, off or an error does not say whether the parent lives', (tester) async {
      await boot(tester);
      s.hub!.termLists['m1'] = opened(1, {});
      expect((s.parentLives(on(1)), s.parentLives(on(2)), s.parentLives(on(1, dev: 'm9'))), (true, false, null));
      s.hub!.termLists['m1'] = const TermList('m1', off: true);
      expect(s.parentLives(on(1)), isNull);
      s.hub!.termLists['m1'] = const TermList('m1', error: 'timed out');
      expect(s.parentLives(on(1)), isNull);
    });
  });

  testWidgets('in a project: a device shows for a running terminal of the project; the rest fold into 其他 N',
      (tester) async {
    await boot(tester);
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists['m1'] = liveTerms(3);
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'term:pty:t1', 't1'));
    s.switchProject(a.id);
    await show(tester);
    expect(find.byKey(const Key('column-m1')), findsOneWidget, reason: 't1 is in 甲, though not open here');
    final t1 = find.byKey(const Key('block-m1/term:pty:t1'));
    expect(t1, findsOneWidget);
    expect(find.byKey(const Key('block-m1/term:pty:t2')), findsNothing);
    final other = find.byKey(const Key('column-m1-other'));
    expect(find.descendant(of: other, matching: find.text('其他 2')), findsOneWidget);
    expect(tester.getTopLeft(other).dy, greaterThan(tester.getTopLeft(t1).dy));
    // The project counts its sessions, as before: none is open.
    expect(inside('count-project', find.text('0 个会话')), findsOneWidget);
    await tester.ensureVisible(other);
    await tester.tap(other);
    await tester.pump();
    expect(find.byKey(const Key('block-m1/term:pty:t2')), findsOneWidget);
    expect(find.byKey(const Key('block-m1/term:pty:t3')), findsOneWidget);
    // Another scope and back: folded again.
    s.switchFreeZone();
    s.switchProject(a.id);
    await tester.pump();
    expect(find.byKey(const Key('block-m1/term:pty:t2')), findsNothing);
    // Out of the project, nothing is folded away.
    s.leaveProject();
    await tester.pump();
    expect(find.byKey(const Key('column-m1-other')), findsNothing);
    expect(find.byKey(const Key('block-m1/term:pty:t2')), findsOneWidget);
  });

  testWidgets('in a project: every member stands on its device, open or not; an offline device\'s does not open',
      (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'gpu'},
    ];
    offline = {'m2'};
    await boot(tester);
    s.prefs.termOpen['m1'] = 'text';
    s.hub!.termLists['m1'] = TermList('m1', hosts: [TermHost(null, launchers: const ['Terminal'])]);
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'com.x.Notes', '备忘录'));
    s.addMember(a.id, const AppRef('m1', 'term:pty:gone', '旧终端'));
    s.addMember(a.id, const AppRef('m2', 'com.x.Mail', '邮件'));
    // A 常用 that is a member too stands once, as the member.
    s.toggleFavorite('m1', 'com.x.Notes', '备忘录');
    s.switchProject(a.id);
    await show(tester);
    final notes = inside('column-m1', find.byKey(const Key('block-m1/com.x.Notes')));
    expect(notes, findsOneWidget);
    expect(find.descendant(of: notes, matching: find.text('备忘录')), findsOneWidget);
    expect(find.descendant(of: notes, matching: find.text('打开')), findsOneWidget);
    expect(find.byKey(const Key('ov-favorite-m1/com.x.Notes')), findsNothing);
    // A terminal member that is gone stands as no card: one line at the column's end (SF-261218-04).
    expect(find.byKey(const Key('block-m1/term:pty:gone')), findsNothing);
    expect(inside('column-m1', find.text('已结束 1 个')), findsOneWidget);
    // gpu is off line: its column is there for its member, which does not open.
    final mail = inside('column-m2', find.byKey(const Key('block-m2/com.x.Mail')));
    expect(mail, findsOneWidget);
    expect(find.descendant(of: mail, matching: find.text('打开')), findsNothing);
    // The project counts its sessions, as before: none is open.
    expect(inside('count-project', find.text('0 个会话')), findsOneWidget);
    t.sent.clear();
    await tester.tap(notes);
    await settle(tester);
    final open = t.sent.where((m) => m['cmd'] == 'open').single;
    expect((open['id'], open['app']), ('m1', 'com.x.Notes'));
    // 全部 lists what is open, not every member.
    s.leaveProject();
    await tester.pump();
    expect(find.byKey(const Key('block-m1/term:pty:gone')), findsNothing);
    expect(find.byKey(const Key('block-m2/com.x.Mail')), findsNothing);
  });

  testWidgets('★ go one level in right under the card of how they open: 桌面, or 终端 for a terminal (SF-261213-21)',
      (tester) async {
    twoApps();
    await boot(tester, apps: ['m1/com.x.Safari']);
    s.hub!.termLists['m1'] = const TermList('m1');
    s.toggleFavorite('m1', 'com.x.Notes', 'Notes');
    s.toggleFavorite('m1', 'term:pty:z', 'z');
    await show(tester);
    double x(String k) => tester.getTopLeft(find.byKey(Key(k))).dx;
    double y(String k) => tester.getTopLeft(find.byKey(Key(k))).dy;
    expect(inside('column-m1-desk', find.byKey(const Key('ov-favorite-m1/com.x.Notes'))), findsOneWidget);
    expect(x('ov-favorite-m1/com.x.Notes'), x('ov-default-m1/desktop:') + termIndent);
    // Pinned: right under 桌面, above what is open (SF-261213-21; before, after it).
    expect(y('ov-favorite-m1/com.x.Notes'), lessThan(y('block-m1/com.x.Safari')));
    expect(inside('column-m1-term', find.byKey(const Key('ov-favorite-m1/term:pty:z'))), findsOneWidget);
    expect(x('ov-favorite-m1/term:pty:z'), x('ov-default-m1/terms:') + termIndent);
    expect(find.text('常用'), findsNothing);
  });

  testWidgets('every device column starts with 终端, then 桌面; neither repeats under 常用', (tester) async {
    twoApps();
    await boot(tester, apps: ['m1/com.x.Safari']);
    s.hub!.termLists['m1'] = const TermList('m1');
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    s.toggleFavorite('m1', 'desktop:', '桌面');
    await show(tester);
    double y(String k) => tester.getTopLeft(find.byKey(Key(k))).dy;
    expect(y('ov-default-m1/terms:'), lessThan(y('ov-default-m1/desktop:')));
    expect(y('ov-default-m1/desktop:'), lessThan(y('block-m1/com.x.Safari')));
    expect(find.byKey(const Key('ov-favorite-m1/terms:')), findsNothing);
    expect(find.byKey(const Key('ov-favorite-m1/desktop:')), findsNothing);
    expect(find.text('常用'), findsNothing);
    expect(find.text('没有打开的 app'), findsNothing);
    expect(find.bySemanticsLabel('桌面，图形界面，点按打开'), findsOneWidget);
  });

  testWidgets('an open 桌面 takes the second place; a device without terminals has no 终端 card', (tester) async {
    twoApps();
    await boot(tester, apps: ['m1/com.x.Safari', 'm1/desktop:']);
    s.hub!.termLists['m1'] = const TermList('m1');
    await show(tester);
    double y(String k) => tester.getTopLeft(find.byKey(Key(k))).dy;
    expect(y('ov-default-m1/terms:'), lessThan(y('block-m1/desktop:')));
    expect(y('block-m1/desktop:'), lessThan(y('block-m1/com.x.Safari')));
    expect(find.byKey(const Key('ov-default-m1/desktop:')), findsNothing);
    s.hub!.termLists['m1'] = const TermList('m1', off: true);
    s.notifyListeners();
    await tester.pump();
    expect(find.byKey(const Key('ov-default-m1/terms:')), findsNothing);
  });

  testWidgets('打开应用 sits right of the version on remote columns only; no more 打开 app', (tester) async {
    hubVersion = '0.14.7';
    versions = {'m1': '0.14.8'};
    await boot(tester, apps: []);
    await show(tester);
    final link = find.byKey(const Key('open-apps-m1'));
    expect(link, findsOneWidget);
    expect(find.byKey(const Key('open-apps-local')), findsNothing);
    expect(find.byKey(const Key('open-app-m1')), findsNothing);
    expect(find.text('打开 app'), findsNothing);
    final v = tester.getCenter(find.byKey(const Key('version-m1')));
    expect((tester.getCenter(link).dy - v.dy).abs(), lessThan(4));
    expect(tester.getTopRight(link).dx, moreOrLessEquals(tester.getTopRight(find.byKey(const Key('column-m1'))).dx, epsilon: 1));
    expect(tester.getSize(link).height, greaterThanOrEqualTo(48));
  });

  testWidgets('an offline device: 打开应用 does not open', (tester) async {
    offline = {'m1'};
    await boot(tester, apps: []);
    await show(tester);
    await tester.tap(find.byKey(const Key('open-apps-m1')), warnIfMissed: false);
    await tester.pump();
    expect(find.byKey(menu), findsNothing);
  });

  testWidgets('the menu groups the apps; a tap opens one and closes the menu', (tester) async {
    twoApps();
    await boot(tester, apps: []);
    await show(tester);
    await openMenu(tester);
    expect(find.byKey(menu), findsOneWidget);
    // 屏幕 is called 桌面 now, as the overview's card (SF-261212-13).
    expect(find.text('屏幕'), findsNothing);
    expect(find.byKey(const Key('open-apps-group-桌面')), findsOneWidget);
    expect(find.text('正在运行'), findsOneWidget);
    expect(find.byKey(const Key('open-apps-star-desktop:')), findsOneWidget);
    await tester.tap(find.byKey(const Key('open-apps-row-com.x.Notes')));
    await settle(tester);
    expect(s.entries.map((e) => e.app), contains('com.x.Notes'));
    expect(find.byKey(menu), findsNothing);
  });

  testWidgets('an open app reads 已打开 and a tap switches to it', (tester) async {
    twoApps();
    await boot(tester, apps: ['m1/com.x.Safari']);
    await show(tester);
    await openMenu(tester);
    expect(find.descendant(of: find.byKey(const Key('open-apps-row-com.x.Safari')), matching: find.text('连接中')), findsOneWidget);
    frame(1);
    await settle(tester);
    expect(find.descendant(of: find.byKey(const Key('open-apps-row-com.x.Safari')), matching: find.text('已打开')), findsOneWidget);
    await tester.tap(find.byKey(const Key('open-apps-row-com.x.Safari')));
    await settle(tester);
    expect(s.currentKey, 'm1/com.x.Safari');
    expect(s.entries.where((e) => e.app == 'com.x.Safari'), hasLength(1));
  });

  testWidgets('the star toggles 常用 and keeps the menu open', (tester) async {
    twoApps();
    await boot(tester, apps: []);
    await show(tester);
    await openMenu(tester);
    await tester.tap(find.byKey(const Key('open-apps-star-com.x.Notes')));
    await tester.pump();
    expect(s.isFavorite('m1', 'com.x.Notes'), isTrue);
    expect(find.byKey(menu), findsOneWidget);
    await tester.tap(find.byKey(const Key('open-apps-star-com.x.Notes')));
    await tester.pump();
    expect(s.isFavorite('m1', 'com.x.Notes'), isFalse);
  });

  testWidgets('typing filters; Return opens the first match; no match does nothing', (tester) async {
    twoApps();
    await boot(tester, apps: []);
    await show(tester);
    await openMenu(tester);
    await tester.enterText(find.byKey(const Key('open-apps-filter')), 'zzz');
    await tester.pump();
    expect(find.text('没有匹配的应用'), findsOneWidget);
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await settle(tester);
    expect(find.byKey(menu), findsOneWidget);
    await tester.enterText(find.byKey(const Key('open-apps-filter')), 'saf');
    await tester.pump();
    expect(find.byKey(const Key('open-apps-row-com.x.Notes')), findsNothing);
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await settle(tester);
    expect(s.entries.map((e) => e.app), contains('com.x.Safari'));
    expect(find.byKey(menu), findsNothing);
  });

  testWidgets('arrow keys move the pick; Escape closes', (tester) async {
    twoApps();
    await boot(tester, apps: []);
    await show(tester);
    await openMenu(tester);
    await tester.showKeyboard(find.byKey(const Key('open-apps-filter')));
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.pump();
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await settle(tester);
    expect(s.entries.map((e) => e.app), ['com.x.Notes']);
    await openMenu(tester);
    expect(find.byKey(menu), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.byKey(menu), findsNothing);
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  testWidgets('设备详情 goes to the device panel; no field asks for an app id', (tester) async {
    twoApps();
    osOf = {'m1': 'macos'};
    await boot(tester, apps: []);
    await show(tester);
    await openMenu(tester);
    expect(find.byKey(const Key('open-apps-bundle')), findsNothing);
    expect(find.descendant(of: find.byKey(menu), matching: find.byType(TextField)), findsOneWidget);
    expect(find.textContaining('包名'), findsNothing);
    await tester.tap(find.byKey(const Key('open-apps-details')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    expect(s.panel, PanelTab.devices);
    expect(s.deviceTab, 'm1');
    expect(find.byKey(menu), findsNothing);
  });

  testWidgets('the menu ranks ★ 常用, 经常打开, 正在运行; an app opened before starts with one tap', (tester) async {
    appsOf = {
      'm1': [
        {'app': 'desktop:', 'name': '桌面'},
        {'app': 'com.x.Notes', 'name': 'Notes'},
        {'app': 'com.x.Safari', 'name': 'Safari'},
        {'app': 'com.x.Run', 'name': 'Run'},
      ],
    };
    osOf = {'m1': 'macos'};
    await boot(tester, apps: []);
    final at = DateTime(2026, 12, 1);
    for (var i = 0; i < 3; i++) {
      s.appOpens.note('m1', 'com.y.Mail', 'Mail', at);
    }
    s.appOpens.note('m1', 'com.x.Notes', 'Notes', at);
    s.toggleFavorite('m1', 'com.x.Safari', 'Safari');
    await show(tester);
    await openMenu(tester);
    double y(Finder f) => tester.getTopLeft(f).dy;
    Finder title(String w) => find.descendant(of: find.byKey(menu), matching: find.text(w));
    Finder row(String app) => find.byKey(Key('open-apps-row-$app'));
    final desk = find.byKey(const Key('open-apps-group-桌面'));
    expect(y(desk), lessThan(y(row('desktop:'))));
    expect(y(row('desktop:')), lessThan(y(title('常用'))));
    expect(y(title('常用')), lessThan(y(title('经常打开'))));
    // The ranked groups are parts of 桌面: their titles and rows one level in; 桌面's own row is not.
    double x(Finder f) => tester.getTopLeft(f).dx;
    final deskWord = find.descendant(of: desk, matching: find.text('桌面'));
    for (final w in ['常用', '经常打开', '正在运行']) {
      expect(x(title(w)), x(deskWord) + subGroupIndent, reason: w);
    }
    double lamp(String app) => x(find.descendant(of: row(app), matching: find.byType(StatusLamp)));
    expect(lamp('com.x.Safari'), lamp('desktop:') + subGroupIndent);
    expect(y(title('经常打开')), lessThan(y(title('正在运行'))));
    expect(y(row('com.x.Safari')), lessThan(y(row('com.y.Mail'))));
    expect(y(row('com.y.Mail')), lessThan(y(row('com.x.Notes'))));
    expect(y(row('com.x.Notes')), lessThan(y(row('com.x.Run'))));
    // Mail is not running: it says so, and a tap starts it under its name.
    expect(find.descendant(of: row('com.y.Mail'), matching: find.text('没在运行')), findsOneWidget);
    expect(find.descendant(of: row('com.x.Run'), matching: find.text('没在运行')), findsNothing);
    await tester.tap(row('com.y.Mail'));
    await settle(tester);
    expect(t.sent.lastWhere((m) => m['cmd'] == 'open'), allOf(containsPair('id', 'm1'), containsPair('app', 'com.y.Mail')));
    expect(s.entries.firstWhere((e) => e.app == 'com.y.Mail').appName, 'Mail');
    expect(s.openedApps('m1').first.count, 4);
  });

  testWidgets('a Mac that lists its installed apps: 其他应用 at the end, found by the filter, one tap starts one',
      (tester) async {
    twoApps();
    osOf = {'m1': 'macos'};
    capsOf = {'m1': {'graphical': true, 'installed': true}};
    installedOf = {
      'm1': [
        {'app': 'com.x.Safari', 'name': 'Safari', 'uses': 9, 'last': 300},
        {'app': 'com.apple.Numbers', 'name': 'Numbers', 'uses': 2, 'last': 200},
        {'app': 'com.apple.Keynote', 'name': 'Keynote'},
      ],
    };
    await boot(tester, apps: []);
    await show(tester);
    await openMenu(tester);
    expect(t.sent.where((m) => m['cmd'] == 'installed'), isNotEmpty);
    double y(Finder f) => tester.getTopLeft(f).dy;
    Finder title(String w) => find.descendant(of: find.byKey(menu), matching: find.text(w));
    Finder row(String app) => find.byKey(Key('open-apps-row-$app'));
    expect(y(title('正在运行')), lessThan(y(title('其他应用'))));
    expect(y(row('com.apple.Numbers')), lessThan(y(row('com.apple.Keynote'))));
    // Safari runs: listed once, under 正在运行.
    expect(row('com.x.Safari'), findsOneWidget);
    expect(y(row('com.x.Safari')), lessThan(y(title('其他应用'))));
    expect(find.text('com.apple.Numbers'), findsNothing);
    await tester.enterText(find.descendant(of: find.byKey(menu), matching: find.byType(TextField)), 'num');
    await tester.pump();
    expect(row('com.apple.Numbers'), findsOneWidget);
    expect(row('com.apple.Keynote'), findsNothing);
    await tester.tap(row('com.apple.Numbers'));
    await settle(tester);
    expect(t.sent.lastWhere((m) => m['cmd'] == 'open'), allOf(containsPair('id', 'm1'), containsPair('app', 'com.apple.Numbers')));
    expect(s.entries.firstWhere((e) => e.app == 'com.apple.Numbers').appName, 'Numbers');
  });

  testWidgets('an older Mac, or one that does not list installed apps, is never asked for them', (tester) async {
    twoApps();
    osOf = {'m1': 'macos'};
    await boot(tester, apps: []);
    await show(tester);
    await openMenu(tester);
    expect(t.sent.where((m) => m['cmd'] == 'installed'), isEmpty);
    expect(find.text('其他应用'), findsNothing);
  });

  testWidgets('a Linux device lists only what runs: apps opened before are not offered', (tester) async {
    twoApps();
    osOf = {'m1': 'linux'};
    await boot(tester, apps: []);
    s.appOpens.note('m1', 'linux:42:7', 'Gedit', DateTime(2026, 12, 1));
    s.appOpens.note('m1', 'com.x.Notes', 'Notes', DateTime(2026, 12, 1));
    await show(tester);
    await openMenu(tester);
    expect(find.byKey(const Key('open-apps-row-linux:42:7')), findsNothing);
    expect(find.text('Gedit'), findsNothing);
    expect(find.byKey(const Key('open-apps-row-com.x.Notes')), findsOneWidget);
    expect(find.text('经常打开'), findsOneWidget);
  });

  testWidgets('apps not read yet: 正在读取…', (tester) async {
    await boot(tester, apps: []);
    s.probes.remove('m1');
    t.onSend = (m) {}; // the probe never answers
    await show(tester);
    await openMenu(tester);
    expect(find.text('正在读取…'), findsOneWidget);
  });

  testWidgets('near the bottom the menu opens upward and stays on screen', (tester) async {
    twoApps();
    await boot(tester, apps: []); // the default 终端 and 桌面 cards push the link down
    // Just tall enough to show the link (every column's header carries the 44 fold button).
    const h = 360.0;
    tester.view.physicalSize = const Size(1194, h);
    addTearDown(tester.view.resetPhysicalSize);
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: h, child: Overview(state: s))));
    await tester.pump();
    await openMenu(tester);
    final r = tester.getRect(find.byKey(menu));
    final link = tester.getRect(find.byKey(const Key('open-apps-m1')));
    expect(link.bottom, lessThanOrEqualTo(h), reason: 'the link is on screen');
    expect(link.bottom, greaterThan(h - 200), reason: 'the link is near the bottom');
    expect(r.bottom, lessThanOrEqualTo(link.top + 1));
    expect(r.top, greaterThanOrEqualTo(0));
    expect(r.right, moreOrLessEquals(link.right, epsilon: 1));
    expect(r.width, 290);
  });

  testWidgets('the menu fills in place when the apps arrive; a pick made before keeps its app', (tester) async {
    twoApps();
    await boot(tester, apps: []);
    s.hub!.termLists['m1'] = const TermList('m1');
    s.probes.remove('m1');
    final send = t.onSend!;
    Map<String, dynamic>? held;
    t.onSend = (m) => m['cmd'] == 'apps' ? held = m : send(m);
    await show(tester);
    await openMenu(tester);
    expect(find.text('正在读取…'), findsOneWidget);
    expect(find.byKey(const Key('open-apps-row-terms:')), findsOneWidget);
    await tester.showKeyboard(find.byKey(const Key('open-apps-filter')));
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown); // picks 终端, the only row
    t.onSend = send;
    send(held!);
    await settle(tester);
    expect(find.text('正在读取…'), findsNothing);
    expect(find.byKey(const Key('open-apps-row-com.x.Notes')), findsOneWidget);
    // 桌面 now sits below 终端: Return still opens 终端, the row picked first.
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await settle(tester);
    expect(find.byKey(menu), findsNothing);
    expect(s.entries.map((e) => e.app), isNot(contains('desktop:')));
  });

  testWidgets('a text-only device: the 终端 group plus why there are no apps', (tester) async {
    capsOf = {'m1': {'graphical': false}};
    await boot(tester, apps: []);
    s.hub!.termLists['m1'] = const TermList('m1');
    await show(tester);
    await openMenu(tester);
    expect(find.byKey(const Key('open-apps-row-terms:')), findsOneWidget);
    expect(find.byKey(const Key('open-apps-group-桌面')), findsNothing);
    expect(find.text('这台设备支持文本终端和端口分享，暂不提供应用画面'), findsOneWidget);
  });

  testWidgets('the device goes offline while the menu is open: the reason shows, nothing opens', (tester) async {
    twoApps();
    await boot(tester, apps: []);
    await show(tester);
    await openMenu(tester);
    offline = {'m1'};
    s.probe('m1');
    await settle(tester);
    expect(find.byKey(menu), findsOneWidget);
    expect(find.textContaining('连接'), findsWidgets);
    await tester.tap(find.byKey(const Key('open-apps-row-com.x.Notes')));
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await settle(tester);
    expect(s.entries, isEmpty);
    expect(find.byKey(menu), findsOneWidget);
  });

  testWidgets('arrow keys keep the pick in view across group titles', (tester) async {
    appsOf = {
      'm1': [
        {'app': 'desktop:', 'name': '桌面'},
        for (var i = 0; i < 20; i++) {'app': 'com.x.A$i', 'name': 'App $i'},
      ],
    };
    await boot(tester, apps: []);
    s.hub!.termLists['m1'] = const TermList('m1');
    await show(tester);
    await openMenu(tester);
    await tester.showKeyboard(find.byKey(const Key('open-apps-filter')));
    for (var i = 0; i < 14; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
      await tester.pump();
    }
    final view = tester.getRect(find.descendant(of: find.byKey(menu), matching: find.byType(SingleChildScrollView)));
    final row = tester.getRect(find.byKey(const Key('open-apps-row-com.x.A12')));
    expect(row.top, greaterThanOrEqualTo(view.top - 0.5));
    expect(row.bottom, lessThanOrEqualTo(view.bottom + 0.5));
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await settle(tester);
    expect(s.entries.map((e) => e.app), ['com.x.A12']);
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  testWidgets('the link reads 打开应用，<name> and has a tap action', (tester) async {
    final handle = tester.ensureSemantics();
    twoApps();
    await boot(tester, apps: []);
    await show(tester);
    expect(tester.getSemantics(find.byKey(const Key('open-apps-m1'))),
        matchesSemantics(label: '打开应用，mini', isButton: true, hasEnabledState: true, isEnabled: true, hasTapAction: true));
    handle.dispose();
  });

  testWidgets('Linux: 打开应用 menu keeps desktop row height, hover pick, star + Esc and narrow bounds', (tester) async {
    twoApps();
    await boot(tester, apps: []);
    tester.view.physicalSize = const Size(340, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: 340, height: 800, child: Overview(state: s))));
    await tester.pump();
    await openMenu(tester);
    final menuRect = tester.getRect(find.byKey(menu));
    expect(menuRect.left, greaterThanOrEqualTo(8));
    expect(menuRect.right, lessThanOrEqualTo(332));
    expect(tester.getSize(find.byKey(const Key('open-apps-row-com.x.Notes'))).height, 32);
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: Offset.zero);
    addTearDown(mouse.removePointer);
    await tester.pump();
    await mouse.moveTo(tester.getCenter(find.descendant(of: find.byKey(const Key('open-apps-row-com.x.Safari')), matching: find.text('Safari'))));
    await tester.pump();
    expect(
      find.descendant(of: find.byKey(const Key('open-apps-row-com.x.Safari')), matching: find.text('打开')),
      findsOneWidget,
    );
    await tester.tap(find.byKey(const Key('open-apps-star-com.x.Safari')));
    await tester.pump();
    expect(s.isFavorite('m1', 'com.x.Safari'), isTrue);
    expect(find.byKey(menu), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.byKey(menu), findsNothing);
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('Linux desktop-only host: shows 桌面 and 终端', (tester) async {
    capsOf = {
      'm1': {'graphical': true, 'desktop': true, 'applications': false, 'terminal': true, 'ports': true},
    };
    appsOf = {
      'm1': [
        {'app': 'desktop:', 'name': '桌面'},
      ],
    };
    await boot(tester, apps: []);
    s.hub!.termLists['m1'] = const TermList('m1');
    await show(tester);
    await openMenu(tester);
    expect(find.byKey(const Key('open-apps-group-桌面')), findsOneWidget);
    expect(find.byKey(const Key('open-apps-row-desktop:')), findsOneWidget);
    // The menu's group and row, and the column's default 终端 card.
    expect(find.text('终端'), findsNWidgets(3));
    expect(find.byKey(const Key('open-apps-row-terms:')), findsOneWidget);
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('Linux: overview shows program status, duplicate titles and 常用 · 终端 新建 on a Linux host',
      (tester) async {
    capsOf = {
      'm1': {'graphical': true, 'desktop': true, 'applications': false, 'terminal': true, 'ports': true},
    };
    final term = FakeTermSessionPort();
    await boot(tester, apps: ['m1/term:pty:a'], termPort: term);
    term.play(const ReadyEvent(1, 'x'));
    term.play(const TrafficEvent(1, 24000, 1));
    s.prefs.termOpen['m1'] = 'pixels'; // desktop-only Linux host forces text mode
    final inner = t.onSend!;
    var created = 0;
    t.onSend = (m) {
      if (m['cmd'] == 'open_term') {
        t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:n${++created}'});
      } else if (m['cmd'] == 'terms') {
        t.emit({
          'event': 'terms',
          'req': m['req'],
          'id': m['id'],
          'terms': [
            {
              'id': 'term:pty:a',
              'name': 'zsh',
              'title': '~/git/rapp · 2',
              'command': 'claude',
              'activity': 1,
              'dead': false,
              'ps': {'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'seq': 2},
            },
          ],
          'hosts': [
            {
              'host': null,
              'launchers': ['ghostty'],
              'shells': [{'name': 'zsh', 'path': '/bin/zsh', 'default': true}],
            },
          ],
        });
      } else {
        inner(m);
      }
    };
    await tester.runAsync(() async {
      t.emit({
        'event': 'terms',
        'id': 'm1',
        'terms': [
          {
            'id': 'term:pty:a',
            'name': 'zsh',
            'title': '~/git/rapp · 2',
            'command': 'claude',
            'activity': 1,
            'dead': false,
            'ps': {'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'seq': 2},
          },
        ],
        'hosts': [
          {
            'host': null,
            'launchers': ['ghostty'],
            'shells': [{'name': 'zsh', 'path': '/bin/zsh', 'default': true}],
          },
        ],
      });
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    await show(tester);
    expect(inside('block-m1/term:pty:a', find.text('~/git/rapp · 2')), findsOneWidget);
    expect(inside('block-m1/term:pty:a', find.text('等确认 · zsh')), findsOneWidget);
    const fav = Key('ov-default-m1/terms:');
    expect(find.descendant(of: find.byKey(fav), matching: find.text('新建')), findsOneWidget);
    await tester.tap(find.byKey(fav));
    await settle(tester);
    final opens = t.sent.where((m) => m['cmd'] == 'open_term').toList();
    expect(opens, hasLength(1));
    expect(opens.single['app'], 'ghostty');
    expect(opens.single['shell'], '/bin/zsh');
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('Linux desktop-only host: 常用 · 终端 awaits missing terms list even with saved pixels mode, then makes a new one',
      (tester) async {
    capsOf = {
      'm1': {'graphical': true, 'desktop': true, 'applications': false, 'terminal': true, 'ports': true},
    };
    final term = FakeTermSessionPort();
    await boot(tester, termPort: term);
    s.prefs.termOpen['m1'] = 'pixels';
    s.hub!.termLists.remove('m1');
    final inner = t.onSend!;
    t.onSend = (m) {
      if (m['cmd'] == 'open_term') {
        t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:n'});
      } else if (m['cmd'] == 'terms') {
        t.emit({
          'event': 'terms',
          'req': m['req'],
          'id': m['id'],
          'terms': [
            {'id': 'term:pty:a', 'name': 'zsh', 'title': '~/git/rapp', 'command': 'zsh', 'activity': 2, 'dead': false},
            {'id': 'term:pty:b', 'name': 'zsh-2', 'title': '~/git/rapp · 2', 'command': 'claude', 'activity': 9, 'dead': false},
          ],
          'hosts': [
            {
              'host': null,
              'launchers': ['foot'],
              'shells': [{'name': 'bash', 'path': '/bin/bash', 'default': true}],
            },
          ],
        });
      } else {
        inner(m);
      }
    };
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    await show(tester);
    const fav = Key('ov-default-m1/terms:');
    await tester.tap(find.byKey(fav));
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
    });
    await tester.pump();
    final opens = t.sent.where((m) => m['cmd'] == 'open_term').toList();
    expect(opens, hasLength(1));
    expect((opens.single['app'], opens.single['shell']), ('foot', '/bin/bash'));
    expect(s.entries.map((e) => e.app), isNot(contains('term:pty:a')));
    if (!s.overview) s.toggleOverview();
    await tester.pump();
    expect(find.descendant(of: find.byKey(fav), matching: find.text('新建')), findsOneWidget);
    // The running ones are listed under it.
    expect(find.byKey(const Key('block-m1/term:pty:a')), findsOneWidget);
    expect(find.byKey(const Key('block-m1/term:pty:b')), findsOneWidget);
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('Linux: terminal block shows fg program title with CLI subtitle and 新建 runs one at a time',
      (tester) async {
    capsOf = {
      'm1': {'graphical': true, 'desktop': true, 'applications': false, 'terminal': true, 'ports': true},
    };
    final term = FakeTermSessionPort();
    await boot(tester, apps: ['m1/term:pty:a'], termPort: term);
    term.play(const ReadyEvent(1, 'x'));
    final inner = t.onSend!;
    int? pendingReq;
    t.onSend = (m) {
      if (m['cmd'] == 'open_term') {
        pendingReq = m['req'] as int?;
      } else {
        inner(m);
      }
    };
    await tester.runAsync(() async {
      t.emit({
        'event': 'terms',
        'id': 'm1',
        'terms': [
          {
            'id': 'term:pty:a',
            'name': 'zsh',
            'title': '~/git/rapp · 2',
            'fg': 'claude',
            'shell': false,
            'command': 'zsh',
            'activity': 1,
            'dead': false,
            'ps': {'state': 'blocked', 'kind': 'permission', 'msg': 'approve Bash: ls', 'seq': 2},
          },
        ],
        'hosts': [
          {
            'host': null,
            'launchers': ['ghostty'],
            'shells': [{'name': 'zsh', 'path': '/bin/zsh', 'default': true}],
          },
        ],
      });
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    s.toggleFavorite('m1', termsEntry, termsEntryName);
    await show(tester);
    expect(inside('block-m1/term:pty:a', find.text('~/git/rapp · 2')), findsOneWidget);
    expect(inside('block-m1/term:pty:a', find.textContaining('claude · 等确认')), findsOneWidget);
    const fav = Key('ov-default-m1/terms:');
    await tester.tap(find.byKey(fav));
    await tester.pump();
    await tester.tap(find.byKey(fav));
    await tester.pump();
    expect(t.sent.where((m) => m['cmd'] == 'open_term'), hasLength(1));
    expect(s.hint, '正在新建终端，请稍候');
    t.emit({'event': 'term_created', 'req': pendingReq, 'id': 'm1', 'term': 'term:pty:b'});
    await settle(tester);
    // Past the wait card's timers.
    await tester.pump(const Duration(seconds: 9));
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('count taps: 等你 filters the wall, 设备 opens its page; 在忙 with nothing busy does nothing', (tester) async {
    await boot(tester, apps: ['m1/a']);
    port.emit(const DisconnectedEvent(1, 'user'));
    await show(tester);
    await tester.tap(find.byKey(const Key('count-waiting')));
    await tester.pump();
    expect(s.wallFilter, WallFilter.waiting);
    expect(s.corner, isNull, reason: '需要你 is the top bar button\'s now');
    s.clearWallFilter();
    await tester.tap(find.byKey(const Key('count-devices')));
    await tester.pump();
    expect(s.panel, PanelTab.devices);
    expect(inside('count-busy', find.byType(InkWell)), findsNothing);
    expect(find.ancestor(of: find.byKey(const Key('count-busy')), matching: find.byType(InkWell)), findsNothing);
  });

  testWidgets('the counts row filters the wall: 等你, 在忙, 流量; again or 清除 turns it off; it stays on', (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
    ];
    await boot(tester, apps: ['m1/a', 'm1/b', 'm2/c']);
    frame(1, bytes: 48000); // a works and streams
    port.emit(const DisconnectedEvent(2, 'user')); // b dropped
    port.emit(const DisconnectedEvent(3, 'user')); // c dropped
    await show(tester);
    Finder block(String k) => find.byKey(Key('block-$k'));
    expect(find.byKey(const Key('wall-filter-line')), findsNothing);
    expect(find.byKey(const Key('open-apps-m1')), findsOneWidget);

    // 等你 (with 已断开): b and c; a is gone.
    await tester.tap(find.byKey(const Key('count-waiting')));
    await tester.pump();
    expect(s.wallFilter, WallFilter.waiting);
    expect(block('m1/a'), findsNothing);
    expect(block('m1/b'), findsOneWidget);
    expect(block('m2/c'), findsOneWidget);
    expect(find.text('只看等你和已断开 · 2 个会话'), findsOneWidget);
    final frameOf = tester.widget<Container>(find.byKey(const Key('frame-count-waiting'))).decoration! as BoxDecoration;
    expect(frameOf.border!.top.color, tokens(tester).text, reason: 'the block that is on is raised');
    expect(tester.getSemantics(find.byKey(const Key('frame-count-waiting'))).flagsCollection.isSelected, Tristate.isTrue);

    // 在忙: another filter takes its place. air has nothing busy: its column goes; mini keeps only a, and no
    // default cards nor 打开应用.
    await tester.tap(find.byKey(const Key('count-busy')));
    await tester.pump();
    expect(s.wallFilter, WallFilter.busy);
    expect(block('m1/a'), findsOneWidget);
    expect(block('m1/b'), findsNothing);
    expect(find.byKey(const Key('column-m2')), findsNothing);
    expect(find.byKey(const Key('open-apps-m1')), findsNothing);
    expect(find.byKey(const Key('ov-default-m1/terms:')), findsNothing);
    expect(find.text('只看在忙 · 1 个会话'), findsOneWidget);
    // Counts still count everything.
    expect(valueOf(tester, 'count-waiting').data, '0');
    expect(inside('count-waiting', find.text('已断开 2')), findsOneWidget);

    // It stays on away from 全景 and back.
    s.toggleOverview();
    s.toggleOverview();
    await tester.pump();
    expect(s.wallFilter, WallFilter.busy);

    // Nothing busy any more: the line says so, the filter stays, and its block still turns it off.
    port.emit(const DisconnectedEvent(1, 'user'));
    await tester.pump();
    expect(find.text('现在没有在忙的会话'), findsOneWidget);
    expect(s.wallFilter, WallFilter.busy);
    await tester.tap(find.byKey(const Key('count-busy')));
    await tester.pump();
    expect(s.wallFilter, isNull);
    expect(block('m1/b'), findsOneWidget);
    expect(find.byKey(const Key('open-apps-m1')), findsOneWidget);
  });

  testWidgets('流量 keeps what streams now; 清除 turns it off', (tester) async {
    await boot(tester, apps: ['m1/a', 'm1/b']);
    frame(1, bytes: 48000);
    frame(2);
    await show(tester);
    await tester.tap(find.byKey(const Key('count-traffic')));
    await tester.pump();
    expect(s.wallFilter, WallFilter.streaming);
    expect(find.byKey(const Key('block-m1/a')), findsOneWidget);
    expect(find.byKey(const Key('block-m1/b')), findsNothing);
    expect(find.text('只看在传画面 · 1 个会话'), findsOneWidget);
    await tester.tap(find.byKey(const Key('wall-filter-clear')));
    await tester.pump();
    expect(s.wallFilter, isNull);
    expect(find.byKey(const Key('block-m1/b')), findsOneWidget);
  });

  testWidgets('项目 opens the 项目 page on the project', (tester) async {
    await boot(tester, apps: ['m1/a']);
    final p = s.createProject('甲')!;
    s.addMember(p.id, const AppRef('m1', 'a', 'a'));
    s.switchProject(p.id);
    await show(tester);
    await tester.tap(find.byKey(const Key('count-project')));
    await tester.pump();
    expect(s.panel, PanelTab.projects);
    expect(s.focusProject, p.id);
  });

  testWidgets('今日算力 opens the AI 用量 detail; with several devices, it asks which first', (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
    ];
    await boot(tester, apps: ['m1/a']);
    await show(tester);
    expect(inside('count-compute', find.byType(InkWell)), findsNothing, reason: 'no AI 用量 yet');
    t.emit({'event': 'ai_usage', 'id': 'm1', ...aiSnapshot()});
    await tester.runAsync(flush);
    await tester.pump();
    await tester.tap(find.byKey(const Key('count-compute')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(AiUsageDetail), findsOneWidget);
    Navigator.of(tester.element(find.byType(AiUsageDetail))).pop();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    t.emit({'event': 'ai_usage', 'id': 'm2', ...aiSnapshot()});
    await tester.runAsync(flush);
    await tester.pump();
    await tester.tap(find.byKey(const Key('count-compute')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(AiUsageDetail), findsNothing);
    expect(find.byKey(const Key('compute-device-m1')), findsOneWidget);
    await tester.tap(find.byKey(const Key('compute-device-m2')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(AiUsageDetail), findsOneWidget);
  });

  testWidgets('the 设备 block shows busy/online, and the total under it while no load is known', (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
    ];
    offline = {'m2'};
    await boot(tester);
    await show(tester);
    expect(valueOf(tester, 'count-devices').data, '0/2');
    expect(inside('count-devices', find.text('共 3 台')), findsOneWidget);
  });

  testWidgets('the 设备 block counts a device busy while a session on it is at work', (tester) async {
    await boot(tester, apps: ['m1/a']);
    frame(1);
    await show(tester);
    expect(valueOf(tester, 'count-devices').data, '1/2');
  });

  testWidgets('the first row spans the width in equal blocks; no 项目 block in 全部', (tester) async {
    await boot(tester, apps: ['m1/a']);
    await show(tester);
    const keys = ['count-waiting', 'count-busy', 'count-devices', 'count-compute', 'count-traffic'];
    final widths = {for (final k in keys) tester.getSize(find.byKey(Key(k))).width};
    expect(widths, hasLength(1), reason: 'equal widths');
    final row = tester.getRect(find.byKey(const Key('counts')));
    expect(tester.getRect(find.byKey(const Key('count-waiting'))).left - row.left, 12);
    expect(row.right - tester.getRect(find.byKey(const Key('count-traffic'))).right, 12);
    expect(find.byKey(const Key('count-project')), findsNothing);
    expect(valueOf(tester, 'count-compute').data, '—');
  });

  testWidgets('device online cell shows the offline lamp when every added device is off, active otherwise', (tester) async {
    offline = {'m1'};
    await boot(tester);
    await show(tester);
    expect(valueOf(tester, 'count-devices').data, '0/1');
    expect(tester.widget<StatusLamp>(inside('count-devices', find.byType(StatusLamp))).kind, Lamp.offline);
    s.dispose();
    offline = {};
    await boot(tester);
    await show(tester);
    expect(valueOf(tester, 'count-devices').data, '0/2');
    expect(tester.widget<StatusLamp>(inside('count-devices', find.byType(StatusLamp))).kind, Lamp.active);
  });

  testWidgets('traffic cell uses formatRate and — without embedding', (tester) async {
    await boot(tester, apps: ['m1/a']);
    frame(1, bytes: 48000);
    await show(tester);
    expect(inside('count-traffic', find.text(formatRate(s.totalBytesPerSecond))), findsOneWidget);
    expect(inside('count-traffic', find.byType(LevelBars)), findsOneWidget);
    s.dispose();
    tmp.createSync();
    await boot(tester, embed: false);
    await show(tester);
    expect(inside('count-traffic', find.text('—')), findsOneWidget);
  });

  testWidgets('four columns of four fit without scrolling at 1194x834', (tester) async {
    hosts = [for (var i = 1; i <= 4; i++) {'id': 'm$i', 'name': 'mac$i'}];
    // Every column carries its version line, as on real devices.
    hubVersion = '0.14.7';
    versions = {for (var i = 1; i <= 4; i++) 'm$i': '0.14.7'};
    await boot(tester, apps: [
      for (var i = 1; i <= 4; i++)
        for (var j = 0; j < 4; j++) 'm$i/app$j',
    ]);
    tester.view.physicalSize = const Size(1194, 834);
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 834 - 56, child: Overview(state: s))));
    s.toggleOverview();
    await tester.pump();
    expect(s.entries.length, 16);
    // One run of four, and the page around it does not scroll.
    final page = find.ancestor(of: find.byKey(const Key('wall')), matching: find.byType(Scrollable));
    expect(page, findsOneWidget);
    expect(tester.state<ScrollableState>(page).position.maxScrollExtent, 0);
    expect(tester.getTopLeft(find.byKey(const Key('column-m4'))).dy, tester.getTopLeft(find.byKey(const Key('column-m1'))).dy);
    for (final e in s.entries) {
      expect(find.byKey(Key('block-${e.key}')), findsOneWidget);
    }
    for (var i = 1; i <= 4; i++) {
      expect(find.byKey(Key('version-m$i')), findsOneWidget);
    }
  });

  testWidgets('blocks and buttons are at least 48 tall', (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'air'},
    ];
    await boot(tester, apps: ['m1/a']);
    port.emit(const DisconnectedEvent(1, 'user'));
    await show(tester);
    for (final k in ['block-m1/a', 'open-apps-m2', 'count-waiting', 'count-devices']) {
      expect(tester.getSize(find.byKey(Key(k))).height, greaterThanOrEqualTo(48), reason: k);
    }
  });

  testWidgets('count lamps are still', (tester) async {
    await boot(tester, apps: ['m1/a']);
    await show(tester);
    final lamps = inside('counts', find.byType(StatusLamp));
    expect(lamps, findsWidgets);
    for (final e in lamps.evaluate()) {
      expect(MediaQuery.disableAnimationsOf(e), isTrue);
    }
  });

  // ---- third layer: projects and resources ----
  Rect rectOf(WidgetTester tester, String key) => tester.getRect(find.byKey(Key(key)));

  // ---- scope: the overview shows only the current scope ----
  Future<({String a, String b})> twoProjects(WidgetTester tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'gpu'},
    ];
    await boot(tester, apps: ['m1/a1', 'm1/a2', 'm2/b1', 'm2/free']);
    for (var i = 1; i <= 4; i++) {
      frame(i);
    }
    final a = s.createProject('甲')!;
    final b = s.createProject('乙')!;
    s.addMember(a.id, const AppRef('m1', 'a1', 'a1'));
    s.addMember(a.id, const AppRef('m1', 'a2', 'a2'));
    s.addMember(b.id, const AppRef('m2', 'b1', 'b1'));
    return (a: a.id, b: b.id);
  }

  testWidgets('今日算力 says 工时/忙碌 in 全部 and, for the project\'s devices only, in a project (SF-261213-27)',
      (tester) async {
    final p = await twoProjects(tester);
    // Today as the test's clock has it (boot: 2026-11-13 12:00), a minute old.
    final at = aiUnix(DateTime(2026, 11, 13, 12)) - 60;
    Map<String, dynamic> today(int work, int busy) {
      final base = aiSnapshot(at: at);
      return {
        ...base,
        'today': {...(base['today'] as Map<String, dynamic>), 'date': '2026-11-13', 'work_min': work, 'busy_min': busy},
      };
    }

    t.emit({'event': 'ai_usage', 'id': 'm1', ...today(600, 240)});
    t.emit({'event': 'ai_usage', 'id': 'm2', ...today(300, 120)});
    await tester.runAsync(flush);
    await show(tester);
    expect(find.text('今日算力'), findsOneWidget);
    // SF-261213-32: 「x/yh」, the unit once at the end.
    expect(valueOf(tester, 'count-compute').data, '15.0/6.0h');
    // 甲 is on mini only.
    s.switchProject(p.a);
    await show(tester);
    expect(find.text('今日算力'), findsOneWidget);
    expect(valueOf(tester, 'count-compute').data, '10.0/4.0h');
  });

  // SF-261213-32: every block of the first row, 项目 to 流量, draws its value and its title the same way.
  for (final width in [1280.0, 390.0]) {
    testWidgets('the first row: every block\'s value and title at one size and weight, on one line, at ${width.toInt()} wide',
        (tester) async {
      final p = await twoProjects(tester);
      s.switchProject(p.a);
      tester.view.physicalSize = Size(width, 900);
      s.toggleOverview();
      await tester.pumpWidget(wrap(SizedBox(width: width, height: 800, child: Overview(state: s))));
      await tester.pump();
      expect(tester.takeException(), isNull);
      const keys = ['count-project', 'count-waiting', 'count-busy', 'count-devices', 'count-compute', 'count-traffic'];
      final values = <String, (double?, FontWeight?, String?)>{};
      final titles = <String, (double?, FontWeight?)>{};
      final lines = <String, (double, double)>{};
      final cuts = <String, TextOverflow?>{};
      void read() {
        for (final k in keys) {
          final v = find.byKey(Key('$k-value'));
          if (v.evaluate().isEmpty) continue;
          final style = tester.widget<Text>(v).style!;
          cuts[k] = tester.widget<Text>(v).overflow;
          values[k] = (style.fontSize, style.fontWeight, style.fontFamily);
          final title = tester.widget<Text>(find.byKey(Key('$k-title'))).style!;
          titles[k] = (title.fontSize, title.fontWeight);
          // Where the value's line stands in its block, and how tall it is drawn: the same everywhere is one baseline.
          final cell = tester.getRect(find.byKey(Key(k)));
          final drawn = tester.getRect(v);
          lines[k] = (drawn.top - cell.top, drawn.height);
        }
      }

      final row = find.descendant(of: find.byKey(const Key('counts')), matching: find.byType(Scrollable));
      if (row.evaluate().isEmpty) {
        read();
      } else {
        final position = tester.state<ScrollableState>(row).position;
        for (var at = 0.0; at < position.maxScrollExtent + 100; at += 100) {
          position.jumpTo(math.min(at, position.maxScrollExtent));
          await tester.pump();
          read();
        }
      }
      expect(values.keys, unorderedEquals(keys));
      expect(values.values.toSet(), hasLength(1), reason: '$values');
      expect(values['count-compute']!.$2, FontWeight.w600);
      expect(titles.values.toSet(), hasLength(1), reason: '$titles');
      expect(lines.values.toSet(), hasLength(1), reason: '$lines');
      // Who runs the project is the one value cut with an ellipsis; the numbers never are.
      expect(cuts['count-project'], TextOverflow.ellipsis);
      for (final k in keys.skip(1)) {
        expect(cuts[k], isNot(TextOverflow.ellipsis), reason: k);
      }
    });
  }

  testWidgets('in a project: its blocks, its devices and sessions, and 其他 N 个项目', (tester) async {
    final p = await twoProjects(tester);
    s.switchProject(p.a);
    await show(tester);
    expect(find.byKey(const Key('counts')), findsOneWidget);
    // No center service in these tests: who runs it cannot be read.
    // (The test font is wide: at this width it leaves the title no room for the project's name.)
    expect(titleOf(tester, 'count-project'), endsWith('项目经理'));
    expect(valueOf(tester, 'count-project').data, '—');
    expect(inside('count-project', find.text('2 个会话')), findsOneWidget);
    expect(valueOf(tester, 'count-waiting').data, '0');
    expect(valueOf(tester, 'count-busy').data, '2/0');
    // Only m1 holds the project's sessions.
    expect(valueOf(tester, 'count-devices').data, '1/1');
    expect(inside('count-devices', find.text('共 1 台')), findsOneWidget);
    final widths = {
      for (final k in ['count-project', 'count-waiting', 'count-busy', 'count-devices', 'count-compute', 'count-traffic'])
        tester.getSize(find.byKey(Key(k))).width,
    };
    expect(widths, hasLength(1), reason: 'equal widths');
    expect(find.byKey(const Key('column-m1')), findsOneWidget);
    expect(find.byKey(const Key('column-m2')), findsNothing);
    expect(find.byKey(const Key('block-m1/a1')), findsOneWidget);
    expect(find.byKey(const Key('block-m1/a2')), findsOneWidget);
    expect(find.byKey(Key('ov-project-${p.a}')), findsNothing);
    expect(find.byKey(const Key('ov-resources')), findsNothing);
    expect(find.byKey(const Key('ov-projects')), findsNothing);
    expect(find.text('其他 2 个项目'), findsOneWidget);
    expect(find.byKey(const Key('ov-project-free-zone')), findsNothing);
    expect(find.byKey(Key('ov-project-${p.b}')), findsNothing);
    await tester.tap(find.byKey(const Key('ov-other-fold')));
    await tester.pump();
    expect(find.byKey(const Key('ov-project-free-zone')), findsOneWidget);
    expect(rectOf(tester, 'ov-project-free-zone').left, lessThan(rectOf(tester, 'ov-project-${p.b}').left));
    await tester.tap(find.byKey(Key('ov-project-${p.b}')));
    await tester.pump();
    expect(s.currentProject, p.b);
    expect(s.overview, isTrue);
    // Tapping 自由区 inside the fold switches to 自由区 on overview.
    await tester.tap(find.byKey(const Key('ov-other-fold')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('ov-project-free-zone')));
    await tester.pump();
    expect((s.freeZone, s.overview), (true, true));
  });

  testWidgets('in a project: 本机 stays, a device tagged with it stays with only its sessions', (tester) async {
    final p = await twoProjects(tester);
    s.switchProject(p.a);
    await show(tester);
    expect(find.byKey(const Key('column-local')), findsOneWidget, reason: '本机 stays in a project');
    expect(find.byKey(const Key('column-m2')), findsNothing);
    s.tagDevice('m2', p.a, true);
    await tester.pump();
    expect(find.byKey(const Key('column-m2')), findsOneWidget);
    expect(find.byKey(const Key('block-m2/b1')), findsNothing, reason: 'b1 is in 乙');
    expect(find.byKey(const Key('block-m2/free')), findsNothing);
    expect(inside('count-devices', find.text('共 2 台')), findsOneWidget);
    // Folds like anywhere else.
    s.foldDevice('m2', true);
    await tester.pump();
    expect(find.byKey(const Key('column-m2-folded')), findsOneWidget);
    // 自由区: m2 is there for its own free session; m1 tagged with 甲 does not come with it, tagged with 自由区 it does.
    s.foldDevice('m2', false);
    s.tagDevice('m1', p.a, true);
    s.switchFreeZone();
    await tester.pump();
    expect(find.byKey(const Key('column-local')), findsOneWidget);
    expect(find.byKey(const Key('column-m1')), findsNothing);
    s.setDeviceFreeZone('m1', true);
    await tester.pump();
    expect(find.byKey(const Key('column-m1')), findsOneWidget);
    expect(find.byKey(const Key('block-m1/a1')), findsNothing, reason: 'a1 is in 甲');
    // A tagged device that is not added (not on the host list) is not on the wall.
    s.tagDevice('m9', p.a, true);
    s.switchProject(p.a);
    await tester.pump();
    expect(find.byKey(const Key('column-m9')), findsNothing);
    // Opening m2 was its 「重连」: what the fold closed reopens, one by one (SF-261212-11).
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('in a project: 终端 and 桌面 stay on top of every column; 常用 keeps only the project\'s, as member cards',
      (tester) async {
    hosts = [
      {'id': 'm1', 'name': 'mini'},
      {'id': 'm2', 'name': 'gpu'},
    ];
    appsOf = {
      'm1': [
        {'app': 'desktop:', 'name': '桌面'},
        {'app': 'com.x.Notes', 'name': 'Notes'},
        {'app': 'com.x.Safari', 'name': 'Safari'},
      ],
    };
    await boot(tester, apps: ['m1/a1', 'm1/desktop:']);
    s.hub!.termLists['m1'] = const TermList('m1');
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'a1', 'a1'));
    s.toggleFavorite('m1', 'com.x.Notes', 'Notes');
    s.toggleFavorite('m1', 'com.x.Safari', 'Safari');
    s.addMember(a.id, const AppRef('m1', 'com.x.Notes', 'Notes'));
    s.switchProject(a.id);
    await show(tester);
    double y(String k) => tester.getTopLeft(find.byKey(Key(k))).dy;
    // The desktop is in no project, yet it keeps its place under 终端, above the project's sessions.
    expect(y('ov-default-m1/terms:'), lessThan(y('block-m1/desktop:')));
    expect(y('block-m1/desktop:'), lessThan(y('block-m1/a1')));
    // Notes is 甲's: it stands as its member card (session overhaul step 3), not again under 常用.
    expect(find.byKey(const Key('block-m1/com.x.Notes')), findsOneWidget);
    expect(find.byKey(const Key('ov-favorite-m1/com.x.Notes')), findsNothing);
    expect(find.byKey(const Key('ov-favorite-m1/com.x.Safari')), findsNothing, reason: 'not in 甲');
    // A device tagged with the project, nothing of it open: its 终端 card, not an empty column.
    s.tagDevice('m2', a.id, true);
    await tester.pump();
    expect(find.byKey(const Key('ov-default-m2/terms:')), findsOneWidget);
    expect(inside('column-m2', find.text('没有打开的 app')), findsNothing);
    // The same in 自由区.
    s.setDeviceFreeZone('m2', true);
    s.switchFreeZone();
    await tester.pump();
    expect(find.byKey(const Key('ov-default-m2/terms:')), findsOneWidget);
  });

  testWidgets('device_menu_projects_inline: the column\'s menu ticks its projects in place; 所有项目 keeps it in every project; the strip opens the same menu',
      (tester) async {
    final p = await twoProjects(tester);
    await show(tester);
    expect(find.byKey(const Key('column-m2-tags')), findsNothing, reason: 'no 「#」 beside the ⋯');
    Future<void> openMenu() async {
      await tester.tap(find.byKey(const Key('column-m2-menu')));
      await tester.pumpAndSettle();
    }

    Future<void> close() async {
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('card-menu')), findsNothing);
    }

    await openMenu();
    expect(find.byKey(const Key('column-menu-projects-m2')), findsNothing, reason: 'no 项目 ▸: the ticks are in place');
    expect(find.byKey(Key('tag-row-${p.a}')), findsOneWidget);
    expect(find.byKey(Key('tag-row-${p.b}')), findsOneWidget);
    expect(find.byKey(const Key('tag-row-free-zone')), findsOneWidget);
    expect(find.byKey(const Key('tag-on-free-zone')), findsNothing, reason: 'no project does not put a device in 自由区');
    expect(find.byKey(const Key('tag-new')), findsOneWidget);
    await tester.tap(find.byKey(Key('tag-row-${p.a}')));
    await tester.pumpAndSettle();
    expect(s.projectsOfDevice('m2'), [p.a]);
    expect(find.byKey(Key('tag-on-${p.a}')), findsOneWidget);
    expect(find.byKey(const Key('card-menu')), findsOneWidget, reason: 'stays open');
    await tester.tap(find.byKey(Key('tag-row-${p.b}')));
    await tester.pumpAndSettle();
    expect(s.projectsOfDevice('m2'), [p.a, p.b]);
    // 自由区 ticks on its own, and 「新项目…」 asks for a name and makes a project with the device in it.
    await tester.tap(find.byKey(const Key('tag-row-free-zone')));
    await tester.pumpAndSettle();
    expect(s.deviceInFreeZone('m2'), isTrue);
    expect(find.byKey(const Key('tag-on-free-zone')), findsOneWidget);
    await tester.tap(find.byKey(const Key('tag-new')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('tag-new-name')), '丙');
    await tester.tap(find.byKey(const Key('tag-new-ok')));
    await tester.pumpAndSettle();
    final c = s.projects.firstWhere((x) => x.name == '丙');
    expect(s.projectsOfDevice('m2'), [p.a, p.b, c.id]);
    expect(find.byKey(Key('tag-on-${c.id}')), findsOneWidget);
    // 所有项目: the column is in a project it is not tagged with.
    await tester.tap(find.byKey(const Key('menu-everywhere')));
    await tester.pumpAndSettle();
    expect(s.deviceEverywhere('m2'), isTrue);
    expect(find.byKey(Key('tag-row-${p.a}')), findsNothing, reason: 'the ticks fold away');
    await close();
    final d = s.createProject('丁')!;
    s.switchProject(d.id);
    await tester.pump();
    expect(find.byKey(const Key('column-m2')), findsOneWidget);
    // 选中的项目: the ticks as they were, and the column leaves 丁.
    await openMenu();
    await tester.tap(find.byKey(const Key('menu-chosen')));
    await tester.pumpAndSettle();
    expect(s.deviceEverywhere('m2'), isFalse);
    expect(s.projectsOfDevice('m2'), [p.a, p.b, c.id]);
    expect(find.byKey(Key('tag-on-${p.a}')), findsOneWidget);
    expect(find.byKey(Key('tag-on-${d.id}')), findsNothing);
    await close();
    expect(find.byKey(const Key('column-m2')), findsNothing);
    // The strip: a right-click opens the same menu (no preview), with 展开; a long-press too; a tap opens the column.
    s.switchProject(p.a);
    s.foldDevice('m2', true);
    await tester.pump();
    final strip = find.byKey(const Key('column-m2-folded'));
    await tester.tapAt(tester.getCenter(strip), buttons: kSecondaryMouseButton);
    await tester.pumpAndSettle();
    expect(find.byKey(Key('tag-on-${p.b}')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('column-menu-fold-m2')), matching: find.text('展开')), findsOneWidget);
    expect(find.byKey(const Key('card-menu-preview')), findsNothing);
    await close();
    await tester.longPress(strip);
    await tester.pumpAndSettle();
    expect(find.byKey(Key('tag-on-${p.b}')), findsOneWidget);
    expect(find.byKey(const Key('column-menu-fold-m2')), findsOneWidget);
    expect(find.byKey(const Key('card-menu-preview')), findsOneWidget);
    await tester.tap(find.byKey(Key('tag-row-${p.b}')));
    await tester.pumpAndSettle();
    expect(s.projectsOfDevice('m2'), [p.a, c.id]);
    await close();
    expect(s.deviceFolded('m2'), isTrue);
    await tester.tap(strip);
    await tester.pump();
    expect(s.deviceFolded('m2'), isFalse);
    // Opening it was its 「重连」: what the fold closed reopens, one by one (SF-261212-11).
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('all_projects_session_brings_its_device: a session in 所有项目 brings its column into a project the device is not tagged with',
      (tester) async {
    final p = await twoProjects(tester);
    s.switchProject(p.a);
    await show(tester);
    expect(find.byKey(const Key('column-m2')), findsNothing);
    s.setEverywhere('m2/free', true, app: const AppRef('m2', 'free', 'free'));
    await tester.pump();
    expect(find.byKey(const Key('column-m2')), findsOneWidget);
    expect(find.byKey(const Key('block-m2/free')), findsOneWidget);
    expect(find.byKey(const Key('block-m2/b1')), findsNothing, reason: 'b1 is in 乙 only');
  });

  testWidgets('a device column\'s 「⋯」 → 重连 connects anew, reads the device again and brings back what the network took down',
      (tester) async {
    versions = {'m1': '0.15.1'};
    await boot(tester, apps: ['m1/a', 'm1/b', 'm1/c']);
    frame(1);
    port.emit(const DisconnectedEvent(2, 'connection closed'));
    port.emit(const DisconnectedEvent(3, 'user'));
    s.stopReconnect('m1/b');
    await show(tester);
    Future<void> tapReconnect() async {
      // Not pumpAndSettle: the lamp of what is connecting never settles.
      await tester.tap(find.byKey(const Key('column-m1-menu')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tap(find.byKey(const Key('column-menu-reconnect-m1')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400));
      await tester.runAsync(() async {
        for (var i = 0; i < 6; i++) {
          await flush();
        }
      });
      await tester.pump(const Duration(milliseconds: 300));
    }

    expect(t.sent.where((m) => m['cmd'] == 'apps' && m['fresh'] == true), isEmpty);
    t.sent.clear();
    versions = {'m1': '0.15.2'};
    await tapReconnect();
    expect(t.sent.where((m) => m['cmd'] == 'apps').map((m) => (m['id'], m['fresh'])), [('m1', true)]);
    expect(s.probes['m1']?.apps?.version, '0.15.2');
    expect(s.hint, '已重连 mini · 局域网');
    expect(t.sent.where((m) => m['cmd'] == 'open').map((m) => m['app']), ['b'],
        reason: 'not the live one, nor the one the user closed');

    offline = {'m1'};
    await tapReconnect();
    expect(s.hint, '没连上 mini：连接超时');
  });

  testWidgets('本机 has no 重连', (tester) async {
    await boot(tester, apps: ['m1/a']);
    await show(tester);
    expect(find.byKey(const Key('column-m1-menu')), findsOneWidget);
    expect(find.byKey(const Key('column-menu-reconnect-local')), findsNothing);
  });

  testWidgets('no project: no 项目 in the device column\'s 「⋯」', (tester) async {
    await boot(tester, apps: ['m1/a1']);
    await show(tester);
    expect(find.byKey(const Key('column-m1-tags')), findsNothing);
    // Not pumpAndSettle: the lamp of what is connecting never settles.
    await tester.tap(find.byKey(const Key('column-m1-menu')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byKey(const Key('card-menu')), findsOneWidget);
    expect(find.byKey(const Key('menu-projects-title')), findsNothing);
    expect(find.byKey(const Key('column-menu-fold-m1')), findsOneWidget);
  });

  testWidgets('in the free zone: only the sessions in no project; 其他 N 个项目 counts the projects', (tester) async {
    final p = await twoProjects(tester);
    s.switchFreeZone();
    await show(tester);
    expect(titleOf(tester, 'count-project'), '自由区 · 畅想家');
    expect(valueOf(tester, 'count-project').data, '—');
    expect(valueOf(tester, 'count-busy').data, '1/0');
    expect(find.byKey(const Key('column-m1')), findsNothing);
    expect(find.byKey(const Key('column-m2')), findsOneWidget);
    expect(find.byKey(const Key('block-m2/free')), findsOneWidget);
    expect(find.byKey(const Key('block-m2/b1')), findsNothing);
    expect(find.text('其他 2 个项目'), findsOneWidget);
    await tester.tap(find.byKey(const Key('ov-other-fold')));
    await tester.pump();
    expect(find.byKey(const Key('ov-project-free-zone')), findsNothing);
    expect(find.byKey(Key('ov-project-${p.a}')), findsOneWidget);
    expect(find.byKey(Key('ov-project-${p.b}')), findsOneWidget);
  });

  testWidgets('the 其他 N 个项目 dot lights for a wait in 自由区 or another project in the fold', (tester) async {
    final p = await twoProjects(tester);
    await tester.runAsync(() async {
      t.emit({
        'event': 'terms',
        'id': 'm1',
        'terms': [
          {'id': 'term:pty:z', 'name': 'zsh', 'command': 'claude', 'activity': 1, 'dead': false, 'ps': {'state': 'blocked', 'seq': 2}},
        ],
        'hosts': [],
      });
      await flush();
    });
    // In 自由区, the wait is here (not behind the fold).
    s.switchFreeZone();
    await show(tester);
    expect(s.freeZoneWaiting, isTrue);
    expect(find.byKey(const Key('ov-other-fold-dot')), findsNothing);
    // In 甲, 自由区 is behind the fold, so its wait lights the dot.
    s.switchProject(p.a);
    await tester.pump();
    expect(find.text('其他 2 个项目'), findsOneWidget);
    expect(find.byKey(const Key('ov-other-fold-dot')), findsOneWidget);
    // Move the wait into 乙: in 自由区 it is now behind the fold, so the dot lights.
    s.addMember(p.b, const AppRef('m1', 'term:pty:z', 'zsh'));
    s.switchFreeZone();
    await tester.pump();
    expect(find.byKey(const Key('ov-other-fold-dot')), findsOneWidget);
  });

  testWidgets('全部 with projects shows 自由区 first alongside projects; tapping 自由区 switches to it', (tester) async {
    final p = await twoProjects(tester);
    await show(tester);
    expect(find.byKey(const Key('counts')), findsOneWidget);
    expect(find.byKey(const Key('count-project')), findsNothing);
    expect(find.byKey(const Key('ov-other-fold')), findsNothing);
    expect(find.byKey(const Key('ov-project-free-zone')), findsOneWidget);
    expect(find.byKey(Key('ov-project-${p.a}')), findsOneWidget);
    expect(rectOf(tester, 'ov-project-free-zone').left, lessThan(rectOf(tester, 'ov-project-${p.a}').left));
    expect(inside('ov-project-free-zone', find.text('自由区')), findsOneWidget);
    expect(inside('ov-project-free-zone', find.byType(StatusLamp)), findsOneWidget, reason: 'm2/free is in 自由区');
    expect(find.byKey(const Key('column-m1')), findsOneWidget);
    expect(find.byKey(const Key('column-m2')), findsOneWidget);
    await tester.tap(find.byKey(const Key('ov-project-free-zone')));
    await tester.pump();
    expect((s.freeZone, s.overview), (true, true));
  });

  testWidgets('a project cell shows its name and one lamp per member', (tester) async {
    await boot(tester, apps: ['m1/a']);
    final p = s.createProject('写周报')!;
    s.addMember(p.id, const AppRef('m1', 'a', 'a'));
    s.addMember(p.id, const AppRef('m1', 'b', 'b'));
    s.addMember(p.id, const AppRef('m1', 'c', 'c'));
    frame(1, bytes: 1000);
    await show(tester);
    final cell = 'ov-project-${p.id}';
    expect(inside(cell, find.text('写周报')), findsOneWidget);
    final lamps = inside(cell, find.byType(StatusLamp));
    expect(lamps, findsNWidgets(3));
    expect(tester.widget<StatusLamp>(lamps.first).kind, s.entryFor('m1/a')!.lamp);
    expect(tester.widget<StatusLamp>(lamps.at(1)).kind, Lamp.notOpened);
  });

  testWidgets('no projects: no project cell and no words about it (project spec §5)', (tester) async {
    await boot(tester, apps: ['m1/a']);
    await show(tester);
    expect(find.textContaining('还没有项目'), findsNothing);
    expect(find.textContaining('项目'), findsNothing);
    expect(find.byKey(const Key('ov-no-projects')), findsNothing);
    expect(find.byKey(const Key('ov-projects')), findsNothing);
    expect(find.byKey(const Key('ov-resources')), findsNothing);
  });

  testWidgets('no resources cell: no clip count and no transfer line on the overview (SF-261213-05)', (tester) async {
    await boot(tester, apps: ['m1/a']);
    port.emit(const ClipsEvent(1, [ClipRow(3, 's4-secret-title', true), ClipRow(2, 'x2', true), ClipRow(1, 'x1', true)]));
    await tester.runAsync(flush);
    await s.togglePin(s.resources.clips.first);
    port.emit(const TransferProgressEvent(1, 7, true, 'a.log', 42, 100, TransferState.running, null, null));
    s.createProject('写周报');
    for (final first in FirstLayer.values) {
      s.setFirst(first);
      await show(tester);
      expect(find.byKey(const Key('ov-resources')), findsNothing, reason: '$first');
      expect(find.textContaining('剪贴板'), findsNothing, reason: '$first');
      expect(find.textContaining('a.log'), findsNothing, reason: '$first');
      expect(find.textContaining('传输'), findsNothing, reason: '$first');
      expect(find.textContaining('s4-secret-title'), findsNothing, reason: '$first');
    }
    // Still there: the panel's 资源 tab has them.
    expect(s.resources.clips, hasLength(3));
    expect(s.resources.running, hasLength(1));
  });

  testWidgets('overview: projects row above the device wall when projects come first', (tester) async {
    await boot(tester, apps: ['m1/a']);
    final p = s.createProject('写周报')!;
    await show(tester);
    expect(rectOf(tester, 'ov-project-${p.id}').top, greaterThan(rectOf(tester, 'wall').top));
    s.setFirst(FirstLayer.project);
    await tester.pump();
    expect(rectOf(tester, 'ov-project-${p.id}').top, lessThan(rectOf(tester, 'wall').top));
  });

  testWidgets('overview: pinned projects come first in the row', (tester) async {
    await boot(tester);
    final a = s.createProject('甲')!;
    final b = s.createProject('乙')!;
    s.togglePinned(b.id);
    await show(tester);
    expect(rectOf(tester, 'ov-project-${b.id}').left, lessThan(rectOf(tester, 'ov-project-${a.id}').left));
  });

  testWidgets('no theme puts a picture on the overview; the project row shows and takes taps either way (SF-261213-12)',
      (tester) async {
    await boot(tester, apps: ['m1/a']);
    final p = s.createProject('写周报')!;
    for (final theme in RappTheme.values) {
      for (final first in FirstLayer.values) {
        final why = '$theme $first';
        s.setFirst(first);
        await show(tester, theme: theme);
        await tester.pump(const Duration(seconds: 1)); // MaterialApp animates a theme change
        expect(find.descendant(of: find.byType(Overview), matching: find.byType(Image)), findsNothing, reason: why);
        expect(find.descendant(of: find.byType(Overview), matching: find.byType(RawImage)), findsNothing, reason: why);
        final row = rectOf(tester, 'ov-project-${p.id}');
        if (first == FirstLayer.device) {
          expect(row.top, greaterThan(rectOf(tester, 'wall').bottom), reason: why);
        } else {
          expect(row.bottom, lessThan(rectOf(tester, 'wall').top), reason: why);
        }
        expect(inside('ov-project-${p.id}', find.text('写周报')), findsOneWidget, reason: why);
        await tester.tap(find.byKey(Key('ov-project-${p.id}')));
        await tester.pump();
        expect((s.currentProject, s.overview, s.panel), (p.id, true, null), reason: why);
        s.leaveProject();
      }
    }
  });

  testWidgets('third-row cells are at least 48 tall', (tester) async {
    await boot(tester);
    s.createProject('p');
    await show(tester);
    for (final k in ['ov-project-${s.projects.single.id}']) {
      expect(tester.getSize(find.byKey(Key(k))).height, greaterThanOrEqualTo(48), reason: k);
    }
    s.projects.clear();
  });

  testWidgets('tapping a project goes to its 全景, not the projects tab (SF-261214-01)', (tester) async {
    await boot(tester);
    final ids = [for (var i = 0; i < 12; i++) s.createProject('项目$i')!.id];
    s.toggleOverview();
    final fs = _Fs();
    await tester.pumpWidget(wrap(
      MainWindow(
        state: s,
        monitor: ServiceMonitor(readToken: () async => null),
        control: null,
        fullscreen: fs,
      ),
      disableAnimations: true,
    ));
    await tester.pump(const Duration(milliseconds: 100));
    final cell = find.byKey(Key('ov-project-${ids.last}'));
    // The project cells wrap into rows (SF-261213-24): the last one may sit below the fold of the page.
    await tester.ensureVisible(cell);
    await tester.pump();
    await tester.tap(cell);
    await tester.pumpAndSettle();
    expect((s.currentProject, s.overview, s.panel), (ids.last, true, null));
    expect(s.focusProject, isNull);
    expect(titleOf(tester, 'count-project'), endsWith('项目经理'));
  });

  testWidgets('自由区 cell: first in 全部 whenever there is a project; a tap lands on its 全景 like a project\'s '
      '(SF-261214-01)', (tester) async {
    final p = await twoProjects(tester);
    await show(tester);
    expect(find.byKey(const Key('ov-project-free-zone')), findsOneWidget);
    final cells = [
      for (final k in ['ov-project-free-zone', 'ov-project-${p.a}', 'ov-project-${p.b}']) rectOf(tester, k),
    ];
    expect(cells.map((r) => r.left).toList(), orderedEquals([...cells.map((r) => r.left)]..sort()));
    expect({for (final r in cells) r.size}, hasLength(1), reason: 'the same cell as a project\'s');
    // No session in 自由区: the cell stays.
    s.addMember(p.a, const AppRef('m2', 'free', 'free'));
    await tester.pump();
    expect(find.byKey(const Key('ov-project-free-zone')), findsOneWidget);
    expect(inside('ov-project-free-zone', find.byType(StatusLamp)), findsNothing);
    await tester.tap(find.byKey(const Key('ov-project-free-zone')));
    await tester.pump();
    expect((s.freeZone, s.overview, s.panel), (true, true, null));
    // Already in 自由区 but on the stage: switching to it still lands on 全景, as a project does.
    s.toggleOverview();
    expect(s.overview, isFalse);
    s.switchFreeZone();
    expect((s.freeZone, s.overview), (true, true));
    s.switchProject(p.a);
    s.toggleOverview();
    s.switchProject(p.a);
    expect((s.currentProject, s.overview), (p.a, true));
    // No project left: nothing at all.
    s.leaveProject();
    s.deleteProject(p.a);
    s.deleteProject(p.b);
    await tester.pump();
    expect(find.byKey(const Key('ov-projects')), findsNothing);
    expect(find.byKey(const Key('ov-project-free-zone')), findsNothing);
    await tester.pump(const Duration(minutes: 1)); // the switch's cue and the delete's hint time out
  });

  testWidgets('a 600-wide window wraps the wall and the page scrolls up and down (iPad spec §7.2)', (tester) async {
    hosts = [for (var i = 1; i <= 5; i++) {'id': 'm$i', 'name': 'mac$i'}];
    await boot(tester);
    s.toggleOverview();
    await tester.pumpWidget(wrap(Align(
      alignment: Alignment.topLeft,
      child: SizedBox(width: 600, height: 500, child: Overview(state: s)),
    )));
    await tester.pump();
    expect(tester.takeException(), isNull);
    double dy(String k) => tester.getTopLeft(find.byKey(Key(k))).dy;
    expect(dy('column-m5'), greaterThan(dy('column-m1')));
    for (final k in ['column-local', 'column-m1', 'column-m5']) {
      expect(tester.getRect(find.byKey(Key(k))).right, lessThanOrEqualTo(600), reason: k);
    }
    final page = find.ancestor(of: find.byKey(const Key('wall')), matching: find.byType(Scrollable));
    expect(page, findsOneWidget);
    final pos = tester.state<ScrollableState>(page).position;
    expect(pos.axis, Axis.vertical);
    expect(pos.maxScrollExtent, greaterThan(0));
    final before = dy('column-m1');
    await tester.drag(find.byKey(const Key('wall')), const Offset(0, -200));
    await tester.pump();
    expect(dy('column-m1'), lessThan(before));
  });

  testWidgets('a device goes by the center service\'s name and follows it at once', (tester) async {
    final sync = FakeStateSync(tmp.path);
    addTearDown(sync.dispose);
    await boot(tester, stateSync: sync);
    await show(tester);
    // Not in the center: the name saved when it was added.
    expect(inside('column-m1', find.text('mini')), findsOneWidget);
    sync.rename('m1', '书房 mini');
    await tester.pump();
    expect(inside('column-m1', find.text('书房 mini')), findsOneWidget);
    expect(inside('column-m1', find.text('mini')), findsNothing);
    expect(s.deviceName('m1'), '书房 mini');
    // Folded, the badge follows too: its initials, and the full name in its label.
    await tester.tap(find.byKey(const Key('column-m1-fold')));
    await tester.pump();
    sync.rename('m1', '客厅 mini');
    await tester.pump();
    expect(inside('column-m1', find.text('客厅')), findsOneWidget);
    expect(find.bySemanticsLabel(RegExp(r'^展开 客厅 mini，')), findsOneWidget);
  });

  /// Past a fold's flight: the frame that starts it, the flight's first tick (its clock starts there), the flight,
  /// and the frame after it lands.
  Future<void> landed(WidgetTester tester) async {
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 16));
    await tester.pump(const Duration(milliseconds: 500));
    await tester.pump();
  }

  group('device column fold', () {
    testWidgets('folded devices stand in one deck at the far left, under the 本机 card, evenly spaced', (tester) async {
      hosts = [
        {'id': 'm1', 'name': 'mini'},
        {'id': 'm2', 'name': 'gpu'},
        {'id': 'm3', 'name': 'air'},
      ];
      await boot(tester);
      await show(tester);
      for (final id in ['m1', 'm3']) {
        await tester.tap(find.byKey(Key('column-$id-fold')));
        await landed(tester);
      }
      Rect r(String k) => tester.getRect(find.byKey(Key(k)));
      // No local service: 本机 is the deck's first card; m1 and m3 follow in order, 12 apart, one above the other.
      expect(r('column-m1').left, r('column-local').left);
      expect(r('column-m3').left, r('column-local').left);
      expect(r('column-m1').top - r('column-local').bottom, closeTo(12, 0.01));
      expect(r('column-m3').top - r('column-m1').bottom, closeTo(12, 0.01));
      // The open column starts right of the deck, at the top; it slid there while m1 and m3 folded.
      expect(r('column-m2').left, r('column-local').right + 12);
      expect(r('column-m2').top, r('column-local').top);
    });

    testWidgets('folding flies the column into its card in the deck; opening flies it back', (tester) async {
      await boot(tester);
      await show(tester);
      await tester.tap(find.byKey(const Key('column-m1-fold')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.byKey(const Key('flight-m1')), findsOneWidget);
      // The card waits, unseen, until the flight lands on it.
      Opacity cover() => tester.widget<Opacity>(
          find.ancestor(of: find.byKey(const Key('column-m1')), matching: find.byType(Opacity)).first);
      expect(cover().opacity, 0);
      await tester.pump(const Duration(milliseconds: 500));
      await tester.pump();
      expect(find.byKey(const Key('flight-m1')), findsNothing);
      expect(cover().opacity, 1);
      await tester.tap(find.byKey(const Key('column-m1-folded')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.byKey(const Key('flight-m1')), findsOneWidget);
      await tester.pump(const Duration(milliseconds: 500));
      await tester.pump();
      expect(find.byKey(const Key('flight-m1')), findsNothing);
      expect(tester.getSize(find.byKey(const Key('column-m1'))).width, greaterThanOrEqualTo(220));
    });

    testWidgets('a column that a fold moves slides to its new place with the flight', (tester) async {
      hosts = [
        {'id': 'm1', 'name': 'mini'},
        {'id': 'm2', 'name': 'gpu'},
      ];
      await boot(tester);
      await show(tester);
      final was = tester.getRect(find.byKey(const Key('column-m2'))).left;
      await tester.tap(find.byKey(const Key('column-m1-fold')));
      await tester.pump();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 210));
      final mid = tester.getRect(find.byKey(const Key('column-m2'))).left;
      await tester.pump(const Duration(milliseconds: 500));
      await tester.pump();
      final now = tester.getRect(find.byKey(const Key('column-m2'))).left;
      expect(now, lessThan(was));
      expect(mid, lessThan(was));
      expect(mid, greaterThan(now));
    });

    // SF-261212-17, SF-261213-01, SF-261213-06: however many devices are open, every device column is as wide as the
    // first row's, a row holds at most 5 columns (an open 本机 one of them),
    // and the first row fills the wall from edge to edge (12 from the screen's edges, 12 between columns); a shorter
    // row after it starts at the left under the first row's columns and leaves the right empty. On the Duo (unfolded,
    // landscape with and without the right inset, portrait), the iPad and Mac windows.
    for (final (what, w) in const [
      ('Duo landscape', 951.0),
      ('Duo landscape, right inset', 867.0),
      ('Duo portrait', 669.0),
      ('iPad landscape', 1194.0),
      ('iPad portrait', 834.0),
      ('Mac 1280', 1280.0),
      ('Mac 1700', 1700.0),
      ('Mac 2400', 2400.0),
    ]) {
      for (final localOpen in [false, true]) {
        for (final n in [1, 2, 3, 4, 5, 6, 7, 11]) {
          testWidgets('$what, $n open${localOpen ? ', 本机 open' : ''}: every column as wide as the first row\'s',
              (tester) async {
            hosts = [for (var i = 1; i <= n; i++) {'id': 'm$i', 'name': 'dev$i'}];
            await boot(tester);
            tester.view.physicalSize = Size(w, 900);
            if (localOpen) s.openLocalColumn(true);
            s.toggleOverview();
            await tester.pumpWidget(wrap(Align(
              alignment: Alignment.topLeft,
              child: SizedBox(width: w, height: 700, child: Overview(state: s)),
            )));
            await tester.pump();
            expect(tester.takeException(), isNull);
            Rect r(String k) => tester.getRect(find.byKey(Key(k)));
            final wall = r('wall');
            expect(wall.left, closeTo(12, 0.01));
            expect(wall.right, closeTo(w - 12, 0.01));
            final local = r('column-local');
            expect(local.left, closeTo(wall.left, 0.01));
            // Right of the deck (本机's open column, or its folded card): the open devices, row by row.
            final start = local.right + 12;
            final cols = [for (var i = 1; i <= n; i++) r('column-m$i')];
            final rows = <List<Rect>>[];
            for (final c in cols) {
              if (rows.isEmpty || (c.top - rows.last.first.top).abs() > 0.01) {
                rows.add([c]);
              } else {
                rows.last.add(c);
              }
            }
            // Every column is as wide as the first row's first, to a pixel, and at least 220.
            final col = rows.first.first.width;
            expect(col, greaterThanOrEqualTo(220 - 0.01));
            for (final c in cols) {
              expect(c.width, closeTo(col, 1));
            }
            // The first row fills the wall: 12 from the screen's right edge.
            expect(rows.first.last.right, closeTo(w - 12, 0.01), reason: 'no space left at the right of the first row');
            for (final row in rows) {
              // Each row starts at the left, under the first row's columns, 12 between columns.
              expect(row.first.left, closeTo(start, 0.01));
              for (var i = 1; i < row.length; i++) {
                expect(row[i].left - row[i - 1].right, closeTo(12, 0.01));
                expect(row[i].left, closeTo(rows.first[i].left, 1));
              }
            }
            // The first row holds as many as fit at 220 (or all, if fewer); the rows after it are full but the last.
            // (An open 本机 takes one of the wall's places, whatever width it got.)
            // At most 5 a row, an open 本机 one of them (SF-261213-06).
            final fit = localOpen
                ? (math.min(5, ((wall.width + 12) / 232).floor()) - 1).clamp(1, n)
                : math.min(5, (((wall.right - start) + 12) / 232).floor());
            for (final row in rows) {
              expect(row.length + (localOpen ? 1 : 0), lessThanOrEqualTo(5), reason: 'at most 5 columns a row');
            }
            expect(rows.first.length, n < fit ? n : fit);
            for (var i = 0; i < rows.length; i++) {
              if (i < rows.length - 1) expect(rows[i].length, rows.first.length);
              expect(rows[i].length, inInclusiveRange(1, rows.first.length));
            }
            // Fewer open than fit: all in one row.
            if (n <= fit) expect(rows, hasLength(1));
            // An open 本机 is as wide as every column.
            if (localOpen) expect(local.width, closeTo(col, 1));
            if (!localOpen) expect(local.width, 60);
          });
        }
      }
    }

    // SF-261213-24: the project cells (「全部」's bottom row, 其他 N 个项目 opened) lay out like the device wall: the first
    // row fills the width (its last cell's right is the grid's right), the rows after it keep the first row's width and
    // start at the left, at most 6 a row, no sideways scrolling. Phone, iPad portrait, Duo, iPad, Mac windows.
    for (final w in const [390.0, 834.0, 951.0, 1194.0, 1280.0, 1700.0, 2560.0]) {
      for (final n in const [1, 3, 7, 13]) {
        for (final other in [false, true]) {
          testWidgets('${other ? '其他 N 个项目' : '全部'}, ${w.toInt()} wide, $n projects: the cells fill the first row and wrap',
              (tester) async {
            await boot(tester);
            tester.view.physicalSize = Size(w, 3000);
            // 全部: 自由区 and n projects. 其他: in the first of n + 1 projects, 自由区 and the n others.
            final ids = [for (var i = 0; i < (other ? n + 1 : n); i++) s.createProject('项目$i')!.id];
            if (other) s.switchProject(ids.first);
            s.toggleOverview();
            await tester.pumpWidget(wrap(Align(
              alignment: Alignment.topLeft,
              child: SizedBox(width: w, height: 3000, child: Overview(state: s)),
            )));
            await tester.pump();
            final gridKey = other ? 'ov-other-projects' : 'ov-projects';
            if (other) {
              expect(find.byKey(Key(gridKey)), findsNothing);
              await tester.tap(find.byKey(const Key('ov-other-fold')));
              await tester.pump();
            }
            expect(tester.takeException(), isNull);
            final grid = tester.getRect(find.byKey(Key(gridKey)));
            // The grid takes the whole width, 12 from each edge.
            expect(grid.left, closeTo(12, 0.01));
            expect(grid.right, closeTo(w - 12, 0.01));
            final cells = [
              tester.getRect(find.byKey(const Key('ov-project-free-zone'))),
              for (final id in other ? ids.skip(1) : ids) tester.getRect(find.byKey(Key('ov-project-$id'))),
            ];
            expect(cells, hasLength(n + 1));
            final rows = <List<Rect>>[];
            for (final c in cells) {
              if (rows.isEmpty || (c.top - rows.last.first.top).abs() > 0.01) {
                rows.add([c]);
              } else {
                rows.last.add(c);
              }
            }
            // No space at the right of the first row.
            expect(rows.first.last.right, closeTo(grid.right, 1), reason: 'the first row fills the width');
            final col = rows.first.first.width;
            if (w - 24 >= 200) expect(col, greaterThanOrEqualTo(200 - 0.01));
            final fit = math.min(6, ((grid.width + 12) / 212).floor()).clamp(1, 6);
            expect(rows.first.length, math.min(n + 1, fit));
            for (var i = 0; i < rows.length; i++) {
              final row = rows[i];
              expect(row.length, lessThanOrEqualTo(6), reason: 'at most 6 a row');
              if (i < rows.length - 1) expect(row.length, rows.first.length, reason: 'only the last row is short');
              // Each row starts at the left, under the first row's cells, each as wide, 12 between.
              expect(row.first.left, closeTo(grid.left, 0.01));
              for (var j = 0; j < row.length; j++) {
                expect(row[j].width, closeTo(col, 1));
                expect(row[j].left, closeTo(rows.first[j].left, 1));
                if (j > 0) expect(row[j].left - row[j - 1].right, closeTo(12, 0.01));
              }
              if (i > 0) expect(row.first.top - rows[i - 1].first.bottom, closeTo(12, 0.01));
            }
            // Nothing scrolls sideways.
            for (final e in find.descendant(of: find.byKey(Key(gridKey)), matching: find.byType(Scrollable)).evaluate()) {
              expect((e.widget as Scrollable).axisDirection, isNot(anyOf(AxisDirection.left, AxisDirection.right)));
            }
            expect(find.descendant(of: find.byKey(Key(gridKey)), matching: find.byType(Scrollable)), findsNothing);
          });
        }
      }
    }

    testWidgets('phone width, one project cell a row: the whole name and every status lamp show (SF-261213-24)',
        (tester) async {
      await boot(tester, apps: ['m1/a']);
      tester.view.physicalSize = const Size(390, 1600);
      final p = s.createProject('官网改版 2027 春季上线计划')!;
      for (var k = 0; k < 6; k++) {
        s.addMember(p.id, AppRef('m1', 'app$k', 'app$k'));
      }
      s.toggleOverview();
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 390, height: 1600, child: Overview(state: s)),
      )));
      await tester.pump();
      expect(tester.takeException(), isNull);
      final cell = tester.getRect(find.byKey(Key('ov-project-${p.id}')));
      expect(cell.width, closeTo(390 - 24, 0.01));
      final name = find.descendant(of: find.byKey(Key('ov-project-${p.id}')), matching: find.text('官网改版 2027 春季上线计划'));
      expect(tester.renderObject<RenderParagraph>(name).didExceedMaxLines, isFalse, reason: 'the whole name shows');
      final lamps = find.descendant(of: find.byKey(Key('ov-project-${p.id}')), matching: find.byType(StatusLamp));
      expect(lamps, findsNWidgets(6));
      for (final l in lamps.evaluate()) {
        final r = tester.getRect(find.byWidget(l.widget));
        expect(cell.contains(r.topLeft) && cell.contains(r.bottomRight - const Offset(0.01, 0.01)), isTrue);
      }
    });

    testWidgets('folding one device and opening one again: the widths are worked out again, all still equal '
        '(SF-261213-01)', (tester) async {
      hosts = [for (var i = 1; i <= 5; i++) {'id': 'm$i', 'name': 'dev$i'}];
      await boot(tester);
      tester.view.physicalSize = const Size(951, 900);
      s.toggleOverview();
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 951, height: 900, child: Overview(state: s)),
      )));
      await tester.pump();
      Rect r(String k) => tester.getRect(find.byKey(Key(k)));
      List<String> open() => [for (var i = 1; i <= 5; i++) 'm$i'].where((k) => r('column-$k').width > 61).toList();
      void allEqual(double want, String when) {
        for (final k in open()) {
          expect(r('column-$k').width, closeTo(want, 1), reason: '$when: $k');
        }
        final firstTop = r('column-${open().first}').top;
        final rights = [for (final k in open()) if ((r('column-$k').top - firstTop).abs() < 0.01) r('column-$k').right];
        expect(rights.last, closeTo(951 - 12, 0.01), reason: '$when: the first row fills the wall');
      }

      // 本机 folded: the wall is 927, the card and a gap leave 855, which fits 3 at 277 each: 3 + 2.
      allEqual((855 - 24) / 3, '5 open');
      expect(r('column-m5').width, closeTo(r('column-m1').width, 0.01));
      expect(r('column-m4').left, closeTo(r('column-m1').left, 0.01));
      // Fold m2: 4 open, 3 + 1, still 277 each.
      await tester.tap(find.byKey(const Key('column-m2-fold')));
      await landed(tester);
      expect(open(), ['m1', 'm3', 'm4', 'm5']);
      allEqual((855 - 24) / 3, 'm2 folded');
      // Open 本机: it joins the first row, 4 across 927 at 222.75: 本机 + 3, then 1.
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await landed(tester);
      allEqual((927 - 36) / 4, '本机 open');
      expect(r('column-local').width, closeTo((927 - 36) / 4, 1));
      // Open m2 again: 5 open beside 本机, 3 + 2, the widths stay.
      await tester.tap(find.byKey(const Key('column-m2-folded')));
      await landed(tester);
      expect(open(), ['m1', 'm2', 'm3', 'm4', 'm5']);
      allEqual((927 - 36) / 4, 'm2 open again');
      expect(tester.takeException(), isNull);
    });

    testWidgets('a folded device leaves the row to the open ones: they still fill it (SF-261212-17)', (tester) async {
      hosts = [for (var i = 1; i <= 4; i++) {'id': 'm$i', 'name': 'dev$i'}];
      await boot(tester);
      tester.view.physicalSize = const Size(951, 669);
      s.foldDevice('m2', true);
      s.toggleOverview();
      await tester.pumpWidget(wrap(SizedBox(width: 951, height: 669, child: Overview(state: s))));
      await tester.pump();
      Rect r(String k) => tester.getRect(find.byKey(Key(k)));
      // 本机 and m2 stand in the deck; m1, m3 and m4 share one row right of it, to the wall's right edge.
      expect(r('column-m2').left, r('column-local').left);
      expect(r('column-m1').left, closeTo(r('column-local').right + 12, 0.01));
      expect(r('column-m3').top, r('column-m1').top);
      expect(r('column-m4').top, r('column-m1').top);
      expect(r('column-m4').right, closeTo(951 - 12, 0.01));
    });

    testWidgets('with 本机 open, the cards stand under its column', (tester) async {
      await boot(tester);
      await show(tester);
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await landed(tester);
      await tester.tap(find.byKey(const Key('column-m1-fold')));
      await landed(tester);
      Rect r(String k) => tester.getRect(find.byKey(Key(k)));
      // Alone open, it fills the wall (SF-261212-17).
      expect(r('column-local').width, closeTo(r('wall').width, 0.01));
      expect(r('column-m1').left, r('column-local').left);
      expect(r('column-m1').top - r('column-local').bottom, closeTo(12, 0.01));
    });


    testWidgets('every device folds to a strip and opens again; the fold is saved', (tester) async {
      await boot(tester);
      await show(tester);
      expect(find.byKey(const Key('column-m1-fold')), findsOneWidget);
      await tester.tap(find.byKey(const Key('column-m1-fold')));
      await tester.pump();
      expect(find.byKey(const Key('column-m1-folded')), findsOneWidget);
      // A badge at an ID card's proportions.
      expect(tester.getSize(find.byKey(const Key('column-m1'))), Size(60, 60 * 85.6 / 54));
      expect(inside('column-m1', find.text('MI')), findsOneWidget);
      expect(s.prefs.foldedDevices, {'m1'});
      await tester.tap(find.byKey(const Key('column-m1-folded')));
      await tester.pump();
      expect(tester.getSize(find.byKey(const Key('column-m1'))).width, greaterThanOrEqualTo(220));
      expect(s.prefs.foldedDevices, isEmpty);
    });

    testWidgets('a device the user folded reads no load, so its badge keeps its plain lamp (SF-261212-11)', (tester) async {
      await boot(tester);
      await show(tester);
      await tester.tap(find.byKey(const Key('column-m1-fold')));
      await tester.pump();
      expect(find.byKey(const Key('column-m1-alert')), findsNothing);
      expect(inside('column-m1', find.byType(StatusLamp)), findsOneWidget);
      await tester.runAsync(() async {
        t.emit({
          'event': 'load', 'id': 'm1', 'at': 1764100000, 'headroom': 4, 'tightest': 'disk', 'term': true,
          'warnings': [
            {'item': 'disk:/', 'level': 'danger', 'text': '磁盘快满了'},
          ],
        });
        await flush();
      });
      await tester.pump();
      expect(s.hub!.loads['m1'], isNull, reason: 'a late load line of a folded device is not kept');
      expect(find.byKey(const Key('column-m1-alert')), findsNothing);
      expect(inside('column-m1', find.byType(StatusLamp)), findsOneWidget);
    });

    testWidgets('an open 本机 lines up with the other devices: same name, lamp and load rows', (tester) async {
      await boot(tester);
      await show(tester);
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      expect(tester.getTopLeft(find.byKey(const Key('os-mark-local'))).dy,
          tester.getTopLeft(find.byKey(const Key('os-mark-m1'))).dy);
    });
  });

  group('local column fold', () {
    testWidgets('no local service: the 本机 column starts folded, as a badge', (tester) async {
      hubVersion = '0.14.7';
      await boot(tester);
      await show(tester);
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
      expect(tester.getSize(find.byKey(const Key('column-local'))).width, 60);
      expect(inside('column-local', find.text('本机')), findsOneWidget);
      expect(find.byKey(const Key('os-mark-local')), findsOneWidget);
      expect(inside('column-local', find.text('没有打开的 app')), findsNothing);
      expect(find.byKey(const Key('version-local')), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a tap opens it; the fold button closes it again', (tester) async {
      hubVersion = '0.14.7';
      await boot(tester);
      await show(tester);
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      // As wide as m1's beside it (SF-261212-17).
      expect(tester.getSize(find.byKey(const Key('column-local'))).width,
          closeTo(tester.getSize(find.byKey(const Key('column-m1'))).width, 0.01));
      expect(find.byKey(const Key('version-local')), findsOneWidget);
      // No service here (iOS, Android): nothing to rename it with, so the name is plain 本机.
      expect(inside('column-local', find.text('本机')), findsOneWidget);
      await tester.tap(find.byKey(const Key('column-local-menu')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('column-menu-fold-local')), findsOneWidget);
      expect(find.byKey(const Key('column-menu-rename-local')), findsNothing);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('column-local-fold')));
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
    });

    testWidgets('stays open across rebuilds', (tester) async {
      await boot(tester);
      await show(tester);
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      s.say('x');
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsNothing);
      expect(find.byKey(const Key('column-local-fold')), findsOneWidget);
    });

    testWidgets('stays open after leaving the overview and coming back', (tester) async {
      await boot(tester);
      await show(tester);
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      // Leaving 全景 unmounts the overview (the stage takes its place); coming back mounts a fresh one.
      await tester.pumpWidget(wrap(const SizedBox()));
      await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 700, child: Overview(state: s))));
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsNothing);
      expect(find.byKey(const Key('column-local-fold')), findsOneWidget);
    });

    testWidgets('the fold button is a touch-sized target', (tester) async {
      await boot(tester);
      await show(tester);
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      final size = tester.getSize(find.byKey(const Key('column-local-fold')));
      expect(size.height, greaterThanOrEqualTo(44));
      expect(size.width, greaterThanOrEqualTo(44));
    });

    Future<_Mon> showPc(WidgetTester tester, [_Mon? given]) async {
      s.toggleOverview();
      final m = given ?? _Mon();
      addTearDown(m.dispose);
      await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 700, child: Overview(state: s, monitor: m))));
      await tester.pump();
      return m;
    }

    /// 「改名…」 in the open 本机's menu.
    Future<void> renameFromMenu(WidgetTester tester) async {
      await tester.tap(find.byKey(const Key('column-local-menu')));
      await tester.pumpAndSettle();
      expect(inside('column-menu-rename-local', find.text('改名…')), findsOneWidget);
      await tester.tap(find.byKey(const Key('column-menu-rename-local')));
      await tester.pumpAndSettle();
    }

    final one = [const ServiceSession(1, 'm1', 'desktop:', 'relay', null)];
    final two = [...one, const ServiceSession(2, 'm1', 'term:', 'relay', null)];

    testWidgets('本机 folds by itself, not by the user: it still reads its load and its badge warns (SF-261212-11)',
        (tester) async {
      await boot(tester);
      final m = await showPc(tester, _Mon(localId: 'me'));
      m.setStatus(const ServiceStatus(id: 'me'));
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
      m.load = DeviceLoad.fromJson({
        'at': 1764100000, 'headroom': 4, 'tightest': 'disk', 'term': true,
        'warnings': [
          {'item': 'disk:/', 'level': 'danger', 'text': '磁盘快满了'},
        ],
      });
      m.setStatus(const ServiceStatus(id: 'me'));
      await tester.pump();
      expect(find.byKey(const Key('column-local-alert')), findsOneWidget);
      expect(s.prefs.foldedDevices, isEmpty);
    });

    testWidgets('the open 本机 shows this computer\'s name; 改名… in its menu renames it, and the column follows',
        (tester) async {
      await boot(tester);
      final m = await showPc(tester);
      m.setStatus(ServiceStatus(name: 'Studio', sessions: one));
      await tester.pump();
      expect(inside('column-local', find.text('Studio')), findsOneWidget);
      expect(inside('column-local', find.text('本机 · 在线')), findsOneWidget);
      // Same place and look as another device's name.
      final local = tester.widget<Text>(inside('column-local', find.text('Studio')));
      final other = tester.widget<Text>(inside('column-m1', find.text('mini')));
      expect(local.style?.fontWeight, other.style?.fontWeight);
      expect(local.style?.color, other.style?.color);
      expect(tester.getTopLeft(find.byKey(const Key('os-mark-local'))).dy,
          tester.getTopLeft(find.byKey(const Key('os-mark-m1'))).dy);
      // A tap on the name does nothing: renaming is in the menu.
      await tester.tap(inside('column-local', find.text('Studio')));
      await tester.pumpAndSettle();
      expect(find.text('修改本机名'), findsNothing);

      await renameFromMenu(tester);
      expect(find.text('修改本机名'), findsOneWidget);
      final field = find.widgetWithText(TextField, 'Studio');
      expect(field, findsOneWidget);
      await tester.enterText(field, ' 书房 Mac ');
      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();
      expect(m.named, ['书房 Mac']);
      expect(find.text('修改本机名'), findsNothing);
      expect(inside('column-local', find.text('书房 Mac')), findsOneWidget);
      // Folded, the strip still reads 本机: it is the one this computer has.
      await tester.tap(find.byKey(const Key('column-local-fold')));
      await tester.pump();
      expect(inside('column-local', find.text('本机')), findsOneWidget);
      expect(find.bySemanticsLabel(RegExp(r'^展开 本机，')), findsOneWidget);
    });

    testWidgets('a refused name keeps the box open and says why; 取消 changes nothing', (tester) async {
      await boot(tester);
      final m = await showPc(tester);
      m.setStatus(ServiceStatus(name: 'Studio', sessions: one));
      m.refuse = ServiceException('bad name');
      await tester.pump();
      await renameFromMenu(tester);
      await tester.enterText(find.widgetWithText(TextField, 'Studio'), '   ');
      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();
      expect(find.text('名字不能为空，不能有控制字符，最长 64 个字符'), findsOneWidget);
      expect(find.text('修改本机名'), findsOneWidget);
      await tester.tap(find.text('取消'));
      await tester.pumpAndSettle();
      expect(find.text('修改本机名'), findsNothing);
      expect(inside('column-local', find.text('Studio')), findsOneWidget);
    });

    testWidgets('an unchanged name is not sent', (tester) async {
      await boot(tester);
      final m = await showPc(tester);
      m.setStatus(ServiceStatus(name: 'Studio', sessions: one));
      await tester.pump();
      await renameFromMenu(tester);
      await tester.tap(find.text('保存'));
      await tester.pumpAndSettle();
      expect(m.named, isEmpty);
      expect(find.text('修改本机名'), findsNothing);
    });

    testWidgets('PC with nobody connected in: 本机 starts folded', (tester) async {
      await boot(tester);
      await showPc(tester);
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
      expect(tester.getSize(find.byKey(const Key('column-local'))).width, 60);
    });

    testWidgets('PC opens 本机 while someone is connected in, folds when they leave', (tester) async {
      await boot(tester);
      final m = await showPc(tester);
      m.set(one);
      await tester.pump();
      // As wide as m1's beside it (SF-261212-17).
      expect(tester.getSize(find.byKey(const Key('column-local'))).width,
          closeTo(tester.getSize(find.byKey(const Key('column-m1'))).width, 0.01));
      expect(find.byKey(const Key('column-local-fold')), findsOneWidget);
      m.set(const []);
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
    });

    testWidgets('a manual fold sticks while sessions come and go', (tester) async {
      await boot(tester);
      final m = await showPc(tester);
      m.set(one);
      await tester.pump();
      await tester.tap(find.byKey(const Key('column-local-fold')));
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
      for (final x in [two, const <ServiceSession>[], one]) {
        m.set(x);
        await tester.pump();
        expect(find.byKey(const Key('column-local-folded')), findsOneWidget, reason: '${x.length}');
      }
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      m.set(const []);
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsNothing);
      expect(find.byKey(const Key('column-local-fold')), findsOneWidget);
    });

    TermList terms(List<(String, String?)> rows) => TermList('local', terms: [
          for (final (id, host) in rows) TermRow(id, id.substring(9), 'zsh', host, 1, 0, 1, false, false),
        ]);

    testWidgets('the local column opens itself while a rapp terminal runs', (tester) async {
      await boot(tester);
      final m = await showPc(tester);
      m.setTerms(terms([('term:pty:a', null)]));
      await tester.pump();
      expect(find.byKey(const Key('local-terms')), findsOneWidget);
      expect(find.byKey(const Key('local-term-term:pty:a')), findsOneWidget);
      // The card is the column's first block, above the sessions.
      expect(tester.getTopLeft(find.byKey(const Key('local-terms'))).dy,
          lessThan(tester.getTopLeft(find.byKey(const Key('local-services'))).dy));
      m.setTerms(terms(const []));
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
    });

    testWidgets('rows from other hosts are not shown and do not open the column', (tester) async {
      await boot(tester);
      final m = await showPc(tester);
      m.setTerms(terms([('term:pty@srv:b', 'srv')]));
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      expect(find.byKey(const Key('local-terms')), findsOneWidget);
      expect(find.byKey(const Key('local-term-term:pty@srv:b')), findsNothing);
    });

    testWidgets('no card without terminal support', (tester) async {
      await boot(tester);
      await showPc(tester);
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      expect(find.byKey(const Key('local-terms')), findsNothing);
    });

    testWidgets('新建 on the card opens one on this machine; a second tap while it waits does nothing', (tester) async {
      // The app hands the window and its state the same monitor.
      final m = _Mon();
      await boot(tester, monitor: m);
      await showPc(tester, m);
      m.setTerms(const TermList('local', hosts: [TermHost(null, launchers: ['Terminal'])]));
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('local-terms-new')));
      await tester.pump();
      expect(m.opens, 1);
      await tester.tap(find.byKey(const Key('local-terms-new')));
      await tester.pump();
      expect(m.opens, 1);
      m.gate.complete('term:pty:n');
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
    });

    testWidgets('the open 本机 column shows 连上的服务; the strip does not', (tester) async {
      hubVersion = '0.14.7';
      await boot(tester);
      await show(tester);
      expect(find.byKey(const Key('local-services')), findsNothing);
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      expect(find.byKey(const Key('local-services')), findsOneWidget);
      expect(tester.getTopLeft(find.byKey(const Key('local-services'))).dy,
          lessThan(tester.getTopLeft(find.byKey(const Key('version-local'))).dy));
    });

    testWidgets('remote columns have no 连上的服务', (tester) async {
      hosts = [{'id': 'm1', 'name': 'mac1'}];
      await boot(tester);
      await show(tester);
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      expect(find.descendant(of: find.byKey(const Key('column-m1')), matching: find.byKey(const Key('local-services'))),
          findsNothing);
      expect(find.byKey(const Key('local-services')), findsOneWidget);
    });

    testWidgets('Linux desktop: 本机 folds while idle, opens on inbound with 本机 · :8102 center status, and folds back',
        (tester) async {
      final sync = FakeStateSync(tmp.path)
        ..status = StateStatus.connected
        ..url = Uri.parse('http://127.0.0.1:8102');
      addTearDown(sync.dispose);
      await boot(tester, localOs: DeviceOs.omarchy, stateSync: sync);
      s.toggleOverview();
      final m = _Mon(localId: 'linux999', host: 'linux999')..set(const []);
      addTearDown(m.dispose);
      await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 700, child: Overview(state: s, monitor: m))));
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
      expect(tester.getSize(find.byKey(const Key('column-local'))).width, 60);
      expect(find.byKey(const Key('local-services')), findsNothing);

      m.set(one);
      await tester.pump();
      await tester.pump();
      // As wide as m1's beside it (SF-261212-17).
      expect(tester.getSize(find.byKey(const Key('column-local'))).width,
          closeTo(tester.getSize(find.byKey(const Key('column-m1'))).width, 0.01));
      expect(find.byKey(const Key('local-services')), findsOneWidget);
      expect(find.text('本机 · :8102'), findsOneWidget);
      expect(find.text('LLM 网关'), findsOneWidget);

      m.set(const []);
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    Map<String, dynamic> noLockLine(String id, bool on) =>
        {'event': 'load', 'id': id, 'at': 1764100000, 'headroom': 30, 'tightest': 'cpu', 'term': true, 'no_lock': on, 'no_lock_held': true};

    testWidgets('no_lock_sits_on_the_desktop_card_only', (tester) async {
      await boot(tester);
      final m = await showPc(tester);
      m.load = DeviceLoad.fromJson(noLockLine('local', true));
      m.notifyListeners();
      t.emit(noLockLine('m1', false));
      await tester.pump();
      await tester.pump();
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      // No 桌面 card anywhere yet (本机 never has one): no switch, and no card of its own.
      expect(find.byKey(const Key('load-row-m1')), findsOneWidget);
      expect(find.byKey(const Key('no-lock-local')), findsNothing);
      expect(find.byKey(const Key('no-lock-m1')), findsNothing);
      expect(find.text('不锁屏'), findsNothing);
      // Another app in 常用 gets none; the 桌面 gets it in the middle of its own line.
      s.toggleFavorite('m1', 'com.apple.Notes', 'Notes');
      s.toggleFavorite('m1', 'desktop:', '桌面');
      await tester.pump();
      final desk = find.byKey(const Key('ov-favorite-m1/desktop:'));
      expect(find.descendant(of: find.byKey(const Key('ov-favorite-m1/com.apple.Notes')), matching: find.text('不锁屏')),
          findsNothing);
      expect(find.descendant(of: desk, matching: find.byKey(const Key('no-lock-m1'))), findsOneWidget);
      expect(tester.getSize(desk).height, 48);
      final word = tester.getRect(find.byKey(const Key('no-lock-switch-m1')));
      expect(word.left, greaterThan(tester.getRect(find.descendant(of: desk, matching: find.text('桌面'))).right));
      expect(word.right, lessThan(tester.getRect(find.descendant(of: desk, matching: find.text('打开'))).left));
      // Off: a lock, no word.
      expect(tester.widget<Icon>(find.byKey(const Key('no-lock-switch-m1'))).icon, Icons.lock_outline);
      expect(find.byKey(const Key('no-lock-word-m1')), findsNothing);
      // A long press shows what it does now.
      expect(tester.widget<Tooltip>(find.byKey(const Key('no-lock-m1'))).message, '没人连着时，会按系统设置熄屏、锁屏');
      // A tap on the lock flips it through the hub and does not open the desktop. Once the columns have landed: a card
      // still flying is painted where it was and tapped where it is.
      await landed(tester);
      await tester.tap(find.byKey(const Key('no-lock-switch-m1')));
      await tester.pump();
      expect(t.sent.where((x) => x['cmd'] == 'no_lock').map((x) => (x['id'], x['on'])), [('m1', true)]);
      expect(t.sent.where((x) => x['cmd'] == 'open'), isEmpty);
      t.emit({'event': 'load', 'id': 'm1', 'gone': true});
      await tester.pump();
    });

    testWidgets('no switch on the 桌面 card where the snapshot has no no_lock key', (tester) async {
      await boot(tester);
      await showPc(tester);
      s.toggleFavorite('m1', 'desktop:', '桌面');
      t.emit({'event': 'load', 'id': 'm1', 'at': 1764100000, 'headroom': 30, 'tightest': 'cpu', 'term': true});
      await tester.pump();
      await tester.pump();
      expect(find.byKey(const Key('load-row-m1')), findsOneWidget);
      expect(find.byKey(const Key('ov-favorite-m1/desktop:')), findsOneWidget);
      expect(find.byKey(const Key('no-lock-m1')), findsNothing);
      t.emit({'event': 'load', 'id': 'm1', 'gone': true});
      await tester.pump();
    });

    testWidgets('the folded 本机 badge carries no 不锁屏 mark', (tester) async {
      await boot(tester);
      final m = await showPc(tester);
      m.load = DeviceLoad.fromJson(noLockLine('local', true));
      m.notifyListeners();
      await tester.pump();
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
      expect(find.byKey(const Key('column-local-no-lock')), findsNothing);
      expect(find.bySemanticsLabel(RegExp(r'^展开 本机，')), findsOneWidget);
      // A tap opens it.
      await tester.tap(find.byKey(const Key('column-local-folded')));
      await tester.pump();
      expect(find.byKey(const Key('column-local-fold')), findsOneWidget);
    });

    testWidgets('Linux desktop: 本机 column shows clickable LocalTerms and no 不锁屏 switch',
        variant: TargetPlatformVariant.only(TargetPlatform.linux), (tester) async {
      final m = _Mon();
      await boot(tester, localOs: DeviceOs.omarchy, monitor: m);
      await showPc(tester, m);
      m.load = DeviceLoad.fromJson(noLockLine('local', true));
      m.notifyListeners();
      await tester.pump();
      // The folded badge, without a 不锁屏 mark.
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
      expect(find.byKey(const Key('column-local-no-lock')), findsNothing);

      // A local rapp terminal auto-opens the 本机 column with clickable rows on Linux and no 不锁屏 switch (no 桌面 card).
      m.setTerms(terms([('term:pty:lin1', null)]));
      await tester.pump();
      expect(find.byKey(const Key('local-terms')), findsOneWidget);
      final row = find.byKey(const Key('local-term-term:pty:lin1'));
      expect(row, findsOneWidget);
      // 本机 has no 桌面 card, so no 不锁屏 switch.
      expect(find.byKey(const Key('no-lock-local')), findsNothing);

      await tester.tap(row);
      await tester.pump();
      expect(m.fronted, ['term:pty:lin1']);
    });

    testWidgets('Windows desktop: 本机 column shows clickable LocalTerms and no 不锁屏 switch',
        variant: TargetPlatformVariant.only(TargetPlatform.windows), (tester) async {
      final m = _Mon();
      await boot(tester, localOs: DeviceOs.windows, monitor: m);
      await showPc(tester, m);
      m.load = DeviceLoad.fromJson(noLockLine('local', true));
      m.notifyListeners();
      await tester.pump();
      // The folded badge, without a 不锁屏 mark.
      expect(find.byKey(const Key('column-local-folded')), findsOneWidget);
      expect(find.byKey(const Key('column-local-no-lock')), findsNothing);

      // A local rapp terminal auto-opens the 本机 column with clickable rows on Windows and no 不锁屏 switch (no 桌面 card).
      m.setTerms(terms([('term:pty:win1', null)]));
      await tester.pump();
      expect(find.byKey(const Key('local-terms')), findsOneWidget);
      final row = find.byKey(const Key('local-term-term:pty:win1'));
      expect(row, findsOneWidget);
      // 本机 has no 桌面 card, so no 不锁屏 switch.
      expect(find.byKey(const Key('no-lock-local')), findsNothing);

      await tester.tap(row);
      await tester.pump();
      expect(m.fronted, ['term:pty:win1']);
    });

    testWidgets('本机: more than 6 terminals fold into 还有 N 个; in a project the others fold into 其他 N', (tester) async {
      await boot(tester);
      final m = _Mon(localId: 'L1');
      await showPc(tester, m);
      m.set(const []);
      m.setTerms(terms([for (var i = 1; i <= 8; i++) ('term:pty:l$i', null)]));
      await tester.pump();
      Finder row(int i) => find.byKey(Key('local-term-term:pty:l$i'));
      int shown() => [for (var i = 1; i <= 8; i++) if (row(i).evaluate().isNotEmpty) i].length;
      expect(shown(), 6);
      final more = find.byKey(const Key('column-local-more'));
      expect(find.descendant(of: more, matching: find.text('还有 2 个')), findsOneWidget);
      await tester.ensureVisible(more);
      await tester.tap(more);
      await tester.pump();
      expect(shown(), 8);
      // A project holding l1 only.
      final a = s.createProject('甲')!;
      s.addMember(a.id, const AppRef('L1', 'term:pty:l1', 'l1'));
      s.switchProject(a.id);
      await tester.pump();
      expect(row(1), findsOneWidget);
      expect(row(2), findsNothing);
      final other = find.byKey(const Key('column-local-other'));
      expect(find.descendant(of: other, matching: find.text('其他 7')), findsOneWidget);
      await tester.ensureVisible(other);
      await tester.tap(other);
      await tester.pump();
      expect(shown(), 8);
    });

    testWidgets('本机: a working terminal past the first 6 shows without unfolding', (tester) async {
      await boot(tester);
      final m = _Mon(localId: 'L1');
      await showPc(tester, m);
      m.set(const []);
      m.setTerms(TermList('local', terms: [
        for (var i = 1; i <= 8; i++)
          TermRow('term:pty:l$i', 'l$i', 'zsh', null, 1, 0, 1, false, false, ps: i == 8 ? const TermPs('working') : null),
      ]));
      await tester.pump();
      expect(find.byKey(const Key('local-term-term:pty:l8')), findsOneWidget);
      expect(find.byKey(const Key('local-term-term:pty:l6')), findsNothing);
      expect(find.descendant(of: find.byKey(const Key('column-local-more')), matching: find.text('还有 2 个')), findsOneWidget);
    });

    testWidgets('本机: a terminal opened by a command is under its parent, or says who opened it', (tester) async {
      final m = _Mon(localId: 'L1');
      await boot(tester, monitor: m);
      await showPc(tester, m);
      m.setStatus(const ServiceStatus(id: 'L1', name: 'Studio', sessions: []));
      TermRow row(int i, [TermBy? by]) => TermRow('term:pty:l$i', 'l$i', 'zsh', null, 1, 0, 1, false, false, by: by);
      TermBy on(int i, {String dev = 'L1'}) => TermBy(dev, 'term:pty:l$i', 'old name');
      Finder card(int i) => find.byKey(Key('local-term-term:pty:l$i'));
      Finder says(int i, String word) => find.descendant(of: card(i), matching: find.textContaining(word));
      m.setTerms(TermList('local', terms: [
        row(1, on(3)), row(2, on(8)), row(3), row(4, on(9)), row(5, on(9, dev: 'm1')), for (var i = 6; i <= 8; i++) row(i),
      ]));
      // One on mini that a terminal here opened.
      s.hub!.termLists['m1'] = TermList('m1', terms: [
        TermRow('term:pty:far', 'far', 'zsh', null, 1, 0, 1, false, false, by: on(3)),
      ]);
      s.notifyListeners();
      await tester.pump();
      final three = tester.getRect(card(3)), one = tester.getRect(card(1));
      expect(one.top, moreOrLessEquals(three.bottom + 8));
      expect((one.left, one.right), (three.left + 16, three.right));
      expect(says(1, '开的'), findsNothing);
      expect(card(8), findsNothing, reason: 'under 还有 2 个');
      expect(says(2, '由 l8 开的'), findsOneWidget);
      expect(says(4, '原来由 old name 开的'), findsOneWidget);
      expect(says(5, '原来由 mini 的 old name 开的'), findsOneWidget);
      expect({for (var i = 2; i <= 5; i++) tester.getTopLeft(card(i)).dx}, {three.left});
      expect(inside('block-m1/term:pty:far', find.textContaining('由 Studio 的 l3 开的')), findsOneWidget);
      // A label on this machine is its service's.
      m.labels = const LabelTable(1, {'term:pty:l8': SessionLabel(title: '发版')});
      m.notifyListeners();
      await tester.pump();
      expect(says(2, '由 发版 开的'), findsOneWidget);
    });

    testWidgets('本机 with its 终端 card does not also say 没有打开的 app', (tester) async {
      await boot(tester);
      final m = await showPc(tester);
      m.setTerms(terms([('term:pty:a', null)]));
      await tester.pump();
      expect(find.byKey(const Key('local-terms')), findsOneWidget);
      expect(inside('column-local', find.text('没有打开的 app')), findsNothing);
    });
  });

  // ---- the project's canvas (canvas plan C C1, C2, C3, C14) ----

  testWidgets('画布 sits after 项目 in a project scope only', (tester) async {
    final saved = caps;
    addTearDown(() => caps = saved);
    caps = PlatformCaps.forOs('macos');
    await boot(tester);
    final a = s.createProject('甲')!;
    s.switchProject(a.id);
    await show(tester);
    expect(find.byKey(const Key('count-canvas')), findsOneWidget);
    expect(rectOf(tester, 'count-canvas').left, greaterThan(rectOf(tester, 'count-project').left));
    expect(valueOf(tester, 'count-canvas').data, '画布');
    // 自由区 has a 项目 block but no canvas; 全部 has neither.
    s.switchFreeZone();
    await tester.pump();
    expect(find.byKey(const Key('count-project')), findsOneWidget);
    expect(find.byKey(const Key('count-canvas')), findsNothing);
    s.leaveProject();
    await tester.pump();
    expect(find.byKey(const Key('count-canvas')), findsNothing);
    // Where there is no canvas host (CanvasHost.none), no block.
    s.switchProject(a.id);
    caps = const PlatformCaps(hasService: true, canvas: CanvasHost.none);
    s.notifyListeners();
    await tester.pump();
    expect(find.byKey(const Key('count-project')), findsOneWidget);
    expect(find.byKey(const Key('count-canvas')), findsNothing);
  });

  testWidgets('tapping 画布 on a computer opens it in the main area', (tester) async {
    final saved = caps, savedPane = newCanvasPane;
    addTearDown(() {
      caps = saved;
      newCanvasPane = savedPane;
    });
    caps = PlatformCaps.forOs('macos');
    final panes = <FakePane>[];
    newCanvasPane = () {
      final p = FakePane(() => Duration.zero);
      panes.add(p);
      return p;
    };
    await boot(tester, apps: ['m1/a']);
    frame(1);
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'a', 'a'));
    s.switchProject(a.id);
    if (!s.overview) s.toggleOverview();
    await tester.pumpWidget(wrap(
      MainWindow(state: s, monitor: ServiceMonitor(readToken: () async => null), control: null, fullscreen: _Fs()),
      disableAnimations: true,
    ));
    await tester.pump(const Duration(milliseconds: 100));
    Future<void> tapCanvas() async {
      await tester.tap(find.byKey(const Key('count-canvas')));
      await tester.pump();
      await tester.pump();
    }

    await tapCanvas();
    expect((s.canvas?.project, s.canvasShown), (a.id, true));
    expect((s.canvas!.drag, s.canvas!.touch), (true, false));
    expect(find.byType(CanvasPage), findsOneWidget);
    expect(find.byType(Overview), findsNothing);
    // 「‹」: back to 全景, the canvas closed.
    await tester.tap(find.byKey(const Key('canvas-back')));
    await tester.pump();
    expect(s.canvas, isNull);
    expect(panes.single.calls, contains('close'));
    expect(find.byType(Overview), findsOneWidget);
    // A working card's terminal on another device: the stage, the canvas closed (C3).
    await tapCanvas();
    final page = tester.widget<CanvasPage>(find.byType(CanvasPage));
    page.onEnter(tester.element(find.byType(CanvasPage)), 'm1', 'a', 'a');
    await tester.runAsync(flush);
    await tester.pump();
    expect(s.currentKey, 'm1/a');
    expect(s.canvas, isNull);
    expect(panes[1].calls, contains('close'));
    expect(find.byType(CanvasPage), findsNothing);
    // In its own window, it stays open; the block says where it is.
    s.toggleOverview();
    await tester.pump();
    await tapCanvas();
    panes.last.emit(const CanvasDetached(true));
    await tester.pump();
    expect(s.canvasDetached, isTrue);
    s.select('m1/a');
    await tester.pump();
    expect(s.canvas, isNotNull);
    expect(s.canvasShown, isFalse);
    expect(panes.last.calls, isNot(contains('close')));
    expect(find.byType(CanvasPage), findsNothing);
    s.toggleOverview();
    await tester.pump();
    expect(valueOf(tester, 'count-canvas').data, '画布');
    expect(inside('count-canvas', find.text('在独立窗口里')), findsOneWidget);
    // A past card tapped in its window while the stage shows: the canvas comes back here, this window comes to the
    // front and the report shows (C2).
    s.select('m1/a');
    await tester.pump();
    s.canvas!.onOpen!(const OpenReport(CanvasReport(node: 'n1', record: null, card: {
      'id': 'n1',
      'rapp': {'role': 'card', 'data': {'title': '修好登录'}},
    })));
    await tester.pump();
    await tester.pump();
    expect(s.canvasShown, isTrue);
    expect(find.byType(CanvasPage), findsOneWidget);
    expect(find.byKey(const Key('canvas-report')), findsOneWidget);
    expect(panes.last.calls, contains('showMain'));
    expect(panes.last.selects, contains('n1'));
    // Its window's close button closes the canvas.
    panes.last.emit(const CanvasWindowClosed());
    await tester.pump();
    await tester.pump();
    expect(s.canvas, isNull);
    expect(find.byType(CanvasPage), findsNothing);
    await tester.pump(const Duration(seconds: 1)); // the stage's resize settles
  });

  /// Boots on [os] with a fake canvas pane, a project 甲 with m1/a in it, and 全景 of that project in a main window.
  Future<(List<FakePane>, String)> bootCanvas(WidgetTester tester, String os,
      {PlatformCaps? with_, bool canDetach = false}) async {
    final saved = caps, savedPane = newCanvasPane;
    addTearDown(() {
      caps = saved;
      newCanvasPane = savedPane;
    });
    caps = with_ ?? PlatformCaps.forOs(os);
    final panes = <FakePane>[];
    newCanvasPane = () {
      final p = FakePane(() => Duration.zero)..canDetach = canDetach;
      panes.add(p);
      return p;
    };
    await boot(tester, apps: ['m1/a']);
    frame(1);
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'a', 'a'));
    s.switchProject(a.id);
    if (!s.overview) s.toggleOverview();
    await tester.pumpWidget(wrap(
      MainWindow(state: s, monitor: ServiceMonitor(readToken: () async => null), control: null, fullscreen: _Fs()),
      disableAnimations: true,
    ));
    await tester.pump(const Duration(milliseconds: 100));
    return (panes, a.id);
  }

  testWidgets('a 需要你 row for 余力 leaves a canvas in the main area for 全景', (tester) async {
    final (panes, _) = await bootCanvas(tester, 'macos');
    await tester.tap(find.byKey(const Key('count-canvas')));
    await tester.pump();
    expect(s.canvasShown, isTrue);
    s.goToNeed(const NeedItem(NeedKind.aiUsage, 'claude', 'Claude 额度快用完了', 1));
    await tester.pump();
    expect((s.overview, s.canvasShown, s.canvas), (true, false, null));
    expect(panes.single.calls, contains('close'));
    expect(find.byType(Overview), findsOneWidget);
    expect(find.byType(CanvasPage), findsNothing);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('a canvas put back shows over 日志 and the side panel', (tester) async {
    final (panes, _) = await bootCanvas(tester, 'macos');
    await tester.tap(find.byKey(const Key('count-canvas')));
    await tester.pump();
    panes.single.emit(const CanvasDetached(true));
    await tester.pump();
    s.logs = true;
    s.panel = PanelTab.devices;
    s.notifyListeners();
    await tester.pump();
    panes.single.emit(const CanvasDetached(false));
    await tester.pump();
    expect((s.canvasDetached, s.canvasShown, s.logs, s.panel), (false, true, false, null));
    expect(find.byType(CanvasPage), findsOneWidget);
    s.closeCanvas();
    await tester.pump(const Duration(seconds: 1));
  });

  /// [os]'s caps with the canvas in the main area, as Windows and Linux have once their shells are in (plan D).
  PlatformCaps embeddedOn(String os) {
    final c = PlatformCaps.forOs(os);
    return PlatformCaps(
      hubInProcess: c.hubInProcess,
      hasService: c.hasService,
      hasTray: c.hasTray,
      hasWindowManager: c.hasWindowManager,
      canDetach: c.canDetach,
      onlineUpdate: c.onlineUpdate,
      showsPorts: c.showsPorts,
      systemOpen: c.systemOpen,
      workerSessions: c.workerSessions,
      secretStore: c.secretStore,
      speechWorker: c.speechWorker,
      speechReady: c.speechReady,
      relocateData: c.relocateData,
      ctrlIsAppModifier: c.ctrlIsAppModifier,
      desktopChannel: c.desktopChannel,
      trayIcon: c.trayIcon,
      systemLinks: c.systemLinks,
      opensFolders: c.opensFolders,
      fileActions: c.fileActions,
      sharesDataRoot: c.sharesDataRoot,
      canvas: CanvasHost.embedded,
    );
  }

  for (final os in ['linux', 'windows']) {
    testWidgets('画布 on $os opens in the main area and can detach', (tester) async {
      final (_, project) = await bootCanvas(tester, os, with_: embeddedOn(os), canDetach: true);
      await tester.tap(find.byKey(const Key('count-canvas')));
      await tester.pump();
      await tester.pump();
      expect((s.canvas?.project, s.canvasShown), (project, true));
      expect((s.canvas!.drag, s.canvas!.touch), (true, false));
      expect(find.byType(CanvasPage), findsOneWidget);
      await tester.tap(find.byKey(const Key('canvas-more')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      expect(find.text('分离成独立窗口'), findsOneWidget);
      await tester.tapAt(const Offset(5, 500));
      await tester.pump(const Duration(milliseconds: 300));
      s.closeCanvas();
      await tester.pump(const Duration(seconds: 1));
    });
  }

  testWidgets('the side panel and the top bar popovers cover a canvas in the main area', (tester) async {
    // The side panel is not a route: a native web view over Flutter (Windows, Linux) must hide for it.
    await bootCanvas(tester, 'linux', with_: embeddedOn('linux'));
    await tester.tap(find.byKey(const Key('count-canvas')));
    await tester.pump();
    await tester.pump();
    bool covered() => NativeCover.of(tester.element(find.byType(CanvasPage)));
    expect(covered(), isFalse);
    s.showPanel(PanelTab.devices);
    await tester.pump();
    expect(covered(), isTrue);
    s.closePanel();
    await tester.pump();
    expect(covered(), isFalse);
    // The top bar's popovers (OverlayPortal) are not routes either.
    s.showCorner(Corner.hints);
    await tester.pump();
    expect(covered(), isTrue);
    s.closeCorner();
    await tester.pump();
    expect(covered(), isFalse);
    s.closeCanvas();
    await tester.pump(const Duration(seconds: 1));
  });

  // ---- who runs the project, large on the 项目 block (SF-261221-01) ----

  for (final (os, width) in [('macos', 1280.0), ('ios', 390.0)]) {
    testWidgets('the 项目 block, $width wide: the large word is the 项目经理, and a tap on it opens the picker', (tester) async {
      await bootCanvas(tester, os);
      final other = s.createProject('乙')!;
      s.switchProject(other.id);
      tester.view.physicalSize = Size(width, 844);
      await tester.pump(const Duration(milliseconds: 100));
      final project = rectOf(tester, 'count-project');
      expect(find.byKey(const Key('count-canvas')), findsOneWidget);
      final name = find.byKey(const Key('count-project-pm'));
      expect(name.hitTestable(), findsOneWidget);
      final at = tester.getRect(name);
      expect(project.contains(at.topLeft) && project.contains(at.bottomRight), isTrue, reason: '$at in $project');
      expect(find.descendant(of: name, matching: find.byKey(const Key('count-project-value'))), findsOneWidget);
      expect(at.width, greaterThanOrEqualTo(44), reason: 'wide enough for a finger, even at 「—」');
      expect(titleOf(tester, 'count-project'), endsWith('项目经理'));
      // No center service in these tests: nothing read, so no name, and the picker says why.
      expect(valueOf(tester, 'count-project').data, '—');
      await tester.tap(name);
      await tester.pumpAndSettle();
      expect(find.text('乙 的项目经理'), findsOneWidget);
      expect(find.byKey(const Key('pm-blocked')), findsOneWidget);
      expect(s.canvas, isNull);
      await tester.tap(find.byKey(const Key('pm-close')));
      await tester.pumpAndSettle();
      await tester.pump(const Duration(seconds: 1));
    });
  }

  testWidgets('项目经理 in a project, 畅想家 in 自由区, neither in 全部, wherever a canvas can be shown or not', (tester) async {
    await bootCanvas(tester, 'macos');
    expect(find.byKey(const Key('count-project-pm')), findsOneWidget);
    expect(find.byKey(const Key('count-gardener')), findsNothing);
    s.switchFreeZone();
    await tester.pump();
    expect(find.byKey(const Key('count-project')), findsOneWidget);
    expect(find.byKey(const Key('count-project-pm')), findsNothing);
    expect(titleOf(tester, 'count-project'), '自由区 · 畅想家');
    await tester.tap(find.byKey(const Key('count-gardener')));
    await tester.pumpAndSettle();
    expect(find.text('自由区的畅想家'), findsOneWidget);
    expect(find.byKey(const Key('pm-blocked')), findsOneWidget);
    await tester.tap(find.byKey(const Key('pm-close')));
    await tester.pumpAndSettle();
    s.leaveProject();
    await tester.pump();
    expect(find.byKey(const Key('count-project')), findsNothing, reason: '全部 has no such block');
    expect(find.byKey(const Key('count-project-pm')), findsNothing);
    expect(find.byKey(const Key('count-gardener')), findsNothing);
    caps = const PlatformCaps(hasService: true, canvas: CanvasHost.none);
    s.switchProject(s.projects.first.id);
    await tester.pump();
    expect(find.byKey(const Key('count-project-pm')), findsOneWidget);
    await tester.pump(const Duration(seconds: 1));
  });

  group('the 项目 block with a center service', () {
    late PmSync sync;
    late ({String a, String b}) p;

    /// 甲 (m1: a1, a2) and 乙 (m2: b1), read as [doc] says. 森·太一 is on duty on m1 (mini); m2 (gpu) has no Host.
    Future<void> bootPms(WidgetTester tester, Map<String, Object?> Function(String a) doc, {double width = 1900, Locale? locale}) async {
      hosts = [
        {'id': 'm1', 'name': 'mini'},
        {'id': 'm2', 'name': 'gpu'},
      ];
      sync = PmSync(tmp.path);
      addTearDown(sync.dispose);
      await boot(tester, apps: ['m1/a1', 'm1/a2', 'm2/b1', 'm2/free'], stateSync: sync);
      answerPms(t);
      for (var i = 1; i <= 4; i++) {
        frame(i);
      }
      final a = s.createProject('甲')!, b = s.createProject('乙')!;
      s.addMember(a.id, const AppRef('m1', 'a1', 'a1'));
      s.addMember(a.id, const AppRef('m1', 'a2', 'a2'));
      s.addMember(b.id, const AppRef('m2', 'b1', 'b1'));
      p = (a: a.id, b: b.id);
      hostOnDuty(s, 'm1', '森·太一');
      sync.pmLink.doc = doc(a.id);
      s.switchProject(a.id);
      if (!s.overview) s.toggleOverview();
      tester.view.physicalSize = Size(width, 900);
      final home = Scaffold(body: Overview(state: s));
      await tester.pumpWidget(locale == null
          ? wrap(home)
          : MaterialApp(
              localizationsDelegates: l10nDelegates,
              supportedLocales: supportedLocales,
              locale: locale,
              theme: themeDataFor(RappTheme.matrix),
              home: home,
            ));
      await tester.pump();
      await tester.runAsync(() => s.projectPms.refresh());
      await tester.pump();
    }

    Map<String, Object?> both(String a) => {
      'v': 1,
      'projects': {
        a: {'pm': 'm1'},
      },
      'free': {'gardener': 'm1'},
    };

    String sub(WidgetTester tester) =>
        tester.widget<Text>(find.descendant(of: find.byKey(const Key('count-project-sub')), matching: find.byType(Text))).data!;
    Color? subColour(WidgetTester tester) => tester
        .widget<Text>(find.descendant(of: find.byKey(const Key('count-project-sub')), matching: find.byType(Text)))
        .style
        ?.color;

    testWidgets('a project: its 项目经理 large, the project in the title, the device and the sessions below', (tester) async {
      await bootPms(tester, both);
      expect(titleOf(tester, 'count-project'), '甲 · 项目经理');
      expect(valueOf(tester, 'count-project').data, '森·太一');
      expect(valueOf(tester, 'count-project').style!.color, tokens(tester).text);
      expect(sub(tester), 'mini · 2 个会话');
      expect(subColour(tester), tokens(tester).muted);
    });

    testWidgets('自由区: its 畅想家 large', (tester) async {
      await bootPms(tester, both);
      s.switchFreeZone();
      await tester.pump();
      expect(titleOf(tester, 'count-project'), '自由区 · 畅想家');
      expect(valueOf(tester, 'count-project').data, '森·太一');
      expect(sub(tester), 'mini · 1 个会话');
    });

    testWidgets('nobody yet: 设项目经理 and 设畅想家, muted, with the sessions only', (tester) async {
      await bootPms(tester, (_) => {'v': 1, 'projects': <String, Object?>{}});
      expect(valueOf(tester, 'count-project').data, '设项目经理');
      expect(valueOf(tester, 'count-project').style!.color, tokens(tester).muted);
      expect(sub(tester), '2 个会话');
      s.switchFreeZone();
      await tester.pump();
      expect(valueOf(tester, 'count-project').data, '设畅想家');
      expect(sub(tester), '1 个会话');
    });

    testWidgets('no Host on duty: the device\'s name large, and a warning in its line', (tester) async {
      await bootPms(tester, (a) => {
        'v': 1,
        'projects': {
          a: {'pm': 'm2'},
        },
      }, width: 2600);
      expect(valueOf(tester, 'count-project').data, 'gpu');
      expect(sub(tester), '没有在岗的 Host · 2 个会话');
      expect(subColour(tester), tokens(tester).warn);
      // Where both do not fit, the warning stays.
      tester.view.physicalSize = const Size(1194, 900);
      await tester.pump();
      expect(sub(tester), '没有在岗的 Host');
    });

    testWidgets('an offline 项目经理 says so, in the warning colour', (tester) async {
      offline = {'m2'};
      await bootPms(tester, (a) => {
        'v': 1,
        'projects': {
          a: {'pm': 'm2'},
        },
      });
      expect(valueOf(tester, 'count-project').data, 'gpu');
      expect(sub(tester), '不在线 · 2 个会话');
      expect(subColour(tester), tokens(tester).warn);
    });

    testWidgets('a tap on the name opens the picker; anywhere else opens the 项目 page', (tester) async {
      await bootPms(tester, both);
      await tester.tap(find.byKey(const Key('count-project-value')));
      await tester.pump();
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.text('甲 的项目经理'), findsOneWidget);
      expect(s.panel, isNull);
      await tester.tap(find.byKey(const Key('pm-close')));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.byType(AlertDialog), findsNothing);
      // Its title, its line, and the room right of the name.
      final block = rectOf(tester, 'count-project');
      final value = tester.getRect(find.byKey(const Key('count-project-pm')));
      for (final at in [
        tester.getCenter(find.byKey(const Key('count-project-title'))),
        tester.getCenter(find.byKey(const Key('count-project-sub'))),
        Offset(block.right - 6, value.center.dy),
      ]) {
        s.closePanel();
        s.focusProject = null;
        await tester.tapAt(at);
        await tester.pump();
        expect((s.panel, s.focusProject), (PanelTab.projects, p.a), reason: '$at');
        expect(find.byType(AlertDialog), findsNothing);
      }
      s.closePanel();
      s.switchFreeZone();
      await tester.pump();
      await tester.tap(find.byKey(const Key('count-project-title')));
      await tester.pump();
      expect(s.panel, PanelTab.projects);
    });

    testWidgets('a project name with no room in the title goes first in the line below, without the device', (tester) async {
      await bootPms(tester, both, width: 1500);
      const long = '一个名字特别特别长的项目，长到放不下';
      s.renameProject(p.a, long);
      await tester.pump();
      expect(titleOf(tester, 'count-project'), '项目经理');
      expect(sub(tester), long, reason: 'cut with an ellipsis as it is drawn');
      s.renameProject(p.a, '名字不算很长');
      await tester.pump();
      expect(titleOf(tester, 'count-project'), '项目经理');
      expect(sub(tester), '名字不算很长');
    });

    testWidgets('in English at 1280 with the 画布 block: the line below starts with the project', (tester) async {
      final saved = caps;
      addTearDown(() => caps = saved);
      caps = PlatformCaps.forOs('macos');
      await bootPms(tester, both, width: 1280, locale: const Locale('en'));
      expect(find.byKey(const Key('count-canvas')), findsOneWidget);
      s.renameProject(p.a, 'rapp');
      await tester.pump();
      expect(titleOf(tester, 'count-project'), 'Project manager');
      expect(sub(tester), startsWith('rapp'));
      expect(sub(tester), isNot(contains('mini')));
      tester.view.physicalSize = const Size(2200, 900);
      await tester.pump();
      expect(titleOf(tester, 'count-project'), 'Project manager');
      expect(sub(tester), 'rapp · 2 sessions');
    });

    testWidgets('a warning comes before a project name that had no room in the title', (tester) async {
      await bootPms(tester, (a) => {
        'v': 1,
        'projects': {
          a: {'pm': 'm2'},
        },
      }, width: 2420, locale: const Locale('en'));
      s.renameProject(p.a, 'rapp');
      await tester.pump();
      expect(titleOf(tester, 'count-project'), 'Project manager');
      expect(sub(tester), 'no Host on duty·rapp');
      expect(subColour(tester), tokens(tester).warn);
      tester.view.physicalSize = const Size(1280, 900);
      await tester.pump();
      expect(sub(tester), 'no Host on duty');
    });

    testWidgets('a device name is cut only while at least 6 characters of it show', (tester) async {
      await bootPms(tester, both);
      sync.rename('m1', 'Bruce的Mac书房');
      await tester.pump();
      expect(sub(tester), matches(RegExp(r'^Bruce的.*… · 2 个会话$')));
      tester.view.physicalSize = const Size(1500, 900);
      await tester.pump();
      expect(sub(tester), '2 个会话');
    });

    testWidgets('a short project name stays whole where the spaces around the dot are all that is too much', (tester) async {
      await bootPms(tester, both, width: 1194);
      expect(titleOf(tester, 'count-project'), '甲·项目经理');
    });

    testWidgets('a screen reader hears who first, and finds the name as a button of its own', (tester) async {
      final handle = tester.ensureSemantics();
      await bootPms(tester, both);
      expect(find.bySemanticsLabel('项目经理 森·太一，甲，2 个会话'), findsOneWidget);
      final name = tester.getSemantics(find.bySemanticsLabel('项目经理：森·太一 · mini'));
      expect(name.getSemanticsData().hasAction(SemanticsAction.tap), isTrue);
      handle.dispose();
    });

    for (final (locale, title, free, set, line) in [
      (const Locale('en'), '甲 · Project manager', 'Free zone · Gardener', 'Set gardener', 'mini · 2 sessions'),
      (const Locale('ja'), '甲 · プロジェクトマネージャー', 'フリーゾーン · ガーデナー', 'ガーデナーを設定', 'mini · セッション 2 件'),
    ]) {
      testWidgets('in ${locale.languageCode}', (tester) async {
        await bootPms(
            tester,
            (a) => {
                  'v': 1,
                  'projects': {
                    a: {'pm': 'm1'},
                  },
                },
            width: 3000,
            locale: locale);
        expect(titleOf(tester, 'count-project'), title);
        expect(valueOf(tester, 'count-project').data, '森·太一');
        expect(sub(tester), line);
        s.switchFreeZone();
        await tester.pump();
        expect(titleOf(tester, 'count-project'), free);
        expect(valueOf(tester, 'count-project').data, set);
      });
    }
  });

  testWidgets('tapping 画布 on a tablet opens a page of the browser that can drag', (tester) async {
    final (panes, project) = await bootCanvas(tester, 'ios');
    await tester.tap(find.byKey(const Key('count-canvas')));
    for (var i = 0; i < 4; i++) {
      await tester.pump(const Duration(milliseconds: 200));
    }
    expect((s.canvas?.project, s.canvas?.drag, s.canvas?.touch), (project, true, true));
    expect(s.canvasShown, isFalse, reason: 'a page of the browser, not the main area');
    final page = tester.widget<CanvasPage>(find.byType(CanvasPage));
    expect(page.host, CanvasHost.browser);
    // A working card: the browser closes and the session opens.
    page.onEnter(tester.element(find.byType(CanvasPage)), 'm1', 'a', 'a');
    for (var i = 0; i < 4; i++) {
      await tester.pump(const Duration(milliseconds: 200));
    }
    await tester.runAsync(flush);
    await tester.pump();
    expect(find.byType(CanvasPage), findsNothing);
    expect(s.canvas, isNull, reason: 'the page went, and the canvas with it');
    expect(panes.single.calls, contains('close'));
    expect(s.currentKey, 'm1/a');
    await tester.pump(const Duration(seconds: 1));
  });
}


/// A monitor that never connects: the test sets who is connected in.
class _Mon extends ServiceMonitor {
  _Mon({this.localId, this.host}) : super(readToken: () async => null);
  final String? localId;
  final String? host;

  void set(List<ServiceSession> sessions) {
    status = ServiceStatus(id: localId, sessions: sessions);
    notifyListeners();
  }

  void setTerms(TermList? l) {
    localTerms = l;
    notifyListeners();
  }

  @override
  Future<String?> stateHost() async => host;

  /// The names `setName` was asked for; [refuse] makes it fail with that.
  final named = <String>[];
  Object? refuse;

  void setStatus(ServiceStatus s) {
    status = s;
    notifyListeners();
  }

  @override
  Future<bool?> setName(String name) async {
    named.add(name);
    if (refuse != null) throw refuse!;
    final s = status;
    status = ServiceStatus(id: s?.id, name: name.trim(), sessions: s?.sessions ?? const []);
    notifyListeners();
    return true;
  }

  var opens = 0;
  final gate = Completer<String>();
  final fronted = <String>[];

  @override
  Future<String> termOpen({String? shell, required String app, String? from, void Function(String app)? onInstead}) {
    opens++;
    return gate.future;
  }

  @override
  Future<void> termFront(String term) async {
    fronted.add(term);
  }
}

class _Fs implements FullscreenControl {
  @override
  Stream<bool> get changes => const Stream.empty();
  @override
  Future<bool> isFullScreen() async => false;
  @override
  Future<void> setFullScreen(bool v) async {}
}
