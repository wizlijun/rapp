import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'root_l10n_en.dart';
import 'root_l10n_ja.dart';
import 'root_l10n_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of RootL10n
/// returned by `RootL10n.of(context)`.
///
/// Applications need to include `RootL10n.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'root/root_l10n.dart';
///
/// return MaterialApp(
///   localizationsDelegates: RootL10n.localizationsDelegates,
///   supportedLocales: RootL10n.supportedLocales,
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
/// be consistent with the languages listed in the RootL10n.supportedLocales
/// property.
abstract class RootL10n {
  RootL10n(String locale) : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static RootL10n? of(BuildContext context) {
    return Localizations.of<RootL10n>(context, RootL10n);
  }

  static const LocalizationsDelegate<RootL10n> delegate = _RootL10nDelegate();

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

  /// Host 设置「巡检频率」滑块的一档：多久巡检一轮
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Every minute} other{Every {n} minutes}}'**
  String hostSettingsFrequencyStop(int n);

  /// Host 设置「卡住就报」滑块的一档：卡住以后等几轮巡检再报
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Wait 1 round} other{Wait {n} rounds}}'**
  String hostSettingsPromptStop(int n);

  /// 「卡住就报」滑块最后一档：一卡住就报
  ///
  /// In en, this message translates to:
  /// **'Right away'**
  String get hostSettingsPromptNow;

  /// 用户自己填 AI 工具的程序名时，填得不对的提示
  ///
  /// In en, this message translates to:
  /// **'A program name can only use letters, digits, ., _ and -, like gemini'**
  String get hostSettingsProgramRule;

  /// 选了表里没有的 AI 工具时的提醒
  ///
  /// In en, this message translates to:
  /// **'Skills go into AGENTS.md. This tool needs to be able to read it.'**
  String get hostSettingsAgentsMd;

  /// 定时任务的命令在哪个目录跑
  ///
  /// In en, this message translates to:
  /// **'Runs in {dir}'**
  String hostSettingsCronRunsIn(String dir);

  /// No description provided for @hostSettingsCronEnv.
  ///
  /// In en, this message translates to:
  /// **'Environment variable {name}={value}'**
  String hostSettingsCronEnv(String name, String value);

  /// 定时任务做什么：跑一条命令
  ///
  /// In en, this message translates to:
  /// **'Run {command}'**
  String hostSettingsCronRun(String command);

  /// 定时任务做什么：到点给 Host 送一句话
  ///
  /// In en, this message translates to:
  /// **'Message: {message}'**
  String hostSettingsCronSend(String message);

  /// No description provided for @hostSettingsCronByHost.
  ///
  /// In en, this message translates to:
  /// **'Added by Host'**
  String get hostSettingsCronByHost;

  /// No description provided for @hostSettingsCronByYou.
  ///
  /// In en, this message translates to:
  /// **'Added by you'**
  String get hostSettingsCronByYou;

  /// No description provided for @hostSettingsCronLastOk.
  ///
  /// In en, this message translates to:
  /// **'Ran last time'**
  String get hostSettingsCronLastOk;

  /// No description provided for @hostSettingsCronLastError.
  ///
  /// In en, this message translates to:
  /// **'Failed last time'**
  String get hostSettingsCronLastError;

  /// No description provided for @hostSettingsCronLastSkipped.
  ///
  /// In en, this message translates to:
  /// **'Missed last time'**
  String get hostSettingsCronLastSkipped;

  /// No description provided for @hostSettingsCronNeverRan.
  ///
  /// In en, this message translates to:
  /// **'Hasn’t run yet'**
  String get hostSettingsCronNeverRan;

  /// 「写入」「批准」是同一页上两个按钮的名字，翻译要和按钮一致
  ///
  /// In en, this message translates to:
  /// **'Changed. Save it first, then approve.'**
  String get hostSettingsCronWriteFirst;

  /// 「批准」是按钮名
  ///
  /// In en, this message translates to:
  /// **'Once approved, Host can still change the scripts this command uses, and won’t need approval again.'**
  String get hostSettingsCronScriptNote;

  /// 星期几的短名（0 是星期日，这条是 0）；用在定时任务的「每周一、三 09:00」里
  ///
  /// In en, this message translates to:
  /// **'Sun'**
  String get hostSettingsWeek0;

  /// 星期几的短名（0 是星期日，这条是 1）；用在定时任务的「每周一、三 09:00」里
  ///
  /// In en, this message translates to:
  /// **'Mon'**
  String get hostSettingsWeek1;

  /// 星期几的短名（0 是星期日，这条是 2）；用在定时任务的「每周一、三 09:00」里
  ///
  /// In en, this message translates to:
  /// **'Tue'**
  String get hostSettingsWeek2;

  /// 星期几的短名（0 是星期日，这条是 3）；用在定时任务的「每周一、三 09:00」里
  ///
  /// In en, this message translates to:
  /// **'Wed'**
  String get hostSettingsWeek3;

  /// 星期几的短名（0 是星期日，这条是 4）；用在定时任务的「每周一、三 09:00」里
  ///
  /// In en, this message translates to:
  /// **'Thu'**
  String get hostSettingsWeek4;

  /// 星期几的短名（0 是星期日，这条是 5）；用在定时任务的「每周一、三 09:00」里
  ///
  /// In en, this message translates to:
  /// **'Fri'**
  String get hostSettingsWeek5;

  /// 星期几的短名（0 是星期日，这条是 6）；用在定时任务的「每周一、三 09:00」里
  ///
  /// In en, this message translates to:
  /// **'Sat'**
  String get hostSettingsWeek6;

  /// 1 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Jan'**
  String get hostSettingsMonth1;

  /// 2 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Feb'**
  String get hostSettingsMonth2;

  /// 3 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Mar'**
  String get hostSettingsMonth3;

  /// 4 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Apr'**
  String get hostSettingsMonth4;

  /// 5 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'May'**
  String get hostSettingsMonth5;

  /// 6 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Jun'**
  String get hostSettingsMonth6;

  /// 7 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Jul'**
  String get hostSettingsMonth7;

  /// 8 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Aug'**
  String get hostSettingsMonth8;

  /// 9 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Sep'**
  String get hostSettingsMonth9;

  /// 10 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Oct'**
  String get hostSettingsMonth10;

  /// 11 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Nov'**
  String get hostSettingsMonth11;

  /// 12 月：英文是缩写，中文、日文是数字（后面跟「月」）
  ///
  /// In en, this message translates to:
  /// **'Dec'**
  String get hostSettingsMonth12;

  /// 列表里各项之间的分隔（几个星期几、几个时刻）；英文带一个空格
  ///
  /// In en, this message translates to:
  /// **', '**
  String get hostSettingsListComma;

  /// 几条原因之间的分隔；英文带一个空格
  ///
  /// In en, this message translates to:
  /// **'; '**
  String get hostSettingsListSemicolon;

  /// 定时任务「每隔多久」读不懂时原样写出
  ///
  /// In en, this message translates to:
  /// **'Every {every}'**
  String hostSettingsCronEveryRaw(String every);

  /// No description provided for @hostSettingsCronOnceADay.
  ///
  /// In en, this message translates to:
  /// **'Once a day'**
  String get hostSettingsCronOnceADay;

  /// No description provided for @hostSettingsCronEveryDays.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Every day} other{Every {n} days}}'**
  String hostSettingsCronEveryDays(int n);

  /// No description provided for @hostSettingsCronEveryHours.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Every hour} other{Every {n} hours}}'**
  String hostSettingsCronEveryHours(int n);

  /// No description provided for @hostSettingsCronEveryMinutes.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Every minute} other{Every {n} minutes}}'**
  String hostSettingsCronEveryMinutes(int n);

  /// 只跑一次的定时任务，时间读不懂时原样写出
  ///
  /// In en, this message translates to:
  /// **'Once at {at}'**
  String hostSettingsCronOnceAtRaw(String at);

  /// 只跑一次的定时任务：几月几日几点；month 是 hostSettingsMonth 的字，time 是 15:00 这样的时刻
  ///
  /// In en, this message translates to:
  /// **'Once on {month} {day} at {time}'**
  String hostSettingsCronOnceAt(String month, int day, String time);

  /// times 是一个或几个时刻，如「09:00、21:00」
  ///
  /// In en, this message translates to:
  /// **'Every day at {times}'**
  String hostSettingsCronDaily(String times);

  /// No description provided for @hostSettingsCronWeekdays.
  ///
  /// In en, this message translates to:
  /// **'Weekdays at {times}'**
  String hostSettingsCronWeekdays(String times);

  /// No description provided for @hostSettingsCronWeekends.
  ///
  /// In en, this message translates to:
  /// **'Weekends at {times}'**
  String hostSettingsCronWeekends(String times);

  /// days 是几个星期几（hostSettingsWeekday）连起来
  ///
  /// In en, this message translates to:
  /// **'Every {days} at {times}'**
  String hostSettingsCronWeekly(String days, String times);

  /// 定时任务的时间带上时区，zone 如 UTC+9
  ///
  /// In en, this message translates to:
  /// **'{when} ({zone})'**
  String hostSettingsCronZone(String when, String zone);

  /// who 是 hostSettingsWho… 那几条：这台电脑、这台电脑或「名字」、「名字」、这台设备。「写入」是按钮名
  ///
  /// In en, this message translates to:
  /// **'Soul matrix not saved: rApp on {who} is too old. Update it, then save again.'**
  String hostSettingsSoulOld(String who);

  /// 「范围」是 Host 词表的 scope
  ///
  /// In en, this message translates to:
  /// **'Scope not saved: rApp on {who} is too old. Update it, then save again.'**
  String hostSettingsScopeOld(String who);

  /// 句中的一段：谁的 rApp 太旧
  ///
  /// In en, this message translates to:
  /// **'this computer'**
  String get hostSettingsWhoThisComputer;

  /// 句中的一段：这台电脑的服务或名为 name 的设备，二者之一的 rApp 太旧
  ///
  /// In en, this message translates to:
  /// **'this computer or “{name}”'**
  String hostSettingsWhoThisOr(String name);

  /// 句中的一段：设备名加引号
  ///
  /// In en, this message translates to:
  /// **'“{name}”'**
  String hostSettingsWhoNamed(String name);

  /// 句中的一段：谁的 rApp 太旧（不知道是哪台时）
  ///
  /// In en, this message translates to:
  /// **'this device'**
  String get hostSettingsWhoThisDevice;

  /// 「写入」是按钮名
  ///
  /// In en, this message translates to:
  /// **'Changed somewhere else. The page now shows the newest, with your changes still on it. Save again.'**
  String get hostSettingsStale;

  /// part 是 hostSettingsPart… 那几条之一
  ///
  /// In en, this message translates to:
  /// **'{part}: saving took too long. It may have been saved; refresh in a while.'**
  String hostSettingsPartSlow(String part);

  /// No description provided for @hostSettingsPartSlowNotSeen.
  ///
  /// In en, this message translates to:
  /// **'{part}: saving took too long, and it isn’t there yet. It may still be saving; refresh in a while.'**
  String hostSettingsPartSlowNotSeen(String part);

  /// part 是 hostSettingsPart… 那几条之一；why 常常是设备发来的原因，可能是中文
  ///
  /// In en, this message translates to:
  /// **'{part} not saved: {why}'**
  String hostSettingsPartFailed(String part, String why);

  /// No description provided for @hostSettingsPartSoul.
  ///
  /// In en, this message translates to:
  /// **'Soul matrix'**
  String get hostSettingsPartSoul;

  /// No description provided for @hostSettingsPartScope.
  ///
  /// In en, this message translates to:
  /// **'Scope'**
  String get hostSettingsPartScope;

  /// 文件名，不译。中文、日文末尾留一个空格，好和后面的汉字、假名隔开
  ///
  /// In en, this message translates to:
  /// **'rapp-host.json'**
  String get hostSettingsPartConfig;

  /// No description provided for @hostSettingsPartComponent.
  ///
  /// In en, this message translates to:
  /// **'Component settings'**
  String get hostSettingsPartComponent;

  /// No description provided for @hostSettingsPartCron.
  ///
  /// In en, this message translates to:
  /// **'Scheduled tasks'**
  String get hostSettingsPartCron;

  /// Host 设置的「模型」页：MODELS.md 的模型表
  ///
  /// In en, this message translates to:
  /// **'Models'**
  String get hostSettingsPartModels;

  /// No description provided for @hostSettingsUnknownError.
  ///
  /// In en, this message translates to:
  /// **'Unknown error'**
  String get hostSettingsUnknownError;

  /// 「确认」是同页的按钮名
  ///
  /// In en, this message translates to:
  /// **'Host’s version isn’t confirmed yet. It takes effect once you confirm.'**
  String get hostSettingsModelsUnconfirmed;

  /// 小弟 = crew（Host 词表）
  ///
  /// In en, this message translates to:
  /// **'Confirmed. Cards and crew follow this version.'**
  String get hostSettingsModelsConfirmed;

  /// No description provided for @hostSettingsModelsErrors.
  ///
  /// In en, this message translates to:
  /// **'Some lines in the table can’t be read. Fix them, then confirm.'**
  String get hostSettingsModelsErrors;

  /// No description provided for @hostSettingsModelsEmpty.
  ///
  /// In en, this message translates to:
  /// **'No models in the table yet. Add one, then confirm.'**
  String get hostSettingsModelsEmpty;

  /// No description provided for @hostSettingsModelsStale.
  ///
  /// In en, this message translates to:
  /// **'Host just changed it. Refreshed.'**
  String get hostSettingsModelsStale;

  /// 模型页「哪类活用哪一档」那一栏是空的
  ///
  /// In en, this message translates to:
  /// **'Not written yet'**
  String get hostSettingsModelsNoUses;

  /// No description provided for @hostSettingsModelsOld.
  ///
  /// In en, this message translates to:
  /// **'Models not saved: rApp on {who} is too old. Update it, then try again.'**
  String hostSettingsModelsOld(String who);

  /// 同一个模型有两家提供时，名字后面写是哪一家（opencode 的 ones、opencode）
  ///
  /// In en, this message translates to:
  /// **'{name} ({provider})'**
  String hostSettingsModelProvider(String name, String provider);

  /// No description provided for @hostSettingsNotApplied.
  ///
  /// In en, this message translates to:
  /// **'Didn’t take effect'**
  String get hostSettingsNotApplied;

  /// 巡检 = patrol（Host 词表）
  ///
  /// In en, this message translates to:
  /// **'This device’s rApp is old. It takes effect at the next patrol.'**
  String get hostSettingsApplyOld;

  /// 上岗/下岗：Host 开始/停止工作
  ///
  /// In en, this message translates to:
  /// **'Host is off duty. It takes effect when Host is next on duty.'**
  String get hostSettingsApplyOff;

  /// No description provided for @hostSettingsActOld.
  ///
  /// In en, this message translates to:
  /// **'This device’s rApp is too old. Update it to use this.'**
  String get hostSettingsActOld;

  /// No description provided for @hostSettingsActNoAnswer.
  ///
  /// In en, this message translates to:
  /// **'No answer after a long wait'**
  String get hostSettingsActNoAnswer;

  /// 点「退回上次」之后
  ///
  /// In en, this message translates to:
  /// **'Went back to the previous settings. They’re in effect.'**
  String get hostSettingsBack;

  /// No description provided for @hostSettingsActNoReply.
  ///
  /// In en, this message translates to:
  /// **'That device didn’t answer in time. It may have done it already; check the Host card in a while.'**
  String get hostSettingsActNoReply;

  /// No description provided for @hostSettingsActOffline.
  ///
  /// In en, this message translates to:
  /// **'This device is offline'**
  String get hostSettingsActOffline;

  /// No description provided for @hostSettingsActNoService.
  ///
  /// In en, this message translates to:
  /// **'rApp’s service isn’t running on this computer'**
  String get hostSettingsActNoService;

  /// No description provided for @hostSettingsActNotTrusted.
  ///
  /// In en, this message translates to:
  /// **'This device doesn’t let you change its Host'**
  String get hostSettingsActNotTrusted;

  /// No description provided for @hostSettingsActOffDuty.
  ///
  /// In en, this message translates to:
  /// **'Host is already off duty'**
  String get hostSettingsActOffDuty;

  /// No description provided for @hostSettingsActUnknownDevice.
  ///
  /// In en, this message translates to:
  /// **'Can’t find this device'**
  String get hostSettingsActUnknownDevice;

  /// No description provided for @hostSettingsActBadRequest.
  ///
  /// In en, this message translates to:
  /// **'This device doesn’t understand the request. It may need a newer rApp.'**
  String get hostSettingsActBadRequest;

  /// No description provided for @hostSettingsActNotSupported.
  ///
  /// In en, this message translates to:
  /// **'This device doesn’t support Host'**
  String get hostSettingsActNotSupported;

  /// code 是设备发来的英文原因，原样写出
  ///
  /// In en, this message translates to:
  /// **'This device couldn’t do it ({code})'**
  String hostSettingsActFailedCode(String code);

  /// 写入成功、但这时不能马上生效；instead 是 hostSettingsApplyOld / hostSettingsApplyOff
  ///
  /// In en, this message translates to:
  /// **'Saved. {instead}'**
  String hostSettingsWroteInstead(String instead);

  /// No description provided for @hostSettingsApplied.
  ///
  /// In en, this message translates to:
  /// **'In effect'**
  String get hostSettingsApplied;

  /// No description provided for @hostSettingsAppliedTold.
  ///
  /// In en, this message translates to:
  /// **'Host was told to reread'**
  String get hostSettingsAppliedTold;

  /// 「重新上岗」= Host 的重新开始（按钮名），英文用 restart
  ///
  /// In en, this message translates to:
  /// **'The new start command takes effect after a restart'**
  String get hostSettingsAppliedLater;

  /// 生效以后附带的提醒；notes 是设备发来的话，可能是中文
  ///
  /// In en, this message translates to:
  /// **'{head}. Note: {notes}'**
  String hostSettingsAppliedNotes(String head, String notes);

  /// 句中的一段：Host 正在做什么（hostSettingsRestartQuestionBusy 的 busy）
  ///
  /// In en, this message translates to:
  /// **'working'**
  String get hostSettingsBusyWorking;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'waiting for you to confirm'**
  String get hostSettingsBusyBlocked;

  /// 重新上岗前的确认框；name 是 Host 的名字
  ///
  /// In en, this message translates to:
  /// **'Restart {name}? Its terminal will close and open again, pick up the conversation where it left off, and use the current settings.'**
  String hostSettingsRestartQuestion(String name);

  /// busy 是 hostSettingsBusyWorking / hostSettingsBusyBlocked
  ///
  /// In en, this message translates to:
  /// **'Restart {name}? Its terminal will close and open again, pick up the conversation where it left off, and use the current settings. It’s {busy} now and will be interrupted.'**
  String hostSettingsRestartQuestionBusy(String name, String busy);

  /// note 是设备说的话，或 hostSettingsRestartNoResume
  ///
  /// In en, this message translates to:
  /// **'{name} restarted. {note}'**
  String hostSettingsRestartedNew(String name, String note);

  /// No description provided for @hostSettingsRestartNoResume.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t pick up the old conversation, so it started a new one'**
  String get hostSettingsRestartNoResume;

  /// No description provided for @hostSettingsRestartedResumed.
  ///
  /// In en, this message translates to:
  /// **'{name} restarted and picked up the conversation'**
  String hostSettingsRestartedResumed(String name);

  /// 点「立即上岗」之后
  ///
  /// In en, this message translates to:
  /// **'{name} is on duty'**
  String hostSettingsOnboarded(String name);

  /// No description provided for @hostSettingsNotAppliedWhy.
  ///
  /// In en, this message translates to:
  /// **'Didn’t take effect: {why}'**
  String hostSettingsNotAppliedWhy(String why);

  /// No description provided for @hostSettingsNotSaved.
  ///
  /// In en, this message translates to:
  /// **'Not saved: {why}'**
  String hostSettingsNotSaved(String why);

  /// 点「退回上次」没成
  ///
  /// In en, this message translates to:
  /// **'Couldn’t go back: {why}'**
  String hostSettingsBackFailed(String why);

  /// Host 档案「出勤」一行今天那一格；pct 如 98%
  ///
  /// In en, this message translates to:
  /// **'On duty {pct}'**
  String hostProfileOnDutyPct(String pct);

  /// 档案「出勤」一行：出勤几天、在岗百分比
  ///
  /// In en, this message translates to:
  /// **'{days, plural, =1{1 day} other{{days} days}} {pct}'**
  String hostProfileDaysPct(num days, String pct);

  /// 同上，天数不知道
  ///
  /// In en, this message translates to:
  /// **'— days {pct}'**
  String hostProfileNoDaysPct(String pct);

  /// 档案「掉线」一行：掉线几次，其中几次自己回来了
  ///
  /// In en, this message translates to:
  /// **'{n} (back on its own: {back})'**
  String hostProfileDrops(num n, num back);

  /// 档案「用满率」：几倍，x 如 6.4
  ///
  /// In en, this message translates to:
  /// **'{x}×'**
  String hostProfileTimes(String x);

  /// No description provided for @hostProfileOff.
  ///
  /// In en, this message translates to:
  /// **'This device’s Host isn’t turned on'**
  String get hostProfileOff;

  /// 档案 = profile（Host 词表）
  ///
  /// In en, this message translates to:
  /// **'That device’s rApp is too old. Update it to see the profile.'**
  String get hostProfileOld;

  /// No description provided for @hostProfileOffline.
  ///
  /// In en, this message translates to:
  /// **'That device is offline'**
  String get hostProfileOffline;

  /// No description provided for @hostProfileNoData.
  ///
  /// In en, this message translates to:
  /// **'Host just started. There’s no profile yet; check back in a while.'**
  String get hostProfileNoData;

  /// No description provided for @hostProfileFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t get the profile: {why}'**
  String hostProfileFailed(String why);

  /// 模型的四档之一（最强）。要短：卡片上的小框里放得下。MODELS.md 里的档名「顶级 强 中 轻」是协议字，不受这里影响
  ///
  /// In en, this message translates to:
  /// **'Top'**
  String get modelTierTop;

  /// 模型的四档之一
  ///
  /// In en, this message translates to:
  /// **'Strong'**
  String get modelTierStrong;

  /// 模型的四档之一
  ///
  /// In en, this message translates to:
  /// **'Mid'**
  String get modelTierMid;

  /// 模型的四档之一（最轻）
  ///
  /// In en, this message translates to:
  /// **'Light'**
  String get modelTierLight;

  /// 模型思考深度：不想（0）
  ///
  /// In en, this message translates to:
  /// **'None'**
  String get modelTierEffortNone;

  /// No description provided for @modelTierEffortLow.
  ///
  /// In en, this message translates to:
  /// **'Low'**
  String get modelTierEffortLow;

  /// No description provided for @modelTierEffortMedium.
  ///
  /// In en, this message translates to:
  /// **'Medium'**
  String get modelTierEffortMedium;

  /// No description provided for @modelTierEffortHigh.
  ///
  /// In en, this message translates to:
  /// **'High'**
  String get modelTierEffortHigh;

  /// No description provided for @modelTierEffortXhigh.
  ///
  /// In en, this message translates to:
  /// **'Extra high'**
  String get modelTierEffortXhigh;

  /// No description provided for @modelTierEffortMax.
  ///
  /// In en, this message translates to:
  /// **'Max'**
  String get modelTierEffortMax;

  /// 读屏和长按详情：卡片上的模型标记是「?」
  ///
  /// In en, this message translates to:
  /// **'Can’t read the model'**
  String get modelTierUnread;

  /// 读屏：模型名不在 rApp 的对照表里
  ///
  /// In en, this message translates to:
  /// **'{model}, not in the model table'**
  String modelTierNotInTable(String model);

  /// 读屏：哪一档；tier 是 modelTierTop… 那四条之一
  ///
  /// In en, this message translates to:
  /// **'{tier} tier'**
  String modelTierSpokenTier(String tier);

  /// 读屏：这一档/这一深度贵
  ///
  /// In en, this message translates to:
  /// **'Pricey'**
  String get modelTierPricey;

  /// 读屏几段之间的分隔；英文带一个空格
  ///
  /// In en, this message translates to:
  /// **', '**
  String get modelTierSpokenSep;

  /// 项目经理 = project manager、中心服务 = center service（术语表）；钥匙 = 设备共用的那把 key
  ///
  /// In en, this message translates to:
  /// **'This device doesn’t use a center service, so it can’t set a project manager.\nProject managers are kept on the center service. Only devices with the same key that use the same center service can set one, or be one.'**
  String get projectPmNoCenter;

  /// No description provided for @projectPmUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Can’t reach the center service now, so project managers can’t be seen or set.\nTry again once it’s connected.'**
  String get projectPmUnreachable;

  /// No description provided for @projectPmNoHub.
  ///
  /// In en, this message translates to:
  /// **'rApp isn’t ready yet. Try again in a moment.'**
  String get projectPmNoHub;

  /// No description provided for @projectPmNotSameKey.
  ///
  /// In en, this message translates to:
  /// **'This device isn’t under this key, so it wasn’t set.\nA project manager has to be a device under the same key.'**
  String get projectPmNotSameKey;

  /// name 是设备名
  ///
  /// In en, this message translates to:
  /// **'{name} isn’t under this key, so it wasn’t set.\nA project manager has to be a device under the same key.'**
  String projectPmNotSameKeyNamed(String name);

  /// No description provided for @projectPmBadId.
  ///
  /// In en, this message translates to:
  /// **'The device ID is wrong, so nothing was set.'**
  String get projectPmBadId;

  /// No description provided for @projectPmNotSet.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t set it.'**
  String get projectPmNotSet;

  /// No description provided for @projectPmKeepsChanging.
  ///
  /// In en, this message translates to:
  /// **'The settings on the center service kept changing, so it wasn’t saved.\nTry again.'**
  String get projectPmKeepsChanging;

  /// 「全局设置 › 放行」里的一类：只读、不改东西的命令
  ///
  /// In en, this message translates to:
  /// **'Read-only commands'**
  String get trustReadOnly;

  /// 放行的一类
  ///
  /// In en, this message translates to:
  /// **'Read files'**
  String get trustReadFile;

  /// 放行的一类
  ///
  /// In en, this message translates to:
  /// **'Write in the task folder'**
  String get trustWriteInDir;

  /// 放行的一类
  ///
  /// In en, this message translates to:
  /// **'Trust the task folder'**
  String get trustTrustDir;

  /// 放行 = auto-approve（术语表）
  ///
  /// In en, this message translates to:
  /// **'The auto-approve record isn’t in the right format, so nothing is treated as open.'**
  String get trustBadFormat;

  /// No description provided for @trustUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Can’t read the auto-approve record, so nothing is treated as open.'**
  String get trustUnreadable;

  /// No description provided for @trustNotSeen.
  ///
  /// In en, this message translates to:
  /// **'This kind hasn’t shown up in the record yet, so it can’t be opened.'**
  String get trustNotSeen;

  /// 选 AI 工具的菜单最后一项：自己填程序名。暂未接上：host_settings_page.dart 把 hostOtherTool 放在 const Text 里，见 notes
  ///
  /// In en, this message translates to:
  /// **'Other…'**
  String get hostSettingsOtherTool;

  /// 灵魂矩阵里一组滑块的组名（界面上竖着排，一字一行；中文、日文最好两个字）。写进 SOUL.md 的组名不随语言变
  ///
  /// In en, this message translates to:
  /// **'Responsibility'**
  String get hostSoulGroupResponsibility;

  /// 灵魂矩阵里一组滑块的组名（界面上竖着排，一字一行；中文、日文最好两个字）。写进 SOUL.md 的组名不随语言变
  ///
  /// In en, this message translates to:
  /// **'Resources'**
  String get hostSoulGroupResources;

  /// 灵魂矩阵里一组滑块的组名（界面上竖着排，一字一行；中文、日文最好两个字）。写进 SOUL.md 的组名不随语言变
  ///
  /// In en, this message translates to:
  /// **'Method'**
  String get hostSoulGroupMethod;

  /// 灵魂矩阵里一组滑块的组名（界面上竖着排，一字一行；中文、日文最好两个字）。写进 SOUL.md 的组名不随语言变
  ///
  /// In en, this message translates to:
  /// **'Expression'**
  String get hostSoulGroupExpression;

  /// 灵魂矩阵的一项（autonomy），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Autonomy'**
  String get hostSoulAutonomy;

  /// 灵魂矩阵「自主」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Ask first, always'**
  String get hostSoulAutonomy1;

  /// 灵魂矩阵「自主」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Ask me often'**
  String get hostSoulAutonomy2;

  /// 灵魂矩阵「自主」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Decide small things'**
  String get hostSoulAutonomy3;

  /// 灵魂矩阵「自主」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Decide most things'**
  String get hostSoulAutonomy4;

  /// 灵魂矩阵「自主」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Decide everything'**
  String get hostSoulAutonomy5;

  /// 灵魂矩阵的一项（judgment），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Judgment'**
  String get hostSoulJudgment;

  /// 灵魂矩阵「分寸」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Only what’s asked'**
  String get hostSoulJudgment1;

  /// 灵魂矩阵「分寸」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Ask, then fix'**
  String get hostSoulJudgment2;

  /// 灵魂矩阵「分寸」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Fix small slips'**
  String get hostSoulJudgment3;

  /// 灵魂矩阵「分寸」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Do what’s needed'**
  String get hostSoulJudgment4;

  /// 灵魂矩阵「分寸」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Own the goal'**
  String get hostSoulJudgment5;

  /// 灵魂矩阵的一项（ownership），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Ownership'**
  String get hostSoulOwnership;

  /// 灵魂矩阵「担责」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Hand back if stuck'**
  String get hostSoulOwnership1;

  /// 灵魂矩阵「担责」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Try once more'**
  String get hostSoulOwnership2;

  /// 灵魂矩阵「担责」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Try two ways'**
  String get hostSoulOwnership3;

  /// 灵魂矩阵「担责」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Find a way around'**
  String get hostSoulOwnership4;

  /// 灵魂矩阵「担责」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'See it through'**
  String get hostSoulOwnership5;

  /// 灵魂矩阵的一项（delegation），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Delegation'**
  String get hostSoulDelegation;

  /// 灵魂矩阵「派出去」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Do it all myself'**
  String get hostSoulDelegation1;

  /// 灵魂矩阵「派出去」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Delegate long jobs'**
  String get hostSoulDelegation2;

  /// 灵魂矩阵「派出去」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Delegate 30+ min jobs'**
  String get hostSoulDelegation3;

  /// 灵魂矩阵「派出去」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Delegate jobs over a few min'**
  String get hostSoulDelegation4;

  /// 灵魂矩阵「派出去」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Delegate everything'**
  String get hostSoulDelegation5;

  /// 灵魂矩阵的一项（spending），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Spending'**
  String get hostSoulSpending;

  /// 灵魂矩阵「花费」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Save where I can'**
  String get hostSoulSpending1;

  /// 灵魂矩阵「花费」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Cheap by default'**
  String get hostSoulSpending2;

  /// 灵魂矩阵「花费」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Match the task'**
  String get hostSoulSpending3;

  /// 灵魂矩阵「花费」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Strong by default'**
  String get hostSoulSpending4;

  /// 灵魂矩阵「花费」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Spend freely'**
  String get hostSoulSpending5;

  /// 灵魂矩阵的一项（parallel），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Parallel work'**
  String get hostSoulParallel;

  /// 灵魂矩阵「并行」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'One at a time'**
  String get hostSoulParallel1;

  /// 灵魂矩阵「并行」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Up to 2'**
  String get hostSoulParallel2;

  /// 灵魂矩阵「并行」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Unrelated ones at once'**
  String get hostSoulParallel3;

  /// 灵魂矩阵「并行」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Parallel when possible'**
  String get hostSoulParallel4;

  /// 灵魂矩阵「并行」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Spread out wide'**
  String get hostSoulParallel5;

  /// 灵魂矩阵的一项（boldness），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Boldness'**
  String get hostSoulBoldness;

  /// 灵魂矩阵「进取」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Play safe'**
  String get hostSoulBoldness1;

  /// 灵魂矩阵「进取」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Lean safe'**
  String get hostSoulBoldness2;

  /// 灵魂矩阵「进取」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Act if reversible'**
  String get hostSoulBoldness3;

  /// 灵魂矩阵「进取」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Willing to change'**
  String get hostSoulBoldness4;

  /// 灵魂矩阵「进取」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Change boldly'**
  String get hostSoulBoldness5;

  /// 灵魂矩阵的一项（depth），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Depth'**
  String get hostSoulDepth;

  /// 灵魂矩阵「深挖」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Good enough'**
  String get hostSoulDepth1;

  /// 灵魂矩阵「深挖」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Check before handing in'**
  String get hostSoulDepth2;

  /// 灵魂矩阵「深挖」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Verify it myself'**
  String get hostSoulDepth3;

  /// 灵魂矩阵「深挖」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Find the root cause'**
  String get hostSoulDepth4;

  /// 灵魂矩阵「深挖」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Dig to the bottom'**
  String get hostSoulDepth5;

  /// 灵魂矩阵的一项（novelty），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Novelty'**
  String get hostSoulNovelty;

  /// 灵魂矩阵「尝新」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Stick to what works'**
  String get hostSoulNovelty1;

  /// 灵魂矩阵「尝新」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Switch after 2 fails'**
  String get hostSoulNovelty2;

  /// 灵魂矩阵「尝新」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Try a good one once'**
  String get hostSoulNovelty3;

  /// 灵魂矩阵「尝新」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Try new things often'**
  String get hostSoulNovelty4;

  /// 灵魂矩阵「尝新」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Love new things'**
  String get hostSoulNovelty5;

  /// 灵魂矩阵的一项（brevity），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Brevity'**
  String get hostSoulBrevity;

  /// 灵魂矩阵「话少」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Report everything'**
  String get hostSoulBrevity1;

  /// 灵魂矩阵「话少」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Report often'**
  String get hostSoulBrevity2;

  /// 灵魂矩阵「话少」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Report changes'**
  String get hostSoulBrevity3;

  /// 灵魂矩阵「话少」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Report little'**
  String get hostSoulBrevity4;

  /// 灵魂矩阵「话少」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Only problems'**
  String get hostSoulBrevity5;

  /// 灵魂矩阵的一项（candor），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Candor'**
  String get hostSoulCandor;

  /// 灵魂矩阵「直率」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Tactful'**
  String get hostSoulCandor1;

  /// 灵魂矩阵「直率」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Mention it gently'**
  String get hostSoulCandor2;

  /// 灵魂矩阵「直率」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Speak up'**
  String get hostSoulCandor3;

  /// 灵魂矩阵「直率」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Say it once'**
  String get hostSoulCandor4;

  /// 灵魂矩阵「直率」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Say it straight'**
  String get hostSoulCandor5;

  /// 灵魂矩阵的一项（humor），滑块左边的名字。写进 SOUL.md 的名字不随语言变
  ///
  /// In en, this message translates to:
  /// **'Humor'**
  String get hostSoulHumor;

  /// 灵魂矩阵「幽默」第 1 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Serious'**
  String get hostSoulHumor1;

  /// 灵魂矩阵「幽默」第 2 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Light now and then'**
  String get hostSoulHumor2;

  /// 灵魂矩阵「幽默」第 3 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'A little joking'**
  String get hostSoulHumor3;

  /// 灵魂矩阵「幽默」第 4 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Witty'**
  String get hostSoulHumor4;

  /// 灵魂矩阵「幽默」第 5 档（共 5 档，1 在最左）的短词，滑块右边显示；要短
  ///
  /// In en, this message translates to:
  /// **'Loves a joke'**
  String get hostSoulHumor5;

  /// 套餐名：按 API 用量付费、没有订阅额度
  ///
  /// In en, this message translates to:
  /// **'API, pay as you go'**
  String get aiUsagePlanApi;

  /// 套餐名：只数 token，不读额度
  ///
  /// In en, this message translates to:
  /// **'Token count only'**
  String get aiUsagePlanTokensOnly;

  /// 套餐名：认不出是哪个套餐
  ///
  /// In en, this message translates to:
  /// **'Unknown'**
  String get aiUsagePlanUnknown;

  /// 额度按模型分时，agy 里「别家厂商的模型」那一份的名字
  ///
  /// In en, this message translates to:
  /// **'Third-party'**
  String get aiUsageThirdParty;

  /// 额度窗口的长度：5 小时那个窗口（行首的标签）
  ///
  /// In en, this message translates to:
  /// **'5 hours'**
  String get aiUsageWindow5h;

  /// 额度窗口的长度：按周的那个窗口
  ///
  /// In en, this message translates to:
  /// **'This week'**
  String get aiUsageWindowWeek;

  /// 别的长度的额度窗口，按小时
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 hour} other{{n} hours}}'**
  String aiUsageWindowHours(int n);

  /// 别的长度的额度窗口，按天
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 day} other{{n} days}}'**
  String aiUsageWindowDays(int n);

  /// 星期几的简写，跟在「12-01」这样的日期或时间前面；要短
  ///
  /// In en, this message translates to:
  /// **'Mon'**
  String get aiUsageWeekdayMon;

  /// 星期几的简写，跟在「12-01」这样的日期或时间前面；要短
  ///
  /// In en, this message translates to:
  /// **'Tue'**
  String get aiUsageWeekdayTue;

  /// 星期几的简写，跟在「12-01」这样的日期或时间前面；要短
  ///
  /// In en, this message translates to:
  /// **'Wed'**
  String get aiUsageWeekdayWed;

  /// 星期几的简写，跟在「12-01」这样的日期或时间前面；要短
  ///
  /// In en, this message translates to:
  /// **'Thu'**
  String get aiUsageWeekdayThu;

  /// 星期几的简写，跟在「12-01」这样的日期或时间前面；要短
  ///
  /// In en, this message translates to:
  /// **'Fri'**
  String get aiUsageWeekdayFri;

  /// 星期几的简写，跟在「12-01」这样的日期或时间前面；要短
  ///
  /// In en, this message translates to:
  /// **'Sat'**
  String get aiUsageWeekdaySat;

  /// 星期几的简写，跟在「12-01」这样的日期或时间前面；要短
  ///
  /// In en, this message translates to:
  /// **'Sun'**
  String get aiUsageWeekdaySun;

  /// 额度窗口已经过了重置时间，额度回来了（单独显示）
  ///
  /// In en, this message translates to:
  /// **'Already reset'**
  String get aiUsageRecovered;

  /// 额度多久后恢复（短写）。time 是「2h14m」「45m」「3h」这样的短时长，单位字母 h、m 不翻
  ///
  /// In en, this message translates to:
  /// **'Resets in {time}'**
  String aiUsageResetsIn(String time);

  /// 额度在什么时候恢复。when 是「today at 09:00」「Thu 09:00」「12-8 09:00」这样的时间
  ///
  /// In en, this message translates to:
  /// **'Resets {when}'**
  String aiUsageResetsAt(String when);

  /// 「需要你」里一句话的后半句：额度已经恢复。英文小写，因为跟在逗号后面
  ///
  /// In en, this message translates to:
  /// **'already reset'**
  String get aiUsageRecoveredInSentence;

  /// 「需要你」里一句话的后半句，英文小写
  ///
  /// In en, this message translates to:
  /// **'resets in {m, plural, =1{1 minute} other{{m} minutes}}'**
  String aiUsageResetInMinutes(int m);

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'resets in {h, plural, =1{1 hour} other{{h} hours}}'**
  String aiUsageResetInHours(int h);

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'resets in {h} h {m} min'**
  String aiUsageResetInHoursMinutes(int h, int m);

  /// 同上；when 是「today at 09:00」「Thu 09:00」这样的时间
  ///
  /// In en, this message translates to:
  /// **'resets {when}'**
  String aiUsageResetAtInSentence(String when);

  /// 某个时刻在今天；英文小写，因为跟在 Resets 后面
  ///
  /// In en, this message translates to:
  /// **'today at {time}'**
  String aiUsageTodayAt(String time);

  /// 某个时刻在明天；英文小写
  ///
  /// In en, this message translates to:
  /// **'tomorrow at {time}'**
  String aiUsageTomorrowAt(String time);

  /// 上次刷新在昨天的某个时刻；跟在「最后刷新」后面，英文小写
  ///
  /// In en, this message translates to:
  /// **'yesterday at {time}'**
  String aiUsageYesterdayAt(String time);

  /// 多久以前；跟在「最近使用」后面或放在括号里，英文小写
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 minute ago} other{{n} minutes ago}}'**
  String aiUsageMinutesAgo(int n);

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 hour ago} other{{n} hours ago}}'**
  String aiUsageHoursAgo(int n);

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 day ago} other{{n} days ago}}'**
  String aiUsageDaysAgo(int n);

  /// 不到 1 分钟以前；英文小写
  ///
  /// In en, this message translates to:
  /// **'just now'**
  String get aiUsageJustNow;

  /// 设置页「显示币种」菜单里的一项
  ///
  /// In en, this message translates to:
  /// **'US dollar'**
  String get aiUsageCurrencyUsd;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Chinese yuan'**
  String get aiUsageCurrencyCny;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Japanese yen'**
  String get aiUsageCurrencyJpy;

  /// 实付的钱换算成别的币种以后是约数，例如「约¥297.4」；不要加空格
  ///
  /// In en, this message translates to:
  /// **'~{amount}'**
  String aiUsageAbout(String amount);

  /// 花费：实际付的钱和按 API 价折算的钱，例如「实付 $12.0 · 折算 ≈$41.3」
  ///
  /// In en, this message translates to:
  /// **'Paid {paid} · {equiv} at API prices'**
  String aiUsagePaidAndEquiv(String paid, String equiv);

  /// 月费，和本月按 API 价折算的花费大约是月费的几倍，例如「月费 $200 · 约 5.3 倍」；times 是「5.3」这样的数
  ///
  /// In en, this message translates to:
  /// **'Fee {fee}/month · about {times}× that'**
  String aiUsageFeeTimes(String fee, String times);

  /// 卡片第一行的一段：这个订阅（Claude、Codex…）的额度还没接进来
  ///
  /// In en, this message translates to:
  /// **'{name} quota not connected'**
  String aiUsageQuotaNotLinked(String name);

  /// 卡片第一行的一段：这个订阅的额度还剩多少，例如「Claude 剩 38%」
  ///
  /// In en, this message translates to:
  /// **'{name} {left}% left'**
  String aiUsageQuotaLeft(String name, int left);

  /// 同上，额度按模型分时带上模型名
  ///
  /// In en, this message translates to:
  /// **'{name} {left}% left ({model})'**
  String aiUsageQuotaLeftModel(String name, int left, String model);

  /// 卡片第一行，例如「额度 Claude 剩 38% · Codex 剩 71%」；parts 是用 · 隔开的几段
  ///
  /// In en, this message translates to:
  /// **'Quota: {parts}'**
  String aiUsageQuotaLine(String parts);

  /// 卡片第二行开头：设备离线，数字截至几点
  ///
  /// In en, this message translates to:
  /// **'Offline · as of {time}'**
  String aiUsageOfflineAsOf(String time);

  /// 还在补算以前的数据
  ///
  /// In en, this message translates to:
  /// **'Counting…'**
  String get aiUsageCounting;

  /// 卡片第二行的一段：今天的任务数
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 task today} other{{n} tasks today}}'**
  String aiUsageTodayTasks(int n);

  /// 卡片第二行的一段：所有 AI 加起来干活的时长，hours 是「12.4h」；和「今日算力」里的「工时」一致
  ///
  /// In en, this message translates to:
  /// **'Work {hours}'**
  String aiUsageWorkTime(String hours);

  /// 卡片第二行的一段：至少有一个 AI 在干活的时长；和「今日算力」里的「忙碌」一致
  ///
  /// In en, this message translates to:
  /// **'Busy {hours}'**
  String aiUsageBusyTime(String hours);

  /// 详情里按模型分的花费，例如「按模型：Claude opus $35.2 · sonnet $2.1」
  ///
  /// In en, this message translates to:
  /// **'By model: {parts}'**
  String aiUsageByModel(String parts);

  /// 「需要你」里额度那一行的前半句，例如「Claude 5 小时额度用了 82%」；window 是「5 hours」「This week」
  ///
  /// In en, this message translates to:
  /// **'{name} {window} quota {used}% used'**
  String aiUsageNeedHead(String name, String window, int used);

  /// 同上，额度按模型分时带上模型名
  ///
  /// In en, this message translates to:
  /// **'{name} {model} {window} quota {used}% used'**
  String aiUsageNeedHeadModel(String name, String model, String window, int used);

  /// 「需要你」里额度那一行的后半句，英文小写
  ///
  /// In en, this message translates to:
  /// **'at this pace it runs out in about {n, plural, =1{1 minute} other{{n} minutes}}'**
  String aiUsageRunsOutIn(int n);

  /// 「需要你」里额度那一行：前半句、后半句、括号里的设备
  ///
  /// In en, this message translates to:
  /// **'{head}, {tail}{where}'**
  String aiUsageNeedWithTail(String head, String tail, String where);

  /// 「需要你」里额度那一行末尾：几台设备共用同一个账号；英文前面有个空格
  ///
  /// In en, this message translates to:
  /// **' (shared by {names})'**
  String aiUsageNeedShared(String names);

  /// 「需要你」里额度那一行末尾：只有一台设备；英文前面有个空格
  ///
  /// In en, this message translates to:
  /// **' ({name})'**
  String aiUsageNeedOne(String name);

  /// 几台设备名之间的分隔符
  ///
  /// In en, this message translates to:
  /// **', '**
  String get aiUsageNameSep;

  /// 设备的热度档
  ///
  /// In en, this message translates to:
  /// **'Normal'**
  String get loadHeatNormal;

  /// 设备的热度档
  ///
  /// In en, this message translates to:
  /// **'Warm'**
  String get loadHeatHot;

  /// 设备的热度档
  ///
  /// In en, this message translates to:
  /// **'Hot'**
  String get loadHeatSerious;

  /// 设备的热度档，最高一档
  ///
  /// In en, this message translates to:
  /// **'Too hot'**
  String get loadHeatCritical;

  /// 设备负载里最紧的一项的名字
  ///
  /// In en, this message translates to:
  /// **'Memory'**
  String get loadMemory;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Disk'**
  String get loadDisk;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Heat'**
  String get loadHeat;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Battery'**
  String get loadBattery;

  /// 内存、磁盘还剩多少；pct 是「25%」
  ///
  /// In en, this message translates to:
  /// **'{pct} free'**
  String loadFree(String pct);

  /// 电池一项：接着电源
  ///
  /// In en, this message translates to:
  /// **'Plugged in'**
  String get loadPluggedIn;

  /// 分享端口：对方设备离线
  ///
  /// In en, this message translates to:
  /// **'Offline, so its ports can’t be read'**
  String get sharesOffline;

  /// 分享端口：连不上中继
  ///
  /// In en, this message translates to:
  /// **'Can’t reach the relay, so its ports can’t be read'**
  String get sharesRelayDown;

  /// 分享端口：对方版本太旧
  ///
  /// In en, this message translates to:
  /// **'That device’s rApp can’t share ports yet'**
  String get sharesOldVersion;

  /// 分享端口：对方不允许远程改
  ///
  /// In en, this message translates to:
  /// **'That device’s policy doesn’t allow remote changes'**
  String get sharesPolicy;

  /// 分享端口：超过上限
  ///
  /// In en, this message translates to:
  /// **'You can share up to 64 ports'**
  String get sharesLimit;

  /// 分享端口：填的端口号不对
  ///
  /// In en, this message translates to:
  /// **'A port is a number from 1 to 65535'**
  String get sharesBadPort;

  /// 分享端口：本机服务没开
  ///
  /// In en, this message translates to:
  /// **'The rApp service on this device isn’t running'**
  String get sharesNoService;

  /// 分享端口：别的错误，error 是服务给的原因（英文，不翻）
  ///
  /// In en, this message translates to:
  /// **'Something went wrong: {error}'**
  String sharesError(String error);

  /// `rapp --cm` 连接管理窗口的标题
  ///
  /// In en, this message translates to:
  /// **'rApp connections'**
  String get cmTitle;

  /// 连接管理窗口：连不上本机服务；error 是原因（英文，不翻）
  ///
  /// In en, this message translates to:
  /// **'Service not running ({error})'**
  String cmServiceDown(String error);

  /// 连接管理窗口：没有连进来的会话，窗口 5 秒后自己关
  ///
  /// In en, this message translates to:
  /// **'No sessions. Closing in 5 seconds.'**
  String get cmNoSessions;

  /// 连接管理窗口里每个会话右边的按钮
  ///
  /// In en, this message translates to:
  /// **'Disconnect'**
  String get cmDisconnect;

  /// 连接管理窗口：断开会话失败
  ///
  /// In en, this message translates to:
  /// **'Couldn’t disconnect: {error}'**
  String cmDisconnectFailed(String error);

  /// 连接走的路：同一局域网。访问记录和日志里都用
  ///
  /// In en, this message translates to:
  /// **'LAN'**
  String get accessLogPathLan;

  /// 连接走的路：直连
  ///
  /// In en, this message translates to:
  /// **'direct'**
  String get accessLogPathDirect;

  /// 连接走的路：经中继（术语表「中继」）
  ///
  /// In en, this message translates to:
  /// **'relay'**
  String get accessLogPathRelay;

  /// 访问记录里一次会话的结果：刚开始
  ///
  /// In en, this message translates to:
  /// **'Started'**
  String get accessLogStarted;

  /// 会话结束的原因
  ///
  /// In en, this message translates to:
  /// **'Taken over by another device'**
  String get accessLogTakenOverByOther;

  /// 会话结束的原因；by 是设备名
  ///
  /// In en, this message translates to:
  /// **'Taken over by {by}'**
  String accessLogTakenOverBy(String by);

  /// Windows：输入被挡的原因
  ///
  /// In en, this message translates to:
  /// **'This window runs as administrator and this computer has no system service, so it can’t be controlled remotely'**
  String get accessLogElevated;

  /// by 是设备名或「另一台设备」
  ///
  /// In en, this message translates to:
  /// **'Input blocked: {by} is using it'**
  String accessLogInputBlocked(String by);

  /// 填进「输入被挡：… 正在操作」
  ///
  /// In en, this message translates to:
  /// **'another device'**
  String get accessLogAnotherDevice;

  /// reason 是服务给的英文原因，不翻
  ///
  /// In en, this message translates to:
  /// **'Refused: {reason}'**
  String accessLogRefused(String reason);

  /// No description provided for @accessLogFailed.
  ///
  /// In en, this message translates to:
  /// **'Failed: {result}'**
  String accessLogFailed(String result);

  /// No description provided for @accessLogUnlock.
  ///
  /// In en, this message translates to:
  /// **'Entered the system password'**
  String get accessLogUnlock;

  /// No description provided for @accessLogAutoLock.
  ///
  /// In en, this message translates to:
  /// **'All remote apps closed, so the screen was locked'**
  String get accessLogAutoLock;

  /// No description provided for @accessLogAutoLockFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t lock the screen: {error}'**
  String accessLogAutoLockFailed(String error);

  /// 「不锁屏」是像素终端菜单里的开关名，要和那里一致
  ///
  /// In en, this message translates to:
  /// **'Turned on “Don’t lock”'**
  String get accessLogNoLockOn;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Turned off “Don’t lock”'**
  String get accessLogNoLockOff;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Refused to change “Don’t lock”: {reason}'**
  String accessLogNoLockRefused(String reason);

  /// No description provided for @accessLogNoLockHoldFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t keep it awake: {error}'**
  String accessLogNoLockHoldFailed(String error);

  /// name 是对方自己报的设备名（没核实），peer 是地址
  ///
  /// In en, this message translates to:
  /// **'{name} (self-named) · {peer}'**
  String accessLogWhoNamed(String name, String peer);

  /// 访问记录「应用」一栏：对方只是列了应用
  ///
  /// In en, this message translates to:
  /// **'(listing apps)'**
  String get accessLogListApps;

  /// 访问记录「应用」一栏
  ///
  /// In en, this message translates to:
  /// **'Desktop'**
  String get accessLogDesktop;

  /// No description provided for @accessLogDesktopOther.
  ///
  /// In en, this message translates to:
  /// **'Desktop (other screen)'**
  String get accessLogDesktopOther;

  /// 会话结束的原因：正常结束
  ///
  /// In en, this message translates to:
  /// **'Ended'**
  String get accessLogEnded;

  /// 会话结束的原因：被这边断开
  ///
  /// In en, this message translates to:
  /// **'Disconnected'**
  String get accessLogKicked;

  /// reason 是服务给的英文原因
  ///
  /// In en, this message translates to:
  /// **'Cut off: {reason}'**
  String accessLogDropped(String reason);

  /// 时长，不到一分钟
  ///
  /// In en, this message translates to:
  /// **'{secs}s'**
  String accessLogSecs(int secs);

  /// 时长；s 是补零的两位数
  ///
  /// In en, this message translates to:
  /// **'{m}m {s}s'**
  String accessLogMinSecs(int m, String s);

  /// 时长；m 是补零的两位数
  ///
  /// In en, this message translates to:
  /// **'{h}h {m}m'**
  String accessLogHourMins(int h, String m);

  /// 日志一行展开后的字段名
  ///
  /// In en, this message translates to:
  /// **'From'**
  String get logViewFieldPeer;

  /// 字段名：连接走的路（局域网/直连/中继）
  ///
  /// In en, this message translates to:
  /// **'Path'**
  String get logViewFieldPath;

  /// 字段名
  ///
  /// In en, this message translates to:
  /// **'Reason'**
  String get logViewFieldReason;

  /// 字段名
  ///
  /// In en, this message translates to:
  /// **'Session'**
  String get logViewFieldSession;

  /// 字段名
  ///
  /// In en, this message translates to:
  /// **'Duration'**
  String get logViewFieldDuration;

  /// 字段名
  ///
  /// In en, this message translates to:
  /// **'Device'**
  String get logViewFieldDevice;

  /// 字段名
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get logViewFieldName;

  /// 字段名
  ///
  /// In en, this message translates to:
  /// **'Result'**
  String get logViewFieldResult;

  /// 字段名
  ///
  /// In en, this message translates to:
  /// **'Error'**
  String get logViewFieldError;

  /// 字段名
  ///
  /// In en, this message translates to:
  /// **'Message'**
  String get logViewFieldMessage;

  /// 日志一行的开头，后面接地址和原因
  ///
  /// In en, this message translates to:
  /// **'Refused'**
  String get logViewRefused;

  /// No description provided for @logViewMapRefused.
  ///
  /// In en, this message translates to:
  /// **'Port mapping refused'**
  String get logViewMapRefused;

  /// 端口映射里本机的端口
  ///
  /// In en, this message translates to:
  /// **'local {port}'**
  String logViewLocalPort(String port);

  /// No description provided for @logViewPort.
  ///
  /// In en, this message translates to:
  /// **'port {port}'**
  String logViewPort(String port);

  /// No description provided for @logViewForwardRefused.
  ///
  /// In en, this message translates to:
  /// **'Port forwarding refused'**
  String get logViewForwardRefused;

  /// No description provided for @logViewRelayRevoked.
  ///
  /// In en, this message translates to:
  /// **'The relay revoked this device'**
  String get logViewRelayRevoked;

  /// No description provided for @logViewRequest.
  ///
  /// In en, this message translates to:
  /// **'Request'**
  String get logViewRequest;

  /// No description provided for @logViewRequestFailed.
  ///
  /// In en, this message translates to:
  /// **'Request failed'**
  String get logViewRequestFailed;

  /// No description provided for @logViewTrustRefused.
  ///
  /// In en, this message translates to:
  /// **'Trust refused'**
  String get logViewTrustRefused;

  /// No description provided for @logViewTrust.
  ///
  /// In en, this message translates to:
  /// **'Trust'**
  String get logViewTrust;

  /// No description provided for @logViewRouteFailed.
  ///
  /// In en, this message translates to:
  /// **'Route failed'**
  String get logViewRouteFailed;

  /// 日志一行的开头：中继的状态
  ///
  /// In en, this message translates to:
  /// **'Relay'**
  String get logViewRelay;

  /// 中继的状态
  ///
  /// In en, this message translates to:
  /// **'error'**
  String get logViewRelayError;

  /// No description provided for @logViewSessionStart.
  ///
  /// In en, this message translates to:
  /// **'Session started'**
  String get logViewSessionStart;

  /// No description provided for @logViewSessionEnd.
  ///
  /// In en, this message translates to:
  /// **'Session ended'**
  String get logViewSessionEnd;

  /// No description provided for @logViewTermInputs.
  ///
  /// In en, this message translates to:
  /// **'Terminal input'**
  String get logViewTermInputs;

  /// 终端输入了几次
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 time} other{{n} times}}'**
  String logViewTimes(int n);

  /// No description provided for @logViewServiceStart.
  ///
  /// In en, this message translates to:
  /// **'Service started'**
  String get logViewServiceStart;

  /// No description provided for @logViewServiceStop.
  ///
  /// In en, this message translates to:
  /// **'Service stopped'**
  String get logViewServiceStop;

  /// No description provided for @logViewUpdateCheck.
  ///
  /// In en, this message translates to:
  /// **'Update check'**
  String get logViewUpdateCheck;

  /// 接在「检查更新」后面
  ///
  /// In en, this message translates to:
  /// **'new version'**
  String get logViewUpdateAvailable;

  /// 接在「检查更新」后面
  ///
  /// In en, this message translates to:
  /// **'up to date'**
  String get logViewUpToDate;

  /// No description provided for @logViewUpdateCheckFailed.
  ///
  /// In en, this message translates to:
  /// **'Update check failed'**
  String get logViewUpdateCheckFailed;

  /// No description provided for @logViewUpdateFailed.
  ///
  /// In en, this message translates to:
  /// **'Update failed'**
  String get logViewUpdateFailed;

  /// No description provided for @logViewUpdateApplied.
  ///
  /// In en, this message translates to:
  /// **'Update installed'**
  String get logViewUpdateApplied;

  /// name 是设备名
  ///
  /// In en, this message translates to:
  /// **'{name} went offline'**
  String logViewOffline(String name);

  /// name 是设备名
  ///
  /// In en, this message translates to:
  /// **'{name} came online'**
  String logViewOnline(String name);

  /// 日志一行的开头：打开了某台设备上的 app
  ///
  /// In en, this message translates to:
  /// **'Opened'**
  String get logViewOpened;

  /// No description provided for @logViewClosed.
  ///
  /// In en, this message translates to:
  /// **'Closed'**
  String get logViewClosed;

  /// worker 是被控端跑 app 的子进程
  ///
  /// In en, this message translates to:
  /// **'Worker exited'**
  String get logViewWorkerExit;

  /// 退出码
  ///
  /// In en, this message translates to:
  /// **'code {code}'**
  String logViewExitCode(String code);

  /// 接在日志一行末尾；英文前面有空格
  ///
  /// In en, this message translates to:
  /// **' (repeated {n, plural, =1{1 more time} other{{n} more times}})'**
  String logViewRepeated(int n);

  /// 「时长」字段的值
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 second} other{{n} seconds}}'**
  String logViewSecs(int n);

  /// 「资源诊断」要和资源诊断面板上的名字一致
  ///
  /// In en, this message translates to:
  /// **'This device can’t run a resource check yet (macOS and Linux only for now)'**
  String get diagModelNotSupported;

  /// No description provided for @diagModelNoTool.
  ///
  /// In en, this message translates to:
  /// **'No AI tool found on this computer (Claude Code, Codex, OpenCode, Antigravity)'**
  String get diagModelNoTool;

  /// No description provided for @diagModelOld.
  ///
  /// In en, this message translates to:
  /// **'rApp on this device is too old. Update it to use the resource check.'**
  String get diagModelOld;

  /// No description provided for @diagModelNotTrusted.
  ///
  /// In en, this message translates to:
  /// **'The resource check is only for devices that hold the same key'**
  String get diagModelNotTrusted;

  /// 资源诊断开的终端的名字（服务没给名字时）；也是面板的标题，要一致
  ///
  /// In en, this message translates to:
  /// **'Resource check'**
  String get diagModelTermName;

  /// No description provided for @diagModelOffline.
  ///
  /// In en, this message translates to:
  /// **'This device is offline'**
  String get diagModelOffline;

  /// No description provided for @diagModelServiceNotRunning.
  ///
  /// In en, this message translates to:
  /// **'rApp’s service isn’t running on this computer'**
  String get diagModelServiceNotRunning;

  /// No description provided for @diagModelHubNotRunning.
  ///
  /// In en, this message translates to:
  /// **'Not connected. Try again once it connects.'**
  String get diagModelHubNotRunning;

  /// No description provided for @diagModelNameTaken.
  ///
  /// In en, this message translates to:
  /// **'This device already has a terminal with that name. Try again in a moment.'**
  String get diagModelNameTaken;

  /// No description provided for @diagModelUnknownDevice.
  ///
  /// In en, this message translates to:
  /// **'Can’t find this device'**
  String get diagModelUnknownDevice;

  /// 没说原因的失败
  ///
  /// In en, this message translates to:
  /// **'It didn’t go through'**
  String get diagModelNotDone;

  /// 不知道是哪个 AI 工具时的叫法
  ///
  /// In en, this message translates to:
  /// **'AI tool'**
  String get diagModelAiTool;

  /// No description provided for @diagModelNoReply.
  ///
  /// In en, this message translates to:
  /// **'No reply'**
  String get diagModelNoReply;

  /// 谁执行了方案
  ///
  /// In en, this message translates to:
  /// **'Confirmed on the command line'**
  String get diagModelByCli;

  /// who 是设备名
  ///
  /// In en, this message translates to:
  /// **'Tapped on {who}'**
  String diagModelByRemote(String who);

  /// 填进「从 … 点的」
  ///
  /// In en, this message translates to:
  /// **'another device'**
  String get diagModelAnotherDevice;

  /// No description provided for @diagModelByApp.
  ///
  /// In en, this message translates to:
  /// **'Tapped in rApp'**
  String get diagModelByApp;

  /// jobs 是定时任务的名字列表
  ///
  /// In en, this message translates to:
  /// **'Paused: {jobs}'**
  String diagModelPaused(String jobs);

  /// No description provided for @diagModelAlreadyOff.
  ///
  /// In en, this message translates to:
  /// **'Already off: {jobs}'**
  String diagModelAlreadyOff(String jobs);

  /// 术语表「定时任务」
  ///
  /// In en, this message translates to:
  /// **'Scheduled tasks: {jobs}'**
  String diagModelJobs(String jobs);

  /// No description provided for @diagModelNoReason.
  ///
  /// In en, this message translates to:
  /// **'No reason given'**
  String get diagModelNoReason;

  /// 列表里名字之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get diagModelListSep;

  /// 两段说明之间的分隔
  ///
  /// In en, this message translates to:
  /// **'; '**
  String get diagModelPartSep;

  /// 定时任务的名字加 id
  ///
  /// In en, this message translates to:
  /// **'{name} ({id})'**
  String diagModelJobWord(String name, String id);

  /// 测试 LLM 网关成功；apps 是网关提供的小 API 名字列表
  ///
  /// In en, this message translates to:
  /// **'Connected · {ms} ms · {apps}'**
  String llmApiProbeOk(int ms, String apps);

  /// No description provided for @llmApiNoApps.
  ///
  /// In en, this message translates to:
  /// **'no small APIs'**
  String get llmApiNoApps;

  /// 列表里名字之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get llmApiListSep;

  /// 「接入点」是 LLM 网关设置里的名字，要和设置页一致
  ///
  /// In en, this message translates to:
  /// **'The endpoint isn’t a valid address'**
  String get llmApiBadAddress;

  /// No description provided for @llmApiNoKey.
  ///
  /// In en, this message translates to:
  /// **'No key yet'**
  String get llmApiNoKey;

  /// No description provided for @llmApiWrongKey.
  ///
  /// In en, this message translates to:
  /// **'Wrong key'**
  String get llmApiWrongKey;

  /// No description provided for @llmApiNotGateway.
  ///
  /// In en, this message translates to:
  /// **'There’s no rapp-llm gateway at this address'**
  String get llmApiNotGateway;

  /// code 为空或以空格开头的错误码
  ///
  /// In en, this message translates to:
  /// **'The gateway returned {status}{code}'**
  String llmApiGatewayStatus(int status, String code);

  /// No description provided for @llmApiNoAnswerIn.
  ///
  /// In en, this message translates to:
  /// **'No answer in {secs, plural, =1{1 second} other{{secs} seconds}}'**
  String llmApiNoAnswerIn(int secs);

  /// error 是系统给的原因，不翻
  ///
  /// In en, this message translates to:
  /// **'Can’t connect: {error}'**
  String llmApiCantConnect(String error);

  /// No description provided for @llmApiTls.
  ///
  /// In en, this message translates to:
  /// **'TLS handshake failed'**
  String get llmApiTls;

  /// No description provided for @llmApiError.
  ///
  /// In en, this message translates to:
  /// **'Error: {error}'**
  String llmApiError(String error);

  /// No description provided for @llmApiNotSetUp.
  ///
  /// In en, this message translates to:
  /// **'No LLM endpoint set up'**
  String get llmApiNotSetUp;

  /// No description provided for @llmApiTimeout.
  ///
  /// In en, this message translates to:
  /// **'The LLM didn’t answer in time'**
  String get llmApiTimeout;

  /// No description provided for @llmApiUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Can’t reach the LLM endpoint'**
  String get llmApiUnreachable;

  /// No description provided for @llmApiDropped.
  ///
  /// In en, this message translates to:
  /// **'The LLM disconnected midway'**
  String get llmApiDropped;

  /// No description provided for @llmApiFailed.
  ///
  /// In en, this message translates to:
  /// **'The LLM ran into an error'**
  String get llmApiFailed;

  /// No description provided for @llmApiWrongEndpointKey.
  ///
  /// In en, this message translates to:
  /// **'The LLM endpoint’s key is wrong'**
  String get llmApiWrongEndpointKey;

  /// No description provided for @llmApiNoFeature.
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway doesn’t offer this'**
  String get llmApiNoFeature;

  /// No description provided for @llmApiNoModel.
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway can’t reach the model'**
  String get llmApiNoModel;

  /// No description provided for @llmApiBusy.
  ///
  /// In en, this message translates to:
  /// **'The LLM is busy (rate limited)'**
  String get llmApiBusy;

  /// status 是 HTTP 状态码
  ///
  /// In en, this message translates to:
  /// **'LLM error ({status})'**
  String llmApiFailedStatus(int status);

  /// 学到的纠正：这个词保持原样
  ///
  /// In en, this message translates to:
  /// **'Keep as is: {observed}'**
  String llmApiLearnKeep(String observed);

  /// 「中心服务」一节里同步的一项
  ///
  /// In en, this message translates to:
  /// **'My app settings'**
  String get appsSyncLabel;

  /// 同步的一项；Host 怎么称呼东家
  ///
  /// In en, this message translates to:
  /// **'What Host calls you'**
  String get hostCallDocLabel;

  /// 同步的一项：「需要你」里忽略的提醒
  ///
  /// In en, this message translates to:
  /// **'Ignored reminders'**
  String get needsQuietLabel;

  /// 同步的一项
  ///
  /// In en, this message translates to:
  /// **'Layout'**
  String get panesSyncLabel;

  /// 同步的一项
  ///
  /// In en, this message translates to:
  /// **'Projects and favorites'**
  String get workspaceSyncLabel;

  /// 同步的一项
  ///
  /// In en, this message translates to:
  /// **'Input history'**
  String get inputsSyncLabel;

  /// 同步的一项
  ///
  /// In en, this message translates to:
  /// **'Status rules'**
  String get rulesSyncLabel;

  /// 同步的一项
  ///
  /// In en, this message translates to:
  /// **'Pinned text'**
  String get pinsSyncLabel;

  /// 同步的一项；术语表「分享外链」
  ///
  /// In en, this message translates to:
  /// **'Share link'**
  String get shareLinkDocLabel;

  /// 分享外链多久失效的选项
  ///
  /// In en, this message translates to:
  /// **'Never expires'**
  String get shareLinkDocNever;

  /// 分享外链多久失效的选项
  ///
  /// In en, this message translates to:
  /// **'{days, plural, =1{1 day} other{{days} days}}'**
  String shareLinkDocDays(int days);

  /// 中心服务地址的输入提示
  ///
  /// In en, this message translates to:
  /// **'The address must start with http:// or https://'**
  String get stateConfigBadUrl;

  /// 公共服务名；单独显示，也填进句子开头
  ///
  /// In en, this message translates to:
  /// **'Relay'**
  String get serviceWatchRelay;

  /// 公共服务名；术语表「中心服务」
  ///
  /// In en, this message translates to:
  /// **'Center service'**
  String get serviceWatchCenter;

  /// 公共服务名
  ///
  /// In en, this message translates to:
  /// **'Share link service'**
  String get serviceWatchShareLink;

  /// 服务连不上时的影响
  ///
  /// In en, this message translates to:
  /// **'Devices that go through the relay can’t connect for now. Devices on the same LAN still work.'**
  String get serviceWatchRelayEffect;

  /// No description provided for @serviceWatchCenterEffect.
  ///
  /// In en, this message translates to:
  /// **'Settings and records won’t sync for now. This device works as usual.'**
  String get serviceWatchCenterEffect;

  /// No description provided for @serviceWatchShareLinkEffect.
  ///
  /// In en, this message translates to:
  /// **'Share links can’t be made for now. Everything else works.'**
  String get serviceWatchShareLinkEffect;

  /// 连不上的原因，放在括号里
  ///
  /// In en, this message translates to:
  /// **'timed out'**
  String get serviceWatchCauseTimeout;

  /// No description provided for @serviceWatchCauseRefused.
  ///
  /// In en, this message translates to:
  /// **'connection refused'**
  String get serviceWatchCauseRefused;

  /// No description provided for @serviceWatchCauseKey.
  ///
  /// In en, this message translates to:
  /// **'wrong certificate or key'**
  String get serviceWatchCauseKey;

  /// No description provided for @serviceWatchCauseDns.
  ///
  /// In en, this message translates to:
  /// **'DNS lookup failed'**
  String get serviceWatchCauseDns;

  /// No description provided for @serviceWatchCauseUnknown.
  ///
  /// In en, this message translates to:
  /// **'unknown cause'**
  String get serviceWatchCauseUnknown;

  /// 连不上的原因
  ///
  /// In en, this message translates to:
  /// **'the service answered HTTP {status}'**
  String serviceWatchHttpStatus(int status);

  /// 连不上的原因
  ///
  /// In en, this message translates to:
  /// **'no answer'**
  String get serviceWatchNoAnswer;

  /// 提示条的一句：service 是服务名，where 是地址和原因，effect 是影响（一整句）
  ///
  /// In en, this message translates to:
  /// **'{service} can’t be reached ({where}). {effect}'**
  String serviceWatchDown(String service, String where, String effect);

  /// effect 是别处给的一整句
  ///
  /// In en, this message translates to:
  /// **'This device’s service can’t reach the relay ({where}). {effect}'**
  String serviceWatchLocalDown(String where, String effect);

  /// 括号里的地址和原因
  ///
  /// In en, this message translates to:
  /// **'{addr}, {cause}'**
  String serviceWatchWhere(String addr, String cause);

  /// No description provided for @serviceWatchRecovered.
  ///
  /// In en, this message translates to:
  /// **'{service} is back'**
  String serviceWatchRecovered(String service);

  /// 列表里名字之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get serviceWatchListSep;

  /// No description provided for @serviceWatchAffectedNone.
  ///
  /// In en, this message translates to:
  /// **'Devices affected: none right now'**
  String get serviceWatchAffectedNone;

  /// No description provided for @serviceWatchAffectedDevices.
  ///
  /// In en, this message translates to:
  /// **'Devices affected: {devices}'**
  String serviceWatchAffectedDevices(String devices);

  /// 「需要你」照术语表
  ///
  /// In en, this message translates to:
  /// **'Affected: sync, Needs you reminders, device names'**
  String get serviceWatchAffectedCenter;

  /// No description provided for @serviceWatchAffectedShareLink.
  ///
  /// In en, this message translates to:
  /// **'Affected: making share links'**
  String get serviceWatchAffectedShareLink;

  /// 「重试」是提示条上的按钮名，要一致
  ///
  /// In en, this message translates to:
  /// **'It tries again the next time you make a share link, or tap “Retry”'**
  String get serviceWatchRetryShareLink;

  /// time 是 14:02:10 这样的时刻
  ///
  /// In en, this message translates to:
  /// **'Retrying. Next try at {time} (in {secs, plural, =1{1 second} other{{secs} seconds}})'**
  String serviceWatchRetryAt(String time, int secs);

  /// No description provided for @serviceWatchRetrying.
  ///
  /// In en, this message translates to:
  /// **'Retrying automatically'**
  String get serviceWatchRetrying;

  /// No description provided for @serviceWatchDownSince.
  ///
  /// In en, this message translates to:
  /// **'Unreachable since {time}'**
  String serviceWatchDownSince(String time);

  /// No description provided for @serviceWatchNeverConnected.
  ///
  /// In en, this message translates to:
  /// **'Not connected since rApp opened'**
  String get serviceWatchNeverConnected;

  /// No description provided for @serviceWatchLastOk.
  ///
  /// In en, this message translates to:
  /// **'Last connected: {time}'**
  String serviceWatchLastOk(String time);

  /// 演示模式里点了真电脑才有的功能时，出错提示里的原因
  ///
  /// In en, this message translates to:
  /// **'Not in the demo'**
  String get demoHubRefusal;

  /// 演示设备的名字（一台 Mac）
  ///
  /// In en, this message translates to:
  /// **'Studio Mac'**
  String get demoHubStudioMac;

  /// 演示设备的名字（一台 Linux 电脑）
  ///
  /// In en, this message translates to:
  /// **'Home computer'**
  String get demoHubHomeComputer;

  /// 演示终端的名字：在等你回答要不要发布的那个
  ///
  /// In en, this message translates to:
  /// **'Deploy'**
  String get demoHubTermDeploy;

  /// 演示终端的名字：在跑测试的那个
  ///
  /// In en, this message translates to:
  /// **'Tests'**
  String get demoHubTermTests;

  /// 演示终端的名字：一个普通的 shell
  ///
  /// In en, this message translates to:
  /// **'Notes'**
  String get demoHubTermNotes;

  /// 演示里新建的终端的名字，n 是编号
  ///
  /// In en, this message translates to:
  /// **'Terminal {n}'**
  String demoHubTermNumbered(int n);

  /// 演示模式顶上那一行
  ///
  /// In en, this message translates to:
  /// **'Demo · not connected to a real computer'**
  String get demoModeBar;

  /// 演示模式顶上退出演示的按钮
  ///
  /// In en, this message translates to:
  /// **'Exit'**
  String get demoModeExit;

  /// 演示终端（shell）开头第一行
  ///
  /// In en, this message translates to:
  /// **'This is a demo. Commands don’t really run.'**
  String get demoTermShellIntro;

  /// 演示终端开头第二行；help 是命令，不翻
  ///
  /// In en, this message translates to:
  /// **'Type help to see what you can try'**
  String get demoTermShellHelpHint;

  /// 演示终端 help 输出里 ls 命令的说明
  ///
  /// In en, this message translates to:
  /// **'see the files'**
  String get demoTermHelpLs;

  /// 演示终端 help 输出里 cat 命令的说明
  ///
  /// In en, this message translates to:
  /// **'show todo.txt'**
  String get demoTermHelpCat;

  /// 演示终端 help 输出里 echo 命令的说明
  ///
  /// In en, this message translates to:
  /// **'show what you type'**
  String get demoTermHelpEcho;

  /// 演示终端 help 输出里 date 命令的说明
  ///
  /// In en, this message translates to:
  /// **'what time it is'**
  String get demoTermHelpDate;

  /// 演示终端 help 输出里 clear 命令的说明
  ///
  /// In en, this message translates to:
  /// **'clear the screen'**
  String get demoTermHelpClear;

  /// 演示终端里 todo.txt 的第 1 条
  ///
  /// In en, this message translates to:
  /// **'Back up photos'**
  String get demoTermTodo1;

  /// 演示终端里 todo.txt 的第 2 条
  ///
  /// In en, this message translates to:
  /// **'Update the router'**
  String get demoTermTodo2;

  /// 演示终端里 todo.txt 的第 3 条
  ///
  /// In en, this message translates to:
  /// **'Write the weekly report'**
  String get demoTermTodo3;

  /// 演示终端里输了不认识的命令
  ///
  /// In en, this message translates to:
  /// **'The demo doesn’t have this command: {command}'**
  String demoTermNoCommand(String command);

  /// 演示终端「测试」开头：一共几项测试
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 test in all} other{{n} tests in all}}'**
  String demoTermTestsTotal(int n);

  /// 演示测试里一组测试的名字（网店）
  ///
  /// In en, this message translates to:
  /// **'Cart'**
  String get demoTermSuiteCart;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Checkout'**
  String get demoTermSuiteCheckout;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Coupons'**
  String get demoTermSuiteCoupons;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Sign-in'**
  String get demoTermSuiteSignIn;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Search'**
  String get demoTermSuiteSearch;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Orders'**
  String get demoTermSuiteOrders;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Addresses'**
  String get demoTermSuiteAddresses;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Refunds'**
  String get demoTermSuiteRefunds;

  /// 演示测试里每一组后面的项数
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 test} other{{n} tests}}'**
  String demoTermSuiteCount(int n);

  /// 演示终端「测试」卡片上的状态
  ///
  /// In en, this message translates to:
  /// **'Running tests'**
  String get demoTermTestsRunning;

  /// 演示终端「测试」跑完后卡片上的状态
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{The 1 test passed} other{All {n} tests passed}}'**
  String demoTermTestsPassedMsg(int n);

  /// 演示终端「测试」跑完后屏幕上最后一行
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{It passed} other{All {n} passed}}'**
  String demoTermTestsPassedLine(int n);

  /// 演示终端「发布」屏幕上的一步
  ///
  /// In en, this message translates to:
  /// **'Build done'**
  String get demoTermDeployBuilt;

  /// 演示终端「发布」屏幕上的一步
  ///
  /// In en, this message translates to:
  /// **'Checks passed'**
  String get demoTermDeployChecked;

  /// 演示终端「发布」问你的问题；屏幕上和卡片上（需要你）都用这一句
  ///
  /// In en, this message translates to:
  /// **'Deploy to the test environment?'**
  String get demoTermDeployAsk;

  /// 演示终端「发布」：怎么回答；y、n 是要输的字母，不翻
  ///
  /// In en, this message translates to:
  /// **'Type y to deploy, n to cancel'**
  String get demoTermDeployHowToAnswer;

  /// 演示终端「发布」输入行前面的提示，后面紧跟用户输的字；不能用「> 」开头（手机阅读视图会当成 AI 工具的输入框）
  ///
  /// In en, this message translates to:
  /// **'Answer: '**
  String get demoTermDeployPrompt;

  /// 演示终端「发布」卡片上的状态
  ///
  /// In en, this message translates to:
  /// **'Deploying'**
  String get demoTermDeploying;

  /// 演示终端「发布」完成：卡片状态和屏幕最后一行
  ///
  /// In en, this message translates to:
  /// **'Deployed to the test environment'**
  String get demoTermDeployed;

  /// 演示终端「发布」被取消后卡片上的状态
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get demoTermDeployCancelled;

  /// 演示终端「发布」：回答 y 之后屏幕上的一行
  ///
  /// In en, this message translates to:
  /// **'Deploying…'**
  String get demoTermDeployingLine;

  /// 演示终端「发布」：回答 n 之后屏幕上的一行
  ///
  /// In en, this message translates to:
  /// **'Cancelled. Nothing was deployed.'**
  String get demoTermDeployCancelledLine;

  /// 演示终端「发布」：回答既不是 y 也不是 n
  ///
  /// In en, this message translates to:
  /// **'Type y or n'**
  String get demoTermDeployYesOrNo;

  /// 「取到本机的文件」列表：点了一个已经被删掉的文件
  ///
  /// In en, this message translates to:
  /// **'The file isn’t there anymore'**
  String get fromListGone;

  /// 「取到本机的文件」：分享失败
  ///
  /// In en, this message translates to:
  /// **'Couldn’t share it'**
  String get fromListNotShared;

  /// 「取到本机的文件」：「显示位置」失败
  ///
  /// In en, this message translates to:
  /// **'Couldn’t open the folder'**
  String get fromListFolderNotOpened;

  /// 删除一个取来的文件前的确认框标题；只删本机这份，原设备上的不动
  ///
  /// In en, this message translates to:
  /// **'Delete the copy on this device?'**
  String get fromListDeleteAsk;

  /// 「取到本机的文件」每个文件的删除按钮，也是确认框的确认按钮
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get fromListDelete;

  /// 「取到本机的文件」：删除失败
  ///
  /// In en, this message translates to:
  /// **'Couldn’t delete it'**
  String get fromListNotDeleted;

  /// 「取到本机的文件」每个文件的分享按钮（点开有「分享文件」和「分享外链」）
  ///
  /// In en, this message translates to:
  /// **'Share'**
  String get fromListShare;

  /// 「取到本机的文件」：别的设备送过来的文件，没有原路径时显示这一句
  ///
  /// In en, this message translates to:
  /// **'Sent to this device'**
  String get fromListSentHere;

  /// 「取到本机的文件」每个文件的打开按钮
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get fromListOpen;

  /// 「分享」菜单里的一项：把文件本身分享出去（和「分享外链」相对）
  ///
  /// In en, this message translates to:
  /// **'Share file'**
  String get fromListShareFile;

  /// 电脑上：在访达/文件夹里显示这个文件
  ///
  /// In en, this message translates to:
  /// **'Show in folder'**
  String get fromListReveal;

  /// 一台设备的文件太多时，列表最后的按钮：点了显示剩下的
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 more} other{{n} more}}'**
  String fromListMore(int n);

  /// 「资源」页和设置里那一组的标题：从别的设备取来、送来的文件
  ///
  /// In en, this message translates to:
  /// **'Files fetched to this device'**
  String get fromListTitle;

  /// 「取到本机的文件」列表是空的
  ///
  /// In en, this message translates to:
  /// **'No files from other devices yet'**
  String get fromListEmpty;

  /// 设置里「清空」前的确认框标题
  ///
  /// In en, this message translates to:
  /// **'Clear the files fetched and sent here? The originals on the other devices stay.'**
  String get fromListClearAsk;

  /// 设置里「取到本机的文件」那一行的按钮，也是确认框的确认按钮
  ///
  /// In en, this message translates to:
  /// **'Clear'**
  String get fromListClear;

  /// 「清空」后还有删不掉的
  ///
  /// In en, this message translates to:
  /// **'Some files couldn’t be deleted'**
  String get fromListSomeNotDeleted;

  /// 输入历史每一行的时间（不是今天时带日期）；time 是「23:59」这种
  ///
  /// In en, this message translates to:
  /// **'{month}/{day} {time}'**
  String historyListDate(int month, int day, String time);

  /// 输入历史顶上搜索框的提示字
  ///
  /// In en, this message translates to:
  /// **'Search what you’ve typed'**
  String get historyListSearchHint;

  /// 输入历史的范围：只看这个会话
  ///
  /// In en, this message translates to:
  /// **'This session'**
  String get historyListScopeSession;

  /// 输入历史的范围：只看这台被控端
  ///
  /// In en, this message translates to:
  /// **'This computer'**
  String get historyListScopeHost;

  /// 输入历史的范围：全部
  ///
  /// In en, this message translates to:
  /// **'All'**
  String get historyListScopeAll;

  /// 输入历史是空的
  ///
  /// In en, this message translates to:
  /// **'No input history yet'**
  String get historyListEmpty;

  /// 输入历史搜不到
  ///
  /// In en, this message translates to:
  /// **'No matches'**
  String get historyListNoMatch;

  /// 输入历史最下面的按钮
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Show 1 more} other{Show {n} more}}'**
  String historyListShowMore(int n);

  /// 输入历史一行的菜单项：把这条放进写作面板的输入框
  ///
  /// In en, this message translates to:
  /// **'Put in the input box'**
  String get historyListPut;

  /// 菜单项：这条是 AI 整理过的语音，把整理前听到的原话放进输入框
  ///
  /// In en, this message translates to:
  /// **'Put what you said in the input box'**
  String get historyListPutOriginal;

  /// 菜单项：复制整理前听到的原话
  ///
  /// In en, this message translates to:
  /// **'Copy what you said'**
  String get historyListCopyOriginal;

  /// 菜单项：复制到本机的剪贴板
  ///
  /// In en, this message translates to:
  /// **'Copy to this device'**
  String get historyListCopy;

  /// 菜单项；「常用语」要和「常用语▾」菜单一致
  ///
  /// In en, this message translates to:
  /// **'Add to Phrases'**
  String get historyListAddPhrase;

  /// 菜单项：从输入历史里去掉这一条
  ///
  /// In en, this message translates to:
  /// **'Remove from history'**
  String get historyListRemove;

  /// 一条多行的输入，后面还有几行
  ///
  /// In en, this message translates to:
  /// **'+{n, plural, =1{1 line} other{{n} lines}}'**
  String historyListMoreLines(int n);

  /// 一行后面的小标记：这条是从常用语发的
  ///
  /// In en, this message translates to:
  /// **'Phrase'**
  String get historyListPhraseBadge;

  /// 一行后面的小标记：这条是没发出去的草稿
  ///
  /// In en, this message translates to:
  /// **'Not sent'**
  String get historyListDraftBadge;

  /// ⋮ 按钮的读屏标签
  ///
  /// In en, this message translates to:
  /// **'More actions'**
  String get historyListMoreActions;

  /// 写作面板里的一行提示：输入记录写不进磁盘；why 是原因
  ///
  /// In en, this message translates to:
  /// **'Input history wasn’t saved: {why}'**
  String inputRecorderNotWritten(String why);

  /// 输入记录写不进去的原因之一（接在上一条后面）
  ///
  /// In en, this message translates to:
  /// **'This device’s ID isn’t known yet'**
  String get inputRecorderNoDeviceId;

  /// 汇报位置：取不到位置的原因
  ///
  /// In en, this message translates to:
  /// **'rApp isn’t allowed to use your location'**
  String get posReporterFailDenied;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Location Services are off on this Mac'**
  String get posReporterFailOffMac;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Location Services are off on this phone'**
  String get posReporterFailOffPhone;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'No location after 15 seconds. Try from somewhere else.'**
  String get posReporterFailTimeout;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Something went wrong with location. Try again in a while.'**
  String get posReporterFailError;

  /// 「汇报位置」开着、还没取过时下面那一行
  ///
  /// In en, this message translates to:
  /// **'Your location is noted the next time you tap a card'**
  String get posReporterIdle;

  /// 「汇报位置」下面那一行：time 是「14:30」，where 是地名或坐标
  ///
  /// In en, this message translates to:
  /// **'{time} Noted: {where}'**
  String posReporterSent(String time, String where);

  /// 「汇报位置」：取到了，没挪地方
  ///
  /// In en, this message translates to:
  /// **'{time} Checked, still at: {where}'**
  String posReporterSame(String time, String where);

  /// 「汇报位置」：记下了，中心服务连不上，攒着；「中心服务」照术语表
  ///
  /// In en, this message translates to:
  /// **'{time} Noted, not yet sent to the center service ({count} waiting)'**
  String posReporterQueued(String time, int count);

  /// 「汇报位置」：要用户先升级中心服务
  ///
  /// In en, this message translates to:
  /// **'The center service doesn’t take locations yet. Update the center service first.'**
  String get posReporterOldCenter;

  /// 「汇报位置」下面那一行（红字）；reason 是上面几条原因之一
  ///
  /// In en, this message translates to:
  /// **'Can’t get your location: {reason}'**
  String posReporterFailed(String reason);

  /// 坐标查不出地名时显示坐标；lat、lon 是数字
  ///
  /// In en, this message translates to:
  /// **'{lat}, {lon} (no place name found)'**
  String posReporterNoPlace(String lat, String lon);

  /// 点卡片时取位置失败，弹出的提示
  ///
  /// In en, this message translates to:
  /// **'Didn’t get your location: {reason}'**
  String posReporterFetchFailed(String reason);

  /// 「汇报位置」开关关着时下面的说明
  ///
  /// In en, this message translates to:
  /// **'When this is on, tapping a card also notes where you are and sends it to the center service. At most once every 30 minutes, and not again if you haven’t moved.'**
  String get posSettingsRowOffNote;

  /// 「全局设置」里「汇报位置」所在那一组的标题
  ///
  /// In en, this message translates to:
  /// **'Location'**
  String get posSettingsRowSection;

  /// 开关的名字；术语表「汇报位置」，系统授权框里也用
  ///
  /// In en, this message translates to:
  /// **'Report location'**
  String get posSettingsRowSwitch;

  /// 没给定位权限或定位服务关着时的按钮：打开系统设置
  ///
  /// In en, this message translates to:
  /// **'Open Settings'**
  String get posSettingsRowOpenSettings;

  /// 粘贴连接串加设备时的错误；「连接串」照术语表
  ///
  /// In en, this message translates to:
  /// **'There’s no connect string on the clipboard'**
  String get connectTextNone;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'The connect string is incomplete. Copy it again.'**
  String get connectTextIncomplete;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Update rApp to use this connect string'**
  String get connectTextTooNew;

  /// 同上：设备密码改过了
  ///
  /// In en, this message translates to:
  /// **'The password has changed. Ask for a new connect string.'**
  String get connectTextBadPassword;

  /// 同上；name 是设备名
  ///
  /// In en, this message translates to:
  /// **'{name} was added before but can’t sign in now. Delete that device, then paste again.'**
  String connectTextSavedBefore(String name);

  /// 同上；name 是设备名
  ///
  /// In en, this message translates to:
  /// **'Can’t reach {name}. It needs to be on the same local network, with rApp running.'**
  String connectTextUnreachable(String name);

  /// 二维码下面的一句
  ///
  /// In en, this message translates to:
  /// **'Scan this with rApp on another device to add it. It works like a password. Don’t let anyone photograph it.'**
  String get connectQrHint;

  /// 扫到的二维码里没有连接串
  ///
  /// In en, this message translates to:
  /// **'This isn’t an rApp device code'**
  String get connectQrNotRapp;

  /// 显示本机二维码的对话框标题
  ///
  /// In en, this message translates to:
  /// **'Scan to add this device'**
  String get connectQrTitle;

  /// 快捷区设置存不上的原因；「快捷区」照术语表
  ///
  /// In en, this message translates to:
  /// **'Can’t read the quick bar settings file or move it aside, so it’s left as it is'**
  String get quickPrefsKeepUnreadable;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'The quick bar settings file was written by a newer version, so it’s left as it is'**
  String get quickPrefsKeepNewer;

  /// 菜单栏（托盘）菜单第一项：把 rApp 窗口叫出来
  ///
  /// In en, this message translates to:
  /// **'Show rApp'**
  String get trayMenuShow;

  /// 菜单栏（托盘）菜单最后一项
  ///
  /// In en, this message translates to:
  /// **'Quit'**
  String get trayMenuQuit;

  /// 菜单栏和 Dock 菜单里没有会话、也没有常用时的灰字
  ///
  /// In en, this message translates to:
  /// **'No open sessions'**
  String get trayMenuNoSessions;

  /// 菜单栏/Dock 菜单里一台设备的组标题，这台离线
  ///
  /// In en, this message translates to:
  /// **'{host} (offline)'**
  String trayMenuHostOffline(String host);

  /// 菜单栏/Dock 菜单里一个会话，连接已断开；前面的「● 」留在代码里
  ///
  /// In en, this message translates to:
  /// **'{title} (disconnected)'**
  String trayMenuSessionDisconnected(String title);

  /// `--cm` 打开的连接管理小窗口的窗口标题
  ///
  /// In en, this message translates to:
  /// **'rApp connections'**
  String get mainCmTitle;

  /// 电脑上找不到 rapp-hub 程序时界面上说的话；rapp-hub、RAPP_BIN_DIR 不译。中文原文就是半英文的
  ///
  /// In en, this message translates to:
  /// **'rapp-hub not found in {bin} (set RAPP_BIN_DIR to point to it)'**
  String mainHubNotFound(String bin);

  /// 改数据目录后要重启服务，但找不到 rapp-service 程序；会接在「服务没重启成功：」后面
  ///
  /// In en, this message translates to:
  /// **'rapp-service not found'**
  String get mainNoService;

  /// 退出前的确认框标题（还开着远程窗口时）
  ///
  /// In en, this message translates to:
  /// **'Quit rApp?'**
  String get mainQuitTitle;

  /// 退出确认框正文；n 至少是 1
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 remote window is open. It will disconnect when you quit.} other{{n} remote windows are open. They will all disconnect when you quit.}}'**
  String mainQuitBody(int n);

  /// 退出确认框的确定按钮
  ///
  /// In en, this message translates to:
  /// **'Quit'**
  String get mainQuitOk;

  /// 升级前的确认框标题（还开着远程窗口时）
  ///
  /// In en, this message translates to:
  /// **'Update rApp?'**
  String get mainUpgradeTitle;

  /// 升级确认框正文；n 至少是 1
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 remote window is open. It will disconnect during the update.} other{{n} remote windows are open. They will disconnect during the update.}}'**
  String mainUpgradeBody(int n);

  /// 升级确认框的确定按钮
  ///
  /// In en, this message translates to:
  /// **'Update'**
  String get mainUpgradeOk;

  /// 手机/平板启动时拿不到数据目录，整屏只有这一行
  ///
  /// In en, this message translates to:
  /// **'Can’t find the data folder: {error}'**
  String mainMobileNoDataDir(String error);

  /// 手机/平板上内置的 hub 起不来；hub 不译
  ///
  /// In en, this message translates to:
  /// **'The hub didn’t start: {error}'**
  String mainMobileHubFailed(String error);

  /// 「全局设置 › 版本与升级」那一行的开头：现在装的版本；后面常接「 · 」和状态
  ///
  /// In en, this message translates to:
  /// **'Version {version}'**
  String updateCurrent(String version);

  /// 版本与升级：开发构建
  ///
  /// In en, this message translates to:
  /// **'Development build, no update checks'**
  String get updateDevBuild;

  /// 版本与升级：接在「当前 x.y.z · 」后面
  ///
  /// In en, this message translates to:
  /// **'Checking'**
  String get updateChecking;

  /// 版本与升级：下载中
  ///
  /// In en, this message translates to:
  /// **'Downloading {version} ({percent}%)'**
  String updateDownloading(String version, int percent);

  /// 版本与升级：安装中
  ///
  /// In en, this message translates to:
  /// **'Installing {version}'**
  String updateInstalling(String version);

  /// macOS 多账户：这个账户不负责升级；接在「当前 x.y.z · 」后面
  ///
  /// In en, this message translates to:
  /// **'Updated by the account that installed rApp'**
  String get updateByInstaller;

  /// 版本与升级：要重装 pkg；rapp 是命令名，不译
  ///
  /// In en, this message translates to:
  /// **'Run the installer once more to use the rapp command in the terminal'**
  String get updateNeedsReinstall;

  /// 版本与升级：失败；error 是服务给的原因，可能为空
  ///
  /// In en, this message translates to:
  /// **'Update didn’t finish: {error}'**
  String updateFailed(String error);

  /// 版本与升级：用户点了「先不装」；接在「当前 x.y.z · 」后面
  ///
  /// In en, this message translates to:
  /// **'{version} skipped for now'**
  String updateSkipped(String version);

  /// 版本与升级：下好了，但装要管理员密码
  ///
  /// In en, this message translates to:
  /// **'This update needs an administrator password'**
  String get updateNeedsAdmin;

  /// 版本与升级：换了签名；「屏幕录制」「辅助功能」是 macOS 隐私设置里的名字，和 permissionsScreenRecording / permissionsAccessibility 一致
  ///
  /// In en, this message translates to:
  /// **'This version has a new signature. After it installs, allow Screen Recording and Accessibility again.'**
  String get updateNewSignature;

  /// 版本与升级：下好了，开着自动升级
  ///
  /// In en, this message translates to:
  /// **'{version} downloaded. It installs itself after 10 minutes with no one using the computer.'**
  String updateReadyAuto(String version);

  /// 版本与升级：下好了，没开自动升级
  ///
  /// In en, this message translates to:
  /// **'{version} downloaded'**
  String updateReady(String version);

  /// 版本与升级：有新版本；接在「当前 x.y.z · 」后面
  ///
  /// In en, this message translates to:
  /// **'New version {version}'**
  String updateNewVersion(String version);

  /// 版本与升级：接在「当前 x.y.z · 」后面
  ///
  /// In en, this message translates to:
  /// **'Up to date'**
  String get updateUpToDate;

  /// 安卓「版本与升级」按钮下的小字
  ///
  /// In en, this message translates to:
  /// **'Android may ask you to tick a risk warning and enter your screen lock. After it installs you’ll be on the home screen: open rApp again.'**
  String get androidUpdateInstallNote;

  /// 安卓「版本与升级」那一行的开头；和 updateCurrent 一致
  ///
  /// In en, this message translates to:
  /// **'Version {version}'**
  String androidUpdateCurrent(String version);

  /// 安卓版本与升级；和 updateUpToDate 一致
  ///
  /// In en, this message translates to:
  /// **'Up to date'**
  String get androidUpdateUpToDate;

  /// 安卓版本与升级；和 updateChecking 一致
  ///
  /// In en, this message translates to:
  /// **'Checking'**
  String get androidUpdateChecking;

  /// 安卓版本与升级：有新版本；size 是已经格式化好的数字（一位小数）
  ///
  /// In en, this message translates to:
  /// **'New version {version} ({size} MB)'**
  String androidUpdateAvailable(String version, String size);

  /// 安卓版本与升级：下载中
  ///
  /// In en, this message translates to:
  /// **'Downloading {version} · {percent}%'**
  String androidUpdateDownloading(String version, int percent);

  /// 安卓版本与升级：要在系统设置里允许安装未知应用
  ///
  /// In en, this message translates to:
  /// **'Allow rApp to install apps'**
  String get androidUpdateNeedsPermission;

  /// 安卓版本与升级：下好了
  ///
  /// In en, this message translates to:
  /// **'{version} downloaded'**
  String androidUpdateReady(String version);

  /// 安卓版本与升级：安装中
  ///
  /// In en, this message translates to:
  /// **'Installing {version}'**
  String androidUpdateInstalling(String version);

  /// 安卓版本与升级：失败原因
  ///
  /// In en, this message translates to:
  /// **'Download failed'**
  String get androidUpdateDownloadFailed;

  /// 安卓版本与升级：下载的安装包 sha256 对不上
  ///
  /// In en, this message translates to:
  /// **'The download didn’t pass the check'**
  String get androidUpdateHashMismatch;

  /// 安卓版本与升级：系统安装器拒绝了
  ///
  /// In en, this message translates to:
  /// **'Android refused it'**
  String get androidUpdateRejected;

  /// 安卓版本与升级：检查失败
  ///
  /// In en, this message translates to:
  /// **'Couldn’t check for updates'**
  String get androidUpdateCheckFailed;

  /// 安卓按住说话：没给麦克风权限
  ///
  /// In en, this message translates to:
  /// **'Needs microphone access'**
  String get androidVoiceDenied;

  /// 安卓按住说话：系统识别不可用
  ///
  /// In en, this message translates to:
  /// **'Speech recognition isn’t available right now. Try again, or use the voice key on your keyboard.'**
  String get androidVoiceUnavailable;

  /// 安卓按住说话第一次用时的提示（只有系统识别的包）
  ///
  /// In en, this message translates to:
  /// **'Recognizes your system language, and Chinese if your system languages include it. Uses the system’s own recognition service.'**
  String get androidVoiceLanguageHint;

  /// 安卓按住说话第一次用时的提示（带离线模型的包）；「设置」「语音识别」是界面上的名字，见术语表
  ///
  /// In en, this message translates to:
  /// **'Using the system’s recognition for now. Download the offline model in Settings › “Speech recognition” to recognize Chinese and English on this device.'**
  String get androidVoiceXasrLanguageHint;

  /// 给会话起标题时的错误
  ///
  /// In en, this message translates to:
  /// **'The title must be one line'**
  String get labelsTitleOneLine;

  /// 给会话起标题时的错误；max 现在是 64
  ///
  /// In en, this message translates to:
  /// **'{max, plural, =1{The title can be at most 1 character} other{The title can be at most {max} characters}}'**
  String labelsTitleTooLong(int max);

  /// 给会话写备注时的错误
  ///
  /// In en, this message translates to:
  /// **'The note has characters that can’t be shown'**
  String get labelsNoteBadCharacter;

  /// 给会话写备注时的错误；max 现在是 200
  ///
  /// In en, this message translates to:
  /// **'{max, plural, =1{The note can be at most 1 character} other{The note can be at most {max} characters}}'**
  String labelsNoteTooLong(int max);

  /// 改数据目录：选的就是现在的位置
  ///
  /// In en, this message translates to:
  /// **'It’s already there'**
  String get dataRelocateSamePlace;

  /// 改数据目录：新旧位置互相包含；「数据目录」= data folder（术语表）
  ///
  /// In en, this message translates to:
  /// **'The new place can’t be inside the current data folder or contain it'**
  String get dataRelocateNested;

  /// 改数据目录：目标文件夹不空
  ///
  /// In en, this message translates to:
  /// **'This folder already has other things in it. Pick an empty folder.'**
  String get dataRelocateNotEmpty;

  /// 改数据目录：复制失败；error 是 cp 的报错
  ///
  /// In en, this message translates to:
  /// **'Copy failed: {error}'**
  String dataRelocateCopyFailed(String error);

  /// 改数据目录：写文件失败；error 是系统的报错
  ///
  /// In en, this message translates to:
  /// **'Couldn’t change it: {error}'**
  String dataRelocateChangeFailed(String error);

  /// 改数据目录成功
  ///
  /// In en, this message translates to:
  /// **'Data folder moved to {path}. The service restarted.'**
  String dataRelocateDone(String path);

  /// 改数据目录成功，但服务没重启成功
  ///
  /// In en, this message translates to:
  /// **'Data folder moved to {path}, but the service didn’t restart: {error}'**
  String dataRelocateDoneNoRestart(String path, String error);

  /// macOS 隐私设置里的项名（「本机 › 权限」里显示）；要和 macOS 系统设置里的叫法一致
  ///
  /// In en, this message translates to:
  /// **'Screen Recording'**
  String get permissionsScreenRecording;

  /// 屏幕录制权限的用途说明
  ///
  /// In en, this message translates to:
  /// **'Sends the picture of app windows on this computer to another computer'**
  String get permissionsScreenRecordingPurpose;

  /// macOS 隐私设置里的项名；要和 macOS 系统设置里的叫法一致
  ///
  /// In en, this message translates to:
  /// **'Accessibility'**
  String get permissionsAccessibility;

  /// 辅助功能权限的用途说明
  ///
  /// In en, this message translates to:
  /// **'Lets another computer’s mouse and keyboard work the apps here, move windows, and use menus'**
  String get permissionsAccessibilityPurpose;

  /// Windows 被控端报 no display 时的说明
  ///
  /// In en, this message translates to:
  /// **'This computer has no display connected, so there’s no picture. Text terminals and port sharing still work.'**
  String get permissionsNoDisplay;

  /// Windows 被控端报 session disconnected 时的说明
  ///
  /// In en, this message translates to:
  /// **'This computer’s desktop isn’t on its own screen (a remote desktop disconnected, or another user switched in)'**
  String get permissionsSessionDisconnected;

  /// Windows 被控端报 not interactive 时的说明
  ///
  /// In en, this message translates to:
  /// **'No one has signed in to a desktop on this computer yet'**
  String get permissionsNotInteractive;

  /// Windows 被控端报 other user 时的说明
  ///
  /// In en, this message translates to:
  /// **'Another user is using this computer'**
  String get permissionsOtherUser;

  /// 把几个权限名连起来的分隔符（放进 permissionsRemoteHint 的 permissions）
  ///
  /// In en, this message translates to:
  /// **', '**
  String get permissionsListSeparator;

  /// 另一台 Mac 缺权限时，这台看到的提示。「本机 › 权限」「打开系统设置」是那台电脑界面上的名字，翻译要和那几处一致（本机 = This device，见术语表；按钮和 ui_a 的 firstRunOpenSettings 一致）
  ///
  /// In en, this message translates to:
  /// **'“{host}” doesn’t have the {permissions} permission. On that computer, open rApp, go to This device › Permissions, and click “Open System Settings”.'**
  String permissionsRemoteHint(String host, String permissions);

  /// 手机/平板内置 hub 起不来的原因（会接在「hub 起不来：」后面）；hub 不译
  ///
  /// In en, this message translates to:
  /// **'The hub is already running'**
  String get hubFfiRunning;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'The hub got the wrong arguments'**
  String get hubFfiBadArguments;

  /// 同上；-4 是错误码，照抄
  ///
  /// In en, this message translates to:
  /// **'The hub hit an internal error (-4)'**
  String get hubFfiInternalError;

  /// 同上；「清除」是应用锁的「清除并退出」
  ///
  /// In en, this message translates to:
  /// **'The last wipe didn’t finish'**
  String get hubFfiWipeUnfinished;

  /// 同上；code 是错误码
  ///
  /// In en, this message translates to:
  /// **'The hub didn’t start ({code})'**
  String hubFfiStartFailed(int code);

  /// 手机/平板上往 hub 送一行失败的原因
  ///
  /// In en, this message translates to:
  /// **'The hub has quit'**
  String get hubFfiExited;

  /// 同上；code 是错误码
  ///
  /// In en, this message translates to:
  /// **'The hub didn’t take this line ({code})'**
  String hubFfiRefused(int code);

  /// 安卓打不开 hub 的 .so 库
  ///
  /// In en, this message translates to:
  /// **'Can’t open {library}: {error}'**
  String hubFfiOpenFailed(String library, String error);

  /// 被控端屏幕上是 macOS 登录窗口（术语表「登录窗口」）；会放进「屏幕：…」「屏幕上是…」这类句子
  ///
  /// In en, this message translates to:
  /// **'Login window'**
  String get hubClientLoginWindow;

  /// 被控端屏幕上是另一个账户，但不知道名字
  ///
  /// In en, this message translates to:
  /// **'Another account'**
  String get hubClientOtherAccount;

  /// 「放行」页读不到时的原因，接在「读不到：」后面
  ///
  /// In en, this message translates to:
  /// **'No answer'**
  String get hubClientNoAnswer;

  /// 「放行」页设备没给原因时的原因
  ///
  /// In en, this message translates to:
  /// **'Didn’t work'**
  String get hubClientNotDone;

  /// 安卓存密码的地方；放进「无法读取…」「未能保存到…」这类句子
  ///
  /// In en, this message translates to:
  /// **'Keystore'**
  String get platformCapsKeystore;

  /// Windows 存密码的地方（Windows 自己的叫法）
  ///
  /// In en, this message translates to:
  /// **'Credential Manager'**
  String get platformCapsCredentialManager;

  /// macOS / iOS 存密码的地方（Apple 自己的叫法）
  ///
  /// In en, this message translates to:
  /// **'Keychain'**
  String get platformCapsKeychain;

  /// 启停或重启本机服务失败；error 是系统的报错
  ///
  /// In en, this message translates to:
  /// **'Couldn’t write the service settings: {error}'**
  String serviceControlConfigFailed(String error);

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'The service command didn’t run: {error}'**
  String serviceControlCommandFailed(String error);

  /// 组件页：这台设备不支持这个组件
  ///
  /// In en, this message translates to:
  /// **'Not supported on this device'**
  String get componentStatusUnsupported;

  /// 组件状态：正在开启
  ///
  /// In en, this message translates to:
  /// **'Turning on…'**
  String get componentStatusStarting;

  /// 组件状态：运行中
  ///
  /// In en, this message translates to:
  /// **'Running'**
  String get componentStatusRunning;

  /// 组件状态：部分可用
  ///
  /// In en, this message translates to:
  /// **'Partly working'**
  String get componentStatusDegraded;

  /// 组件状态：出错
  ///
  /// In en, this message translates to:
  /// **'Error'**
  String get componentStatusError;

  /// 组件状态：关（开关的「关」）
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get componentStatusOff;

  /// 同步设置里的一项：圆桌上手动摆过的座位位置（几台设备看到一样）
  ///
  /// In en, this message translates to:
  /// **'Where seats sit at the round table'**
  String get rtSpotsDocLabel;

  /// 设置里的一块，也是同步的一项：东家自己的头像（圆桌上东家座位用它）
  ///
  /// In en, this message translates to:
  /// **'Your picture'**
  String get ownerFaceSection;

  /// 「你的头像」下面的说明
  ///
  /// In en, this message translates to:
  /// **'Your seat at the round table shows it, on all your devices.'**
  String get ownerFaceNote;

  /// 还没设头像时的说明
  ///
  /// In en, this message translates to:
  /// **'None yet. Your seat shows the first letter of your name.'**
  String get ownerFaceNone;

  /// 按钮：选头像
  ///
  /// In en, this message translates to:
  /// **'Choose a picture'**
  String get ownerFacePick;

  /// 按钮：已有头像时换一张
  ///
  /// In en, this message translates to:
  /// **'Change'**
  String get ownerFaceChange;

  /// 按钮：清掉头像
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get ownerFaceClear;

  /// 选的文件读不出图
  ///
  /// In en, this message translates to:
  /// **'It isn\'t a picture'**
  String get ownerFaceNotPicture;

  /// 头像缩到最小还是太大
  ///
  /// In en, this message translates to:
  /// **'Still over 64 KB after making it smaller'**
  String get ownerFaceTooBig;

  /// why 是原因（不是图片、太大、读不了文件）
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t use this picture: {why}'**
  String ownerFaceFailed(String why);
}

class _RootL10nDelegate extends LocalizationsDelegate<RootL10n> {
  const _RootL10nDelegate();

  @override
  Future<RootL10n> load(Locale locale) {
    return SynchronousFuture<RootL10n>(lookupRootL10n(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>['en', 'ja', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_RootL10nDelegate old) => false;
}

RootL10n lookupRootL10n(Locale locale) {


  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en': return RootL10nEn();
    case 'ja': return RootL10nJa();
    case 'zh': return RootL10nZh();
  }

  throw FlutterError(
    'RootL10n.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.'
  );
}
