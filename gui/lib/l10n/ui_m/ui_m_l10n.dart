import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'ui_m_l10n_en.dart';
import 'ui_m_l10n_ja.dart';
import 'ui_m_l10n_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of UiML10n
/// returned by `UiML10n.of(context)`.
///
/// Applications need to include `UiML10n.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'ui_m/ui_m_l10n.dart';
///
/// return MaterialApp(
///   localizationsDelegates: UiML10n.localizationsDelegates,
///   supportedLocales: UiML10n.supportedLocales,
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
/// be consistent with the languages listed in the UiML10n.supportedLocales
/// property.
abstract class UiML10n {
  UiML10n(String locale) : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static UiML10n? of(BuildContext context) {
    return Localizations.of<UiML10n>(context, UiML10n);
  }

  static const LocalizationsDelegate<UiML10n> delegate = _UiML10nDelegate();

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

  /// 「需要你」里一行：常驻终端反复断开，不再自动重开
  ///
  /// In en, this message translates to:
  /// **'\"{name}\" @ {device}: dropped {count, plural, =1{once in 10 minutes} other{{count} times in 10 minutes}}, so it won\'t reopen by itself for now. Find out why, then tap Restore.'**
  String msKeptStop(String name, String device, int count);

  /// tier/least 是档名（顶级、强、中、轻），由别处出字
  ///
  /// In en, this message translates to:
  /// **'\"{title}\" uses {mark} ({tier} tier); project \"{project}\" needs at least {least}'**
  String msModelTier(String title, String mark, String tier, String project, String least);

  /// No description provided for @msHostCronPending.
  ///
  /// In en, this message translates to:
  /// **'Host added a scheduled command \"{name}\" ({when}). Look it over, then approve it.'**
  String msHostCronPending(String name, String when);

  /// No description provided for @msPairedNew.
  ///
  /// In en, this message translates to:
  /// **'\"{name}\" signed in to this computer with its device password ({when}). If you didn\'t add it, change the password.'**
  String msPairedNew(String name, String when);

  /// No description provided for @msComponentsUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read the component settings, so the defaults are in use'**
  String get msComponentsUnreadable;

  /// 终端在记下之前就没了：项目成员显示的名字
  ///
  /// In en, this message translates to:
  /// **'Ended'**
  String get msEnded;

  /// No description provided for @msDeviceOffline.
  ///
  /// In en, this message translates to:
  /// **'Device offline'**
  String get msDeviceOffline;

  /// 「需要你」一行的按钮
  ///
  /// In en, this message translates to:
  /// **'Reconnect'**
  String get msReconnect;

  /// No description provided for @msNoTermPort.
  ///
  /// In en, this message translates to:
  /// **'This device can\'t show terminal sessions yet'**
  String get msNoTermPort;

  /// A 是被控端
  ///
  /// In en, this message translates to:
  /// **'A popup from \"{name}\" on A is blocking clicks'**
  String msCovered(String name);

  /// No description provided for @msCoveredDesktop.
  ///
  /// In en, this message translates to:
  /// **'A popup from \"{name}\" on A is blocking clicks. Open the desktop session to deal with it.'**
  String msCoveredDesktop(String name);

  /// No description provided for @msOpenedOnA.
  ///
  /// In en, this message translates to:
  /// **'\"{name}\" opened on A'**
  String msOpenedOnA(String name);

  /// No description provided for @msDesktopLock.
  ///
  /// In en, this message translates to:
  /// **'The remote computer is locked. Enter its system password to unlock it.'**
  String get msDesktopLock;

  /// No description provided for @msChildLock.
  ///
  /// In en, this message translates to:
  /// **'The remote computer is locked. Enter its system password in the main window to unlock it.'**
  String get msChildLock;

  /// No description provided for @msUserModeLock.
  ///
  /// In en, this message translates to:
  /// **'This computer has no system service, so it has to be unlocked in person'**
  String get msUserModeLock;

  /// No description provided for @msPreloginCard.
  ///
  /// In en, this message translates to:
  /// **'Not logged in. Only the desktop can open.'**
  String get msPreloginCard;

  /// No description provided for @msElevatedBlocked.
  ///
  /// In en, this message translates to:
  /// **'This window runs as administrator and this computer has no system service, so it can\'t be controlled remotely'**
  String get msElevatedBlocked;

  /// No description provided for @msSasBlocked.
  ///
  /// In en, this message translates to:
  /// **'This computer can\'t receive Ctrl+Alt+Del right now'**
  String get msSasBlocked;

  /// No description provided for @msOtherUserViewOnly.
  ///
  /// In en, this message translates to:
  /// **'Someone else is using this computer\'s screen. You can only watch for now.'**
  String get msOtherUserViewOnly;

  /// 卡片上的短句；session_block.dart 里 const CardPart 用它，那一片去掉 const 后再接
  ///
  /// In en, this message translates to:
  /// **'Someone else is on the screen, view only'**
  String get msOtherUserCard;

  /// No description provided for @msScreenAdded.
  ///
  /// In en, this message translates to:
  /// **'A has a new screen. Switch to it from the screen menu in the top bar.'**
  String get msScreenAdded;

  /// No description provided for @msQuickNotSaved.
  ///
  /// In en, this message translates to:
  /// **'Quick bar settings weren\'t saved: {why}'**
  String msQuickNotSaved(String why);

  /// No description provided for @msOpenedWith.
  ///
  /// In en, this message translates to:
  /// **'Opened with {app} on {device}'**
  String msOpenedWith(String device, String app);

  /// No description provided for @msAppSays.
  ///
  /// In en, this message translates to:
  /// **'{app}: {what}'**
  String msAppSays(String app, String what);

  /// 某设备上某个终端/应用的状态一行
  ///
  /// In en, this message translates to:
  /// **'{title} @ {device}: {what}'**
  String msAtSays(String title, String device, String what);

  /// 从画面推断出来的状态
  ///
  /// In en, this message translates to:
  /// **'{title} @ {device}: {what} (guessed)'**
  String msAtSaysGuessed(String title, String device, String what);

  /// No description provided for @msTidiedSent.
  ///
  /// In en, this message translates to:
  /// **'Tidied up by AI and sent'**
  String get msTidiedSent;

  /// No description provided for @msTidiedKept.
  ///
  /// In en, this message translates to:
  /// **'AI tidied it up. It\'s in the writing panel.'**
  String get msTidiedKept;

  /// No description provided for @msSaidKept.
  ///
  /// In en, this message translates to:
  /// **'What you just said is in {app}\'s input box'**
  String msSaidKept(String app);

  /// No description provided for @msSaidKeptEnded.
  ///
  /// In en, this message translates to:
  /// **'The session has ended. What you just said will be in the input box next time you open it.'**
  String get msSaidKeptEnded;

  /// 提示栏上两句接在一起时中间的符号（英文是句号加空格）
  ///
  /// In en, this message translates to:
  /// **'. '**
  String get msHintSep;

  /// No description provided for @msCenterUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the center service. Using this device\'s copy for now.'**
  String get msCenterUnreachable;

  /// 「同步」是设置里的一页
  ///
  /// In en, this message translates to:
  /// **'The center service holds {size} of data, which is a lot. You can clean it up in Sync.'**
  String msCenterBig(String size);

  /// No description provided for @msStateGap.
  ///
  /// In en, this message translates to:
  /// **'Some of {name}\'s status didn\'t arrive'**
  String msStateGap(String name);

  /// No description provided for @msDisconnected.
  ///
  /// In en, this message translates to:
  /// **'Disconnected'**
  String get msDisconnected;

  /// No description provided for @msHostNoTerm.
  ///
  /// In en, this message translates to:
  /// **'The component is on, but no terminal came up'**
  String get msHostNoTerm;

  /// name 是 Host 的名字
  ///
  /// In en, this message translates to:
  /// **'{name} didn\'t start: {why}'**
  String msHostNotUp(String name, String why);

  /// No description provided for @msCantReachDevice.
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach this device'**
  String get msCantReachDevice;

  /// No description provided for @msComponentChanged.
  ///
  /// In en, this message translates to:
  /// **'The component was just changed. Try again.'**
  String get msComponentChanged;

  /// No description provided for @msHostStarting.
  ///
  /// In en, this message translates to:
  /// **'{name} is starting'**
  String msHostStarting(String name);

  /// No description provided for @msHostRestarting.
  ///
  /// In en, this message translates to:
  /// **'{name} is restarting'**
  String msHostRestarting(String name);

  /// No description provided for @msNoAnswerLong.
  ///
  /// In en, this message translates to:
  /// **'No answer after a long wait'**
  String get msNoAnswerLong;

  /// No description provided for @msThisDevice.
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get msThisDevice;

  /// No description provided for @msIgnoreNotSaved.
  ///
  /// In en, this message translates to:
  /// **'Ignored reminders weren\'t saved: {why}'**
  String msIgnoreNotSaved(String why);

  /// 「记录终端历史」是设置项的名字，跟那一片的译法
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t change \"Keep terminal history\": {why}'**
  String msTermHistoryNotChanged(String why);

  /// No description provided for @msTermSettingsDiskFull.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t write the settings file. Check whether the disk is full.'**
  String get msTermSettingsDiskFull;

  /// No description provided for @msTermSettingsBroken.
  ///
  /// In en, this message translates to:
  /// **'The terminal settings file term.json is broken. Fix it and try again.'**
  String get msTermSettingsBroken;

  /// No description provided for @msCronNoApproval.
  ///
  /// In en, this message translates to:
  /// **'This task doesn\'t need approval'**
  String get msCronNoApproval;

  /// No description provided for @msCronApproveFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t approve: {error}'**
  String msCronApproveFailed(String error);

  /// No description provided for @msCronNotConnected.
  ///
  /// In en, this message translates to:
  /// **'Not connected. Approve once it connects.'**
  String get msCronNotConnected;

  /// No description provided for @msUnknownError.
  ///
  /// In en, this message translates to:
  /// **'unknown error'**
  String get msUnknownError;

  /// No description provided for @msCronStopFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t stop it: {error}'**
  String msCronStopFailed(String error);

  /// No description provided for @msHostSuggest.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 terminal is} other{{count} terminals are}} working on {device} · Let Host keep an eye on them?'**
  String msHostSuggest(String device, int count);

  /// No description provided for @msFolded.
  ///
  /// In en, this message translates to:
  /// **'Folded in the overview, so not connected'**
  String get msFolded;

  /// No description provided for @msDetachFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t detach: {error}'**
  String msDetachFailed(String error);

  /// No description provided for @msHubUnavailable.
  ///
  /// In en, this message translates to:
  /// **'rapp-hub isn\'t available'**
  String get msHubUnavailable;

  /// No description provided for @msHubExited.
  ///
  /// In en, this message translates to:
  /// **'rapp-hub has quit. Restart rApp to get it back.'**
  String get msHubExited;

  /// No description provided for @msHubRestarting.
  ///
  /// In en, this message translates to:
  /// **'rapp-hub has quit. Starting it again…'**
  String get msHubRestarting;

  /// No description provided for @msAnotherDevice.
  ///
  /// In en, this message translates to:
  /// **'another device'**
  String get msAnotherDevice;

  /// No description provided for @msNeedRappRun.
  ///
  /// In en, this message translates to:
  /// **'{by} wants to run {what} in {title} · needs your OK'**
  String msNeedRappRun(String by, String title, String what);

  /// No description provided for @msNeedSessionDropped.
  ///
  /// In en, this message translates to:
  /// **'{app} @ {device} disconnected: {why}'**
  String msNeedSessionDropped(String app, String device, String why);

  /// No description provided for @msNeedDevicePassword.
  ///
  /// In en, this message translates to:
  /// **'{device} needs its password'**
  String msNeedDevicePassword(String device);

  /// No description provided for @msNeedDeviceOffline.
  ///
  /// In en, this message translates to:
  /// **'{device} is offline'**
  String msNeedDeviceOffline(String device);

  /// No description provided for @msOnline.
  ///
  /// In en, this message translates to:
  /// **'Online'**
  String get msOnline;

  /// No description provided for @msOffline.
  ///
  /// In en, this message translates to:
  /// **'Offline'**
  String get msOffline;

  /// No description provided for @msHubNotRunning.
  ///
  /// In en, this message translates to:
  /// **'rapp-hub isn\'t running'**
  String get msHubNotRunning;

  /// No description provided for @msInUseOn.
  ///
  /// In en, this message translates to:
  /// **'In use on {device}'**
  String msInUseOn(String device);

  /// No description provided for @msOpenOn.
  ///
  /// In en, this message translates to:
  /// **'Open on {devices}'**
  String msOpenOn(String devices);

  /// 几台设备名连在一起时中间的符号
  ///
  /// In en, this message translates to:
  /// **', '**
  String get msListSep;

  /// No description provided for @msClearedEnded.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Cleared 1 ended terminal} other{Cleared {count} ended terminals}}'**
  String msClearedEnded(int count);

  /// No description provided for @msNewingTerm.
  ///
  /// In en, this message translates to:
  /// **'Opening a new terminal…'**
  String get msNewingTerm;

  /// No description provided for @msReopeningTerm.
  ///
  /// In en, this message translates to:
  /// **'Reopening the terminal…'**
  String get msReopeningTerm;

  /// No description provided for @msNoDirHome.
  ///
  /// In en, this message translates to:
  /// **'The old folder wasn\'t saved, so it opened in your home folder'**
  String get msNoDirHome;

  /// No description provided for @msSendLinkLost.
  ///
  /// In en, this message translates to:
  /// **'Disconnected. Nothing was sent.'**
  String get msSendLinkLost;

  /// 远端弹窗挡住点击时提示条上的按钮
  ///
  /// In en, this message translates to:
  /// **'Close it'**
  String get msNoticeCloseIt;

  /// No description provided for @msNoticeInDesktop.
  ///
  /// In en, this message translates to:
  /// **'Handle it in the desktop session'**
  String get msNoticeInDesktop;

  /// No description provided for @msOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get msOpen;

  /// No description provided for @msNoticeDismiss.
  ///
  /// In en, this message translates to:
  /// **'Dismiss'**
  String get msNoticeDismiss;

  /// No description provided for @msDesktop.
  ///
  /// In en, this message translates to:
  /// **'Desktop'**
  String get msDesktop;

  /// No description provided for @msUnlockFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t unlock: {why}'**
  String msUnlockFailed(String why);

  /// No description provided for @msSessionDropped.
  ///
  /// In en, this message translates to:
  /// **'{app} disconnected: {why}'**
  String msSessionDropped(String app, String why);

  /// No description provided for @msEndedApp.
  ///
  /// In en, this message translates to:
  /// **'Ended {app}'**
  String msEndedApp(String app);

  /// No description provided for @msEndingApp.
  ///
  /// In en, this message translates to:
  /// **'Ending {app}'**
  String msEndingApp(String app);

  /// No description provided for @msHubNoPort.
  ///
  /// In en, this message translates to:
  /// **'rapp-hub gave no port to show it on'**
  String get msHubNoPort;

  /// No description provided for @msOpenedAppOn.
  ///
  /// In en, this message translates to:
  /// **'Opened {app} @ {device}'**
  String msOpenedAppOn(String app, String device);

  /// No description provided for @msPrefsNotSaved.
  ///
  /// In en, this message translates to:
  /// **'Preferences weren\'t saved: {why}'**
  String msPrefsNotSaved(String why);

  /// 「常用」格子上的动词：新建一个终端
  ///
  /// In en, this message translates to:
  /// **'New'**
  String get msNew;

  /// 「常用」格子上的动词：恢复存下的终端
  ///
  /// In en, this message translates to:
  /// **'Restore'**
  String get msRestore;

  /// No description provided for @msNoTermWindow.
  ///
  /// In en, this message translates to:
  /// **'No terminal window is available on this device'**
  String get msNoTermWindow;

  /// No description provided for @msRestoringTerm.
  ///
  /// In en, this message translates to:
  /// **'Restoring terminals…'**
  String get msRestoringTerm;

  /// No description provided for @msRestored.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Restored 1 terminal} other{Restored {count} terminals}}'**
  String msRestored(int count);

  /// 恢复/接回终端时 AI 工具接上的是这个目录最近一次对话
  ///
  /// In en, this message translates to:
  /// **'It picked up the latest conversation in this folder, which may not be the one you had.'**
  String get msLatestWhy;

  /// No description provided for @msSomeLatestWhy.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{One of them} other{{count} of them}} picked up the latest conversation in its folder, which may not be the one you had.'**
  String msSomeLatestWhy(int count);

  /// No description provided for @msTooOldPark.
  ///
  /// In en, this message translates to:
  /// **'rApp on this device is too old to hide terminals'**
  String get msTooOldPark;

