// S5 (embed, term) in English (i18n spec §2.1, §4): words inside a widget come from the app's delegates, words made
// outside one follow [currentLanguage]; the commands and keys sent to the terminal stay the same in every language.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/key_bar_keys.dart';
import 'package:rapp/embed/phrases.dart';
import 'package:rapp/embed/strip_cmds.dart';
import 'package:rapp/embed/voice_button.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/term/end_term_dialog.dart';
import 'package:rapp/ui/tokens.dart';

void main() {
  tearDown(() => currentLanguageForTest = AppLanguage.zh);

  testWidgets('结束终端？ in English under the app delegates', (tester) async {
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      locale: const Locale('en'),
      supportedLocales: supportedLocales,
      localizationsDelegates: l10nDelegates,
      home: const Scaffold(body: Center(child: EndTermDialog(fg: 'vim'))),
    ));
    await tester.pumpAndSettle();
    expect(find.text('End terminal?'), findsOneWidget);
    expect(find.text('Cancel'), findsOneWidget);
    expect(find.textContaining('vim'), findsOneWidget);
    expect(find.textContaining('结束'), findsNothing);
  });

  test('words outside a widget follow the current language', () {
    currentLanguageForTest = AppLanguage.en;
    expect(voiceBlank, "Didn't catch that");
    expect(builtinCmds['new']!.label, 'New conversation');
    currentLanguageForTest = AppLanguage.zh;
    expect(voiceBlank, '没听清');
    expect(builtinCmds['new']!.label, '新对话');
  });

  test('a fresh install gets the phrases of its language; Chinese ones are as before', () {
    expect(defaultPhrasesFor(AppLanguage.en).map((p) => p.text).first, 'Continue');
    expect(defaultPhrasesFor(AppLanguage.zh).map((p) => p.text),
        ['继续', '按你推荐来', '进度', '全做完别问我', '先写方案别改代码', '跑下测试', '提交并推送']);
    for (final l in AppLanguage.values) {
      expect(defaultPhrasesFor(l), hasLength(7), reason: l.name);
    }
    currentLanguageForTest = AppLanguage.ja;
    expect(defaultPhrases, defaultPhrasesFor(AppLanguage.ja));
  });

  test('the keys sent to the terminal do not change with the language, only what a screen reader says', () {
    List<String> sent(AppLanguage l) {
      currentLanguageForTest = l;
      return [for (final k in barKeys.values) '${k.id} ${k.label} ${k.wire} ${k.code} ${k.mods}'];
    }

    String spoken(AppLanguage l) {
      currentLanguageForTest = l;
      return barKeys['enter']!.spoken;
    }

    final zh = sent(AppLanguage.zh);
    expect(sent(AppLanguage.en), zh);
    expect(sent(AppLanguage.ja), zh);
    expect(spoken(AppLanguage.zh), '回车');
    expect(spoken(AppLanguage.en), isNot('回车'));
  });
}
