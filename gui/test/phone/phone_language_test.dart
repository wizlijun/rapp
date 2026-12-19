// The phone in English and Japanese (i18n S6): the home screen with something waiting for you, a waiting permission
// card with its buttons, and 设置. Each is checked for the language's words from phone_*.arb, and in English for no
// Chinese left in what is on screen (the test's own data is English).
// With RAPP_I18N_SHOTS=<dir> it also writes phone-{home,needs,settings}-{en,ja}.png there (390×844 at 2×):
//   RAPP_I18N_SHOTS=<dir> flutter test test/phone/phone_language_test.dart
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/common/common_l10n.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/phone/phone_l10n.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/settings_page.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../ui/paper_screens.dart' show loadShotFonts;

/// Any Han character: none should be left on an English screen.
final _han = RegExp(r'[\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff]');

/// Chinese seen on an English screen that comes from code outside the phone's slice (lib/phone, layout, view,
/// canvas): printed by the test, not failed on. Each entry is the exact text, with where it comes from.
const _outsideSlice = <String>{
  '中文', '日本語 (Beta)', // 设置 › 语言: each language in its own name (lib/l10n/language.dart AppLanguage.menuName), on purpose
  '本机', // lib/ui/main_state.dart deviceName's fallback, in lib/pages/ios_local_section.dart
  '接入点', '未设置', '本机名', '数据用量', '版本', '屏幕常亮', '有会话时屏幕不自动熄灭', '设置接入', // lib/pages/ios_local_section.dart
  '超过多大先问', '点开终端里的文件，要下载的比这大就先问你', // lib/ui/ask_over_row.dart
  '取到本机的文件 · 0 B', '清空', // lib/files/from_list.dart
  '语音识别', '暂不可用', '本机没有可用的中文语音识别', // lib/ui/voice_engine_row.dart
  '放行', // lib/pages/trust_page.dart TrustSettingsRow
};

