// The root slice's words made outside a widget (the tray menu, models, errors from a channel): in the language the app
// shows now ([currentLanguage]). Widgets read `context.rootWords` instead.
//
// Under `flutter test` they are Chinese unless a test picks a language with [rootLanguageForTest]: the same as
// `context.rootWords` without delegates, so an old test that looks for the Chinese words keeps passing.
import 'dart:io' show Platform;

import 'package:flutter/foundation.dart';

import '../language.dart';
import 'root_l10n.dart';

/// The language [rootNow] speaks in a test; null: Chinese.
@visibleForTesting
AppLanguage? rootLanguageForTest;

final bool _underTest = Platform.environment.containsKey('FLUTTER_TEST');

/// The root words in the language the app shows now. A getter: read it each time, never keep the words, so they follow
/// a change of language.
RootL10n get rootNow =>
    lookupRootL10n((rootLanguageForTest ?? (_underTest ? AppLanguage.zh : currentLanguage)).locale);
