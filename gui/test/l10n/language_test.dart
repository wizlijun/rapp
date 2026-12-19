// The language rule (i18n spec §3): the system's first language until one is picked in 设置, then the picked one,
// per device in gui.json.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/common/common_l10n.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/service/service_words.dart';
import 'package:rapp/l10n/words.dart';
import 'package:rapp/service_client.dart' show ServiceException;
import 'package:rapp/ui/prefs.dart';

void main() {
  test('设置 › 语言: 日本語 says it is a beta, the same in every language; English and 中文 do not', () {
    for (final l in AppLanguage.values) {
      final words = lookupCommonL10n(l.locale);
      expect([for (final (_, label) in languageChoices(words)) label],
          [words.languageSystem, 'English', '中文', '日本語 (Beta)'], reason: l.name);
    }
    expect([for (final l in AppLanguage.values) if (l.beta) l], [AppLanguage.ja]);
  });

  group('languageOfSystem', () {
    test('zh… is Chinese, ja… Japanese, the rest English', () {
      expect(languageOfSystem(const [Locale('zh', 'CN')]), AppLanguage.zh);
      expect(languageOfSystem(const [Locale.fromSubtags(languageCode: 'zh', scriptCode: 'Hant', countryCode: 'TW')]),
          AppLanguage.zh);
      expect(languageOfSystem(const [Locale('ja', 'JP')]), AppLanguage.ja);
      expect(languageOfSystem(const [Locale('en', 'US')]), AppLanguage.en);
      expect(languageOfSystem(const [Locale('fr', 'FR')]), AppLanguage.en);
      expect(languageOfSystem(const [Locale('de'), Locale('ja')]), AppLanguage.en, reason: 'only the first one counts');
      expect(languageOfSystem(const []), AppLanguage.en);
    });

    test('a picked language wins over the system', () {
      expect(pickLanguage(AppLanguage.en, const [Locale('ja')]), AppLanguage.en);
      expect(pickLanguage(null, const [Locale('ja')]), AppLanguage.ja);
    });
  });

  group('gui.json', () {
    late Directory dir;
    setUp(() => dir = Directory.systemTemp.createTempSync('lang_prefs'));
    tearDown(() => dir.deleteSync(recursive: true));

    test('missing means follow the system; a picked one comes back', () {
      expect(UiPrefs.load(dir.path).language, isNull);
      UiPrefs(language: AppLanguage.ja).save(dir.path);
      expect(File('${dir.path}/gui.json').readAsStringSync(), contains('"language":"ja"'));
      expect(UiPrefs.load(dir.path).language, AppLanguage.ja);
    });

    test('跟随系统 writes nothing; an unknown value reads as the system', () {
      UiPrefs().save(dir.path);
      expect(File('${dir.path}/gui.json').readAsStringSync(), isNot(contains('"language"')));
      File('${dir.path}/gui.json').writeAsStringSync('{"language":"fr"}');
      expect(UiPrefs.load(dir.path).language, isNull);
    });
  });

  group('the app', () {
    Widget app(AppLanguage? saved) => MaterialApp(
          locale: appLocale(saved),
          localeListResolutionCallback: resolveLocales,
          supportedLocales: supportedLocales,
          localizationsDelegates: l10nDelegates,
          home: Builder(builder: (context) => Text(context.uiAWords.firstRunAddDevice)),
        );

    for (final (system, saved, shows) in [
      (const Locale('ja', 'JP'), null, 'もう 1 台のデバイスを追加'),
      (const Locale('zh', 'CN'), null, '加上你的另一台设备'),
      (const Locale('fr', 'FR'), null, 'Add your other device'),
      (const Locale('ja', 'JP'), AppLanguage.en, 'Add your other device'),
      (const Locale('en', 'US'), AppLanguage.zh, '加上你的另一台设备'),
    ]) {
      testWidgets('system $system, picked ${saved?.name ?? '-'}: $shows', (tester) async {
        tester.platformDispatcher.localesTestValue = [system];
        addTearDown(tester.platformDispatcher.clearLocalesTestValue);
        await tester.pumpWidget(app(saved));
        expect(find.text(shows), findsOneWidget);
        expect(currentLanguage, saved ?? languageOfSystem([system]));
      });
    }

    testWidgets('following the system, a change of the system language shows at once', (tester) async {
      tester.platformDispatcher.localesTestValue = const [Locale('zh')];
      addTearDown(tester.platformDispatcher.clearLocalesTestValue);
      await tester.pumpWidget(app(null));
      expect(find.text('加上你的另一台设备'), findsOneWidget);
      tester.platformDispatcher.localesTestValue = const [Locale('ja')];
      await tester.pumpAndSettle();
      expect(find.text('もう 1 台のデバイスを追加'), findsOneWidget);
    });

    testWidgets('without the delegates (a bare test app) the words are Chinese', (tester) async {
      await tester.pumpWidget(MaterialApp(home: Builder(builder: (context) => Text(context.uiAWords.firstRunAddDevice))));
      expect(find.text('加上你的另一台设备'), findsOneWidget);
    });
  });

  group('the service\'s failures', () {
    Future<String> say(WidgetTester tester, AppLanguage l, ServiceException e) async {
      late String got;
      await tester.pumpWidget(MaterialApp(
        locale: l.locale,
        supportedLocales: supportedLocales,
        localizationsDelegates: l10nDelegates,
        home: Builder(builder: (context) {
          got = serviceFailure(context, e);
          return const SizedBox();
        }),
      ));
      return got;
    }

    testWidgets('a known code in the app\'s language, an unknown one in the service\'s words', (tester) async {
      expect(await say(tester, AppLanguage.en, ServiceException('正在忙，请稍后再试', code: 'busy')),
          'Busy right now. Try again in a moment.');
      expect(await say(tester, AppLanguage.zh, ServiceException('正在忙，请稍后再试', code: 'busy')), '正在忙，请稍后再试');
      expect(await say(tester, AppLanguage.en, ServiceException('新版还没下载好', code: 'not_ready')), '新版还没下载好');
      expect(await say(tester, AppLanguage.ja, ServiceException('x')), 'x');
    });
  });
}
