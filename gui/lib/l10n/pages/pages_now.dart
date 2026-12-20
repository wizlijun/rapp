// The pages slice's words made outside a widget, in the language the app shows now ([currentLanguage]). Widgets read
// `context.pagesWords`. Under `flutter test` they are Chinese (gui/test/flutter_test_config.dart).
import '../language.dart';
import 'pages_l10n.dart';

/// A getter: read it each time, never keep the words, so they follow a change of language.
PagesL10n get pagesNow => lookupPagesL10n(currentLanguage.locale);