  /// No description provided for @msParked.
  ///
  /// In en, this message translates to:
  /// **'Hid {name}'**
  String msParked(String name);

  /// 接回：把收起或结束的终端接着原来的对话再开
  ///
  /// In en, this message translates to:
  /// **'Bringing the terminal back…'**
  String get msResumingTerm;

  /// No description provided for @msResumed.
  ///
  /// In en, this message translates to:
  /// **'Brought back {name}'**
  String msResumed(String name);

  /// No description provided for @msTermStillOpen.
  ///
  /// In en, this message translates to:
  /// **'This terminal is still open'**
  String get msTermStillOpen;

  /// No description provided for @msTooOldResume.
  ///
  /// In en, this message translates to:
  /// **'rApp on this device is too old to bring terminals back'**
  String get msTooOldResume;

  /// No description provided for @msNoTermWindowInstall.
  ///
  /// In en, this message translates to:
  /// **'No terminal window is available on this device. Install a terminal app and log in to its desktop, then try again.'**
  String get msNoTermWindowInstall;

  /// No description provided for @msNewingTermWait.
  ///
  /// In en, this message translates to:
  /// **'Opening a new terminal. One moment.'**
  String get msNewingTermWait;

  /// macOS 自带的「终端」app 的名字（照各语言系统里的叫法）
  ///
  /// In en, this message translates to:
  /// **'Terminal'**
  String get msTerminalApp;

  /// 放进「…弹出了{what}」那句
  ///
  /// In en, this message translates to:
  /// **'a system dialog \"{text}\"'**
  String msDialogNamed(String text);

  /// No description provided for @msDialogAccessibility.
  ///
  /// In en, this message translates to:
  /// **'an Accessibility permission prompt'**
  String get msDialogAccessibility;

  /// No description provided for @msDialogOpenCheck.
  ///
  /// In en, this message translates to:
  /// **'a security check before opening'**
  String get msDialogOpenCheck;

  /// No description provided for @msDialogPassword.
  ///
  /// In en, this message translates to:
  /// **'a password prompt'**
  String get msDialogPassword;

  /// No description provided for @msDialogSystem.
  ///
  /// In en, this message translates to:
  /// **'a system dialog'**
  String get msDialogSystem;

  /// No description provided for @msRetry.
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get msRetry;

  /// No description provided for @msTryOtherTermApp.
  ///
  /// In en, this message translates to:
  /// **'Try another terminal app'**
  String get msTryOtherTermApp;

  /// No description provided for @msSeeDiag.
  ///
  /// In en, this message translates to:
  /// **'See diagnosis'**
  String get msSeeDiag;

  /// No description provided for @msSwitchedTermApp.
  ///
  /// In en, this message translates to:
  /// **'Trying again in {app}'**
  String msSwitchedTermApp(String app);

  /// No description provided for @msOtherScreenTip.
  ///
  /// In en, this message translates to:
  /// **'If it isn\'t on this screen, try another one.'**
  String get msOtherScreenTip;

  /// No description provided for @msSwitchedDesktopTip.
  ///
  /// In en, this message translates to:
  /// **'Switched to its desktop. If it isn\'t on this screen, try another one.'**
  String get msSwitchedDesktopTip;

  /// No description provided for @msSwitchedDesktop.
  ///
  /// In en, this message translates to:
  /// **'Switched to its desktop.'**
  String get msSwitchedDesktop;

  /// 「系统设置 › 隐私与安全性 › 自动化」照 macOS 各语言里的叫法
  ///
  /// In en, this message translates to:
  /// **'rApp can\'t control {app}, so this one opened in Terminal. To use {app}, turn on {app} under rApp in System Settings › Privacy & Security › Automation.'**
  String msInsteadLocal(String app);

  /// No description provided for @msInsteadRemote.
  ///
  /// In en, this message translates to:
  /// **'rApp can\'t control {app}, so this one opened in Terminal. To use {app}, turn on {app} under rApp in System Settings › Privacy & Security › Automation on that Mac.'**
  String msInsteadRemote(String app);

  /// 接在「窗口没开出来」后面
  ///
  /// In en, this message translates to:
  /// **' (waited {secs} s)'**
  String msWaitedSecs(int secs);

  /// No description provided for @msNewTermStuck.
  ///
  /// In en, this message translates to:
  /// **'The new terminal hasn\'t opened yet, and it\'s not clear where it\'s stuck'**
  String get msNewTermStuck;

  /// No description provided for @msNewTermStuckSecs.
  ///
  /// In en, this message translates to:
  /// **'The new terminal still hasn\'t opened after {secs} s, and it\'s not clear where it\'s stuck'**
  String msNewTermStuckSecs(int secs);

  /// No description provided for @msThisMac.
  ///
  /// In en, this message translates to:
  /// **'this Mac'**
  String get msThisMac;

  /// No description provided for @msThatMac.
  ///
  /// In en, this message translates to:
  /// **'that Mac'**
  String get msThatMac;

  /// 放进「…打开 rApp 下面的…」那几句
  ///
  /// In en, this message translates to:
  /// **'in System Settings › Privacy & Security › Automation on {mac}'**
  String msAutomationIn(String mac);

  /// No description provided for @msDialogLocalAllow.
  ///
  /// In en, this message translates to:
  /// **'The new terminal is blocked by {what} on the screen. Click Allow, then try again.'**
  String msDialogLocalAllow(String what);

  /// No description provided for @msDialogLocalHandle.
  ///
  /// In en, this message translates to:
  /// **'The new terminal is blocked by {what} on the screen. Deal with it, then try again.'**
  String msDialogLocalHandle(String what);

  /// No description provided for @msDialogRemoteAllow.
  ///
  /// In en, this message translates to:
  /// **'The new terminal is blocked by {what} on the remote Mac. Click Allow on that Mac\'s desktop, then open a new one.'**
  String msDialogRemoteAllow(String what);

  /// No description provided for @msDialogRemoteHandle.
  ///
  /// In en, this message translates to:
  /// **'The new terminal is blocked by {what} on the remote Mac. Deal with it on that Mac\'s desktop, then open a new one.'**
  String msDialogRemoteHandle(String what);

  /// No description provided for @msOffScreenLocal.
  ///
  /// In en, this message translates to:
  /// **'Another account is on this Mac\'s screen, so the system can\'t show its permission prompt. Log in to this account first, then open a new one.'**
  String get msOffScreenLocal;

  /// No description provided for @msOffScreenRemote.
  ///
  /// In en, this message translates to:
  /// **'Another account is on the remote Mac\'s screen, so the system can\'t show its permission prompt. Log in to this account on that Mac first, then open a new one.'**
  String get msOffScreenRemote;

  /// two 是「（可能连着两个）」或空
  ///
  /// In en, this message translates to:
  /// **'The remote Mac is asking whether \"rApp\" may control \"{app}\". Click Allow on that Mac{two}, then open a new one.'**
  String msConsentRemote(String app, String two);

  /// No description provided for @msTwoPrompts.
  ///
  /// In en, this message translates to:
  /// **' (there may be two in a row)'**
  String get msTwoPrompts;

  /// mac 是 msThisMac/msThatMac，settings 是 msAutomationIn
  ///
  /// In en, this message translates to:
  /// **'rApp can\'t control {app} yet, and no prompt came up on {mac}. Turn on {app} under rApp {settings}.'**
  String msNotAsked(String app, String mac, String settings);

  /// waited 是 msWaitedSecs 或空
  ///
  /// In en, this message translates to:
  /// **'{app} didn\'t answer in time and no window opened{waited}. Try again in a moment; {mac} is busy.'**
  String msSlowApp(String app, String waited, String mac);

  /// also 是 msAlsoSystemEvents 或空
  ///
  /// In en, this message translates to:
  /// **'{app} didn\'t answer and no window opened{waited}. rApp still needs permission to control it on {mac}. Turn on {app}{also} under rApp {settings}.'**
  String msNoAnswerPerm(String app, String waited, String mac, String settings, String also);

  /// No description provided for @msAlsoSystemEvents.
  ///
  /// In en, this message translates to:
  /// **' and System Events'**
  String get msAlsoSystemEvents;

  /// No description provided for @msMayNotControl.
  ///
  /// In en, this message translates to:
  /// **'rApp isn\'t allowed to control {app} on {mac}. Turn on {app} under rApp {settings}.'**
  String msMayNotControl(String mac, String app, String settings);

  /// No description provided for @msTermNoStart.
  ///
  /// In en, this message translates to:
  /// **'The terminal app got the request, but the new terminal didn\'t start within 10 s'**
  String get msTermNoStart;

  /// No description provided for @msLauncherNoAnswer.
  ///
  /// In en, this message translates to:
  /// **'The program that opens terminals didn\'t answer within 5 s, so no window opened'**
  String get msLauncherNoAnswer;

  /// No description provided for @msTermNoWindow.
  ///
  /// In en, this message translates to:
  /// **'The terminal app didn\'t open a window'**
  String get msTermNoWindow;

  /// No description provided for @msNoDesktopLocal.
  ///
  /// In en, this message translates to:
  /// **'No one is logged in to the desktop on this device, so no terminal window can open. Log in first, then open a new one.'**
  String get msNoDesktopLocal;

  /// No description provided for @msNoDesktopRemote.
  ///
  /// In en, this message translates to:
  /// **'No one is logged in to the desktop on that device, so no terminal window can open. Log in first, then open a new one.'**
  String get msNoDesktopRemote;

  /// No description provided for @msTermBusy.
  ///
  /// In en, this message translates to:
  /// **'A terminal on this device isn\'t answering. Try again in a moment.'**
  String get msTermBusy;

  /// No description provided for @msClearPartly.
  ///
  /// In en, this message translates to:
  /// **'That didn\'t work, and only some may have been cleared. Try again.'**
  String get msClearPartly;

  /// No description provided for @msServiceUnreachableLocal.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t reach the rApp service on this Mac{waited}, so no terminal opened'**
  String msServiceUnreachableLocal(String waited);

  /// No description provided for @msDeviceUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t reach that device{waited}, so no terminal opened'**
  String msDeviceUnreachable(String waited);

  /// No description provided for @msConsentLocal.
  ///
  /// In en, this message translates to:
  /// **'macOS is asking whether \"rApp\" may control \"{app}\". Click Allow{two}, then try again.'**
  String msConsentLocal(String app, String two);

  /// No description provided for @msConsentLocalEither.
  ///
  /// In en, this message translates to:
  /// **'macOS is asking whether \"rApp\" may control \"Terminal\" or \"Ghostty\". Click Allow{two}, then try again.'**
  String msConsentLocalEither(String two);

  /// No description provided for @msTermWindowNotFound.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t find this terminal\'s window'**
  String get msTermWindowNotFound;

  /// No description provided for @msNoTermControl.
  ///
  /// In en, this message translates to:
  /// **'rApp isn\'t allowed to control the terminal app. Turn on Terminal or Ghostty under rApp in System Settings › Privacy & Security › Automation.'**
  String get msNoTermControl;

  /// No description provided for @msBeside.
  ///
  /// In en, this message translates to:
  /// **'Next to \"{name}\"'**
  String msBeside(String name);

  /// No description provided for @msTooOldEnd.
  ///
  /// In en, this message translates to:
  /// **'rApp on this device is too old to end terminals'**
  String get msTooOldEnd;

  /// 退出前的确认
  ///
  /// In en, this message translates to:
  /// **'{name} is still running ({doing}). Quitting stops it.'**
  String msQuitRunning(String name, String doing);

  /// No description provided for @msDoingSaid.
  ///
  /// In en, this message translates to:
  /// **'{doing}: {msg}'**
  String msDoingSaid(String doing, String msg);

  /// No description provided for @msQuitStream.
  ///
  /// In en, this message translates to:
  /// **'Quitting only stops the stream here and closes this card. {name} on {device} keeps running, and anything unsaved stays there.'**
  String msQuitStream(String device, String name);

  /// No description provided for @msQuitDone.
  ///
  /// In en, this message translates to:
  /// **'Quit {name}'**
  String msQuitDone(String name);

  /// No description provided for @msLocalServiceDown.
  ///
  /// In en, this message translates to:
  /// **'The local service isn\'t running'**
  String get msLocalServiceDown;

  /// No description provided for @msQuitFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t quit: {why}'**
  String msQuitFailed(String why);

  /// No description provided for @msNotConnectedRetry.
  ///
  /// In en, this message translates to:
  /// **'Not connected to the device. Try again once it connects.'**
  String get msNotConnectedRetry;

  /// No description provided for @msRiskOn.
  ///
  /// In en, this message translates to:
  /// **'Marked as external risk'**
  String get msRiskOn;

  /// No description provided for @msRiskOff.
  ///
  /// In en, this message translates to:
  /// **'External risk mark removed'**
  String get msRiskOff;

  /// No description provided for @msRiskTooOld.
  ///
  /// In en, this message translates to:
  /// **'rApp on this device is too old for external risk. Update it first.'**
  String get msRiskTooOld;

  /// No description provided for @msRiskOnFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t mark as external risk: {why}'**
  String msRiskOnFailed(String why);

  /// No description provided for @msRiskOffFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t remove the external risk mark: {why}'**
  String msRiskOffFailed(String why);

  /// 第一次把终端交给 Host 时说的话
  ///
  /// In en, this message translates to:
  /// **'Closing the window brings it right back. To end it, use Quit.'**
  String get msAdoptClose;

  /// n 是格子的号
  ///
  /// In en, this message translates to:
  /// **'Removed cell {n}'**
  String msCellRemoved(String n);

  /// name 是 Host 的名字
  ///
  /// In en, this message translates to:
  /// **'Handed to {name}'**
  String msHandedTo(String name);

  /// No description provided for @msTakenBack.
  ///
  /// In en, this message translates to:
  /// **'Taken back from Host'**
  String get msTakenBack;

  /// No description provided for @msAdoptTooOld.
  ///
  /// In en, this message translates to:
  /// **'Update this device first'**
  String get msAdoptTooOld;

  /// No description provided for @msAdoptNoHost.
  ///
  /// In en, this message translates to:
  /// **'This device\'s Host isn\'t on duty'**
  String get msAdoptNoHost;

  /// No description provided for @msAdoptFull.
  ///
  /// In en, this message translates to:
  /// **'That device runs an older rApp: its Host looks after 8 handed-over terminals at most. Update that device, or take one back.'**
  String get msAdoptFull;

  /// No description provided for @msAdoptCrew.
  ///
  /// In en, this message translates to:
  /// **'Host runs this terminal, so it can\'t be taken back from inside itself'**
  String get msAdoptCrew;

  /// No description provided for @msAdoptGone.
  ///
  /// In en, this message translates to:
  /// **'This terminal is gone'**
  String get msAdoptGone;

  /// No description provided for @msAdoptFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t hand it to Host: {why}'**
  String msAdoptFailed(String why);

  /// No description provided for @msTakeBackFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t take it back: {why}'**
  String msTakeBackFailed(String why);

  /// No description provided for @msBadTermName.
  ///
  /// In en, this message translates to:
  /// **'The name can\'t be empty or have control characters, and can be at most 64 characters'**
  String get msBadTermName;

  /// No description provided for @msSwitchedTo.
  ///
  /// In en, this message translates to:
  /// **'Switched to {app}'**
  String msSwitchedTo(String app);

  /// No description provided for @msMarkInputTap.
  ///
  /// In en, this message translates to:
  /// **'Click the input box in {app}\'s main window (click outside the picture to cancel)'**
  String msMarkInputTap(String app);

  /// No description provided for @msInputMarked.
  ///
  /// In en, this message translates to:
  /// **'Input area marked. rApp clicks it before sending.'**
  String get msInputMarked;

  /// No description provided for @msInputMarkCleared.
  ///
  /// In en, this message translates to:
  /// **'Input area mark cleared'**
  String get msInputMarkCleared;

  /// No description provided for @msUnhideWindows.
  ///
  /// In en, this message translates to:
  /// **'Windows like this won\'t be hidden anymore'**
  String get msUnhideWindows;

  /// No description provided for @msSavedDefaultFor.
  ///
  /// In en, this message translates to:
  /// **'Saved as the default for {app}'**
  String msSavedDefaultFor(String app);

  /// store 是钥匙串一类的名字
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read {store}. Enter the system password by hand.'**
  String msSecretUnreadable(String store);

  /// No description provided for @msOpenAppFirst.
  ///
  /// In en, this message translates to:
  /// **'Open an app or the desktop on this computer first'**
  String get msOpenAppFirst;

  /// No description provided for @msNotLocked.
  ///
  /// In en, this message translates to:
  /// **'A isn\'t locked, so the password wasn\'t entered'**
  String get msNotLocked;

