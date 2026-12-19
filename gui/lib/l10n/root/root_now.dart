// The root slice's words made outside a widget (the tray menu, models, errors from a channel): in the language the app
// shows now ([currentLanguage]). Widgets read `context.rootWords` instead.
//
// Under `flutter test`, gui/test/flutter_test_config.dart pins [currentLanguage] to Chinese before each test, so an old
// test that looks for the Chinese words keeps passing; a test picks another language with `currentLanguageForTest` (or
// [rootLanguageForTest] for these words only).
import 'package:flutter/foundation.dart';

import '../language.dart';
import 'root_l10n.dart';

/// The language [rootNow] speaks in a test; null: [currentLanguage].
@visibleForTesting
AppLanguage? rootLanguageForTest;

/// The root words in the language the app shows now. A getter: read it each time, never keep the words, so they follow
/// a change of language.
RootL10n get rootNow => lookupRootL10n((rootLanguageForTest ?? currentLanguage).locale);
