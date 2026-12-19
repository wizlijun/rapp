// ui_m's words outside a widget (MainState's notices and names, words made before a context exists): i18n spec §2.1.
// Widgets read `context.uiMWords` instead, so a change of language rebuilds them. Tests start in Chinese
// (test/flutter_test_config.dart); a test of another language sets `currentLanguageForTest`.
import '../language.dart';
import 'ui_m_l10n.dart';

/// ui_m's words in the app's language ([currentLanguage]).
UiML10n get uiMNow => lookupUiML10n(currentLanguage.locale);