  /// No description provided for @msCheckingLock.
  ///
  /// In en, this message translates to:
  /// **'Checking whether the remote computer is locked'**
  String get msCheckingLock;

  /// No description provided for @msPasswordTooLong.
  ///
  /// In en, this message translates to:
  /// **'Password too long (at most 1024 bytes)'**
  String get msPasswordTooLong;

  /// No description provided for @msPasswordSentNotSaved.
  ///
  /// In en, this message translates to:
  /// **'Password sent, but it couldn\'t be saved to {store}'**
  String msPasswordSentNotSaved(String store);

  /// No description provided for @msPasswordSentNotRemoved.
  ///
  /// In en, this message translates to:
  /// **'Password sent, but the old one couldn\'t be removed from {store}'**
  String msPasswordSentNotRemoved(String store);

  /// No description provided for @msUnlockUnconfirmed.
  ///
  /// In en, this message translates to:
  /// **'Unlock not confirmed yet. Check the remote lock screen or the system password.'**
  String get msUnlockUnconfirmed;

  /// 只在两块屏以上时用
  ///
  /// In en, this message translates to:
  /// **'Desktop ({count} screens)'**
  String msDesktopScreens(int count);

  /// 注意 session_model.dart 从标题里认「屏幕 N」
  ///
  /// In en, this message translates to:
  /// **'Desktop · Screen {n}'**
  String msDesktopScreenN(int n);

  /// 锁屏横条上的按钮
  ///
  /// In en, this message translates to:
  /// **'Enter system password'**
  String get msEnterSystemPassword;

  /// 术语表：机主
  ///
  /// In en, this message translates to:
  /// **'device owner'**
  String get msDeviceOwner;

  /// No description provided for @msSeeScreen.
  ///
  /// In en, this message translates to:
  /// **'See the screen'**
  String get msSeeScreen;

  /// No description provided for @msSeeDesktopOf.
  ///
  /// In en, this message translates to:
  /// **'See {owner}\'s desktop'**
  String msSeeDesktopOf(String owner);

  /// No description provided for @msScreenNeedsComponent.
  ///
  /// In en, this message translates to:
  /// **'The screen shows {label}. Install the system component to see it.'**
  String msScreenNeedsComponent(String label);

  /// No description provided for @msScreenIs.
  ///
  /// In en, this message translates to:
  /// **'Screen: {label}'**
  String msScreenIs(String label);

  /// No description provided for @msNeedScreenInstall.
  ///
  /// In en, this message translates to:
  /// **'Install the system component first: sudo rapp screen install'**
  String get msNeedScreenInstall;

  /// No description provided for @msLoginWindowFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t open the login window: {why}'**
  String msLoginWindowFailed(String why);

  /// No description provided for @msNoPicture.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t get the picture on the screen. {owner} is still running.'**
  String msNoPicture(String owner);

  /// No description provided for @msLoginWindowNoRecord.
  ///
  /// In en, this message translates to:
  /// **'The login window hasn\'t let rApp record the screen yet'**
  String get msLoginWindowNoRecord;

  /// No description provided for @msAccountNoRecord.
  ///
  /// In en, this message translates to:
  /// **'{account} hasn\'t let rApp record the screen yet. Allow it once in that account.'**
  String msAccountNoRecord(String account);

  /// No description provided for @msAnotherAccount.
  ///
  /// In en, this message translates to:
  /// **'Another account'**
  String get msAnotherAccount;

  /// No description provided for @msReconnecting.
  ///
  /// In en, this message translates to:
  /// **'Reconnecting {name}…'**
  String msReconnecting(String name);

  /// No description provided for @msReconnectFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t connect to {name}: {why}'**
  String msReconnectFailed(String name, String why);

  /// No description provided for @msReconnected.
  ///
  /// In en, this message translates to:
  /// **'Reconnected {name}'**
  String msReconnected(String name);

  /// path 是走局域网还是中继
  ///
  /// In en, this message translates to:
  /// **'Reconnected {name} · {path}'**
  String msReconnectedVia(String name, String path);

  /// No description provided for @msOpenAtHome.
  ///
  /// In en, this message translates to:
  /// **'Opens in this computer\'s home folder'**
  String get msOpenAtHome;

  /// No description provided for @msOpenTermHere.
  ///
  /// In en, this message translates to:
  /// **'Open a terminal on this computer'**
  String get msOpenTermHere;

  /// 豆包是语音输入法（Doubao）；后半是 iOS 设置里的叫法
  ///
  /// In en, this message translates to:
  /// **'Doubao\'s words weren\'t sent. Allow rApp in Settings: Privacy & Security → Paste from Other Apps.'**
  String get msDoubaoPasteDenied;

  /// No description provided for @msPasteAskTip.
  ///
  /// In en, this message translates to:
  /// **'Tired of being asked every time? Allow rApp in Settings: Privacy & Security → Paste from Other Apps.'**
  String get msPasteAskTip;

  /// No description provided for @msLlmNotSaved.
  ///
  /// In en, this message translates to:
  /// **'The LLM endpoint wasn\'t saved: {why}'**
  String msLlmNotSaved(String why);

  /// No description provided for @msOpening.
  ///
  /// In en, this message translates to:
  /// **'Opening…'**
  String get msOpening;

  /// 复制一个布局时新布局的名字
  ///
  /// In en, this message translates to:
  /// **'{name} copy'**
  String msLayoutCopy(String name);

  /// 不属于任何项目的那一区
  ///
  /// In en, this message translates to:
  /// **'Free zone'**
  String get msFreeZone;

  /// 项目菜单：所有项目
  ///
  /// In en, this message translates to:
  /// **'All'**
  String get msAll;

  /// No description provided for @msNotOpenedOffline.
  ///
  /// In en, this message translates to:
  /// **'Not open, device offline'**
  String get msNotOpenedOffline;

  /// No description provided for @msNotOpenedHere.
  ///
  /// In en, this message translates to:
  /// **'Not open on this device, {why}'**
  String msNotOpenedHere(String why);

  /// No description provided for @msDisconnectedWhy.
  ///
  /// In en, this message translates to:
  /// **'Disconnected: {why}'**
  String msDisconnectedWhy(String why);

  /// No description provided for @msWorkspaceNotSaved.
  ///
  /// In en, this message translates to:
  /// **'Projects and favorites weren\'t saved: {why}'**
  String msWorkspaceNotSaved(String why);

  /// No description provided for @msUnsupported.
  ///
  /// In en, this message translates to:
  /// **'Not supported'**
  String get msUnsupported;

  /// No description provided for @msRemoteGoneNoCopy.
  ///
  /// In en, this message translates to:
  /// **'Remote disconnected, can\'t copy'**
  String get msRemoteGoneNoCopy;

  /// No description provided for @msBeforeReconnectNoCopy.
  ///
  /// In en, this message translates to:
  /// **'From before reconnecting, can\'t copy'**
  String get msBeforeReconnectNoCopy;

  /// No description provided for @msLocalCopyGone.
  ///
  /// In en, this message translates to:
  /// **'The copy on this device is gone'**
  String get msLocalCopyGone;

  /// No description provided for @msClipTooOld.
  ///
  /// In en, this message translates to:
  /// **'Too old. The remote no longer keeps it.'**
  String get msClipTooOld;

  /// No description provided for @msPinFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t pin: {why}'**
  String msPinFailed(String why);

  /// No description provided for @msFileGone.
  ///
  /// In en, this message translates to:
  /// **'File is gone: {name}'**
  String msFileGone(String name);

  /// No description provided for @msNoAppToOpen.
  ///
  /// In en, this message translates to:
  /// **'No app can open it'**
  String get msNoAppToOpen;

  /// No description provided for @msNotOpened.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t open'**
  String get msNotOpened;

  /// No description provided for @msRemoteInUse.
  ///
  /// In en, this message translates to:
  /// **'Another device is controlling the remote computer'**
  String get msRemoteInUse;

  /// No description provided for @msRemoteInUseBy.
  ///
  /// In en, this message translates to:
  /// **'{by} is controlling the remote computer'**
  String msRemoteInUseBy(String by);

  /// No description provided for @msEndedRemoteQuit.
  ///
  /// In en, this message translates to:
  /// **'{app} ended: the remote computer closed the app'**
  String msEndedRemoteQuit(String app);

  /// No description provided for @msEndedLinkLost.
  ///
  /// In en, this message translates to:
  /// **'{app} ended unexpectedly: the connection dropped'**
  String msEndedLinkLost(String app);

  /// No description provided for @msEndedNoGui.
  ///
  /// In en, this message translates to:
  /// **'{app} ended unexpectedly: this device didn\'t join the session'**
  String msEndedNoGui(String app);

  /// No description provided for @msEndedWhy.
  ///
  /// In en, this message translates to:
  /// **'{app} ended unexpectedly: {why}'**
  String msEndedWhy(String app, String why);

  /// No description provided for @msTermResetDone.
  ///
  /// In en, this message translates to:
  /// **'Window reset'**
  String get msTermResetDone;

  /// No description provided for @msParkNoAnswer.
  ///
  /// In en, this message translates to:
  /// **'The terminal isn\'t answering. Try again later.'**
  String get msParkNoAnswer;

  /// No description provided for @wsLoadProblem.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read your projects and favorites, so they start empty'**
  String get wsLoadProblem;

  /// No description provided for @wsLoadOldProblem.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read your projects and favorites, so the ones saved before the update are in use for now'**
  String get wsLoadOldProblem;

  /// 侧栏页签
  ///
  /// In en, this message translates to:
  /// **'Sessions'**
  String get sidePanelTabSessions;

  /// 侧栏页签
  ///
  /// In en, this message translates to:
  /// **'Devices'**
  String get sidePanelTabDevices;

  /// 侧栏页签
  ///
  /// In en, this message translates to:
  /// **'Projects'**
  String get sidePanelTabProjects;

  /// 侧栏页签：会话里取到的文件、剪贴板这些
  ///
  /// In en, this message translates to:
  /// **'Resources'**
  String get sidePanelTabResources;

  /// 侧栏右上角按钮的提示
  ///
  /// In en, this message translates to:
  /// **'Hide panel'**
  String get sidePanelClosePanel;

  /// 「全局设置」下拉：侧栏页签先放设备还是项目
  ///
  /// In en, this message translates to:
  /// **'Devices first'**
  String get sidePanelDevicesFirst;

  /// No description provided for @sidePanelProjectsFirst.
  ///
  /// In en, this message translates to:
  /// **'Projects first'**
  String get sidePanelProjectsFirst;

  /// No description provided for @sidePanelStartFullscreen.
  ///
  /// In en, this message translates to:
  /// **'Start in full screen'**
  String get sidePanelStartFullscreen;

  /// No description provided for @sidePanelAutoSaveTraffic.
  ///
  /// In en, this message translates to:
  /// **'Use less data on a poor network'**
  String get sidePanelAutoSaveTraffic;

  /// No description provided for @sidePanelInputHistory.
  ///
  /// In en, this message translates to:
  /// **'Keep what I send from the writing panel'**
  String get sidePanelInputHistory;

  /// inputs/ 是文件夹名，不译
  ///
  /// In en, this message translates to:
  /// **'Saved in inputs/ in the data folder and synced to all your devices'**
  String get sidePanelInputHistoryNote;

  /// No description provided for @sidePanelNeedsLog.
  ///
  /// In en, this message translates to:
  /// **'Keep a log of alerts and what I did'**
  String get sidePanelNeedsLog;

  /// 「需要你」是界面上的名字（common.needsYou）；needs-log/ 是文件夹名，不译
  ///
  /// In en, this message translates to:
  /// **'What showed up in “Needs you” and how you handled it. Saved in needs-log/ in the data folder, on this device only'**
  String get sidePanelNeedsLogNote;

  /// No description provided for @sidePanelTermHistory.
  ///
  /// In en, this message translates to:
  /// **'Keep terminal history'**
  String get sidePanelTermHistory;

  /// No description provided for @sidePanelTermHistoryNote.
  ///
  /// In en, this message translates to:
  /// **'Terminals on this computer: what you said, and the screen each time a program stopped. Kept on this computer only'**
  String get sidePanelTermHistoryNote;

  /// 本机输入法的切换；「写作版」就是写作面板
  ///
  /// In en, this message translates to:
  /// **'Switch to Chinese input when the writing panel opens, and back to English on the screen'**
  String get sidePanelImeIntent;

  /// No description provided for @sidePanelRime.
  ///
  /// In en, this message translates to:
  /// **'Use the built-in input method with a physical keyboard'**
  String get sidePanelRime;

  /// 雾凇拼音是开源项目 rime-ice 的名字
  ///
  /// In en, this message translates to:
  /// **'Rime Ice pinyin; suggestions show on the line under the text'**
  String get sidePanelRimeNote;

  /// 设置页的名字，和「常用语▾」菜单同一个词
  ///
  /// In en, this message translates to:
  /// **'Phrases'**
  String get sidePanelPhrases;

  /// No description provided for @sidePanelPhraseCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 phrase} other{{count} phrases}}'**
  String sidePanelPhraseCount(int count);

  /// 常用语那一行：常用语栏关着
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get sidePanelOff;

  /// 设置页的名字，和「命令▾」菜单同一个词
  ///
  /// In en, this message translates to:
  /// **'Commands'**
  String get sidePanelCommands;

  /// No description provided for @sidePanelCmdCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 command} other{{count} commands}}'**
  String sidePanelCmdCount(int count);

  /// No description provided for @sidePanelKeyboardLayout.
  ///
  /// In en, this message translates to:
  /// **'Keyboard layout'**
  String get sidePanelKeyboardLayout;

  /// No description provided for @sidePanelComponents.
  ///
  /// In en, this message translates to:
  /// **'Components'**
  String get sidePanelComponents;

  /// 豆包是一款输入法（专名，英文 Doubao）
  ///
  /// In en, this message translates to:
  /// **'Send Doubao dictation straight to the remote computer'**
  String get sidePanelDictationDirect;

  /// 「直接回车且隐藏」是别处界面上的名字，译法要和那里一致
  ///
  /// In en, this message translates to:
  /// **'Talk with the Doubao keyboard while you watch the remote screen, and the text goes straight over. Return works as “Return and hide”'**
  String get sidePanelDictationDirectNote;

  /// No description provided for @sidePanelBuiltinVoice.
  ///
  /// In en, this message translates to:
  /// **'Built-in voice input'**
  String get sidePanelBuiltinVoice;

  /// 「按住说话」是界面上的名字
  ///
  /// In en, this message translates to:
  /// **'This computer has a voice input method, so this is off at first. Turn it on for “Hold to talk” and the voice shortcut'**
  String get sidePanelBuiltinVoiceNoteIme;

  /// No description provided for @sidePanelBuiltinVoiceNote.
  ///
  /// In en, this message translates to:
  /// **'“Hold to talk” and the voice shortcut'**
  String get sidePanelBuiltinVoiceNote;

  /// No description provided for @sidePanelVoiceAiTidy.
  ///
  /// In en, this message translates to:
  /// **'Let AI tidy long dictation first'**
  String get sidePanelVoiceAiTidy;

  /// 「LLM 接入点」是设置里另一行的名字
  ///
  /// In en, this message translates to:
  /// **'Over 10 characters, it goes through your LLM endpoint before it’s sent'**
  String get sidePanelVoiceAiTidyNote;

  /// 『对人』『提示词』是整理气泡上用途的名字，译法要和那里一致
  ///
  /// In en, this message translates to:
  /// **'Messages to chat apps are tidied “For people” (your tone kept, no bullet points); everything else “As a prompt”. Tap the purpose on the tidy bubble to change it'**
  String get sidePanelVoiceTidyModeNote;

  /// 按钮
  ///
  /// In en, this message translates to:
  /// **'Restore default'**
  String get sidePanelResetDefault;

  /// No description provided for @sidePanelVoiceAiThink.
  ///
  /// In en, this message translates to:
  /// **'Let AI think before it tidies'**
  String get sidePanelVoiceAiThink;

  /// No description provided for @sidePanelVoiceAiThinkNote.
  ///
  /// In en, this message translates to:
  /// **'Better with new terms; text shows up 1–2 s later'**
  String get sidePanelVoiceAiThinkNote;

  /// 术语表 #51：「全局设置 › 放行」
  ///
  /// In en, this message translates to:
  /// **'Auto-approve'**
  String get sidePanelTrust;

  /// No description provided for @sidePanelLicenses.
  ///
  /// In en, this message translates to:
  /// **'Open source licenses'**
  String get sidePanelLicenses;

  /// No description provided for @sidePanelVoiceHotkey.
  ///
  /// In en, this message translates to:
  /// **'Voice shortcut'**
  String get sidePanelVoiceHotkey;

