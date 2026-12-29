import 'dart:async';
import 'dart:io';

import 'package:rapp/pages/owner_face_section.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/android_update.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/pages/android_update_section.dart';
import 'package:rapp/pages/app_lock_section.dart';
import 'package:rapp/pages/ios_local_section.dart';
import 'package:rapp/pages/state_section.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/pages/rime_settings_section.dart';
import 'package:rapp/embed/rime_glue.dart';
import 'package:rapp_rime/rapp_rime.dart';
import 'package:rapp/pages/local_section.dart';
import 'package:rapp/pages/permissions_panel.dart' show PermissionGuideDialog;
import 'package:rapp/ui/device_os.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/access_setup.dart';
import 'package:rapp/ui/devices_tab.dart';
import 'package:rapp/ui/shares_section.dart';
import 'package:flutter/foundation.dart' show debugDefaultTargetPlatformOverride;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/composer_hotkey.dart';
import 'package:rapp/embed/composer_panel.dart';
import 'package:rapp/embed/picture.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/layout_stage.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/fullscreen.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/log_screen.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/wait_card.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/stage.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/side_panel.dart';
import 'package:rapp/ui/top_bar.dart';

import 'package:rapp/ui/unlock.dart';
import 'package:rapp/ui/workspace_store.dart';
import '../app_lock/lock_rig.dart';
import '../fakes.dart';
import 'desktop_test.dart' show DesktopEnv;
import 'first_run_fakes.dart';
import 'helpers.dart';

class FakeFullscreen implements FullscreenControl {
  bool on = false;
  final calls = <bool>[];
  final _changes = StreamController<bool>.broadcast();
  @override
  Stream<bool> get changes => _changes.stream;
  @override
  Future<bool> isFullScreen() async => on;
  @override
  Future<void> setFullScreen(bool v) async {
    calls.add(v);
    on = v;
  }

  /// The OS changed fullscreen on its own (green button etc.).
  void osSet(bool v) {
    on = v;
    _changes.add(v);
  }
}

/// The blocks of the side panel's 全局设置 on a device without a service (a Pad, Android): one alone, or a column's.
List<Widget> settingsBlocks(WidgetTester tester) => switch (tester.widget<SidePanel>(find.byType(SidePanel)).settings) {
      Column(:final children) => children,
      null => const [],
      final w => [w],
    };

