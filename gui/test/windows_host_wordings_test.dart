import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/access_log.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/voice_hotkey.dart';
import 'package:rapp/embed/voice_key_gate.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/linux_firewall.dart';
import 'package:rapp/load_model.dart';
import 'package:rapp/pages/local_section.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/permissions.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/device_os.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/no_lock_toggle.dart';
import 'package:rapp/ui/overview_model.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/stage.dart' show requestUnlock;
import 'package:rapp/ui/unlock.dart';
import 'package:rapp/ui/window_menu.dart';

import 'fakes.dart';
import 'service_client_test.dart' show FakeService, until;
import 'ui/helpers.dart';

void main() {
  group('Windows host reasons & permissions (Plan D Task 12)', () {
    test('exact copy for all four Windows reasons', () {
      expect(
        windowsReasonText('no display'),
        '这台电脑没有接显示器，画面出不来；文本终端和端口共享不受影响',
      );
      expect(
        windowsReasonText('session disconnected'),
        '这台电脑的桌面不在本机屏幕上（远程桌面断开，或被别的用户切走了）',
      );
      expect(
        windowsReasonText('not interactive'),
        '这台电脑还没有登录的桌面',
      );
      expect(
        windowsReasonText('other user'),
        '别的用户正在使用这台电脑',
      );
    });

    test('unknown_reason_is_shown_verbatim', () {
      expect(windowsReasonText('some custom error'), 'some custom error');
      expect(
        hostPermissionError({'platform': 'windows', 'error': 'some custom error'}),
        'some custom error',
      );
    });

    test('missingPermissions returns nothing for Windows hosts', () {
      expect(
        missingPermissions({
          'platform': 'windows',
          'screen_recording': false,
          'accessibility': true,
          'error': 'no display',
        }),
        isEmpty,
      );
      expect(
        hostPermissionError({
          'platform': 'windows',
          'screen_recording': false,
          'accessibility': true,
          'error': 'no display',
        }),
        '这台电脑没有接显示器，画面出不来；文本终端和端口共享不受影响',
      );
    });

    test('mac_host_texts_are_unchanged', () {
      expect(
        missingPermissions({'screen_recording': false, 'accessibility': false}),
        [Permission.screenRecording, Permission.accessibility],
      );
      expect(
        remoteHint('Studio', [Permission.screenRecording]),
        '「Studio」缺少 屏幕录制 权限。请在那台电脑上打开 rApp，在 本机 › 权限 里点「打开系统设置」。',
      );
      expect(inputBlockedHint(''), '远端正在被另一台设备操作');
      expect(inputBlockedHint('MacBook'), '远端正在被 MacBook 操作');
      expect(coveredText('Safari'), 'A 上「Safari」的弹窗挡住了点击');
      expect(desktopLockText, '远程电脑已锁屏；输入系统密码解锁');
      final row = historyRow({
        'ts': '2026-11-29T10:00:00Z',
        'ev': 'input_blocked',
        'peer': 'p1',
        'path': 'lan',
        'app': 'com.apple.Safari',
        'by': 'iPad',
      });
      expect(row.result, '输入被挡：iPad 正在操作');
    });
  });

  group('elevated inputBlocked & UAC consent.exe cover', () {
    test('inputBlocked with by == elevated uses exact Windows sentence', () {
      const want = '这个窗口以管理员身份运行，这台电脑没装系统服务，不能远程操作';
      expect(inputBlockedHint('elevated'), want);
      final row = historyRow({
        'ts': '2026-11-29T10:00:00Z',
        'ev': 'input_blocked',
        'peer': 'p1',
        'path': 'lan',
        'app': 'taskmgr.exe',
        'by': 'elevated',
      });
      expect(row.result, want);
    });

    test('covered with bundleID == consent.exe appends desktop guidance', () {
      expect(
        coveredText('系统确认（UAC）', bundle: 'consent.exe'),
        'A 上「系统确认（UAC）」的弹窗挡住了点击，请打开桌面会话处理',
      );
      expect(
        coveredText('Notepad', bundle: 'notepad.exe'),
        'A 上「Notepad」的弹窗挡住了点击',
      );
    });
  });

  group('Unlock dialog & user-mode lock banner & prelogin card', () {
    testWidgets('unlock box uses 密码或 PIN for Windows hosts and 系统密码 for Mac', (tester) async {
      final store = UnlockStore(supported: false, memory: false);

      await tester.pumpWidget(wrap(UnlockDialog(store: store, device: 'WinPC', windows: true)));
      await tester.pumpAndSettle();
      expect(find.text('密码或 PIN'), findsOneWidget);

      await tester.pumpWidget(wrap(UnlockDialog(store: store, device: 'MacMini', windows: false)));
      await tester.pumpAndSettle();
      expect(find.text('系统密码'), findsOneWidget);
    });

    test('prelogin device column exposes prelogin flag and copy', () {
      const apps = AppList(
        'win1',
        'lan',
        [HubApp('desktop:', '桌面')],
        os: 'windows',
        resident: 'system',
        prelogin: true,
      );
      final cols = deviceColumns(
        hosts: const [HubHost('win1', 'WinPC', os: 'windows')],
        probes: {
          'win1': DeviceProbe(Lamp.active, '在线', apps: apps),
        },
        entries: const [],
        name: (id) => id,
      );
      final winCol = cols.singleWhere((c) => c.id == 'win1');
      expect(winCol.os, DeviceOs.windows);
      expect(winCol.prelogin, isTrue);
      expect(preloginCardText, '未登录，只能打开桌面');
    });
  });

  group('Windows desktop session menu & user-mode lock banner', () {
    Future<({MainState state, FakeSessionPort port, FakeTransport transport, Directory tmp})>
        makeSession({required String os, required String app, String? resident}) async {
      final tmp = Directory.systemTemp.createTempSync('win_host_wordings');
      final transport = FakeTransport();
      final port = FakeSessionPort();
      var sid = 0;
      transport.onSend = (m) {
        if (m['cmd'] == 'hosts') {
          transport.emit({
            'event': 'hosts',
            'req': m['req'],
            'hosts': [
              {'id': 'h1', 'name': 'Host1', 'os': os},
            ],
          });
        } else if (m['cmd'] == 'apps') {
          transport.emit({
            'event': 'apps',
            'req': m['req'],
            'id': m['id'],
            'path': 'lan',
            'os': os,
            'resident': ?resident,
            'apps': [
              {
                'app': 'desktop:',
                'name': '桌面',
                'displays': [
                  {'id': '1', 'name': 'Main', 'main': true, 'width': 1920, 'height': 1080},
                ],
              },
              {'app': 'notepad.exe', 'name': 'Notepad'},
            ],
          });
        } else if (m['cmd'] == 'open') {
          transport.emit({
            'event': 'opened',
            'req': m['req'],
            'sid': ++sid,
            'id': m['id'],
            'app': m['app'],
            'path': 'lan',
            'port': 5000,
            'token': 'tk',
          });
        }
      };
      final hub = HubClient(transport);
      final state = MainState(
        hub: hub,
        data: DataDir(tmp.path),
        prefs: UiPrefs(),
        port: port,
        unlockStore: UnlockStore(supported: false, memory: false),
      );
      await state.probe('h1');
      await state.openOrSwitch('h1', app, app == 'desktop:' ? '桌面' : 'Notepad');
      port.emit(ReadyEvent(sid, '桌面'));
      return (state: state, port: port, transport: transport, tmp: tmp);
    }

    testWidgets('ctrl_alt_del_item_only_for_windows_desktop_sessions', (tester) async {
      // 1. Windows desktop session -> shows item and sends key 0x75 with ⌃+⌥
      final winDesk = await makeSession(os: 'windows', app: 'desktop:', resident: 'system');
      try {
        expect(WindowMenu.shows(winDesk.state, term: false), isTrue);
        await tester.pumpWidget(wrap(WindowMenu(state: winDesk.state, term: false)));
        await tester.pump();
        await tester.tap(find.byKey(const Key('window-menu')));
        await tester.pumpAndSettle();
        expect(find.text('发送 Ctrl+Alt+Del'), findsOneWidget);
        await tester.tap(find.text('发送 Ctrl+Alt+Del'));
        await tester.pumpAndSettle();
        expect(
          winDesk.port.calls.where((c) => c.$1 == 'key').map((c) => c.$2),
          [
            {'sid': 1, 'keyCode': 0x75, 'modifiers': 0x40000 | 0x80000},
          ],
        );
      } finally {
        winDesk.state.dispose();
        winDesk.tmp.deleteSync(recursive: true);
      }

      // 2. macOS desktop session (1 screen) -> must NOT offer Ctrl+Alt+Del
      final macDesk = await makeSession(os: 'macos', app: 'desktop:');
      try {
        expect(macDesk.state.canSendCtrlAltDel, isFalse);
      } finally {
        macDesk.state.dispose();
        macDesk.tmp.deleteSync(recursive: true);
      }

      // 3. Windows single-app session -> must NOT offer Ctrl+Alt+Del
      final winApp = await makeSession(os: 'windows', app: 'notepad.exe', resident: 'user');
      try {
        expect(winApp.state.canSendCtrlAltDel, isFalse);
      } finally {
        winApp.state.dispose();
        winApp.tmp.deleteSync(recursive: true);
      }
    });

    test('inputBlockedHint maps sas sentinel to fixed Ctrl+Alt+Del refusal text', () {
      expect(inputBlockedHint('sas'), '这台电脑现在收不到 Ctrl+Alt+Del');
      expect(inputBlockedHint('elevated'), elevatedBlockedHint);
    });

    test('locked banner for resident == user has no unlock action and exact wording', () async {
      final userWin = await makeSession(os: 'windows', app: 'desktop:', resident: 'user');
      addTearDown(() {
        userWin.state.dispose();
        userWin.tmp.deleteSync(recursive: true);
      });
      userWin.port.emit(const ScreenLockedEvent(1, true));
      final banner = userWin.state.lockBanner;
      expect(banner, isNotNull);
      expect(banner!.text, '这台电脑没装系统服务，要在本机解锁');
      expect(banner.action, isEmpty);
    });

    // `resident: user` means "no system service" only on Windows; a Mac never loses unlock over it.
    test('a Mac reporting resident user keeps the normal lock banner', () async {
      final userMac = await makeSession(os: 'macos', app: 'desktop:', resident: 'user');
      addTearDown(() {
        userMac.state.dispose();
        userMac.tmp.deleteSync(recursive: true);
      });
      userMac.port.emit(const ScreenLockedEvent(1, true));
      final banner = userMac.state.lockBanner;
      expect(banner, isNotNull);
      expect(banner!.action, '输入系统密码');
      expect(userMac.state.windowsUserMode('h1'), isFalse);
    });

    for (final (os, asks) in [('macos', true), ('windows', false)]) {
      test('a locked $os host in user mode ${asks ? 'asks' : 'does not ask'} for the password', () async {
        final s = await makeSession(os: os, app: 'desktop:', resident: 'user');
        addTearDown(() {
          s.state.dispose();
          s.tmp.deleteSync(recursive: true);
        });
        final asked = <String>[];
        final sub = s.state.unlockAsks.listen(asked.add);
        addTearDown(sub.cancel);
        s.port.emit(const ScreenLockedEvent(1, true));
        await Future<void>.delayed(const Duration(milliseconds: 20));
        expect(asked, asks ? ['h1'] : isEmpty);
      });
    }

    for (final (os, opens) in [('macos', true), ('windows', false)]) {
      testWidgets('requestUnlock on a $os host in user mode ${opens ? 'opens' : 'skips'} the dialog', (tester) async {
        final s = (await tester.runAsync(() => makeSession(os: os, app: 'desktop:', resident: 'user')))!;
        addTearDown(() {
          s.state.dispose();
          s.tmp.deleteSync(recursive: true);
        });
        await tester.pumpWidget(wrap(Builder(
          builder: (context) => TextButton(
            onPressed: () => requestUnlock(context, s.state, 'h1'),
            child: const Text('go'),
          ),
        )));
        await tester.tap(find.text('go'));
        await tester.pumpAndSettle();
        expect(find.byType(UnlockDialog), opens ? findsOneWidget : findsNothing);
      });
    }
  });

  group('LocalSection Windows host rows', () {
    testWidgets('shows resident mode & display status, hides auto-lock in user mode', (tester) async {
      final tmp = Directory.systemTemp.createTempSync('win_local_section');
      Directory('${tmp.path}/local').createSync();
      addTearDown(() => tmp.deleteSync(recursive: true));

      final svc = FakeService('tok')
        ..extraStatus = {'resident': 'user'}
        ..perms = {
          'screen_recording': false,
          'accessibility': true,
          'platform': 'windows',
          'applications': true,
          'error': 'no display',
        };
      late ServiceMonitor mon;
      await tester.runAsync(() async {
        await svc.start();
        mon = ServiceMonitor(readToken: () async => 'tok', port: svc.port, retry: const Duration(milliseconds: 50));
        mon.start();
        await until(() => mon.status != null);
      });
      addTearDown(() async {
        mon.dispose();
        await tester.runAsync(svc.stop);
      });

      await tester.pumpWidget(wrap(SingleChildScrollView(
        child: LocalSection(
          platform: TargetPlatform.windows,
          monitor: mon,
          control: null,
          data: DataDir(tmp.path),
          firewallCheck: ({required port, required localAddresses, bool authorize = false}) async =>
              const FirewallReport(),
        ),
      )));
      await tester.pump();

      expect(find.text('只为我'), findsOneWidget);
      expect(find.text('这台电脑没有接显示器，画面出不来；文本终端和端口共享不受影响'), findsOneWidget);
      expect(find.byKey(const Key('auto-lock-switch')), findsNothing);
    });

    testWidgets('auto-lock wording says 这台电脑 on Windows system mode and keeps 这台 Mac on macOS',
        (tester) async {
      final tmp = Directory.systemTemp.createTempSync('win_autolock_wording');
      Directory('${tmp.path}/local').createSync();
      addTearDown(() => tmp.deleteSync(recursive: true));

      final svc = FakeService('tok')
        ..extraStatus = {'resident': 'system'}
        ..perms = {
          'screen_recording': true,
          'accessibility': true,
          'platform': 'windows',
          'applications': true,
        };
      late ServiceMonitor mon;
      await tester.runAsync(() async {
        await svc.start();
        mon = ServiceMonitor(readToken: () async => 'tok', port: svc.port, retry: const Duration(milliseconds: 50));
        mon.start();
        await until(() => mon.status != null);
      });
      addTearDown(() async {
        mon.dispose();
        await tester.runAsync(svc.stop);
      });

      await tester.pumpWidget(wrap(SingleChildScrollView(
        child: LocalSection(
          platform: TargetPlatform.windows,
          monitor: mon,
          control: null,
          data: DataDir(tmp.path),
          firewallCheck: ({required port, required localAddresses, bool authorize = false}) async =>
              const FirewallReport(),
        ),
      )));
      await tester.pump();
      expect(find.text('带系统服务'), findsOneWidget);
      expect(find.text('锁屏后，B 打开 app 时需要输入这台电脑的登录密码。'), findsOneWidget);
      expect(find.textContaining('Mac'), findsNothing);

      await tester.pumpWidget(wrap(SingleChildScrollView(
        child: LocalSection(
          platform: TargetPlatform.macOS,
          monitor: mon,
          control: null,
          data: DataDir(tmp.path),
          firewallCheck: ({required port, required localAddresses, bool authorize = false}) async =>
              const FirewallReport(),
        ),
      )));
      await tester.pump();
      expect(find.text('锁屏后，B 打开 app 时需要输入这台 Mac 的登录密码。'), findsOneWidget);
    });
  });

  group('Plan H Task 4 wording parity (Windows vs macOS)', () {
    test('voiceHotkeyLabel uses Alt/Ctrl/Win on Windows and keeps macOS/Linux byte-identical', () {
      const rightOpt = VoiceHotkey.holdModifier(61);
      const combo = VoiceHotkey.holdCombo(49, (1 << 18) | (1 << 19));
      const cmdCombo = VoiceHotkey.holdCombo(0, 1 << 20);
      expect(voiceHotkeyLabel(rightOpt), '长按 右 ⌥');
      expect(voiceHotkeyLabel(rightOpt, linux: true), '长按 右 Alt');
      expect(voiceHotkeyLabel(rightOpt, windows: true), '长按 右 Alt');
      expect(voiceHotkeyLabel(combo), '按住 ⌃⌥Space');
      expect(voiceHotkeyLabel(combo, windows: true), '按住 Ctrl+Alt+Space');
      expect(voiceHotkeyLabel(cmdCombo, linux: true), '按住 Super+A');
      expect(voiceHotkeyLabel(cmdCombo, windows: true), '按住 Win+A');
    });

    test('the 不锁屏 hint leaves out the macOS lid line for Windows peers and keeps it for macOS peers', () {
      final load = DeviceLoad.fromJson({
        'at': 1764100000,
        'headroom': 50,
        'tightest': 'cpu',
        'term': true,
        'no_lock': true,
        'no_lock_held': true,
      });
      expect(noLockHint(load, mac: false), ['一直亮着，不会自动锁屏']);
      expect(noLockHint(load, mac: true), ['一直亮着，不会自动锁屏', '合上笔记本盖子仍会睡眠']);
    });
  });
}
