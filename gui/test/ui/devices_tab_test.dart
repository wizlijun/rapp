import 'dart:io';

import 'package:rapp/paths.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/pages/app_profile_page.dart';
import 'package:rapp/state/service_switch.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/device_apps.dart' show subGroupIndent;
import 'package:rapp/ui/devices_tab.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/term_status.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late MainState s;
  late Directory tmp;
  Map<String, dynamic>? appsPermissions;
  Map<String, dynamic>? capabilities;
  String? openError;
  bool offline = false;
  var offlineError = 'connect timed out';
  bool holdApps = false;
  var termsOff = false;
  String? openTermError;
  var holdOpenTerm = false;
  String? renameError;
  var termHosts = <Map<String, dynamic>>[{'host': null}];
  var termRows = <Map<String, dynamic>>[];
  List<Map<String, dynamic>>? remoteApps;
  String? appsOs;
  List<Map<String, Object>>? installed;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    appsPermissions = null;
    capabilities = null;
    openError = null;
    offline = false;
    offlineError = 'connect timed out';
    holdApps = false;
    termsOff = false;
    openTermError = null;
    holdOpenTerm = false;
    renameError = null;
    termHosts = [{'host': null}];
    termRows = [];
    remoteApps = null;
    appsOs = null;
    installed = null;
    tmp = Directory.systemTemp.createTempSync('devices_tab_test');
    t = FakeTransport();
    hub = HubClient(t);
    final hosts = <Map<String, dynamic>>[
      {'id': '111', 'name': 'mini', 'lan': ['127.0.0.1:22028', '192.168.2.7:22028']},
      {'id': '222', 'name': 'far'},
    ];
    t.onSend = (cmd) {
      final req = cmd['req'];
      switch (cmd['cmd']) {
        case 'hosts':
          t.emit({'event': 'hosts', 'req': req, 'hosts': hosts});
        case 'add_host':
          if (cmd['password'] == 'bad') {
            t.emit({'event': 'error', 'req': req, 'error': 'bad password'});
          } else {
            hosts.add({'id': cmd['id'], 'name': 'new-mac'});
            t.emit({'event': 'host_added', 'req': req, 'id': cmd['id'], 'name': 'new-mac'});
          }
        case 'login_host':
          if (cmd['password'] != 'right') return t.emit({'event': 'error', 'req': req, 'error': 'bad password'});
          offline = false;
          t.emit({'event': 'logged_in', 'req': req, 'id': cmd['id'], 'name': 'mini'});
        case 'remove_host':
          hosts.removeWhere((h) => h['id'] == cmd['id']);
          t.emit({'event': 'hosts', 'req': req, 'hosts': hosts});
        case 'apps':
          if (holdApps) return;
          if (offline && cmd['id'] == '111') {
            return t.emit({'event': 'error', 'req': req, 'error': offlineError});
          }
          t.emit({
            'event': 'apps',
            'req': req,
            'id': cmd['id'],
            'path': 'lan',
            'apps': remoteApps ?? [
              {
                'app': 'desktop:',
                'name': '桌面',
                'displays': [
                  {'id': '1', 'name': 'Built-in', 'main': true, 'width': 1512, 'height': 982},
                ],
              },
              {'app': 'com.apple.Safari', 'name': 'Safari'},
            ],
            'permissions': ?appsPermissions,
            'capabilities': ?capabilities,
            'os': ?appsOs,
          });
        case 'installed':
          t.emit({'event': 'installed', 'req': req, 'id': cmd['id'], 'apps': installed ?? []});
        case 'terms':
          if (termsOff) return t.emit({'event': 'terms', 'req': req, 'id': cmd['id'], 'off': true});
          t.emit({'event': 'terms', 'req': req, 'id': cmd['id'], 'path': 'lan', 'terms': termRows, 'hosts': termHosts});
        case 'open_term':
          if (holdOpenTerm) return;
          if (openTermError != null) return t.emit({'event': 'error', 'req': req, 'error': openTermError});
          termRows = [...termRows, {'id': 'term:pty:c', 'name': 'c', 'command': 'claude', 'activity': 0}];
          t.emit({'event': 'term_created', 'req': req, 'id': cmd['id'], 'term': 'term:pty:c'});
        case 'rename_term':
          if (renameError != null) return t.emit({'event': 'error', 'req': req, 'error': renameError});
          t.emit({'event': 'term_renamed', 'req': req, 'id': cmd['id'], 'term': cmd['term']});
        case 'set_route':
          for (final h in hosts) {
            if (h['id'] != cmd['id']) continue;
            if (cmd['route'] == 'relay') {
              h['route'] = 'relay';
            } else {
              h.remove('route');
            }
          }
          t.emit({'event': 'hosts', 'req': req, 'hosts': hosts});
        case 'open':
          if (openError != null) return t.emit({'event': 'error', 'req': req, 'error': openError});
          t.emit({'event': 'opened', 'req': req, 'sid': 1, 'id': cmd['id'], 'app': cmd['app'], 'path': 'lan'});
      }
    };
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
  });

  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> pumpTab(WidgetTester tester,
      {bool settle = true, bool localBadge = false, ServiceSwitchApi? serviceSwitch}) async {
    s.togglePanel(PanelTab.devices);
    // MainState's constructor already asked for the hosts, in setUp's real zone.
    await tester.runAsync(() async {
      for (var i = 0; i < 3; i++) {
        await flush();
      }
    });
    await tester.pumpWidget(wrap(SizedBox(
      width: 420,
      height: 900,
      child: DevicesTab(state: s, local: const Text('local-body'), localBadge: localBadge, serviceSwitch: serviceSwitch),
    )));
    if (settle) {
      await tester.pumpAndSettle();
    } else {
      for (var i = 0; i < 3; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
    }
  }

  /// Opens the device picker and picks [key] (`device-local`, `device-<id>`) from its menu.
  Future<void> pick(WidgetTester tester, String key) async {
    await tester.ensureVisible(find.byKey(const Key('device-picker')));
    await tester.tap(find.byKey(const Key('device-picker')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(Key(key)));
    await tester.pumpAndSettle();
  }

  Future<void> selectMini(WidgetTester tester) => pick(tester, 'device-111');

  /// The ＋ at the top opens the add form right under it.
  Future<void> openAdd(WidgetTester tester) async {
    await tester.ensureVisible(find.byKey(const Key('add-device-toggle')));
    await tester.tap(find.byKey(const Key('add-device-toggle')));
    await tester.pumpAndSettle();
  }

  testWidgets('each remote device page has a 中心服务 row only when a switch api is given', (tester) async {
    await pumpTab(tester, serviceSwitch: _NoSwitch());
    await selectMini(tester);
    expect(find.byKey(const ValueKey('state-service-111')), findsOneWidget);
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.byKey(const ValueKey('state-service-111')), findsNothing);
  });

  testWidgets('a device the relay revoked says 已吊销: as the hub says, or as this computer\'s service says', (tester) async {
    await pumpTab(tester);
    await tester.runAsync(() async {
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini', 'fp': 'aa11bb22cc33dd44', 'revoked': true},
          {'id': '222', 'name': 'far', 'fp': 'EE55FF6677889900'},
        ],
      });
      await flush();
    });
    await tester.pumpAndSettle();
    expect(s.hub!.hosts.map((h) => h.revoked), [true, false]);
    await tester.tap(find.byKey(const Key('device-picker')));
    await tester.pumpAndSettle();
    expect(find.descendant(of: find.byKey(const Key('device-111')), matching: find.textContaining('mini，已吊销')), findsWidgets);
    expect(find.descendant(of: find.byKey(const Key('device-222')), matching: find.textContaining('已吊销')), findsNothing);
    await tester.tap(find.byKey(const Key('device-111')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('device-revoked-111')), findsOneWidget);
    // Not on the hub's list, but on the relay's as this computer's service has it (sec_status's revoked).
    s.noteSecRevoked(['ee55ff6677889900']);
    await pick(tester, 'device-222');
    expect(find.byKey(const Key('device-revoked-222')), findsOneWidget);
    expect(s.deviceRevoked('222'), isTrue);
    s.noteSecRevoked(const []);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('device-revoked-222')), findsNothing);
  });

  testWidgets('lists saved devices from the hub on start', (tester) async {
    await pumpTab(tester);
    expect(t.sent.where((m) => m['cmd'] == 'hosts'), isNotEmpty);
    await tester.tap(find.byKey(const Key('device-picker')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('device-111')), findsOneWidget);
    expect(find.textContaining('mini'), findsWidgets);
  });

  testWidgets('the picker is announced as 其他设备, keeps its arrow, and N 台 stays normal weight', (tester) async {
    final handle = tester.ensureSemantics();
    await pumpTab(tester);
    expect(tester.getSemantics(find.byKey(const Key('device-picker'))).label, startsWith('其他设备：'));
    expect(find.descendant(of: find.byKey(const Key('device-picker')), matching: find.byIcon(Icons.arrow_drop_down)), findsOneWidget);
    await selectMini(tester);
    final count = find.descendant(of: find.byKey(const Key('device-picker')), matching: find.textContaining(' 台'));
    expect(tester.renderObject<RenderParagraph>(count).text.style!.fontWeight, FontWeight.normal);
    final name = find.byKey(const Key('device-picker-label'));
    expect(tester.renderObject<RenderParagraph>(name).text.style!.fontWeight, FontWeight.w600);
    handle.dispose();
  });

  testWidgets('no 屏幕共享 button; 桌面 is an app row with a favourite star', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.byKey(const Key('screen-share')), findsNothing);
    expect(find.text('用屏幕共享打开'), findsNothing);
    // 桌面's title and its row.
    expect(find.text('桌面'), findsNWidgets(2));
    expect(find.descendant(of: find.byKey(const Key('app-desktop:')), matching: find.text('桌面')), findsOneWidget);
    expect(find.byKey(const Key('fav-desktop:')), findsOneWidget);
  });

  testWidgets('Linux terminal device hides graphical controls and macOS permission hints', (tester) async {
    capabilities = {'graphical': false, 'terminal': true, 'ports': true};
    remoteApps = [];
    termHosts = [{'host': null, 'launchers': ['kitty']}];
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.byKey(const Key('bundle-id')), findsNothing);
    expect(find.byKey(const Key('open-bundle')), findsNothing);
    expect(find.textContaining('暂不提供应用画面'), findsOneWidget);
    expect(find.textContaining('屏幕录制'), findsNothing);
    expect(find.text('终端'), findsWidgets);
  });

  testWidgets('Linux desktop host exposes desktop without Mac application controls', (tester) async {
    capabilities = {'graphical': true, 'desktop': true, 'applications': false, 'terminal': true, 'ports': true};
    appsPermissions = {'platform': 'linux', 'screen_recording': true, 'accessibility': true};
    remoteApps = [{'app': 'desktop:', 'name': '桌面', 'displays': [
      {'id': '71', 'name': 'eDP-1', 'main': true, 'width': 1280, 'height': 800},
    ]}];
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.descendant(of: find.byKey(const Key('app-desktop:')), matching: find.text('桌面')), findsOneWidget);
    expect(find.byKey(const Key('bundle-id')), findsNothing);
    expect(find.textContaining('屏幕录制'), findsNothing);
  });

  testWidgets('Linux backend failure explains the desktop requirement', (tester) async {
    capabilities = {'graphical': true, 'desktop': true, 'applications': false};
    appsPermissions = {'platform': 'linux', 'screen_recording': false, 'accessibility': false, 'error': 'no graphical desktop session is available'};
    remoteApps = [];
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.text('no graphical desktop session is available'), findsOneWidget);
    expect(find.textContaining('屏幕录制'), findsNothing);
  });

  testWidgets('remote no-graphics capability: the 终端 row says 新建 and makes a new text terminal, one running or not',
      (tester) async {
    capabilities = {'graphical': false, 'terminal': true, 'ports': true};
    remoteApps = [];
    termRows = [{'id': 'term:pty:work', 'name': 'work', 'command': 'bash', 'activity': 1}];
    termHosts = [{'host': null, 'launchers': ['kitty']}];
    s.prefs.termOpen['111'] = 'pixels';
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.byKey(const Key('term-open-pixels')), findsNothing);
    expect(find.descendant(of: find.byKey(const Key('term-open-text')),
        matching: find.byIcon(Icons.radio_button_checked)), findsOneWidget);
    expect(s.prefs.termOpenFor('111'), 'pixels', reason: 'capabilities affect the effective choice, not saved preferences');
    // As the overview's 终端 card (session overhaul step 2): the running one opens from its own row below.
    expect(find.descendant(of: find.byKey(const Key('open-terms:')), matching: find.text('新建')), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('open-terms:')));
    await tester.tap(find.byKey(const Key('open-terms:')));
    await tester.pumpAndSettle();
    expect(t.sent.lastWhere((m) => m['cmd'] == 'open_term')['app'], 'kitty');
    expect(t.sent.lastWhere((m) => m['cmd'] == 'open')['app'], 'term:pty:c');
  });

  testWidgets('remote no-graphics capability opens a new text terminal with its advertised launcher', (tester) async {
    capabilities = {'graphical': false, 'terminal': true, 'ports': true};
    remoteApps = [];
    termHosts = [{'host': null, 'launchers': ['kitty']}];
    s.prefs.termOpen['111'] = 'pixels';
    await pumpTab(tester);
    await selectMini(tester);
    await tester.tap(find.byKey(const Key('open-terms:')));
    await tester.pumpAndSettle();
    expect(t.sent.lastWhere((m) => m['cmd'] == 'open_term')['app'], 'kitty');
    expect(t.sent.lastWhere((m) => m['cmd'] == 'open')['app'], 'term:pty:c');
  });

  testWidgets('typed add form text survives switching devices', (tester) async {
    await pumpTab(tester);
    await openAdd(tester);
    await tester.enterText(find.byKey(const Key('add-id')), '999');
    await pick(tester, 'device-111');
    expect(tester.widget<TextField>(find.byKey(const Key('add-id'))).controller!.text, '999');
    // Typing scrolled the form into view; with mini's 终端 group the picker is off the top by then.
    await tester.scrollUntilVisible(find.byKey(const Key('device-local')), -300.0,
        scrollable: find.byType(Scrollable).first);
    await tester.tap(find.byKey(const Key('device-local')));
    await tester.pumpAndSettle();
    expect(tester.widget<TextField>(find.byKey(const Key('add-id'))).controller!.text, '999');
  });

  testWidgets('picking an offline or the shown device re-probes', (tester) async {
    offline = true;
    await pumpTab(tester);
    int n() => t.sent.where((m) => m['cmd'] == 'apps').length;
    final before = n();
    await selectMini(tester); // offline: retry
    expect(n(), before + 1);
    offline = false;
    await selectMini(tester); // selected: retry
    expect(n(), before + 2);
    expect(s.probes['111']!.lamp, Lamp.active);
  });

  testWidgets('no second apps while one is pending', (tester) async {
    holdApps = true;
    s.dispose();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs()); // asks again, now held
    await pumpTab(tester, settle: false);
    int n() => t.sent.where((m) => m['cmd'] == 'apps').length;
    final first = n();
    expect(first, 4); // setUp's state + the new one, for each of the two devices
    await tester.tap(find.byKey(const Key('device-local')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('device-picker')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    await tester.tap(find.byKey(const Key('device-111')));
    await tester.pump(const Duration(milliseconds: 300));
    s.probeAll();
    expect(n(), first);
  });

  testWidgets('本机 is its own chip ahead of the picker, with a quiet dot for a new version', (tester) async {
    await pumpTab(tester, localBadge: true);
    final chip = find.byKey(const Key('device-local'));
    expect(tester.getTopLeft(chip).dx, lessThan(tester.getTopLeft(find.byKey(const Key('device-picker'))).dx));
    final dot = find.descendant(of: chip, matching: find.byKey(const Key('update-dot')));
    expect(dot, findsOneWidget);
    final t = RappTokens.of(tester.element(chip));
    final box = tester.widget<Container>(dot).decoration as BoxDecoration;
    expect(box.color, t.muted);
    expect(box.shape, BoxShape.circle);
    expect(tester.getSize(dot), const Size(8, 8));
    expect(find.descendant(of: chip, matching: find.byType(FadeTransition)), findsNothing);
    expect(find.descendant(of: chip, matching: find.byType(AnimatedBuilder)), findsNothing);
    expect(tester.hasRunningAnimations, isFalse);
    expect(tester.getSemantics(chip).label, contains('本机，有新版本'));

    await pumpTab(tester);
    expect(find.byKey(const Key('update-dot')), findsNothing);
    expect(tester.getSemantics(find.byKey(const Key('device-local'))).label, '本机');
  });

  testWidgets('many devices stay reachable: the picker menu lists them all and scrolls', (tester) async {
    await pumpTab(tester);
    t.emit({
      'event': 'hosts',
      'hosts': [for (var i = 0; i < 30; i++) {'id': '${500 + i}', 'name': 'box$i'}],
    });
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('device-picker')));
    await tester.pumpAndSettle();
    final last = find.byKey(const Key('device-529'));
    expect(last.hitTestable(), findsNothing, reason: 'thirty devices do not fit the menu at once');
    await tester.scrollUntilVisible(last, 200, scrollable: find.byType(Scrollable).last);
    await tester.tap(last);
    await tester.pumpAndSettle();
    expect(s.deviceTab, '529');
    expect(tester.widget<Text>(find.byKey(const Key('device-picker-label'))).data, startsWith('box29'));
  });

  testWidgets('shows 本机 first and probes every device on start', (tester) async {
    await pumpTab(tester);
    expect(find.text('local-body'), findsOneWidget);
    expect(find.byKey(const Key('device-local')), findsOneWidget);
    expect(t.sent.where((m) => m['cmd'] == 'apps'), isNotEmpty);
    expect(s.probes['111']!.lamp, Lamp.active);
  });

  testWidgets('the add form is folded behind the ＋ at the top, and opens right under it', (tester) async {
    await pumpTab(tester);
    expect(find.byKey(const Key('add-id')), findsNothing);
    final plus = tester.getRect(find.byKey(const Key('add-device-toggle')));
    expect(plus.top, lessThan(tester.getTopLeft(find.text('local-body')).dy));
    await openAdd(tester);
    final box = tester.getRect(find.byKey(const Key('add-device-box')));
    expect(box.top, greaterThanOrEqualTo(plus.bottom));
    expect(box.bottom, lessThan(tester.getTopLeft(find.text('local-body')).dy));
    await tester.tap(find.byKey(const Key('add-device-toggle')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('add-id')), findsNothing);
  });

  testWidgets('adds a device and switches to it', (tester) async {
    await pumpTab(tester);
    await openAdd(tester);
    final before = t.sent.where((m) => m['cmd'] == 'apps').length;
    await tester.enterText(find.byKey(const Key('add-id')), '222');
    await tester.enterText(find.byKey(const Key('add-password')), 'pw');
    await tester.ensureVisible(find.byKey(const Key('add-button')));
    await tester.tap(find.byKey(const Key('add-button')));
    await tester.pumpAndSettle();
    final add = t.sent.firstWhere((m) => m['cmd'] == 'add_host');
    expect(add['id'], '222');
    expect(add['password'], 'pw');
    expect(s.deviceTab, '222');
    expect(t.sent.where((m) => m['cmd'] == 'apps').length, before + 1);
    expect(t.sent.last, containsPair('id', '222'));
    // the form folds away; opened again it is empty
    expect(find.byKey(const Key('add-id')), findsNothing);
    await openAdd(tester);
    expect(tester.widget<TextField>(find.descendant(of: find.byKey(const Key('add-password')), matching: find.byType(TextField))).controller!.text, '');
    expect(tester.widget<TextField>(find.byKey(const Key('add-id'))).controller!.text, '');
  });

  testWidgets('password field is obscured', (tester) async {
    await pumpTab(tester);
    await openAdd(tester);
    expect(tester.widget<TextField>(find.descendant(of: find.byKey(const Key('add-password')), matching: find.byType(TextField))).obscureText, isTrue);
  });

  testWidgets('add error is shown inline, in the form\'s box, and nothing switches', (tester) async {
    await pumpTab(tester);
    await openAdd(tester);
    await tester.enterText(find.byKey(const Key('add-id')), '333');
    await tester.enterText(find.byKey(const Key('add-password')), 'bad');
    await tester.ensureVisible(find.byKey(const Key('add-button')));
    await tester.tap(find.byKey(const Key('add-button')));
    await tester.pumpAndSettle();
    expect(find.descendant(of: find.byKey(const Key('add-device-box')), matching: find.textContaining('密码不对')),
        findsOneWidget);
    expect(s.deviceTab, isNull);
  });

  testWidgets('app rows show 打开 / 切到 by session state', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.byKey(const Key('app-com.apple.Safari')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('open-com.apple.Safari')), matching: find.text('打开')),
        findsOneWidget);
    t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'com.apple.Safari', 'path': 'lan'});
    await tester.pumpAndSettle();
    expect(find.descendant(of: find.byKey(const Key('open-com.apple.Safari')), matching: find.text('切到')),
        findsOneWidget);
  });

  testWidgets('a connecting session disables 打开', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    t.onSend = null; // open never answers
    s.openOrSwitch('111', 'com.apple.Safari', 'Safari');
    s.togglePanel(PanelTab.devices);
    await tester.pump();
    final b = find.descendant(of: find.byKey(const Key('open-com.apple.Safari')), matching: find.byType(OutlinedButton));
    expect(tester.widget<OutlinedButton>(b).onPressed, isNull);
  });

  testWidgets('tapping 打开 opens and closes the panel', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await tester.tap(find.byKey(const Key('open-com.apple.Safari')));
    await tester.pumpAndSettle();
    final open = t.sent.lastWhere((m) => m['cmd'] == 'open');
    expect(open['id'], '111');
    expect(open['app'], 'com.apple.Safari');
    expect(s.panel, isNull);
  });

  testWidgets('no field asks for an app id; the apps are ranked; one opened before starts with a tap', (tester) async {
    appsOs = 'macos';
    remoteApps = [
      {'app': 'desktop:', 'name': '桌面'},
      {'app': 'com.apple.Safari', 'name': 'Safari'},
      {'app': 'com.apple.Notes', 'name': 'Notes'},
    ];
    s.appOpens.note('111', 'com.apple.TextEdit', '文本编辑', DateTime(2026, 12, 1));
    s.toggleFavorite('111', 'com.apple.Notes', 'Notes');
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.byKey(const Key('bundle-id')), findsNothing);
    expect(find.byKey(const Key('open-bundle')), findsNothing);
    expect(find.textContaining('包名'), findsNothing);
    // Rows go by name only: no ids on screen.
    expect(find.text('com.apple.Safari'), findsNothing);
    double y(String k) => tester.getTopLeft(find.byKey(Key(k))).dy;
    expect(y('app-desktop:'), lessThan(y('app-com.apple.Notes')));
    expect(y('app-com.apple.Notes'), lessThan(y('app-com.apple.TextEdit')));
    expect(y('app-com.apple.TextEdit'), lessThan(y('app-com.apple.Safari')));
    for (final w in ['常用', '经常打开', '正在运行']) {
      expect(find.text(w), findsOneWidget, reason: w);
    }
    // All of them are parts of 桌面 (SF-261212-13): its title first, they one level in under it, the desktop not.
    double x(Finder f) => tester.getTopLeft(f).dx;
    final deskTitle = find.byKey(const Key('apps-group-desk'));
    expect(y('apps-group-desk'), lessThan(y('app-desktop:')));
    expect(x(find.byKey(const Key('app-com.apple.Notes'))), x(find.byKey(const Key('app-desktop:'))) + subGroupIndent);
    final deskWord = find.descendant(of: deskTitle, matching: find.text('桌面'));
    for (final w in ['常用', '经常打开', '正在运行']) {
      expect(x(find.text(w)), x(deskWord) + subGroupIndent, reason: w);
    }
    expect(find.descendant(of: find.byKey(const Key('app-com.apple.TextEdit')), matching: find.text('没在运行')),
        findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('app-com.apple.Safari')), matching: find.text('没在运行')),
        findsNothing);
    await tester.ensureVisible(find.byKey(const Key('open-com.apple.TextEdit')));
    await tester.tap(find.byKey(const Key('open-com.apple.TextEdit')));
    await tester.pumpAndSettle();
    expect(t.sent.lastWhere((m) => m['cmd'] == 'open'), containsPair('app', 'com.apple.TextEdit'));
    expect(s.openedApps('111').single.count, 2);
  });

  testWidgets('a Mac that lists its installed apps shows them under 其他应用; a tap starts one', (tester) async {
    appsOs = 'macos';
    capabilities = {'graphical': true, 'installed': true};
    installed = [
      {'app': 'com.apple.Safari', 'name': 'Safari', 'uses': 9, 'last': 300},
      {'app': 'com.apple.Numbers', 'name': 'Numbers', 'uses': 2, 'last': 200},
    ];
    await pumpTab(tester);
    await selectMini(tester);
    await tester.pumpAndSettle();
    expect(t.sent.where((m) => m['cmd'] == 'installed'), isNotEmpty);
    expect(find.text('其他应用'), findsOneWidget);
    expect(find.byKey(const Key('app-com.apple.Safari')), findsOneWidget);
    double y(String k) => tester.getTopLeft(find.byKey(Key(k))).dy;
    expect(y('app-com.apple.Safari'), lessThan(y('app-com.apple.Numbers')));
    expect(find.descendant(of: find.byKey(const Key('app-com.apple.Numbers')), matching: find.text('没在运行')),
        findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('open-com.apple.Numbers')));
    await tester.tap(find.byKey(const Key('open-com.apple.Numbers')));
    await tester.pumpAndSettle();
    expect(t.sent.lastWhere((m) => m['cmd'] == 'open'), containsPair('app', 'com.apple.Numbers'));
  });

  testWidgets('Linux: apps opened before that are not running are not listed', (tester) async {
    appsOs = 'linux';
    s.appOpens.note('111', 'linux:3:4', 'Gedit', DateTime(2026, 12, 1));
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.byKey(const Key('app-linux:3:4')), findsNothing);
    expect(find.text('Gedit'), findsNothing);
    expect(find.byKey(const Key('app-com.apple.Safari')), findsOneWidget);
  });

  testWidgets('remove device needs two taps; selected device falls back to 本机 and its sessions stay',
      (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'com.apple.Safari', 'path': 'lan'});
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('remove-device')));
    await tester.pump();
    expect(t.sent.where((m) => m['cmd'] == 'remove_host'), isEmpty);
    await tester.tap(find.byKey(const Key('remove-device')));
    await tester.pumpAndSettle();
    expect(t.sent.where((m) => m['cmd'] == 'remove_host'), hasLength(1));
    expect(s.deviceTab, isNull);
    expect(find.text('local-body'), findsOneWidget);
    expect(s.sessionCount, 1);
  });

  testWidgets('armed remove button does not carry over to another device', (tester) async {
    await pumpTab(tester);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
        {'id': '222', 'name': 'studio'},
      ],
    });
    await tester.pumpAndSettle();
    await selectMini(tester);
    await tester.tap(find.byKey(const Key('remove-device')));
    await tester.pump();
    expect(find.text('再点一次确认'), findsOneWidget);
    await pick(tester, 'device-222');
    expect(find.text('再点一次确认'), findsNothing);
    await tester.tap(find.byKey(const Key('remove-device')));
    await tester.pumpAndSettle();
    expect(t.sent.where((m) => m['cmd'] == 'remove_host'), isEmpty);
  });

  testWidgets('offline device shows 离线 and the error in plain words', (tester) async {
    offline = true;
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.text('离线'), findsWidgets);
    expect(find.text('连接超时'), findsOneWidget);
    expect(find.textContaining('connect timed out'), findsNothing);
  });

  testWidgets('a device that wants its password offers 输入密码; logging in reads it again', (tester) async {
    offline = true;
    offlineError = 'password required';
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.text('需要密码'), findsOneWidget);
    await tester.tap(find.byKey(const Key('enter-password')));
    await tester.pumpAndSettle();
    expect(find.text('输入 mini 的密码'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('device-password')), 'nope');
    await tester.pump();
    await tester.tap(find.text('确定'));
    await tester.runAsync(flush);
    await tester.pumpAndSettle();
    expect(find.text('密码不对'), findsOneWidget);
    expect(find.byType(AlertDialog), findsOneWidget);

    int n() => t.sent.where((m) => m['cmd'] == 'apps').length;
    final before = n();
    await tester.enterText(find.byKey(const Key('device-password')), 'right');
    await tester.pump();
    await tester.tap(find.text('确定'));
    await tester.runAsync(() async {
      for (var i = 0; i < 3; i++) {
        await flush();
      }
    });
    await tester.pumpAndSettle();
    expect(find.byType(AlertDialog), findsNothing);
    expect(t.sent.where((m) => m['cmd'] == 'login_host').map((m) => m['password']), ['nope', 'right']);
    expect(n(), before + 1);
    expect(s.probes['111']!.lamp, Lamp.active);
    expect(find.byKey(const Key('enter-password')), findsNothing);
  });

  testWidgets('a device that is just offline has no 输入密码', (tester) async {
    offline = true;
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.byKey(const Key('enter-password')), findsNothing);
  });

  testWidgets('route toggle shows only with a relay', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.byKey(const Key('route-toggle')), findsNothing);
    s.setRelaySet(true);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('route-toggle')), findsOneWidget);
    expect(find.text('强制走中继'), findsOneWidget);
    await tester.tap(find.byKey(const Key('route-toggle')));
    await tester.pumpAndSettle();
    expect(t.sent.where((m) => m['cmd'] == 'set_route').last, {'cmd': 'set_route', 'id': '111', 'route': 'relay', 'req': anything});
    expect(find.text('恢复自动'), findsOneWidget);
    expect(find.text('强制走中继'), findsNothing);
    await tester.tap(find.byKey(const Key('route-toggle')));
    await tester.pumpAndSettle();
    expect(t.sent.where((m) => m['cmd'] == 'set_route').last['route'], 'auto');
    expect(find.text('强制走中继'), findsOneWidget);
  });

  testWidgets('route toggle is disabled once the hub is gone', (tester) async {
    s.setRelaySet(true);
    await pumpTab(tester);
    await selectMini(tester);
    await t.die();
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('route-toggle')));
    await tester.pumpAndSettle();
    expect(t.sent.where((m) => m['cmd'] == 'set_route'), isEmpty);
  });

  testWidgets('device row path follows path events', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.text('局域网'), findsOneWidget);
    t.emit({'event': 'path', 'id': '111', 'path': 'relay'});
    await tester.pumpAndSettle();
    expect(find.text('局域网'), findsNothing);
    expect(find.text('中继'), findsOneWidget);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini', 'route': 'relay'},
        {'id': '222', 'name': 'far'},
      ],
    });
    await tester.pumpAndSettle();
    expect(find.text('中继（强制）'), findsOneWidget);
  });

  testWidgets('offline from presence shows the relay error', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    t.emit({'event': 'presence', 'id': '111', 'online': false, 'error': 'relay unreachable: timed out'});
    await tester.pumpAndSettle();
    expect(find.text('离线'), findsWidgets);
    expect(find.text('中继连不上'), findsOneWidget);
    expect(find.textContaining('relay unreachable'), findsNothing);
  });

  testWidgets('missing permissions on a remote host show the remote hint', (tester) async {
    appsPermissions = {'screen_recording': false, 'accessibility': true};
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.text('「mini」缺少 屏幕录制 权限。请在那台电脑上打开 rApp，在 本机 › 权限 里点「打开系统设置」。'),
        findsOneWidget);
  });

  testWidgets('no hint when every permission is granted', (tester) async {
    appsPermissions = {'screen_recording': true, 'accessibility': true};
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.textContaining('缺少'), findsNothing);
  });

  testWidgets('an open that fails for permissions explains it in Chinese', (tester) async {
    openError = 'rapp-host exited: missing permission: Accessibility\nAllow rApp under System Settings.';
    await pumpTab(tester);
    await selectMini(tester);
    await tester.tap(find.byKey(const Key('open-com.apple.Safari')));
    await tester.pumpAndSettle();
    expect(s.hint, '「mini」缺少 辅助功能 权限。请在那台电脑上打开 rApp，在 本机 › 权限 里点「打开系统设置」。');
  });

  testWidgets('app row is 68 tall', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    expect(tester.getSize(find.byKey(const Key('app-com.apple.Safari'))).height, 68);
  });

  testWidgets('empty app list says so', (tester) async {
    t.onSend = (cmd) {
      if (cmd['cmd'] == 'apps') {
        t.emit({'event': 'apps', 'req': cmd['req'], 'id': cmd['id'], 'path': 'lan', 'apps': []});
      }
    };
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.text('对方没有可共享的窗口'), findsOneWidget);
  });

  testWidgets('app row label carries the state word', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.bySemanticsLabel(RegExp('Safari.*未打开')), findsWidgets);
  });

  testWidgets('hub gone: open and add are disabled, no crash', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await t.die();
    await tester.runAsync(flush);
    await tester.pumpAndSettle();
    expect(s.hubUsable, isFalse);
    final b = find.descendant(of: find.byKey(const Key('open-com.apple.Safari')), matching: find.byType(OutlinedButton));
    expect(tester.widget<OutlinedButton>(b).onPressed, isNull);
    await openAdd(tester);
    final add = tester.widget<FilledButton>(
        find.descendant(of: find.byKey(const Key('add-button')), matching: find.byType(FilledButton)));
    expect(add.onPressed, isNull);
    await tester.tap(find.byKey(const Key('add-button')), warnIfMissed: false);
    await tester.pump();
    expect(t.sent.where((m) => m['cmd'] == 'add_host'), isEmpty);
  });

  testWidgets('设为常用 toggles and the label follows', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    const app = 'com.apple.Safari';
    final fav = find.byKey(const Key('fav-$app'));
    expect(find.descendant(of: fav, matching: find.text('设为常用')), findsOneWidget);
    await tester.tap(fav);
    await tester.pumpAndSettle();
    expect(s.isFavorite('111', app), isTrue);
    expect(find.descendant(of: fav, matching: find.text('取消常用')), findsOneWidget);
    await tester.tap(fav);
    await tester.pumpAndSettle();
    expect(s.isFavorite('111', app), isFalse);
    expect(find.descendant(of: fav, matching: find.text('设为常用')), findsOneWidget);
  });

  testWidgets('设为常用 works without the hub', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await t.die();
    await tester.runAsync(flush);
    await tester.pumpAndSettle();
    expect(s.hubUsable, isFalse);
    await tester.tap(find.byKey(const Key('fav-com.apple.Safari')));
    await tester.pumpAndSettle();
    expect(s.isFavorite('111', 'com.apple.Safari'), isTrue);
  });

  testWidgets('fav button is at least 48 tall', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    expect(tester.getSize(find.byKey(const Key('fav-com.apple.Safari'))).height, greaterThanOrEqualTo(48));
  });

  testWidgets('⋯ on an app row opens its app 配置 page', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await tester.tap(find.byKey(const Key('profile-com.apple.Safari')));
    await tester.pumpAndSettle();
    expect(find.byType(AppProfilePage), findsOneWidget);
  });

  int now() => DateTime.now().millisecondsSinceEpoch ~/ 1000;

  Map<String, dynamic> termRow(String id, String name, String command,
          {String? host, int panes = 1, int attached = 1, int? activity, bool dead = false, bool unread = false, String? title,
          Map<String, String>? by}) =>
      {
        'title': ?title,
        'by': ?by,
        'id': id, 'host': host, 'name': name, 'command': command, 'panes': panes, 'attached': attached,
        'activity': activity ?? now() - 7200, 'dead': dead, 'unread': unread,
      };

  Future<void> emitTerms(WidgetTester tester, List<Map<String, dynamic>> terms, {List<Map<String, dynamic>>? hosts}) async {
    t.emit({'event': 'terms', 'id': '111', 'path': 'lan', 'terms': terms, 'hosts': hosts ?? termHosts});
    // An active lamp never settles.
    for (var i = 0; i < 3; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }
  }

  testWidgets('the terminal group lists sessions and opens one', (tester) async {
    final port = FakeSessionPort();
    final term = FakeTermSessionPort();
    s.dispose();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port, termPort: term);
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, [
      termRow('term:pty:work', 'work', 'claude', panes: 2, unread: true),
      termRow('term:pty:train', 'train', 'python', activity: now() - 2),
      termRow('term:pty:old', 'old', 'sh', dead: true),
      termRow('term:pty:idle', 'idle', 'zsh', activity: now() - 30),
    ]);
    expect(find.text('终端'), findsOneWidget);
    expect(find.text('train'), findsOneWidget);
    expect(find.textContaining('个面板'), findsNothing);
    expect(find.text('刚刚有输出'), findsOneWidget);
    expect(find.text('未读'), findsOneWidget);
    expect(find.text('已退出'), findsOneWidget);
    expect(find.text('不到 1 分钟没动静'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('open-term:pty:work')));
    await tester.tap(find.byKey(const Key('open-term:pty:work')));
    for (var i = 0; i < 3; i++) {
      await tester.pump(const Duration(milliseconds: 50));
    }
    final open = t.sent.lastWhere((m) => m['cmd'] == 'open');
    expect((open['id'], open['app']), ('111', 'term:pty:work'));
    term.dispose();
  });

  group('terminals opened by a command', () {
    Map<String, String> by(String key, {String dev = '111'}) => {'dev': dev, 'term': 'term:pty:$key', 'name': key};
    Map<String, dynamic> row(String key, {Map<String, String>? by, bool dead = false}) =>
        termRow('term:pty:$key', key, 'zsh', by: by, dead: dead);
    Finder card(String key) => find.byKey(Key('term-term:pty:$key'));
    Finder says(String key, String word) => find.descendant(of: card(key), matching: find.textContaining(word));

    Future<Map<String, Rect>> rects(WidgetTester tester, List<Map<String, dynamic>> rows) async {
      await emitTerms(tester, rows);
      return {for (final r in rows) '${r['name']}': tester.getRect(card('${r['name']}'))};
    }

    testWidgets('one is right under the terminal that opened it, 16 further in; without by the list as it came',
        (tester) async {
      await pumpTab(tester);
      await selectMini(tester);
      final plain = await rects(tester, [row('kid'), row('x'), row('boss')]);
      expect(plain['x']!.top, moreOrLessEquals(plain['kid']!.bottom + 6));
      expect(plain['boss']!.top, moreOrLessEquals(plain['x']!.bottom + 6));
      expect({for (final r in plain.values) r.left}, hasLength(1));
      final r = await rects(tester, [row('kid', by: by('boss')), row('x'), row('boss')]);
      expect(r['x']!.top, moreOrLessEquals(plain['kid']!.top));
      expect(r['boss']!.top, moreOrLessEquals(r['x']!.bottom + 6));
      expect(r['kid']!.top, moreOrLessEquals(r['boss']!.bottom + 6));
      expect((r['x']!.left, r['boss']!.left), (plain['x']!.left, plain['x']!.left));
      expect((r['kid']!.left, r['kid']!.right), (r['boss']!.left + 16, r['boss']!.right));
      expect(find.textContaining(RegExp('由 .+ 开的')), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a parent on another device, gone, or ended: in line, with the words, spoken too', (tester) async {
      await pumpTab(tester);
      await selectMini(tester);
      final r = await rects(tester, [
        row('a', by: by('boss', dev: '222')),
        row('b', by: by('gone')),
        row('c', by: by('ended')),
        row('boss'),
        row('ended', dead: true),
      ]);
      expect(says('a', '由 far 的 boss 开的'), findsOneWidget);
      expect(says('b', '原来由 gone 开的'), findsOneWidget);
      expect(says('c', '原来由 ended 开的'), findsOneWidget);
      for (final w in ['原来由 gone 开的', '原来由 ended 开的']) {
        expect(tester.renderObject<RenderParagraph>(find.text(w)).didExceedMaxLines, isFalse, reason: w);
      }
      expect({for (final x in r.values) x.left}, hasLength(1));
      expect([for (final x in r.values) x.top], orderedEquals([for (final x in r.values) x.top]..sort()));
      expect(find.bySemanticsLabel(RegExp('由 far 的 boss 开的')), findsWidgets);
    });
  });

  test('the status words of a terminal row', () {
    TermRow row(int ago, {bool dead = false, bool unread = false}) =>
        TermRow('term:pty:w', 'w', 'sh', null, 1, 1, 1000 - ago, dead, unread);
    expect(termStatus(row(5), 1000), '刚刚有输出');
    expect(termStatus(row(10), 1000), '不到 1 分钟没动静');
    expect(termStatus(row(59), 1000), '不到 1 分钟没动静');
    expect(termStatus(row(60), 1000), '1 分钟没动静');
    expect(termStatus(row(3599), 1000), '59 分钟没动静');
    expect(termStatus(row(3600), 1000), '1 小时没动静');
    expect(termStatus(row(5, unread: true), 1000), '未读');
    expect(termStatus(row(5, unread: true, dead: true), 1000), '已退出');
    expect(termLamp(row(5), 1000), Lamp.active);
    expect(termLamp(row(50), 1000), Lamp.idle);
    expect(termLamp(row(5, unread: true), 1000), Lamp.waiting);
    expect(termLamp(row(5, dead: true), 1000), Lamp.disconnected);
  });

  testWidgets('no group when terminal sessions are off', (tester) async {
    termsOff = true;
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.text('终端'), findsNothing);
    expect(hub.termLists['111']!.off, isTrue);
    expect(find.byKey(const Key('add-ssh-host')), findsNothing);
  });

  testWidgets('an error list says so, and an empty one says there are no sessions', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    t.emit({'event': 'terms', 'id': '111', 'error': 'timed out'});
    await tester.pumpAndSettle();
    expect(find.text('终端：timed out'), findsOneWidget);
    await emitTerms(tester, []);
    expect(find.text('这台设备上现在没有终端会话。'), findsOneWidget);
  });

  testWidgets('no tmux or SSH controls', (tester) async {
    termRows = [
      {'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'activity': 0},
      {'id': 'term:tmux:old', 'name': 'old', 'command': 'zsh', 'activity': 0},
    ];
    termHosts = [
      {'host': null, 'launchers': ['Terminal']},
      {'host': 'gpu1', 'target': 'me@gpu1', 'tmux': '/x/tmux'},
    ];
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, termRows, hosts: termHosts);
    expect(find.byKey(const Key('term-term:pty:a')), findsOneWidget);
    expect(find.byKey(const Key('term-term:tmux:old')), findsNothing);
    for (final k in ['new-term', 'add-ssh-host', 'remove-host-gpu1']) {
      expect(find.byKey(Key(k)), findsNothing, reason: k);
    }
    expect(find.textContaining('tmux'), findsNothing);
    expect(find.textContaining('SSH'), findsNothing);
    expect(find.textContaining('gpu1'), findsNothing);
  });

  List<Map<String, dynamic>> appsWithTerminal() => [
        {'app': 'com.apple.Safari', 'name': 'Safari'},
        {'app': 'com.apple.Terminal', 'name': 'Terminal'},
        {'app': 'desktop:', 'name': '桌面'},
      ];

  testWidgets('终端, then desktop, then the other apps; Terminal only inside 终端', (tester) async {
    remoteApps = appsWithTerminal();
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, [termRow('term:pty:claude', 'claude', 'claude')],
        hosts: [{'host': null, 'launchers': ['Terminal']}]);
    double y(Finder f) => tester.getTopLeft(f).dy;
    final desk = find.byKey(const Key('app-desktop:'));
    expect(y(find.text('终端')), lessThan(y(find.byKey(const Key('apps-group-desk')))));
    expect(y(find.byKey(const Key('apps-group-desk'))), lessThan(y(desk)));
    expect(y(desk), lessThan(y(find.text('Safari'))));
    expect(find.text('Terminal（GUI）'), findsOneWidget);
    expect(find.byKey(const Key('app-com.apple.Terminal')), findsNothing);
    final row = find.byKey(const Key('term-app-com.apple.Terminal'));
    expect(find.descendant(of: row, matching: find.text('Terminal（GUI）')), findsOneWidget);
    expect(find.descendant(of: row, matching: find.text('只能用画面看')), findsOneWidget);
    expect(find.descendant(of: row, matching: find.text('画面')), findsOneWidget);
    t.sent.clear();
    await tester.ensureVisible(find.byKey(const Key('pixels-com.apple.Terminal')));
    await tester.tap(find.byKey(const Key('pixels-com.apple.Terminal')));
    await tester.pump();
    final open = t.sent.lastWhere((m) => m['cmd'] == 'open');
    expect((open['id'], open['app']), ('111', 'com.apple.Terminal'));
  });

  testWidgets('without the entry, terminal apps stay in the app list', (tester) async {
    remoteApps = appsWithTerminal();
    termsOff = true;
    await pumpTab(tester);
    await selectMini(tester);
    expect(find.text('终端'), findsNothing);
    expect(find.byKey(const Key('app-com.apple.Terminal')), findsOneWidget);
    expect(find.text('只能用画面看'), findsNothing);
  });

  testWidgets('the 终端 row opens the entry and can be a favourite', (tester) async {
    s.prefs.termOpen['111'] = 'pixels';
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, []);
    await tester.tap(find.byKey(const Key('fav-terms:')));
    await tester.pump();
    expect(s.isFavorite('111', 'terms:'), isTrue);
    expect(s.favorites.last.name, '终端');
    t.sent.clear();
    await tester.tap(find.byKey(const Key('open-terms:')));
    await tester.pump();
    expect(t.sent.lastWhere((m) => m['cmd'] == 'open')['app'], 'com.apple.Terminal');
  });

  testWidgets('a row shows no kind word, only the command', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, [termRow('term:pty:claude', 'claude', 'claude'), termRow('term:pty:work', 'work', 'zsh')]);
    final row = find.byKey(const Key('term-term:pty:work'));
    expect(find.descendant(of: row, matching: find.text('zsh')), findsOneWidget);
    expect(find.descendant(of: row, matching: find.text('文本')), findsNothing);
    expect(find.descendant(of: row, matching: find.text('tmux')), findsNothing);
  });

  const shellsZshBash = [
    {'name': 'zsh', 'path': '/bin/zsh', 'default': true},
    {'name': 'bash', 'path': '/bin/bash'},
  ];

  // On a tab already showing mini.
  Future<void> showHost(WidgetTester tester, List<String> launchers, {List<Map<String, dynamic>>? shells}) async {
    await emitTerms(tester, [], hosts: [
      {'host': null, 'launchers': launchers, 'shells': ?shells}
    ]);
    t.sent.clear();
  }

  RappButton shellButton(WidgetTester tester, String key) => tester.widget<RappButton>(find.byKey(Key(key)));

  testWidgets('one button per listed shell, default first', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await showHost(tester, ['Terminal'], shells: shellsZshBash);
    expect(find.text('新开'), findsOneWidget);
    expect(find.byKey(const Key('new-shell-zsh')), findsOneWidget);
    expect(find.byKey(const Key('new-shell-bash')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('new-shell-zsh')), matching: find.text('zsh')), findsOneWidget);
    expect(tester.getTopLeft(find.byKey(const Key('new-shell-zsh'))).dx,
        lessThan(tester.getTopLeft(find.byKey(const Key('new-shell-bash'))).dx));
    expect(find.byKey(const Key('new-text-term')), findsNothing);
  });

  testWidgets('tapping a shell opens it with the chosen app', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await showHost(tester, ['Terminal', 'iTerm'], shells: shellsZshBash);
    await tester.ensureVisible(find.byKey(const Key('term-app-iTerm')));
    await tester.tap(find.byKey(const Key('term-app-iTerm')));
    await tester.pump();
    expect(s.prefs.termApp, {'111': 'iTerm'});
    await tester.ensureVisible(find.byKey(const Key('new-shell-bash')));
    await tester.tap(find.byKey(const Key('new-shell-bash')));
    await tester.pumpAndSettle();
    final m = t.sent.firstWhere((m) => m['cmd'] == 'open_term');
    expect(m, {'cmd': 'open_term', 'id': '111', 'shell': '/bin/bash', 'app': 'iTerm', 'from': 'last', 'req': anything});
    expect(t.sent.map((m) => m['cmd']), containsAllInOrder(['open_term', 'terms', 'open']));
    expect(t.sent.lastWhere((m) => m['cmd'] == 'open')['app'], 'term:pty:c');
  });

  testWidgets('devices_row_shows_count_and_opens_dialog', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, [], hosts: [
      {
        'host': null,
        'launchers': ['Terminal'],
        'saved': [
          {'key': 'a', 'name': 'rapp', 'prog': 'claude', 'saved': now() - 7200, 'boot': true},
          {'key': 'b', 'name': 'train', 'saved': now() - 60, 'boot': false},
        ],
      }
    ]);
    expect(find.text('上次没关的 2 个终端'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('saved-terms-restore')));
    await tester.tap(find.byKey(const Key('saved-terms-restore')));
    await tester.pumpAndSettle();
    expect(find.text('恢复上次的终端 · mini'), findsOneWidget);
    expect(find.text('rapp  claude  2 小时前'), findsOneWidget);
    expect(find.text('train  —  1 分钟前'), findsOneWidget);
  });

  testWidgets('the 终端 row says 恢复 when only terminals saved before boot are left, and opens the list', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, [], hosts: [
      {
        'host': null,
        'launchers': ['Terminal'],
        'saved': [
          {'key': 'a', 'name': 'rapp', 'prog': 'claude', 'saved': now() - 7200, 'boot': true},
        ],
      }
    ]);
    s.prefs.termOpen['111'] = 'text';
    await tester.pump();
    final open = find.byKey(const Key('open-terms:'));
    expect(find.descendant(of: open, matching: find.text('恢复')), findsOneWidget);
    await tester.ensureVisible(open);
    await tester.tap(open);
    await tester.pumpAndSettle();
    expect(find.text('恢复上次的终端 · mini'), findsOneWidget);
    expect(t.sent.where((m) => m['cmd'] == 'open_term'), isEmpty);
  });

  testWidgets('no_saved_no_row', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await showHost(tester, ['Terminal']);
    expect(find.byKey(const Key('saved-terms-label')), findsNothing);
    expect(find.byKey(const Key('saved-terms-restore')), findsNothing);
    expect(find.textContaining('上次没关的'), findsNothing);
  });

  testWidgets('the 终端 app row shows only with two launchers', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await showHost(tester, ['Terminal'], shells: shellsZshBash);
    expect(find.text('终端 app'), findsNothing);
    expect(find.byKey(const Key('term-app-Terminal')), findsNothing);
    await showHost(tester, ['Terminal', 'iTerm'], shells: shellsZshBash);
    expect(find.text('终端 app'), findsOneWidget);
    expect(find.byKey(const Key('term-app-Terminal')), findsOneWidget);
    expect(find.byKey(const Key('term-app-iTerm')), findsOneWidget);
  });

  testWidgets('a device that keeps an order shows the list, and a new terminal opens in its first', (tester) async {
    appsOs = 'macos';
    s.prefs.termApp['111'] = 'iTerm';
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, [], hosts: [
      {'host': null, 'launchers': ['Ghostty', 'Terminal'], 'ordered': true, 'shells': shellsZshBash}
    ]);
    expect(find.byKey(const Key('term-app-Terminal')), findsNothing);
    expect(find.byKey(const Key('term-order-Ghostty')), findsOneWidget);
    expect(find.text('还可以装（装在「mini」上）'), findsOneWidget);
    expect(find.byKey(const Key('term-install-iTerm')), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('new-shell-bash')));
    await tester.tap(find.byKey(const Key('new-shell-bash')));
    await tester.pumpAndSettle();
    expect(t.sent.firstWhere((m) => m['cmd'] == 'open_term')['app'], 'Ghostty');
  });

  testWidgets('new_term_from_devices_tab_keeps_button_shell', (tester) async {
    termRows = [{'id': 'term:pty:k', 'name': 'k', 'command': 'zsh', 'activity': 0}];
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, termRows, hosts: [
      {'host': null, 'launchers': ['Terminal'], 'shells': shellsZshBash}
    ]);
    await s.openOrSwitch('111', 'term:pty:k', 'k');
    await tester.pump();
    t.sent.clear();
    await tester.ensureVisible(find.byKey(const Key('new-shell-bash')));
    await tester.tap(find.byKey(const Key('new-shell-bash')));
    await tester.pumpAndSettle();
    final m = t.sent.firstWhere((m) => m['cmd'] == 'open_term');
    expect(m, {'cmd': 'open_term', 'id': '111', 'shell': '/bin/bash', 'app': 'Terminal', 'from': 'term:pty:k', 'req': anything});
  });

  testWidgets('an old device gets one 默认 shell button', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await showHost(tester, ['Terminal']);
    expect(find.text('默认 shell'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('new-shell-default')));
    await tester.tap(find.byKey(const Key('new-shell-default')));
    await tester.pumpAndSettle();
    final m = t.sent.firstWhere((m) => m['cmd'] == 'open_term');
    expect(m, {'cmd': 'open_term', 'id': '111', 'app': 'Terminal', 'from': 'last', 'req': anything});
  });

  testWidgets('no new row without launchers', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await showHost(tester, [], shells: shellsZshBash);
    expect(find.text('新开'), findsNothing);
    expect(find.text('终端 app'), findsNothing);
    expect(find.byKey(const Key('new-shell-zsh')), findsNothing);
  });

  testWidgets('a refused open shows its words under the row; the button is busy meanwhile', (tester) async {
    holdOpenTerm = true;
    await pumpTab(tester);
    await selectMini(tester);
    await showHost(tester, ['Terminal'], shells: shellsZshBash);
    await tester.ensureVisible(find.byKey(const Key('new-shell-bash')));
    await tester.tap(find.byKey(const Key('new-shell-bash')));
    await tester.pump();
    expect(shellButton(tester, 'new-shell-bash').onPressed, isNull);
    t.emit({'event': 'error', 'req': t.sent.lastWhere((m) => m['cmd'] == 'open_term')['req'], 'error': 'this shell is not found any more'});
    await tester.pumpAndSettle();
    expect(tester.widget<Text>(find.byKey(const Key('new-shell-error'))).data, 'this shell is not found any more');
    expect(shellButton(tester, 'new-shell-bash').onPressed, isNotNull);
    expect(find.byKey(const Key('new-text-term')), findsNothing);
    // Past the wait card's timers.
    await tester.pump(const Duration(seconds: 9));
  });

  Future<void> showWork(WidgetTester tester, {List<Map<String, dynamic>>? shells = shellsZshBash}) async {
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, [termRow('term:pty:work', 'work', 'claude')],
        hosts: [{'host': null, 'launchers': ['Terminal'], 'shells': ?shells}]);
    t.sent.clear();
  }

  Future<void> renameTo(WidgetTester tester, String text) async {
    await tester.ensureVisible(find.byKey(const Key('term-name-term:pty:work')));
    await tester.tap(find.byKey(const Key('term-name-term:pty:work')));
    await tester.pump();
    await tester.enterText(find.descendant(of: find.byKey(const Key('term-name-term:pty:work')), matching: find.byType(TextField)), text);
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pump();
    await tester.pump();
  }

  testWidgets('renaming a row sends rename_term with the trimmed name', (tester) async {
    await showWork(tester);
    await renameTo(tester, '  build  ');
    final m = t.sent.firstWhere((m) => m['cmd'] == 'rename_term');
    expect(m, {'cmd': 'rename_term', 'id': '111', 'term': 'term:pty:work', 'name': 'build', 'req': anything});
    expect(t.sent.map((m) => m['cmd']), containsAllInOrder(['rename_term', 'terms']));
    expect(find.byKey(const Key('rename-error')), findsNothing);
  });

  testWidgets('a titled row shows the title; committing it unchanged sends nothing, a new name is sent', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, [termRow('term:pty:work', 'work', 'claude', title: '~/git/rapp')],
        hosts: [{'host': null, 'launchers': ['Terminal'], 'shells': shellsZshBash}]);
    t.sent.clear();
    expect(find.text('~/git/rapp'), findsOneWidget);
    await renameTo(tester, '~/git/rapp');
    expect(t.sent.where((m) => m['cmd'] == 'rename_term'), isEmpty);
    await renameTo(tester, 'build');
    final sent = t.sent.where((m) => m['cmd'] == 'rename_term').toList();
    expect(sent, hasLength(1));
    expect(sent.single['name'], 'build');
  });

  testWidgets('committing untouched text after the title changed mid-edit sends nothing', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    const hosts = [{'host': null, 'launchers': ['Terminal'], 'shells': shellsZshBash}];
    await emitTerms(tester, [termRow('term:pty:work', 'work', 'claude', title: 'old title')], hosts: hosts);
    t.sent.clear();
    final name = find.byKey(const Key('term-name-term:pty:work'));
    await tester.ensureVisible(name);
    await tester.tap(name);
    await tester.pump();
    await emitTerms(tester, [termRow('term:pty:work', 'work', 'claude', title: 'new title')], hosts: hosts);
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pump();
    await tester.pump();
    expect(t.sent.where((m) => m['cmd'] == 'rename_term'), isEmpty);
  });

  testWidgets('a rename in progress goes with its row when that moves under its parent', (tester) async {
    await pumpTab(tester);
    await selectMini(tester);
    const hosts = [{'host': null, 'launchers': ['Terminal'], 'shells': shellsZshBash}];
    final work = termRow('term:pty:work', 'work', 'claude', by: {'dev': '111', 'term': 'term:pty:boss', 'name': 'boss'});
    final x = termRow('term:pty:x', 'x', 'zsh');
    await emitTerms(tester, [work, x], hosts: hosts);
    t.sent.clear();
    final name = find.byKey(const Key('term-name-term:pty:work'));
    await tester.ensureVisible(name);
    await tester.tap(name);
    await tester.pump();
    await tester.enterText(find.descendant(of: name, matching: find.byType(TextField)), 'half a na');
    await emitTerms(tester, [work, x, termRow('term:pty:boss', 'boss', 'zsh')], hosts: hosts);
    expect(tester.getTopLeft(name).dy, greaterThan(tester.getTopLeft(find.byKey(const Key('term-term:pty:boss'))).dy));
    expect(find.descendant(of: name, matching: find.widgetWithText(TextField, 'half a na')), findsOneWidget);
    expect(t.sent.where((m) => m['cmd'] == 'rename_term'), isEmpty);
  });

  testWidgets('an invalid name is not sent and the old name stays', (tester) async {
    await showWork(tester);
    await renameTo(tester, '   ');
    expect(t.sent.where((m) => m['cmd'] == 'rename_term'), isEmpty);
    expect(find.text('work'), findsOneWidget);
  });

  testWidgets('a refusal shows under the list', (tester) async {
    renameError = 'this text terminal is too old to rename';
    await showWork(tester);
    await renameTo(tester, 'build');
    expect(tester.widget<Text>(find.byKey(const Key('rename-error'))).data, 'this text terminal is too old to rename');
    expect(find.text('work'), findsOneWidget);
  });

  testWidgets('an old device has no inline edit', (tester) async {
    await showWork(tester, shells: null);
    expect(find.byKey(const Key('term-name-term:pty:work')), findsNothing);
    expect(find.text('work'), findsOneWidget);
  });

  testWidgets('打开方式 is saved per device', (tester) async {
    Directory('${tmp.path}/local').createSync(recursive: true);
    File('${tmp.path}/local/service.json').writeAsStringSync('{"id":"dev1"}');
    await pumpTab(tester);
    await selectMini(tester);
    await emitTerms(tester, []);
    expect(s.prefs.termOpenFor('111'), 'text');
    expect(tester.getSize(find.byKey(const Key('term-open-text'))).height, greaterThanOrEqualTo(48));
    await tester.ensureVisible(find.byKey(const Key('term-open-pixels')));
    await tester.tap(find.byKey(const Key('term-open-pixels')));
    await tester.pump();
    expect((s.prefs.termOpenFor('111'), s.prefs.termOpenFor('222')), ('pixels', 'text'));
    expect(UiPrefs.load(s.data.prefsDir()!).termOpenFor('111'), 'pixels');
    await tester.tap(find.byKey(const Key('term-open-text')));
    await tester.pump();
    expect(s.prefs.termOpenFor('111'), 'text');
  });
}

class _NoSwitch implements ServiceSwitchApi {
  @override
  Future<Map<String, Object?>> stateService({String? to, bool? on}) async => {'ok': true, 'on': false};

  @override
  Future<String?> stateHost() async => null;
}
