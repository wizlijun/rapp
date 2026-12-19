import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'service_l10n_en.dart';
import 'service_l10n_ja.dart';
import 'service_l10n_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of ServiceL10n
/// returned by `ServiceL10n.of(context)`.
///
/// Applications need to include `ServiceL10n.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'service/service_l10n.dart';
///
/// return MaterialApp(
///   localizationsDelegates: ServiceL10n.localizationsDelegates,
///   supportedLocales: ServiceL10n.supportedLocales,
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
/// be consistent with the languages listed in the ServiceL10n.supportedLocales
/// property.
abstract class ServiceL10n {
  ServiceL10n(String locale) : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static ServiceL10n? of(BuildContext context) {
    return Localizations.of<ServiceL10n>(context, ServiceL10n);
  }

  static const LocalizationsDelegate<ServiceL10n> delegate = _ServiceL10nDelegate();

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

  /// rapp-service 回 code=busy（rust/service/src/update.rs 的 code_err("busy", BUSY)）
  ///
  /// In en, this message translates to:
  /// **'Busy right now. Try again in a moment.'**
  String get serviceBusy;

  /// Joins the parts of one reason the service sent as several codes (reason_codes): 「；」 in Chinese.
  ///
  /// In en, this message translates to:
  /// **'; '**
  String get serviceJoin;
}

class _ServiceL10nDelegate extends LocalizationsDelegate<ServiceL10n> {
  const _ServiceL10nDelegate();

  @override
  Future<ServiceL10n> load(Locale locale) {
    return SynchronousFuture<ServiceL10n>(lookupServiceL10n(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>['en', 'ja', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_ServiceL10nDelegate old) => false;
}

ServiceL10n lookupServiceL10n(Locale locale) {


  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en': return ServiceL10nEn();
    case 'ja': return ServiceL10nJa();
    case 'zh': return ServiceL10nZh();
  }

  throw FlutterError(
    'ServiceL10n.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.'
  );
}
