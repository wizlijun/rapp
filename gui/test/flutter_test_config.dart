// Every test starts in Chinese (i18n spec §2.1): words made outside a widget (lookupXxxL10n(currentLanguage.locale))
// then match what `context.xxxWords` gives without the delegates, so the old tests that look for Chinese keep passing.
// Without this, currentLanguage follows the test runner's system language (en_US). A test of another language sets
// `currentLanguageForTest` itself or pumps the app with `l10nDelegates`.
import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/language.dart';

Future<void> testExecutable(FutureOr<void> Function() testMain) async {
  setUp(() => currentLanguageForTest = AppLanguage.zh);
  await testMain();
}
