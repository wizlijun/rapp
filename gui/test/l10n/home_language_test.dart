// The home screen in each language (i18n spec §3, §6): following the system (中文, then 日本語), then 设置 › 语言 picked
// by hand (English) while the system stays Japanese, and kept in gui.json.
// With RAPP_I18N_SHOTS=<dir> it also writes home-zh-system.png, home-ja-system.png and home-en-picked.png (1280×800):
//   RAPP_I18N_SHOTS=<dir> flutter test test/l10n/home_language_test.dart
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/device_os.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/side_panel.dart';
import 'package:rapp/ui/tokens.dart';

import '../connect_qr_test.dart' show fakeConnect;
import '../fakes.dart';
import '../ui/first_run_fakes.dart';
import '../ui/paper_screens.dart' show loadShotFonts;

void main() {
  final dir = Platform.environment['RAPP_I18N_SHOTS'];
  final shot = GlobalKey(debugLabel: 'i18n-home-shot');
  late PlatformCaps was;
  late Directory tmp;

  setUpAll(() async {
    if (dir == null) return;
    Directory(dir).createSync(recursive: true);
    await loadShotFonts();
  });
  setUp(() {
    was = caps;
    caps = PlatformCaps.forOs('macos');
    tmp = Directory.systemTemp.createTempSync('i18n_home');
  });
  tearDown(() {
    caps = was;
    tmp.deleteSync(recursive: true);
  });

  Future<void> flush() => Future<void>.delayed(Duration.zero);
  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 4; i++) {
      await tester.runAsync(flush);
      await tester.pump();
    }
  }

  Future<void> take(WidgetTester tester, String name) async {
    if (dir == null) return;
    final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 1);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  /// A new Mac's window: 全局设置 on the left, the overview with its first-run card (the code up) on the right; the
  /// app's locale as main.dart sets it.
  Future<MainState> home(WidgetTester tester, Locale system) async {
    const size = Size(1280, 800);
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.binding.setSurfaceSize(size);
    addTearDown(() => tester.binding.setSurfaceSize(null));
    tester.platformDispatcher.localesTestValue = [system];
    addTearDown(tester.platformDispatcher.clearLocalesTestValue);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);

    final mon = FirstRunMon()
      ..connect = fakeConnect()
      ..setStatus(const ServiceStatus(id: 'me', name: 'Studio Mac'));
    final t = FakeTransport();
    final hub = HubClient(t);
    t.emit({'event': 'hosts', 'hosts': []});
    await tester.runAsync(flush);
    // A device id, so 语言 is saved (devices/me/gui.json); without one nothing is written (R22).
    final data = DataDir(tmp.path);
    Directory(data.localDir).createSync(recursive: true);
    File('${data.localDir}/service.json').writeAsStringSync('{"id":"me"}');
    final s = MainState(hub: hub, data: data, prefs: UiPrefs(), monitor: mon, localOs: DeviceOs.macos);
    addTearDown(s.dispose);
    await tester.pumpWidget(RepaintBoundary(
      key: shot,
      child: ListenableBuilder(
        listenable: s,
        builder: (context, _) => MaterialApp(
          debugShowCheckedModeBanner: false,
          locale: appLocale(s.prefs.language),
          localeListResolutionCallback: resolveLocales,
          supportedLocales: supportedLocales,
          localizationsDelegates: l10nDelegates,
          theme: themeDataFor(RappTheme.matrix),
          home: Scaffold(
            body: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              SizedBox(width: 340, child: SidePanel(state: s, devicesTab: const SizedBox())),
              Expanded(child: Overview(state: s, monitor: mon)),
            ]),
          ),
        ),
      ),
    ));
    await settle(tester);
    expect(find.byKey(const Key('first-run-qr')), findsOneWidget);
    return s;
  }

  testWidgets('system 中文: the home screen in Chinese', (tester) async {
    await home(tester, const Locale('zh', 'CN'));
    expect(find.text('加上你的另一台设备'), findsOneWidget);
    expect(find.text('复制连接串'), findsOneWidget);
    expect(find.text('全局设置'), findsOneWidget);
    await take(tester, 'home-zh-system.png');
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('system 日本語: the home screen in Japanese', (tester) async {
    await home(tester, const Locale('ja', 'JP'));
    expect(find.text('もう 1 台のデバイスを追加'), findsOneWidget);
    expect(find.text('接続文字列をコピー'), findsOneWidget);
    expect(find.text('アプリの設定'), findsOneWidget);
    await take(tester, 'home-ja-system.png');
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('system 日本語, English picked in 语言: English, kept in gui.json', (tester) async {
    final s = await home(tester, const Locale('ja', 'JP'));
    await tester.tap(find.byKey(const Key('language-dropdown')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('English').last);
    await tester.pumpAndSettle();
    expect(s.prefs.language, AppLanguage.en);
    expect(find.text('Add your other device'), findsOneWidget);
    expect(find.text('Copy connect string'), findsOneWidget);
    expect(find.text('App settings'), findsOneWidget);
    expect(UiPrefs.load(s.data.prefsDir()!).language, AppLanguage.en, reason: 'kept for the next start');
    await take(tester, 'home-en-picked.png');

    // 跟随系统 again: Japanese, and nothing kept.
    await tester.tap(find.byKey(const Key('language-dropdown')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Same as system').last);
    await tester.pumpAndSettle();
    expect(s.prefs.language, isNull);
    expect(find.text('もう 1 台のデバイスを追加'), findsOneWidget);
    expect(File('${s.data.prefsDir()}/gui.json').readAsStringSync(), isNot(contains('"language"')));
    await tester.pumpWidget(const SizedBox());
  });
}
