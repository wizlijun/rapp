// Slice S1 (gui/lib/ui/[a-l]*.dart) in English and Japanese (i18n spec §2.1, §4): words made outside a widget follow
// the app's language ([currentLanguage]); widgets under l10nDelegates speak the app's locale. The old tests keep
// looking for the Chinese (flutter_test_config.dart starts every test in 中文).
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/words.dart';
import 'package:rapp/ui/card_quit.dart' show confirmQuit;
import 'package:rapp/ui/components_page.dart' show componentsTitle;
import 'package:rapp/ui/host_settings_page.dart' show HostTab, hostSetUpWord;
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/lifecycle.dart' show connectionFailureHint;
import 'package:rapp/ui/tokens.dart' show RappTheme, themeDataFor;

final _han = RegExp(r'\p{Script=Han}', unicode: true);

void main() {
  tearDown(() => currentLanguageForTest = AppLanguage.zh);

  test('outside a widget the words follow the app language', () {
    currentLanguageForTest = AppLanguage.en;
    expect(hostSetUpWord, 'Set up Host');
    expect(lampWord(Lamp.active), 'Active');
    expect(componentsTitle('Studio', unnamed: false), 'Components on Studio');
    expect(componentsTitle('Studio', unnamed: true), 'Components on this device');
    final hint = connectionFailureHint('relay unreachable: timed out', peerPort: 22028);
    expect(hint, isNotEmpty);
    expect(_han.hasMatch(hint), isFalse, reason: hint);

    currentLanguageForTest = AppLanguage.ja;
    expect(hostSetUpWord, 'ホストを設定');

    currentLanguageForTest = AppLanguage.zh;
    expect(hostSetUpWord, '设置 Host');
    expect(componentsTitle('本机'), '本机的组件');
    expect(componentsTitle('Studio'), 'Studio 的组件');
  });

  Future<void> pump(WidgetTester tester, Locale locale, Widget Function(BuildContext) child) => tester.pumpWidget(
        MaterialApp(
          localizationsDelegates: l10nDelegates,
          supportedLocales: supportedLocales,
          locale: locale,
          theme: themeDataFor(RappTheme.matrix),
          home: Scaffold(body: Builder(builder: child)),
        ),
      );

  testWidgets('a widget under l10nDelegates speaks English', (tester) async {
    await pump(tester, const Locale('en'), (c) => Column(children: [
          Text(HostTab.profile.label(c.uiAWords)),
          TextButton(onPressed: () => confirmQuit(c, 'q'), child: const Text('ask')),
        ]));
    await tester.tap(find.text('ask'));
    await tester.pumpAndSettle();
    expect(find.text('Profile'), findsOneWidget);
    expect(find.text('Quit'), findsOneWidget);
    expect(find.text('Cancel'), findsOneWidget);
    expect(find.text('档案'), findsNothing);
  });

  testWidgets('and Japanese', (tester) async {
    await pump(tester, const Locale('ja'), (c) => Text(HostTab.profile.label(c.uiAWords)));
    expect(find.text('プロフィール'), findsOneWidget);
  });
}
