import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show MethodChannel;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/android_update.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/pages/android_update_section.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/phone_shell.dart';
import 'package:rapp/phone/session_view.dart';
import 'package:rapp/phone/settings_page.dart';
import 'package:rapp/phone/sheet.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/access_setup.dart';
import 'package:rapp/ui/add_device_form.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/unlock.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/fullscreen.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../ui/main_window_test.dart' show FakeFullscreen;

void main() {
  late Directory tmp;
  late FakeTransport t;
  late MainState s;
  late PhoneNav nav;
  late FakeSessionPort port;
  var sid = 0;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    sid = 0;
    tmp = Directory.systemTemp.createTempSync('phone_shell_test');
  });
  tearDown(() {
    nav.dispose();
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Map<String, Object?> term(String id, String state) => {
        'id': 'term:pty:$id',
        'name': id,
        'command': 'zsh',
        'activity': 1,
        'unread': false,
        'fg': 'codex',
        'ps': {'state': state, 'kind': state == 'blocked' ? 'permission' : null, 'msg': 'ok?', 'since': 10, 'seq': 1},
      };

  void size(WidgetTester tester, double w, double h) {
    tester.view.physicalSize = Size(w, h);
    tester.view.devicePixelRatio = 1;
  }

  /// A pad (MainWindow) with the terminals [open] opened, [rows] listed; returns after the first frame.
  Future<void> boot(WidgetTester tester,
      {List<String> open = const [],
      List<Map<String, Object?>> rows = const [],
      Size at = const Size(1194, 834),
      Future<void> Function()? onBack,
      AndroidUpdate? update,
      FoldFullscreen? fullscreen}) async {
    size(tester, at.width, at.height);
    addTearDown(tester.view.reset);
    t = FakeTransport();
    final hub = HubClient(t);
    t.emit({'event': 'hosts', 'hosts': [{'id': 'm1', 'name': 'mini'}]});
    t.onSend = (m) {
      if (m['cmd'] == 'open') {
        t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req'], 'port': 5000 + sid, 'token': 'tk'});
      }
    };
    await tester.runAsync(flush);
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port = FakeSessionPort(), unlockStore: UnlockStore(supported: false, memory: false), termPort: FakeTermSessionPort());
    nav = PhoneNav(s, update: update);
    t.emit({'event': 'terms', 'id': 'm1', 'path': 'lan', 'terms': rows, 'hosts': []});
    await tester.runAsync(() async {
      for (final k in open) {
        s.openOrSwitch('m1', 'term:pty:$k', k);
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      }
    });
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: phoneFormSwitch(
        state: s,
        nav: nav,
        data: DataDir(tmp.path),
        onBack: onBack,
        onForm: fullscreen == null ? null : (f) => unawaited(fullscreen.formShown(f)),
        onSession: fullscreen == null ? null : (on) => unawaited(fullscreen.phoneSession(on)),
        pad: (_) => MainWindow(state: s, monitor: null, control: null, fullscreen: fullscreen ?? FakeFullscreen(), onBack: onBack, formChoice: nav.form),
      ),
    ));
    await tester.pump();
  }

  Future<void> resize(WidgetTester tester, Size to) async {
    size(tester, to.width, to.height);
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    await tester.pump();
  }

  const phoneSize = Size(390, 844), padSize = Size(1194, 834);

  // 7c: inside a phone session the status bar and home indicator hide; the home page shows them again.
  testWidgets('a phone session hides the bars, home shows them', (tester) async {
    final fake = FakeFullscreen();
    final fs = FoldFullscreen(fake);
    await fs.start(want: false, size: phoneSize);
    await boot(tester, open: ['x'], rows: [term('x', 'working')], at: phoneSize, fullscreen: fs);
    await tester.pump(const Duration(seconds: 1));
    await tester.runAsync(flush);
    nav.home();
    await tester.pump();
    await tester.runAsync(flush);
    expect(fake.on, isFalse);
    nav.enter('m1/term:pty:x');
    await tester.pump();
    await tester.runAsync(flush);
    expect(fake.on, isTrue);
    nav.home();
    await tester.pump();
    await tester.runAsync(flush);
    expect(fake.on, isFalse);
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('fold to home when something waits', (tester) async {
    await boot(tester, open: ['x'], rows: [term('x', 'working'), term('y', 'blocked')]);
    expect(s.currentKey, 'm1/term:pty:x');
    await resize(tester, phoneSize);
    expect(find.byType(HomeScreen), findsOneWidget);
    expect(find.text('刚才在：x'), findsOneWidget);
    expect(nav.now, PhoneView.home);
  });

  testWidgets('fold stays in session when nothing waits', (tester) async {
    await boot(tester, open: ['x'], rows: [term('x', 'working')]);
    await resize(tester, phoneSize);
    expect(find.byType(PhoneSessionView), findsOneWidget);
    expect(find.byType(HomeScreen), findsNothing);
    expect(nav.now, PhoneView.session);
  });

  testWidgets('unfold goes to entered', (tester) async {
    await boot(tester, open: ['x', 'y'], rows: [term('x', 'working'), term('y', 'blocked')]);
    s.select('m1/term:pty:x');
    await resize(tester, phoneSize);
    expect(find.byType(HomeScreen), findsOneWidget);
    nav.enter('m1/term:pty:y');
    await tester.pump();
    await resize(tester, padSize);
    expect(s.currentKey, 'm1/term:pty:y');
    expect(s.overview, isFalse);
    expect(find.byType(MainWindow), findsOneWidget);
    await tester.pump(const Duration(seconds: 1)); // the Pad's resize policy settles
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('unfold closes phone sheets', (tester) async {
    await boot(tester, rows: [term('y', 'blocked')]);
    await resize(tester, phoneSize);
    unawaited(showPhoneSheet(tester.element(find.byType(HomeScreen)), nav));
    await tester.pump(const Duration(milliseconds: 500));
    expect(find.text('设备'), findsOneWidget);
    await resize(tester, padSize);
    expect(find.text('设备'), findsNothing);
    expect(find.byType(MainWindow), findsOneWidget);
    await tester.pump(const Duration(seconds: 1)); // the Pad's resize policy settles
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('every phone view renders inside the shell', (tester) async {
    await boot(tester, open: ['x'], rows: [term('x', 'working')], at: phoneSize);
    expect(find.byType(PhoneSessionView), findsOneWidget);
    for (final v in [PhoneView.home, PhoneView.devices, PhoneView.settings, PhoneView.session]) {
      if (v == PhoneView.session) {
        nav.enter('m1/term:pty:x');
      } else {
        nav.open(v);
      }
      await tester.pump();
      expect(tester.takeException(), isNull, reason: '$v');
      expect(nav.now, v);
    }
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('an old phone visit does not beat where the Pad is now', (tester) async {
    await boot(tester, open: ['x', 'y', 'z'], rows: [term('x', 'working'), term('w', 'blocked')]);
    s.select('m1/term:pty:x');
    await resize(tester, phoneSize);
    nav.enter('m1/term:pty:y');
    await tester.pump();
    await resize(tester, padSize);
    expect(s.currentKey, 'm1/term:pty:y');
    s.select('m1/term:pty:z');
    await tester.pump();
    await resize(tester, phoneSize);
    await resize(tester, padSize);
    expect(s.currentKey, 'm1/term:pty:z');
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('fold from the overview, enter on the phone, unfold lands in it', (tester) async {
    await boot(tester, open: ['x', 'y'], rows: [term('x', 'working')]);
    s.toggleOverview();
    await tester.pump();
    expect(s.overview, isTrue);
    await resize(tester, phoneSize);
    expect(find.byType(HomeScreen), findsOneWidget);
    nav.enter('m1/term:pty:y');
    await tester.pump();
    await resize(tester, padSize);
    expect(s.currentKey, 'm1/term:pty:y');
    expect(s.overview, isFalse);
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('fold from the overview, unfold: the overview', (tester) async {
    await boot(tester, open: ['x'], rows: [term('x', 'working')]);
    s.toggleOverview();
    await tester.pump();
    await resize(tester, phoneSize);
    await resize(tester, padSize);
    expect(s.overview, isTrue);
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a session that ended on the phone is not landed on', (tester) async {
    await boot(tester, open: ['x'], rows: [term('x', 'working')]);
    await tester.runAsync(() async {
      s.openOrSwitch('m1', 'app', 'App');
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    final appSid = sid;
    s.toggleOverview();
    await tester.pump();
    await resize(tester, phoneSize);
    nav.enter('m1/app');
    await tester.pump();
    port.emit(ReadyEvent(appSid, 'App'));
    port.emit(ClosedEvent(appSid, 'closed'));
    await tester.runAsync(flush);
    await tester.pump();
    expect(s.entries.any((e) => e.key == 'm1/app'), isFalse);
    await resize(tester, padSize);
    expect(s.overview, isTrue);
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('an unlock ask in the phone form shows the password dialog', (tester) async {
    await boot(tester, rows: [term('y', 'blocked')], at: phoneSize);
    await tester.runAsync(() async {
      s.openOrSwitch('m1', 'app', 'App');
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    port.emit(ReadyEvent(sid, 'App'));
    port.emit(ScreenLockedEvent(sid, true));
    await tester.runAsync(flush);
    await tester.pump();
    port.emit(ScreenLockedEvent(sid, false));
    port.emit(ScreenLockedEvent(sid, true));
    await tester.runAsync(flush);
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byType(UnlockDialog), findsOneWidget);
    await tester.tap(find.text('取消'));
    await tester.pump(const Duration(milliseconds: 300));
    await tester.pumpWidget(const SizedBox());
  });

  // M1: fold and unfold close the old form's menus and dialogs, but a pending system-password ask is not dropped:
  // the dialog is there again in the new form.
  testWidgets('an open password dialog survives fold and unfold', (tester) async {
    await boot(tester, rows: [term('y', 'working')]);
    await tester.runAsync(() async {
      s.openOrSwitch('m1', 'app', 'App');
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    port.emit(ReadyEvent(sid, 'App'));
    port.emit(ScreenLockedEvent(sid, true));
    await tester.runAsync(flush);
    await tester.pump();
    port.emit(ScreenLockedEvent(sid, false));
    port.emit(ScreenLockedEvent(sid, true));
    await tester.runAsync(flush);
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byType(UnlockDialog), findsOneWidget);
    await resize(tester, phoneSize);
    await tester.runAsync(flush);
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byType(PhoneSessionView), findsOneWidget);
    expect(find.byType(UnlockDialog), findsOneWidget);
    await resize(tester, padSize);
    await tester.runAsync(flush);
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byType(MainWindow), findsOneWidget);
    expect(find.byType(UnlockDialog), findsOneWidget);
    await tester.tap(find.text('取消'));
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byType(UnlockDialog), findsNothing);
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpWidget(const SizedBox());
  });

  group('iOS without a key', () {
    late PlatformCaps was;
    setUp(() {
      was = caps;
      caps = PlatformCaps.forOs('ios');
    });
    tearDown(() => caps = was);

    testWidgets('new user lands on home with 还没有设备, and 离开 Wi-Fi 也想连？ opens the access page', (tester) async {
      await boot(tester, at: const Size(844, 390));
      t.emit({'event': 'access', 'relay': null, 'has_key': false, 'name': 'iPhone'});
      t.emit({'event': 'hosts', 'hosts': []});
      await tester.runAsync(flush);
      await tester.pump();
      expect(find.byType(AccessSetup), findsNothing);
      expect(find.byType(HomeScreen), findsOneWidget);
      expect(find.byKey(const Key('lan-start')), findsOneWidget);
      await tester.ensureVisible(find.byKey(const Key('lan-start-access')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('lan-start-access')));
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      expect(find.text('设置接入'), findsOneWidget);
      expect(find.byType(AccessSetup), findsOneWidget);
      // The inner column, not the outer Center: one column, at most 480 wide, even on a wide phone (landscape).
      final fields = find.byType(TextField);
      expect(fields, findsNWidgets(2));
      expect({for (var i = 0; i < 2; i++) tester.getTopLeft(fields.at(i)).dx}.length, 1);
      expect(tester.getSize(fields.at(0)).width, lessThanOrEqualTo(480));
      expect(tester.getSize(find.descendant(of: find.byType(AccessSetup), matching: find.byType(ConstrainedBox)).first).width, lessThanOrEqualTo(480));
      expect(tester.takeException(), isNull);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('添加设备 on 还没有设备 opens the device list with its form', (tester) async {
      await boot(tester, at: phoneSize);
      t.emit({'event': 'access', 'relay': null, 'has_key': false, 'name': 'iPhone'});
      t.emit({'event': 'hosts', 'hosts': []});
      await tester.runAsync(flush);
      await tester.pump();
      // The card stands in for home's empty device list: one 添加设备, not two.
      expect(find.text('我的设备'), findsNothing);
      await tester.tap(find.byKey(const Key('lan-start-add')));
      await tester.pump(const Duration(milliseconds: 400));
      expect(nav.now, PhoneView.devices);
      expect(find.byType(AddDeviceForm), findsOneWidget);
      expect(find.text('对方的 ID@IP'), findsOneWidget);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('a device already added: no 还没有设备 card', (tester) async {
      await boot(tester, at: phoneSize);
      t.emit({'event': 'access', 'relay': null, 'has_key': false, 'name': 'iPhone'});
      await tester.runAsync(flush);
      await tester.pump();
      expect(find.byKey(const Key('lan-start')), findsNothing);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    // The hub answered `access` before the shell came up: the shell takes it on its first frame, and the relay
    // flag (which notifies MainState's listeners) is set after that frame, not while the tree builds.
    testWidgets('known access under a listening root sets the relay after the frame', (tester) async {
      size(tester, 390, 844);
      addTearDown(tester.view.reset);
      t = FakeTransport();
      final hub = HubClient(t);
      t.emit({'event': 'access', 'relay': 'r', 'has_key': true, 'name': 'iPhone'});
      await tester.runAsync(flush);
      expect(hub.lastAccess, isNotNull);
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port = FakeSessionPort(), unlockStore: UnlockStore(supported: false, memory: false));
      nav = PhoneNav(s);
      expect(s.relaySet, isFalse);
      await tester.pumpWidget(ListenableBuilder(
        listenable: s,
        builder: (_, _) => MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          home: phoneFormSwitch(state: s, nav: nav, data: DataDir(tmp.path), pad: (_) => const SizedBox()),
        ),
      ));
      expect(tester.takeException(), isNull);
      await tester.pump();
      expect(s.relaySet, isTrue);
      expect(find.byType(AccessSetup), findsNothing);
      await tester.pumpWidget(const SizedBox());
    });
  });

  group('Android back key on the phone', () {
    testWidgets('a page goes home, home goes to the back; the app is never popped', (tester) async {
      var system = 0;
      await boot(tester, rows: [term('y', 'blocked')], onBack: () async => system++);
      await resize(tester, phoneSize);
      nav.open(PhoneView.settings);
      await tester.pump();
      expect(find.byType(SettingsPage), findsOneWidget);
      await tester.binding.handlePopRoute();
      await tester.pump();
      expect(nav.now, PhoneView.home);
      expect(system, 0);
      await tester.binding.handlePopRoute();
      await tester.pump();
      expect(nav.now, PhoneView.home);
      expect(system, 1);
      expect(find.byType(HomeScreen), findsOneWidget);
    });

    testWidgets('in a session the writing panel closes first, then home', (tester) async {
      var system = 0;
      await boot(tester, open: ['x'], rows: [term('x', 'working')], onBack: () async => system++);
      await resize(tester, phoneSize);
      expect(nav.now, PhoneView.session);
      s.currentRemote!.composer.open = true;
      await tester.pump();
      expect(s.composerOpen, isTrue);
      await tester.binding.handlePopRoute();
      await tester.pump();
      expect(s.composerOpen, isFalse);
      expect(nav.now, PhoneView.session);
      await tester.binding.handlePopRoute();
      await tester.pump();
      expect(nav.now, PhoneView.home);
      expect(system, 0);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });
  });

  group('Android updater on the phone', () {
    late AndroidUpdate update;
    setUp(() {
      update = AndroidUpdate(
        channel: AndroidChannel(const MethodChannel('test/phone-android-update')),
        cacheDir: '${tmp.path}/cache',
        stateFile: '${tmp.path}/android-update.json',
      );
    });
    tearDown(() => update.dispose());

    testWidgets('设置 has 版本与升级 and its sheet row a dot while a new version waits', (tester) async {
      const rel = AndroidRelease(version: '0.0.2', url: 'https://x/a.apk', sha256: '', size: 12345678);
      update.debugSetStatus(const AndroidUpdateStatus(AndroidUpdateState.available, current: '0.0.1', latest: rel));
      await boot(tester, rows: [term('y', 'blocked')], update: update);
      await resize(tester, phoneSize);
      unawaited(showPhoneSheet(tester.element(find.byType(HomeScreen)), nav));
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.byKey(const Key('update-dot')), findsOneWidget);
      update.debugSetStatus(const AndroidUpdateStatus(AndroidUpdateState.upToDate, current: '0.0.1'));
      await tester.pump();
      expect(find.byKey(const Key('update-dot')), findsNothing);
      Navigator.of(tester.element(find.text('设置'))).pop();
      nav.open(PhoneView.settings);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.byType(AndroidUpdateSection), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('iOS shape (no updater): no section, no dot', (tester) async {
      await boot(tester, rows: [term('y', 'blocked')]);
      await resize(tester, phoneSize);
      unawaited(showPhoneSheet(tester.element(find.byType(HomeScreen)), nav));
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.byKey(const Key('update-dot')), findsNothing);
      Navigator.of(tester.element(find.text('设置'))).pop();
      nav.open(PhoneView.settings);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.byType(AndroidUpdateSection), findsNothing);
      await tester.pumpWidget(const SizedBox());
    });
  });
  testWidgets('设置 picks what 说 does while a Host works: 现在说 by default, 排到后面 kept', (tester) async {
    await boot(tester, rows: [term('y', 'blocked')]);
    await resize(tester, phoneSize);
    nav.open(PhoneView.settings);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 500));
    expect(s.prefs.chatQueueBusy, isFalse);
    await tester.scrollUntilVisible(find.byKey(const Key('chat-busy-queue')), 200, scrollable: find.byType(Scrollable).first);
    await tester.tap(find.byKey(const Key('chat-busy-queue')));
    await tester.pump();
    expect(s.prefs.chatQueueBusy, isTrue);
    await tester.tap(find.byKey(const Key('chat-busy-say')));
    await tester.pump();
    expect(s.prefs.chatQueueBusy, isFalse);
    await tester.pumpWidget(const SizedBox());
  });

  group('manual form switch buttons', () {
    const wide = Size(844, 390);
    final padBtn = find.byKey(const Key('pad-form-button'));
    final phoneBtn = find.byKey(const Key('phone-form-button'));

    Future<void> tapAndSettle(WidgetTester tester, Finder f) async {
      await tester.tap(f);
      await tester.pump();
      await tester.pump();
    }

    testWidgets('pad button shows only on a wide phone window', (tester) async {
      await boot(tester, open: ['x'], rows: [term('x', 'working')], at: const Size(390, 844));
      nav.home();
      await tester.pump();
      expect(padBtn, findsNothing);
      await resize(tester, wide);
      expect(padBtn, findsOneWidget);
      nav.enter('m1/term:pty:x');
      await tester.pump();
      expect(padBtn, findsOneWidget);
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('pad button opens the pad, phone button comes back', (tester) async {
      await boot(tester, open: ['x'], rows: [term('x', 'working')], at: wide);
      nav.home();
      await tester.pump();
      await tapAndSettle(tester, padBtn);
      expect(find.byType(MainWindow), findsOneWidget);
      expect(s.overview, isTrue);
      expect(phoneBtn, findsOneWidget);
      await tapAndSettle(tester, phoneBtn);
      expect(find.byType(MainWindow), findsNothing);
      expect(find.byType(HomeScreen), findsOneWidget);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('pad button from a session opens its window', (tester) async {
      await boot(tester, open: ['x', 'y'], rows: [term('x', 'working'), term('y', 'working')], at: wide);
      nav.enter('m1/term:pty:x');
      await tester.pump();
      await tapAndSettle(tester, padBtn);
      expect(find.byType(MainWindow), findsOneWidget);
      expect(s.overview, isFalse);
      expect(s.currentKey, 'm1/term:pty:x');
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('pad button from home after a visit goes to the overview', (tester) async {
      await boot(tester, open: ['x', 'y'], rows: [term('x', 'working'), term('y', 'working')], at: wide);
      nav.enter('m1/term:pty:y');
      await tester.pump();
      nav.home();
      await tester.pump();
      await tapAndSettle(tester, padBtn);
      expect(s.overview, isTrue);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('back to phone after the session ended lands home', (tester) async {
      await boot(tester, open: ['x'], rows: [term('x', 'working')], at: wide);
      nav.enter('m1/term:pty:x');
      await tester.pump();
      await tapAndSettle(tester, padBtn);
      expect(find.byType(MainWindow), findsOneWidget);
      port.emit(ClosedEvent(s.currentRemote!.sid, 'closed')); // X ends under the Pad
      await tester.pump();
      expect(s.entries.any((e) => e.key == 'm1/term:pty:x'), isFalse, reason: 'X is really gone');
      await tapAndSettle(tester, phoneBtn);
      expect(tester.takeException(), isNull);
      expect(nav.now, PhoneView.home);
      expect(find.byType(MainWindow), findsNothing);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('phone button closes pad menus', (tester) async {
      await boot(tester, open: ['x'], rows: [term('x', 'working')], at: wide);
      await tapAndSettle(tester, padBtn);
      expect(find.byType(MainWindow), findsOneWidget);
      // A modal route covers the buttons, so the swap is asked the way the button asks it.
      unawaited(showDialog<void>(context: tester.element(find.byType(MainWindow)), builder: (_) => const AlertDialog(title: Text('菜单在'))));
      await tester.pump(const Duration(milliseconds: 300));
      expect(find.text('菜单在'), findsOneWidget);
      nav.form.wantPhone();
      await tester.pump();
      await tester.pump();
      expect(find.text('菜单在'), findsNothing);
      expect(find.byType(MainWindow), findsNothing);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('no form buttons on a natural pad', (tester) async {
      for (final z in const [Size(1194, 834), Size(673, 841), Size(600, 800)]) {
        await boot(tester, rows: [term('x', 'working')], at: z);
        expect(phoneBtn, findsNothing, reason: '$z');
        expect(padBtn, findsNothing, reason: '$z');
        await tester.pump(const Duration(seconds: 1));
        await tester.pumpWidget(const SizedBox());
        nav.dispose();
        s.dispose();
      }
      nav = PhoneNav(s = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort(), unlockStore: UnlockStore(supported: false, memory: false), termPort: FakeTermSessionPort()));
    });

    testWidgets('fullscreen follows the manual pad', (tester) async {
      final fake = FakeFullscreen();
      final fs = FoldFullscreen(fake);
      await fs.start(want: true, size: wide);
      expect(fake.on, isFalse);
      await boot(tester, open: ['x'], rows: [term('x', 'working')], at: wide, fullscreen: fs);
      await tapAndSettle(tester, padBtn);
      expect(fake.on, isTrue);
      await tapAndSettle(tester, phoneBtn);
      // Back in the phone form, inside the session: its bars stay hidden (7c, 2026-12-04); the home page shows them.
      expect(nav.now, PhoneView.session);
      expect(fake.on, isTrue);
      nav.home();
      await tester.pump();
      await tester.pump();
      expect(fake.on, isFalse);
      await tapAndSettle(tester, padBtn);
      expect(fake.on, isTrue);
      await resize(tester, const Size(390, 844)); // natural phone again: the pad goes away
      expect(fake.on, nav.now == PhoneView.session, reason: 'bars hidden only inside a phone session');
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });

    testWidgets('drafts survive a manual swap', (tester) async {
      await boot(tester, open: ['x'], rows: [term('x', 'working')], at: wide);
      nav.enter('m1/term:pty:x');
      await tester.pump();
      await tapAndSettle(tester, padBtn);
      s.currentRemote!.composer.draft = '半句话';
      final before = t.sent.length;
      await tapAndSettle(tester, phoneBtn);
      expect(s.currentRemote!.composer.draft, '半句话');
      expect(t.sent.skip(before).where((m) => m['cmd'] == 'resize'), isEmpty);
      await tester.pump(const Duration(seconds: 1));
      await tester.pumpWidget(const SizedBox());
    });
  });
}
