import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'ui_a_l10n_en.dart';
import 'ui_a_l10n_ja.dart';
import 'ui_a_l10n_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of UiAL10n
/// returned by `UiAL10n.of(context)`.
///
/// Applications need to include `UiAL10n.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'ui_a/ui_a_l10n.dart';
///
/// return MaterialApp(
///   localizationsDelegates: UiAL10n.localizationsDelegates,
///   supportedLocales: UiAL10n.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the UiAL10n.supportedLocales
/// property.
abstract class UiAL10n {
  UiAL10n(String locale) : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static UiAL10n? of(BuildContext context) {
    return Localizations.of<UiAL10n>(context, UiAL10n);
  }

  static const LocalizationsDelegate<UiAL10n> delegate = _UiAL10nDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates = <LocalizationsDelegate<dynamic>>[
    delegate,
    GlobalMaterialLocalizations.delegate,
    GlobalCupertinoLocalizations.delegate,
    GlobalWidgetsLocalizations.delegate,
  ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[
    Locale('en'),
    Locale('ja'),
    Locale('zh')
  ];

  /// No description provided for @firstRunConnectable.
  ///
  /// In en, this message translates to:
  /// **'Let other devices connect to this computer'**
  String get firstRunConnectable;

  /// No description provided for @firstRunAddDevice.
  ///
  /// In en, this message translates to:
  /// **'Add your other device'**
  String get firstRunAddDevice;

  /// No description provided for @firstRunFirstTerm.
  ///
  /// In en, this message translates to:
  /// **'Open your first terminal'**
  String get firstRunFirstTerm;

  /// No description provided for @firstRunDone.
  ///
  /// In en, this message translates to:
  /// **'All set: {devices, plural, =1{1 device} other{{devices} devices}} connected, {terms, plural, =1{1 terminal} other{{terms} terminals}} opened'**
  String firstRunDone(int devices, int terms);

  /// No description provided for @firstRunAway.
  ///
  /// In en, this message translates to:
  /// **'Want to connect away from this Wi-Fi?'**
  String get firstRunAway;

  /// 「终端」「新建」是手机界面上的名字，翻译要和那两处一致
  ///
  /// In en, this message translates to:
  /// **'On your phone, tap this computer’s “Terminals”, then “New”'**
  String get firstRunTermHow;

  /// No description provided for @firstRunOpenSettings.
  ///
  /// In en, this message translates to:
  /// **'Open System Settings'**
  String get firstRunOpenSettings;

  /// No description provided for @firstRunGrantNote.
  ///
  /// In en, this message translates to:
  /// **'This turns into ✓ once you allow it'**
  String get firstRunGrantNote;

  /// No description provided for @firstRunScan.
  ///
  /// In en, this message translates to:
  /// **'Scan this with rApp on your phone'**
  String get firstRunScan;

  /// No description provided for @firstRunScanNote.
  ///
  /// In en, this message translates to:
  /// **'It works like a password. Don’t let anyone photograph it.'**
  String get firstRunScanNote;

  /// No description provided for @firstRunShowQr.
  ///
  /// In en, this message translates to:
  /// **'Show QR code'**
  String get firstRunShowQr;

  /// No description provided for @firstRunCopy.
  ///
  /// In en, this message translates to:
  /// **'Copy connect string'**
  String get firstRunCopy;

  /// 「添加设备」是界面上的名字
  ///
  /// In en, this message translates to:
  /// **'Is the other one a computer? Paste it in its “Add device”.'**
  String get firstRunPasteNote;
}

class _UiAL10nDelegate extends LocalizationsDelegate<UiAL10n> {
  const _UiAL10nDelegate();

  @override
  Future<UiAL10n> load(Locale locale) {
    return SynchronousFuture<UiAL10n>(lookupUiAL10n(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>['en', 'ja', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_UiAL10nDelegate old) => false;
}

UiAL10n lookupUiAL10n(Locale locale) {


  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en': return UiAL10nEn();
    case 'ja': return UiAL10nJa();
    case 'zh': return UiAL10nZh();
  }

  throw FlutterError(
    'UiAL10n.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.'
  );
}
