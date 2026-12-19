// Old tests look for the Chinese words (i18n spec §2.1: without delegates the app falls back to Chinese). Words made
// outside a widget (`lookupXxxL10n(currentLanguage.locale)`) follow [currentLanguage], which under flutter test is the
// test's system language (en-US); pin it to Chinese so those tests read the same words as before. A test that wants
// another language sets `currentLanguageForTest` itself (and the app's delegates for words inside widgets).
//
// flutter test uses the nearest flutter_test_config.dart above a test file: this one covers every test under test/.
import 'dart:async';

import 'package:rapp/l10n/language.dart';

Future<void> testExecutable(FutureOr<void> Function() testMain) async {
  currentLanguageForTest = AppLanguage.zh;
  await testMain();
}