void main() {
  late FakeTransport t;
  late HubClient hub;
  late MainState s;
  late Directory tmp;
  late FakeFullscreen fs;
  late ServiceMonitor monitor;
  String? openError;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    openError = null;
    tmp = Directory.systemTemp.createTempSync('main_window_test');
    t = FakeTransport();
    hub = HubClient(t);
    fs = FakeFullscreen();
    monitor = ServiceMonitor(readToken: () async => null);
    t.onSend = (cmd) {
      final req = cmd['req'];
      switch (cmd['cmd']) {
        case 'hosts':
          t.emit({
            'event': 'hosts',
            'req': req,
            'hosts': [
              {'id': '111', 'name': 'mini'},
            ],
          });
        case 'apps':
          t.emit({
            'event': 'apps',
            'req': req,
            'id': cmd['id'],
            'path': 'lan',
            'apps': [
              {'app': 'com.apple.Safari', 'name': 'Safari'},
            ],
          });
        case 'open':
          if (openError != null) {
            return t.emit({'event': 'error', 'req': req, 'error': openError});
          }
          t.emit({'event': 'opened', 'req': req, 'sid': 1, 'id': cmd['id'], 'app': cmd['app'], 'path': 'lan'});
      }
    };
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
  });

  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> pump(WidgetTester tester, {double w = 1194, double h = 834}) async {
    tester.view.physicalSize = Size(w, h);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.runAsync(() async {
      for (var i = 0; i < 3; i++) {
        await flush();
      }
    });
    await tester.pumpWidget(wrap(
      MainWindow(state: s, monitor: monitor, control: null, fullscreen: fs),
      disableAnimations: true,
    ));
    await tester.pump(const Duration(milliseconds: 100));
  }

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() async {
      for (var i = 0; i < 3; i++) {
        await flush();
      }
    });
    await tester.pump(const Duration(milliseconds: 100));
  }

  testWidgets('main_window_has_wait_card: the stage carries the wait card of MainState', (tester) async {
    final e = DesktopEnv();
    addTearDown(e.dispose);
    await tester.pumpWidget(wrap(
      MainWindow(state: e.state, monitor: monitor, control: null, fullscreen: fs),
      disableAnimations: true,
    ));
    expect(tester.widget<WaitCard>(find.byType(WaitCard)).waits, same(e.state.waits));
  });

  testWidgets('wait_card_survives_side_panel: opening the side panel keeps the same card', (tester) async {
    final e = DesktopEnv();
    addTearDown(e.dispose);
    await tester.pumpWidget(wrap(
      MainWindow(state: e.state, monitor: monitor, control: null, fullscreen: fs),
      disableAnimations: true,
    ));
    final before = tester.state(find.byType(WaitCard));
    e.state.showPanel(PanelTab.devices);
    await tester.pump();
    expect(tester.state(find.byType(WaitCard)), same(before));
  });

  testWidgets('two asks open one unlock dialog and the password is sent', (tester) async {
    final e = DesktopEnv();
    addTearDown(e.dispose);
    tester.view.physicalSize = const Size(1194, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.runAsync(() => e.state.openOrSwitch('111', 'app', 'App'));
    await tester.pumpWidget(wrap(
      MainWindow(state: e.state, monitor: monitor, control: null, fullscreen: fs),
      disableAnimations: true,
    ));
    final sid = e.sid('app');
    e.port.emit(ScreenLockedEvent(sid, true));
    await tester.runAsync(() => flush());
    await tester.pump();
    e.port.emit(ScreenLockedEvent(sid, false));
    e.port.emit(ScreenLockedEvent(sid, true));
    await tester.runAsync(() => flush());
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byType(UnlockDialog), findsOneWidget);
    await tester.enterText(find.byType(TextField), 'typed secret');
    await tester.tap(find.widgetWithText(FilledButton, '输入系统密码'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(e.calls('unlock').single['password'], 'typed secret');
    await tester.pump(const Duration(seconds: 6)); // the 5 s check settles
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a covered notice shows its buttons; 关掉它 asks A, × closes', (tester) async {
    final e = DesktopEnv();
    addTearDown(e.dispose);
    tester.view.physicalSize = const Size(1194, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.runAsync(() => e.state.openOrSwitch('111', 'app', 'App'));
    await tester.pumpWidget(wrap(
      MainWindow(state: e.state, monitor: monitor, control: null, fullscreen: fs),
      disableAnimations: true,
    ));
    final sid = e.sid('app');
    e.port.emit(CoveredEvent(sid, 3, '通知中心', 'com.apple.notificationcenterui', true));
    await tester.runAsync(() => flush());
    await tester.pump();
    expect(find.text('A 上「通知中心」的弹窗挡住了点击'), findsOneWidget);
    expect(find.text('在桌面会话里处理'), findsOneWidget);
    await tester.tap(find.text('关掉它'));
    await tester.pump();
    expect(e.calls('dismiss_cover').single, {'sid': sid, 'id': 3});
    expect(find.byKey(const Key('host-notice')), findsNothing);
    e.port.emit(CoveredEvent(sid, 4, '安全代理', 'com.apple.SecurityAgent', false));
    await tester.runAsync(() => flush());
    await tester.pump();
    expect(find.text('关掉它'), findsNothing);
    await tester.tap(find.byTooltip('关闭提示'));
    await tester.pump();
    expect(find.byKey(const Key('host-notice')), findsNothing);
    await tester.pump(const Duration(seconds: 1)); // the stage's resize settles
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the service status tells MainState whether a relay is set', (tester) async {
    monitor.status = ServiceStatus.fromJson({'relay_addr': 'vps:22026', 'has_key': true});
    await pump(tester);
    expect(s.relaySet, isTrue);
  });

  group('iOS: the hub in process, no service', () {
    late PlatformCaps was;
    var hasKey = false;
    var noHosts = false;

    setUp(() {
      was = caps;
      caps = PlatformCaps.forOs('ios');
      hasKey = false;
      noHosts = false;
      final base = t.onSend!;
      t.onSend = (cmd) {
        switch (cmd['cmd']) {
          case 'hosts' when noHosts:
            t.emit({'event': 'hosts', 'req': cmd['req'], 'hosts': []});
          case 'access':
            t.emit({'event': 'access', 'relay': hasKey ? 'r:1' : null, 'has_key': hasKey, 'name': 'iPad', 'req': cmd['req']});
          case 'set_access':
            hasKey = true;
            t.emit({'event': 'access', 'relay': cmd['relay'], 'has_key': true, 'name': 'iPad', 'req': cmd['req']});
          case 'read_connect':
            t.emit({'event': 'connect_read', 'req': cmd['req'], 'id': '123456789', 'name': '书房'});
          case 'add_connect':
            t.emit({'event': 'error', 'req': cmd['req'], 'error': 'connect unreachable'});
          default:
            base(cmd);
        }
      };
      s.overview = true;
    });
    tearDown(() => caps = was);

    Future<void> pumpIos(WidgetTester tester) async {
      tester.view.physicalSize = const Size(1194, 834);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(wrap(
        MainWindow(state: s, monitor: null, control: null, fullscreen: fs),
        disableAnimations: true,
      ));
      await settle(tester);
    }

    testWidgets('no key: the overview at once, and no access setup in its way', (tester) async {
      await pumpIos(tester);
      expect(find.byType(AccessSetup), findsNothing);
      expect(find.byType(Overview), findsOneWidget);
      expect(s.relaySet, isFalse);
      // A device is there (the fake hub lists one): no 还没有设备 card.
      expect(find.byKey(const Key('lan-start')), findsNothing);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('no key, no devices: 还没有设备 leads to the add form or to 设置接入', (tester) async {
      noHosts = true;
      // MainState asked for the list when it was made (one device); the hub now says there are none.
      t.emit({'event': 'hosts', 'hosts': []});
      await pumpIos(tester);
      expect(find.byKey(const Key('lan-start')), findsOneWidget);
      expect(find.text('还没有设备'), findsOneWidget);
      expect(find.text('在电脑的 rApp 里能看到二维码'), findsOneWidget);
      expect(find.text('离开 Wi-Fi 也想连？'), findsOneWidget);
      // 添加设备: the devices panel with its add form already open, asking for ID@IP (no key).
      await tester.tap(find.byKey(const Key('lan-start-add')));
      await settle(tester);
      expect(s.panel, PanelTab.devices);
      expect(find.byKey(const Key('add-device-box')), findsOneWidget);
      expect(find.text('对方的 ID@IP'), findsOneWidget);
      s.closePanel();
      await settle(tester);
      // 设置接入点和 key: the access page; 接入 brings the overview back with the relay set.
      await tester.tap(find.byKey(const Key('lan-start-access')));
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      expect(find.byType(AccessSetup), findsOneWidget);
      expect(find.text('设置接入'), findsOneWidget);
      await tester.enterText(find.byKey(const Key('access-relay')), 'r:1');
      await tester.enterText(find.byKey(const Key('access-key')), 'k');
      await tester.pump();
      await tester.tap(find.byKey(const Key('access-go')));
      await settle(tester);
      await tester.pump(const Duration(seconds: 1));
      expect(find.byType(AccessSetup), findsNothing);
      expect(s.relaySet, isTrue);
      // Still no devices, but the relay line is gone: the key is set.
      expect(find.byKey(const Key('lan-start')), findsOneWidget);
      expect(find.byKey(const Key('lan-start-access')), findsNothing);
      expect(find.text('离开 Wi-Fi 也想连？'), findsNothing);
      expect(tester.takeException(), isNull);
      // A pasted string that does not get in: its long reason fits the 420-wide card.
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform,
          (call) async => call.method == 'Clipboard.getData' ? <String, dynamic>{'text': 'rapp-connect:aeaaabbccdd'} : null);
      addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
      await tester.tap(find.byKey(const Key('lan-start-paste')));
      await settle(tester);
      expect(find.text('连不上 书房：要和它在同一个局域网，并且它的 rApp 在运行'), findsOneWidget);
      expect(tester.getSize(find.byKey(const Key('lan-start'))).width, lessThanOrEqualTo(420));
      expect(tester.takeException(), isNull);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('a key: the overview, relaySet from has_key, and the slim 本机 without ports', (tester) async {
      hasKey = true;
      await pumpIos(tester);
      expect(find.byType(AccessSetup), findsNothing);
      expect(find.byType(Overview), findsOneWidget);
      expect(s.relaySet, isTrue);
      s.togglePanel(PanelTab.devices);
      await settle(tester);
      expect(find.byType(IosLocalSection), findsOneWidget);
      expect(find.byType(LocalSection), findsNothing);
      expect(find.byType(SharesSection), findsNothing);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('本机 shows the 中心服务 block, so the pad can see whether it found one', (tester) async {
      hasKey = true;
      final sync = FakeStateSync(tmp.path)..status = StateStatus.connected;
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync)..overview = true;
      await pumpIos(tester);
      s.togglePanel(PanelTab.devices);
      await settle(tester);
      expect(find.byType(IosLocalSection), findsOneWidget);
      expect(find.byType(StateSection), findsOneWidget);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('全局设置 has the built-in input method\'s block while its switch is on, and nothing (no gap) when off',
        (tester) async {
      hasKey = true;
      final rime = RappRime(const MethodChannel('rapp/rime-main-window-test'));
      final glue = RimeGlue(s, rime: rime);
      addTearDown(() {
        glue.dispose();
        rime.dispose();
      });
      tester.view.physicalSize = const Size(1194, 834);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      s.togglePanel(PanelTab.devices);
      await tester.pumpWidget(wrap(
        MainWindow(state: s, monitor: null, control: null, fullscreen: fs, rime: glue),
        disableAnimations: true,
      ));
      await settle(tester);
      expect(find.byType(RimeSettingsSection), findsOneWidget);
      s.setRimeEnabled(false);
      await settle(tester);
      expect(find.byType(RimeSettingsSection), findsNothing);
      // 你的头像 alone (owner-face): one block, no column round it.
      expect(tester.widget<SidePanel>(find.byType(SidePanel)).settings, isA<OwnerFaceSection>());
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('全局设置 on the Pad has 应用锁 when the app has a lock', (tester) async {
      hasKey = true;
      final rig = LockRig();
      final lock = rig.lock(touch: true);
      await lock.refresh();
      tester.view.physicalSize = const Size(1194, 834);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      s.togglePanel(PanelTab.devices);
      await tester.pumpWidget(wrap(
        AppLockScope(
          lock: lock,
          wipe: () async {},
          child: MainWindow(state: s, monitor: null, control: null, fullscreen: fs),
        ),
        disableAnimations: true,
      ));
      await settle(tester);
      expect(settingsBlocks(tester), [isA<OwnerFaceSection>(), isA<AppLockSection>()]);
      expect(find.text('应用锁'), findsOneWidget);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('a fullscreen button, and no 端口 on a device page', (tester) async {
      hasKey = true;
      await pumpIos(tester);
      expect(find.byKey(const Key('fullscreen-button')), findsOneWidget);
      expect(find.byType(TopBar), findsOneWidget);
      s.showDevice('111');
      await settle(tester);
      expect(s.deviceTab, '111');
      expect(find.byType(SharesSection), findsNothing);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('iPad: the local page has 更多 too', (tester) async {
      hasKey = true;
      s.overview = false;
      s.togglePanel(PanelTab.devices);
      await pumpIos(tester);
      expect(find.byKey(const Key('access-log-more')), findsOneWidget);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('no fullscreen control: no fullscreen button', (tester) async {
      hasKey = true;
      tester.view.physicalSize = const Size(1194, 834);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(wrap(
        MainWindow(state: s, monitor: null, control: null, fullscreen: const NoFullscreen()),
        disableAnimations: true,
      ));
      await settle(tester);
      expect(find.byKey(const Key('fullscreen-button')), findsNothing);
      expect(find.byType(TopBar), findsOneWidget);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    // Home bar 20, the camera on the left (20) in landscape, a rounded corner on the right (30).
    MediaQueryData insets(MediaQueryData m, {bool keyboard = false}) => m.copyWith(
          padding: EdgeInsets.only(left: 20, right: 30, bottom: keyboard ? 0 : 20),
          viewPadding: const EdgeInsets.only(left: 20, right: 30, bottom: 20),
          viewInsets: EdgeInsets.only(bottom: keyboard ? 300 : 0),
        );

    Future<void> pumpIosInsets(WidgetTester tester, {bool keyboard = false}) async {
      tester.view.physicalSize = const Size(1194, 834);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(wrap(
        Builder(
          builder: (context) => MediaQuery(
            data: insets(MediaQuery.of(context), keyboard: keyboard),
            child: MainWindow(state: s, monitor: null, control: null, fullscreen: fs),
          ),
        ),
        disableAnimations: true,
      ));
      await settle(tester);
    }

    testWidgets('fullscreen: the stage drops its safe areas and reaches the screen edges; the bar keeps its own',
        (tester) async {
      hasKey = true;
      s.overview = false;
      await pumpIosInsets(tester);
      final inset = tester.getRect(find.byKey(const Key('stage')));
      expect(inset.left, greaterThanOrEqualTo(20));
      expect(inset.right, lessThanOrEqualTo(1194 - 30));
      expect(inset.bottom, lessThanOrEqualTo(834 - 20));
      await tester.tap(find.byKey(const Key('fullscreen-button')));
      await settle(tester);
      expect(fs.calls, [true]);
      final full = tester.getRect(find.byKey(const Key('stage')));
      expect(full.left, 0);
      expect(full.right, 1194);
      expect(full.bottom, 834);
      final bar = tester.getRect(find.byType(TopBar));
      expect(bar.left, greaterThanOrEqualTo(20), reason: 'the top bar still clears the camera side');
      expect(bar.right, lessThanOrEqualTo(1194 - 30));
      // And back.
      await tester.tap(find.byKey(const Key('fullscreen-button')));
      await settle(tester);
      expect(fs.calls, [true, false]);
      expect(tester.getRect(find.byKey(const Key('stage'))), inset);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    for (final on in [false, true]) {
      testWidgets('fullscreen ${on ? 'on' : 'off'}: the soft keyboard never resizes the stage (Z1)', (tester) async {
        hasKey = true;
        s.overview = false;
        fs.on = on;
        await pumpIosInsets(tester);
        final down = tester.getRect(find.byKey(const Key('stage')));
        expect(down.bottom, on ? 834 : lessThanOrEqualTo(834 - 20));
        await pumpIosInsets(tester, keyboard: true);
        expect(tester.getRect(find.byKey(const Key('stage'))), down);
        await tester.pump(const Duration(seconds: 1));
        await tester.pumpWidget(const SizedBox());
      });
    }
  });

  group('Android: the updater lives in Dart', () {
    late PlatformCaps was;
    late AndroidUpdate update;

    setUp(() {
      was = caps;
      caps = PlatformCaps.forOs('android');
      final base = t.onSend!;
      t.onSend = (cmd) {
        if (cmd['cmd'] == 'access') {
          t.emit({'event': 'access', 'relay': 'r:1', 'has_key': true, 'name': 'pad', 'req': cmd['req']});
        } else {
          base(cmd);
        }
      };
      s.overview = true;
      update = AndroidUpdate(
        channel: AndroidChannel(const MethodChannel('test/main-window-android-update')),
        cacheDir: '${tmp.path}/cache',
        stateFile: '${tmp.path}/android-update.json',
      );
    });
    tearDown(() {
      update.dispose();
      caps = was;
    });

    testWidgets('android: 全局设置 has 版本与升级, and 本机 lights for a new version', (tester) async {
      const rel = AndroidRelease(version: '0.0.2', url: 'https://x/a.apk', sha256: '', size: 12345678);
      update.debugSetStatus(const AndroidUpdateStatus(AndroidUpdateState.available, current: '0.0.1', latest: rel));
      tester.view.physicalSize = const Size(1194, 834);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      s.togglePanel(PanelTab.devices);
      await tester.pumpWidget(wrap(
        MainWindow(state: s, monitor: null, control: null, fullscreen: fs, androidUpdate: update),
        disableAnimations: true,
      ));
      await settle(tester);
      expect(settingsBlocks(tester), [isA<OwnerFaceSection>(), isA<AndroidUpdateSection>()]);
      expect(tester.getSemantics(find.byKey(const Key('device-local'))).label, contains('本机，有新版本'));
      expect(find.byKey(const Key('update-dot')), findsOneWidget);

      update.debugSetStatus(const AndroidUpdateStatus(AndroidUpdateState.upToDate, current: '0.0.1'));
      await settle(tester);
      expect(find.byKey(const Key('update-dot')), findsNothing);
      expect(tester.getSemantics(find.byKey(const Key('device-local'))).label, '本机');
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });
  });

  testWidgets('desktop: a device page has its 端口 section', (tester) async {
    await pump(tester);
    s.showDevice('111');
    await settle(tester);
    expect(find.byKey(const ValueKey('shares-111')), findsOneWidget);
  });

  testWidgets('Linux desktop: 本机 shows LocalSection, StateServiceRow and StateSection (中心服务)', (tester) async {
    final was = caps;
    caps = PlatformCaps.forOs('linux');
    addTearDown(() => caps = was);
    s.dispose();
    final sync = FakeStateSync(tmp.path)
      ..status = StateStatus.connected
      ..url = Uri.parse('http://localhost:28003');
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync);
    await pump(tester);
    s.togglePanel(PanelTab.devices);
    await settle(tester);
    expect(find.byType(LocalSection), findsOneWidget);
    expect(find.byKey(const ValueKey('state-service-local')), findsOneWidget);
    expect(find.byKey(const ValueKey('local-term-apps')), findsOneWidget);
    final devTab = find.byType(DevicesTab);
    expect(find.descendant(of: devTab, matching: find.byType(StateSection)), findsOneWidget);
    expect(find.descendant(of: devTab, matching: find.text('中心服务')), findsWidgets);
    expect(find.descendant(of: devTab, matching: find.textContaining('http://localhost:28003')), findsOneWidget);
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpWidget(const SizedBox());
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

  testWidgets('with the first-run card up, opening 本机 pops no permission guide; once it is put away, the guide comes as before',
      (tester) async {
    final was = caps;
    caps = PlatformCaps.forOs('macos');
    addTearDown(() => caps = was);
    Directory('${tmp.path}/local').createSync();
    final mon = FirstRunMon()..setStatus(const ServiceStatus(id: 'me')); // both permissions missing
    monitor = mon;
    final answer = t.onSend!;
    t.onSend = (cmd) => cmd['cmd'] == 'hosts' ? t.emit({'event': 'hosts', 'req': cmd['req'], 'hosts': []}) : answer(cmd);
    t.emit({'event': 'hosts', 'hosts': []});
    await tester.runAsync(flush);
    s.dispose();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), monitor: mon, localOs: DeviceOs.macos);
    expect(s.firstRunCard, isTrue);
    await pump(tester);
    s.togglePanel(PanelTab.devices);
    await settle(tester);
    expect(tester.widget<LocalSection>(find.byType(LocalSection)).holdGuide, isTrue);
    expect(find.byType(PermissionGuideDialog), findsNothing);
    s.hideFirstRun();
    await settle(tester);
    await tester.pump(); // the guide is pushed after the frame that let it go
    expect(tester.widget<LocalSection>(find.byType(LocalSection)).holdGuide, isFalse);
    expect(find.byType(PermissionGuideDialog), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  Future<void> pumpInsets(WidgetTester tester, MediaQueryData Function(MediaQueryData) edit) async {
    tester.view.physicalSize = const Size(1194, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(wrap(
      Builder(
        builder: (context) => MediaQuery(
          data: edit(MediaQuery.of(context)),
          child: MainWindow(state: s, monitor: monitor, control: null, fullscreen: fs),
        ),
      ),
      disableAnimations: true,
    ));
    await settle(tester);
  }

  testWidgets('safe areas: the top bar clears the status bar and the camera side (iPad spec §7.2)', (tester) async {
    await pumpInsets(tester, (m) => m.copyWith(padding: const EdgeInsets.only(top: 24, left: 20)));
    final bar = tester.getRect(find.byType(TopBar));
    expect(bar.top, greaterThanOrEqualTo(24));
    expect(bar.left, greaterThanOrEqualTo(20));
    expect(tester.getRect(find.byKey(const Key('stage'))).left, greaterThanOrEqualTo(20));
  });

  testWidgets('safe areas: the stage clears the home bar and keeps its size with the soft keyboard up (Z1)',
      (tester) async {
    await pumpInsets(tester,
        (m) => m.copyWith(padding: const EdgeInsets.only(bottom: 20), viewPadding: const EdgeInsets.only(bottom: 20)));
    final down = tester.getRect(find.byKey(const Key('stage')));
    expect(down.bottom, lessThanOrEqualTo(834 - 20));
    // The keyboard up: Flutter takes the home bar out of the padding, never out of the view padding.
    await pumpInsets(tester, (m) => m.copyWith(
        padding: EdgeInsets.zero,
        viewPadding: const EdgeInsets.only(bottom: 20),
        viewInsets: const EdgeInsets.only(bottom: 300)));
    expect(tester.getRect(find.byKey(const Key('stage'))), down);
  });

  testWidgets('opening and closing the panel never changes the stage size', (tester) async {
    await pump(tester);
    final base = tester.getSize(find.byKey(const Key('stage')));
    for (final tab in [PanelTab.sessions, PanelTab.devices]) {
      s.togglePanel(tab);
      await tester.pump(const Duration(milliseconds: 100));
      expect(find.byType(SidePanel), findsOneWidget);
      expect(tester.getSize(find.byKey(const Key('stage'))), base);
      s.closePanel();
      await tester.pump(const Duration(milliseconds: 100));
      expect(tester.getSize(find.byKey(const Key('stage'))), base);
    }
  });

  testWidgets('every tappable control is at least 48 tall on a touch platform', (tester) async {
    await pump(tester);
    t.emit({'event': 'opened', 'sid': 7, 'id': '111', 'app': 'com.apple.Safari', 'path': 'lan'});
    await settle(tester);
    expect(s.sessionCount, 1);
    for (final tab in [PanelTab.devices, PanelTab.sessions]) {
      s.togglePanel(tab);
      if (s.panel != tab) s.togglePanel(tab);
      await settle(tester);
      final finder = find.byWidgetPredicate((w) =>
          w is ButtonStyleButton || w is IconButton || w is InkWell || w is DropdownButton || w is Switch);
      for (final e in finder.evaluate()) {
        final h = tester.getSize(find.byElementPredicate((x) => x == e)).height;
        if (e.widget is Switch) continue;
        if (e.widget.key == const Key('settings-fold') ||
            find.ancestor(of: find.byElementPredicate((x) => x == e), matching: find.byKey(const Key('global-settings'))).evaluate().isNotEmpty) {
          continue;
        }
        if (h < 48) {
          final a = <String>[];
          e.visitAncestorElements((x) {
            if (a.length < 40) a.add('${x.widget.runtimeType}');
            return true;
          });
          fail('${e.widget.runtimeType} ${e.widget.key} h=$h in $tab: $a');
        }
      }
      expect(tester.getSize(find.byKey(const Key('start-fullscreen'))).height, 48);
      if (tab == PanelTab.sessions) expect(find.byKey(const Key('session-111/com.apple.Safari')), findsOneWidget);
    }
  });

  testWidgets('window mode has no permanent element besides the top bar', (tester) async {
    await pump(tester);
    expect(find.byType(TopBar), findsOneWidget);
    expect(find.byKey(const Key('stage')), findsOneWidget);
    expect(find.byType(SidePanel), findsNothing);
  });

  testWidgets('fullscreen button toggles the fake', (tester) async {
    await pump(tester);
    await tester.tap(find.byKey(const Key('fullscreen-button')));
    await settle(tester);
    expect(fs.on, isTrue);
    await tester.tap(find.byKey(const Key('fullscreen-button')));
    await settle(tester);
    expect(fs.on, isFalse);
  });

  testWidgets('Esc closes the panel first, then leaves fullscreen', (tester) async {
    await pump(tester);
    await tester.tap(find.byKey(const Key('fullscreen-button')));
    await settle(tester);
    s.togglePanel();
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(s.panel, isNull);
    expect(fs.on, isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(fs.on, isFalse);
  });

  testWidgets('ctrl+cmd+O toggles overview', (tester) async {
    await pump(tester);
    final mods = Platform.isMacOS
        ? [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.metaLeft]
        : [LogicalKeyboardKey.controlLeft];
    Future<void> chord({int repeats = 0}) async {
      for (final m in mods) {
        await tester.sendKeyDownEvent(m);
      }
      await tester.sendKeyDownEvent(LogicalKeyboardKey.keyO);
      for (var i = 0; i < repeats; i++) {
        await tester.sendKeyRepeatEvent(LogicalKeyboardKey.keyO);
      }
      await tester.sendKeyUpEvent(LogicalKeyboardKey.keyO);
      for (final m in mods.reversed) {
        await tester.sendKeyUpEvent(m);
      }
      await tester.pump();
    }

    expect(s.overview, false);
    await chord(repeats: 3);
    expect(s.overview, true);
    await chord();
    expect(s.overview, false);
  });

  testWidgets('更多 opens the log screen under the top bar; log-back returns; Esc order', (tester) async {
    await pump(tester, h: 1600);
    s.togglePanel(PanelTab.devices);
    await settle(tester);
    await tester.tap(find.byKey(const Key('access-log-more')));
    await settle(tester);
    expect(s.logs, true);
    expect(s.panel, isNull);
    expect(find.byType(LogScreen), findsOneWidget);
    expect(find.byType(TopBar), findsOneWidget);
    final first = tester.widget<LogScreen>(find.byType(LogScreen)).model;
    await tester.tap(find.byKey(const Key('log-back')));
    await settle(tester);
    expect(s.logs, false);
    expect(find.byType(LogScreen), findsNothing);
    // Esc: corner, panel, the log screen, then the overview underneath.
    s.toggleOverview();
    s.openLogs();
    s.togglePanel();
    s.toggleCorner(Corner.needs);
    await settle(tester);
    final second = tester.widget<LogScreen>(find.byType(LogScreen)).model;
    expect(second, isNot(same(first)), reason: 'a fresh model per opening');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(s.corner, isNull);
    expect(s.panel, isNotNull);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(s.panel, isNull);
    expect(s.logs, true);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(s.logs, false);
    expect(s.overview, true);
    expect(find.byType(LogScreen), findsNothing);
    expect(() => second.addListener(() {}), throwsA(anything), reason: 'closing disposes the model');
    expect(() => first.addListener(() {}), throwsA(anything));
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(s.overview, false);
    await tester.pump(const Duration(seconds: 1));
  });

  testWidgets('esc leaves overview after corners and panel', (tester) async {
    await pump(tester);
    await tester.tap(find.byKey(const Key('fullscreen-button')));
    await settle(tester);
    s.togglePanel();
    s.toggleOverview();
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(s.panel, isNull);
    expect(s.overview, true);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(s.overview, false);
    expect(fs.on, isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(fs.on, isFalse);
  });

  testWidgets('escape closes the corner, then the panel, then fullscreen', (tester) async {
    await pump(tester);
    await tester.tap(find.byKey(const Key('fullscreen-button')));
    await settle(tester);
    s.togglePanel();
    s.toggleCorner(Corner.needs);
    await tester.pump();
    expect(find.byKey(const Key('needs-scrim')), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(s.corner, isNull);
    expect(s.panel, isNotNull);
    expect(fs.on, isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(s.panel, isNull);
    expect(fs.on, isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(fs.on, isFalse);
  });

  testWidgets('tapping the scrim closes the panel', (tester) async {
    await pump(tester);
    s.togglePanel();
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tapAt(const Offset(900, 400));
    await tester.pump(const Duration(milliseconds: 100));
    expect(s.panel, isNull);
  });

  testWidgets('narrow window shows the latest hint under the top bar', (tester) async {
    openError = 'boom failure';
    await pump(tester, w: 360, h: 700);
    await tester.runAsync(() => s.openOrSwitch('111', 'com.apple.Safari', 'Safari'));
    await tester.pump(const Duration(milliseconds: 100));
    expect(s.hint, contains('boom failure'));
    expect(find.text(s.hint), findsOneWidget);
  });

  testWidgets('wide window does not duplicate the hint', (tester) async {
    openError = 'boom failure';
    await pump(tester);
    await tester.runAsync(() => s.openOrSwitch('111', 'com.apple.Safari', 'Safari'));
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text(s.hint), findsOneWidget);
  });

  testWidgets('Esc in window mode closes the panel and leaves fullscreen alone', (tester) async {
    await pump(tester);
    s.togglePanel();
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(s.panel, isNull);
    expect(fs.calls, isEmpty);
  });

  testWidgets('Esc with no panel in window mode does nothing', (tester) async {
    await pump(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(fs.calls, isEmpty);
    expect(s.panel, isNull);
  });

  testWidgets('fullscreen shortcut toggles the fake', (tester) async {
    await pump(tester);
    Future<void> chord() async {
      if (Platform.isMacOS) {
        await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
        await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyF);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      } else {
        await tester.sendKeyEvent(LogicalKeyboardKey.f11);
      }
      await settle(tester);
    }

    await chord();
    expect(fs.on, isTrue);
    await chord();
    expect(fs.on, isFalse);
  });

  testWidgets('ctrl-cmd brackets go back and forward; cmd brackets no longer do', (tester) async {
    await pump(tester);
    t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'A', 'path': 'lan'});
    t.emit({'event': 'opened', 'sid': 2, 'id': '111', 'app': 'B', 'path': 'lan'});
    await settle(tester);
    s.select('111/B');
    s.select('111/A');
    await tester.pump();
    Future<void> press(List<LogicalKeyboardKey> mods, LogicalKeyboardKey k) async {
      for (final m in mods) {
        await tester.sendKeyDownEvent(m);
      }
      await tester.sendKeyEvent(k);
      for (final m in mods.reversed) {
        await tester.sendKeyUpEvent(m);
      }
      await tester.pump();
    }

    final chord = Platform.isMacOS
        ? [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.metaLeft]
        : [LogicalKeyboardKey.controlLeft];
    // 后退: B was viewed before A. 前进: back to A.
    await press(chord, LogicalKeyboardKey.bracketLeft);
    expect(s.currentKey, '111/B');
    await press(chord, LogicalKeyboardKey.bracketRight);
    expect(s.currentKey, '111/A');
    if (Platform.isMacOS) {
      // ⌘[ and ⌘] belong to A now.
      await press([LogicalKeyboardKey.metaLeft], LogicalKeyboardKey.bracketLeft);
      expect(s.currentKey, '111/A');
      await press([LogicalKeyboardKey.metaLeft], LogicalKeyboardKey.bracketRight);
      expect(s.currentKey, '111/A');
    }
  });

  testWidgets('the scope arrows step through the project menu and do not step the session', (tester) async {
    debugDefaultTargetPlatformOverride = Platform.isMacOS ? TargetPlatform.macOS : TargetPlatform.linux;
    try {
      await pump(tester);
      t.emit({'event': 'opened', 'sid': 1, 'id': '111', 'app': 'A', 'path': 'lan'});
      t.emit({'event': 'opened', 'sid': 2, 'id': '111', 'app': 'B', 'path': 'lan'});
      t.emit({'event': 'opened', 'sid': 3, 'id': '111', 'app': 'C', 'path': 'lan'});
      await settle(tester);
      final a = s.createProject('A')!;
      final b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('111', 'A', 'A'));
      s.addMember(b.id, const AppRef('111', 'B', 'B'));
      s.addMember(b.id, const AppRef('111', 'C', 'C'));
      s.switchProject(b.id);
      s.select('111/C');
      await tester.pump();
      Future<void> press(LogicalKeyboardKey arrow) async {
        final mods = Platform.isMacOS
            ? [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.metaLeft]
            : [LogicalKeyboardKey.altLeft, LogicalKeyboardKey.shiftLeft];
        for (final m in mods) {
          await tester.sendKeyDownEvent(m);
        }
        await tester.sendKeyEvent(arrow);
        for (final m in mods.reversed) {
          await tester.sendKeyUpEvent(m);
        }
        await tester.pump();
      }

      // 自由区, A, B, 全部: ← from B is A, stopping where A was left; → goes back to B.
      await press(LogicalKeyboardKey.arrowLeft);
      expect(s.currentProject, a.id);
      expect(s.currentKey, '111/A');
      await press(LogicalKeyboardKey.arrowRight);
      expect(s.currentProject, b.id);
      await press(LogicalKeyboardKey.arrowRight);
      expect(s.scope, const Scope.all());
      await tester.pump(MainState.cueFor);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });

  testWidgets('ctrl-cmd-D toggles both ways', (tester) async {
    final port = FakeSessionPort();
    s.dispose();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
    final base = t.onSend!;
    t.onSend = (cmd) {
      if (cmd['cmd'] != 'open') return base(cmd);
      t.emit({
        'event': 'opened', 'req': cmd['req'], 'sid': 1, 'id': cmd['id'], 'app': cmd['app'], 'path': 'lan',
        'port': 5001, 'token': 'tk',
      });
    };
    await pump(tester);
    await tester.runAsync(() async {
      s.openOrSwitch('111', 'com.apple.calculator', 'Calculator');
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    port.emit(const ReadyEvent(1, 'Calculator'));
    port.emit(WindowsEvent(1, [
      RemoteWindow(
        id: 7, parent: 0, kind: WindowKind.normal, title: 'w7', rect: const Rect.fromLTWH(0, 0, 400, 328),
        titleBar: 28, resizable: true, focused: false, texture: 7, visible: const Rect.fromLTWH(0, 0, 1, 1),
      ),
    ]));
    await tester.pump();
    Future<void> chord() async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyD);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.pump();
    }

    // Records compare their maps by identity: match the call by its parts. The picture's focus
    // (it holds the keys by itself, and lets them go when detached) is not what is looked at.
    void last(String method) {
      final c = port.calls.lastWhere((c) => c.$1 != 'picture_focus');
      expect(c.$1, method);
      // detach also hands over the draft it is leaving with: empty here, nothing was typed.
      expect(
        c.$2,
        equals(method == 'detach' ? {'sid': 1, 'text': '', 'blocks': <Object>[]} : {'sid': 1}),
      );
    }

    // Holding the chord: the key repeats toggle nothing more.
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.keyD);
    for (var i = 0; i < 3; i++) {
      await tester.sendKeyRepeatEvent(LogicalKeyboardKey.keyD);
    }
    await tester.sendKeyUpEvent(LogicalKeyboardKey.keyD);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await tester.pump();
    last('detach');
    expect(port.calls.where((c) => c.$1 == 'detach' || c.$1 == 'attach').length, 1);
    port.emit(const DetachedEvent(1, true));
    await tester.pump();
    await chord();
    last('attach');
    port.emit(const DetachedEvent(1, false));
    await tester.pump();
    // The 本机 menu's 会话 group offers the same toggle (the 流量 one when the bar is narrow).
    final local = find.byKey(const Key('session-menu'));
    await tester.tap(local.evaluate().isNotEmpty ? local : find.byKey(const Key('traffic')));
    await tester.pump();
    await tester.ensureVisible(find.text('分离成独立窗口'));
    await tester.tap(find.text('分离成独立窗口'));
    await tester.pump();
    last('detach');
  }, skip: !Platform.isMacOS);

  testWidgets('fullscreen state follows the OS', (tester) async {
    await pump(tester);
    await tester.tap(find.byKey(const Key('fullscreen-button')));
    await settle(tester);
    expect(find.byTooltip('退出全屏'), findsOneWidget);
    fs.osSet(false);
    await settle(tester);
    expect(find.byTooltip('进入全屏'), findsOneWidget);
    fs.calls.clear();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(fs.calls, isEmpty);
  });

  testWidgets('fullscreen button stays at the right edge whatever the hint', (tester) async {
    await pump(tester);
    double right() => tester.getTopRight(find.byKey(const Key('fullscreen-button'))).dx;
    final empty = right();
    expect(empty, greaterThan(1194 - 60));
    openError = 'offline';
    await s.openOrSwitch('111', 'com.apple.Safari', 'Safari');
    await tester.pump(const Duration(milliseconds: 100));
    expect(s.hint, isNotEmpty);
    expect(right(), empty);
  });

  testWidgets('overview replaces the stage and back', (tester) async {
    await pump(tester);
    expect(find.byType(Stage), findsOneWidget);
    expect(find.byType(Overview), findsNothing);
    s.toggleOverview();
    await tester.pump();
    expect(find.byType(Overview), findsOneWidget);
    expect(find.byType(Stage), findsNothing);
    s.toggleOverview();
    await tester.pump();
    expect(find.byType(Overview), findsNothing);
    expect(find.byType(Stage), findsOneWidget);
  });

  testWidgets('a panel opens over the overview', (tester) async {
    await pump(tester);
    s.toggleOverview();
    await tester.pump();
    final wall = tester.getSize(find.byKey(const Key('wall')));
    s.togglePanel();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byKey(const Key('scrim')), findsOneWidget);
    expect(find.byType(SidePanel), findsOneWidget);
    expect(find.byType(Overview), findsOneWidget);
    expect(tester.getSize(find.byKey(const Key('wall'))), wall);
  });

  testWidgets('a changed 写作面板快捷键 opens the panel; Ctrl+Enter no longer does', (tester) async {
    s.dispose();
    final port = FakeSessionPort();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
    addTearDown(() => composerHotkey = ComposerHotkey.standard);
    await pump(tester);
    await tester.runAsync(() async {
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({
            'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan',
            'port': 5001, 'token': 'tk', 'req': m['req'],
          });
        }
      };
      s.openOrSwitch('111', 'Safari', 'Safari');
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    port.emit(const ReadyEvent(1, 'Safari'));
    port.emit(WindowsEvent(1, [
      const RemoteWindow(
        id: 5, parent: 0, kind: WindowKind.normal, title: 'w', rect: Rect.fromLTWH(0, 0, 800, 600),
        titleBar: 28, resizable: true, focused: true, texture: 42, visible: Rect.fromLTWH(0, 0, 1, 1),
      ),
    ]));
    await tester.pump();
    await tester.pump();
    // ⌥↩ / Alt+Enter.
    s.setComposerHotkey(const ComposerHotkey(36, 1 << 19));
    expect(s.prefs.composerHotkey, const ComposerHotkey(36, 1 << 19));
    await tester.pump();

    Future<void> chord(LogicalKeyboardKey mod) async {
      await tester.sendKeyDownEvent(mod);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.sendKeyUpEvent(mod);
      await tester.pump(const Duration(milliseconds: 100));
    }

    await chord(LogicalKeyboardKey.controlLeft);
    expect(find.byType(ComposerPanel), findsNothing);
    await chord(LogicalKeyboardKey.altLeft);
    expect(find.byType(ComposerPanel), findsOneWidget);
    expect(tester.widget<TextField>(find.byKey(const Key('composer-field'))).focusNode!.hasFocus, true);
    // From the editor: back to the picture.
    await chord(LogicalKeyboardKey.altLeft);
    expect(s.pictureFocused, 1);
  });

  testWidgets('Ctrl+Enter opens the panel and moves the caret back and forth', (tester) async {
    s.dispose();
    final port = FakeSessionPort();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
    await pump(tester);
    await tester.runAsync(() async {
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({
            'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan',
            'port': 5001, 'token': 'tk', 'req': m['req'],
          });
        }
      };
      s.openOrSwitch('111', 'Safari', 'Safari');
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    port.emit(const ReadyEvent(1, 'Safari'));
    port.emit(WindowsEvent(1, [
      const RemoteWindow(
        id: 5, parent: 0, kind: WindowKind.normal, title: 'w', rect: Rect.fromLTWH(0, 0, 800, 600),
        titleBar: 28, resizable: true, focused: true, texture: 42, visible: Rect.fromLTWH(0, 0, 1, 1),
      ),
    ]));
    await tester.pump();
    await tester.pump();

    Future<void> ctrlEnter() async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await tester.pump(const Duration(milliseconds: 100));
    }

    bool pictureHasFlutterFocus() => tester
        .widget<Focus>(find.descendant(of: find.byType(Picture), matching: find.byType(Focus)).first)
        .focusNode!
        .hasFocus;
    bool editorHasFocus() => tester.widget<TextField>(find.byKey(const Key('composer-field'))).focusNode!.hasFocus;

    // 1: closed -> the panel appears with the caret in it.
    await ctrlEnter();
    expect(find.byType(ComposerPanel), findsOneWidget);
    expect(editorHasFocus(), true);

    // 2: editor -> picture.
    await ctrlEnter();
    expect(editorHasFocus(), false);
    expect(s.pictureFocused, 1);
    expect(pictureHasFlutterFocus(), true);
    expect(find.byKey(const Key('picture-focus')), findsOneWidget);
    expect(find.byType(ComposerPanel), findsOneWidget);
    expect(port.calls.where((c) => c.$1 == 'picture_focus').last.$2, {'sid': 1, 'compose': true});

    // 3: picture -> editor again; nothing typed, nothing sent.
    await ctrlEnter();
    expect(editorHasFocus(), true);
    expect(s.pictureFocused, isNull);
    expect(tester.widget<TextField>(find.byKey(const Key('composer-field'))).controller!.text, '');
    expect(port.calls.where((c) => c.$1 == 'composer_send'), isEmpty);
    expect(pictureHasFlutterFocus(), false);

    // The guard: keys to the picture while the editor still holds the caret leave Flutter's focus alone.
    s.focusPicture(1);
    await tester.pump();
    await tester.pump();
    expect(editorHasFocus(), true);
    expect(pictureHasFlutterFocus(), false);
  });

  testWidgets('composer draft survives a trip through overview', (tester) async {
    s.dispose();
    final port = FakeSessionPort();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
    await pump(tester);
    await tester.runAsync(() async {
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({
            'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan',
            'port': 5001, 'token': 'tk', 'req': m['req'],
          });
        }
      };
      s.openOrSwitch('111', 'Safari', 'Safari');
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    port.emit(const ReadyEvent(1, 'Safari'));
    port.emit(WindowsEvent(1, [
      const RemoteWindow(
        id: 5,
        parent: 0,
        kind: WindowKind.normal,
        title: 'w',
        rect: Rect.fromLTWH(0, 0, 800, 600),
        titleBar: 28,
        resizable: true,
        focused: true,
        texture: 42,
        visible: Rect.fromLTWH(0, 0, 1, 1),
      ),
    ]));
    await tester.pump();
    await tester.pump();
    await tester.tap(find.byKey(const Key('composer-open')));
    await tester.pump(const Duration(milliseconds: 100));
    // Typed into the editor: the trip's collapse of the panel copies it into the draft.
    await tester.enterText(find.byKey(const Key('composer-field')), 'draft text');
    s.toggleOverview();
    await tester.pump();
    expect(find.byType(ComposerPanel), findsNothing);
    expect(s.currentRemote!.composer.draft, 'draft text');
    s.toggleOverview();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byType(ComposerPanel), findsOneWidget);
    expect(tester.widget<TextField>(find.byKey(const Key('composer-field'))).controller!.text, 'draft text');
  });

  // Fullscreen, a session with a picture, the writing panel open with the caret in it.
  Future<void> panelInFullscreen(WidgetTester tester) async {
    s.dispose();
    final port = FakeSessionPort();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
    await pump(tester);
    await tester.tap(find.byKey(const Key('fullscreen-button')));
    await tester.pump();
    expect(fs.on, isTrue);
    await tester.runAsync(() async {
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({
            'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan',
            'port': 5001, 'token': 'tk', 'req': m['req'],
          });
        }
      };
      s.openOrSwitch('111', 'Safari', 'Safari');
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    port.emit(const ReadyEvent(1, 'Safari'));
    port.emit(WindowsEvent(1, [
      const RemoteWindow(
        id: 5,
        parent: 0,
        kind: WindowKind.normal,
        title: 'w',
        rect: Rect.fromLTWH(0, 0, 800, 600),
        titleBar: 28,
        resizable: true,
        focused: true,
        texture: 42,
        visible: Rect.fromLTWH(0, 0, 1, 1),
      ),
    ]));
    await tester.pump();
    await tester.pump();
    await tester.tap(find.byKey(const Key('composer-open')));
    await tester.pump();
    await tester.pump();
    expect(find.byType(ComposerPanel), findsOneWidget);
    expect(tester.widget<TextField>(find.byKey(const Key('composer-field'))).focusNode!.hasFocus, isTrue);
    fs.calls.clear();
  }

  testWidgets('in fullscreen the panel is there; Esc in it collapses the panel and stays fullscreen', (tester) async {
    await panelInFullscreen(tester);
    // Esc in the editor is the panel's: it collapses, fullscreen stays.
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400)); // the text area folds away
    await tester.pump();
    expect(find.byType(ComposerPanel), findsNothing);
    expect(fs.calls, isEmpty);
    expect(fs.on, isTrue);
    // The focus is no longer in the editor: the next Esc is the window's.
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(fs.calls, [false]);
    expect(fs.on, isFalse);
  });

  testWidgets('a held Esc collapses the panel and never leaves fullscreen (m2)', (tester) async {
    await panelInFullscreen(tester);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(find.byType(ComposerPanel), findsNothing);
    await tester.sendKeyRepeatEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    await tester.sendKeyRepeatEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    await tester.sendKeyUpEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(fs.calls, isEmpty);
    expect(fs.on, isTrue);
  });

  testWidgets('a loaded layout puts the grid on the stage; a peek and 不用布局 bring the single stage back', (tester) async {
    await pump(tester);
    await tester.runAsync(() async {
      t.emit({'event': 'opened', 'sid': 7, 'id': '111', 'app': 'b', 'path': 'lan'});
      await flush();
    });
    expect(find.byType(LayoutStage), findsNothing);
    s.newLayout(LayoutPreset.leftRight);
    await tester.pump();
    expect(find.byType(LayoutStage), findsOneWidget);
    expect(find.byType(Stage), findsNothing);
    s.select('111/b');
    await tester.pump();
    expect(s.peekKey, '111/b');
    expect(find.byType(LayoutStage), findsNothing);
    expect(find.byType(Stage), findsOneWidget);
    s.endPeek();
    await tester.pump();
    expect(find.byType(LayoutStage), findsOneWidget);
    s.unloadLayout();
    await tester.pump();
    expect(find.byType(Stage), findsOneWidget);
    await tester.pump(const Duration(seconds: 2));
  });

  testWidgets('a peek shows on the single stage with no bar over it; Esc nobody took goes back to the layout, then out of zoom',
      (tester) async {
    await pump(tester);
    await tester.runAsync(() async {
      t.emit({'event': 'opened', 'sid': 7, 'id': '111', 'app': 'b', 'path': 'lan'});
      await flush();
    });
    s.newLayout(LayoutPreset.leftRight);
    await tester.pump();
    expect(find.byType(LayoutStage), findsOneWidget);
    s.select('111/b');
    await tester.pump();
    expect(s.peekKey, '111/b');
    expect(find.byType(LayoutStage), findsNothing);
    expect(find.byType(Stage), findsOneWidget);
    expect(find.textContaining('临时查看'), findsNothing);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(s.peekKey, isNull);
    expect(find.byType(LayoutStage), findsOneWidget);
    s.toggleLayoutZoom();
    await tester.pump();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump();
    expect(s.layoutZoom, isFalse);
    await tester.pump(const Duration(seconds: 2));
  });
}