  /// No description provided for @sidePanelPressHotkey.
  ///
  /// In en, this message translates to:
  /// **'Press the shortcut… (Esc to cancel)'**
  String get sidePanelPressHotkey;

  /// 按钮：重新录一个快捷键
  ///
  /// In en, this message translates to:
  /// **'Change'**
  String get sidePanelChange;

  /// 按钮：不要语音快捷键
  ///
  /// In en, this message translates to:
  /// **'Turn off'**
  String get sidePanelTurnOff;

  /// No description provided for @sidePanelLinuxVoiceNote.
  ///
  /// In en, this message translates to:
  /// **'Recognized on this device · about a 142 MB model downloads the first time'**
  String get sidePanelLinuxVoiceNote;

  /// No description provided for @sidePanelKeyNotAllowed.
  ///
  /// In en, this message translates to:
  /// **'That key can’t be used'**
  String get sidePanelKeyNotAllowed;

  /// No description provided for @sidePanelSameAsVoiceHotkey.
  ///
  /// In en, this message translates to:
  /// **'The voice shortcut already uses it'**
  String get sidePanelSameAsVoiceHotkey;

  /// No description provided for @sidePanelComposerHotkey.
  ///
  /// In en, this message translates to:
  /// **'Writing panel shortcut'**
  String get sidePanelComposerHotkey;

  /// No description provided for @sidePanelComposerHotkeyNote.
  ///
  /// In en, this message translates to:
  /// **'Opens the writing panel, and moves the cursor between the panel and the screen'**
  String get sidePanelComposerHotkeyNote;

  /// 「全局设置」里的一行：改字时网关学到的词
  ///
  /// In en, this message translates to:
  /// **'Words learned from your voice'**
  String get voiceLearnedTitle;

  /// No description provided for @voiceLearnedNone.
  ///
  /// In en, this message translates to:
  /// **'None yet'**
  String get voiceLearnedNone;

  /// 「语音识别」那一行右边：现在用哪个引擎
  ///
  /// In en, this message translates to:
  /// **'X-ASR offline'**
  String get voiceEngineXasr;

  /// No description provided for @voiceEngineWx.
  ///
  /// In en, this message translates to:
  /// **'WeChat offline'**
  String get voiceEngineWx;

  /// No description provided for @voiceEngineSystem.
  ///
  /// In en, this message translates to:
  /// **'System'**
  String get voiceEngineSystem;

  /// No description provided for @voiceEngineWhisper.
  ///
  /// In en, this message translates to:
  /// **'Whisper on device'**
  String get voiceEngineWhisper;

  /// No description provided for @voiceEngineUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Not available'**
  String get voiceEngineUnavailable;

  /// 填进下面各句的 {model}
  ///
  /// In en, this message translates to:
  /// **'Whisper model'**
  String get voiceEngineModelWhisper;

  /// No description provided for @voiceEngineModelXasr.
  ///
  /// In en, this message translates to:
  /// **'X-ASR model'**
  String get voiceEngineModelXasr;

  /// No description provided for @voiceEngineModelWx.
  ///
  /// In en, this message translates to:
  /// **'WeChat model'**
  String get voiceEngineModelWx;

  /// 接在模型名后面；英文前面带一个空格
  ///
  /// In en, this message translates to:
  /// **' (about {mb} MB)'**
  String voiceEngineSize(String mb);

  /// No description provided for @voiceEngineReady.
  ///
  /// In en, this message translates to:
  /// **'{model} is ready'**
  String voiceEngineReady(String model);

  /// {size} 是 voiceEngineSize 或空
  ///
  /// In en, this message translates to:
  /// **'You can download the X-ASR offline model{size}. Speech is recognized on this device, and recordings aren’t uploaded'**
  String voiceEngineXasrMissing(String size);

  /// No description provided for @voiceEngineWhisperMissing.
  ///
  /// In en, this message translates to:
  /// **'{model} isn’t downloaded{size}. It also downloads the first time you hold to talk'**
  String voiceEngineWhisperMissing(String model, String size);

  /// No description provided for @voiceEngineWxMissing.
  ///
  /// In en, this message translates to:
  /// **'{model} isn’t downloaded{size}. Once it is, rApp switches to WeChat offline recognition'**
  String voiceEngineWxMissing(String model, String size);

  /// 下载进度的括号；英文前面带一个空格
  ///
  /// In en, this message translates to:
  /// **' ({received} / {total} MB)'**
  String voiceEngineProgressOf(String received, String total);

  /// {of} 是 voiceEngineProgressOf 或空
  ///
  /// In en, this message translates to:
  /// **'Downloading {model} {pct}%{of}'**
  String voiceEngineDownloading(String model, int pct, String of);

  /// No description provided for @voiceEngineUnpacking.
  ///
  /// In en, this message translates to:
  /// **'{model} downloaded, unpacking'**
  String voiceEngineUnpacking(String model);

  /// No description provided for @voiceEngineLoading.
  ///
  /// In en, this message translates to:
  /// **'Loading {model}'**
  String voiceEngineLoading(String model);

  /// No description provided for @voiceEngineUnsupported.
  ///
  /// In en, this message translates to:
  /// **'This device can’t run {model}'**
  String voiceEngineUnsupported(String model);

  /// No description provided for @voiceEngineDiskShortSize.
  ///
  /// In en, this message translates to:
  /// **'Not enough space. {model} needs about {mb} MB'**
  String voiceEngineDiskShortSize(String model, String mb);

  /// No description provided for @voiceEngineDiskShort.
  ///
  /// In en, this message translates to:
  /// **'Not enough space to download {model}'**
  String voiceEngineDiskShort(String model);

  /// 「重试」是旁边按钮的名字（voiceEngineRetry）
  ///
  /// In en, this message translates to:
  /// **'{model} didn’t load. Tap Retry to download it again'**
  String voiceEngineFailedLoad(String model);

  /// No description provided for @voiceEngineFailedWifi.
  ///
  /// In en, this message translates to:
  /// **'{model} downloads only on Wi-Fi. Connect to Wi-Fi, then tap Retry'**
  String voiceEngineFailedWifi(String model);

  /// No description provided for @voiceEngineFailedNetwork.
  ///
  /// In en, this message translates to:
  /// **'{model} didn’t download: no network'**
  String voiceEngineFailedNetwork(String model);

  /// No description provided for @voiceEngineFailedStopped.
  ///
  /// In en, this message translates to:
  /// **'{model} didn’t finish downloading. Tap Retry to go on'**
  String voiceEngineFailedStopped(String model);

  /// No description provided for @voiceEngineFailedCheck.
  ///
  /// In en, this message translates to:
  /// **'{model} didn’t download: the file is incomplete'**
  String voiceEngineFailedCheck(String model);

  /// No description provided for @voiceEngineFailedUnpack.
  ///
  /// In en, this message translates to:
  /// **'{model} didn’t download: it couldn’t be unpacked'**
  String voiceEngineFailedUnpack(String model);

  /// No description provided for @voiceEngineFailedDisk.
  ///
  /// In en, this message translates to:
  /// **'{model} didn’t download: not enough space to save it'**
  String voiceEngineFailedDisk(String model);

  /// No description provided for @voiceEngineFailed.
  ///
  /// In en, this message translates to:
  /// **'{model} didn’t download'**
  String voiceEngineFailed(String model);

  /// 「语音突显」是 Apple 系统麦克风模式的名字（英文 Voice Isolation，日文 声を分離），照系统的叫法
  ///
  /// In en, this message translates to:
  /// **'“Voice Isolation” is on. It turns down the voices around you'**
  String get voiceEngineIsolationOn;

  /// No description provided for @voiceEngineIsolationHint.
  ///
  /// In en, this message translates to:
  /// **'People talking nearby? Pick “Voice Isolation” in Mic Mode'**
  String get voiceEngineIsolationHint;

  /// No description provided for @voiceEngineDownloadTitle.
  ///
  /// In en, this message translates to:
  /// **'Download the offline speech model?'**
  String get voiceEngineDownloadTitle;

  /// X-ASR 模型第一次下载前的说明；项目名、许可证名、网址不译
  ///
  /// In en, this message translates to:
  /// **'The X-ASR speech model for Chinese and English, about {mb} MB. Once downloaded, speech is recognized on this device, and recordings aren’t uploaded.\n\nThe model is made by the X-ASR project and converted by the sherpa-onnx project, used under the Apache-2.0 license. It isn’t part of the rApp installer.\n\nrapphub.com sends you to GitHub or ModelScope depending on your region, and checks afterwards that the file is the original.'**
  String voiceEngineDownloadBody(String mb);

  /// 只在 iPhone、iPad 上接在上一段后面
  ///
  /// In en, this message translates to:
  /// **'You can lock the screen or switch to another app, and the download keeps going. Come back to rApp to unpack it.'**
  String get voiceEngineDownloadIos;

  /// 按钮
  ///
  /// In en, this message translates to:
  /// **'Download'**
  String get voiceEngineDownload;

  /// 按钮
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get voiceEngineRetry;

  /// 按钮
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get voiceEngineDelete;

  /// No description provided for @voiceEngineDeleteTitle.
  ///
  /// In en, this message translates to:
  /// **'Delete the offline speech model?'**
  String get voiceEngineDeleteTitle;

  /// No description provided for @voiceEngineDeleteBody.
  ///
  /// In en, this message translates to:
  /// **'System recognition is used after that. To use the model again, you’ll download it again.'**
  String get voiceEngineDeleteBody;

  /// 按钮；Apple 系统里的名字（英文 Mic Mode，日文 マイクモード）
  ///
  /// In en, this message translates to:
  /// **'Mic Mode'**
  String get voiceEngineMicMode;

  /// 术语表 #43
  ///
  /// In en, this message translates to:
  /// **'Speech recognition'**
  String get voiceEngineTitle;

  /// 安卓上没有中文识别器时
  ///
  /// In en, this message translates to:
  /// **'This device has no Chinese speech recognition'**
  String get voiceEngineNone;

  /// 桌面卡片上的开关：远程电脑一直亮着、不锁屏
  ///
  /// In en, this message translates to:
  /// **'Don’t lock'**
  String get noLockLabel;

  /// 长按开关时的说明
  ///
  /// In en, this message translates to:
  /// **'When no one is connected, the screen turns off and locks as System Settings say'**
  String get noLockOffHint;

  /// No description provided for @noLockHeld.
  ///
  /// In en, this message translates to:
  /// **'Stays awake and won’t lock on its own'**
  String get noLockHeld;

  /// No description provided for @noLockLid.
  ///
  /// In en, this message translates to:
  /// **'Closing the laptop lid still puts it to sleep'**
  String get noLockLid;

  /// No description provided for @noLockRetrying.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t keep it awake. Trying again'**
  String get noLockRetrying;

  /// No description provided for @noLockNotSupported.
  ///
  /// In en, this message translates to:
  /// **'This device’s setting can’t be changed'**
  String get noLockNotSupported;

  /// 公共服务连不上的横条里的按钮
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get serviceBarRetry;

  /// {service} 是服务名（中继、中心服务…）
  ///
  /// In en, this message translates to:
  /// **'Can’t reach {service}. Tap to see more'**
  String serviceBarMarkTip(String service);

  /// 菜单栏菜单第一行；{services} 是用 serviceBarListSeparator 连起来的服务名
  ///
  /// In en, this message translates to:
  /// **'⚠ Can’t reach {services}'**
  String serviceBarTrayLine(String services);

  /// 把几个服务名连起来的分隔符；英文是逗号加空格
  ///
  /// In en, this message translates to:
  /// **', '**
  String get serviceBarListSeparator;

  /// 只有这台电脑往外连中继失败时，中继横条上的说明
  ///
  /// In en, this message translates to:
  /// **'Port forwarding and reading other devices’ ports don’t work for now. Remote desktop and terminals work as usual'**
  String get serviceFeedRelayOutEffect;

  /// 网络强弱
  ///
  /// In en, this message translates to:
  /// **'Strong'**
  String get netMarkerStrong;

  /// No description provided for @netMarkerOk.
  ///
  /// In en, this message translates to:
  /// **'Fair'**
  String get netMarkerOk;

  /// No description provided for @netMarkerWeak.
  ///
  /// In en, this message translates to:
  /// **'Weak'**
  String get netMarkerWeak;

  /// No description provided for @netMarkerDown.
  ///
  /// In en, this message translates to:
  /// **'Disconnected'**
  String get netMarkerDown;

  /// 流量菜单顶上那行的开头，后面用 · 接强弱、延迟、丢包
  ///
  /// In en, this message translates to:
  /// **'This device’s network'**
  String get netMarkerThisNetwork;

  /// 到中继的往返时间
  ///
  /// In en, this message translates to:
  /// **'Relay {ms}ms'**
  String netMarkerRelay(int ms);

  /// No description provided for @netMarkerLoss.
  ///
  /// In en, this message translates to:
  /// **'Packet loss {percent}%'**
  String netMarkerLoss(int percent);

  /// {route} 是「局域网」「直连」这类线路名
  ///
  /// In en, this message translates to:
  /// **'This session goes over {route}, not through the relay'**
  String netMarkerNotRelayed(String route);

  /// 断线条上的按钮：不再自动重连
  ///
  /// In en, this message translates to:
  /// **'Stop'**
  String get offlineBarStop;

  /// 断线条上的按钮
  ///
  /// In en, this message translates to:
  /// **'Reconnect'**
  String get offlineBarReconnect;

  /// 顶栏按钮提示：打开侧栏
  ///
  /// In en, this message translates to:
  /// **'Panel'**
  String get topBarPanel;

  /// 顶栏按钮提示
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get topBarBack;

  /// 顶栏按钮提示
  ///
  /// In en, this message translates to:
  /// **'Forward'**
  String get topBarForward;

  /// iPad 顶栏按钮提示：换成手机的界面
  ///
  /// In en, this message translates to:
  /// **'Phone layout'**
  String get topBarPhoneLayout;

  /// No description provided for @topBarExitFullscreen.
  ///
  /// In en, this message translates to:
  /// **'Exit full screen'**
  String get topBarExitFullscreen;

  /// No description provided for @topBarEnterFullscreen.
  ///
  /// In en, this message translates to:
  /// **'Full screen'**
  String get topBarEnterFullscreen;

  /// No description provided for @topBarDetachInLayout.
  ///
  /// In en, this message translates to:
  /// **'Can’t detach while it’s in a layout'**
  String get topBarDetachInLayout;

  /// No description provided for @topBarNoSession.
  ///
  /// In en, this message translates to:
  /// **'No session selected'**
  String get topBarNoSession;

  /// 术语表 #17
  ///
  /// In en, this message translates to:
  /// **'Overview'**
  String get topBarOverview;

  /// 读屏用：会话名、状态、下面那行
  ///
  /// In en, this message translates to:
  /// **'{title}, {status}, {sub}'**
  String topBarSessionLabel(String title, String status, String sub);

  /// 对话框标题，也是确定按钮
  ///
  /// In en, this message translates to:
  /// **'Enter system password'**
  String get unlockTitle;

  /// 远程电脑 = 被控端（术语表 #3）
  ///
  /// In en, this message translates to:
  /// **'Enter the system password of the remote computer {name}'**
  String unlockPrompt(String name);

  /// Windows 被控端
  ///
  /// In en, this message translates to:
  /// **'Password or PIN'**
  String get unlockPasswordOrPin;

  /// No description provided for @unlockSystemPassword.
  ///
  /// In en, this message translates to:
  /// **'System password'**
  String get unlockSystemPassword;

  /// No description provided for @unlockRememberThisRun.
  ///
  /// In en, this message translates to:
  /// **'Remember password until rApp quits'**
  String get unlockRememberThisRun;

  /// No description provided for @unlockRemember.
  ///
  /// In en, this message translates to:
  /// **'Remember password'**
  String get unlockRemember;

  /// No description provided for @unlockAutoEnter.
  ///
  /// In en, this message translates to:
  /// **'Enter it automatically when connected'**
  String get unlockAutoEnter;

  /// 按钮：删掉记住的密码
  ///
  /// In en, this message translates to:
  /// **'Forget password'**
  String get unlockForget;

  /// {store} 是系统存密码的地方（钥匙串等）
  ///
  /// In en, this message translates to:
  /// **'Couldn’t read {store}. You can type the password'**
  String unlockReadFailed(String store);

  /// No description provided for @unlockForgetFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t delete the password from {store}. Try again'**
  String unlockForgetFailed(String store);

  /// No description provided for @unlockTooLong.
  ///
  /// In en, this message translates to:
  /// **'Password is too long (1024 bytes at most)'**
  String get unlockTooLong;

  /// 设备密码（术语表 #8），不是开机密码
  ///
  /// In en, this message translates to:
  /// **'Enter the password for {device}'**
  String passwordTitle(String device);

