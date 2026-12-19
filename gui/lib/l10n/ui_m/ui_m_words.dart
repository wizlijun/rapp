// ui_m's words outside a widget (MainState's notices and names, words made before a context exists): i18n spec §2.1.
// Widgets read `context.uiMWords` instead, so a change of language rebuilds them.
//
// Under `flutter test` these are Chinese unless a test picks a language ([uiMLanguageForTest]), the same as
// `context.uiMWords` without delegates: old tests that look for the Chinese words keep passing.
import 'dart:io' show Platform;

import 'package:flutter/foundation.dart';

import '../language.dart';
import 'ui_m_l10n.dart';

/// ui_m's words in the app's language ([currentLanguage]).
UiML10n get uiMNow => lookupUiML10n((_forTest ?? (_underTest ? AppLanguage.zh : currentLanguage)).locale);

final bool _underTest = Platform.environment.containsKey('FLUTTER_TEST');
AppLanguage? _forTest;

/// The language of [uiMNow] in a test; null goes back to Chinese.
@visibleForTesting
set uiMLanguageForTest(AppLanguage? l) => _forTest = l;
