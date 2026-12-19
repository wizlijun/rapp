// The native side hears the app's language on rapp/language (i18n spec §2.2): once at launch and once per change.
import 'dart:ui' show Locale;

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/language.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final told = <Object?>[];
  setUp(() {
    told.clear();
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(
        const MethodChannel('rapp/language'), (call) async {
      told.add('${call.method} ${call.arguments}');
      return null;
    });
  });
  tearDown(() => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
      .setMockMethodCallHandler(const MethodChannel('rapp/language'), null));

  test('a picked language is told once, a change again', () async {
    noteLanguage(AppLanguage.ja);
    noteLanguage(AppLanguage.ja);
    await pumpEventQueue();
    expect(told, ['setLanguage ja']);
    noteLanguage(AppLanguage.en);
    await pumpEventQueue();
    expect(told, ['setLanguage ja', 'setLanguage en']);
  });

  test('跟随系统: the system language the MaterialApp resolves is told', () async {
    resolveLocales(const [Locale('zh', 'CN')], supportedLocales);
    await pumpEventQueue();
    expect(told, ['setLanguage zh']);
  });

  test('no handler (the Windows shell): nothing is thrown', () async {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(const MethodChannel('rapp/language'), null);
    noteLanguage(AppLanguage.ja);
    await pumpEventQueue();
    expect(currentLanguage, AppLanguage.ja);
  });
}
