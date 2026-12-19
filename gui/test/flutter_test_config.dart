// Old tests look for the Chinese words (i18n spec §2.1). A widget without the delegates falls back
// to Chinese by itself; words made outside a widget follow [currentLanguage], which under flutter test is the test
// machine's English. Start every test in Chinese; a test that wants English pumps l10nDelegates.
import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/language.dart';

Future<void> testExecutable(FutureOr<void> Function() testMain) async {
  setUp(() => currentLanguageForTest = AppLanguage.zh);
  await testMain();
}
