// Which language the app speaks (i18n spec §3): the one picked in 设置 › 语言, saved per device in gui.json; until one
// is picked, the system's first language: zh… is Chinese, ja… Japanese, anything else English. English is the main
// version: the ARB template, the first language in the menu, the fallback.
//
// Each slice of the translation has its own ARB files and class under lib/l10n/<slice>/ (spec §4), so slices never edit
// the same file. [l10nDelegates] lists every slice's class once; the slices only fill theirs.
import 'dart:ui' show Locale, PlatformDispatcher;

import 'package:flutter/widgets.dart';
import 'package:flutter/services.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import 'chat/chat_l10n.dart';
import 'common/common_l10n.dart';
import 'embed/embed_l10n.dart';
import 'pages/pages_l10n.dart';
import 'phone/phone_l10n.dart';
import 'root/root_l10n.dart';
import 'service/service_l10n.dart';
import 'ui_a/ui_a_l10n.dart';
import 'ui_m/ui_m_l10n.dart';

/// The languages the app has. Add one: a value here, an ARB file per slice, and its row in the glossary.
/// English first (2026-12-19, 峻哥: English is the main version, 中文 and 日本語 translations): the menu lists it first
/// after 跟随系统, and a system language the app does not have falls to it.
enum AppLanguage {
  en,
  zh,
  ja;

  Locale get locale => Locale(name);

  /// The language's own name, the same in every language (a Japanese user finds 日本語 in a Chinese menu).
  String get nativeName => switch (this) {
        AppLanguage.zh => '中文',
        AppLanguage.en => 'English',
        AppLanguage.ja => '日本語',
      };

  /// Not yet read by a native speaker (the ARB files' `@@x-review: 待母语审`): 设置 › 语言 says so after its name.
  bool get beta => this == AppLanguage.ja;

  /// Its name in 设置 › 语言: [nativeName], then `(Beta)` for a [beta] one, the same in every language
  /// (峻哥 2026-12-19: 「日本語 (Beta)」).
  String get menuName => beta ? '$nativeName (Beta)' : nativeName;

  /// The saved value (`language` in gui.json); null for a missing or unknown one.
  static AppLanguage? fromJson(Object? v) {
    for (final l in values) {
      if (l.name == v) return l;
    }
    return null;
  }
}

/// The system's language list to ours: the first entry decides (zh → 中文, ja → 日本語, the rest English).
AppLanguage languageOfSystem(List<Locale> system) {
  if (system.isEmpty) return AppLanguage.en;
  return switch (system.first.languageCode.toLowerCase()) {
    'zh' => AppLanguage.zh,
    'ja' => AppLanguage.ja,
    _ => AppLanguage.en,
  };
}

/// The language to show: [saved] when the user picked one, else the system's.
AppLanguage pickLanguage(AppLanguage? saved, List<Locale> system) => saved ?? languageOfSystem(system);

/// The language the app showed last, for words made outside a widget (the tray menu, notifications): the app sets it
/// when it builds; before that, the system's.
AppLanguage get currentLanguage => _current ?? languageOfSystem(PlatformDispatcher.instance.locales);
AppLanguage? _current;

@visibleForTesting
set currentLanguageForTest(AppLanguage? l) => _current = l;

/// The MaterialApp's `locale`: the saved language, or null to follow the system through [resolveLocales].
Locale? appLocale(AppLanguage? saved) => saved?.locale;

/// The MaterialApp's `localeListResolutionCallback`: called with the system's list when [appLocale] is null, also
/// when the system's language changes while the app runs.
Locale resolveLocales(List<Locale>? system, Iterable<Locale> _) {
  final l = languageOfSystem(system ?? const []);
  _current = l;
  _tellNative(l);
  return l.locale;
}

/// Remembers a saved language as the current one ([currentLanguage]). Null (跟随系统) leaves it: the MaterialApp,
/// rebuilt with no locale, sets the system's through [resolveLocales].
void noteLanguage(AppLanguage? saved) {
  if (saved != null) {
    _current = saved;
    _tellNative(saved);
  }
}

const _nativeLanguage = MethodChannel('rapp/language');
AppLanguage? _told;

/// Tells the native side (the macOS / iOS / Android / Linux shells, RappCore and RappSession) the language its own
/// words should be in (i18n spec §2.2), once per change: at launch ([noteLanguage] from MainState, or the first
/// [resolveLocales]) and whenever it changes. Until then they go by the system's first language, the same rule.
/// The Windows shell has no words of its own and no handler: its MissingPluginException is dropped, as is the
/// error of a test that has no binding.
void _tellNative(AppLanguage l) {
  if (_told == l) return;
  _told = l;
  try {
    _nativeLanguage.invokeMethod<void>('setLanguage', l.name).catchError((Object _) {});
  } catch (_) {}
}

/// 设置 › 语言's choices as (id, words): `system` for 跟随系统, then each language in its own name ([AppLanguage.menuName]). The id is never
/// null: a menu reads a null pick as closed without a pick.
List<(String, String)> languageChoices(CommonL10n words) =>
    [('system', words.languageSystem), for (final l in AppLanguage.values) (l.name, l.menuName)];

/// The choice id of a saved language ([languageChoices]).
String languageChoiceOf(AppLanguage? saved) => saved?.name ?? 'system';

/// The saved language of a choice id: null for `system`.
AppLanguage? languageOfChoice(String id) => AppLanguage.fromJson(id);

final supportedLocales = [for (final l in AppLanguage.values) l.locale];

/// Every slice's words, and Flutter's own (the date picker, text field menus).
const l10nDelegates = <LocalizationsDelegate<Object>>[
  CommonL10n.delegate,
  UiAL10n.delegate,
  UiML10n.delegate,
  RootL10n.delegate,
  PagesL10n.delegate,
  EmbedL10n.delegate,
  PhoneL10n.delegate,
  ServiceL10n.delegate,
  ChatL10n.delegate,
  GlobalMaterialLocalizations.delegate,
  GlobalWidgetsLocalizations.delegate,
  GlobalCupertinoLocalizations.delegate,
];