  /// No description provided for @passwordLabel.
  ///
  /// In en, this message translates to:
  /// **'Password'**
  String get passwordLabel;

  /// 按钮
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get passwordOk;

  /// 术语表 #12
  ///
  /// In en, this message translates to:
  /// **'Center service'**
  String get stateServiceLabel;

  /// 填进下面句子的 {where}；英文小写
  ///
  /// In en, this message translates to:
  /// **'this device'**
  String get stateServiceThisDevice;

  /// No description provided for @stateServiceSecondTitle.
  ///
  /// In en, this message translates to:
  /// **'There’s already a center service'**
  String get stateServiceSecondTitle;

  /// {where} 是设备名或 stateServiceThisDevice
  ///
  /// In en, this message translates to:
  /// **'A center service is already on at {where}. With a second one, devices may connect to different ones, and settings and sync won’t match.\n\nOne is usually enough.'**
  String stateServiceSecondBody(String where);

  /// 按钮
  ///
  /// In en, this message translates to:
  /// **'Turn on anyway'**
  String get stateServiceTurnOnAnyway;

  /// No description provided for @stateServiceOnFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t turn it on: {error}'**
  String stateServiceOnFailed(String error);

  /// No description provided for @stateServiceOffFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn’t turn it off: {error}'**
  String stateServiceOffFailed(String error);

  /// No description provided for @stateServiceRunning.
  ///
  /// In en, this message translates to:
  /// **'Running on port {port}'**
  String stateServiceRunning(String port);

  /// No description provided for @stateServiceStarting.
  ///
  /// In en, this message translates to:
  /// **'Starting'**
  String get stateServiceStarting;

  /// No description provided for @stateServiceElsewhere.
  ///
  /// In en, this message translates to:
  /// **'One is already on at {where}'**
  String stateServiceElsewhere(String where);

  /// 扫码页相机下面那行
  ///
  /// In en, this message translates to:
  /// **'Point at the QR code in rApp on your computer'**
  String get qrScanHint;

  /// 连接串：术语表 #6
  ///
  /// In en, this message translates to:
  /// **'rApp can’t use the camera. Turn it on in Settings. Or paste a connect string, or type the ID and password'**
  String get qrScanCameraDenied;

  /// No description provided for @qrScanNoCamera.
  ///
  /// In en, this message translates to:
  /// **'The camera won’t open. Paste a connect string, or type the ID and password'**
  String get qrScanNoCamera;

  /// 列表底部折起来的一行：当前范围外还有几项
  ///
  /// In en, this message translates to:
  /// **'Others {count}'**
  String otherFoldCount(int count);

  /// 等待卡片上已经等了多久
  ///
  /// In en, this message translates to:
  /// **'{seconds, plural, =1{1 second} other{{seconds} seconds}}'**
  String waitCardSeconds(int seconds);

  /// 等待卡片（Paper 主题按分钟显示）
  ///
  /// In en, this message translates to:
  /// **'Under a minute'**
  String get waitCardUnderMinute;

  /// No description provided for @waitCardMinutes.
  ///
  /// In en, this message translates to:
  /// **'{minutes, plural, =1{1 minute} other{{minutes} minutes}}'**
  String waitCardMinutes(int minutes);

  /// 等待卡片按钮：排队的几个一起取消
  ///
  /// In en, this message translates to:
  /// **'Cancel all {count}'**
  String waitCardCancelCount(int count);

  /// No description provided for @waitsCancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get waitsCancelled;

  /// 等待卡片：同一种事还有几个在排队
  ///
  /// In en, this message translates to:
  /// **'{count} more in line'**
  String waitsQueued(int count);

