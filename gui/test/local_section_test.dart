import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pages/local_section.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/state/device_names.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/linux_firewall.dart';

import 'package:rapp/connect_qr.dart' show QrShown, qrHint, qrShownFor;
import 'package:window_manager/window_manager.dart' show WindowListener;

import 'connect_qr_test.dart' show fakeConnect, readShownQr;
import 'service_client_test.dart' show FakeService, until;
import 'device_names_test.dart' show FakeLink;
import 'ui/helpers.dart';
import 'ui/platform_helpers.dart';

void main() {
  late Directory tmp;
  late FakeService svc;
  late ServiceMonitor m;
  late List<String> copied;
  late String clipboardText;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('rapp-local-id');
    Directory('${tmp.path}/local').createSync();
    copied = [];
    clipboardText = '';
  });

  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> pump(WidgetTester tester,
      {TargetPlatform platform = TargetPlatform.windows, DeviceNames? names, int consoleUsers = 1}) async {
    await tester.binding.setSurfaceSize(const Size(900, 1600));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied.add((call.arguments as Map)['text'] as String);
      if (call.method == 'Clipboard.getData') return <String, dynamic>{'text': clipboardText};
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await tester.runAsync(() async {
      await svc.start();
      m = ServiceMonitor(readToken: () async => 'tok', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
    });
    addTearDown(() async {
      m.dispose();
      await tester.runAsync(svc.stop);
    });
    await tester.pumpWidget(wrap(SingleChildScrollView(
      child: LocalSection(platform: platform, monitor: m, control: null, data: DataDir(tmp.path), names: names,
        consoleUsers: () async => consoleUsers,
        firewallCheck: ({required port, required localAddresses, bool authorize = false}) async => const FirewallReport()),
    )));
    await tester.pump();
  }

  testWidgets('the password is hidden until revealed, and its length is not shown', (tester) async {
    svc = FakeService('tok');
    await pump(tester);
    expect(find.text('ab12cd34'), findsNothing);
    expect(find.text(passwordMask), findsOneWidget);

    await tester.tap(find.byKey(const Key('password-reveal')));
    await tester.pump();
    expect(find.text('ab12cd34'), findsOneWidget);

    await tester.tap(find.byKey(const Key('password-reveal')));
    await tester.pump();
    expect(find.text('ab12cd34'), findsNothing);
  });

  testWidgets('the password copies without being shown', (tester) async {
    svc = FakeService('tok');
    await pump(tester);
    await tester.tap(find.byKey(const Key('copy-password')));
    await tester.pump();
    expect(copied, ['ab12cd34']);
    expect(find.text('ab12cd34'), findsNothing);
    expect(find.text('已复制密码'), findsOneWidget);
  });

  Future<void> tapConnect(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('copy-connect')));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 100)));
    await tester.pump();
  }

  testWidgets('复制连接串 copies the string the service writes and says what it is worth', (tester) async {
    svc = FakeService('tok')..replies['connect'] = {'ok': true, 'text': 'rapp-connect:abc'};
    await pump(tester);
    await tapConnect(tester);
    expect(copied, ['rapp-connect:abc']);
    expect(find.text('已复制连接串。它等同于密码，只发给本人'), findsOneWidget);
    expect(find.textContaining('rapp-connect:'), findsNothing);
  });

  testWidgets('复制连接串 with an older service asks for its upgrade and copies nothing', (tester) async {
    svc = FakeService('tok')..replies['connect'] = {'ok': false, 'error': 'unknown cmd'};
    await pump(tester);
    await tapConnect(tester);
    expect(copied, isEmpty);
    expect(find.text('先升级本机的 rApp 服务'), findsOneWidget);
  });

  group('二维码 on the ID row (SF-261213-18)', () {
    final text = fakeConnect();

    Future<void> tapQr(WidgetTester tester) async {
      await tester.tap(find.byKey(const Key('show-qr')));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 100)));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 400)); // the dialog's fade
    }

    for (final platform in [TargetPlatform.macOS, TargetPlatform.windows]) {
      testWidgets('$platform: nothing until pressed; pressed, the code reads as the copied string, the hint under it',
          (tester) async {
        svc = FakeService('tok')
          ..replies['connect'] = {'ok': true, 'text': text}
          ..perms = {'screen_recording': true, 'accessibility': true}; // no permission guide over the page on macOS
        await pump(tester, platform: platform);
        expect(find.byKey(const Key('show-qr')), findsOneWidget);
        expect(find.byKey(const Key('connect-qr')), findsNothing);
        expect(svc.received.where((c) => c['cmd'] == 'connect'), isEmpty);

        await tapConnect(tester);
        expect(copied, [text]);

        await tapQr(tester);
        expect(find.byKey(const Key('connect-qr')), findsOneWidget);
        expect(find.text(qrHint), findsOneWidget);
        expect(qrHint, '用另一台设备的 rApp 扫一下就能加上。它等同于密码，别让别人拍到');
        expect(await readShownQr(tester), copied.single);
        expect(find.textContaining('rapp-connect:'), findsNothing); // a picture, never the words

        await tester.tap(find.byKey(const Key('connect-qr-close')));
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('connect-qr')), findsNothing);
      });
    }

    testWidgets('folds by itself after 60 s', (tester) async {
      svc = FakeService('tok')..replies['connect'] = {'ok': true, 'text': text};
      await pump(tester);
      await tapQr(tester);
      expect(find.byKey(const Key('connect-qr')), findsOneWidget);
      await tester.pump(qrShownFor - const Duration(seconds: 2));
      expect(find.byKey(const Key('connect-qr')), findsOneWidget);
      await tester.pump(const Duration(seconds: 3));
      await tester.pumpAndSettle();
      expect(qrShownFor, const Duration(seconds: 60));
      expect(find.byKey(const Key('connect-qr')), findsNothing);
    });

    testWidgets('folds at once when the app goes inactive (another window, the lock screen), and stays folded',
        (tester) async {
      svc = FakeService('tok')..replies['connect'] = {'ok': true, 'text': text};
      await pump(tester);
      await tapQr(tester);
      expect(find.byKey(const Key('connect-qr')), findsOneWidget);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('connect-qr')), findsNothing);
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('connect-qr')), findsNothing); // coming back does not bring it back
    });

    // The system always passes inactive on the way to these, and draws no frame while hidden; each one alone also
    // folds the code, told to the dialog directly.
    for (final state in [AppLifecycleState.hidden, AppLifecycleState.paused, AppLifecycleState.detached]) {
      testWidgets('folds at once on $state on its own', (tester) async {
        svc = FakeService('tok')..replies['connect'] = {'ok': true, 'text': text};
        await pump(tester);
        await tapQr(tester);
        final dialog = tester.state(find.byType(QrShown)) as WidgetsBindingObserver;
        dialog.didChangeAppLifecycleState(state);
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('connect-qr')), findsNothing);
      });
    }

    testWidgets('folds when the window loses focus or is minimized', (tester) async {
      svc = FakeService('tok')..replies['connect'] = {'ok': true, 'text': text};
      await pump(tester);
      for (final away in [(WindowListener w) => w.onWindowBlur(), (WindowListener w) => w.onWindowMinimize()]) {
        await tapQr(tester);
        away(tester.state(find.byType(QrShown)) as WindowListener);
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('connect-qr')), findsNothing);
      }
    });

    testWidgets('an older service: asks for its upgrade and shows no code', (tester) async {
      svc = FakeService('tok')..replies['connect'] = {'ok': false, 'error': 'unknown cmd'};
      await pump(tester);
      await tapQr(tester);
      expect(find.byKey(const Key('connect-qr')), findsNothing);
      expect(find.text('先升级本机的 rApp 服务'), findsOneWidget);
    });
  });

  testWidgets('修改密码 says the connected devices are disconnected', (tester) async {
    svc = FakeService('tok');
    await pump(tester);
    await tester.tap(find.byKey(const Key('edit-password')));
    await tester.pumpAndSettle();
    expect(find.text('改了以后，连着这台电脑的设备都会断开，要输新密码才能再连。'), findsOneWidget);
  });

  testWidgets('a password saved without clearing the list is not reported as a failure', (tester) async {
    svc = FakeService('tok')
      ..replies['set_password'] = {
        'ok': false,
        'error': 'password saved, but the list of logged-in devices could not be cleared on disk',
      };
    await pump(tester);
    await tester.tap(find.byKey(const Key('edit-password')));
    await tester.pumpAndSettle();
    await tester.enterText(find.widgetWithText(TextField, '新密码'), 'newpw123');
    await tester.tap(find.text('保存'));
    await tester.runAsync(() => until(() => svc.received.any((c) => c['cmd'] == 'set_password')));
    // The reply, then the status read that follows it.
    for (var i = 0; i < 20 && find.text('新密码已生效，但已登录设备的记录没清掉').evaluate().isEmpty; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
    expect(find.text('新密码已生效，但已登录设备的记录没清掉'), findsOneWidget);
    expect(find.textContaining('失败'), findsNothing);
  });

  testWidgets('an unreadable logged-in list shows a warning under 密码', (tester) async {
    svc = FakeService('tok')..extraStatus = {'paired_unreadable': true};
    await pump(tester);
    expect(find.text('已登录设备的记录读不出来，暂时只凭密钥放行'), findsOneWidget);
  });

  testWidgets('a readable logged-in list shows no warning', (tester) async {
    svc = FakeService('tok');
    await pump(tester);
    expect(find.text('已登录设备的记录读不出来，暂时只凭密钥放行'), findsNothing);
  });

  group('system checks (macOS system service)', () {
    const filevault = 'FileVault 开着：重启后要先在这台 Mac 上解锁磁盘，远程连不上';
    const daemon = '后台服务没在运行：到 系统设置 → 通用 → 登录项 里打开 rApp';
    const data = '数据放的位置开机后读不到：没登录时连不上这台 Mac';
    const power = '停电后不会自动开机：可以在 系统设置 → 能源 里打开';
    const all = [filevault, daemon, data, power];
    Map<String, Object> checks({bool fv = false, bool d = true, bool dr = true, bool ar = true}) => {
          'resident': 'system',
          'system_checks': {'filevault': fv, 'daemon': d, 'data_readable': dr, 'autorestart': ar},
        };

    testWidgets('all good: no lines', (tester) async {
      svc = FakeService('tok')..extraStatus = checks();
      await pump(tester, platform: TargetPlatform.macOS);
      for (final t in all) {
        expect(find.text(t), findsNothing, reason: t);
      }
    });

    testWidgets('only the bad ones show', (tester) async {
      svc = FakeService('tok')..extraStatus = checks(fv: true, ar: false);
      await pump(tester, platform: TargetPlatform.macOS);
      expect(find.text(filevault), findsOneWidget);
      expect(find.text(power), findsOneWidget);
      expect(find.text(daemon), findsNothing);
      expect(find.text(data), findsNothing);
    });

    testWidgets('data root unreadable shows its line', (tester) async {
      svc = FakeService('tok')..extraStatus = checks(dr: false);
      await pump(tester, platform: TargetPlatform.macOS);
      expect(find.text(data), findsOneWidget);
      expect(find.text(daemon), findsNothing);
    });

    testWidgets('no owner yet: no data root line', (tester) async {
      final c = checks(dr: false);
      (c['system_checks'] as Map<String, Object>)['owner'] = false;
      svc = FakeService('tok')..extraStatus = c;
      await pump(tester, platform: TargetPlatform.macOS);
      expect(find.text(data), findsNothing);
      expect(find.text(daemon), findsNothing);
    });

    testWidgets('daemon down: its line only, the data root is unknown then', (tester) async {
      svc = FakeService('tok')..extraStatus = checks(d: false, dr: false);
      await pump(tester, platform: TargetPlatform.macOS);
      expect(find.text(daemon), findsOneWidget);
      expect(find.text(data), findsNothing);
    });

    testWidgets('no system_checks in the status: no lines', (tester) async {
      svc = FakeService('tok')..extraStatus = {'resident': 'system'};
      await pump(tester, platform: TargetPlatform.macOS);
      for (final t in all) {
        expect(find.text(t), findsNothing, reason: t);
      }
    });
  });

  group('多个账户同时登录的提醒 (multi-account phase 2)', () {
    test('who: distinct users on console', () {
      expect(
          consoleUserCount('bruce    console  Dec  4 08:00\nb        console  Dec  4 09:00\n'
              'bruce    ttys001  Dec  4 08:01\nbruce    console  Dec  4 10:00\n'),
          2);
      expect(consoleUserCount('bruce    console  Dec  4 08:00\nbruce    ttys001  Dec  4 08:01\n'), 1);
      expect(consoleUserCount(''), 0);
    });

    testWidgets('macOS, two accounts: the line shows', (tester) async {
      svc = FakeService('tok');
      await pump(tester, platform: TargetPlatform.macOS, consoleUsers: 2);
      await tester.pump();
      expect(find.text(multiAccountNotice), findsOneWidget);
    });

    for (final (n, what) in [(1, 'one account'), (0, 'who unreadable')]) {
      testWidgets('macOS, $what: no line', (tester) async {
        svc = FakeService('tok');
        await pump(tester, platform: TargetPlatform.macOS, consoleUsers: n);
        await tester.pump();
        expect(find.text(multiAccountNotice), findsNothing);
      });
    }

    testWidgets('off macOS: no line even with two accounts', (tester) async {
      svc = FakeService('tok');
      await pump(tester, platform: TargetPlatform.linux, consoleUsers: 2);
      await tester.pump();
      expect(find.text(multiAccountNotice), findsNothing);
    });
  });

  testWidgets('the bare ID has a copy button', (tester) async {
    svc = FakeService('tok');
    await pump(tester);
    expect(find.text('123456789'), findsOneWidget);
    await tester.tap(find.byKey(const Key('copy-id-0')));
    await tester.pump();
    expect(copied, ['123456789']);
    expect(find.text('已复制 ID'), findsOneWidget);
  });

  testWidgets('macOS: a moved port shows after the bare ID', (tester) async {
    // Another account's rApp has 22028 on this Mac (multi-account design §3.5).
    svc = FakeService('tok')..extraStatus = {'port': 22030, 'relay_addr': 'vps:22026', 'has_key': true};
    await pump(tester, platform: TargetPlatform.macOS);
    expect(find.text('123456789:22030'), findsOneWidget);
    expect(find.text('123456789'), findsNothing);
  });

  testWidgets('macOS: the default port is not shown', (tester) async {
    svc = FakeService('tok')..extraStatus = {'port': 22028};
    await pump(tester, platform: TargetPlatform.macOS);
    expect(find.text('123456789'), findsOneWidget);
  });

  testWidgets('off macOS the bare ID has no port', (tester) async {
    svc = FakeService('tok')..extraStatus = {'port': 22030};
    await pump(tester, platform: TargetPlatform.windows);
    expect(find.text('123456789'), findsOneWidget);
    expect(find.text('123456789:22030'), findsNothing);
  });

  testWidgets('relay row shows address and state', (tester) async {
    svc = FakeService('tok')..extraStatus = {'relay_addr': 'vps:22026', 'relay': 'connected', 'has_key': true};
    await pump(tester);
    expect(find.text('中继'), findsOneWidget);
    expect(find.text('vps:22026'), findsOneWidget);
    expect(find.text('已连接'), findsOneWidget);
    expect(find.byKey(const Key('edit-relay')), findsOneWidget);
  });

  testWidgets('relay states read in words', (tester) async {
    svc = FakeService('tok')..extraStatus = {'relay_addr': 'vps:22026', 'relay': 'error', 'relay_error': 'relay unreachable: x'};
    await pump(tester);
    expect(find.textContaining('出错：中继连不上'), findsOneWidget);
  });

  testWidgets('connecting after a failure shows why', (tester) async {
    svc = FakeService('tok')
      ..extraStatus = {'relay_addr': 'vps:22026', 'has_key': true, 'relay': 'connecting', 'relay_error': 'limit'};
    await pump(tester);
    expect(find.text('连接中：超出中继的限制，稍后再试'), findsOneWidget);
  });

  testWidgets('connecting the first time reads 连接中', (tester) async {
    svc = FakeService('tok')..extraStatus = {'relay_addr': 'vps:22026', 'has_key': true, 'relay': 'connecting'};
    await pump(tester);
    expect(find.text('连接中'), findsOneWidget);
  });

  testWidgets('no relay set reads 未设置', (tester) async {
    svc = FakeService('tok');
    await pump(tester);
    expect(find.text('未设置'), findsWidgets);
    expect(find.byKey(const Key('edit-relay')), findsOneWidget);
  });

  testWidgets('key is masked until shown', (tester) async {
    svc = FakeService('tok')..extraStatus = {'relay_addr': 'vps:22026', 'relay': 'connected', 'has_key': true};
    await pump(tester);
    expect(find.text('KEY-TEXT-123'), findsNothing);
    expect(find.text('••••••'), findsOneWidget);
    await tester.tap(find.text('显示'));
    await tester.runAsync(() => until(() => svc.received.any((c) => c['cmd'] == 'show_key')));
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.text('KEY-TEXT-123'), findsOneWidget);
    expect(find.byKey(const Key('copy-key')), findsOneWidget);
  });

  testWidgets('editing relay calls set_relay', (tester) async {
    svc = FakeService('tok');
    await pump(tester);
    await tester.tap(find.byKey(const Key('edit-relay')));
    await tester.pumpAndSettle();
    await tester.enterText(find.widgetWithText(TextField, '接入点'), 'vps:22026');
    await tester.enterText(find.widgetWithText(TextField, 'key'), 'K1');
    await tester.tap(find.text('保存'));
    await tester.runAsync(() => until(() => svc.received.any((c) => c['cmd'] == 'set_relay')));
    await tester.pumpAndSettle();
    expect(svc.received.lastWhere((c) => c['cmd'] == 'set_relay'),
        {'cmd': 'set_relay', 'relay': 'vps:22026', 'key': 'K1'});
  });

  testWidgets('paste buttons fill relay address and key from clipboard', (tester) async {
    svc = FakeService('tok');
    await pump(tester);
    await tester.tap(find.byKey(const Key('edit-relay')));
    await tester.pumpAndSettle();
    clipboardText = 'relay.example:22026';
    await tester.tap(find.byKey(const Key('paste-relay-addr')));
    await tester.pumpAndSettle();
    clipboardText = 'SECRET-KEY-99';
    await tester.tap(find.byKey(const Key('paste-relay-key')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('保存'));
    await tester.runAsync(() => until(() => svc.received.any((c) => c['cmd'] == 'set_relay')));
    await tester.pumpAndSettle();
    expect(svc.received.lastWhere((c) => c['cmd'] == 'set_relay'),
        {'cmd': 'set_relay', 'relay': 'relay.example:22026', 'key': 'SECRET-KEY-99'});
  });

  testWidgets('editing only the address keeps the key', (tester) async {
    svc = FakeService('tok')..extraStatus = {'relay_addr': 'vps:22026', 'relay': 'connected', 'has_key': true};
    await pump(tester);
    await tester.tap(find.byKey(const Key('edit-relay')));
    await tester.runAsync(() => until(() => svc.received.any((c) => c['cmd'] == 'show_key')));
    await tester.pumpAndSettle();
    await tester.enterText(find.widgetWithText(TextField, '接入点'), 'vps2:22026');
    await tester.tap(find.text('保存'));
    await tester.runAsync(() => until(() => svc.received.any((c) => c['cmd'] == 'set_relay')));
    await tester.pumpAndSettle();
    expect(svc.received.lastWhere((c) => c['cmd'] == 'set_relay'),
        {'cmd': 'set_relay', 'relay': 'vps2:22026', 'key': 'KEY-TEXT-123'});
  });

  testWidgets('bad key error is shown', (tester) async {
    svc = FakeService('tok')..replies['set_relay'] = {'ok': false, 'error': 'bad key'};
    await pump(tester);
    await tester.tap(find.byKey(const Key('edit-relay')));
    await tester.pumpAndSettle();
    await tester.enterText(find.widgetWithText(TextField, '接入点'), 'vps:22026');
    await tester.enterText(find.widgetWithText(TextField, 'key'), 'bad');
    await tester.tap(find.text('保存'));
    await tester.runAsync(() => until(() => svc.received.any((c) => c['cmd'] == 'set_relay')));
    for (var i = 0; i < 50 && find.text('key 不对').evaluate().isEmpty; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pump();
    }
    await tester.pumpAndSettle();
    expect(find.text('key 不对'), findsOneWidget);
    expect(find.byType(AlertDialog), findsOneWidget);
  });

  group('key changed', () {
    const changed = {'relay_addr': 'vps:22026', 'relay': 'error', 'relay_error': 'key changed', 'has_key': true};

    testWidgets('shows the warning, the explanation and the button', (tester) async {
      svc = FakeService('tok')..extraStatus = changed;
      await pump(tester);
      expect(find.text('⚠ 安全变更：中继换了 key'), findsOneWidget);
      expect(find.text('这台设备已经和中继断开。请向管理中继的人要新 key，再输入。'), findsOneWidget);
      expect(find.byKey(const Key('enter-new-key')), findsOneWidget);
      expect(tester.widget(find.byKey(const Key('enter-new-key'))), isA<RappButton>());
      expect(find.text('输入新 key'), findsOneWidget);
    });

    testWidgets('a malformed new key is refused in plain words', (tester) async {
      svc = FakeService('tok')
        ..extraStatus = changed
        ..replies['set_relay'] = {'ok': false, 'error': 'bad key'};
      await pump(tester);
      await tester.tap(find.byKey(const Key('enter-new-key')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byType(TextField), 'not-a-key');
      await tester.tap(find.text('保存'));
      await tester.runAsync(() => until(() => svc.received.any((c) => c['cmd'] == 'set_relay')));
      await tester.pumpAndSettle();
      expect(find.widgetWithText(AlertDialog, 'key 不对'), findsOneWidget);
      expect(find.textContaining('失败：'), findsNothing);
    });

    testWidgets('saving calls set_relay with the old address and the trimmed key; a wrong one reads 新 key 不对',
        (tester) async {
      svc = FakeService('tok')..extraStatus = changed;
      await pump(tester);
      await tester.tap(find.byKey(const Key('enter-new-key')));
      await tester.pumpAndSettle();
      expect(find.widgetWithText(AlertDialog, '输入新 key'), findsOneWidget);
      expect(tester.widgetList<TextField>(find.byType(TextField)).length, 1);
      await tester.enterText(find.byType(TextField), '  NEWKEY\n');
      // set_relay refreshes the status; the relay rejects the new key too.
      svc.extraStatus = {...changed, 'relay_error': 'bad key'};
      await tester.tap(find.text('保存'));
      await tester.runAsync(() => until(() => svc.received.any((c) => c['cmd'] == 'set_relay')));
      // The refresh after it reads the status, then the labels: the dialog closes once both are back.
      bool refreshed() => svc.received.skipWhile((c) => c['cmd'] != 'set_relay').any((c) => c['cmd'] == 'labels');
      for (var i = 0; i < 50 && !refreshed(); i++) {
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pump();
      }
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 100)));
      await tester.pumpAndSettle();
      expect(svc.received.lastWhere((c) => c['cmd'] == 'set_relay'),
          {'cmd': 'set_relay', 'relay': 'vps:22026', 'key': 'NEWKEY'});
      expect(find.byType(AlertDialog), findsNothing);

      await tester.pump();
      expect(find.text('出错：新 key 不对'), findsOneWidget);
      expect(find.text('⚠ 安全变更：中继换了 key'), findsNothing);
      expect(find.byKey(const Key('enter-new-key')), findsOneWidget);
    });

    testWidgets('bad key without entering a new one keeps the old text and shows the button', (tester) async {
      svc = FakeService('tok')..extraStatus = {...changed, 'relay_error': 'bad key'};
      await pump(tester);
      expect(find.text('出错：key 不对'), findsOneWidget);
      expect(find.text('出错：新 key 不对'), findsNothing);
      expect(find.byKey(const Key('enter-new-key')), findsOneWidget);
    });

    testWidgets('no relay: no prompt and no button', (tester) async {
      svc = FakeService('tok');
      await pump(tester);
      expect(find.text('⚠ 安全变更：中继换了 key'), findsNothing);
      expect(find.byKey(const Key('enter-new-key')), findsNothing);
    });
  });

  for (final (p, min) in [(TargetPlatform.macOS, 40.0), (TargetPlatform.iOS, 48.0)]) {
    testWidgets('the LAN fold is at least $min tall on $p', (tester) async {
      await onPlatform(p, () async {
        svc = FakeService('tok')
          ..extraStatus = {'relay_addr': 'vps:22026', 'has_key': true}
          ..lanIds = ['123456789@192.168.1.5'];
        await pump(tester); // the theme's platform sets the height; a Mac LocalSection would open its permission dialog
        final fold = find.byKey(const Key('lan-fold'));
        expect(tester.getSize(fold).height, greaterThanOrEqualTo(min));
        final r = tester.getRect(fold);
        await tester.tapAt(r.topLeft + const Offset(2, 2)); // the edge of the hit area
        await tester.pump();
        expect(find.text('▾ 局域网地址（1 个）'), findsOneWidget);
      });
    });
  }

  testWidgets('with a relay the bare ID comes first and LAN IDs fold', (tester) async {
    svc = FakeService('tok')
      ..extraStatus = {'relay_addr': 'vps:22026', 'has_key': true}
      ..lanIds = ['123456789@192.168.1.5', '123456789@10.0.0.7'];
    await pump(tester);
    await tester.tap(find.byKey(const Key('copy-id-0')));
    await tester.pump();
    expect(copied, ['123456789']);
    expect(find.text('▸ 局域网地址（2 个）'), findsOneWidget);
    expect(find.text('123456789@192.168.1.5'), findsNothing);

    await tester.tap(find.byKey(const Key('lan-fold')));
    await tester.pump();
    expect(find.text('▾ 局域网地址（2 个）'), findsOneWidget);
    expect(find.text('123456789@192.168.1.5'), findsOneWidget);
    expect(find.text('123456789@10.0.0.7'), findsOneWidget);
    await tester.tap(find.byKey(const Key('copy-lan-1')));
    await tester.pump();
    expect(copied.last, '123456789@10.0.0.7');

    // Leaving the page and coming back: folded again.
    await tester.pumpWidget(wrap(const SizedBox()));
    await tester.pumpWidget(wrap(SingleChildScrollView(
      child: LocalSection(platform: TargetPlatform.windows, monitor: m, control: null, data: DataDir(tmp.path)),
    )));
    await tester.pump();
    expect(find.text('▸ 局域网地址（2 个）'), findsOneWidget);
    expect(find.text('123456789@192.168.1.5'), findsNothing);
  });

  testWidgets('with a relay and no LAN address there is no fold row', (tester) async {
    svc = FakeService('tok')..extraStatus = {'relay_addr': 'vps:22026', 'has_key': true};
    await pump(tester);
    expect(find.byKey(const Key('lan-fold')), findsNothing);
    await tester.tap(find.byKey(const Key('copy-id-0')));
    await tester.pump();
    expect(copied, ['123456789']);
  });

  testWidgets('every LAN ID has its own copy button', (tester) async {
    svc = FakeService('tok')
      ..lanIds = ['123456789@192.168.1.5', '123456789@10.0.0.7'];
    await pump(tester);
    expect(find.text('123456789@192.168.1.5'), findsOneWidget);
    expect(find.text('123456789@10.0.0.7'), findsOneWidget);
    await tester.tap(find.byKey(const Key('copy-id-1')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('copy-id-0')));
    await tester.pump();
    expect(copied, ['123456789@10.0.0.7', '123456789@192.168.1.5']);
  });

  const label = '远程 app 都关闭后自动锁屏';
  const note = '锁屏后，B 打开 app 时需要输入这台 Mac 的登录密码。';

  testWidgets('the auto-lock row is bounded to 320 wide', (tester) async {
    svc = FakeService('tok');
    await pump(tester, platform: TargetPlatform.macOS);
    expect(tester.getSize(find.byType(RappSwitchRow)).width, lessThanOrEqualTo(320));
  });

  testWidgets('the auto-lock switch shows on macOS, reflects the status and sends set_auto_lock', (tester) async {
    svc = FakeService('tok');
    svc.extraStatus = {'auto_lock': true};
    await pump(tester, platform: TargetPlatform.macOS);
    expect(find.text(label), findsOneWidget);
    expect(find.text(note), findsOneWidget);
    expect(tester.widget<Switch>(find.byKey(const Key('auto-lock-switch'))).value, isTrue);
    await tester.runAsync(() async {
      tester.widget<Switch>(find.byKey(const Key('auto-lock-switch'))).onChanged!(false);
      await until(() => svc.received.any((r) => r['cmd'] == 'set_auto_lock'));
    });
    expect(svc.received.where((r) => r['cmd'] == 'set_auto_lock'), [
      {'cmd': 'set_auto_lock', 'on': false},
    ]);
  });

  testWidgets('auto_lock_row_says_no_lock_is_on', (tester) async {
    const said = '「不锁屏」开着，暂不自动锁屏';
    svc = FakeService('tok');
    svc.extraStatus = {'auto_lock': true, 'no_lock': true, 'no_lock_held': true};
    await pump(tester, platform: TargetPlatform.macOS);
    expect(find.text(said), findsOneWidget);
    final t = RappTokens.of(tester.element(find.text(said)));
    expect(tester.widget<Text>(find.text(said)).style!.color, t.muted);
    // Under the switch's row; the switch itself is as it was.
    expect(tester.getTopLeft(find.text(said)).dy, greaterThanOrEqualTo(tester.getBottomLeft(find.text(label)).dy));
    expect(tester.widget<Switch>(find.byKey(const Key('auto-lock-switch'))).value, isTrue);
  });

  testWidgets('no no_lock note while it is off', (tester) async {
    svc = FakeService('tok');
    svc.extraStatus = {'auto_lock': true, 'no_lock': false};
    await pump(tester, platform: TargetPlatform.macOS);
    expect(find.text(label), findsOneWidget);
    expect(find.text('「不锁屏」开着，暂不自动锁屏'), findsNothing);
  });

  group('有活在跑时不睡 (awake spec §2.3)', () {
    const awake = '有活在跑时不睡';
    const awakeNote = '终端在跑或在等你时，这台电脑不会自己睡着。合上盖子、电量低时照常睡。';

    testWidgets('the switch shows the status and sends set_awake', (tester) async {
      svc = FakeService('tok');
      svc.extraStatus = {'awake': true, 'awake_held': false, 'awake_busy': 0};
      await pump(tester, platform: TargetPlatform.macOS);
      expect(find.text(awake), findsOneWidget);
      expect(find.text(awakeNote), findsOneWidget);
      expect(tester.widget<Switch>(find.byKey(const Key('awake-switch'))).value, isTrue);
      await tester.runAsync(() async {
        tester.widget<Switch>(find.byKey(const Key('awake-switch'))).onChanged!(false);
        await until(() => svc.received.any((r) => r['cmd'] == 'set_awake'));
      });
      expect(svc.received.where((r) => r['cmd'] == 'set_awake'), [
        {'cmd': 'set_awake', 'on': false},
      ]);
    });

    for (final (status, said) in [
      ({'awake': true, 'awake_held': true, 'awake_busy': 2}, '2 个终端在干活，这台电脑先不睡'),
      ({'awake': true, 'awake_held': true, 'awake_busy': 0}, '终端刚闲下来，约 2 分钟后就能睡了'),
      ({'awake': true, 'awake_held': false, 'awake_busy': 1, 'awake_failing': true}, '没能让这台电脑保持唤醒，它可能照常睡着。'),
    ]) {
      testWidgets('it says: $said', (tester) async {
        svc = FakeService('tok');
        svc.extraStatus = status;
        await pump(tester, platform: TargetPlatform.macOS);
        expect(find.text(said), findsOneWidget);
        expect(find.text(awakeNote), findsOneWidget, reason: 'the note stays');
      });
    }

    testWidgets('off: the switch is off and nothing is said held, on Windows too', (tester) async {
      svc = FakeService('tok');
      svc.extraStatus = {'awake': false, 'awake_held': false, 'awake_busy': 3};
      await pump(tester, platform: TargetPlatform.windows);
      expect(tester.widget<Switch>(find.byKey(const Key('awake-switch'))).value, isFalse);
      expect(find.textContaining('个终端在干活'), findsNothing);
    });

    testWidgets('an old service that says no awake: no row', (tester) async {
      svc = FakeService('tok');
      await pump(tester, platform: TargetPlatform.linux);
      expect(find.text(awake), findsNothing);
    });
  });

  testWidgets('the auto-lock switch shows on Linux too, now that Linux can host', (tester) async {
    svc = FakeService('tok')
      ..extraStatus = {'capabilities': {'desktop': true, 'terminal': true, 'ports': true, 'applications': false}};
    await pump(tester, platform: TargetPlatform.linux);
    expect(find.text(label), findsOneWidget);
    expect(find.text('本机支持桌面共享、端口分享和文本终端；暂不支持单应用共享。'), findsOneWidget);
    expect(find.textContaining('暂不支持应用和桌面画面被控'), findsNothing);
  });

  testWidgets('the auto-lock switch is absent where no session can be hosted', (tester) async {
    svc = FakeService('tok');
    await pump(tester, platform: TargetPlatform.windows);
    expect(find.text(label), findsNothing);
  });

  group('rename (device-name spec §6.1)', () {
    late DeviceNames names;
    late FakeLink link;

    setUp(() {
      names = DeviceNames(localDir: '${tmp.path}/local', selfId: '123456789', putSelf: false);
      link = FakeLink()..setUp();
    });

    IconButton entry(WidgetTester tester) => tester.widget<IconButton>(find.byKey(const Key('edit-name')));

    /// Real time for the service's socket, frames for the page, until [done].
    Future<void> settle(WidgetTester tester, bool Function() done) async {
      for (var i = 0; i < 50 && !done(); i++) {
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
        await tester.pump();
      }
    }

    Future<void> rename(WidgetTester tester, String typed) async {
      await tester.tap(find.byKey(const Key('edit-name')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('name-field')), typed);
      await tester.tap(find.text('保存'));
      await tester.pump();
    }

    testWidgets('without the center the entry is grey and says why', (tester) async {
      svc = FakeService('tok');
      await pump(tester, names: names);
      expect(find.text('bruce-mac'), findsOneWidget);
      expect(entry(tester).onPressed, isNull);
      expect(find.text('没连上中心服务'), findsOneWidget);
    });

    testWidgets('an old center: grey, upgrade it', (tester) async {
      svc = FakeService('tok');
      await tester.runAsync(() => names.attach(FakeLink(hasDevices: false)..setUp()));
      await pump(tester, names: names);
      expect(entry(tester).onPressed, isNull);
      expect(find.text('中心服务版本太旧，升级后才能改名'), findsOneWidget);
    });

    testWidgets('greys out again when the center drops', (tester) async {
      svc = FakeService('tok');
      await tester.runAsync(() => names.attach(link));
      await pump(tester, names: names);
      expect(entry(tester).onPressed, isNotNull);
      expect(find.text('没连上中心服务'), findsNothing);
      names.detach();
      await tester.pump();
      expect(entry(tester).onPressed, isNull);
      expect(find.text('没连上中心服务'), findsOneWidget);
    });

    testWidgets('a bad name is told in the box and nothing is sent', (tester) async {
      svc = FakeService('tok');
      await tester.runAsync(() => names.attach(link));
      await pump(tester, names: names);
      await rename(tester, '   ');
      expect(find.text('名字要 1–64 个字，不能有换行'), findsOneWidget);
      expect(link.puts, isEmpty);
      expect(svc.received.where((c) => c['cmd'] == 'set_name'), isEmpty);
    });

    testWidgets('the center refuses: this computer is not renamed', (tester) async {
      svc = FakeService('tok');
      link.putStatus = 503;
      await tester.runAsync(() => names.attach(link));
      await pump(tester, names: names);
      await rename(tester, '书房');
      await settle(tester, () => find.text('没改成，稍后再试').evaluate().isNotEmpty);
      expect(find.text('没改成，稍后再试'), findsOneWidget);
      expect(link.puts.single.$2, '书房');
      expect(svc.received.where((c) => c['cmd'] == 'set_name'), isEmpty);
    });

    testWidgets('the center takes it: then the service is renamed', (tester) async {
      svc = FakeService('tok');
      await tester.runAsync(() => names.attach(link));
      await pump(tester, names: names);
      await rename(tester, '  书房 ');
      await settle(tester, () => svc.received.any((c) => c['cmd'] == 'set_name'));
      expect((link.puts.single.$1, link.puts.single.$2), ('123456789', '书房'));
      expect(svc.received.where((c) => c['cmd'] == 'set_name').single, {'cmd': 'set_name', 'name': '书房'});
      expect(find.text('没改成，稍后再试'), findsNothing);
    });

    testWidgets('a service without set_name: upgrade it', (tester) async {
      svc = FakeService('tok')..replies['set_name'] = {'ok': false, 'error': 'unknown cmd'};
      await tester.runAsync(() => names.attach(link));
      await pump(tester, names: names);
      await rename(tester, '书房');
      await settle(tester, () => find.text('先升级本机的 rApp 服务').evaluate().isNotEmpty);
      expect(find.text('先升级本机的 rApp 服务'), findsOneWidget);
    });
  });

  testWidgets('a changed device number is told until 知道了, which removes the note', (tester) async {
    final f = File('${tmp.path}/local/id-changed.json')
      ..writeAsStringSync('{"from":"111111111","to":"222222222","at":1,"n":1}');
    svc = FakeService('tok');
    await pump(tester);
    const said = '设备号和别的设备重复，已换成新的 222222222。之前添加过这台的设备要重新添加。';
    expect(find.text(said), findsOneWidget);
    expect(find.text('重新打开 app 后生效'), findsNothing);
    await tester.tap(find.text('知道了'));
    await tester.pump();
    expect(f.existsSync(), isFalse);
    expect(find.text(said), findsNothing);
  });

  testWidgets('no note without id-changed.json', (tester) async {
    svc = FakeService('tok');
    await pump(tester);
    expect(find.text('知道了'), findsNothing);
  });
}
