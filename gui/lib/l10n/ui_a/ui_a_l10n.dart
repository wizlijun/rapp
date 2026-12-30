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

  /// No description provided for @hostSettingsOld.
  ///
  /// In en, this message translates to:
  /// **'This device’s rApp is too old. Update it to change this here.'**
  String get hostSettingsOld;

  /// No description provided for @hostSettingsNone.
  ///
  /// In en, this message translates to:
  /// **'This device has no Host yet'**
  String get hostSettingsNone;

  /// 灵魂矩阵下面的一句说明
  ///
  /// In en, this message translates to:
  /// **'The Host follows these, but not every single time.'**
  String get hostSettingsSoulNote;

  /// Host 设置页的页签（术语：档案）
  ///
  /// In en, this message translates to:
  /// **'Profile'**
  String get hostSettingsTabProfile;

  /// 页签（术语：灵魂矩阵）
  ///
  /// In en, this message translates to:
  /// **'Soul matrix'**
  String get hostSettingsTabSoul;

  /// 页签，也是模型页的小标题
  ///
  /// In en, this message translates to:
  /// **'Models'**
  String get hostSettingsTabModels;

  /// 页签（术语：巡检）
  ///
  /// In en, this message translates to:
  /// **'Patrol'**
  String get hostSettingsTabPatrol;

  /// 页签，也是岗位页的小标题：目录、AI 工具、启动命令、终端名
  ///
  /// In en, this message translates to:
  /// **'Post'**
  String get hostSettingsTabPost;

  /// 「范围」输入框的提示
  ///
  /// In en, this message translates to:
  /// **'What this computer looks after. For example: work computer, runs XX Inc.’s projects and services'**
  String get hostSettingsScopeHint;

  /// No description provided for @hostSettingsCronOld.
  ///
  /// In en, this message translates to:
  /// **'This device’s rApp is too old. Update it to add scheduled tasks.'**
  String get hostSettingsCronOld;

  /// No description provided for @hostSettingsPictureUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Can’t read this picture'**
  String get hostSettingsPictureUnreadable;

  /// 本机没有名字时的叫法（术语：本机）
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get hostSettingsThisDevice;

  /// No description provided for @hostSettingsFileUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Can’t read this file: {error}'**
  String hostSettingsFileUnreadable(String error);

  /// No description provided for @hostSettingsNotPicture.
  ///
  /// In en, this message translates to:
  /// **'This isn’t a picture that can be opened'**
  String get hostSettingsNotPicture;

  /// 等待卡片上的字
  ///
  /// In en, this message translates to:
  /// **'Opening Host settings…'**
  String get hostSettingsOpening;

  /// No description provided for @hostSettingsDeviceNotRead.
  ///
  /// In en, this message translates to:
  /// **'Nothing from this device yet'**
  String get hostSettingsDeviceNotRead;

  /// No description provided for @hostSettingsHostFileUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Can’t read rapp-host.json: {error}'**
  String hostSettingsHostFileUnreadable(String error);

  /// 灵魂 = SOUL（Host 词表）
  ///
  /// In en, this message translates to:
  /// **'Can’t read SOUL: {error}'**
  String hostSettingsSoulUnreadable(String error);

  /// No description provided for @hostSettingsHostFileHealing.
  ///
  /// In en, this message translates to:
  /// **'The Host’s settings file isn’t written yet. A Host that’s on fills it in within a minute.'**
  String get hostSettingsHostFileHealing;

  /// No description provided for @hostSettingsHostFileMissing.
  ///
  /// In en, this message translates to:
  /// **'The Host folder has no rapp-host.json yet'**
  String get hostSettingsHostFileMissing;

  /// No description provided for @hostSettingsComponentNotSaved.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t save the component settings: {error}'**
  String hostSettingsComponentNotSaved(String error);

  /// step 是 host_init 的步骤名（dir、config…），why 是设备给的原因
  ///
  /// In en, this message translates to:
  /// **'The new folder isn’t ready: {step} {why}'**
  String hostSettingsNewDirNotReady(String step, String why);

  /// No description provided for @hostSettingsNewDirProfileNotSaved.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t write the profile to the new folder: {error}'**
  String hostSettingsNewDirProfileNotSaved(String error);

  /// No description provided for @hostSettingsUnknownError.
  ///
  /// In en, this message translates to:
  /// **'unknown error'**
  String get hostSettingsUnknownError;

  /// 「写入」是页面右上角按钮的名字（hostSettingsWrite）
  ///
  /// In en, this message translates to:
  /// **'Couldn’t save the component settings: something else keeps changing them. Tap Save again.'**
  String get hostSettingsComponentBusy;

  /// No description provided for @hostSettingsPatrolOff.
  ///
  /// In en, this message translates to:
  /// **'Patrol is off'**
  String get hostSettingsPatrolOff;

  /// No description provided for @hostSettingsRoundsUnknown.
  ///
  /// In en, this message translates to:
  /// **'Last patrol — · next —'**
  String get hostSettingsRoundsUnknown;

  /// 页面底栏
  ///
  /// In en, this message translates to:
  /// **'Last patrol {ago, plural, =1{1 minute} other{{ago} minutes}} ago · next in {next, plural, =1{1 minute} other{{next} minutes}}'**
  String hostSettingsRounds(int ago, int next);

  /// No description provided for @hostSettingsRoundsNextNow.
  ///
  /// In en, this message translates to:
  /// **'Last patrol {ago, plural, =1{1 minute} other{{ago} minutes}} ago · next any moment'**
  String hostSettingsRoundsNextNow(int ago);

  /// No description provided for @hostSettingsLeaveAsk.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 change isn’t saved. Discard it?} other{{n} changes aren’t saved. Discard them?}}'**
  String hostSettingsLeaveAsk(int n);

  /// No description provided for @hostSettingsKeep.
  ///
  /// In en, this message translates to:
  /// **'Keep'**
  String get hostSettingsKeep;

  /// No description provided for @hostSettingsDiscard.
  ///
  /// In en, this message translates to:
  /// **'Discard'**
  String get hostSettingsDiscard;

  /// No description provided for @hostSettingsCantRead.
  ///
  /// In en, this message translates to:
  /// **'Can’t read the Host settings'**
  String get hostSettingsCantRead;

  /// 雷达图上面的小标题
  ///
  /// In en, this message translates to:
  /// **'Group averages'**
  String get hostSettingsSoulAverage;

  /// No description provided for @hostSettingsModelsUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Can’t read the models: {error}'**
  String hostSettingsModelsUnreadable(String error);

  /// No description provided for @hostSettingsModelsDropBad.
  ///
  /// In en, this message translates to:
  /// **'Delete unreadable lines'**
  String get hostSettingsModelsDropBad;

  /// No description provided for @hostSettingsModelsConfirm.
  ///
  /// In en, this message translates to:
  /// **'Confirm'**
  String get hostSettingsModelsConfirm;

  /// MODELS.md 里读不懂的一行；text 是那一行原文
  ///
  /// In en, this message translates to:
  /// **'Line {line}: {text}'**
  String hostSettingsModelsErrorLine(int line, String text);

  /// No description provided for @hostSettingsModelsErrorLineWhy.
  ///
  /// In en, this message translates to:
  /// **'Line {line}: {text} ({why})'**
  String hostSettingsModelsErrorLineWhy(int line, String text, String why);

  /// No description provided for @hostSettingsAddOne.
  ///
  /// In en, this message translates to:
  /// **'＋ Add'**
  String get hostSettingsAddOne;

  /// 模型页下半的小标题和对话框标题。MODELS.md 文件里的同名小节是协议字，不在这里
  ///
  /// In en, this message translates to:
  /// **'Which tier for which work'**
  String get hostSettingsUses;

  /// 「强」是一档的名字
  ///
  /// In en, this message translates to:
  /// **'For example: strong for writing code'**
  String get hostSettingsUsesHint;

  /// No description provided for @hostSettingsPatrolLoop.
  ///
  /// In en, this message translates to:
  /// **'Patrol loop'**
  String get hostSettingsPatrolLoop;

  /// No description provided for @hostSettingsFrequency.
  ///
  /// In en, this message translates to:
  /// **'Patrol frequency'**
  String get hostSettingsFrequency;

  /// 巡检频率不在刻度上时显示的值
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 minute} other{{n} minutes}}'**
  String hostSettingsEveryMinutes(int n);

  /// No description provided for @hostSettingsPromptness.
  ///
  /// In en, this message translates to:
  /// **'Report when stuck'**
  String get hostSettingsPromptness;

  /// No description provided for @hostSettingsWaitRounds.
  ///
  /// In en, this message translates to:
  /// **'Wait {n, plural, =1{1 round} other{{n} rounds}}'**
  String hostSettingsWaitRounds(int n);

  /// No description provided for @hostSettingsReports.
  ///
  /// In en, this message translates to:
  /// **'Wake-ups and reports'**
  String get hostSettingsReports;

  /// No description provided for @hostSettingsReportBad.
  ///
  /// In en, this message translates to:
  /// **'Trouble'**
  String get hostSettingsReportBad;

  /// No description provided for @hostSettingsReportBadDesc.
  ///
  /// In en, this message translates to:
  /// **'Broken or stuck: wake the Host right away'**
  String get hostSettingsReportBadDesc;

  /// No description provided for @hostSettingsReportRecovered.
  ///
  /// In en, this message translates to:
  /// **'Recovered'**
  String get hostSettingsReportRecovered;

  /// No description provided for @hostSettingsReportRecoveredDesc.
  ///
  /// In en, this message translates to:
  /// **'Say so when it’s fixed, too'**
  String get hostSettingsReportRecoveredDesc;

  /// 术语：现状（STATUS）
  ///
  /// In en, this message translates to:
  /// **'STATUS'**
  String get hostSettingsReportStatus;

  /// No description provided for @hostSettingsReportStatusDesc.
  ///
  /// In en, this message translates to:
  /// **'A line each patrol'**
  String get hostSettingsReportStatusDesc;

  /// 术语：待定（ASK）
  ///
  /// In en, this message translates to:
  /// **'ASK answered'**
  String get hostSettingsReportDecide;

  /// file 是文件名，如 ASK.md
  ///
  /// In en, this message translates to:
  /// **'You answered something in {file}'**
  String hostSettingsReportDecideDesc(String file);

  /// No description provided for @hostSettingsReportDaily.
  ///
  /// In en, this message translates to:
  /// **'Daily report'**
  String get hostSettingsReportDaily;

  /// No description provided for @hostSettingsReportDailyDesc.
  ///
  /// In en, this message translates to:
  /// **'One report every day'**
  String get hostSettingsReportDailyDesc;

  /// No description provided for @hostSettingsSchedule.
  ///
  /// In en, this message translates to:
  /// **'Scheduled tasks'**
  String get hostSettingsSchedule;

  /// No description provided for @hostSettingsAddLine.
  ///
  /// In en, this message translates to:
  /// **'＋ Add'**
  String get hostSettingsAddLine;

  /// 旧版的定时送话；minutes 可能是「—」
  ///
  /// In en, this message translates to:
  /// **'Every {minutes} min'**
  String hostSettingsSayEvery(String minutes);

  /// 定时送给 Host 的话
  ///
  /// In en, this message translates to:
  /// **'Message: {text}'**
  String hostSettingsSayText(String text);

  /// No description provided for @hostSettingsCronUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Can’t read the scheduled tasks: {error}'**
  String hostSettingsCronUnreadable(String error);

  /// No description provided for @hostSettingsCronNone.
  ///
  /// In en, this message translates to:
  /// **'No scheduled tasks yet'**
  String get hostSettingsCronNone;

  /// No description provided for @hostSettingsCronApproved.
  ///
  /// In en, this message translates to:
  /// **'Approved. It starts running on schedule within 30 seconds.'**
  String get hostSettingsCronApproved;

  /// No description provided for @hostSettingsCronStopFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t stop it: {error}'**
  String hostSettingsCronStopFailed(String error);

  /// No description provided for @hostSettingsCronStopped.
  ///
  /// In en, this message translates to:
  /// **'This task is stopped. The Host can’t turn it back on.'**
  String get hostSettingsCronStopped;

  /// 术语：范围（scope）
  ///
  /// In en, this message translates to:
  /// **'Scope'**
  String get hostSettingsScope;

  /// No description provided for @hostSettingsScopeUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Can’t read CORE.md. Open the file to have a look.'**
  String get hostSettingsScopeUnreadable;

  /// No description provided for @hostSettingsNotSet.
  ///
  /// In en, this message translates to:
  /// **'Not set'**
  String get hostSettingsNotSet;

  /// No description provided for @hostSettingsDir.
  ///
  /// In en, this message translates to:
  /// **'Host folder'**
  String get hostSettingsDir;

  /// No description provided for @hostSettingsDirHint.
  ///
  /// In en, this message translates to:
  /// **'Full path'**
  String get hostSettingsDirHint;

  /// No description provided for @hostSettingsTool.
  ///
  /// In en, this message translates to:
  /// **'AI tool'**
  String get hostSettingsTool;

  /// No description provided for @hostSettingsToolUnguarded.
  ///
  /// In en, this message translates to:
  /// **'With {tool}, the Host can read rApp\'s data on this computer, so approving cannot hold it back. To hold it back, use Claude Code with its sandbox on.'**
  String hostSettingsToolUnguarded(String tool);

  /// No description provided for @hostSettingsStart.
  ///
  /// In en, this message translates to:
  /// **'Start command'**
  String get hostSettingsStart;

  /// No description provided for @hostSettingsTermName.
  ///
  /// In en, this message translates to:
  /// **'Terminal name'**
  String get hostSettingsTermName;

  /// Under the read-only terminal name on the Post tab: the name is changed under 「名字」 (Name) in the Profile tab.
  ///
  /// In en, this message translates to:
  /// **'Follows the Host’s name in 「Profile」'**
  String get hostSettingsTermNameFollows;

  /// No description provided for @hostSettingsPostNote.
  ///
  /// In en, this message translates to:
  /// **'Changing the folder or AI tool reopens the Host’s terminal once'**
  String get hostSettingsPostNote;

  /// No description provided for @hostSettingsWatch.
  ///
  /// In en, this message translates to:
  /// **'Watched files'**
  String get hostSettingsWatch;

  /// No description provided for @hostSettingsWatchHint.
  ///
  /// In en, this message translates to:
  /// **'Path relative to the Host folder'**
  String get hostSettingsWatchHint;

  /// No description provided for @hostSettingsIdentity.
  ///
  /// In en, this message translates to:
  /// **'Identity'**
  String get hostSettingsIdentity;

  /// No description provided for @hostSettingsNameAvatar.
  ///
  /// In en, this message translates to:
  /// **'Name and avatar'**
  String get hostSettingsNameAvatar;

  /// No description provided for @hostSettingsName.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get hostSettingsName;

  /// Host 怎么称呼东家（术语：称呼 call）
  ///
  /// In en, this message translates to:
  /// **'Calls you'**
  String get hostSettingsCall;

  /// 东家 = owner（Host 词表）
  ///
  /// In en, this message translates to:
  /// **'Not set (calls you owner)'**
  String get hostSettingsCallUnset;

  /// 档案里的入职日，也是顶上数字「入职 N 天」的名字
  ///
  /// In en, this message translates to:
  /// **'Joined'**
  String get hostSettingsSince;

  /// No description provided for @hostSettingsSinceTitle.
  ///
  /// In en, this message translates to:
  /// **'Join date'**
  String get hostSettingsSinceTitle;

  /// today 是今天，如 2026-12-19
  ///
  /// In en, this message translates to:
  /// **'Write the date like {today}'**
  String hostSettingsDateFormat(String today);

  /// Host 档案里的版本（不是 app 版本）
  ///
  /// In en, this message translates to:
  /// **'Version'**
  String get hostSettingsVersion;

  /// No description provided for @hostSettingsVersionSince.
  ///
  /// In en, this message translates to:
  /// **'Version {n} · since {since}'**
  String hostSettingsVersionSince(int n, String since);

  /// No description provided for @hostSettingsVersionUp.
  ///
  /// In en, this message translates to:
  /// **'＋ New version'**
  String get hostSettingsVersionUp;

  /// No description provided for @hostSettingsWorkload.
  ///
  /// In en, this message translates to:
  /// **'Workload'**
  String get hostSettingsWorkload;

  /// No description provided for @hostSettingsPeriodWork.
  ///
  /// In en, this message translates to:
  /// **'Hours this period'**
  String get hostSettingsPeriodWork;

  /// No description provided for @hostSettingsPeriodFee.
  ///
  /// In en, this message translates to:
  /// **'Cost this period'**
  String get hostSettingsPeriodFee;

  /// No description provided for @hostSettingsTotalWork.
  ///
  /// In en, this message translates to:
  /// **'Total hours'**
  String get hostSettingsTotalWork;

  /// No description provided for @hostSettingsToolSelfWritten.
  ///
  /// In en, this message translates to:
  /// **'You wrote the start command yourself, so it stays as it is'**
  String get hostSettingsToolSelfWritten;

  /// No description provided for @hostSettingsRename.
  ///
  /// In en, this message translates to:
  /// **'Rename'**
  String get hostSettingsRename;

  /// No description provided for @hostSettingsChangeAvatar.
  ///
  /// In en, this message translates to:
  /// **'Change avatar'**
  String get hostSettingsChangeAvatar;

  /// No description provided for @hostSettingsAvatarTooBig.
  ///
  /// In en, this message translates to:
  /// **'The picture is too big. 512 KB at most.'**
  String get hostSettingsAvatarTooBig;

  /// No description provided for @hostSettingsAvatarFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t change the avatar: {why}'**
  String hostSettingsAvatarFailed(String why);

  /// No description provided for @hostSettingsCallHint.
  ///
  /// In en, this message translates to:
  /// **'Leave it empty and it calls you owner'**
  String get hostSettingsCallHint;

  /// No description provided for @hostSettingsCallAll.
  ///
  /// In en, this message translates to:
  /// **'Every Host calls me this'**
  String get hostSettingsCallAll;

  /// No description provided for @hostSettingsVersionNote.
  ///
  /// In en, this message translates to:
  /// **'What changed in this version'**
  String get hostSettingsVersionNote;

  /// No description provided for @hostSettingsVersionNoteHint.
  ///
  /// In en, this message translates to:
  /// **'One line, can be empty'**
  String get hostSettingsVersionNoteHint;

  /// 「其他…」是 AI 工具列表最后一项的名字（host_settings_model.dart 的 hostOtherTool），译法要一致
  ///
  /// In en, this message translates to:
  /// **'No usable AI tool found on this device. Pick “Other…” to enter one yourself.'**
  String get hostSettingsNoTool;

  /// No description provided for @hostSettingsProgramHint.
  ///
  /// In en, this message translates to:
  /// **'Program name, like gemini, qwen, kimi'**
  String get hostSettingsProgramHint;

  /// No description provided for @hostSettingsOk.
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get hostSettingsOk;

  /// No description provided for @hostSettingsNoComponents.
  ///
  /// In en, this message translates to:
  /// **'Can’t read this device’s components'**
  String get hostSettingsNoComponents;

  /// No description provided for @hostSettingsBack.
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get hostSettingsBack;

  /// 顶栏：还没写入的改动数
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 change} other{{n} changes}}'**
  String hostSettingsChanges(int n);

  /// No description provided for @hostSettingsRevert.
  ///
  /// In en, this message translates to:
  /// **'Revert'**
  String get hostSettingsRevert;

  /// No description provided for @hostSettingsWriting.
  ///
  /// In en, this message translates to:
  /// **'Saving'**
  String get hostSettingsWriting;

  /// 顶栏按钮：把页面上的改动写到设备上
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get hostSettingsWrite;

  /// 没有 Host 的设备上的按钮：让 Host 上岗
  ///
  /// In en, this message translates to:
  /// **'Start work'**
  String get hostSettingsOnboard;

  /// No description provided for @hostSettingsRetry.
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get hostSettingsRetry;

  /// 写入没生效时，退回上次写入前的样子
  ///
  /// In en, this message translates to:
  /// **'Restore last'**
  String get hostSettingsBackToLast;

  /// No description provided for @hostSettingsHowToFix.
  ///
  /// In en, this message translates to:
  /// **'How to fix'**
  String get hostSettingsHowToFix;

  /// No description provided for @hostSettingsRestart.
  ///
  /// In en, this message translates to:
  /// **'Restart work…'**
  String get hostSettingsRestart;

  /// No description provided for @hostSettingsOnboardNow.
  ///
  /// In en, this message translates to:
  /// **'Start work now'**
  String get hostSettingsOnboardNow;

  /// No description provided for @hostSettingsReadOnly.
  ///
  /// In en, this message translates to:
  /// **'The Host can’t change this page'**
  String get hostSettingsReadOnly;

  /// No description provided for @hostSettingsCronWaits.
  ///
  /// In en, this message translates to:
  /// **'{note} · waiting for your approval'**
  String hostSettingsCronWaits(String note);

  /// Host 加的命令任务：不批准
  ///
  /// In en, this message translates to:
  /// **'Reject'**
  String get hostSettingsCronReject;

  /// No description provided for @hostSettingsCronApprove.
  ///
  /// In en, this message translates to:
  /// **'Approve'**
  String get hostSettingsCronApprove;

  /// 「强」那一档旁边：每个厂家默认用这一档
  ///
  /// In en, this message translates to:
  /// **'Default'**
  String get hostSettingsModelsDefault;

  /// 读屏用；tier 是档名（顶级、强、中、轻）
  ///
  /// In en, this message translates to:
  /// **'Add a {vendor} model to the {tier} tier'**
  String hostSettingsModelsAddAt(String vendor, String tier);

  /// No description provided for @hostSettingsModelsPickTitle.
  ///
  /// In en, this message translates to:
  /// **'{maker} · {tier} tier'**
  String hostSettingsModelsPickTitle(String maker, String tier);

  /// No description provided for @hostSettingsModelsAddTo.
  ///
  /// In en, this message translates to:
  /// **'Add to the {tier} tier'**
  String hostSettingsModelsAddTo(String tier);

  /// No description provided for @hostSettingsModelsAdd.
  ///
  /// In en, this message translates to:
  /// **'Add a model'**
  String get hostSettingsModelsAdd;

  /// No description provided for @hostSettingsMore.
  ///
  /// In en, this message translates to:
  /// **'More ▾'**
  String get hostSettingsMore;

  /// No description provided for @hostSettingsModelsMove.
  ///
  /// In en, this message translates to:
  /// **'Move to another tier'**
  String get hostSettingsModelsMove;

  /// No description provided for @hostSettingsTier.
  ///
  /// In en, this message translates to:
  /// **'{tier} tier'**
  String hostSettingsTier(String tier);

  /// No description provided for @hostSettingsModelsDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete {model}'**
  String hostSettingsModelsDelete(String model);

  /// No description provided for @hostSettingsOnDuty.
  ///
  /// In en, this message translates to:
  /// **'● On duty'**
  String get hostSettingsOnDuty;

  /// No description provided for @hostSettingsOffDuty.
  ///
  /// In en, this message translates to:
  /// **'● Off duty'**
  String get hostSettingsOffDuty;

  /// No description provided for @hostSettingsCallChip.
  ///
  /// In en, this message translates to:
  /// **'Calls you {call}'**
  String hostSettingsCallChip(String call);

  /// 东家 = owner（Host 词表）
  ///
  /// In en, this message translates to:
  /// **'Calls you owner'**
  String get hostSettingsCallChipOwner;

  /// No description provided for @hostSettingsVersionN.
  ///
  /// In en, this message translates to:
  /// **'Version {n}'**
  String hostSettingsVersionN(int n);

  /// 「入职」数字后面的单位
  ///
  /// In en, this message translates to:
  /// **'days'**
  String get hostSettingsUnitDays;

  /// No description provided for @hostSettingsVitalToday.
  ///
  /// In en, this message translates to:
  /// **'Hours today'**
  String get hostSettingsVitalToday;

  /// No description provided for @hostSettingsVitalFill.
  ///
  /// In en, this message translates to:
  /// **'Usage'**
  String get hostSettingsVitalFill;

  /// 用满率的单位（倍数）
  ///
  /// In en, this message translates to:
  /// **'×'**
  String get hostSettingsUnitTimes;

  /// 术语：待定（ASK）
  ///
  /// In en, this message translates to:
  /// **'ASK'**
  String get hostSettingsVitalAsk;

  /// 待定数字后面的单位
  ///
  /// In en, this message translates to:
  /// **'items'**
  String get hostSettingsUnitItems;

  /// avg 是百分比或「—」
  ///
  /// In en, this message translates to:
  /// **'14 days on duty · average {avg}'**
  String hostSettingsDaysOnDuty(String avg);

  /// 今日算力：菜单每行两个数的表头；工时 = 各任务时长相加，忙碌 = 有任务在跑的真实时间
  ///
  /// In en, this message translates to:
  /// **'Work / Busy'**
  String get computeTodayHead;

  /// 今日算力：悬停或长按时的说明
  ///
  /// In en, this message translates to:
  /// **'Work is every task\'s time added up. Busy is the real time some task was running. Work longer than busy means tasks ran side by side.'**
  String get computeTodayTip;

  /// 今日算力的成本：实付的和按 API 价折算的
  ///
  /// In en, this message translates to:
  /// **'Paid {real} · at API prices {equiv}'**
  String computeTodayPaidEquiv(String real, String equiv);

  /// No description provided for @computeTodayBackfilling.
  ///
  /// In en, this message translates to:
  /// **'Still counting, left out'**
  String get computeTodayBackfilling;

  /// No description provided for @computeTodayOfflineNotToday.
  ///
  /// In en, this message translates to:
  /// **'Offline · not today\'s numbers, left out'**
  String get computeTodayOfflineNotToday;

  /// No description provided for @computeTodayStale.
  ///
  /// In en, this message translates to:
  /// **'Not updated for over 30 minutes, left out'**
  String get computeTodayStale;

  /// No description provided for @computeTodayOfflineAt.
  ///
  /// In en, this message translates to:
  /// **'Offline · numbers from {time}'**
  String computeTodayOfflineAt(String time);

  /// No description provided for @computeTodayOtherZone.
  ///
  /// In en, this message translates to:
  /// **'Different time zone there, recounted for today here'**
  String get computeTodayOtherZone;

  /// No description provided for @computeTodayCountedElsewhere.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 task already counted on another device} other{{n} tasks already counted on another device}}'**
  String computeTodayCountedElsewhere(int n);

  /// No description provided for @computeTodayNotTodayThere.
  ///
  /// In en, this message translates to:
  /// **'Not today there, left out'**
  String get computeTodayNotTodayThere;

  /// date：月-日，如 12-14
  ///
  /// In en, this message translates to:
  /// **'It\'s {date} there, left out'**
  String computeTodayDateThere(String date);

  /// No description provided for @computeTodayTheirDay.
  ///
  /// In en, this message translates to:
  /// **'Counted by its own today'**
  String get computeTodayTheirDay;

  /// No description provided for @computeTodayCounting.
  ///
  /// In en, this message translates to:
  /// **'Counting…'**
  String get computeTodayCounting;

  /// No description provided for @computeTodayNothingNew.
  ///
  /// In en, this message translates to:
  /// **'No new numbers today'**
  String get computeTodayNothingNew;

  /// No description provided for @computeTodayTasks.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 task} other{{n} tasks}}'**
  String computeTodayTasks(int n);

  /// No description provided for @computeMenuTasks.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 task} other{{n} tasks}}'**
  String computeMenuTasks(int n);

  /// No description provided for @computeMenuUpdated.
  ///
  /// In en, this message translates to:
  /// **'Updated {when}'**
  String computeMenuUpdated(String when);

  /// No description provided for @computeMenuRefreshing.
  ///
  /// In en, this message translates to:
  /// **'Refreshing…'**
  String get computeMenuRefreshing;

  /// No description provided for @computeMenuRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get computeMenuRefresh;

  /// No description provided for @computeMenuRefreshAt.
  ///
  /// In en, this message translates to:
  /// **'Refresh · last updated {when}'**
  String computeMenuRefreshAt(String when);

  /// 读不到的设备名，用 computeMenuListSep 隔开
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read: {names}'**
  String computeMenuFailed(String names);

  /// 设备名之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get computeMenuListSep;

  /// No description provided for @computeMenuSummed.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Total of 1 device; each task counted once} other{Total of {n} devices added up; each task counted once}}'**
  String computeMenuSummed(int n);

  /// 读屏用
  ///
  /// In en, this message translates to:
  /// **'Last refreshed {when}, out of date'**
  String aiUsageCardStale(String when);

  /// 读屏标签里各段之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get aiUsageCardSep;

  /// 读屏用
  ///
  /// In en, this message translates to:
  /// **'AI usage, {label}'**
  String aiUsageCardSemantics(String label);

  /// 卡片第一行开头，后面是各订阅剩多少
  ///
  /// In en, this message translates to:
  /// **'Quota'**
  String get aiUsageCardQuota;

  /// 本机没有名字时的设备名
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get aiUsageSourceThisDevice;

  /// 接入额度前的确认框正文；「还原」是同页按钮 aiUsageSettingsRestore
  ///
  /// In en, this message translates to:
  /// **'Once linked, rApp changes {name}\'s status line settings so it hands its quota to rApp. Your status line still shows as before. To undo it, tap Restore and the settings go back as they were.'**
  String aiUsageSettingsLinkText(String name);

  /// No description provided for @aiUsageSettingsFeeNotNumber.
  ///
  /// In en, this message translates to:
  /// **'Monthly fee must be a number'**
  String get aiUsageSettingsFeeNotNumber;

  /// No description provided for @aiUsageSettingsStale.
  ///
  /// In en, this message translates to:
  /// **'Another device just changed these. The latest settings are loaded; please make your change again.'**
  String get aiUsageSettingsStale;

  /// No description provided for @aiUsageSettingsSaved.
  ///
  /// In en, this message translates to:
  /// **'Saved'**
  String get aiUsageSettingsSaved;

  /// No description provided for @aiUsageSettingsFailed.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t work: {error}'**
  String aiUsageSettingsFailed(String error);

  /// No description provided for @aiUsageSettingsLinkTitle.
  ///
  /// In en, this message translates to:
  /// **'Link {name} quota'**
  String aiUsageSettingsLinkTitle(String name);

  /// 按钮：把额度接给 rApp 读
  ///
  /// In en, this message translates to:
  /// **'Link'**
  String get aiUsageSettingsLink;

  /// No description provided for @aiUsageSettingsLinked.
  ///
  /// In en, this message translates to:
  /// **'{name} quota linked'**
  String aiUsageSettingsLinked(String name);

  /// No description provided for @aiUsageSettingsLinkFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t link'**
  String get aiUsageSettingsLinkFailed;

  /// No description provided for @aiUsageSettingsRestoreFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t restore'**
  String get aiUsageSettingsRestoreFailed;

  /// No description provided for @aiUsageSettingsRestored.
  ///
  /// In en, this message translates to:
  /// **'{name}\'s status line settings restored'**
  String aiUsageSettingsRestored(String name);

  /// 按钮和确认框标题
  ///
  /// In en, this message translates to:
  /// **'Clear statistics'**
  String get aiUsageSettingsClearStats;

  /// No description provided for @aiUsageSettingsClearText.
  ///
  /// In en, this message translates to:
  /// **'This device\'s task details and daily totals will be deleted. This can\'t be undone. Quota and settings stay as they are.'**
  String get aiUsageSettingsClearText;

  /// No description provided for @aiUsageSettingsClear.
  ///
  /// In en, this message translates to:
  /// **'Clear'**
  String get aiUsageSettingsClear;

  /// No description provided for @aiUsageSettingsCleared.
  ///
  /// In en, this message translates to:
  /// **'Statistics cleared'**
  String get aiUsageSettingsCleared;

  /// No description provided for @aiUsageSettingsTitle.
  ///
  /// In en, this message translates to:
  /// **'{device} · AI usage'**
  String aiUsageSettingsTitle(String device);

  /// No description provided for @aiUsageSettingsNoTools.
  ///
  /// In en, this message translates to:
  /// **'No AI command-line tools found yet'**
  String get aiUsageSettingsNoTools;

  /// No description provided for @aiUsageSettingsCurrency.
  ///
  /// In en, this message translates to:
  /// **'Display currency'**
  String get aiUsageSettingsCurrency;

  /// No description provided for @aiUsageSettingsSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get aiUsageSettingsSave;

  /// No description provided for @aiUsageSettingsRefreshNow.
  ///
  /// In en, this message translates to:
  /// **'Refresh now'**
  String get aiUsageSettingsRefreshNow;

  /// No description provided for @aiUsageSettingsRefreshed.
  ///
  /// In en, this message translates to:
  /// **'Refreshed'**
  String get aiUsageSettingsRefreshed;

  /// No description provided for @aiUsageSettingsUnsupported.
  ///
  /// In en, this message translates to:
  /// **'Not supported yet'**
  String get aiUsageSettingsUnsupported;

  /// No description provided for @aiUsageSettingsNotFound.
  ///
  /// In en, this message translates to:
  /// **'Not found'**
  String get aiUsageSettingsNotFound;

  /// No description provided for @aiUsageSettingsFoundUnsupported.
  ///
  /// In en, this message translates to:
  /// **'Found · not supported yet'**
  String get aiUsageSettingsFoundUnsupported;

  /// No description provided for @aiUsageSettingsFoundUsed.
  ///
  /// In en, this message translates to:
  /// **'Found · last used {ago}'**
  String aiUsageSettingsFoundUsed(String ago);

  /// No description provided for @aiUsageSettingsFound.
  ///
  /// In en, this message translates to:
  /// **'Found'**
  String get aiUsageSettingsFound;

  /// 自动识别不出订阅时
  ///
  /// In en, this message translates to:
  /// **'Unknown'**
  String get aiUsageSettingsUnknown;

  /// No description provided for @aiUsageSettingsAuto.
  ///
  /// In en, this message translates to:
  /// **'Auto: {plan}'**
  String aiUsageSettingsAuto(String plan);

  /// 行标签，宽 40
  ///
  /// In en, this message translates to:
  /// **'Plan'**
  String get aiUsageSettingsPlan;

  /// 行标签，宽 40：每月订阅费
  ///
  /// In en, this message translates to:
  /// **'Fee'**
  String get aiUsageSettingsFee;

  /// No description provided for @aiUsageSettingsOptional.
  ///
  /// In en, this message translates to:
  /// **'(optional)'**
  String get aiUsageSettingsOptional;

  /// 行标签，宽 40
  ///
  /// In en, this message translates to:
  /// **'Quota'**
  String get aiUsageSettingsQuota;

  /// No description provided for @aiUsageSettingsLinkedState.
  ///
  /// In en, this message translates to:
  /// **'Linked'**
  String get aiUsageSettingsLinkedState;

  /// No description provided for @aiUsageSettingsUnlinkedState.
  ///
  /// In en, this message translates to:
  /// **'Not linked'**
  String get aiUsageSettingsUnlinkedState;

  /// 按钮：把状态栏设置改回原样
  ///
  /// In en, this message translates to:
  /// **'Restore'**
  String get aiUsageSettingsRestore;

  /// No description provided for @aiUsageSettingsAutoRead.
  ///
  /// In en, this message translates to:
  /// **'Read automatically'**
  String get aiUsageSettingsAutoRead;

  /// No description provided for @aiUsageSettingsNoTokens.
  ///
  /// In en, this message translates to:
  /// **'Tokens can\'t be read for now; only work time is counted'**
  String get aiUsageSettingsNoTokens;

  /// No description provided for @aiUsageDetailErrorKey.
  ///
  /// In en, this message translates to:
  /// **'Task details are only shown to devices holding the same key'**
  String get aiUsageDetailErrorKey;

  /// No description provided for @aiUsageDetailErrorOff.
  ///
  /// In en, this message translates to:
  /// **'AI usage is off'**
  String get aiUsageDetailErrorOff;

  /// No description provided for @aiUsageDetailErrorNoData.
  ///
  /// In en, this message translates to:
  /// **'Still counting; check back later'**
  String get aiUsageDetailErrorNoData;

  /// No description provided for @aiUsageDetailErrorOld.
  ///
  /// In en, this message translates to:
  /// **'The rApp on this device is too old'**
  String get aiUsageDetailErrorOld;

  /// No description provided for @aiUsageDetailErrorOther.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read: {error}'**
  String aiUsageDetailErrorOther(String error);

  /// No description provided for @aiUsageDetailTitle.
  ///
  /// In en, this message translates to:
  /// **'{device} · AI usage'**
  String aiUsageDetailTitle(String device);

  /// No description provided for @aiUsageDetailRefreshing.
  ///
  /// In en, this message translates to:
  /// **'Refreshing…'**
  String get aiUsageDetailRefreshing;

  /// No description provided for @aiUsageDetailRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get aiUsageDetailRefresh;

  /// 页签；不是首页的「全景」
  ///
  /// In en, this message translates to:
  /// **'Summary'**
  String get aiUsageDetailTabOverview;

  /// 页签
  ///
  /// In en, this message translates to:
  /// **'Tasks'**
  String get aiUsageDetailTabTasks;

  /// 页签
  ///
  /// In en, this message translates to:
  /// **'Daily'**
  String get aiUsageDetailTabDaily;

  /// No description provided for @aiUsageDetailEmpty.
  ///
  /// In en, this message translates to:
  /// **'AI usage is off, or there\'s no data yet'**
  String get aiUsageDetailEmpty;

  /// 认不出的订阅
  ///
  /// In en, this message translates to:
  /// **'Unknown'**
  String get aiUsageDetailUnknown;

  /// No description provided for @aiUsageDetailPayg.
  ///
  /// In en, this message translates to:
  /// **'Pay as you go, no quota'**
  String get aiUsageDetailPayg;

  /// No description provided for @aiUsageDetailTokensOnly.
  ///
  /// In en, this message translates to:
  /// **'Tokens only'**
  String get aiUsageDetailTokensOnly;

  /// No description provided for @aiUsageDetailQuotaUnlinked.
  ///
  /// In en, this message translates to:
  /// **'Quota not linked'**
  String get aiUsageDetailQuotaUnlinked;

  /// No description provided for @aiUsageDetailOfflineNoQuota.
  ///
  /// In en, this message translates to:
  /// **'Device offline; quota not shown'**
  String get aiUsageDetailOfflineNoQuota;

  /// No description provided for @aiUsageDetailNoQuotaYet.
  ///
  /// In en, this message translates to:
  /// **'Quota not read yet'**
  String get aiUsageDetailNoQuotaYet;

  /// No description provided for @aiUsageDetailRefreshedAgo.
  ///
  /// In en, this message translates to:
  /// **'Last refreshed {when} ({ago})'**
  String aiUsageDetailRefreshedAgo(String when, String ago);

  /// No description provided for @aiUsageDetailNotReadYet.
  ///
  /// In en, this message translates to:
  /// **'Not read yet'**
  String get aiUsageDetailNotReadYet;

  /// 额度窗口已重置、恢复
  ///
  /// In en, this message translates to:
  /// **'Recovered'**
  String get aiUsageDetailRecovered;

  /// No description provided for @aiUsageDetailUsed.
  ///
  /// In en, this message translates to:
  /// **'{pct}% used'**
  String aiUsageDetailUsed(int pct);

  /// reset：什么时候恢复
  ///
  /// In en, this message translates to:
  /// **'{pct}% used · {reset}'**
  String aiUsageDetailUsedReset(int pct, String reset);

  /// No description provided for @aiUsageDetailNeverUsed.
  ///
  /// In en, this message translates to:
  /// **'Not used'**
  String get aiUsageDetailNeverUsed;

  /// window：额度窗口名，如「5 小时」「本周」
  ///
  /// In en, this message translates to:
  /// **'{window} recovered'**
  String aiUsageDetailWindowRecovered(String window);

  /// No description provided for @aiUsageDetailWindowUsed.
  ///
  /// In en, this message translates to:
  /// **'{window} {pct}% used'**
  String aiUsageDetailWindowUsed(String window, int pct);

  /// No description provided for @aiUsageDetailWindowUsedReset.
  ///
  /// In en, this message translates to:
  /// **'{window} {pct}% used ({reset})'**
  String aiUsageDetailWindowUsedReset(String window, int pct, String reset);

  /// No description provided for @aiUsageDetailEta.
  ///
  /// In en, this message translates to:
  /// **'↑ At this pace, the {window} window runs out in about {min} min'**
  String aiUsageDetailEta(String window, String min);

  /// No description provided for @aiUsageDetailRefreshedAgoNoNew.
  ///
  /// In en, this message translates to:
  /// **'Last refreshed {when} ({ago}), no new data since'**
  String aiUsageDetailRefreshedAgoNoNew(String when, String ago);

  /// No description provided for @aiUsageDetailRefreshedAt.
  ///
  /// In en, this message translates to:
  /// **'Last refreshed {when}'**
  String aiUsageDetailRefreshedAt(String when);

  /// No description provided for @aiUsageDetailCounting.
  ///
  /// In en, this message translates to:
  /// **'Counting…'**
  String get aiUsageDetailCounting;

  /// No description provided for @aiUsageDetailNoSubs.
  ///
  /// In en, this message translates to:
  /// **'No subscriptions being counted'**
  String get aiUsageDetailNoSubs;

  /// No description provided for @aiUsageDetailToday.
  ///
  /// In en, this message translates to:
  /// **'Today'**
  String get aiUsageDetailToday;

  /// No description provided for @aiUsageDetailThisWeek.
  ///
  /// In en, this message translates to:
  /// **'This week'**
  String get aiUsageDetailThisWeek;

  /// No description provided for @aiUsageDetailThisMonth.
  ///
  /// In en, this message translates to:
  /// **'This month'**
  String get aiUsageDetailThisMonth;

  /// 表格的行名和列名
  ///
  /// In en, this message translates to:
  /// **'Tasks'**
  String get aiUsageDetailTasks;

  /// 各任务时长相加
  ///
  /// In en, this message translates to:
  /// **'Work'**
  String get aiUsageDetailWork;

  /// 有任务在跑的真实时间
  ///
  /// In en, this message translates to:
  /// **'Busy'**
  String get aiUsageDetailBusy;

  /// No description provided for @aiUsageDetailCacheRead.
  ///
  /// In en, this message translates to:
  /// **'Cache read'**
  String get aiUsageDetailCacheRead;

  /// No description provided for @aiUsageDetailCost.
  ///
  /// In en, this message translates to:
  /// **'Cost'**
  String get aiUsageDetailCost;

  /// No description provided for @aiUsageDetailEquivNote.
  ///
  /// In en, this message translates to:
  /// **'≈ at API prices; your subscription isn\'t charged this'**
  String get aiUsageDetailEquivNote;

  /// No description provided for @aiUsageDetailRateNote.
  ///
  /// In en, this message translates to:
  /// **'Approx., at a fixed exchange rate'**
  String get aiUsageDetailRateNote;

  /// No description provided for @aiUsageDetailUnpriced.
  ///
  /// In en, this message translates to:
  /// **'Some models have no price; their cost isn\'t included'**
  String get aiUsageDetailUnpriced;

  /// No description provided for @aiUsageDetailPricedAt.
  ///
  /// In en, this message translates to:
  /// **'Prices from the official sites as of {date}'**
  String aiUsageDetailPricedAt(String date);

  /// No description provided for @aiUsageDetailAll90.
  ///
  /// In en, this message translates to:
  /// **'All (90 days)'**
  String get aiUsageDetailAll90;

  /// No description provided for @aiUsageDetailSort.
  ///
  /// In en, this message translates to:
  /// **'Sort'**
  String get aiUsageDetailSort;

  /// 排序：最近活动的在前
  ///
  /// In en, this message translates to:
  /// **'Recent'**
  String get aiUsageDetailRecent;

  /// No description provided for @aiUsageDetailLoading.
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get aiUsageDetailLoading;

  /// No description provided for @aiUsageDetailNoTasks.
  ///
  /// In en, this message translates to:
  /// **'No tasks in this period'**
  String get aiUsageDetailNoTasks;

  /// No description provided for @aiUsageDetailOpenTerm.
  ///
  /// In en, this message translates to:
  /// **'● = terminal still open'**
  String get aiUsageDetailOpenTerm;

  /// No description provided for @aiUsageDetailOpenTermJump.
  ///
  /// In en, this message translates to:
  /// **'● = terminal still open; open a task to jump to it'**
  String get aiUsageDetailOpenTermJump;

  /// No description provided for @aiUsageDetailUntitled.
  ///
  /// In en, this message translates to:
  /// **'(untitled)'**
  String get aiUsageDetailUntitled;

  /// No description provided for @aiUsageDetailTokens.
  ///
  /// In en, this message translates to:
  /// **'In {input} · cache write {cacheWrite} · cache read {cacheRead} · out {output}'**
  String aiUsageDetailTokens(String input, String cacheWrite, String cacheRead, String output);

  /// No description provided for @aiUsageDetailStartLast.
  ///
  /// In en, this message translates to:
  /// **'Started {start} · last active {last}'**
  String aiUsageDetailStartLast(String start, String last);

  /// No description provided for @aiUsageDetailNoTokens.
  ///
  /// In en, this message translates to:
  /// **'Tokens can\'t be read; only work time is counted'**
  String get aiUsageDetailNoTokens;

  /// model：厂家和型号，如 Claude opus
  ///
  /// In en, this message translates to:
  /// **'{model}: {tokens} · {cost}'**
  String aiUsageDetailModelLine(String model, String tokens, String cost);

  /// No description provided for @aiUsageDetailSubtasks.
  ///
  /// In en, this message translates to:
  /// **'Subtasks: {tokens} · {cost}'**
  String aiUsageDetailSubtasks(String tokens, String cost);

  /// No description provided for @aiUsageDetailGoToTerm.
  ///
  /// In en, this message translates to:
  /// **'Go to this terminal'**
  String get aiUsageDetailGoToTerm;

  /// No description provided for @aiUsageDetailLast30.
  ///
  /// In en, this message translates to:
  /// **'Last 30 days'**
  String get aiUsageDetailLast30;

  /// No description provided for @aiUsageDetailMonth.
  ///
  /// In en, this message translates to:
  /// **'{month}/{year}'**
  String aiUsageDetailMonth(int year, int month);

  /// No description provided for @aiUsageDetailTotal30.
  ///
  /// In en, this message translates to:
  /// **'30-day total'**
  String get aiUsageDetailTotal30;

  /// No description provided for @aiUsageDetailMonthTotal.
  ///
  /// In en, this message translates to:
  /// **'Month {month} total'**
  String aiUsageDetailMonthTotal(int month);

  /// No description provided for @aiUsageDetailOlder.
  ///
  /// In en, this message translates to:
  /// **'Previous month'**
  String get aiUsageDetailOlder;

  /// No description provided for @aiUsageDetailNewer.
  ///
  /// In en, this message translates to:
  /// **'Next month'**
  String get aiUsageDetailNewer;

  /// No description provided for @aiUsageDetailPickBar.
  ///
  /// In en, this message translates to:
  /// **'Tap a bar to see that day'**
  String get aiUsageDetailPickBar;

  /// No description provided for @aiUsageDetailNoRecords.
  ///
  /// In en, this message translates to:
  /// **'No records in this period'**
  String get aiUsageDetailNoRecords;

  /// No description provided for @aiUsageDetailDate.
  ///
  /// In en, this message translates to:
  /// **'Date'**
  String get aiUsageDetailDate;

  /// No description provided for @aiUsageDetailCacheReadApart.
  ///
  /// In en, this message translates to:
  /// **'Cache read, counted apart: {tokens}'**
  String aiUsageDetailCacheReadApart(String tokens);

  /// 读屏用
  ///
  /// In en, this message translates to:
  /// **'Headroom {headroom}, {word}'**
  String loadRowSemantics(String headroom, String word);

  /// 设备栏里那一行的名字：这台设备还剩多少余力
  ///
  /// In en, this message translates to:
  /// **'Headroom'**
  String get loadRowHeadroom;

  /// 磁盘照现在的速度多久写满
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Full in about 1 hour} other{Full in about {n} hours}}'**
  String loadRowFullInHours(int n);

  /// No description provided for @loadRowFullInMinutes.
  ///
  /// In en, this message translates to:
  /// **'Full in about {n} min'**
  String loadRowFullInMinutes(int n);

  /// No description provided for @loadRowMemory.
  ///
  /// In en, this message translates to:
  /// **'Memory'**
  String get loadRowMemory;

  /// No description provided for @loadRowInTerm.
  ///
  /// In en, this message translates to:
  /// **'(terminal {term})'**
  String loadRowInTerm(String term);

  /// No description provided for @loadRowCoresLoad.
  ///
  /// In en, this message translates to:
  /// **'({cores} cores, load {load})'**
  String loadRowCoresLoad(String cores, String load);

  /// No description provided for @loadRowCores.
  ///
  /// In en, this message translates to:
  /// **'({cores} cores)'**
  String loadRowCores(String cores);

  /// No description provided for @loadRowLoad.
  ///
  /// In en, this message translates to:
  /// **'(load {load})'**
  String loadRowLoad(String load);

  /// No description provided for @loadRowMemFree.
  ///
  /// In en, this message translates to:
  /// **'{avail} free of {total}'**
  String loadRowMemFree(String avail, String total);

  /// No description provided for @loadRowPluggedIn.
  ///
  /// In en, this message translates to:
  /// **'Plugged in'**
  String get loadRowPluggedIn;

  /// No description provided for @loadRowDataFolder.
  ///
  /// In en, this message translates to:
  /// **'data folder'**
  String get loadRowDataFolder;

  /// No description provided for @loadRowUpdateCache.
  ///
  /// In en, this message translates to:
  /// **'update cache'**
  String get loadRowUpdateCache;

  /// No description provided for @loadRowHomeFolder.
  ///
  /// In en, this message translates to:
  /// **'home folder'**
  String get loadRowHomeFolder;

  /// No description provided for @loadRowTermPath.
  ///
  /// In en, this message translates to:
  /// **'{path} ({n, plural, =1{1 terminal} other{{n} terminals}})'**
  String loadRowTermPath(String path, int n);

  /// 磁盘覆盖的各项之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get loadRowListSep;

  /// No description provided for @loadRowUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Can\'t read'**
  String get loadRowUnreadable;

  /// No description provided for @loadRowDiskFree.
  ///
  /// In en, this message translates to:
  /// **'{avail} free'**
  String loadRowDiskFree(String avail);

  /// No description provided for @loadRowDiskFreeShare.
  ///
  /// In en, this message translates to:
  /// **'{avail} free ({pct})'**
  String loadRowDiskFreeShare(String avail, String pct);

  /// No description provided for @loadRowInodeFree.
  ///
  /// In en, this message translates to:
  /// **'inodes {pct}% free'**
  String loadRowInodeFree(int pct);

  /// No description provided for @loadRowDisk.
  ///
  /// In en, this message translates to:
  /// **'Disk'**
  String get loadRowDisk;

  /// No description provided for @loadRowCovers.
  ///
  /// In en, this message translates to:
  /// **'Covers: {cover}'**
  String loadRowCovers(String cover);

  /// No description provided for @loadRowHeat.
  ///
  /// In en, this message translates to:
  /// **'Heat'**
  String get loadRowHeat;

  /// No description provided for @loadRowBattery.
  ///
  /// In en, this message translates to:
  /// **'Battery'**
  String get loadRowBattery;

  /// No description provided for @loadRowTopProcesses.
  ///
  /// In en, this message translates to:
  /// **'Show top processes'**
  String get loadRowTopProcesses;

  /// No description provided for @loadRowFindCause.
  ///
  /// In en, this message translates to:
  /// **'Find the cause'**
  String get loadRowFindCause;

  /// No description provided for @lifecycleHubExited.
  ///
  /// In en, this message translates to:
  /// **'rapp-hub has quit'**
  String get lifecycleHubExited;

  /// No description provided for @lifecycleHubRestartFailed.
  ///
  /// In en, this message translates to:
  /// **'rapp-hub couldn\'t restart; try opening the app again'**
  String get lifecycleHubRestartFailed;

  /// No description provided for @lifecycleSessionEnded.
  ///
  /// In en, this message translates to:
  /// **'This session has ended'**
  String get lifecycleSessionEnded;

  /// 按钮：被别的设备接过去的会话，拿回本机
  ///
  /// In en, this message translates to:
  /// **'Take back'**
  String get lifecycleTakeBack;

  /// No description provided for @lifecycleReconnect.
  ///
  /// In en, this message translates to:
  /// **'Reconnect'**
  String get lifecycleReconnect;

  /// No description provided for @lifecycleWindowElsewhere.
  ///
  /// In en, this message translates to:
  /// **'This window is open on another device'**
  String get lifecycleWindowElsewhere;

  /// No description provided for @lifecycleWindowOn.
  ///
  /// In en, this message translates to:
  /// **'This window is open on {device}'**
  String lifecycleWindowOn(String device);

  /// 卡片上：这个会话正在别的设备上开着
  ///
  /// In en, this message translates to:
  /// **'Open on another device'**
  String get lifecycleOpenElsewhere;

  /// No description provided for @lifecycleOpenOn.
  ///
  /// In en, this message translates to:
  /// **'Open on {device}'**
  String lifecycleOpenOn(String device);

  /// 会话断开的原因（后面同类）
  ///
  /// In en, this message translates to:
  /// **'You disconnected'**
  String get lifecycleDropUser;

  /// No description provided for @lifecycleDropBackground.
  ///
  /// In en, this message translates to:
  /// **'Went to the background'**
  String get lifecycleDropBackground;

  /// No description provided for @lifecycleDropFolded.
  ///
  /// In en, this message translates to:
  /// **'Folded in Overview'**
  String get lifecycleDropFolded;

  /// No description provided for @lifecycleDropRemoteQuit.
  ///
  /// In en, this message translates to:
  /// **'The app was closed on the remote computer'**
  String get lifecycleDropRemoteQuit;

  /// No description provided for @lifecycleDropPasswordChanged.
  ///
  /// In en, this message translates to:
  /// **'The other device changed its password. Enter it again'**
  String get lifecycleDropPasswordChanged;

  /// No description provided for @lifecycleDropPasswordRequired.
  ///
  /// In en, this message translates to:
  /// **'Password needed'**
  String get lifecycleDropPasswordRequired;

  /// No description provided for @lifecycleDropBadPassword.
  ///
  /// In en, this message translates to:
  /// **'Wrong password'**
  String get lifecycleDropBadPassword;

  /// No description provided for @lifecycleDropRelayNotSet.
  ///
  /// In en, this message translates to:
  /// **'No relay set. Add it with ID@IP'**
  String get lifecycleDropRelayNotSet;

  /// No description provided for @lifecycleDropRelayUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the relay'**
  String get lifecycleDropRelayUnreachable;

  /// No description provided for @lifecycleDropRelayIdentity.
  ///
  /// In en, this message translates to:
  /// **'The relay\'s identity doesn\'t match. Check the access point and key'**
  String get lifecycleDropRelayIdentity;

  /// No description provided for @lifecycleDropKeyChanged.
  ///
  /// In en, this message translates to:
  /// **'The relay changed its key. Go to This device → enter the new key'**
  String get lifecycleDropKeyChanged;

  /// No description provided for @lifecycleDropBadKey.
  ///
  /// In en, this message translates to:
  /// **'Wrong key'**
  String get lifecycleDropBadKey;

  /// No description provided for @lifecycleDropHostKeyMismatch.
  ///
  /// In en, this message translates to:
  /// **'The other device\'s device key changed'**
  String get lifecycleDropHostKeyMismatch;

  /// 整句，带句号：后面接「正在重连…」时另起一句（lifecycleSentenceThenReconnecting）
  ///
  /// In en, this message translates to:
  /// **'The other device doesn\'t know this one yet. Scan its QR code again, or add it again with its device password.'**
  String get lifecycleDropNotTrusted;

  /// The relay doesn't know the ID, and nothing says whether the device is only off or its ID is gone: say both
  ///
  /// In en, this message translates to:
  /// **'Can\'t connect: the other device may be off, or this ID may be gone'**
  String get lifecycleDropUnknownId;

  /// Adding a device by its ID: the relay says it has no device with that ID
  ///
  /// In en, this message translates to:
  /// **'No such ID. Check the number'**
  String get addDeviceNoSuchId;

  /// 整句，带句号。Only when the relay knew this ID earlier and now does not: the ID is gone for sure
  ///
  /// In en, this message translates to:
  /// **'This ID is gone. Remove it from the device list, or add that device again.'**
  String get lifecycleDropIdGone;

  /// No description provided for @lifecycleDropBadAddress.
  ///
  /// In en, this message translates to:
  /// **'The access point address is wrong'**
  String get lifecycleDropBadAddress;

  /// No description provided for @lifecycleDropLocked.
  ///
  /// In en, this message translates to:
  /// **'Too many wrong tries. Try again later'**
  String get lifecycleDropLocked;

  /// No description provided for @lifecycleDropLockedFor.
  ///
  /// In en, this message translates to:
  /// **'Too many wrong tries. Try again in {seconds, plural, =1{1 second} other{{seconds} seconds}}'**
  String lifecycleDropLockedFor(int seconds);

  /// No description provided for @lifecycleDropRelayLimit.
  ///
  /// In en, this message translates to:
  /// **'Over the relay\'s limit. Try again later'**
  String get lifecycleDropRelayLimit;

  /// No description provided for @lifecycleDropRelayClosed.
  ///
  /// In en, this message translates to:
  /// **'The relay isn\'t taking new devices'**
  String get lifecycleDropRelayClosed;

  /// No description provided for @lifecycleDropPeerOffline.
  ///
  /// In en, this message translates to:
  /// **'The other device is offline'**
  String get lifecycleDropPeerOffline;

  /// No description provided for @lifecycleDropNoAddress.
  ///
  /// In en, this message translates to:
  /// **'No address. Add it again with ID@IP'**
  String get lifecycleDropNoAddress;

  /// No description provided for @lifecycleDropTimeout.
  ///
  /// In en, this message translates to:
  /// **'Connection timed out'**
  String get lifecycleDropTimeout;

  /// No description provided for @lifecycleDropNetworkDown.
  ///
  /// In en, this message translates to:
  /// **'The network is down'**
  String get lifecycleDropNetworkDown;

  /// No description provided for @lifecycleDropGuiNotConnected.
  ///
  /// In en, this message translates to:
  /// **'This device didn\'t connect to the session'**
  String get lifecycleDropGuiNotConnected;

  /// No description provided for @lifecyclePasswordHint.
  ///
  /// In en, this message translates to:
  /// **'Enter the other computer\'s device password (on its This device page, not its login password)'**
  String get lifecyclePasswordHint;

  /// No description provided for @lifecycleTimeoutRelayHint.
  ///
  /// In en, this message translates to:
  /// **'Connection timed out, cause not known yet. Check that the other device is online and the ID is right, and check the relay access point, network isolation, and whether the firewall allows the relay\'s port.'**
  String get lifecycleTimeoutRelayHint;

  /// 填进 lifecycleTimeoutDirectHint 的 {udp}；知道端口时代码直接写 UDP 1234
  ///
  /// In en, this message translates to:
  /// **'UDP listening port (as set on the other device)'**
  String get lifecycleUdpListenPort;

  /// No description provided for @lifecycleTimeoutDirectHint.
  ///
  /// In en, this message translates to:
  /// **'Connection timed out, cause not known yet. Check that the other device is online and the ID/IP is right, check network isolation, and allow rApp\'s {udp} in the other device\'s firewall and the network firewall.'**
  String lifecycleTimeoutDirectHint(String udp);

  /// No description provided for @lifecycleReconnecting.
  ///
  /// In en, this message translates to:
  /// **'Reconnecting…'**
  String get lifecycleReconnecting;

  /// 断开原因是短语（不带句号）时，后面接「正在重连」
  ///
  /// In en, this message translates to:
  /// **'{reason}. Reconnecting…'**
  String lifecycleReasonThenReconnecting(String reason);

  /// 断开原因已经是带句号的整句时，「正在重连」另起一句
  ///
  /// In en, this message translates to:
  /// **'{reason} Reconnecting…'**
  String lifecycleSentenceThenReconnecting(String reason);

  /// No description provided for @lifecycleWaitRelay.
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the relay. Reconnects when it\'s back'**
  String get lifecycleWaitRelay;

  /// No description provided for @lifecycleWaitPeer.
  ///
  /// In en, this message translates to:
  /// **'The other device is offline. Connects when it\'s back online'**
  String get lifecycleWaitPeer;

  /// No description provided for @lifecycleWaitPeerNetwork.
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the other device\'s network. Retrying…'**
  String get lifecycleWaitPeerNetwork;

  /// 盘点里的分组：程序在等你
  ///
  /// In en, this message translates to:
  /// **'Waiting for you'**
  String get inventoryTierWaiting;

  /// No description provided for @inventoryTierFault.
  ///
  /// In en, this message translates to:
  /// **'Error'**
  String get inventoryTierFault;

  /// No description provided for @inventoryTierDone.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get inventoryTierDone;

  /// No description provided for @inventoryTierWorking.
  ///
  /// In en, this message translates to:
  /// **'Working'**
  String get inventoryTierWorking;

  /// No description provided for @inventoryTierIdle.
  ///
  /// In en, this message translates to:
  /// **'Idle'**
  String get inventoryTierIdle;

  /// 时长，填进 inventoryOpenFor / inventoryEndedAgo
  ///
  /// In en, this message translates to:
  /// **'less than a minute'**
  String get inventoryUnderAMinute;

  /// No description provided for @inventoryMinutes.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 minute} other{{n} minutes}}'**
  String inventoryMinutes(int n);

  /// No description provided for @inventoryHours.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 hour} other{{n} hours}}'**
  String inventoryHours(int n);

  /// No description provided for @inventoryDays.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 day} other{{n} days}}'**
  String inventoryDays(int n);

  /// No description provided for @inventoryOpenFor.
  ///
  /// In en, this message translates to:
  /// **'Open for {span}'**
  String inventoryOpenFor(String span);

  /// 文字终端怎么结束的：收起了
  ///
  /// In en, this message translates to:
  /// **'Hidden'**
  String get inventoryHowParked;

  /// No description provided for @inventoryHowEnded.
  ///
  /// In en, this message translates to:
  /// **'Ended'**
  String get inventoryHowEnded;

  /// No description provided for @inventoryHowExited.
  ///
  /// In en, this message translates to:
  /// **'Exited'**
  String get inventoryHowExited;

  /// No description provided for @inventoryHowDropped.
  ///
  /// In en, this message translates to:
  /// **'Disconnected'**
  String get inventoryHowDropped;

  /// 例：3 小时前收起
  ///
  /// In en, this message translates to:
  /// **'{how} {span} ago'**
  String inventoryEndedAgo(String span, String how);

  /// 终端记录的一行（后面同类）
  ///
  /// In en, this message translates to:
  /// **'Opened'**
  String get inventoryLineOpen;

  /// No description provided for @inventoryLineResumeLatest.
  ///
  /// In en, this message translates to:
  /// **'Resumed (last conversation)'**
  String get inventoryLineResumeLatest;

  /// No description provided for @inventoryLineResume.
  ///
  /// In en, this message translates to:
  /// **'Resumed'**
  String get inventoryLineResume;

  /// No description provided for @inventoryLineSaid.
  ///
  /// In en, this message translates to:
  /// **'Said: {text}'**
  String inventoryLineSaid(String text);

  /// No description provided for @inventoryLineCommandNotKept.
  ///
  /// In en, this message translates to:
  /// **'A command (not recorded)'**
  String get inventoryLineCommandNotKept;

  /// No description provided for @inventoryLineCommand.
  ///
  /// In en, this message translates to:
  /// **'Command: {text}'**
  String inventoryLineCommand(String text);

  /// No description provided for @inventoryLineKeys.
  ///
  /// In en, this message translates to:
  /// **'Keyboard input'**
  String get inventoryLineKeys;

  /// No description provided for @inventoryLineProgram.
  ///
  /// In en, this message translates to:
  /// **'Program: {program}'**
  String inventoryLineProgram(String program);

  /// No description provided for @inventoryLineStop.
  ///
  /// In en, this message translates to:
  /// **'Stopped: {state}'**
  String inventoryLineStop(String state);

  /// No description provided for @inventoryLineLost.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 line lost} other{{n} lines lost}}'**
  String inventoryLineLost(int n);

  /// No description provided for @inventoryLineFull.
  ///
  /// In en, this message translates to:
  /// **'The record is full; from now on only resumes and ends are kept'**
  String get inventoryLineFull;

  /// No description provided for @inventoryListViewRecord.
  ///
  /// In en, this message translates to:
  /// **'View record'**
  String get inventoryListViewRecord;

  /// 盘点底下的折叠组：收起的终端
  ///
  /// In en, this message translates to:
  /// **'Hidden'**
  String get inventoryListParked;

  /// No description provided for @inventoryListHistory.
  ///
  /// In en, this message translates to:
  /// **'History'**
  String get inventoryListHistory;

  /// No description provided for @inventoryListErrorRetry.
  ///
  /// In en, this message translates to:
  /// **'{device}: {error} · Tap to try again'**
  String inventoryListErrorRetry(String device, String error);

  /// No description provided for @inventoryListMore.
  ///
  /// In en, this message translates to:
  /// **'Show more'**
  String get inventoryListMore;

  /// 按钮：把结束的终端接回来
  ///
  /// In en, this message translates to:
  /// **'Resume'**
  String get inventoryListResume;

  /// No description provided for @inventoryListParkBusy.
  ///
  /// In en, this message translates to:
  /// **'The program is still working or waiting for you. Hiding it will interrupt it. Hide it anyway?'**
  String get inventoryListParkBusy;

  /// No description provided for @logModelPeerTooOld.
  ///
  /// In en, this message translates to:
  /// **'The other device\'s rApp is too old to show its logs'**
  String get logModelPeerTooOld;

  /// 日志页三张卡片的名字（后两条同）
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t connect'**
  String get logScreenUnreachable;

  /// No description provided for @logScreenRefused.
  ///
  /// In en, this message translates to:
  /// **'Refused'**
  String get logScreenRefused;

  /// No description provided for @logScreenFault.
  ///
  /// In en, this message translates to:
  /// **'Service errors'**
  String get logScreenFault;

  /// No description provided for @logScreenYesterday.
  ///
  /// In en, this message translates to:
  /// **'Yesterday {time}'**
  String logScreenYesterday(String time);

  /// No description provided for @logScreenBack.
  ///
  /// In en, this message translates to:
  /// **'‹ Back'**
  String get logScreenBack;

  /// No description provided for @logScreenTitle.
  ///
  /// In en, this message translates to:
  /// **'Logs'**
  String get logScreenTitle;

  /// No description provided for @logScreenSearch.
  ///
  /// In en, this message translates to:
  /// **'Search…'**
  String get logScreenSearch;

  /// No description provided for @logScreenRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get logScreenRefresh;

  /// No description provided for @logScreenOpenFolder.
  ///
  /// In en, this message translates to:
  /// **'Open folder'**
  String get logScreenOpenFolder;

  /// No description provided for @logScreenThisDevice.
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get logScreenThisDevice;

  /// No description provided for @logScreenNoneIn24h.
  ///
  /// In en, this message translates to:
  /// **'None in the last 24 hours'**
  String get logScreenNoneIn24h;

  /// No description provided for @logScreenProblemsOnly.
  ///
  /// In en, this message translates to:
  /// **'Problems only'**
  String get logScreenProblemsOnly;

  /// No description provided for @logScreenAll.
  ///
  /// In en, this message translates to:
  /// **'All'**
  String get logScreenAll;

  /// No description provided for @logScreenSource.
  ///
  /// In en, this message translates to:
  /// **'Source:'**
  String get logScreenSource;

  /// arrow 是 ▾ 或 ▸
  ///
  /// In en, this message translates to:
  /// **'Startup output {arrow}'**
  String logScreenStartupOutput(String arrow);

  /// span 是「 · 12:00:00–12:02:00」或空
  ///
  /// In en, this message translates to:
  /// **'1 minute either side{span}'**
  String logScreenAround(String span);

  /// No description provided for @logScreenAroundClose.
  ///
  /// In en, this message translates to:
  /// **'× Back'**
  String get logScreenAroundClose;

  /// No description provided for @logScreenPendingNew.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 new entry} other{{n} new entries}}'**
  String logScreenPendingNew(int n);

  /// No description provided for @logScreenLoading.
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get logScreenLoading;

  /// No description provided for @logScreenLoadOlder.
  ///
  /// In en, this message translates to:
  /// **'Load older'**
  String get logScreenLoadOlder;

  /// No description provided for @logScreenNoOlder.
  ///
  /// In en, this message translates to:
  /// **'Nothing older'**
  String get logScreenNoOlder;

  /// No description provided for @logScreenSeeAround.
  ///
  /// In en, this message translates to:
  /// **'See ±1 minute around'**
  String get logScreenSeeAround;

  /// No description provided for @debugPanelTitle.
  ///
  /// In en, this message translates to:
  /// **'Debug'**
  String get debugPanelTitle;

  /// No description provided for @debugPanelFps.
  ///
  /// In en, this message translates to:
  /// **'Screen {fps} fps'**
  String debugPanelFps(int fps);

  /// No description provided for @diagPauseOn.
  ///
  /// In en, this message translates to:
  /// **'This pauses Host\'s scheduled tasks: {jobs}.'**
  String diagPauseOn(String jobs);

  /// No description provided for @diagPauseOff.
  ///
  /// In en, this message translates to:
  /// **'Already stopped, left as they are: {jobs}.'**
  String diagPauseOff(String jobs);

  /// No description provided for @diagPauseRestore.
  ///
  /// In en, this message translates to:
  /// **'To turn them back on later, go to Host settings.'**
  String get diagPauseRestore;

  /// 列定时任务名字时的分隔符
  ///
  /// In en, this message translates to:
  /// **', '**
  String get diagListSeparator;

  /// No description provided for @diagFailed.
  ///
  /// In en, this message translates to:
  /// **'That didn\'t work'**
  String get diagFailed;

  /// No description provided for @diagPromptSaved.
  ///
  /// In en, this message translates to:
  /// **'Prompt saved. The next analysis will use it'**
  String get diagPromptSaved;

  /// No description provided for @diagTitle.
  ///
  /// In en, this message translates to:
  /// **'Resource check · {device}'**
  String diagTitle(String device);

  /// No description provided for @diagAgain.
  ///
  /// In en, this message translates to:
  /// **'Analyze again'**
  String get diagAgain;

  /// No description provided for @diagEditPrompt.
  ///
  /// In en, this message translates to:
  /// **'Edit prompt'**
  String get diagEditPrompt;

  /// No description provided for @diagRunLog.
  ///
  /// In en, this message translates to:
  /// **'Run history'**
  String get diagRunLog;

  /// No description provided for @diagStarting.
  ///
  /// In en, this message translates to:
  /// **'Starting…'**
  String get diagStarting;

  /// No description provided for @diagNoRun.
  ///
  /// In en, this message translates to:
  /// **'No analysis yet'**
  String get diagNoRun;

  /// No description provided for @diagWaiting.
  ///
  /// In en, this message translates to:
  /// **'Opened the terminal “{terminal}” on {device}. {tool} is analyzing. The plans will show up here once they are written.'**
  String diagWaiting(String device, String terminal, String tool);

  /// No description provided for @diagLookFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t check this time: {error}'**
  String diagLookFailed(String error);

  /// No description provided for @diagBadPlans.
  ///
  /// In en, this message translates to:
  /// **'rApp can\'t read the plans the AI wrote: {why}'**
  String diagBadPlans(String why);

  /// No description provided for @diagNoReason.
  ///
  /// In en, this message translates to:
  /// **'no reason given'**
  String get diagNoReason;

  /// No description provided for @diagBadRetry.
  ///
  /// In en, this message translates to:
  /// **'Tap “Analyze again” to have it rewrite them.'**
  String get diagBadRetry;

  /// No description provided for @diagNoPlans.
  ///
  /// In en, this message translates to:
  /// **'The AI didn\'t write any plans'**
  String get diagNoPlans;

  /// No description provided for @diagDoneAt.
  ///
  /// In en, this message translates to:
  /// **'Done · {time}'**
  String diagDoneAt(String time);

  /// 按钮：执行一个方案
  ///
  /// In en, this message translates to:
  /// **'Run'**
  String get diagApply;

  /// No description provided for @diagAdvice.
  ///
  /// In en, this message translates to:
  /// **'Advice · rApp won\'t do this for you'**
  String get diagAdvice;

  /// No description provided for @diagEffect.
  ///
  /// In en, this message translates to:
  /// **'Afterwards: {effect}'**
  String diagEffect(String effect);

  /// No description provided for @diagPausesJobs.
  ///
  /// In en, this message translates to:
  /// **'Scheduled tasks it pauses: {jobs}'**
  String diagPausesJobs(String jobs);

  /// No description provided for @diagApplyFailed.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t run: {error}'**
  String diagApplyFailed(String error);

  /// No description provided for @diagPromptReset.
  ///
  /// In en, this message translates to:
  /// **'Back to the default'**
  String get diagPromptReset;

  /// No description provided for @diagPromptHelp.
  ///
  /// In en, this message translates to:
  /// **'The AI tool follows this text when it analyzes. rApp adds the readings, the scheduled tasks and how to write the plans after it, so you don\'t need to write those.'**
  String get diagPromptHelp;

  /// No description provided for @diagPromptDefault.
  ///
  /// In en, this message translates to:
  /// **'Restore default'**
  String get diagPromptDefault;

  /// No description provided for @diagSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get diagSave;

  /// No description provided for @diagRunLogEmpty.
  ///
  /// In en, this message translates to:
  /// **'No plans run yet'**
  String get diagRunLogEmpty;

  /// No description provided for @diagPlanNumber.
  ///
  /// In en, this message translates to:
  /// **'Plan {n}'**
  String diagPlanNumber(String n);

  /// No description provided for @diagSucceeded.
  ///
  /// In en, this message translates to:
  /// **'Succeeded'**
  String get diagSucceeded;

  /// No description provided for @diagFailedShort.
  ///
  /// In en, this message translates to:
  /// **'Failed'**
  String get diagFailedShort;

  /// 定时任务「什么时候」的选项
  ///
  /// In en, this message translates to:
  /// **'Every day'**
  String get hostCronDaily;

  /// No description provided for @hostCronWeekdays.
  ///
  /// In en, this message translates to:
  /// **'Weekdays'**
  String get hostCronWeekdays;

  /// No description provided for @hostCronWeekly.
  ///
  /// In en, this message translates to:
  /// **'Every week'**
  String get hostCronWeekly;

  /// No description provided for @hostCronEvery.
  ///
  /// In en, this message translates to:
  /// **'At an interval'**
  String get hostCronEvery;

  /// No description provided for @hostCronOnce.
  ///
  /// In en, this message translates to:
  /// **'Once'**
  String get hostCronOnce;

  /// No description provided for @hostCronOwnExpr.
  ///
  /// In en, this message translates to:
  /// **'Write a cron expression'**
  String get hostCronOwnExpr;

  /// 星期几的选项
  ///
  /// In en, this message translates to:
  /// **'Sunday'**
  String get hostCronSun;

  /// No description provided for @hostCronMon.
  ///
  /// In en, this message translates to:
  /// **'Monday'**
  String get hostCronMon;

  /// No description provided for @hostCronTue.
  ///
  /// In en, this message translates to:
  /// **'Tuesday'**
  String get hostCronTue;

  /// No description provided for @hostCronWed.
  ///
  /// In en, this message translates to:
  /// **'Wednesday'**
  String get hostCronWed;

  /// No description provided for @hostCronThu.
  ///
  /// In en, this message translates to:
  /// **'Thursday'**
  String get hostCronThu;

  /// No description provided for @hostCronFri.
  ///
  /// In en, this message translates to:
  /// **'Friday'**
  String get hostCronFri;

  /// No description provided for @hostCronSat.
  ///
  /// In en, this message translates to:
  /// **'Saturday'**
  String get hostCronSat;

  /// 「每隔」的单位
  ///
  /// In en, this message translates to:
  /// **'minutes'**
  String get hostCronMinutes;

  /// No description provided for @hostCronHours.
  ///
  /// In en, this message translates to:
  /// **'hours'**
  String get hostCronHours;

  /// No description provided for @hostCronDays.
  ///
  /// In en, this message translates to:
  /// **'days'**
  String get hostCronDays;

  /// No description provided for @hostCronBadTime.
  ///
  /// In en, this message translates to:
  /// **'Write the time like 09:00'**
  String get hostCronBadTime;

  /// No description provided for @hostCronBadEvery.
  ///
  /// In en, this message translates to:
  /// **'The interval must be a number above 0'**
  String get hostCronBadEvery;

  /// No description provided for @hostCronBadAt.
  ///
  /// In en, this message translates to:
  /// **'Write the date and time like 2026-12-12 15:00'**
  String get hostCronBadAt;

  /// No description provided for @hostCronNoSuchTime.
  ///
  /// In en, this message translates to:
  /// **'That date and time doesn’t exist'**
  String get hostCronNoSuchTime;

  /// No description provided for @hostCronBadExpr.
  ///
  /// In en, this message translates to:
  /// **'A cron expression has 5 parts: minute hour day month weekday'**
  String get hostCronBadExpr;

  /// No description provided for @hostCronNeedCommand.
  ///
  /// In en, this message translates to:
  /// **'Write the command'**
  String get hostCronNeedCommand;

  /// No description provided for @hostCronNeedMessage.
  ///
  /// In en, this message translates to:
  /// **'Write what to send'**
  String get hostCronNeedMessage;

  /// No description provided for @hostCronOneLine.
  ///
  /// In en, this message translates to:
  /// **'One line only'**
  String get hostCronOneLine;

  /// No description provided for @hostCronNameTooLong.
  ///
  /// In en, this message translates to:
  /// **'A name can have at most 40 characters'**
  String get hostCronNameTooLong;

  /// No description provided for @hostCronTime.
  ///
  /// In en, this message translates to:
  /// **'Time'**
  String get hostCronTime;

  /// No description provided for @hostCronAddTitle.
  ///
  /// In en, this message translates to:
  /// **'Add a scheduled task'**
  String get hostCronAddTitle;

  /// No description provided for @hostCronEditTitle.
  ///
  /// In en, this message translates to:
  /// **'Edit scheduled task'**
  String get hostCronEditTitle;

  /// No description provided for @hostCronName.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get hostCronName;

  /// No description provided for @hostCronNameHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Check the logs'**
  String get hostCronNameHint;

  /// No description provided for @hostCronWhen.
  ///
  /// In en, this message translates to:
  /// **'When'**
  String get hostCronWhen;

  /// No description provided for @hostCronDay.
  ///
  /// In en, this message translates to:
  /// **'Day'**
  String get hostCronDay;

  /// 「每隔 [30] [分钟]」前面那一格的标题
  ///
  /// In en, this message translates to:
  /// **'Every'**
  String get hostCronEveryLabel;

  /// No description provided for @hostCronUnit.
  ///
  /// In en, this message translates to:
  /// **'Unit'**
  String get hostCronUnit;

  /// No description provided for @hostCronAt.
  ///
  /// In en, this message translates to:
  /// **'Date and time'**
  String get hostCronAt;

  /// No description provided for @hostCronExpr.
  ///
  /// In en, this message translates to:
  /// **'cron expression'**
  String get hostCronExpr;

  /// No description provided for @hostCronWhat.
  ///
  /// In en, this message translates to:
  /// **'What to do'**
  String get hostCronWhat;

  /// No description provided for @hostCronSendLine.
  ///
  /// In en, this message translates to:
  /// **'Send the Host a message'**
  String get hostCronSendLine;

  /// No description provided for @hostCronRunCommand.
  ///
  /// In en, this message translates to:
  /// **'Run a command'**
  String get hostCronRunCommand;

  /// No description provided for @hostCronCommand.
  ///
  /// In en, this message translates to:
  /// **'Command'**
  String get hostCronCommand;

  /// No description provided for @hostCronMessage.
  ///
  /// In en, this message translates to:
  /// **'Message'**
  String get hostCronMessage;

  /// No description provided for @hostCronCommandHint.
  ///
  /// In en, this message translates to:
  /// **'Runs in the Host folder, e.g. ./backup.sh'**
  String get hostCronCommandHint;

  /// No description provided for @hostCronMessageHint.
  ///
  /// In en, this message translates to:
  /// **'e.g. Look at yesterday’s logs'**
  String get hostCronMessageHint;

  /// No description provided for @hostCronCommandNote.
  ///
  /// In en, this message translates to:
  /// **'Wakes the Host only when it fails, so it doesn’t use the Host’s quota'**
  String get hostCronCommandNote;

  /// No description provided for @hostCronDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get hostCronDelete;

  /// No description provided for @hostCronOk.
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get hostCronOk;

  /// 上岗最后一步里说 rApp 会做什么
  ///
  /// In en, this message translates to:
  /// **'rApp will make the folder and 8 instruction files, install the Host’s skills, turn on the Host component and open its terminal'**
  String get hostOnboardDoes;

  /// 上岗后设置页打开时的提示
  ///
  /// In en, this message translates to:
  /// **'The Host is at work and starting up'**
  String get hostOnboardDone;

  /// 上岗三步的标题
  ///
  /// In en, this message translates to:
  /// **'What’s it called'**
  String get hostOnboardTitleWho;

  /// No description provided for @hostOnboardTitleWhere.
  ///
  /// In en, this message translates to:
  /// **'Where it works'**
  String get hostOnboardTitleWhere;

  /// No description provided for @hostOnboardTitleStart.
  ///
  /// In en, this message translates to:
  /// **'Start work'**
  String get hostOnboardTitleStart;

  /// 上岗的各步
  ///
  /// In en, this message translates to:
  /// **'Make the folder'**
  String get hostOnboardStepDir;

  /// No description provided for @hostOnboardStepConfig.
  ///
  /// In en, this message translates to:
  /// **'Write rapp-host.json and the profile'**
  String get hostOnboardStepConfig;

  /// No description provided for @hostOnboardStepDocs.
  ///
  /// In en, this message translates to:
  /// **'Write the 8 instruction files'**
  String get hostOnboardStepDocs;

  /// No description provided for @hostOnboardStepSkills.
  ///
  /// In en, this message translates to:
  /// **'Install the Host’s skills'**
  String get hostOnboardStepSkills;

  /// No description provided for @hostOnboardStepComponent.
  ///
  /// In en, this message translates to:
  /// **'Turn on the Host component and open its terminal'**
  String get hostOnboardStepComponent;

  /// 一步的名字和设备给的说明
  ///
  /// In en, this message translates to:
  /// **'{step}: {more}'**
  String hostOnboardStepMore(String step, String more);

  /// No description provided for @hostOnboardCantRead.
  ///
  /// In en, this message translates to:
  /// **'Can’t read this device: {error}'**
  String hostOnboardCantRead(String error);

  /// No description provided for @hostOnboardFailed.
  ///
  /// In en, this message translates to:
  /// **'Didn’t start work: {why}'**
  String hostOnboardFailed(String why);

  /// 没上成时设备没给原因
  ///
  /// In en, this message translates to:
  /// **'the device didn’t say why'**
  String get hostOnboardNoReason;

  /// No description provided for @hostOnboardFrequencyStale.
  ///
  /// In en, this message translates to:
  /// **'Patrol frequency wasn’t saved: rapp-host.json was just changed. Set it on the settings page.'**
  String get hostOnboardFrequencyStale;

  /// No description provided for @hostOnboardFrequencyFailed.
  ///
  /// In en, this message translates to:
  /// **'Patrol frequency wasn’t saved: {error}. Set it on the settings page.'**
  String hostOnboardFrequencyFailed(String error);

  /// No description provided for @hostOnboardHead.
  ///
  /// In en, this message translates to:
  /// **'Put a Host to work'**
  String get hostOnboardHead;

  /// No description provided for @hostOnboardClose.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get hostOnboardClose;

  /// No description provided for @hostOnboardNext.
  ///
  /// In en, this message translates to:
  /// **'Next'**
  String get hostOnboardNext;

  /// No description provided for @hostOnboardToSettings.
  ///
  /// In en, this message translates to:
  /// **'Go to settings ›'**
  String get hostOnboardToSettings;

  /// No description provided for @hostOnboardRetry.
  ///
  /// In en, this message translates to:
  /// **'Try again'**
  String get hostOnboardRetry;

  /// No description provided for @hostOnboardStarting.
  ///
  /// In en, this message translates to:
  /// **'Starting work'**
  String get hostOnboardStarting;

  /// No description provided for @hostOnboardGo.
  ///
  /// In en, this message translates to:
  /// **'Start work ›'**
  String get hostOnboardGo;

  /// No description provided for @hostOnboardBack.
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get hostOnboardBack;

  /// No description provided for @hostOnboardAvatarPick.
  ///
  /// In en, this message translates to:
  /// **'Tap the avatar to pick a picture, or keep this one'**
  String get hostOnboardAvatarPick;

  /// No description provided for @hostOnboardAvatarLater.
  ///
  /// In en, this message translates to:
  /// **'You can change the avatar on the settings page once it’s at work'**
  String get hostOnboardAvatarLater;

  /// No description provided for @hostOnboardName.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get hostOnboardName;

  /// Host 怎么称呼东家（Host 词表：call 称呼）
  ///
  /// In en, this message translates to:
  /// **'Calls you'**
  String get hostOnboardCall;

  /// No description provided for @hostOnboardCallHint.
  ///
  /// In en, this message translates to:
  /// **'Leave blank and it calls you “owner”'**
  String get hostOnboardCallHint;

  /// No description provided for @hostOnboardDir.
  ///
  /// In en, this message translates to:
  /// **'Host folder'**
  String get hostOnboardDir;

  /// No description provided for @hostOnboardTool.
  ///
  /// In en, this message translates to:
  /// **'AI tool'**
  String get hostOnboardTool;

  /// No description provided for @hostOnboardReading.
  ///
  /// In en, this message translates to:
  /// **'Reading this device…'**
  String get hostOnboardReading;

  /// No description provided for @hostOnboardFrequency.
  ///
  /// In en, this message translates to:
  /// **'Patrol frequency'**
  String get hostOnboardFrequency;

  /// No description provided for @hostOnboardRestDefault.
  ///
  /// In en, this message translates to:
  /// **'Everything else uses the defaults. Change them on the settings page once it’s at work.'**
  String get hostOnboardRestDefault;

  /// 档案里的入职日
  ///
  /// In en, this message translates to:
  /// **'Start date'**
  String get hostOnboardSince;

  /// No description provided for @hostOnboardSinceHint.
  ///
  /// In en, this message translates to:
  /// **'YYYY-MM-DD'**
  String get hostOnboardSinceHint;

  /// 档案里的版本
  ///
  /// In en, this message translates to:
  /// **'Version'**
  String get hostOnboardVersion;

  /// No description provided for @hostOnboardVersionOne.
  ///
  /// In en, this message translates to:
  /// **'Version 1'**
  String get hostOnboardVersionOne;

  /// No description provided for @hostOnboardNote.
  ///
  /// In en, this message translates to:
  /// **'Note'**
  String get hostOnboardNote;

  /// No description provided for @hostOnboardNoteHint.
  ///
  /// In en, this message translates to:
  /// **'Optional'**
  String get hostOnboardNoteHint;

  /// Host 卡片菜单
  ///
  /// In en, this message translates to:
  /// **'Settings…'**
  String get hostCardMenuSettings;

  /// No description provided for @hostCardMenuOnboard.
  ///
  /// In en, this message translates to:
  /// **'Start work now'**
  String get hostCardMenuOnboard;

  /// No description provided for @hostCardMenuRestart.
  ///
  /// In en, this message translates to:
  /// **'Restart…'**
  String get hostCardMenuRestart;

  /// 术语：能力目录（Host 词表 directory）
  ///
  /// In en, this message translates to:
  /// **'Directory'**
  String get hostCardMenuWho;

  /// No description provided for @hostCardMenuRetire.
  ///
  /// In en, this message translates to:
  /// **'Stand down…'**
  String get hostCardMenuRetire;

  /// 每张卡片都有的「退出」
  ///
  /// In en, this message translates to:
  /// **'Quit'**
  String get hostCardMenuQuit;

  /// 「恢复终端」是界面上的名字，翻译要和那一处一致
  ///
  /// In en, this message translates to:
  /// **'Once Host “{name}” quits, it stops patrolling and doesn’t come back until you restart it. Its terminal closes, what it’s doing stops, and it’s no longer in “Restore terminals”. Its folder and profile stay.'**
  String hostCardMenuQuitQuestion(String name);

  /// 「唤醒」是设备菜单里的名字，翻译要和那一处一致
  ///
  /// In en, this message translates to:
  /// **'Have {name} stand down? Its terminal closes and what it’s doing stops. Its folder, profile and the terminals it opened all stay. To bring it back, tap “Wake” in the device menu.'**
  String hostCardMenuRetireQuestion(String name);

  /// No description provided for @hostCardMenuRetireUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t stand down: can’t reach this device'**
  String get hostCardMenuRetireUnreachable;

  /// No description provided for @hostCardMenuRetireStale.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t stand down: the components were just changed. Try again.'**
  String get hostCardMenuRetireStale;

  /// No description provided for @hostCardMenuRetireFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t stand down: {why}'**
  String hostCardMenuRetireFailed(String why);

  /// No description provided for @hostCardMenuNoHub.
  ///
  /// In en, this message translates to:
  /// **'Not connected to the device'**
  String get hostCardMenuNoHub;

  /// No description provided for @hostCardMenuTermStayed.
  ///
  /// In en, this message translates to:
  /// **'The Host stood down, but its terminal didn’t close: {why}'**
  String hostCardMenuTermStayed(String why);

  /// 退出确认框的按钮
  ///
  /// In en, this message translates to:
  /// **'Quit'**
  String get hostCardMenuQuitOk;

  /// 下岗确认框的按钮
  ///
  /// In en, this message translates to:
  /// **'Stand down'**
  String get hostCardMenuRetireOk;

  /// 没生效的提示框里关掉的按钮
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get hostActOk;

  /// No description provided for @hostActRetry.
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get hostActRetry;

  /// 设备没给原因时，「没生效：…」后面的原因
  ///
  /// In en, this message translates to:
  /// **'It didn’t take effect'**
  String get hostActNoEffect;

  /// 重新上岗确认框的按钮
  ///
  /// In en, this message translates to:
  /// **'Restart'**
  String get hostActRestartOk;

  /// 读屏用：Host 标记的说明
  ///
  /// In en, this message translates to:
  /// **'Host settings'**
  String get hostBadgeSettings;

  /// No description provided for @hostBadgeSettingsOf.
  ///
  /// In en, this message translates to:
  /// **'{name}’s settings'**
  String hostBadgeSettingsOf(String name);

  /// 全局设置里的一项
  ///
  /// In en, this message translates to:
  /// **'LLM endpoint'**
  String get llmSettingsTitle;

  /// No description provided for @llmSettingsTest.
  ///
  /// In en, this message translates to:
  /// **'Test'**
  String get llmSettingsTest;

  /// No description provided for @llmSettingsTesting.
  ///
  /// In en, this message translates to:
  /// **'Testing…'**
  String get llmSettingsTesting;

  /// 本机服务还没报名字时的设备名
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get componentsSourceUnnamedHere;

  /// 组件页：设备的 rApp 早于组件
  ///
  /// In en, this message translates to:
  /// **'The rApp on this device is too old. Only System resources is available.'**
  String get componentsTooOld;

  /// No description provided for @componentsOffline.
  ///
  /// In en, this message translates to:
  /// **'Device offline. The switches don\'t work for now.'**
  String get componentsOffline;

  /// 一台设备的组件页标题
  ///
  /// In en, this message translates to:
  /// **'Components on {name}'**
  String componentsTitle(String name);

  /// 本机服务没报名字时的组件页标题（中文「本机」后不空格）
  ///
  /// In en, this message translates to:
  /// **'Components on this device'**
  String get componentsTitleHere;

  /// No description provided for @componentsRefusalNotSupported.
  ///
  /// In en, this message translates to:
  /// **'This device doesn\'t let you change components from here'**
  String get componentsRefusalNotSupported;

  /// No description provided for @componentsRefusalNoService.
  ///
  /// In en, this message translates to:
  /// **'The local service isn\'t running'**
  String get componentsRefusalNoService;

  /// No description provided for @componentsRefusalOther.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t change it: {error}'**
  String componentsRefusalOther(String error);

  /// No description provided for @componentsLoadingOffline.
  ///
  /// In en, this message translates to:
  /// **'Device offline. Can\'t read its components.'**
  String get componentsLoadingOffline;

  /// No description provided for @componentsLoading.
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get componentsLoading;

  /// No description provided for @componentsStale.
  ///
  /// In en, this message translates to:
  /// **'Another device just changed this. Now showing the latest.'**
  String get componentsStale;

  /// No description provided for @componentsTurningOn.
  ///
  /// In en, this message translates to:
  /// **'Turning on…'**
  String get componentsTurningOn;

  /// No description provided for @componentsTurningOff.
  ///
  /// In en, this message translates to:
  /// **'Turning off…'**
  String get componentsTurningOff;

  /// 展开修复命令的按钮
  ///
  /// In en, this message translates to:
  /// **'How to fix'**
  String get componentsHowToFix;

  /// No description provided for @componentsRetry.
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get componentsRetry;

  /// 组件那一行打开它自己设置页的按钮
  ///
  /// In en, this message translates to:
  /// **'Settings ›'**
  String get componentsSettings;

  /// 全局设置 › 组件：设备名旁边
  ///
  /// In en, this message translates to:
  /// **'Too old'**
  String get componentsSummaryOld;

  /// 全局设置 › 组件：设备名旁边
  ///
  /// In en, this message translates to:
  /// **'Offline'**
  String get componentsSummaryOffline;

  /// 全局设置 › 组件：设备名旁边
  ///
  /// In en, this message translates to:
  /// **'All off'**
  String get componentsSummaryAllOff;

  /// 全局设置 › 组件：开着几个
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 on} other{{n} on}}'**
  String componentsSummaryOn(int n);

  /// 全局设置 › 组件：本机那一行
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get componentsDevicesHere;

  /// 全局设置 › 组件 页标题
  ///
  /// In en, this message translates to:
  /// **'Components'**
  String get componentsDevicesTitle;

  /// No description provided for @componentsNoDevices.
  ///
  /// In en, this message translates to:
  /// **'No devices yet'**
  String get componentsNoDevices;

  /// No description provided for @componentsDevicesFooter.
  ///
  /// In en, this message translates to:
  /// **'Components run on each device. Turn them on or off per device.'**
  String get componentsDevicesFooter;

  /// 设备选择器：设备名加连接状态
  ///
  /// In en, this message translates to:
  /// **'{name}, {state}'**
  String devicesTabNameState(String name, String state);

  /// No description provided for @devicesTabNoOthers.
  ///
  /// In en, this message translates to:
  /// **'No other devices yet'**
  String get devicesTabNoOthers;

  /// No description provided for @devicesTabOthers.
  ///
  /// In en, this message translates to:
  /// **'Other devices'**
  String get devicesTabOthers;

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'Other devices: {label}'**
  String devicesTabOthersSemantics(String label);

  /// 其他设备有几台
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 device} other{{n} devices}}'**
  String devicesTabCount(int n);

  /// 读屏：本机有更新
  ///
  /// In en, this message translates to:
  /// **'This device, update available'**
  String get devicesTabHereUpdate;

  /// No description provided for @devicesTabHere.
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get devicesTabHere;

  /// No description provided for @devicesTabHideAdd.
  ///
  /// In en, this message translates to:
  /// **'Hide Add device'**
  String get devicesTabHideAdd;

  /// No description provided for @devicesTabAdd.
  ///
  /// In en, this message translates to:
  /// **'Add device'**
  String get devicesTabAdd;

  /// No description provided for @devicesTabReconnect.
  ///
  /// In en, this message translates to:
  /// **'Reconnect'**
  String get devicesTabReconnect;

  /// 连接路径后面加「网络弱」
  ///
  /// In en, this message translates to:
  /// **'{path} · weak network'**
  String devicesTabPathWeak(String path);

  /// No description provided for @devicesTabRouteAuto.
  ///
  /// In en, this message translates to:
  /// **'Back to automatic'**
  String get devicesTabRouteAuto;

  /// No description provided for @devicesTabForceRelay.
  ///
  /// In en, this message translates to:
  /// **'Always use the relay'**
  String get devicesTabForceRelay;

  /// No description provided for @devicesTabRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove device'**
  String get devicesTabRemove;

  /// No description provided for @devicesTabEnterPassword.
  ///
  /// In en, this message translates to:
  /// **'Enter password'**
  String get devicesTabEnterPassword;

  /// No description provided for @devicesTabNoAppScreens.
  ///
  /// In en, this message translates to:
  /// **'This device offers text terminals and port sharing. App screens are not available yet.'**
  String get devicesTabNoAppScreens;

  /// No description provided for @devicesTabNoWindows.
  ///
  /// In en, this message translates to:
  /// **'That device has no windows to share'**
  String get devicesTabNoWindows;

  /// No description provided for @devicesTabTermsError.
  ///
  /// In en, this message translates to:
  /// **'Terminals: {error}'**
  String devicesTabTermsError(String error);

  /// 旧设备只给一个按钮，开默认 shell
  ///
  /// In en, this message translates to:
  /// **'Default shell'**
  String get devicesTabDefaultShell;

  /// No description provided for @devicesTabNoTerms.
  ///
  /// In en, this message translates to:
  /// **'No terminal sessions on this device right now.'**
  String get devicesTabNoTerms;

  /// No description provided for @devicesTabSavedTerms.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 terminal left open last time} other{{n} terminals left open last time}}'**
  String devicesTabSavedTerms(int n);

  /// No description provided for @devicesTabRestore.
  ///
  /// In en, this message translates to:
  /// **'Restore…'**
  String get devicesTabRestore;

  /// 后面跟各个 shell 的按钮
  ///
  /// In en, this message translates to:
  /// **'Open new'**
  String get devicesTabOpenNew;

  /// 后面是「文本」「画面」两个选项
  ///
  /// In en, this message translates to:
  /// **'Open as'**
  String get devicesTabOpenAs;

  /// 打开方式：文字终端
  ///
  /// In en, this message translates to:
  /// **'Text'**
  String get devicesTabText;

  /// 打开方式：看画面（像素终端）
  ///
  /// In en, this message translates to:
  /// **'Screen'**
  String get devicesTabPixels;

  /// No description provided for @devicesTabOpening.
  ///
  /// In en, this message translates to:
  /// **'Opening terminal…'**
  String get devicesTabOpening;

  /// No description provided for @devicesTabUnfavorite.
  ///
  /// In en, this message translates to:
  /// **'Remove from favorites'**
  String get devicesTabUnfavorite;

  /// No description provided for @devicesTabFavorite.
  ///
  /// In en, this message translates to:
  /// **'Add to favorites'**
  String get devicesTabFavorite;

  /// 打开 app 配置的按钮提示
  ///
  /// In en, this message translates to:
  /// **'App profile'**
  String get devicesTabAppProfile;

  /// 读屏：打开按钮，动词、名字、状态
  ///
  /// In en, this message translates to:
  /// **'{verb} {name}, {state}'**
  String devicesTabOpenSemantics(String verb, String name, String state);

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'Rename {name}'**
  String devicesTabRenameSemantics(String name);

  /// 终端 app：只能看画面
  ///
  /// In en, this message translates to:
  /// **'Screen view only'**
  String get devicesTabPixelsOnly;

  /// 读屏：「画面」按钮
  ///
  /// In en, this message translates to:
  /// **'Screen {name}, {state}'**
  String devicesTabPixelsSemantics(String name, String state);

  /// 读屏：卡片的 CLI 图标
  ///
  /// In en, this message translates to:
  /// **'Command line'**
  String get cardLinesKindCli;

  /// 读屏：卡片的 GUI 图标
  ///
  /// In en, this message translates to:
  /// **'Graphical interface'**
  String get cardLinesKindGui;

  /// 读屏时卡片各部分之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get cardLinesSpokenJoin;

  /// 卡片详情的一行
  ///
  /// In en, this message translates to:
  /// **'Program'**
  String get cardLinesFactProgram;

  /// 卡片详情的一行
  ///
  /// In en, this message translates to:
  /// **'Status'**
  String get cardLinesFactStatus;

  /// 卡片详情的一行
  ///
  /// In en, this message translates to:
  /// **'Terminal'**
  String get cardLinesFactTerminal;

  /// 程序状态：确认框等你
  ///
  /// In en, this message translates to:
  /// **'Waiting for approval'**
  String get cardLinesPermission;

  /// 程序状态：在问你问题
  ///
  /// In en, this message translates to:
  /// **'Asking you'**
  String get cardLinesQuestion;

  /// 程序状态：要登录
  ///
  /// In en, this message translates to:
  /// **'Needs sign-in'**
  String get cardLinesAuth;

  /// 程序状态：别的在等你
  ///
  /// In en, this message translates to:
  /// **'Waiting for you'**
  String get cardLinesWaiting;

  /// 程序状态
  ///
  /// In en, this message translates to:
  /// **'Working'**
  String get cardLinesWorking;

  /// 程序状态带进度
  ///
  /// In en, this message translates to:
  /// **'Working {progress}%'**
  String cardLinesWorkingProgress(int progress);

  /// 程序状态
  ///
  /// In en, this message translates to:
  /// **'Error'**
  String get cardLinesError;

  /// 程序状态
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get cardLinesDone;

  /// 程序状态
  ///
  /// In en, this message translates to:
  /// **'Idle'**
  String get cardLinesIdle;

  /// 卡片详情的一行：用户写的备注
  ///
  /// In en, this message translates to:
  /// **'Note'**
  String get cardDetailNote;

  /// 读屏时详情各行之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get cardDetailSpokenJoin;

  /// No description provided for @cardMenuEditLabel.
  ///
  /// In en, this message translates to:
  /// **'Edit title and note…'**
  String get cardMenuEditLabel;

  /// 把标题和备注去掉
  ///
  /// In en, this message translates to:
  /// **'Reset'**
  String get cardMenuReset;

  /// No description provided for @cardMenuResetDone.
  ///
  /// In en, this message translates to:
  /// **'Reset. The title is back to {title}'**
  String cardMenuResetDone(String title);

  /// No description provided for @cardMenuResetFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t reset: {error}'**
  String cardMenuResetFailed(String error);

  /// No description provided for @cardMenuDetail.
  ///
  /// In en, this message translates to:
  /// **'Details…'**
  String get cardMenuDetail;

  /// 终端窗口挪回左上角、标准大小
  ///
  /// In en, this message translates to:
  /// **'Reset window'**
  String get cardMenuResetWindow;

  /// No description provided for @cardMenuOfflineNote.
  ///
  /// In en, this message translates to:
  /// **'Device offline. Change it once it\'s connected.'**
  String get cardMenuOfflineNote;

  /// 读屏的自定义动作
  ///
  /// In en, this message translates to:
  /// **'Menu'**
  String get cardMenuMenu;

  /// 卡片菜单和确认框的「退出」
  ///
  /// In en, this message translates to:
  /// **'Quit'**
  String get cardQuitQuit;

  /// No description provided for @adoptMenuOld.
  ///
  /// In en, this message translates to:
  /// **'This device needs an update first'**
  String get adoptMenuOld;

  /// No description provided for @adoptMenuNoHost.
  ///
  /// In en, this message translates to:
  /// **'The Host on this device isn\'t at work'**
  String get adoptMenuNoHost;

  /// No description provided for @adoptMenuCrew.
  ///
  /// In en, this message translates to:
  /// **'Already under the Host'**
  String get adoptMenuCrew;

  /// No description provided for @adoptMenuRisk.
  ///
  /// In en, this message translates to:
  /// **'Cards marked external risk can\'t go to the Host'**
  String get adoptMenuRisk;

  /// No description provided for @adoptMenuFar.
  ///
  /// In en, this message translates to:
  /// **'Opened from another computer'**
  String get adoptMenuFar;

  /// No description provided for @adoptMenuTakeBack.
  ///
  /// In en, this message translates to:
  /// **'Take back from Host'**
  String get adoptMenuTakeBack;

  /// No description provided for @adoptMenuHandOver.
  ///
  /// In en, this message translates to:
  /// **'Hand to Host'**
  String get adoptMenuHandOver;

  /// Host 卡片菜单：勾选要交给它的终端
  ///
  /// In en, this message translates to:
  /// **'Take over terminals…'**
  String get adoptMenuTakeOver;

  /// name 是 Host 的名字
  ///
  /// In en, this message translates to:
  /// **'Terminals for {name}'**
  String adoptMenuPickerTitle(String name);

  /// No description provided for @adoptMenuNoTerms.
  ///
  /// In en, this message translates to:
  /// **'No terminals open on this device'**
  String get adoptMenuNoTerms;

  /// 勾选终端的对话框按钮
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get adoptMenuDone;

  /// No description provided for @adoptDragToHost.
  ///
  /// In en, this message translates to:
  /// **'Drop here to hand to Host'**
  String get adoptDragToHost;

  /// No description provided for @adoptDragBack.
  ///
  /// In en, this message translates to:
  /// **'Drop here to take back'**
  String get adoptDragBack;

  /// 被接入的是桌面时卡片的标题
  ///
  /// In en, this message translates to:
  /// **'Desktop'**
  String get inboundDesktop;

  /// 墨水屏上被接入了多久
  ///
  /// In en, this message translates to:
  /// **'Under a minute'**
  String get inboundUnderMinute;

  /// 被接入了多久
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 second} other{{n} seconds}}'**
  String inboundSeconds(int n);

  /// No description provided for @inboundMinutes.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 minute} other{{n} minutes}}'**
  String inboundMinutes(int n);

  /// No description provided for @inboundHours.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 hour} other{{n} hours}}'**
  String inboundHours(int n);

  /// 被接入的会话带着传文件
  ///
  /// In en, this message translates to:
  /// **'Sending files'**
  String get inboundFiles;

  /// No description provided for @inboundKickFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t disconnect: {error}'**
  String inboundKickFailed(String error);

  /// 本机列：别的设备正在用这台的会话
  ///
  /// In en, this message translates to:
  /// **'Connected from other devices · {count}'**
  String inboundHeading(int count);

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'{who}, sending files'**
  String inboundSpokenWithFiles(String who);

  /// No description provided for @inboundLabeledHeading.
  ///
  /// In en, this message translates to:
  /// **'Labeled sessions · {count}'**
  String inboundLabeledHeading(int count);

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'Labeled, {spoken}'**
  String inboundSpokenLabeled(String spoken);

  /// 读屏：被接入的卡片
  ///
  /// In en, this message translates to:
  /// **'Connected from another device, {name}, {kind}, {rest}'**
  String inboundSpokenCard(String name, String kind, String rest);

  /// 按钮：断开别的设备的会话
  ///
  /// In en, this message translates to:
  /// **'Disconnect'**
  String get inboundKick;

  /// 本机列终端那一组的标题
  ///
  /// In en, this message translates to:
  /// **'Terminals'**
  String get localTermsTitle;

  /// 新建终端的按钮
  ///
  /// In en, this message translates to:
  /// **'New'**
  String get localTermsNew;

  /// rapp 是命令名，不译
  ///
  /// In en, this message translates to:
  /// **'Terminals opened with rapp can be opened from your other devices too'**
  String get localTermsEmpty;

  /// No description provided for @localTermsMore.
  ///
  /// In en, this message translates to:
  /// **'{count} more'**
  String localTermsMore(int count);

  /// 范围外的终端
  ///
  /// In en, this message translates to:
  /// **'Others {count}'**
  String localTermsOthers(int count);

  /// 终端卡片状态
  ///
  /// In en, this message translates to:
  /// **'Exited'**
  String get localTermsExited;

  /// 有几处在看这个终端
  ///
  /// In en, this message translates to:
  /// **'{count} watching'**
  String localTermsWatching(int count);

  /// 卡片详情里的一项
  ///
  /// In en, this message translates to:
  /// **'Model'**
  String get localTermsModel;

  /// No description provided for @localServicesConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting…'**
  String get localServicesConnecting;

  /// No description provided for @localServicesNotFound.
  ///
  /// In en, this message translates to:
  /// **'Not found'**
  String get localServicesNotFound;

  /// No description provided for @localServicesOff.
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get localServicesOff;

  /// No description provided for @localServicesUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach'**
  String get localServicesUnreachable;

  /// 中心服务在本机
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get localServicesHere;

  /// No description provided for @localServicesNotSet.
  ///
  /// In en, this message translates to:
  /// **'Not set up'**
  String get localServicesNotSet;

  /// 本机列一组的标题
  ///
  /// In en, this message translates to:
  /// **'Connected services'**
  String get localServicesTitle;

  /// No description provided for @localServicesCenter.
  ///
  /// In en, this message translates to:
  /// **'Center service'**
  String get localServicesCenter;

  /// No description provided for @localServicesDirectory.
  ///
  /// In en, this message translates to:
  /// **'Directory ›'**
  String get localServicesDirectory;

  /// No description provided for @localServicesLlm.
  ///
  /// In en, this message translates to:
  /// **'LLM gateway'**
  String get localServicesLlm;

  /// No description provided for @lanStartNoConnectString.
  ///
  /// In en, this message translates to:
  /// **'There\'s no connect string on the clipboard'**
  String get lanStartNoConnectString;

  /// No description provided for @lanStartAdded.
  ///
  /// In en, this message translates to:
  /// **'Added {name}'**
  String lanStartAdded(String name);

  /// No description provided for @lanStartNoDevices.
  ///
  /// In en, this message translates to:
  /// **'No devices yet'**
  String get lanStartNoDevices;

  /// No description provided for @lanStartScan.
  ///
  /// In en, this message translates to:
  /// **'Scan to add'**
  String get lanStartScan;

  /// No description provided for @lanStartPaste.
  ///
  /// In en, this message translates to:
  /// **'Paste connect string'**
  String get lanStartPaste;

  /// No description provided for @lanStartConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting to {name}…'**
  String lanStartConnecting(String name);

  /// No description provided for @lanStartManual.
  ///
  /// In en, this message translates to:
  /// **'Enter ID and password'**
  String get lanStartManual;

  /// No description provided for @lanStartDemo.
  ///
  /// In en, this message translates to:
  /// **'See a demo'**
  String get lanStartDemo;

  /// No description provided for @lanStartQrNote.
  ///
  /// In en, this message translates to:
  /// **'The QR code is in rApp on your computer'**
  String get lanStartQrNote;

  /// No description provided for @lanStartAway.
  ///
  /// In en, this message translates to:
  /// **'Want to connect away from Wi-Fi?'**
  String get lanStartAway;

  /// 打开手机系统设置
  ///
  /// In en, this message translates to:
  /// **'Open Settings'**
  String get lanStartSettings;

  /// No description provided for @deviceNameRule.
  ///
  /// In en, this message translates to:
  /// **'The name can\'t be empty or have control characters, and can be up to 64 characters'**
  String get deviceNameRule;

  /// No description provided for @deviceNameOldService.
  ///
  /// In en, this message translates to:
  /// **'The background service is too old. Update it, then rename'**
  String get deviceNameOldService;

  /// No description provided for @deviceNameFailed.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t rename: {error}'**
  String deviceNameFailed(String error);

  /// No description provided for @deviceNameTitle.
  ///
  /// In en, this message translates to:
  /// **'Rename this device'**
  String get deviceNameTitle;

  /// No description provided for @deviceNameField.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get deviceNameField;

  /// No description provided for @deviceNameNote.
  ///
  /// In en, this message translates to:
  /// **'Other devices see this name.'**
  String get deviceNameNote;

  /// No description provided for @deviceNameSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get deviceNameSave;

  /// 打开应用菜单里的一组
  ///
  /// In en, this message translates to:
  /// **'Terminals'**
  String get deviceAppsTerminals;

  /// No description provided for @deviceAppsDesktop.
  ///
  /// In en, this message translates to:
  /// **'Desktop'**
  String get deviceAppsDesktop;

  /// ★ 的那些应用
  ///
  /// In en, this message translates to:
  /// **'Favorites'**
  String get deviceAppsFavorites;

  /// No description provided for @deviceAppsFrequent.
  ///
  /// In en, this message translates to:
  /// **'Opened often'**
  String get deviceAppsFrequent;

  /// No description provided for @deviceAppsRunning.
  ///
  /// In en, this message translates to:
  /// **'Running'**
  String get deviceAppsRunning;

  /// No description provided for @deviceAppsRecent.
  ///
  /// In en, this message translates to:
  /// **'Opened recently'**
  String get deviceAppsRecent;

  /// No description provided for @deviceAppsOthers.
  ///
  /// In en, this message translates to:
  /// **'Other apps'**
  String get deviceAppsOthers;

  /// No description provided for @deviceAppsNotRunning.
  ///
  /// In en, this message translates to:
  /// **'Not running'**
  String get deviceAppsNotRunning;

  /// No description provided for @addDeviceNoConnectString.
  ///
  /// In en, this message translates to:
  /// **'There\'s no connect string on the clipboard'**
  String get addDeviceNoConnectString;

  /// No description provided for @addDeviceAdded.
  ///
  /// In en, this message translates to:
  /// **'Added {name}'**
  String addDeviceAdded(String name);

  /// No description provided for @addDevicePaste.
  ///
  /// In en, this message translates to:
  /// **'Paste connect string'**
  String get addDevicePaste;

  /// No description provided for @addDeviceScan.
  ///
  /// In en, this message translates to:
  /// **'Scan'**
  String get addDeviceScan;

  /// No description provided for @addDeviceConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting to {name}…'**
  String addDeviceConnecting(String name);

  /// No description provided for @addDeviceTheirId.
  ///
  /// In en, this message translates to:
  /// **'Their ID'**
  String get addDeviceTheirId;

  /// No description provided for @addDeviceTheirIdIp.
  ///
  /// In en, this message translates to:
  /// **'Their ID@IP'**
  String get addDeviceTheirIdIp;

  /// 对方设备的密码
  ///
  /// In en, this message translates to:
  /// **'Password'**
  String get addDevicePassword;

  /// No description provided for @addDeviceButton.
  ///
  /// In en, this message translates to:
  /// **'Add device'**
  String get addDeviceButton;

  /// 打开手机系统设置（相机权限）
  ///
  /// In en, this message translates to:
  /// **'Open Settings'**
  String get addDeviceSettings;

  /// No description provided for @disconnectedReconnect.
  ///
  /// In en, this message translates to:
  /// **'Reconnect'**
  String get disconnectedReconnect;

  /// No description provided for @disconnectedRetrying.
  ///
  /// In en, this message translates to:
  /// **'Reconnecting…'**
  String get disconnectedRetrying;

  /// No description provided for @disconnectedConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting'**
  String get disconnectedConnecting;

  /// No description provided for @disconnectedStop.
  ///
  /// In en, this message translates to:
  /// **'Stop'**
  String get disconnectedStop;

  /// No description provided for @disconnectedEnd.
  ///
  /// In en, this message translates to:
  /// **'End session'**
  String get disconnectedEnd;

  /// No description provided for @disconnectedPassword.
  ///
  /// In en, this message translates to:
  /// **'Enter password'**
  String get disconnectedPassword;

  /// 状态灯旁的字
  ///
  /// In en, this message translates to:
  /// **'Active'**
  String get lampActive;

  /// No description provided for @lampIdle.
  ///
  /// In en, this message translates to:
  /// **'Idle'**
  String get lampIdle;

  /// No description provided for @lampConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting'**
  String get lampConnecting;

  /// No description provided for @lampDisconnected.
  ///
  /// In en, this message translates to:
  /// **'Disconnected'**
  String get lampDisconnected;

  /// No description provided for @lampWaiting.
  ///
  /// In en, this message translates to:
  /// **'Waiting for you'**
  String get lampWaiting;

  /// No description provided for @lampOffline.
  ///
  /// In en, this message translates to:
  /// **'Offline'**
  String get lampOffline;

  /// No description provided for @lampNotOpened.
  ///
  /// In en, this message translates to:
  /// **'Not open'**
  String get lampNotOpened;

  /// No description provided for @appProfileLoadProblem.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read the per-app settings, so they start blank'**
  String get appProfileLoadProblem;

  /// No description provided for @appProfileSaveProblem.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t save the per-app settings'**
  String get appProfileSaveProblem;

  /// app 配置从哪来
  ///
  /// In en, this message translates to:
  /// **'Built-in'**
  String get appProfileBuiltin;

  /// No description provided for @appProfileMine.
  ///
  /// In en, this message translates to:
  /// **'Mine'**
  String get appProfileMine;

  /// No description provided for @appProfileChanged.
  ///
  /// In en, this message translates to:
  /// **'Built-in + my changes'**
  String get appProfileChanged;

  /// No description provided for @allowTitle.
  ///
  /// In en, this message translates to:
  /// **'Who can use this port'**
  String get allowTitle;

  /// No description provided for @allowAll.
  ///
  /// In en, this message translates to:
  /// **'All devices'**
  String get allowAll;

  /// No description provided for @allowSome.
  ///
  /// In en, this message translates to:
  /// **'Only the devices I check'**
  String get allowSome;

  /// No description provided for @allowNone.
  ///
  /// In en, this message translates to:
  /// **'You can pick a device once it has connected to this one'**
  String get allowNone;

  /// No description provided for @allowSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get allowSave;

  /// 手机「接入」页：中继的地址
  ///
  /// In en, this message translates to:
  /// **'Relay address'**
  String get accessSetupRelay;

  /// 手机「接入」页的按钮
  ///
  /// In en, this message translates to:
  /// **'Connect'**
  String get accessSetupGo;

  /// 页名：已经设过中继和密钥
  ///
  /// In en, this message translates to:
  /// **'Change access'**
  String get accessSetupChange;

  /// 页名：还没设过中继和密钥
  ///
  /// In en, this message translates to:
  /// **'Set up access'**
  String get accessSetupSet;

  /// No description provided for @accessSetupNoNetwork.
  ///
  /// In en, this message translates to:
  /// **'No network permission'**
  String get accessSetupNoNetwork;

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'Hints and status'**
  String get hintHistoryLabel;

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'{text}, hints and status'**
  String hintHistoryLabelWith(String text);

  /// 这一条是猜的
  ///
  /// In en, this message translates to:
  /// **'Inferred'**
  String get hintHistoryInferred;

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'{time} {text}, inferred'**
  String hintHistoryRowInferred(String time, String text);

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'{time} {text}, new'**
  String hintHistoryRowFresh(String time, String text);

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'{time} {text}, inferred, new'**
  String hintHistoryRowInferredFresh(String time, String text);

  /// 设置项
  ///
  /// In en, this message translates to:
  /// **'Ask before big downloads'**
  String get askOverTitle;

  /// No description provided for @askOverNote.
  ///
  /// In en, this message translates to:
  /// **'Tap a file in a terminal: if it\'s bigger than this, you\'re asked before it downloads'**
  String get askOverNote;

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'Ask before big downloads, {mb} MB'**
  String askOverSpoken(String mb);

  /// time 是 MM-DD HH:MM
  ///
  /// In en, this message translates to:
  /// **'Reopened automatically {time}'**
  String keepMarkRestarted(String time);

  /// 术语「常驻」，终端卡片上的小框字
  ///
  /// In en, this message translates to:
  /// **'Kept open'**
  String get keepMarkWord;

  /// 术语「接管」，交给 Host 的终端卡片上的小框字
  ///
  /// In en, this message translates to:
  /// **'Taken over'**
  String get keepMarkAdopted;

  /// No description provided for @deviceOsAndroidTablet.
  ///
  /// In en, this message translates to:
  /// **'Android tablet'**
  String get deviceOsAndroidTablet;

  /// No description provided for @deviceOsAndroidPhone.
  ///
  /// In en, this message translates to:
  /// **'Android phone'**
  String get deviceOsAndroidPhone;

  /// No description provided for @deviceOsUnknown.
  ///
  /// In en, this message translates to:
  /// **'Unknown system'**
  String get deviceOsUnknown;

  /// 不可撤销的按钮点了一次以后
  ///
  /// In en, this message translates to:
  /// **'Tap again to confirm'**
  String get controlsConfirmAgain;

  /// No description provided for @commandFoldShow.
  ///
  /// In en, this message translates to:
  /// **'Show command'**
  String get commandFoldShow;

  /// 设备菜单「设置 Host…」、需要你「设置 Host ›」：给这台设备配一个 Host
  ///
  /// In en, this message translates to:
  /// **'Set up Host'**
  String get hostSettingsSetUp;

  /// 岗位页「职责」块的标题（host roles and maze spec §11）
  ///
  /// In en, this message translates to:
  /// **'Roles'**
  String get hostRolesHead;

  /// 「职责」块里项目经理那一行的名字
  ///
  /// In en, this message translates to:
  /// **'Project manager'**
  String get hostRolePm;

  /// 项目经理那一行：这台 Host 一个项目都不管时
  ///
  /// In en, this message translates to:
  /// **'Manages no projects'**
  String get hostRolePmNone;

  /// 选项目的对话框标题
  ///
  /// In en, this message translates to:
  /// **'Projects'**
  String get hostRolePmPick;

  /// 「职责」块里畅想家那一行的名字：照看自由区和没归项目的想法
  ///
  /// In en, this message translates to:
  /// **'Gardener'**
  String get hostRoleGardener;

  /// 畅想家在别的设备上时，这一行的小字
  ///
  /// In en, this message translates to:
  /// **'Now {host} · {device}. Turn on to move it here'**
  String hostRoleGardenerNow(String host, String device);

  /// 「职责」块下面那行小字
  ///
  /// In en, this message translates to:
  /// **'With neither role, it’s a plain Host and never enters the Maze'**
  String get hostRolesPlainNote;

  /// 打开畅想家、原来是别的设备时的确认
  ///
  /// In en, this message translates to:
  /// **'Make this Host the gardener? {host} · {device} will stop being it.'**
  String hostRoleSwitchConfirm(String host, String device);

  /// 关掉项目经理时的确认
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Stop being project manager? Its 1 project will be cleared.} other{Stop being project manager? Its {n} projects will be cleared.}}'**
  String hostRolePmOffConfirm(int n);

  /// 岗位页「迷宫」块的标题：有角色的 Host 空着时自己想事情
  ///
  /// In en, this message translates to:
  /// **'The Maze'**
  String get hostMazeHead;

  /// 迷宫额度滑块左边的名字
  ///
  /// In en, this message translates to:
  /// **'Quota'**
  String get hostMazeQuota;

  /// 额度滑块右边：这一档是日预算的百分之几
  ///
  /// In en, this message translates to:
  /// **'{pct}% of daily budget'**
  String hostMazeQuotaStop(int pct);

  /// 额度滑块最左一档：不进迷宫
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get hostMazeQuotaOff;

  /// 小睡开关那一行的名字：白天空着时短短想一会儿
  ///
  /// In en, this message translates to:
  /// **'Nap'**
  String get hostMazeNap;

  /// 小睡那一行的说明
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{After 1 idle minute} other{After {n} idle minutes}}'**
  String hostMazeNapDesc(int n);

  /// 梦境时段那一行，点开改
  ///
  /// In en, this message translates to:
  /// **'Dream window {start}–{end}'**
  String hostMazeDream(String start, String end);

  /// 梦境时段那一行后面：跟着作息自动调开着
  ///
  /// In en, this message translates to:
  /// **'Auto'**
  String get hostMazeDreamAuto;

  /// 改梦境时段的对话框标题
  ///
  /// In en, this message translates to:
  /// **'Dream window'**
  String get hostMazeDreamTitle;

  /// 梦境时段对话框：开始时间
  ///
  /// In en, this message translates to:
  /// **'Starts'**
  String get hostMazeDreamStart;

  /// 梦境时段对话框：结束时间
  ///
  /// In en, this message translates to:
  /// **'Ends'**
  String get hostMazeDreamEnd;

  /// 梦境时段对话框里的开关：每周一按过去 14 天调
  ///
  /// In en, this message translates to:
  /// **'Follow your sleep times'**
  String get hostMazeDreamAdapt;

  /// 梦境时段对话框：「时」下拉框上面的小字
  ///
  /// In en, this message translates to:
  /// **'Hour'**
  String get hostMazeDreamHour;

  /// 梦境时段对话框：「分」下拉框上面的小字
  ///
  /// In en, this message translates to:
  /// **'Minute'**
  String get hostMazeDreamMinute;

  /// 梦境时段多长：整小时
  ///
  /// In en, this message translates to:
  /// **'{h, plural, =1{1 hour} other{{h} hours}}'**
  String hostMazeDreamLenH(int h);

  /// 梦境时段多长：小时加分钟
  ///
  /// In en, this message translates to:
  /// **'{h} h {m} min'**
  String hostMazeDreamLenHM(int h, int m);

  /// 梦境时段多长：不到一小时
  ///
  /// In en, this message translates to:
  /// **'{m} min'**
  String hostMazeDreamLenM(int m);

  /// 梦境时段对话框下面那行小字：不跨零点
  ///
  /// In en, this message translates to:
  /// **'{length} in all'**
  String hostMazeDreamSpan(String length);

  /// 梦境时段对话框下面那行小字：跨零点
  ///
  /// In en, this message translates to:
  /// **'Overnight, {length} in all'**
  String hostMazeDreamOvernight(String length);

  /// 开始和结束一样时那行小字，确定变灰
  ///
  /// In en, this message translates to:
  /// **'Start and end can\'t be the same'**
  String get hostMazeDreamSame;

  /// 迷宫块的状态行：为什么现在不能进迷宫
  ///
  /// In en, this message translates to:
  /// **'Awake now: {why}'**
  String hostMazeAwake(String why);

  /// 迷宫块的状态行：三条都满足
  ///
  /// In en, this message translates to:
  /// **'Can enter the Maze now'**
  String get hostMazeCanEnter;

  /// 迷宫块的状态行：正在小睡
  ///
  /// In en, this message translates to:
  /// **'Napping now'**
  String get hostMazeInNap;

  /// 迷宫块的状态行：正在梦境里
  ///
  /// In en, this message translates to:
  /// **'Dreaming now'**
  String get hostMazeInDream;

  /// 普通 Host：迷宫块灰着时的说明
  ///
  /// In en, this message translates to:
  /// **'Take on project manager or gardener to use the Maze'**
  String get hostMazeLocked;

  /// 状态行点开后，三条不睡条件那一段的标题
  ///
  /// In en, this message translates to:
  /// **'Stay awake'**
  String get hostMazeStayAwake;

  /// 状态行点开后：这一份额度有多少
  ///
  /// In en, this message translates to:
  /// **'About {maze} tokens tonight (last week’s daily average {daily} × {pct}%)'**
  String hostMazeDetailsBudget(String maze, String daily, int pct);

  /// 状态行点开后：14 天的作息
  ///
  /// In en, this message translates to:
  /// **'Last 14 days you slept around {asleep} and woke around {wake}'**
  String hostMazeDetailsSleep(String asleep, String wake);

  /// 状态行点开后：作息不到 7 天
  ///
  /// In en, this message translates to:
  /// **'Not enough days yet to learn your sleep times'**
  String get hostMazeDetailsNoSleep;

  /// 状态行点开后：三条不睡条件各自的数
  ///
  /// In en, this message translates to:
  /// **'Headroom {headroom} · Plan left {sub} · Busy terminals {terms}'**
  String hostMazeDetailsChecks(String headroom, String sub, int terms);

  /// 身份带上的标签：这台 Host 是项目经理
  ///
  /// In en, this message translates to:
  /// **'Project manager'**
  String get hostTagPm;

  /// 身份带上的标签：这台 Host 是畅想家
  ///
  /// In en, this message translates to:
  /// **'Gardener'**
  String get hostTagGardener;

  /// 项目经理那一行：一个项目都还没有，打开开关也选不了
  ///
  /// In en, this message translates to:
  /// **'No projects yet'**
  String get hostRolePmNoProjects;

  /// 勾了别的 Host 管的项目，写入前确认；list 是 hostRolePmMoveItem 用顿号连起来
  ///
  /// In en, this message translates to:
  /// **'These projects will move to this Host: {list}'**
  String hostRolePmMoveConfirm(String list);

  /// 确认框里的一项：项目和原来管它的 Host、设备
  ///
  /// In en, this message translates to:
  /// **'{project} ({host} · {device})'**
  String hostRolePmMoveItem(String project, String host, String device);

  /// 状态行点开后：这一份额度还剩多少
  ///
  /// In en, this message translates to:
  /// **'About {left} tokens of today’s quota left ({used} used)'**
  String hostMazeDetailsLeft(String left, String used);

  /// 状态行点开后：服务只说了还有没有，没说数
  ///
  /// In en, this message translates to:
  /// **'Some of today’s quota is left'**
  String get hostMazeDetailsLeftYes;

  /// 状态行点开后：今天的额度用完了
  ///
  /// In en, this message translates to:
  /// **'Today’s quota is used up'**
  String get hostMazeDetailsLeftNo;

  /// 白天小睡时，状态行点开后：这一份额度有多少（不说「今晚」）
  ///
  /// In en, this message translates to:
  /// **'About {maze} tokens in this quota (last week’s daily average {daily} × {pct}%)'**
  String hostMazeDetailsBudgetShare(String maze, String daily, int pct);

  /// Adding a device at an address (ID@IP): the relay was not asked, so an unknown-ID answer cannot mean there is no such ID
  ///
  /// In en, this message translates to:
  /// **'Can\'t connect: the other device may be off'**
  String get addDeviceMaybeOff;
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