void main() {
  final dir = Platform.environment['RAPP_I18N_SHOTS'];
  final dump = Platform.environment['RAPP_I18N_DUMP'] != null;
  final shot = GlobalKey(debugLabel: 'phone-language-shot');
  late PlatformCaps was;
  late Directory tmp;
  late FakeTransport t;
  late MainState s;
  late PhoneNav nav;
  var sid = 0;

  setUpAll(() async {
    // The model marks read the tier table, as in the app (else every mark is a question mark).
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    if (dir == null) return;
    Directory(dir).createSync(recursive: true);
    await loadShotFonts();
  });
  setUp(() {
    sid = 0;
    was = caps;
    caps = PlatformCaps.forOs('ios');
    tmp = Directory.systemTemp.createTempSync('phone_language');
  });
  tearDown(() {
    caps = was;
    tmp.deleteSync(recursive: true);
  });

  Future<void> flush() async {
    for (var i = 0; i < 6; i++) {
      await Future<void>.delayed(Duration.zero);
    }
  }

  /// Fixed steps, not pumpAndSettle: the lamps and the working line keep moving.
  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 3; i++) {
      await tester.runAsync(flush);
      await tester.pump(const Duration(milliseconds: 400));
    }
  }

  Future<void> take(WidgetTester tester, String name) async {
    if (dir == null) return;
    final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 2);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  int now() => DateTime.now().millisecondsSinceEpoch ~/ 1000;

  Map<String, Object?> term(String id, String name, String fg, String state,
          {String? kind, String msg = '', int ago = 120, bool unread = false, String? model}) =>
      {
        'id': 'term:pty:$id', 'name': name, 'title': name, 'command': fg, 'fg': fg, 'panes': 1, 'attached': 0,
        'activity': now() - ago, 'dead': false, 'unread': unread, 'shell': false, 'reply': true,
        'ps': {'state': state, 'kind': ?kind, 'msg': msg, 'since': now() - ago, 'seq': 1},
        if (model != null) 'ai': {'prog': fg, 'model': model},
      };

  /// The phone at 390×844 in [lang]: [page] built from the state, the device Studio Mac (m1) listing [rows]; [reply]:
  /// the device answers without a view, so a waiting card has its buttons.
  Future<void> boot(WidgetTester tester, AppLanguage lang, Widget Function() page,
      {List<Map<String, Object?>> rows = const [], bool reply = false}) async {
    currentLanguageForTest = lang;
    const size = Size(390, 844);
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.binding.setSurfaceSize(size);
    addTearDown(() => tester.binding.setSurfaceSize(null));
    tester.platformDispatcher.localesTestValue = [lang.locale];
    addTearDown(tester.platformDispatcher.clearLocalesTestValue);

    t = FakeTransport();
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'Studio Mac'},
      ],
    });
    await tester.runAsync(flush);
    s = MainState(
        hub: HubClient(t),
        data: DataDir(tmp.path),
        prefs: UiPrefs()..language = lang,
        port: FakeSessionPort());
    nav = PhoneNav(s);
    addTearDown(() {
      nav.dispose();
      s.dispose();
    });
    s.openDemo = () {};
    t.onSend = (m) {
      if (m['cmd'] == 'apps') {
        // Online, and on the needs-you screen able to answer without a view.
        t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': [], 'os': 'macos', 'capabilities': {'reply': reply}});
      } else if (m['cmd'] == 'open') {
        t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req']});
      } else if (m['req'] is int) {
        t.emit({'event': 'error', 'req': m['req'], 'error': 'not in this test'});
      }
    };
    if (reply) {
      s.probes['m1'] = DeviceProbe(Lamp.active, 'online', apps: const AppList('m1', 'lan', [], capabilities: {'reply': true}));
    }
    // Unmount before the state goes, also when a test fails.
    addTearDown(() => tester.pumpWidget(const SizedBox()));
    await tester.pumpWidget(RepaintBoundary(
      key: shot,
      child: MaterialApp(
        debugShowCheckedModeBanner: false,
        locale: lang.locale,
        supportedLocales: supportedLocales,
        localizationsDelegates: l10nDelegates,
        theme: themeDataFor(RappTheme.matrix, textSize: 15, platform: TargetPlatform.iOS),
        builder: (context, child) => paperScope(context, RappTheme.matrix, child!),
        home: Scaffold(body: SafeArea(child: page())),
      ),
    ));
    if (rows.isNotEmpty) {
      t.emit({'event': 'terms', 'id': 'm1', 'path': 'lan', 'hosts': [], 'terms': rows});
    }
    await settle(tester);
    expect(tester.takeException(), isNull);
  }

  /// Every string drawn on screen: each RichText's (a Text builds one).
  List<String> shown(WidgetTester tester) => [
        for (final w in tester.widgetList<RichText>(find.byType(RichText)))
          if (w.text.toPlainText().trim().isNotEmpty) w.text.toPlainText(),
      ];

  /// In English nothing on screen is Chinese, but what [_outsideSlice] lists (printed, for the report).
  void noChinese(WidgetTester tester, AppLanguage lang, String screen) {
    final texts = shown(tester);
    if (dump) debugPrint('--- $screen ${lang.name}:\n${texts.join('\n')}');
    if (lang != AppLanguage.en) {
      for (final s in texts) {
        if (_outsideSlice.contains(s) && s != '中文' && s != '日本語 (Beta)') debugPrint('Chinese from outside the phone slice on ${lang.name} $screen: $s');
      }
      return;
    }
    final han = [for (final s in texts) if (_han.hasMatch(s)) s];
    for (final s in han) {
      if (_outsideSlice.contains(s) && s != '中文' && s != '日本語 (Beta)') debugPrint('Chinese from outside the phone slice on en $screen: $s');
    }
    expect([for (final s in han) if (!_outsideSlice.contains(s)) s], isEmpty, reason: 'Chinese on the English $screen');
  }

  /// No phone word left in Chinese: nothing shown is a zh ARB value that differs from this language's.
  void noZhWords(WidgetTester tester, AppLanguage lang, PhoneL10n w, PhoneL10n zh, String screen) {
    final pairs = <(String, String)>[
      (zh.homeNothingWaiting, w.homeNothingWaiting),
      (zh.homeWhatPermission, w.homeWhatPermission),
      (zh.homeWhatQuestion, w.homeWhatQuestion),
      (zh.homeMyDevices, w.homeMyDevices),
      (zh.homeWorkingHeading, w.homeWorkingHeading),
      (zh.homeDoneUnseenHeading, w.homeDoneUnseenHeading),
      (zh.settingsComponents, w.settingsComponents),
      (zh.settingsLicenses, w.settingsLicenses),
      (zh.settingsThemeNote, w.settingsThemeNote),
    ];
    final texts = shown(tester);
    for (final (z, mine) in pairs) {
      if (z == mine) continue;
      expect(texts.where((s) => s == z), isEmpty, reason: '"$z" left in Chinese on the ${lang.name} $screen');
    }
  }

  for (final lang in [AppLanguage.en, AppLanguage.ja]) {
    final w = lookupPhoneL10n(lang.locale);
    final common = lookupCommonL10n(lang.locale);
    final zh = lookupPhoneL10n(const Locale('zh'));

    group(lang.name, () {
      testWidgets('home: what waits for you, what works, what is done', (tester) async {
        await boot(tester, lang, () => HomeScreen(state: s, nav: nav), rows: [
          term('p1', 'Fix CI', 'codex', 'blocked', kind: 'question', msg: 'Rerun it first, or fix it now?', ago: 90, model: 'gpt-6.2-sol'),
          term('p2', 'Site copy', 'claude', 'blocked', kind: 'permission', msg: 'Edit website/index.html?', ago: 40, model: 'claude-opus-5-5'),
          term('p3', 'Review login', 'claude', 'working', ago: 1200),
          term('p4', 'Read API docs', 'codex', 'working', ago: 600),
          term('p5', 'Rename files', 'opencode', 'done', ago: 200, unread: true, model: 'deepseek/deepseek-v4.1-flash'),
        ]);
        noChinese(tester, lang, 'home');
        // Two asks and one done not looked at yet.
        expect(find.text(w.homeWaitingCount(3)), findsOneWidget);
        expect(find.text(w.homeBusy(2)), findsNothing, reason: 'the busy count is on one line with the done count');
        expect(find.textContaining(w.homeBusy(2)), findsOneWidget);
        expect(find.textContaining(w.homeWhatQuestion), findsOneWidget);
        expect(find.textContaining(w.homeWhatPermission), findsOneWidget);
        if (lang == AppLanguage.en) {
          expect(find.text('3 waiting for you'), findsOneWidget);
          expect(find.text('Take a look'), findsOneWidget);
        } else {
          expect(find.text('3 件が対応待ち'), findsOneWidget);
        }
        noZhWords(tester, lang, w, zh, 'home');
        await take(tester, 'phone-home-${lang.name}.png');
        await tester.pumpWidget(const SizedBox());
      });

      testWidgets('needs you: a waiting permission card with its buttons', (tester) async {
        await boot(tester, lang, () => HomeScreen(state: s, nav: nav), reply: true, rows: [
          {
            ...term('p1', 'Run the tests', 'claude', 'blocked', kind: 'permission', ago: 40, model: 'claude-sonnet-5-5'),
            'ps': {'state': 'blocked', 'app': 'claude-code', 'kind': 'permission', 'msg': 'approve Bash: cargo test', 'since': now() - 40, 'seq': 7},
          },
        ]);
        noChinese(tester, lang, 'needs');
        expect(find.text(w.homeWaitingCount(1)), findsOneWidget);
        expect(find.textContaining(w.homeWhatPermission), findsOneWidget);
        expect(find.text(common.deny), findsOneWidget);
        expect(find.text(w.replyAllow), findsOneWidget);
        if (lang == AppLanguage.en) {
          expect(find.text('Deny'), findsOneWidget);
          expect(find.text('Allow'), findsOneWidget);
          expect(find.text('Wants to run tests'), findsOneWidget);
        }
        noZhWords(tester, lang, w, zh, 'needs');
        await take(tester, 'phone-needs-${lang.name}.png');
        await tester.pumpWidget(const SizedBox());
      });

      testWidgets('设置: themes, language, the sections, licenses', (tester) async {
        await boot(tester, lang, () => SettingsPage(state: s, nav: nav));
        noChinese(tester, lang, 'settings');
        expect(find.text(common.settings), findsWidgets);
        expect(find.text(common.language), findsOneWidget);
        expect(find.text('English'), findsOneWidget);
        expect(find.text('日本語 (Beta)'), findsOneWidget);
        await take(tester, 'phone-settings-${lang.name}.png');
        // The rest of the page, below the first screen.
        await tester.dragUntilVisible(find.byKey(const Key('licenses-settings')), find.byType(Scrollable).first, const Offset(0, -300));
        await settle(tester);
        expect(find.text(w.settingsLicenses), findsOneWidget);
        if (lang == AppLanguage.en) expect(find.text('Open source licenses'), findsOneWidget);
        noChinese(tester, lang, 'settings (scrolled)');
        noZhWords(tester, lang, w, zh, 'settings');
        await tester.pumpWidget(const SizedBox());
      });
    });
  }
}
