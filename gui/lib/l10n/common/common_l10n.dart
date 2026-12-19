import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'common_l10n_en.dart';
import 'common_l10n_ja.dart';
import 'common_l10n_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of CommonL10n
/// returned by `CommonL10n.of(context)`.
///
/// Applications need to include `CommonL10n.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'common/common_l10n.dart';
///
/// return MaterialApp(
///   localizationsDelegates: CommonL10n.localizationsDelegates,
///   supportedLocales: CommonL10n.supportedLocales,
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
/// be consistent with the languages listed in the CommonL10n.supportedLocales
/// property.
abstract class CommonL10n {
  CommonL10n(String locale) : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static CommonL10n? of(BuildContext context) {
    return Localizations.of<CommonL10n>(context, CommonL10n);
  }

  static const LocalizationsDelegate<CommonL10n> delegate = _CommonL10nDelegate();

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

  /// 设置里选语言的那一项
  ///
  /// In en, this message translates to:
  /// **'Language'**
  String get language;

  /// 语言菜单里的一项：不选具体语言，照系统
  ///
  /// In en, this message translates to:
  /// **'Same as system'**
  String get languageSystem;

  /// 电脑侧栏下面那一组设置的标题
  ///
  /// In en, this message translates to:
  /// **'App settings'**
  String get globalSettings;

  /// No description provided for @settings.
  ///
  /// In en, this message translates to:
  /// **'Settings'**
  String get settings;

  /// No description provided for @cancel.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get cancel;

  /// No description provided for @close.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get close;

  /// No description provided for @copy.
  ///
  /// In en, this message translates to:
  /// **'Copy'**
  String get copy;

  /// No description provided for @copied.
  ///
  /// In en, this message translates to:
  /// **'Copied'**
  String get copied;

  /// 收起一张卡片（上手卡片右上角）
  ///
  /// In en, this message translates to:
  /// **'Hide'**
  String get hide;

  /// No description provided for @failed.
  ///
  /// In en, this message translates to:
  /// **'Failed: {error}'**
  String failed(String error);

  /// 术语：等你答复的那一栏，见术语表
  ///
  /// In en, this message translates to:
  /// **'Needs you'**
  String get needsYou;

  /// 确认框按钮
  ///
  /// In en, this message translates to:
  /// **'Allow once'**
  String get allowOnce;

  /// 确认框按钮
  ///
  /// In en, this message translates to:
  /// **'Deny'**
  String get deny;

  /// 确认框按钮
  ///
  /// In en, this message translates to:
  /// **'Always allow'**
  String get alwaysAllow;

  /// 电脑「全局设置」里语言菜单收起时显示的字
  ///
  /// In en, this message translates to:
  /// **'Language: {language}'**
  String languageNow(String language);

  /// 共用词（各片报上来的，保存）
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get save;

  /// 共用词（各片报上来的，已保存）
  ///
  /// In en, this message translates to:
  /// **'Saved'**
  String get saved;

  /// 共用词（各片报上来的，确定）
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get ok;

  /// 共用词（各片报上来的，重试）
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get retry;

  /// 共用词（各片报上来的，再试一次）
  ///
  /// In en, this message translates to:
  /// **'Try again'**
  String get tryAgain;

  /// 共用词（各片报上来的，下一步）
  ///
  /// In en, this message translates to:
  /// **'Next'**
  String get next;

  /// 共用词（各片报上来的，返回）
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get back;

  /// 共用词（各片报上来的，删除）
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get delete;

  /// 共用词（各片报上来的，编辑）
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get edit;

  /// 共用词（各片报上来的，刷新）
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get refresh;

  /// 共用词（各片报上来的，读取中…）
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get loading;

  /// 共用词（各片报上来的，完成）
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get done;

  /// 共用词（各片报上来的，在线）
  ///
  /// In en, this message translates to:
  /// **'Online'**
  String get online;

  /// 共用词（各片报上来的，离线）
  ///
  /// In en, this message translates to:
  /// **'Offline'**
  String get offline;

  /// 共用词（各片报上来的，退出）
  ///
  /// In en, this message translates to:
  /// **'Quit'**
  String get quit;

  /// 共用词（各片报上来的，粘贴）
  ///
  /// In en, this message translates to:
  /// **'Paste'**
  String get paste;

  /// 共用词（各片报上来的，更多）
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get more;

  /// 共用词（各片报上来的，发送）
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get send;

  /// 共用词（各片报上来的，知道了）
  ///
  /// In en, this message translates to:
  /// **'Got it'**
  String get gotIt;

  /// 共用词（各片报上来的，打开系统设置）
  ///
  /// In en, this message translates to:
  /// **'Open System Settings'**
  String get openSystemSettings;

  /// 共用词（各片报上来的，本机）
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get thisDevice;

  /// 共用词（各片报上来的，重连）
  ///
  /// In en, this message translates to:
  /// **'Reconnect'**
  String get reconnect;

  /// 共用词（各片报上来的，断开）
  ///
  /// In en, this message translates to:
  /// **'Disconnect'**
  String get disconnect;

  /// 共用词（各片报上来的，分享）
  ///
  /// In en, this message translates to:
  /// **'Share'**
  String get share;

  /// 共用词（各片报上来的，恢复默认）
  ///
  /// In en, this message translates to:
  /// **'Restore defaults'**
  String get restoreDefaults;

  /// 共用词（各片报上来的，未设置）
  ///
  /// In en, this message translates to:
  /// **'Not set'**
  String get notSet;

  /// 共用词（各片报上来的，稍后）
  ///
  /// In en, this message translates to:
  /// **'Later'**
  String get later;

  /// 共用词（各片报上来的，安装）
  ///
  /// In en, this message translates to:
  /// **'Install'**
  String get install;

  /// 共用词（各片报上来的，未知）
  ///
  /// In en, this message translates to:
  /// **'Unknown'**
  String get unknown;

  /// 共用词（各片报上来的，连接中）
  ///
  /// In en, this message translates to:
  /// **'Connecting'**
  String get connecting;

  /// 共用词（各片报上来的，打开）
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get open;

  /// 共用词（各片报上来的，新建）
  ///
  /// In en, this message translates to:
  /// **'New'**
  String get newItem;

  /// 共用词（各片报上来的，允许）
  ///
  /// In en, this message translates to:
  /// **'Allow'**
  String get allow;
}

class _CommonL10nDelegate extends LocalizationsDelegate<CommonL10n> {
  const _CommonL10nDelegate();

  @override
  Future<CommonL10n> load(Locale locale) {
    return SynchronousFuture<CommonL10n>(lookupCommonL10n(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>['en', 'ja', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_CommonL10nDelegate old) => false;
}

CommonL10n lookupCommonL10n(Locale locale) {


  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en': return CommonL10nEn();
    case 'ja': return CommonL10nJa();
    case 'zh': return CommonL10nZh();
  }

  throw FlutterError(
    'CommonL10n.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.'
  );
}
