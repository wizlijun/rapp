import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'chat_l10n_en.dart';
import 'chat_l10n_ja.dart';
import 'chat_l10n_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of ChatL10n
/// returned by `ChatL10n.of(context)`.
///
/// Applications need to include `ChatL10n.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'chat/chat_l10n.dart';
///
/// return MaterialApp(
///   localizationsDelegates: ChatL10n.localizationsDelegates,
///   supportedLocales: ChatL10n.supportedLocales,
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
/// be consistent with the languages listed in the ChatL10n.supportedLocales
/// property.
abstract class ChatL10n {
  ChatL10n(String locale) : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static ChatL10n? of(BuildContext context) {
    return Localizations.of<ChatL10n>(context, ChatL10n);
  }

  static const LocalizationsDelegate<ChatL10n> delegate = _ChatL10nDelegate();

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

  /// 头像上方的指标条：这一条从没接入过（东家还没推、这台设备没有负载或额度数据），画空槽，旁边写这句（圆桌规格 §10.1）
  ///
  /// In en, this message translates to:
  /// **'Not connected yet'**
  String get metricNotLinked;

  /// 头像上方的指标条：数据旧了（过了有效期），旁边写量的时间；不到一分钟
  ///
  /// In en, this message translates to:
  /// **'Just now'**
  String get metricJustNow;

  /// 指标条：数据旧了，量的时间是 n 分钟前
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 min ago} other{{n} min ago}}'**
  String metricMinutesAgo(int n);

  /// 指标条：数据旧了，量的时间是 n 小时前
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 hr ago} other{{n} hr ago}}'**
  String metricHoursAgo(int n);

  /// 指标条：数据旧了，量的时间是 n 天前
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 day ago} other{{n} days ago}}'**
  String metricDaysAgo(int n);

  /// 读屏念的：一条指标的缩写和还剩多少（0–100）
  ///
  /// In en, this message translates to:
  /// **'{abbr}: {value} left'**
  String metricLeft(String abbr, int value);
}

class _ChatL10nDelegate extends LocalizationsDelegate<ChatL10n> {
  const _ChatL10nDelegate();

  @override
  Future<ChatL10n> load(Locale locale) {
    return SynchronousFuture<ChatL10n>(lookupChatL10n(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>['en', 'ja', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_ChatL10nDelegate old) => false;
}

ChatL10n lookupChatL10n(Locale locale) {


  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en': return ChatL10nEn();
    case 'ja': return ChatL10nJa();
    case 'zh': return ChatL10nZh();
  }

  throw FlutterError(
    'ChatL10n.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.'
  );
}