  /// 等待卡片：别的事还有几件在等
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 other thing waiting} other{{count} other things waiting}}'**
  String waitsOthers(int count);

  /// rapp 确认卡片：命令在哪个目录跑
  ///
  /// In en, this message translates to:
  /// **'Folder: {path}'**
  String cardFolder(String path);

  /// rapp 确认卡片：这条命令命中「永远要问」的规则。要和手机那边 reply_model 的「永远要问」+「：」拼出来的一样（needs_you 用它去重）
  ///
  /// In en, this message translates to:
  /// **'Always ask: {rule}'**
  String cardAlwaysAsk(String rule);

  /// rapp 确认卡片：命令属于哪几类
  ///
  /// In en, this message translates to:
  /// **'Kind: {kinds}'**
  String cardKinds(String kinds);

  /// 几个种类之间的分隔符
  ///
  /// In en, this message translates to:
  /// **', '**
  String get cardKindSeparator;

  /// 种类里认不出的那一类
  ///
  /// In en, this message translates to:
  /// **'unrecognized command'**
  String get cardUnknownCommand;

  /// 谁（Host 或终端名）给出的理由
  ///
  /// In en, this message translates to:
  /// **'{who} says: {note}'**
  String cardSays(String who, String note);

  /// 同上，带引号；note 超过 120 字已截断
  ///
  /// In en, this message translates to:
  /// **'{who} says: “{note}”'**
  String cardSaysQuoted(String who, String note);

  /// No description provided for @cardNoReason.
  ///
  /// In en, this message translates to:
  /// **'{who} didn’t say why'**
  String cardNoReason(String who);

  /// 别人对这个问题留的意见
  ///
  /// In en, this message translates to:
  /// **'{who}’s view: {text}'**
  String cardOpinion(String who, String text);

  /// rapp 是命令名，不译
  ///
  /// In en, this message translates to:
  /// **'rapp asks: {question}'**
  String cardRappAsks(String question);

  /// 卡片上的标记（术语表 52）
  ///
  /// In en, this message translates to:
  /// **'External risk'**
  String get riskWord;

  /// Host 这一轮在处理带外部风险标记送来的话
  ///
  /// In en, this message translates to:
  /// **'Handling outside messages'**
  String get riskRoundWord;

  /// 会话顶上的横条，标记后面那句话
  ///
  /// In en, this message translates to:
  /// **'Programs here can only message the Host. Other rapp commands are blocked.'**
  String get riskCardLine;

  /// No description provided for @riskRoundLine.
  ///
  /// In en, this message translates to:
  /// **'This round, opening a terminal or sending to one needs your OK'**
  String get riskRoundLine;

  /// 读屏念的：标记，后面那句话
  ///
  /// In en, this message translates to:
  /// **'{mark}, {line}'**
  String riskBarLabel(String mark, String line);

  /// No description provided for @riskOffQuestion.
  ///
  /// In en, this message translates to:
  /// **'Remove external risk?\nPrograms in this terminal will be able to use rapp commands again.'**
  String get riskOffQuestion;

  /// 卡片菜单项，也是确认框的确认按钮
  ///
  /// In en, this message translates to:
  /// **'Remove external risk'**
  String get riskOff;

  /// 卡片菜单项
  ///
  /// In en, this message translates to:
  /// **'Mark as external risk'**
  String get riskOn;

  /// 取消外部风险的确认框里，不取消
  ///
  /// In en, this message translates to:
  /// **'Keep'**
  String get riskKeep;

  /// 刚加了窗口规则的提示条按钮
  ///
  /// In en, this message translates to:
  /// **'Undo'**
  String get ruleSnackUndo;

  /// No description provided for @starRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove star'**
  String get starRemove;

  /// No description provided for @starAdd.
  ///
  /// In en, this message translates to:
  /// **'Star'**
  String get starAdd;

  /// 读屏念的：页签上的 ×
  ///
  /// In en, this message translates to:
  /// **'Close {label}'**
  String tabChipClose(String label);

  /// 模型标记前面的一个字：这个模型贵。只能一个字符宽
  ///
  /// In en, this message translates to:
  /// **'\$'**
  String get modelMarkPricey;

  /// No description provided for @stageCopyCommand.
  ///
  /// In en, this message translates to:
  /// **'Copy command'**
  String get stageCopyCommand;

  /// No description provided for @stageHandleOnDesktop.
  ///
  /// In en, this message translates to:
  /// **'Handle it in the desktop session'**
  String get stageHandleOnDesktop;

  /// 被控端提示条：把挡住画面的那个东西关掉
  ///
  /// In en, this message translates to:
  /// **'Close it'**
  String get stageDismissIt;

  /// No description provided for @stageOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get stageOpen;

  /// No description provided for @stageCloseNotice.
  ///
  /// In en, this message translates to:
  /// **'Close notice'**
  String get stageCloseNotice;

  /// 读屏念的：顶栏「需要你」按钮，没有事
  ///
  /// In en, this message translates to:
  /// **'Needs you: nothing'**
  String get needsYouCountNone;

  /// 读屏念的：顶栏「需要你」按钮，有几件
  ///
  /// In en, this message translates to:
  /// **'Needs you: {count, plural, =1{1 item} other{{count} items}}'**
  String needsYouCount(int count);

  /// 「需要你」列表底部折起来的一行
  ///
  /// In en, this message translates to:
  /// **'Ignored {count}'**
  String needsYouIgnoredCount(int count);

  /// No description provided for @needsYouNothing.
  ///
  /// In en, this message translates to:
  /// **'Nothing needs you right now'**
  String get needsYouNothing;

  /// 读屏念的：点这一行会去哪
  ///
  /// In en, this message translates to:
  /// **'Show this device'**
  String get needsYouShowDevice;

  /// No description provided for @needsYouOpenComponents.
  ///
  /// In en, this message translates to:
  /// **'Open this device’s components'**
  String get needsYouOpenComponents;

  /// No description provided for @needsYouSeeOverview.
  ///
  /// In en, this message translates to:
  /// **'See it on Overview'**
  String get needsYouSeeOverview;

  /// No description provided for @needsYouOpenHostSettings.
  ///
  /// In en, this message translates to:
  /// **'Open Host settings'**
  String get needsYouOpenHostSettings;

  /// No description provided for @needsYouChangePassword.
  ///
  /// In en, this message translates to:
  /// **'Change password'**
  String get needsYouChangePassword;

  /// No description provided for @needsYouGoToSession.
  ///
  /// In en, this message translates to:
  /// **'Go to this session'**
  String get needsYouGoToSession;

  /// 读屏念的：这一行的话，再加点了去哪（或为什么灰着）
  ///
  /// In en, this message translates to:
  /// **'{text}, {where}'**
  String needsYouRowLabel(String text, String where);

  /// No description provided for @needsYouShowOriginal.
  ///
  /// In en, this message translates to:
  /// **'Show original'**
  String get needsYouShowOriginal;

  /// 建议设置 Host 的那一行，不要
  ///
  /// In en, this message translates to:
  /// **'No thanks'**
  String get needsYouNoThanks;

  /// 等批准的定时任务（命令），不批
  ///
  /// In en, this message translates to:
  /// **'Decline'**
  String get needsYouReject;

  /// No description provided for @needsYouTakeLook.
  ///
  /// In en, this message translates to:
  /// **'Take a look'**
  String get needsYouTakeLook;

  /// 打开那个终端
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get needsYouOpen;

  /// No description provided for @needsYouLook.
  ///
  /// In en, this message translates to:
  /// **'Look'**
  String get needsYouLook;

  /// 常驻终端被设备停了，手动再开
  ///
  /// In en, this message translates to:
  /// **'Reopen'**
  String get needsYouReopen;

  /// 查看那台设备
  ///
  /// In en, this message translates to:
  /// **'View'**
  String get needsYouView;

  /// 术语表 80
  ///
  /// In en, this message translates to:
  /// **'Find the cause'**
  String get needsYouFindCause;

  /// 按了允许以后按钮那里显示的字
  ///
  /// In en, this message translates to:
  /// **'Allowed'**
  String get needsYouAllowed;

  /// 会一直生效的允许（不是只这一次）
  ///
  /// In en, this message translates to:
  /// **'Allow'**
  String get needsYouAllow;

  /// No description provided for @needsYouDenied.
  ///
  /// In en, this message translates to:
  /// **'Denied'**
  String get needsYouDenied;

  /// 每行最右边的 ×
  ///
  /// In en, this message translates to:
  /// **'Ignore'**
  String get needsYouIgnore;

  /// No description provided for @needsYouMuted.
  ///
  /// In en, this message translates to:
  /// **'This kind is muted'**
  String get needsYouMuted;

  /// No description provided for @needsYouMute.
  ///
  /// In en, this message translates to:
  /// **'Don’t remind me of this kind'**
  String get needsYouMute;

  /// 把忽略的那一条放回「需要你」
  ///
  /// In en, this message translates to:
  /// **'Restore'**
  String get needsYouRestore;

  /// 警告一行：哪类警告，为什么
  ///
  /// In en, this message translates to:
  /// **'{word}: {why}'**
  String needsYouRiskLine(String word, String why);

  /// 全景只看某一类时的那一类；会拼进「只看…」「现在没有…的会话」
  ///
  /// In en, this message translates to:
  /// **'waiting or disconnected'**
  String get ovModelFilterWaiting;

  /// No description provided for @ovModelFilterBusy.
  ///
  /// In en, this message translates to:
  /// **'busy'**
  String get ovModelFilterBusy;

  /// No description provided for @ovModelFilterStreaming.
  ///
  /// In en, this message translates to:
  /// **'streaming'**
  String get ovModelFilterStreaming;

  /// 设备灯旁边的字
  ///
  /// In en, this message translates to:
  /// **'Can’t reach the relay'**
  String get ovModelRelayCut;

  /// 设备列表里设备名旁边的字：这台在中继上被吊销了
  ///
  /// In en, this message translates to:
  /// **'Revoked'**
  String get ovModelRevoked;

  /// 在全景里收起的设备：没去连它
  ///
  /// In en, this message translates to:
  /// **'Not connected'**
  String get ovModelFolded;

  /// 术语表 2
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get ovModelThisDevice;

  /// No description provided for @ovModelOnline.
  ///
  /// In en, this message translates to:
  /// **'Online'**
  String get ovModelOnline;

  /// No description provided for @ovModelThisDeviceOnline.
  ///
  /// In en, this message translates to:
  /// **'This device · Online'**
  String get ovModelThisDeviceOnline;

  /// No description provided for @ovModelConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting'**
  String get ovModelConnecting;

  /// 术语表 15
  ///
  /// In en, this message translates to:
  /// **'Offline'**
  String get ovModelOffline;

  /// 一个应用开了几个窗口（2 个起才显示）
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 window} other{{count} windows}}'**
  String ovModelWindows(int count);

  /// 不在任何项目里的会话合起来叫自由区
  ///
  /// In en, this message translates to:
  /// **'Free zone'**
  String get overviewFreeZone;

  /// No description provided for @overviewOtherProjects.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 other project} other{{count} other projects}}'**
  String overviewOtherProjects(int count);

  /// 术语表 46
  ///
  /// In en, this message translates to:
  /// **'Canvas'**
  String get overviewCanvas;

  /// No description provided for @overviewSessions.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 session} other{{count} sessions}}'**
  String overviewSessions(int count);

  /// 全景计数行的一块：等你回答的会话
  ///
  /// In en, this message translates to:
  /// **'Waiting on you'**
  String get overviewWaiting;

  /// No description provided for @overviewDisconnected.
  ///
  /// In en, this message translates to:
  /// **'{count} disconnected'**
  String overviewDisconnected(int count);

  /// No description provided for @overviewBusyIdle.
  ///
  /// In en, this message translates to:
  /// **'Busy/Idle'**
  String get overviewBusyIdle;

  /// No description provided for @overviewConnecting.
  ///
  /// In en, this message translates to:
  /// **'{count} connecting'**
  String overviewConnecting(int count);

  /// No description provided for @overviewDevicesBusyOnline.
  ///
  /// In en, this message translates to:
  /// **'Devices busy/online'**
  String get overviewDevicesBusyOnline;

  /// No description provided for @overviewDeviceTotal.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 device} other{{count} devices}} in all'**
  String overviewDeviceTotal(int count);

  /// 设备还剩多少余力（数字或 —）
  ///
  /// In en, this message translates to:
  /// **'Headroom {headroom}'**
  String overviewHeadroom(String headroom);

  /// 收起的设备徽章上几条警告之间的分隔符
  ///
  /// In en, this message translates to:
  /// **'; '**
  String get overviewAlertSeparator;

  /// 全景计数行的一块：今天各台 AI 干了多少活（工时/忙碌）
  ///
  /// In en, this message translates to:
  /// **'AI work today'**
  String get overviewComputeToday;

  /// No description provided for @overviewTraffic.
  ///
  /// In en, this message translates to:
  /// **'Traffic'**
  String get overviewTraffic;

  /// filter 是 ovModelFilter… 那几个词
  ///
  /// In en, this message translates to:
  /// **'Only {filter} · {count, plural, =1{1 session} other{{count} sessions}}'**
  String overviewFilterLine(String filter, int count);

  /// No description provided for @overviewFilterEmpty.
  ///
  /// In en, this message translates to:
  /// **'No {filter} sessions right now'**
  String overviewFilterEmpty(String filter);

  /// No description provided for @overviewClearFilter.
  ///
  /// In en, this message translates to:
  /// **'✕ Clear'**
  String get overviewClearFilter;

  /// 设备列里折起来的卡片
  ///
  /// In en, this message translates to:
  /// **'{count} more'**
  String overviewMoreCount(int count);

  /// 收起的本机徽章上的名字，要很短（2–4 个字母）
  ///
  /// In en, this message translates to:
  /// **'Here'**
  String get overviewThisDeviceBadge;

  /// 读屏念的：收起的设备徽章
  ///
  /// In en, this message translates to:
  /// **'Open {name}, {state}'**
  String overviewExpandLabel(String name, String state);

  /// 读屏念的：设备列名字旁边的折叠按钮
  ///
  /// In en, this message translates to:
  /// **'Collapse {name}'**
  String overviewFoldName(String name);

  /// No description provided for @overviewNoApps.
  ///
  /// In en, this message translates to:
  /// **'No apps open'**
  String get overviewNoApps;

  /// 设备列菜单
  ///
  /// In en, this message translates to:
  /// **'Reconnect'**
  String get overviewReconnect;

  /// No description provided for @overviewRename.
  ///
  /// In en, this message translates to:
  /// **'Rename…'**
  String get overviewRename;

  /// 术语表 65
  ///
  /// In en, this message translates to:
  /// **'Components…'**
  String get overviewComponents;

  /// No description provided for @overviewTermApps.
  ///
  /// In en, this message translates to:
  /// **'Terminal apps…'**
  String get overviewTermApps;

  /// 设备列菜单：把这台设备收成徽章
  ///
  /// In en, this message translates to:
  /// **'Collapse'**
  String get overviewFold;

  /// No description provided for @overviewExpand.
  ///
  /// In en, this message translates to:
  /// **'Expand'**
  String get overviewExpand;

  /// 设备菜单里 Host 那一行；name 是 Host 的名字
  ///
  /// In en, this message translates to:
  /// **'Wake {name}'**
  String overviewWakeHost(String name);

  /// No description provided for @overviewHostStarting.
  ///
  /// In en, this message translates to:
  /// **'{name} is starting · Start work now'**
  String overviewHostStarting(String name);

  /// No description provided for @overviewHostFailed.
  ///
  /// In en, this message translates to:
  /// **'{name} didn’t start · Open settings'**
  String overviewHostFailed(String name);

  /// 读屏念的：设备列名字旁边的 ⋯
  ///
  /// In en, this message translates to:
  /// **'{name} menu'**
  String overviewColumnMenu(String name);

  /// 读屏念的：设备列底下的「打开应用 ▾」
  ///
  /// In en, this message translates to:
  /// **'Open app, {name}'**
  String overviewOpenAppsLabel(String name);

  /// No description provided for @overviewOpenApps.
  ///
  /// In en, this message translates to:
  /// **'Open app'**
  String get overviewOpenApps;

  /// 能力目录页的标题（Host 词表 directory）
  ///
  /// In en, this message translates to:
  /// **'Directory'**
  String get whoTitle;

  /// 服务跑在哪个终端里
  ///
  /// In en, this message translates to:
  /// **'terminal “{name}”'**
  String whoRunsInTerm(String name);

  /// 服务跑在哪个 app 里
  ///
  /// In en, this message translates to:
  /// **'app “{name}”'**
  String whoRunsInApp(String name);

  /// No description provided for @whoCenterTooOld.
  ///
  /// In en, this message translates to:
  /// **'The center service is too old to have a directory. Update the computer that runs it first.'**
  String get whoCenterTooOld;

  /// No description provided for @whoNoCenter.
  ///
  /// In en, this message translates to:
  /// **'Not using a center service'**
  String get whoNoCenter;

  /// No description provided for @whoCenterUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Can’t reach the center service'**
  String get whoCenterUnreachable;

  /// No description provided for @whoLoading.
  ///
  /// In en, this message translates to:
  /// **'Reading the directory…'**
  String get whoLoading;

  /// time 是「12-19 08:30」这样的时间
  ///
  /// In en, this message translates to:
  /// **'Directory as of {time}'**
  String whoAsOf(String time);

  /// No description provided for @whoEmpty.
  ///
  /// In en, this message translates to:
  /// **'The directory is empty. No Host has written to it yet.'**
  String get whoEmpty;

  /// 没有名字的设备，device 是设备号
  ///
  /// In en, this message translates to:
  /// **'Device {device}'**
  String whoDeviceTitle(String device);

  /// No description provided for @whoNoHost.
  ///
  /// In en, this message translates to:
  /// **'No Host on this device'**
  String get whoNoHost;

  /// Host 词表 scope；scope 是 Host 写的原文
  ///
  /// In en, this message translates to:
  /// **'Scope: {scope}'**
  String whoScope(String scope);

  /// No description provided for @whoNote.
  ///
  /// In en, this message translates to:
  /// **'Note: {note}'**
  String whoNote(String note);

  /// Host 词表 duty
  ///
  /// In en, this message translates to:
  /// **'Duties: none yet'**
  String get whoDutiesNone;

  /// No description provided for @whoDuties.
  ///
  /// In en, this message translates to:
  /// **'Duties:'**
  String get whoDuties;

  /// Host 词表 service
  ///
  /// In en, this message translates to:
  /// **'Services: none yet'**
  String get whoServicesNone;

  /// No description provided for @whoServices.
  ///
  /// In en, this message translates to:
  /// **'Services:'**
  String get whoServices;

  /// 服务的状态
  ///
  /// In en, this message translates to:
  /// **'running'**
  String get whoUp;

  /// 服务的状态
  ///
  /// In en, this message translates to:
  /// **'stopped'**
  String get whoDown;

  /// 服务的状态没人核对过
  ///
  /// In en, this message translates to:
  /// **'never checked'**
  String get whoNeverChecked;

  /// state 是「在跑」「停了」
  ///
  /// In en, this message translates to:
  /// **'{state} · not checked for {hours, plural, =1{1 hour} other{{hours} hours}}'**
  String whoUncheckedHours(String state, int hours);

  /// No description provided for @whoUncheckedDays.
  ///
  /// In en, this message translates to:
  /// **'{state} · not checked for {days, plural, =1{1 day} other{{days} days}}'**
  String whoUncheckedDays(String state, int days);

  /// time 是「08:30」或「12-19 08:30」
  ///
  /// In en, this message translates to:
  /// **'{state} · checked {time}'**
  String whoCheckedAt(String state, String time);

  /// No description provided for @whoDoes.
  ///
  /// In en, this message translates to:
  /// **'What it does: {text}'**
  String whoDoes(String text);

  /// No description provided for @whoInput.
  ///
  /// In en, this message translates to:
  /// **'Give it: {text}'**
  String whoInput(String text);

  /// No description provided for @whoOutput.
  ///
  /// In en, this message translates to:
  /// **'Gives back: {text}'**
  String whoOutput(String text);

  /// No description provided for @whoAsksOwner.
  ///
  /// In en, this message translates to:
  /// **'Asks you first every time'**
  String get whoAsksOwner;

  /// 「全部打开」以后的提示；name 是项目名
  ///
  /// In en, this message translates to:
  /// **'{name}: no members'**
  String projectsNoMembers(String name);

  /// No description provided for @projectsOpening.
  ///
  /// In en, this message translates to:
  /// **'opening {count}'**
  String projectsOpening(int count);

  /// No description provided for @projectsSkippedOffline.
  ///
  /// In en, this message translates to:
  /// **'{device} is offline, skipped {count}'**
  String projectsSkippedOffline(String device, int count);

  /// 设备在全景里被折叠了
  ///
  /// In en, this message translates to:
  /// **'{device} is folded, skipped {count}'**
  String projectsSkippedFolded(String device, int count);

  /// No description provided for @projectsAllOpen.
  ///
  /// In en, this message translates to:
  /// **'all open already'**
  String get projectsAllOpen;

  /// parts 是上面几句用 projectsHintSep 连起来的
  ///
  /// In en, this message translates to:
  /// **'{name}: {parts}'**
  String projectsHint(String name, String parts);

  /// 连接「打开 N 个」「… 离线，跳过 N 个」的分隔
  ///
  /// In en, this message translates to:
  /// **'; '**
  String get projectsHintSep;

  /// No description provided for @projectsEndNone.
  ///
  /// In en, this message translates to:
  /// **'{name}: no sessions to end'**
  String projectsEndNone(String name);

  /// No description provided for @projectsEnding.
  ///
  /// In en, this message translates to:
  /// **'{name}: ending {count, plural, =1{1 session} other{{count} sessions}}'**
  String projectsEnding(String name, int count);

  /// No description provided for @projectsEndingShared.
  ///
  /// In en, this message translates to:
  /// **'{name}: ending {count, plural, =1{1 session} other{{count} sessions}}, {shared} of them also in another project'**
  String projectsEndingShared(String name, int count, int shared);

  /// 顶栏第二行：会话在好几个项目里，只写第一个
  ///
  /// In en, this message translates to:
  /// **'{name} and more'**
  String projectsAndOthers(String name);

  /// 回到项目时的提示
  ///
  /// In en, this message translates to:
  /// **'Left {minutes, plural, =1{1 minute} other{{minutes} minutes}} ago'**
  String projectsLeftMinutes(int minutes);

  /// No description provided for @projectsLeftHours.
  ///
  /// In en, this message translates to:
  /// **'Left {hours, plural, =1{1 hour} other{{hours} hours}} ago'**
  String projectsLeftHours(int hours);

  /// No description provided for @projectsLeftDays.
  ///
  /// In en, this message translates to:
  /// **'Left {days, plural, =1{1 day} other{{days} days}} ago'**
  String projectsLeftDays(int days);

  /// No description provided for @projectsCueNeeds.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 needs you} other{{count} need you}}'**
  String projectsCueNeeds(int count);

  /// No description provided for @projectsCueDisconnected.
  ///
  /// In en, this message translates to:
  /// **'{count} disconnected'**
  String projectsCueDisconnected(int count);

  /// No description provided for @projectsCueSince.
  ///
  /// In en, this message translates to:
  /// **'{time} · since then: {changes}'**
  String projectsCueSince(String time, String changes);

  /// 列举的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get projectsListSep;

  /// No description provided for @projectsTabDeleted.
  ///
  /// In en, this message translates to:
  /// **'Deleted “{name}”'**
  String projectsTabDeleted(String name);

  /// No description provided for @projectsTabUndo.
  ///
  /// In en, this message translates to:
  /// **'Undo'**
  String get projectsTabUndo;

  /// 把开着的会话存成一个项目
  ///
  /// In en, this message translates to:
  /// **'Save as project'**
  String get projectsTabSaveAsProject;

  /// No description provided for @projectsTabNewProject.
  ///
  /// In en, this message translates to:
  /// **'New project'**
  String get projectsTabNewProject;

  /// 项目里的 AI 终端至少用哪一档模型
  ///
  /// In en, this message translates to:
  /// **'Minimum model tier'**
  String get projectsTabMinTierTitle;

  /// No description provided for @projectsTabAnyTier.
  ///
  /// In en, this message translates to:
  /// **'Any'**
  String get projectsTabAnyTier;

  /// tier 是档名（顶级/强/中/轻），由 model_tier 给
  ///
  /// In en, this message translates to:
  /// **'{tier} tier'**
  String projectsTabTier(String tier);

  /// 读屏用
  ///
  /// In en, this message translates to:
  /// **'Project name {name}'**
  String projectsTabNameLabel(String name);

  /// No description provided for @projectsTabSwitch.
  ///
  /// In en, this message translates to:
  /// **'Switch to'**
  String get projectsTabSwitch;

  /// 读屏用
  ///
  /// In en, this message translates to:
  /// **'Switch to {name}'**
  String projectsTabSwitchTo(String name);

  /// No description provided for @projectsTabPin.
  ///
  /// In en, this message translates to:
  /// **'Pin'**
  String get projectsTabPin;

  /// No description provided for @projectsTabUnpin.
  ///
  /// In en, this message translates to:
  /// **'Unpin'**
  String get projectsTabUnpin;

  /// 读屏用
  ///
  /// In en, this message translates to:
  /// **'Pin {name}'**
  String projectsTabPinName(String name);

  /// 读屏用
  ///
  /// In en, this message translates to:
  /// **'Unpin {name}'**
  String projectsTabUnpinName(String name);

  /// No description provided for @projectsTabOpenAll.
  ///
  /// In en, this message translates to:
  /// **'Open all'**
  String get projectsTabOpenAll;

  /// No description provided for @projectsTabEndAll.
  ///
  /// In en, this message translates to:
  /// **'End all'**
  String get projectsTabEndAll;

  /// No description provided for @projectsTabMinTierIs.
  ///
  /// In en, this message translates to:
  /// **'At least {tier} tier…'**
  String projectsTabMinTierIs(String tier);

  /// No description provided for @projectsTabMinTierPick.
  ///
  /// In en, this message translates to:
  /// **'Minimum tier…'**
  String get projectsTabMinTierPick;

  /// No description provided for @projectsTabDeleteProject.
  ///
  /// In en, this message translates to:
  /// **'Delete project'**
  String get projectsTabDeleteProject;

  /// No description provided for @projectsTabAddApp.
  ///
  /// In en, this message translates to:
  /// **'Add app'**
  String get projectsTabAddApp;

  /// 成员的备注栏的占位字
  ///
  /// In en, this message translates to:
  /// **'Note'**
  String get projectsTabNote;

  /// 读屏用
  ///
  /// In en, this message translates to:
  /// **'Note for {name}'**
  String projectsTabNoteFor(String name);

  /// 把成员移出项目
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get projectsTabRemove;

  /// 读屏用
  ///
  /// In en, this message translates to:
  /// **'Remove {name}'**
  String projectsTabRemoveName(String name);

  /// 读屏用
  ///
  /// In en, this message translates to:
  /// **'{title}, {status}'**
  String projectsTabMemberLabel(String title, String status);

  /// 「设备」是侧栏页签名，要和那里一致；「常用」是标了 ★ 的 app
  ///
  /// In en, this message translates to:
  /// **'No apps to add. Connect a device in “Devices” first, or set a favorite.'**
  String get projectsTabNothingToAdd;

  /// No description provided for @projectPmNone.
  ///
  /// In en, this message translates to:
  /// **'No project manager yet'**
  String get projectPmNone;

  /// No description provided for @projectPmNoCenter.
  ///
  /// In en, this message translates to:
  /// **'no center service'**
  String get projectPmNoCenter;

  /// No description provided for @projectPmUnreachable.
  ///
  /// In en, this message translates to:
  /// **'can’t reach the center service'**
  String get projectPmUnreachable;

  /// No description provided for @projectPmLine.
  ///
  /// In en, this message translates to:
  /// **'Project manager: {who}'**
  String projectPmLine(String who);

  /// No description provided for @projectPmNameHere.
  ///
  /// In en, this message translates to:
  /// **'{name} (this device)'**
  String projectPmNameHere(String name);

  /// No description provided for @projectPmNoHost.
  ///
  /// In en, this message translates to:
  /// **'no Host on duty'**
  String get projectPmNoHost;

  /// No description provided for @projectPmOnline.
  ///
  /// In en, this message translates to:
  /// **'online'**
  String get projectPmOnline;

  /// No description provided for @projectPmOffline.
  ///
  /// In en, this message translates to:
  /// **'offline'**
  String get projectPmOffline;

  /// 读屏和提示里几句之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get projectPmSep;

  /// 全景项目块右上角的小按钮，宽度有限
  ///
  /// In en, this message translates to:
  /// **'Set project manager'**
  String get projectPmSet;

  /// No description provided for @projectPmTitle.
  ///
  /// In en, this message translates to:
  /// **'Project manager'**
  String get projectPmTitle;

  /// No description provided for @projectPmDialogTitle.
  ///
  /// In en, this message translates to:
  /// **'Project manager for {project}'**
  String projectPmDialogTitle(String project);

  /// No description provided for @projectPmPickHint.
  ///
  /// In en, this message translates to:
  /// **'Pick a device. Its Host runs this project.'**
  String get projectPmPickHint;

  /// 钥匙 = 各台共用的那把账户钥匙
  ///
  /// In en, this message translates to:
  /// **'No other devices use this key yet.'**
  String get projectPmNoDevices;

  /// 去掉项目经理
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get projectPmRemove;

  /// 畅想家：照看自由区的 Host。全景项目块右上角小按钮在没读到时写这个
  ///
  /// In en, this message translates to:
  /// **'Gardener'**
  String get gardenerTitle;

  /// 全景项目块（自由区）右上角的小按钮，宽度有限
  ///
  /// In en, this message translates to:
  /// **'Set gardener'**
  String get gardenerSet;

  /// 选畅想家的对话框标题
  ///
  /// In en, this message translates to:
  /// **'Gardener for the free zone'**
  String get gardenerDialogTitle;

  /// 选畅想家的对话框里的说明
  ///
  /// In en, this message translates to:
  /// **'Pick a device. Its Host looks after the free zone. There is only one at a time.'**
  String get gardenerPickHint;

  /// 手机项目经理页「自由区」下面那行
  ///
  /// In en, this message translates to:
  /// **'Gardener: {who}'**
  String gardenerLine(String who);

  /// No description provided for @gardenerNone.
  ///
  /// In en, this message translates to:
  /// **'No gardener yet'**
  String get gardenerNone;

  /// 已有畅想家、选了另一台时的确认
  ///
  /// In en, this message translates to:
  /// **'Make {next} the gardener? {now} will stop being it.'**
  String gardenerSwitchConfirm(String next, String now);

  /// where 是项目名或「自由区」
  ///
  /// In en, this message translates to:
  /// **'{name} moved out of {where}'**
  String projectTagsMovedOut(String name, String where);

  /// No description provided for @projectTagsAll.
  ///
  /// In en, this message translates to:
  /// **'All projects'**
  String get projectTagsAll;

  /// No description provided for @projectTagsNone.
  ///
  /// In en, this message translates to:
  /// **'No project'**
  String get projectTagsNone;

  /// No description provided for @projectTagsCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 project} other{{count} projects}}'**
  String projectTagsCount(int count);

  /// No description provided for @projectTagsNewName.
  ///
  /// In en, this message translates to:
  /// **'New project name'**
  String get projectTagsNewName;

  /// No description provided for @projectTagsCreate.
  ///
  /// In en, this message translates to:
  /// **'Create'**
  String get projectTagsCreate;

  /// No description provided for @projectTagsShowInMore.
  ///
  /// In en, this message translates to:
  /// **'Show in ▸'**
  String get projectTagsShowInMore;

  /// No description provided for @projectTagsShowIn.
  ///
  /// In en, this message translates to:
  /// **'Show in'**
  String get projectTagsShowIn;

  /// No description provided for @projectTagsChosen.
  ///
  /// In en, this message translates to:
  /// **'Chosen projects'**
  String get projectTagsChosen;

  /// No description provided for @projectTagsNew.
  ///
  /// In en, this message translates to:
  /// **'New project…'**
  String get projectTagsNew;

  /// No description provided for @projectTagsUndo.
  ///
  /// In en, this message translates to:
  /// **'Undo'**
  String get projectTagsUndo;

  /// 设备那一列底下的灰字，点开恢复终端
  ///
  /// In en, this message translates to:
  /// **'{count} ended'**
  String projectEndedCount(int count);

  /// No description provided for @projectEndedTitle.
  ///
  /// In en, this message translates to:
  /// **'Restore terminals · {scope} · {device}'**
  String projectEndedTitle(String scope, String device);

  /// No description provided for @projectEndedClearAll.
  ///
  /// In en, this message translates to:
  /// **'Clear all'**
  String get projectEndedClearAll;

  /// No description provided for @projectEndedClear.
  ///
  /// In en, this message translates to:
  /// **'Clear'**
  String get projectEndedClear;

  /// 把结束了的终端接回来
  ///
  /// In en, this message translates to:
  /// **'Bring back'**
  String get projectEndedResume;

  /// No description provided for @projectMenuTip.
  ///
  /// In en, this message translates to:
  /// **'Overview: {scope}'**
  String projectMenuTip(String scope);

  /// No description provided for @projectMenuTipOutside.
  ///
  /// In en, this message translates to:
  /// **'Overview: {scope}, something elsewhere needs you'**
  String projectMenuTipOutside(String scope);

  /// 顶栏全景按钮的 ▾：在全部、自由区、各项目之间切
  ///
  /// In en, this message translates to:
  /// **'Switch project'**
  String get projectMenuSwitch;

  /// No description provided for @pinFilesHint.
  ///
  /// In en, this message translates to:
  /// **'Pinned items sync to all your devices. Unpin one and it’s removed from all of them.'**
  String get pinFilesHint;

  /// 剪贴板条目的来源：从固定的文件里读回来的
  ///
  /// In en, this message translates to:
  /// **'Pinned before'**
  String get pinFilesRestored;

  /// No description provided for @sharesBadPort.
  ///
  /// In en, this message translates to:
  /// **'Port must be a number from 1 to 65535'**
  String get sharesBadPort;

  /// No description provided for @sharesTitle.
  ///
  /// In en, this message translates to:
  /// **'Ports'**
  String get sharesTitle;

  /// No description provided for @sharesRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get sharesRefresh;

  /// No description provided for @sharesLoading.
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get sharesLoading;

  /// No description provided for @sharesNone.
  ///
  /// In en, this message translates to:
  /// **'No shared ports'**
  String get sharesNone;

  /// No description provided for @sharesPortHint.
  ///
  /// In en, this message translates to:
  /// **'Port'**
  String get sharesPortHint;

  /// No description provided for @sharesNoteHint.
  ///
  /// In en, this message translates to:
  /// **'Note (optional)'**
  String get sharesNoteHint;

  /// No description provided for @sharesShare.
  ///
  /// In en, this message translates to:
  /// **'Share'**
  String get sharesShare;

  /// No description provided for @sharesHereIs.
  ///
  /// In en, this message translates to:
  /// **'Here it’s {local} ({wanted} is taken)'**
  String sharesHereIs(String local, String wanted);

  /// No description provided for @sharesTakenHere.
  ///
  /// In en, this message translates to:
  /// **'Another program is using {local} here. Use localhost:{port} on this device.'**
  String sharesTakenHere(String local, String port);

  /// No description provided for @sharesProtocol.
  ///
  /// In en, this message translates to:
  /// **'Protocol'**
  String get sharesProtocol;

  /// No description provided for @sharesAllDevices.
  ///
  /// In en, this message translates to:
  /// **'All devices'**
  String get sharesAllDevices;

  /// No description provided for @sharesOnly.
  ///
  /// In en, this message translates to:
  /// **'Only {names}'**
  String sharesOnly(String names);

  /// No description provided for @sharesOnlyNotHere.
  ///
  /// In en, this message translates to:
  /// **'Only {names} (not this device)'**
  String sharesOnlyNotHere(String names);

  /// 设备名之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get sharesNamesSep;

  /// No description provided for @sharesNoFreeNumber.
  ///
  /// In en, this message translates to:
  /// **'No free number'**
  String get sharesNoFreeNumber;

  /// No description provided for @sharesNoLocalPort.
  ///
  /// In en, this message translates to:
  /// **'No local port available'**
  String get sharesNoLocalPort;

  /// No description provided for @sharesTemp.
  ///
  /// In en, this message translates to:
  /// **'Temporary'**
  String get sharesTemp;

  /// No description provided for @sharesNote.
  ///
  /// In en, this message translates to:
  /// **'Note'**
  String get sharesNote;

  /// 协议是自动认出来的
  ///
  /// In en, this message translates to:
  /// **'Auto'**
  String get sharesAuto;

  /// No description provided for @sharesOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get sharesOpen;

  /// No description provided for @sharesUnshare.
  ///
  /// In en, this message translates to:
  /// **'Stop sharing'**
  String get sharesUnshare;

  /// No description provided for @sharesRenumbered.
  ///
  /// In en, this message translates to:
  /// **'{from} clashed with {clash}, moved to {to}'**
  String sharesRenumbered(String from, String clash, String to);

  /// No description provided for @sharesGotIt.
  ///
  /// In en, this message translates to:
  /// **'Got it'**
  String get sharesGotIt;

  /// 读屏用：已经写了备注时
  ///
  /// In en, this message translates to:
  /// **'Note: {note}'**
  String projectsTabNoteIs(String note);

  /// No description provided for @termStatusExited.
  ///
  /// In en, this message translates to:
  /// **'Exited'**
  String get termStatusExited;

  /// No description provided for @termStatusUnread.
  ///
  /// In en, this message translates to:
  /// **'Unread'**
  String get termStatusUnread;

  /// No description provided for @termStatusJustNow.
  ///
  /// In en, this message translates to:
  /// **'Output just now'**
  String get termStatusJustNow;

  /// No description provided for @termStatusQuietUnderMinute.
  ///
  /// In en, this message translates to:
  /// **'Quiet for under a minute'**
  String get termStatusQuietUnderMinute;

  /// 终端多久没有输出
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Quiet for 1 minute} other{Quiet for {count} minutes}}'**
  String termStatusQuietMinutes(int count);

  /// No description provided for @termStatusQuietHours.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Quiet for 1 hour} other{Quiet for {count} hours}}'**
  String termStatusQuietHours(int count);

  /// 术语表 #20
  ///
  /// In en, this message translates to:
  /// **'Working'**
  String get termStatusWorking;

  /// No description provided for @termStatusWorkingProgress.
  ///
  /// In en, this message translates to:
  /// **'Working · {progress}%'**
  String termStatusWorkingProgress(int progress);

  /// No description provided for @termStatusError.
  ///
  /// In en, this message translates to:
  /// **'Error'**
  String get termStatusError;

  /// message 是程序自己报的话，不翻
  ///
  /// In en, this message translates to:
  /// **'Error · {message}'**
  String termStatusErrorMsg(String message);

  /// No description provided for @termStatusDone.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get termStatusDone;

  /// No description provided for @termStatusDoneMsg.
  ///
  /// In en, this message translates to:
  /// **'Done · {message}'**
  String termStatusDoneMsg(String message);

  /// No description provided for @termStatusIdle.
  ///
  /// In en, this message translates to:
  /// **'Idle'**
  String get termStatusIdle;

  /// 程序停在确认框
  ///
  /// In en, this message translates to:
  /// **'Needs approval'**
  String get termStatusAskPermission;

  /// No description provided for @termStatusAskQuestion.
  ///
  /// In en, this message translates to:
  /// **'Asking a question'**
  String get termStatusAskQuestion;

  /// No description provided for @termStatusAskAuth.
  ///
  /// In en, this message translates to:
  /// **'Needs sign-in'**
  String get termStatusAskAuth;

  /// No description provided for @termStatusAskWaiting.
  ///
  /// In en, this message translates to:
  /// **'Waiting for you'**
  String get termStatusAskWaiting;

  /// 连接走的路：同一个局域网
  ///
  /// In en, this message translates to:
  /// **'LAN'**
  String get sessionModelLan;

  /// No description provided for @sessionModelDirect.
  ///
  /// In en, this message translates to:
  /// **'Direct'**
  String get sessionModelDirect;

  /// 术语表 #9
  ///
  /// In en, this message translates to:
  /// **'Relay'**
  String get sessionModelRelay;

  /// No description provided for @sessionModelRelayForced.
  ///
  /// In en, this message translates to:
  /// **'Relay (forced)'**
  String get sessionModelRelayForced;

  /// 别的设备接管了这个会话，按钮把它拿回本机
  ///
  /// In en, this message translates to:
  /// **'Take back'**
  String get sessionModelTakeBack;

  /// 打开按钮；本片多个文件共用
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get sessionModelOpen;

  /// No description provided for @sessionModelReconnect.
  ///
  /// In en, this message translates to:
  /// **'Reconnect'**
  String get sessionModelReconnect;

  /// No description provided for @sessionModelSwitchTo.
  ///
  /// In en, this message translates to:
  /// **'Switch to'**
  String get sessionModelSwitchTo;

  /// 「设备」是侧栏页签名
  ///
  /// In en, this message translates to:
  /// **'No sessions open. Open an app from Devices.'**
  String get sessionModelNoSessions;

  /// No description provided for @sessionModelByDevice.
  ///
  /// In en, this message translates to:
  /// **'By device'**
  String get sessionModelByDevice;

  /// No description provided for @sessionModelByApp.
  ///
  /// In en, this message translates to:
  /// **'By app'**
  String get sessionModelByApp;

  /// No description provided for @sessionModelByProject.
  ///
  /// In en, this message translates to:
  /// **'By project'**
  String get sessionModelByProject;

  /// 按项目分组时，不属于任何项目的那一组
  ///
  /// In en, this message translates to:
  /// **'Not in a project'**
  String get sessionModelNoProject;

  /// 滑块的值是自己填的，不是五档之一
  ///
  /// In en, this message translates to:
  /// **'{word} (custom)'**
  String stepSliderCustom(String word);

  /// No description provided for @stepSliderUnset.
  ///
  /// In en, this message translates to:
  /// **'Not set'**
  String get stepSliderUnset;

  /// 设备里「终端」那一项的显示名（存下的名字仍是中文「终端」，见代码）
  ///
  /// In en, this message translates to:
  /// **'Terminal'**
  String get termsEntryName;

  /// 别的设备上的某个程序（name 是程序名）
  ///
  /// In en, this message translates to:
  /// **'{name} on {device}'**
  String termTreeWhoOnDevice(String device, String name);

  /// No description provided for @termTreeOpenedBy.
  ///
  /// In en, this message translates to:
  /// **'Opened by {who}'**
  String termTreeOpenedBy(String who);

  /// 开它的那个已经不在了
  ///
  /// In en, this message translates to:
  /// **'Opened by {who} (no longer running)'**
  String termTreeOpenedByGone(String who);

  /// No description provided for @termRestoreJustNow.
  ///
  /// In en, this message translates to:
  /// **'Just now'**
  String get termRestoreJustNow;

  /// No description provided for @termRestoreMinutesAgo.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 minute ago} other{{count} minutes ago}}'**
  String termRestoreMinutesAgo(int count);

  /// No description provided for @termRestoreHoursAgo.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 hour ago} other{{count} hours ago}}'**
  String termRestoreHoursAgo(int count);

  /// No description provided for @termRestoreDaysAgo.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 day ago} other{{count} days ago}}'**
  String termRestoreDaysAgo(int count);

  /// No description provided for @termRestoreTitle.
  ///
  /// In en, this message translates to:
  /// **'Restore last terminals · {device}'**
  String termRestoreTitle(String device);

  /// No description provided for @termRestoreForgetAll.
  ///
  /// In en, this message translates to:
  /// **'Clear all'**
  String get termRestoreForgetAll;

  /// 术语表 #31：新建终端
  ///
  /// In en, this message translates to:
  /// **'New'**
  String get termRestoreNew;

  /// No description provided for @termRestorePicked.
  ///
  /// In en, this message translates to:
  /// **'Restore selected'**
  String get termRestorePicked;

  /// 这个终端还开着
  ///
  /// In en, this message translates to:
  /// **'Still open'**
  String get termRecordLive;

  /// 终端记录对话框的标题（还没读到名字时）
  ///
  /// In en, this message translates to:
  /// **'Record'**
  String get termRecordTitle;

  /// No description provided for @termRecordMore.
  ///
  /// In en, this message translates to:
  /// **'Show more'**
  String get termRecordMore;

  /// Paper 主题里代替转圈的字
  ///
  /// In en, this message translates to:
  /// **'Loading'**
  String get tokensLoading;

  /// No description provided for @sessionBlockEditLabel.
  ///
  /// In en, this message translates to:
  /// **'Edit title and note'**
  String get sessionBlockEditLabel;

  /// No description provided for @sessionBlockTitle.
  ///
  /// In en, this message translates to:
  /// **'Title'**
  String get sessionBlockTitle;

  /// No description provided for @sessionBlockNote.
  ///
  /// In en, this message translates to:
  /// **'Note'**
  String get sessionBlockNote;

  /// No description provided for @sessionBlockDefaultHint.
  ///
  /// In en, this message translates to:
  /// **'Leave empty to use the default: {title}'**
  String sessionBlockDefaultHint(String title);

  /// No description provided for @sessionBlockSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get sessionBlockSave;

  /// No description provided for @sessionBlockStopped.
  ///
  /// In en, this message translates to:
  /// **'Stopped'**
  String get sessionBlockStopped;

  /// No description provided for @sessionBlockNotOpen.
  ///
  /// In en, this message translates to:
  /// **'Not open'**
  String get sessionBlockNotOpen;

  /// 别的设备接管了它
  ///
  /// In en, this message translates to:
  /// **'Not open on this device'**
  String get sessionBlockNotOpenHere;

  /// 术语表 #14；本片多个文件共用
  ///
  /// In en, this message translates to:
  /// **'Disconnected'**
  String get sessionBlockDisconnected;

  /// No description provided for @sessionBlockDisconnectedWhy.
  ///
  /// In en, this message translates to:
  /// **'Disconnected: {reason}'**
  String sessionBlockDisconnectedWhy(String reason);

  /// 状态是从画面上推断的，不是程序报的
  ///
  /// In en, this message translates to:
  /// **'Guessed'**
  String get sessionBlockInferred;

  /// No description provided for @sessionBlockProgramTitle.
  ///
  /// In en, this message translates to:
  /// **'Program title'**
  String get sessionBlockProgramTitle;

  /// No description provided for @sessionBlockWindowTitle.
  ///
  /// In en, this message translates to:
  /// **'Window title'**
  String get sessionBlockWindowTitle;

  /// No description provided for @sessionBlockName.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get sessionBlockName;

  /// No description provided for @sessionBlockDevice.
  ///
  /// In en, this message translates to:
  /// **'Device'**
  String get sessionBlockDevice;

  /// No description provided for @sessionBlockModel.
  ///
  /// In en, this message translates to:
  /// **'Model'**
  String get sessionBlockModel;

  /// No description provided for @sessionBlockSpeed.
  ///
  /// In en, this message translates to:
  /// **'Speed'**
  String get sessionBlockSpeed;

  /// 按钮：终端已经没了，开一个新的接上它的标题
  ///
  /// In en, this message translates to:
  /// **'Start'**
  String get sessionBlockStart;

  /// 读屏：verb 是按钮上的字（打开、启动…）
  ///
  /// In en, this message translates to:
  /// **'Tap to {verb}'**
  String sessionBlockTapTo(String verb);

  /// No description provided for @sessionBlockCantOpenNow.
  ///
  /// In en, this message translates to:
  /// **'Can\'t open right now'**
  String get sessionBlockCantOpenNow;

  /// 加了 ★ 的 app；本片多个文件共用
  ///
  /// In en, this message translates to:
  /// **'Favorite'**
  String get sessionBlockFavorite;

  /// 读屏把几段话连起来用的分隔符
  ///
  /// In en, this message translates to:
  /// **', '**
  String get sessionBlockListSep;

  /// 会话页签第四个：按档列出所有会话
  ///
  /// In en, this message translates to:
  /// **'Inventory'**
  String get sessionsTabInventory;

  /// 别的 app 里开着的会话；session_switcher 也用
  ///
  /// In en, this message translates to:
  /// **'Open elsewhere'**
  String get sessionsTabElsewhere;

  /// No description provided for @sessionsTabTermFavorites.
  ///
  /// In en, this message translates to:
  /// **'Terminal · Favorites'**
  String get sessionsTabTermFavorites;

  /// No description provided for @sessionsTabDeskFavorites.
  ///
  /// In en, this message translates to:
  /// **'Desktop · Favorites'**
  String get sessionsTabDeskFavorites;

  /// No description provided for @sessionSwitcherRecent.
  ///
  /// In en, this message translates to:
  /// **'Recent'**
  String get sessionSwitcherRecent;

  /// 文件没传完；resources_tab 也用
  ///
  /// In en, this message translates to:
  /// **'Didn\'t finish'**
  String get resourcesNotFinished;

  /// 剪贴板条目的种类
  ///
  /// In en, this message translates to:
  /// **'Text'**
  String get resourcesKindText;

  /// No description provided for @resourcesKindImage.
  ///
  /// In en, this message translates to:
  /// **'Image'**
  String get resourcesKindImage;

  /// No description provided for @resourcesKindFiles.
  ///
  /// In en, this message translates to:
  /// **'Files'**
  String get resourcesKindFiles;

  /// No description provided for @resourcesKindData.
  ///
  /// In en, this message translates to:
  /// **'Data'**
  String get resourcesKindData;

  /// No description provided for @resourcesKindOther.
  ///
  /// In en, this message translates to:
  /// **'Other'**
  String get resourcesKindOther;

  /// No description provided for @resourcesTabClipboard.
  ///
  /// In en, this message translates to:
  /// **'Clipboard'**
  String get resourcesTabClipboard;

  /// No description provided for @resourcesTabNoClips.
  ///
  /// In en, this message translates to:
  /// **'No clipboard items yet'**
  String get resourcesTabNoClips;

  /// 资源页里文件传输那一块的标题
  ///
  /// In en, this message translates to:
  /// **'Files'**
  String get resourcesTabFiles;

  /// No description provided for @resourcesTabRunning.
  ///
  /// In en, this message translates to:
  /// **'In progress'**
  String get resourcesTabRunning;

  /// No description provided for @resourcesTabNoRunning.
  ///
  /// In en, this message translates to:
  /// **'No transfers in progress'**
  String get resourcesTabNoRunning;

  /// No description provided for @resourcesTabEnded.
  ///
  /// In en, this message translates to:
  /// **'Transferred'**
  String get resourcesTabEnded;

  /// No description provided for @resourcesTabNoEnded.
  ///
  /// In en, this message translates to:
  /// **'No files transferred since the app started'**
  String get resourcesTabNoEnded;

  /// No description provided for @resourcesTabInputHistory.
  ///
  /// In en, this message translates to:
  /// **'Input history'**
  String get resourcesTabInputHistory;

  /// No description provided for @resourcesTabUnpin.
  ///
  /// In en, this message translates to:
  /// **'Unpin'**
  String get resourcesTabUnpin;

  /// No description provided for @resourcesTabPin.
  ///
  /// In en, this message translates to:
  /// **'Pin'**
  String get resourcesTabPin;

  /// No description provided for @resourcesTabCopyHere.
  ///
  /// In en, this message translates to:
  /// **'Copy to this device'**
  String get resourcesTabCopyHere;

  /// No description provided for @resourcesTabFromRemote.
  ///
  /// In en, this message translates to:
  /// **'↓ From remote'**
  String get resourcesTabFromRemote;

  /// No description provided for @resourcesTabToRemote.
  ///
  /// In en, this message translates to:
  /// **'↑ To remote'**
  String get resourcesTabToRemote;

  /// No description provided for @resourcesTabCancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get resourcesTabCancelled;

  /// No description provided for @resourcesTabShare.
  ///
  /// In en, this message translates to:
  /// **'Share'**
  String get resourcesTabShare;

  /// No description provided for @resourcesTabShareFile.
  ///
  /// In en, this message translates to:
  /// **'Share file'**
  String get resourcesTabShareFile;

  /// No description provided for @resourcesTabShowLocation.
  ///
  /// In en, this message translates to:
  /// **'Show in folder'**
  String get resourcesTabShowLocation;

  /// 装这个终端 app 要的最低版本
  ///
  /// In en, this message translates to:
  /// **'Needs {version} or later'**
  String termAppsNeedsVersion(String version);

  /// No description provided for @termAppsOrderFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t change it: {error}'**
  String termAppsOrderFailed(String error);

  /// No description provided for @termAppsTitle.
  ///
  /// In en, this message translates to:
  /// **'Terminal apps'**
  String get termAppsTitle;

  /// No description provided for @termAppsDragHint.
  ///
  /// In en, this message translates to:
  /// **'Drag to reorder. New terminals use the top one.'**
  String get termAppsDragHint;

  /// No description provided for @termAppsMore.
  ///
  /// In en, this message translates to:
  /// **'You can also install'**
  String get termAppsMore;

  /// No description provided for @termAppsMoreOn.
  ///
  /// In en, this message translates to:
  /// **'You can also install (on “{device}”)'**
  String termAppsMoreOn(String device);

  /// 排第一的终端 app 旁边的小字
  ///
  /// In en, this message translates to:
  /// **'Used for new'**
  String get termAppsUsedForNew;

  /// No description provided for @termAppsWebsite.
  ///
  /// In en, this message translates to:
  /// **'Website ↗'**
  String get termAppsWebsite;

  /// 读屏
  ///
  /// In en, this message translates to:
  /// **'Install {name} from its website'**
  String termAppsInstallFrom(String name);

  /// No description provided for @termAppsShowsUp.
  ///
  /// In en, this message translates to:
  /// **'Once installed, it shows up at the end of the list in about 30 seconds. Drag it to the top to use it.'**
  String get termAppsShowsUp;

  /// No description provided for @termAppsLocalTitle.
  ///
  /// In en, this message translates to:
  /// **'Terminal apps on this device'**
  String get termAppsLocalTitle;

  /// No description provided for @termAppsNoneHere.
  ///
  /// In en, this message translates to:
  /// **'No text terminal is available on this device right now'**
  String get termAppsNoneHere;

  /// No description provided for @openAppsLoading.
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get openAppsLoading;

  /// No description provided for @openAppsNoScreens.
  ///
  /// In en, this message translates to:
  /// **'This device has text terminals and port sharing. App screens aren\'t available yet.'**
  String get openAppsNoScreens;

  /// No description provided for @openAppsNoWindows.
  ///
  /// In en, this message translates to:
  /// **'No windows to share on that device'**
  String get openAppsNoWindows;

  /// No description provided for @openAppsTermError.
  ///
  /// In en, this message translates to:
  /// **'Terminal: {error}'**
  String openAppsTermError(String error);

  /// No description provided for @openAppsNoMatch.
  ///
  /// In en, this message translates to:
  /// **'No matching apps'**
  String get openAppsNoMatch;

  /// No description provided for @openAppsEnterPassword.
  ///
  /// In en, this message translates to:
  /// **'Enter password'**
  String get openAppsEnterPassword;

  /// No description provided for @openAppsFilterHint.
  ///
  /// In en, this message translates to:
  /// **'Type to filter…'**
  String get openAppsFilterHint;

  /// No description provided for @openAppsDeviceDetails.
  ///
  /// In en, this message translates to:
  /// **'Device details ›'**
  String get openAppsDeviceDetails;

  /// No description provided for @openAppsConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting'**
  String get openAppsConnecting;

  /// No description provided for @openAppsAlreadyOpen.
  ///
  /// In en, this message translates to:
  /// **'Already open'**
  String get openAppsAlreadyOpen;

  /// No description provided for @openAppsUnfavorite.
  ///
  /// In en, this message translates to:
  /// **'Remove from favorites'**
  String get openAppsUnfavorite;

  /// No description provided for @openAppsFavorite.
  ///
  /// In en, this message translates to:
  /// **'Add to favorites'**
  String get openAppsFavorite;

  /// No description provided for @openAppsNotOpen.
  ///
  /// In en, this message translates to:
  /// **'Not open'**
  String get openAppsNotOpen;

  /// 隐藏了几个窗口
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 hidden} other{{count} hidden}}'**
  String windowMenuHiddenCount(int count);

  /// No description provided for @windowMenuTip.
  ///
  /// In en, this message translates to:
  /// **'{label} ({windows, plural, =1{1 window} other{{windows} windows}})'**
  String windowMenuTip(String label, int windows);

  /// No description provided for @windowMenuTipHidden.
  ///
  /// In en, this message translates to:
  /// **'{label} ({windows, plural, =1{1 window} other{{windows} windows}}, {hidden} hidden)'**
  String windowMenuTipHidden(String label, int windows, int hidden);

  /// No description provided for @windowMenuClose.
  ///
  /// In en, this message translates to:
  /// **'Close {title}'**
  String windowMenuClose(String title);

  /// No description provided for @windowMenuShowOnce.
  ///
  /// In en, this message translates to:
  /// **'Show this time'**
  String get windowMenuShowOnce;

  /// No description provided for @windowMenuUnhide.
  ///
  /// In en, this message translates to:
  /// **'Stop hiding'**
  String get windowMenuUnhide;

  /// No description provided for @windowMenuDesktop.
  ///
  /// In en, this message translates to:
  /// **'Desktop'**
  String get windowMenuDesktop;

  /// 窗口按钮很窄时只放一个词
  ///
  /// In en, this message translates to:
  /// **'Desk'**
  String get windowMenuDesktopShort;

  /// No description provided for @windowMenuScreen.
  ///
  /// In en, this message translates to:
  /// **'Screen'**
  String get windowMenuScreen;

  /// No description provided for @windowMenuScreenN.
  ///
  /// In en, this message translates to:
  /// **'Screen {n}'**
  String windowMenuScreenN(int n);

  /// No description provided for @windowMenuScreenMain.
  ///
  /// In en, this message translates to:
  /// **'Screen {n} (main)'**
  String windowMenuScreenMain(int n);

  /// No description provided for @windowMenuScreensTip.
  ///
  /// In en, this message translates to:
  /// **'{label} ({count, plural, =1{1 screen} other{{count} screens}})'**
  String windowMenuScreensTip(String label, int count);

  /// No description provided for @windowMenuSendCad.
  ///
  /// In en, this message translates to:
  /// **'Send Ctrl+Alt+Del'**
  String get windowMenuSendCad;

  /// No description provided for @windowMenuHideLike.
  ///
  /// In en, this message translates to:
  /// **'Hide windows like this'**
  String get windowMenuHideLike;

  /// No description provided for @windowMenuNoComposer.
  ///
  /// In en, this message translates to:
  /// **'No input area for this window'**
  String get windowMenuNoComposer;

  /// 「app 配置」是每个 app 自己的那一页，不是「全局设置」
  ///
  /// In en, this message translates to:
  /// **'Hidden. You can change this in the app\'s config.'**
  String get windowMenuHiddenSnack;

  /// No description provided for @windowMenuNoComposerSnack.
  ///
  /// In en, this message translates to:
  /// **'Input area turned off for this window. You can change this in the app\'s config.'**
  String get windowMenuNoComposerSnack;

  /// No description provided for @mainWindowCantOpenFolder.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t open this folder'**
  String get mainWindowCantOpenFolder;

  /// 设备菜单：那台设备上一直开着的文档
  ///
  /// In en, this message translates to:
  /// **'Documents'**
  String get overviewDocuments;

  /// No description provided for @docsSettingsTitle.
  ///
  /// In en, this message translates to:
  /// **'Live documents on {device}'**
  String docsSettingsTitle(String device);

  /// No description provided for @docsSettingsWrite.
  ///
  /// In en, this message translates to:
  /// **'Allow editing from my devices'**
  String get docsSettingsWrite;

  /// No description provided for @docsSettingsWriteNote.
  ///
  /// In en, this message translates to:
  /// **'Notes and edits are written into the files on this computer. The old version is always kept first.'**
  String get docsSettingsWriteNote;

  /// The 本机 group header button that closes empty terminals (term-clean spec §7.1).
  ///
  /// In en, this message translates to:
  /// **'Clean up'**
  String get cleanButton;

  /// The device column menu item and phone device action (term-clean spec §7.1).
  ///
  /// In en, this message translates to:
  /// **'Clean up empty terminals'**
  String get cleanMenu;

  /// Said when the device has nothing to clean.
  ///
  /// In en, this message translates to:
  /// **'No empty terminals'**
  String get cleanNone;

  /// The title of the list of empty terminals to close.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Close 1 empty terminal?} other{Close {n} empty terminals?}}'**
  String cleanAsk(int n);

  /// The button that closes the listed terminals.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get cleanOk;

  /// Said after closing, with Undo.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Closed 1 empty terminal} other{Closed {n} empty terminals}}'**
  String cleanDone(int n);

  /// Added when some were no longer empty when closing.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 became busy and was left open} other{{n} became busy and were left open}}'**
  String cleanSkipped(int n);

  /// The bar button that brings the closed terminals back.
  ///
  /// In en, this message translates to:
  /// **'Undo'**
  String get cleanUndo;

  /// Said after Undo.
  ///
  /// In en, this message translates to:
  /// **'Brought back {n}'**
  String cleanUndone(int n);

  /// Why a live terminal counts as empty: a shell where no program ran.
  ///
  /// In en, this message translates to:
  /// **'Only a shell, nothing ever ran'**
  String get cleanWhyIdle;

  /// Why a live terminal counts as empty: its program ended.
  ///
  /// In en, this message translates to:
  /// **'The program has exited; only the shell is left'**
  String get cleanWhyDone;

  /// Why a saved terminal counts as empty: it is in the restore list.
  ///
  /// In en, this message translates to:
  /// **'Disconnected, waiting in the restore list'**
  String get cleanWhySaved;

  /// Said when the device answers unknown op.
  ///
  /// In en, this message translates to:
  /// **'This device\'s rApp is too old to clean up'**
  String get cleanOld;
}

class _UiML10nDelegate extends LocalizationsDelegate<UiML10n> {
  const _UiML10nDelegate();

  @override
  Future<UiML10n> load(Locale locale) {
    return SynchronousFuture<UiML10n>(lookupUiML10n(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>['en', 'ja', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_UiML10nDelegate old) => false;
}

UiML10n lookupUiML10n(Locale locale) {


  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en': return UiML10nEn();
    case 'ja': return UiML10nJa();
    case 'zh': return UiML10nZh();
  }

  throw FlutterError(
    'UiML10n.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.'
  );
}
