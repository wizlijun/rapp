// S2 (ui_m) words in English, through the app's delegates (i18n spec §2.1, §4): widgets read context.uiMWords, words
// made outside a widget read uiMNow; a 已结束 terminal is saved with no name and named when shown; Japanese text
// looks for a Japanese font before the Chinese one.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/ui_m/ui_m_l10n.dart';
import 'package:rapp/l10n/ui_m/ui_m_words.dart';
import 'package:rapp/ui/other_fold.dart';
import 'package:rapp/ui/session_model.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/workspace_store.dart';

Widget _app(Widget child, Locale locale) => MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      locale: locale,
      supportedLocales: supportedLocales,
      localizationsDelegates: l10nDelegates,
      home: Scaffold(body: Center(child: child)),
    );

void main() {
  tearDown(() => currentLanguageForTest = null);

  testWidgets('a widget speaks the app language: English, then Japanese', (t) async {
    final fold = OtherFold(count: 3, waiting: false, resetToken: 0, children: const [Text('x')]);
    await t.pumpWidget(_app(fold, const Locale('en')));
    expect(find.text('Others 3'), findsOneWidget);
    await t.pumpWidget(_app(fold, const Locale('ja')));
    await t.pump();
    expect(find.text('Others 3'), findsNothing);
    expect(find.text(lookupUiML10n(const Locale('ja')).otherFoldCount(3)), findsOneWidget);
  });

  test('words outside a widget: Chinese under test unless one is picked', () {
    expect(uiMNow.msEnded, '已结束');
    currentLanguageForTest = AppLanguage.en;
    expect(uiMNow.msEnded, 'Ended');
    expect(desktopWindowTitle('Study', 'Mac-mini · 屏幕 2'), 'Study · Screen 2',
        reason: 'the device names its screens in Chinese; the app says them in its language');
  });

  test("old data's 已结束 member reads as a terminal with no name", () {
    final w = Workspace.fromJson({
      'version': workspaceVersion,
      'favorites': [],
      'projects': [
        {
          'id': 'p1',
          'members': [
            {'device': '111', 'bundle': 'pty:abc', 'name': legacyEndedTermName, 'task': ''},
            {'device': '111', 'bundle': 'com.apple.Notes', 'name': 'Notes', 'task': ''},
          ],
        },
      ],
    });
    expect([for (final m in w.projects.single.members) m.app.name], ['', 'Notes']);
  });

  test('Japanese looks for a Japanese font before PingFang SC', () {
    final base = tokensFor(RappTheme.matrix).fontFallback;
    final ja = fontFallbackFor(AppLanguage.ja, base);
    expect(ja.indexOf('Hiragino Sans'), lessThan(ja.indexOf('PingFang SC')));
    expect(fontFallbackFor(AppLanguage.zh, base), base);
    expect(fontFallbackFor(AppLanguage.en, base), base);
  });
}
