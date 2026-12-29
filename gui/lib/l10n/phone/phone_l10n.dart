import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'phone_l10n_en.dart';
import 'phone_l10n_ja.dart';
import 'phone_l10n_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of PhoneL10n
/// returned by `PhoneL10n.of(context)`.
///
/// Applications need to include `PhoneL10n.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'phone/phone_l10n.dart';
///
/// return MaterialApp(
///   localizationsDelegates: PhoneL10n.localizationsDelegates,
///   supportedLocales: PhoneL10n.supportedLocales,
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
/// be consistent with the languages listed in the PhoneL10n.supportedLocales
/// property.
abstract class PhoneL10n {
  PhoneL10n(String locale) : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static PhoneL10n? of(BuildContext context) {
    return Localizations.of<PhoneL10n>(context, PhoneL10n);
  }

  static const LocalizationsDelegate<PhoneL10n> delegate = _PhoneL10nDelegate();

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

  /// 画布「外观」菜单：系统浅色
  ///
  /// In en, this message translates to:
  /// **'Light'**
  String get canvasLookLight;

  /// 画布「外观」菜单：系统深色
  ///
  /// In en, this message translates to:
  /// **'Dark'**
  String get canvasLookDark;

  /// 画布页「更多」菜单和手机底部弹出的「外观」标题
  ///
  /// In en, this message translates to:
  /// **'Look'**
  String get canvasLookTitle;

  /// 项目没有画布时的标题；name 是项目名
  ///
  /// In en, this message translates to:
  /// **'{name} has no canvas yet'**
  String canvasEmptyTitle(String name);

  /// 没有画布时，说画布是什么
  ///
  /// In en, this message translates to:
  /// **'A canvas lays out what Host and you have done as a timeline and a board. Tap a card to see its report.'**
  String get canvasEmptyAbout;

  /// 手机、平板上没有画布时；下面跟一条命令
  ///
  /// In en, this message translates to:
  /// **'You can\'t make one on a phone. On a computer with the {name} repo, go into the repo and run:'**
  String canvasEmptyOnPhone(String name);

  /// 电脑上没有画布时；下面跟一条命令
  ///
  /// In en, this message translates to:
  /// **'Open a terminal in the {name} repo and run:'**
  String canvasEmptyOnComputer(String name);

  /// No description provided for @canvasEmptyAfter.
  ///
  /// In en, this message translates to:
  /// **'Once it\'s made, it shows up here.'**
  String get canvasEmptyAfter;

  /// 哪台设备都没有这个项目的仓库
  ///
  /// In en, this message translates to:
  /// **'Can\'t find the {name} repo'**
  String canvasNoRepoTitle(String name);

  /// 下面跟一条 rapp ctx here 命令
  ///
  /// In en, this message translates to:
  /// **'On a computer that has this repo, go into the repo and run:'**
  String get canvasNoRepoRun;

  /// No description provided for @canvasNoRepoAfter.
  ///
  /// In en, this message translates to:
  /// **'Once you run it, it shows up here.'**
  String get canvasNoRepoAfter;

  /// 标题是「某设备不在线」，这一句在它下面
  ///
  /// In en, this message translates to:
  /// **'The canvas files are on it. Once it\'s online, they show up here.'**
  String get canvasOfflineBody;

  /// 示例列表上面的一句
  ///
  /// In en, this message translates to:
  /// **'Try an example first:'**
  String get canvasExamplesLead;

  /// 示例那一行右边的按钮，删了不再出现
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get canvasExampleDelete;

  /// 示例画布的标记（列表里的小框、画布上每个容器的标签前缀）
  ///
  /// In en, this message translates to:
  /// **'Example'**
  String get canvasExampleMark;

  /// 示例画布名
  ///
  /// In en, this message translates to:
  /// **'Project board'**
  String get canvasExampleBoardName;

  /// 示例画布的说明
  ///
  /// In en, this message translates to:
  /// **'To do, doing and done in three columns. Each card is one thing.'**
  String get canvasExampleBoardAbout;

  /// 示例画布名
  ///
  /// In en, this message translates to:
  /// **'Devices and terminals'**
  String get canvasExampleDevicesName;

  /// 示例画布的说明
  ///
  /// In en, this message translates to:
  /// **'Which devices and terminals this project uses, and how they connect'**
  String get canvasExampleDevicesAbout;

  /// 示例画布名
  ///
  /// In en, this message translates to:
  /// **'This week\'s plan'**
  String get canvasExampleWeekName;

  /// 示例画布的说明
  ///
  /// In en, this message translates to:
  /// **'This week\'s work on a timeline, with a few notes beside it'**
  String get canvasExampleWeekAbout;

  /// 每张示例画布旁边的便签（Markdown，**…** 是粗体，\n 换行）
  ///
  /// In en, this message translates to:
  /// **'**This is an example**\nIt\'s not your project\'s data, and only this device can see it. Don\'t want it? Go back to the list and tap Delete.'**
  String get canvasExampleNote;

  /// 示例看板的一列
  ///
  /// In en, this message translates to:
  /// **'To do'**
  String get canvasLaneTodo;

  /// 示例看板的一列
  ///
  /// In en, this message translates to:
  /// **'Doing'**
  String get canvasLaneDoing;

  /// 示例看板的一列
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get canvasLaneDone;

  /// 示例卡片上「谁的事」
  ///
  /// In en, this message translates to:
  /// **'You'**
  String get canvasExampleYou;

  /// 示例卡片
  ///
  /// In en, this message translates to:
  /// **'Write the canvas how-to'**
  String get canvasExampleCardGuide;

  /// 示例卡片
  ///
  /// In en, this message translates to:
  /// **'Try it on a phone'**
  String get canvasExampleCardPhone;

  /// 示例卡片
  ///
  /// In en, this message translates to:
  /// **'Add a way into the canvas from the project'**
  String get canvasExampleCardEntry;

  /// 示例卡片
  ///
  /// In en, this message translates to:
  /// **'Fix the login timeout'**
  String get canvasExampleCardLogin;

  /// 示例卡片（看板和本周计划都用）
  ///
  /// In en, this message translates to:
  /// **'Set this week\'s goals'**
  String get canvasExampleCardGoals;

  /// 示例卡片
  ///
  /// In en, this message translates to:
  /// **'Run the full test suite'**
  String get canvasExampleCardTests;

  /// 示例卡片；main 是分支名，不译
  ///
  /// In en, this message translates to:
  /// **'Merge into main'**
  String get canvasExampleCardMerge;

  /// 示例里项目没有名字时代替项目名，放进 canvasExampleThisComputer
  ///
  /// In en, this message translates to:
  /// **'this project'**
  String get canvasExampleThisProject;

  /// 示例「设备和终端」里的一个框；name 是项目名
  ///
  /// In en, this message translates to:
  /// **'**This computer**\nThe repo of {name} is here'**
  String canvasExampleThisComputer(String name);

  /// 示例里的一个框
  ///
  /// In en, this message translates to:
  /// **'**Terminal · Claude Code**\nWrites code'**
  String get canvasExampleTermCode;

  /// 示例里的一个框
  ///
  /// In en, this message translates to:
  /// **'**Terminal · Tests**\nTests and checks'**
  String get canvasExampleTermTest;

  /// 示例里的一个框
  ///
  /// In en, this message translates to:
  /// **'**Center service**\nTakes in the records Host sends'**
  String get canvasExampleCenter;

  /// 示例里的一个框
  ///
  /// In en, this message translates to:
  /// **'**Phone**\nSee the canvas, tap a card to go into its terminal'**
  String get canvasExamplePhone;

  /// 示例里的一个框
  ///
  /// In en, this message translates to:
  /// **'**Another computer**\nRuns the checks for another system'**
  String get canvasExampleOtherComputer;

  /// 示例里连线上的字
  ///
  /// In en, this message translates to:
  /// **'opens'**
  String get canvasExampleEdgeOpens;

  /// 示例里连线上的字
  ///
  /// In en, this message translates to:
  /// **'sends records'**
  String get canvasExampleEdgeSends;

  /// 示例里连线上的字
  ///
  /// In en, this message translates to:
  /// **'gets records'**
  String get canvasExampleEdgeGets;

  /// 示例里连线上的字
  ///
  /// In en, this message translates to:
  /// **'tap into the terminal'**
  String get canvasExampleEdgeEnters;

  /// 示例里连线上的字
  ///
  /// In en, this message translates to:
  /// **'same repo'**
  String get canvasExampleEdgeSameRepo;

  /// 示例时间线上的卡片
  ///
  /// In en, this message translates to:
  /// **'Canvas entry done'**
  String get canvasExampleWeekEntry;

  /// 示例时间线上的卡片
  ///
  /// In en, this message translates to:
  /// **'Check on real devices'**
  String get canvasExampleWeekDevices;

  /// 示例时间线上的卡片
  ///
  /// In en, this message translates to:
  /// **'Release'**
  String get canvasExampleWeekRelease;

  /// 示例时间线上的卡片
  ///
  /// In en, this message translates to:
  /// **'Week review'**
  String get canvasExampleWeekReview;

  /// 示例里的便签
  ///
  /// In en, this message translates to:
  /// **'**Don\'t forget**\nRun the full tests before Thursday\'s release'**
  String get canvasExampleNoteRemember;

  /// 示例里的便签
  ///
  /// In en, this message translates to:
  /// **'**To ask**\nShould there be more example canvases?'**
  String get canvasExampleNoteAsk;

  /// 示例里的便签
  ///
  /// In en, this message translates to:
  /// **'**Next week**\nSee canvases on Windows too'**
  String get canvasExampleNoteNext;

  /// 打开示例时页面顶上的标题；name 是示例名
  ///
  /// In en, this message translates to:
  /// **'{name} (example)'**
  String canvasExampleTitle(String name);

  /// 打开示例时画布上方的一行
  ///
  /// In en, this message translates to:
  /// **'Example: not {project}\'s data, only on this device'**
  String canvasExampleStrip(String project);

  /// 示例那一行右边的按钮
  ///
  /// In en, this message translates to:
  /// **'Back to examples'**
  String get canvasBackToExamples;

  /// 全景画布块、手机首页画布行：第一张画布有几个图（容器）
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 diagram} other{{n} diagrams}}'**
  String canvasFrames(int n);

  /// frames 是 canvasFrames 的字，time 是最新卡片的时间（12-13 23:05 这样）
  ///
  /// In en, this message translates to:
  /// **'{frames} · latest {time}'**
  String canvasReadyLatest(String frames, String time);

  /// 全景画布块：画布开在独立窗口里
  ///
  /// In en, this message translates to:
  /// **'In its own window'**
  String get canvasInOwnWindow;

  /// 画布块、页面标题：还不知道画布名时
  ///
  /// In en, this message translates to:
  /// **'Canvas'**
  String get canvasWord;

  /// 全景画布块：项目没有画布（大字）
  ///
  /// In en, this message translates to:
  /// **'None yet'**
  String get canvasNoneYet;

  /// 全景画布块：项目没有画布（小字）
  ///
  /// In en, this message translates to:
  /// **'Tap to see how to make one'**
  String get canvasNoneHint;

  /// 全景画布块（小字）
  ///
  /// In en, this message translates to:
  /// **'Can\'t find the repo'**
  String get canvasNoRepoShort;

  /// 有仓库的设备不在线、又不知道它的名字时
  ///
  /// In en, this message translates to:
  /// **'The device with the repo is offline'**
  String get canvasRepoDeviceOffline;

  /// 有仓库的设备不在线；name 是设备名
  ///
  /// In en, this message translates to:
  /// **'{name} is offline'**
  String canvasDeviceOffline(String name);

  /// 画布上方一行：连不上有仓库的设备，画的是旧的；away 是 canvasDeviceOffline 等一句，time 是时间
  ///
  /// In en, this message translates to:
  /// **'{away}. This is how it looked at {time}'**
  String canvasStaleSince(String away, String time);

  /// 画布上方一行：画面来自别的设备
  ///
  /// In en, this message translates to:
  /// **'{project}\'s canvas · from {device}'**
  String canvasFromDevice(String project, String device);

  /// 画布上方一行
  ///
  /// In en, this message translates to:
  /// **'Update the center service to see cards on the canvas'**
  String get canvasCenterOld;

  /// 拖动容器后没写进画布文件
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t move it: can\'t find this project\'s repo'**
  String get canvasPlaceNoRepo;

  /// 拖动容器后没写进画布文件；why 是 canvasDeviceOffline / canvasCantConnect 等一句
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t move it: {why}'**
  String canvasPlaceFailed(String why);

  /// 拖动容器后没写进画布文件
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t move it: the rApp on {device} is too old'**
  String canvasPlaceOldApp(String device);

  /// 拖动容器后没写进画布文件
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t move it: the canvas file wasn\'t changed'**
  String get canvasPlaceNotWritten;

  /// 提示
  ///
  /// In en, this message translates to:
  /// **'This canvas file is too big to open'**
  String get canvasFileTooBig;

  /// 本机和别的设备之间断了
  ///
  /// In en, this message translates to:
  /// **'Can\'t connect right now'**
  String get canvasCantConnect;

  /// 同步状态里的一项
  ///
  /// In en, this message translates to:
  /// **'Canvas data'**
  String get canvasSyncData;

  /// 缺显示画布要用的组件时
  ///
  /// In en, this message translates to:
  /// **'Once it\'s installed, close the canvas and open it again.'**
  String get canvasRuntimeAgain;

  /// Windows 上缺 WebView2 时的标题
  ///
  /// In en, this message translates to:
  /// **'This computer doesn\'t have WebView2'**
  String get canvasNoWebView2;

  /// No description provided for @canvasWebView2About.
  ///
  /// In en, this message translates to:
  /// **'The canvas needs Microsoft\'s WebView2 to show. Windows 11 has it built in. Some Windows 10 PCs don\'t.'**
  String get canvasWebView2About;

  /// 链接按钮
  ///
  /// In en, this message translates to:
  /// **'Download from Microsoft ›'**
  String get canvasWebView2Get;

  /// Windows 上缺 WebView2 时，Markdown 查看页顶上的一句
  ///
  /// In en, this message translates to:
  /// **'Diagrams, math and code colors need Microsoft\'s WebView2. This is the plain view for now. Windows 11 has it built in. Some Windows 10 PCs don\'t.'**
  String get viewNeedsWebView2;

  /// Linux 上缺 WebKitGTK 时的标题
  ///
  /// In en, this message translates to:
  /// **'This computer doesn\'t have WebKitGTK'**
  String get canvasNoWebKitGtk;

  /// 下面跟一条命令
  ///
  /// In en, this message translates to:
  /// **'The canvas needs WebKitGTK to show. Run this in a terminal:'**
  String get canvasWebKitGtkAbout;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Delivery'**
  String get canvasKindDelivery;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Milestone'**
  String get canvasKindMilestone;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Work item'**
  String get canvasKindItem;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Sign-off'**
  String get canvasKindGate;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Defect'**
  String get canvasKindDefect;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Test'**
  String get canvasKindTestrun;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Alert'**
  String get canvasKindAlert;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Deploy'**
  String get canvasKindDeploy;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Response'**
  String get canvasKindAction;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Message'**
  String get canvasKindMessage;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Recovery'**
  String get canvasKindRecovery;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Risk'**
  String get canvasKindRisk;

  /// 汇报里记录的种类（record.kind）
  ///
  /// In en, this message translates to:
  /// **'Metric'**
  String get canvasKindMetric;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get canvasStateDone;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Blocked'**
  String get canvasStateBlocked;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Planned'**
  String get canvasStatePlanned;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Met'**
  String get canvasStateHit;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Missed'**
  String get canvasStateMissed;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'To do'**
  String get canvasStateTodo;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'In progress'**
  String get canvasStateDoing;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'In review'**
  String get canvasStateReview;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Passed'**
  String get canvasStatePassed;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Failed'**
  String get canvasStateFailed;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Waived'**
  String get canvasStateWaived;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get canvasStateOpen;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Fixed'**
  String get canvasStateFixed;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Closed'**
  String get canvasStateClosed;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Mitigating'**
  String get canvasStateMitigating;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get canvasStateOk;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Needs a look'**
  String get canvasStateWarn;

  /// 汇报里记录的状态（record.state）
  ///
  /// In en, this message translates to:
  /// **'Over the limit'**
  String get canvasStateBreach;

  /// 从仓库取文件失败；away 是 canvasDeviceOffline / canvasRepoDeviceOffline 的一句
  ///
  /// In en, this message translates to:
  /// **'{away}. Can\'t get this file'**
  String canvasFetchOffline(String away);

  /// No description provided for @canvasFetchNotFound.
  ///
  /// In en, this message translates to:
  /// **'This file isn\'t in the repo'**
  String get canvasFetchNotFound;

  /// No description provided for @canvasFetchOutside.
  ///
  /// In en, this message translates to:
  /// **'This file is outside the project, so it can\'t be fetched'**
  String get canvasFetchOutside;

  /// No description provided for @canvasFetchTooBig.
  ///
  /// In en, this message translates to:
  /// **'The file is too big (over 768 KB)'**
  String get canvasFetchTooBig;

  /// device 是设备名
  ///
  /// In en, this message translates to:
  /// **'The rApp on {device} is too old to get files'**
  String canvasFetchOldApp(String device);

  /// No description provided for @canvasFetchOldAppRepo.
  ///
  /// In en, this message translates to:
  /// **'The rApp on the device with the repo is too old to get files'**
  String get canvasFetchOldAppRepo;

  /// No description provided for @canvasFetchFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t get this file'**
  String get canvasFetchFailed;

  /// No description provided for @canvasReportClosed.
  ///
  /// In en, this message translates to:
  /// **'The report closed, so the file didn\'t open'**
  String get canvasReportClosed;

  /// 汇报里的时间段
  ///
  /// In en, this message translates to:
  /// **'{from} to {to}'**
  String canvasTimeRange(String from, String to);

  /// 汇报里的一行的名字
  ///
  /// In en, this message translates to:
  /// **'Time'**
  String get canvasReportTime;

  /// 汇报里的一行的名字
  ///
  /// In en, this message translates to:
  /// **'Done by'**
  String get canvasReportBy;

  /// 汇报「谁做的」：一个人，没有名字
  ///
  /// In en, this message translates to:
  /// **'Someone'**
  String get canvasReportBySomeone;

  /// 汇报「谁做的」：一个程序
  ///
  /// In en, this message translates to:
  /// **'A program'**
  String get canvasReportByProgram;

  /// 汇报「会话」下面的小字
  ///
  /// In en, this message translates to:
  /// **'Device offline'**
  String get canvasSessionDeviceOffline;

  /// 汇报「会话」下面的小字
  ///
  /// In en, this message translates to:
  /// **'Still open'**
  String get canvasSessionOpen;

  /// 汇报「会话」下面的小字
  ///
  /// In en, this message translates to:
  /// **'Ended'**
  String get canvasSessionEnded;

  /// 汇报里的一行的名字
  ///
  /// In en, this message translates to:
  /// **'Session'**
  String get canvasReportSession;

  /// 汇报里的一行的名字（git 提交）
  ///
  /// In en, this message translates to:
  /// **'Commit'**
  String get canvasReportCommit;

  /// 汇报的小标签：个人层的记录
  ///
  /// In en, this message translates to:
  /// **'Personal'**
  String get canvasReportPersonal;

  /// 汇报顶上的小字
  ///
  /// In en, this message translates to:
  /// **'Report on this'**
  String get canvasReportTitle;

  /// 汇报里链接前的小标签
  ///
  /// In en, this message translates to:
  /// **'File'**
  String get canvasLinkFile;

  /// 汇报里链接前的小标签
  ///
  /// In en, this message translates to:
  /// **'Link'**
  String get canvasLinkUrl;

  /// 汇报里文件链接右边（电脑上）
  ///
  /// In en, this message translates to:
  /// **'Open ›'**
  String get canvasOpenHere;

  /// 汇报里文件链接右边（手机、平板）
  ///
  /// In en, this message translates to:
  /// **'Open in reader ›'**
  String get canvasOpenInReader;

  /// 汇报里网址链接右边
  ///
  /// In en, this message translates to:
  /// **'Open in browser ›'**
  String get canvasOpenInBrowser;

  /// 画布名旁边 ▾ 的提示
  ///
  /// In en, this message translates to:
  /// **'Switch canvas'**
  String get canvasSwitch;

  /// 画布页左上角返回的提示
  ///
  /// In en, this message translates to:
  /// **'Back to Overview'**
  String get canvasBackToOverview;

  /// 画布页右上角菜单的提示
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get canvasMore;

  /// 菜单项和按钮
  ///
  /// In en, this message translates to:
  /// **'Put back in main window'**
  String get canvasAttach;

  /// 菜单项
  ///
  /// In en, this message translates to:
  /// **'Open in its own window'**
  String get canvasDetach;

  /// No description provided for @canvasPageError.
  ///
  /// In en, this message translates to:
  /// **'The canvas page hit an error. Close it and open it again.'**
  String get canvasPageError;

  /// 主窗口里画布那块
  ///
  /// In en, this message translates to:
  /// **'The canvas is in its own window'**
  String get canvasAwayInWindow;

  /// 按钮
  ///
  /// In en, this message translates to:
  /// **'Go to window'**
  String get canvasRaise;

  /// 文档页顶栏左边的按钮（提示和读屏）
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get viewDocBack;

  /// 文档页顶栏：看标题目录
  ///
  /// In en, this message translates to:
  /// **'Outline'**
  String get viewDocOutline;

  /// 文档页顶栏：看这份文档的卡片
  ///
  /// In en, this message translates to:
  /// **'Card'**
  String get viewDocCard;

  /// 文档页顶栏：请会话里的 AI 工具写一张卡片
  ///
  /// In en, this message translates to:
  /// **'Make a card'**
  String get viewDocAskCard;

  /// 文档页顶栏：取预览图的原图
  ///
  /// In en, this message translates to:
  /// **'Original'**
  String get viewDocOriginal;

  /// 文档页顶栏、视频页、分享链接提示条上的按钮
  ///
  /// In en, this message translates to:
  /// **'Share'**
  String get viewDocShare;

  /// 网页顶栏：前进一页
  ///
  /// In en, this message translates to:
  /// **'Forward'**
  String get viewDocForward;

  /// 网页顶栏：用系统浏览器打开
  ///
  /// In en, this message translates to:
  /// **'Open in browser'**
  String get viewDocBrowser;

  /// 电脑上文档页顶栏：用电脑上能打开它的程序打开这个文件
  ///
  /// In en, this message translates to:
  /// **'Open with another app'**
  String get viewDocOutside;

  /// 画布顶栏
  ///
  /// In en, this message translates to:
  /// **'Fit to window'**
  String get viewDocFit;

  /// 文档页顶栏：外观
  ///
  /// In en, this message translates to:
  /// **'Appearance'**
  String get viewDocLook;

  /// 文档页顶栏右边：关掉整个浏览器
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get viewDocDone;

  /// 文档页上的按钮：现在就去取一次
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get viewDocRefresh;

  /// 文档页的状态行（规格 2026-12-21-rapp-live-doc-design.md §6.3）；time 是 12:03，不是今天的是 12-18 12:03
  ///
  /// In en, this message translates to:
  /// **'Updated {time} · on {device}'**
  String viewLiveUpdated(String time, String device);

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'This phone is offline. Showing the {time} version.'**
  String viewLiveNoNet(String time);

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'{device} is offline. Showing the {time} version.'**
  String viewLiveOffline(String device, String time);

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Updating…'**
  String get viewLiveCatching;

  /// 同上：10 秒还没补齐
  ///
  /// In en, this message translates to:
  /// **'Still updating'**
  String get viewLiveLate;

  /// 同上：看着看着组件关了
  ///
  /// In en, this message translates to:
  /// **'Automatic updates are off'**
  String get viewLiveOff;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'The file is gone. This is the last version.'**
  String get viewLiveGone;

  /// 同上：交出这个文件的终端
  ///
  /// In en, this message translates to:
  /// **'That terminal has ended, so updates have stopped'**
  String get viewLiveEnded;

  /// 同上：超过 2 MB
  ///
  /// In en, this message translates to:
  /// **'The file is now too big to update here'**
  String get viewLiveTooBig;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Log in to {device} to get automatic updates'**
  String viewLiveLogin(String device);

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'This file has Git conflicts. Fix them on the computer.'**
  String get viewLiveGit;

  /// 文档里的小条：变在屏幕外
  ///
  /// In en, this message translates to:
  /// **'1 change below'**
  String get viewLiveBelowOne;

  /// 同上；n 由页面换成个数
  ///
  /// In en, this message translates to:
  /// **'{n} changes below'**
  String viewLiveBelowMany(String n);

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'1 change above'**
  String get viewLiveAboveOne;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'{n} changes above'**
  String viewLiveAboveMany(String n);

  /// 为什么现在不能请会话写卡片
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the other device'**
  String get viewBesideOffline;

  /// No description provided for @viewSessionEnded.
  ///
  /// In en, this message translates to:
  /// **'That session has ended'**
  String get viewSessionEnded;

  /// No description provided for @viewBesideNoAiTool.
  ///
  /// In en, this message translates to:
  /// **'That session has no AI tool that can write a card'**
  String get viewBesideNoAiTool;

  /// No description provided for @viewBesideAnswerFirst.
  ///
  /// In en, this message translates to:
  /// **'It\'s waiting for your answer. Answer it first.'**
  String get viewBesideAnswerFirst;

  /// No description provided for @viewBesideBadName.
  ///
  /// In en, this message translates to:
  /// **'This file name can\'t go into a command'**
  String get viewBesideBadName;

  /// No description provided for @viewBesideUpgrade.
  ///
  /// In en, this message translates to:
  /// **'The other device needs rApp {version} or later to write cards'**
  String viewBesideUpgrade(String version);

  /// No description provided for @viewBesideBusy.
  ///
  /// In en, this message translates to:
  /// **'That session is busy. Try again in a moment.'**
  String get viewBesideBusy;

  /// No description provided for @viewBesideTyped.
  ///
  /// In en, this message translates to:
  /// **'Someone typed in that session. Ask there.'**
  String get viewBesideTyped;

  /// No description provided for @viewBesideFailed.
  ///
  /// In en, this message translates to:
  /// **'That didn\'t work. Check the session.'**
  String get viewBesideFailed;

  /// No description provided for @viewCardAsked.
  ///
  /// In en, this message translates to:
  /// **'Asked for a card. It shows up here when it\'s ready.'**
  String get viewCardAsked;

  /// No description provided for @viewCardNotYet.
  ///
  /// In en, this message translates to:
  /// **'The card isn\'t ready yet. You can check the session.'**
  String get viewCardNotYet;

  /// No description provided for @viewNotOpened.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t open it'**
  String get viewNotOpened;

  /// No description provided for @viewNotShared.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t share it'**
  String get viewNotShared;

  /// 文档里点的链接指到目录外面
  ///
  /// In en, this message translates to:
  /// **'This link can\'t open here'**
  String get viewLinkLeadsOut;

  /// 文档里点的链接指的文件没取到本机
  ///
  /// In en, this message translates to:
  /// **'This file wasn\'t fetched'**
  String get viewLinkNotFetched;

  /// No description provided for @viewLinkCannot.
  ///
  /// In en, this message translates to:
  /// **'Share links can\'t be made for this kind of file yet'**
  String get viewLinkCannot;

  /// No description provided for @viewLinkFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t make a share link'**
  String get viewLinkFailed;

  /// No description provided for @viewLinkTooBig.
  ///
  /// In en, this message translates to:
  /// **'This file is too big. Web pages can be up to 25 MB, pictures and videos up to 50 MB.'**
  String get viewLinkTooBig;

  /// name 是文件名
  ///
  /// In en, this message translates to:
  /// **'{name} is too big. Web pages can be up to 25 MB, pictures and videos up to 50 MB.'**
  String viewLinkTooBigNamed(String name);

  /// No description provided for @viewLinkOldPeer.
  ///
  /// In en, this message translates to:
  /// **'The other device needs a newer rApp to make share links'**
  String get viewLinkOldPeer;

  /// No description provided for @viewLinkOldService.
  ///
  /// In en, this message translates to:
  /// **'This device\'s rApp service is too old. Restart rApp and try again.'**
  String get viewLinkOldService;

  /// No description provided for @viewLinkBadKey.
  ///
  /// In en, this message translates to:
  /// **'The share link key is wrong. Change it in the center service settings.'**
  String get viewLinkBadKey;

  /// No description provided for @viewLinkNotWorker.
  ///
  /// In en, this message translates to:
  /// **'The share link service address is wrong. Change it in the center service settings.'**
  String get viewLinkNotWorker;

  /// No description provided for @viewLinkNoWorker.
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the share link service'**
  String get viewLinkNoWorker;

  /// No description provided for @viewLinkWorkerFailed.
  ///
  /// In en, this message translates to:
  /// **'The share link service had an error. Try again later.'**
  String get viewLinkWorkerFailed;

  /// No description provided for @viewLinkBadSettings.
  ///
  /// In en, this message translates to:
  /// **'The share link settings are wrong. Change them in the center service settings.'**
  String get viewLinkBadSettings;

  /// No description provided for @viewLinkNotListed.
  ///
  /// In en, this message translates to:
  /// **'This file is no longer in the list. Wait a moment and tap again.'**
  String get viewLinkNotListed;

  /// No description provided for @viewLinkCopied.
  ///
  /// In en, this message translates to:
  /// **'Link copied'**
  String get viewLinkCopied;

  /// No description provided for @viewLinkCopiedExpires.
  ///
  /// In en, this message translates to:
  /// **'Link copied. It stops working in {days, plural, =1{1 day} other{{days} days}}.'**
  String viewLinkCopiedExpires(int days);

  /// No description provided for @viewLinkMaking.
  ///
  /// In en, this message translates to:
  /// **'Making a share link…'**
  String get viewLinkMaking;

  /// 「分享」菜单里的一项
  ///
  /// In en, this message translates to:
  /// **'Share file'**
  String get viewShareFile;

  /// 「分享」菜单里的一项（术语表 #78）
  ///
  /// In en, this message translates to:
  /// **'Share link'**
  String get viewShareLink;

  /// 点别的设备的 localhost 链接时，临时借端口
  ///
  /// In en, this message translates to:
  /// **'Borrowing port {port}…'**
  String viewLeasing(String port);

  /// device 是设备名
  ///
  /// In en, this message translates to:
  /// **'This address is on {device}. It can\'t open here.'**
  String viewLoopbackOn(String device);

  /// No description provided for @viewLoopback.
  ///
  /// In en, this message translates to:
  /// **'This address is on that device. It can\'t open here.'**
  String get viewLoopback;

  /// 说这份副本是什么时候的；time 是 13:20 这样的时刻
  ///
  /// In en, this message translates to:
  /// **'This copy was sent here on {month}/{day} at {time}'**
  String viewGotSent(String month, String day, String time);

  /// 同上，是本机去取的
  ///
  /// In en, this message translates to:
  /// **'This copy was fetched on {month}/{day} at {time}'**
  String viewGotFetched(String month, String day, String time);

  /// No description provided for @viewRunnable.
  ///
  /// In en, this message translates to:
  /// **'This file can run, so it wasn\'t opened'**
  String get viewRunnable;

  /// No description provided for @viewRevealed.
  ///
  /// In en, this message translates to:
  /// **'This format can\'t be opened. It\'s shown in its folder, so you can save it elsewhere.'**
  String get viewRevealed;

  /// No description provided for @viewNoApp.
  ///
  /// In en, this message translates to:
  /// **'No app can open it'**
  String get viewNoApp;

  /// No description provided for @viewVideoPreview.
  ///
  /// In en, this message translates to:
  /// **'Video preview'**
  String get viewVideoPreview;

  /// 预览视频的大小和原视频的大小，如 12 MB
  ///
  /// In en, this message translates to:
  /// **'{size} (original {orig})'**
  String viewVideoSizeOrig(String size, String orig);

  /// No description provided for @viewNoPlayer.
  ///
  /// In en, this message translates to:
  /// **'No app can play it'**
  String get viewNoPlayer;

  /// No description provided for @viewVideoGot.
  ///
  /// In en, this message translates to:
  /// **'Got the original video'**
  String get viewVideoGot;

  /// 按钮
  ///
  /// In en, this message translates to:
  /// **'Play'**
  String get viewVideoPlay;

  /// 按钮：取原视频
  ///
  /// In en, this message translates to:
  /// **'Original video'**
  String get viewVideoOriginal;

  /// 按钮：让文件所在的设备自己打开它
  ///
  /// In en, this message translates to:
  /// **'Open on that device'**
  String get viewOpenThere;

  /// 取原文件前问一句；size 如 340 MB
  ///
  /// In en, this message translates to:
  /// **'{name} is {size}'**
  String viewOriginalSize(String name, String size);

  /// No description provided for @viewDownloadAnyway.
  ///
  /// In en, this message translates to:
  /// **'Download anyway'**
  String get viewDownloadAnyway;

  /// No description provided for @viewGone.
  ///
  /// In en, this message translates to:
  /// **'The file is gone'**
  String get viewGone;

  /// No description provided for @viewPreviewPicture.
  ///
  /// In en, this message translates to:
  /// **'Picture preview'**
  String get viewPreviewPicture;

  /// No description provided for @viewPreviewPictureOrig.
  ///
  /// In en, this message translates to:
  /// **'Picture preview · original {size}'**
  String viewPreviewPictureOrig(String size);

  /// No description provided for @viewOpening.
  ///
  /// In en, this message translates to:
  /// **'Opening…'**
  String get viewOpening;

  /// No description provided for @viewCantOpenFormat.
  ///
  /// In en, this message translates to:
  /// **'This format can\'t be opened'**
  String get viewCantOpenFormat;

  /// No description provided for @viewSaveHint.
  ///
  /// In en, this message translates to:
  /// **'Save it as a file, then open it in another app.'**
  String get viewSaveHint;

  /// 按钮
  ///
  /// In en, this message translates to:
  /// **'Save as file'**
  String get viewSaveAs;

  /// No description provided for @viewBadPicture.
  ///
  /// In en, this message translates to:
  /// **'This picture can\'t be opened'**
  String get viewBadPicture;

  /// 卡片或大纲上方：写完以后文档又改过
  ///
  /// In en, this message translates to:
  /// **'The document changed after this was written'**
  String get viewDocChanged;

  /// 确认框标题
  ///
  /// In en, this message translates to:
  /// **'Clear web data?'**
  String get viewWebDataAsk;

  /// No description provided for @viewWebDataLogout.
  ///
  /// In en, this message translates to:
  /// **'You\'ll be signed out of web pages'**
  String get viewWebDataLogout;

  /// 确认框按钮
  ///
  /// In en, this message translates to:
  /// **'Clear'**
  String get viewWebDataClear;

  /// No description provided for @viewWebDataCleared.
  ///
  /// In en, this message translates to:
  /// **'Web data cleared'**
  String get viewWebDataCleared;

  /// No description provided for @viewWebDataNotCleared.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t clear it'**
  String get viewWebDataNotCleared;

  /// 设置里的一行
  ///
  /// In en, this message translates to:
  /// **'Clear web data'**
  String get viewWebDataRow;

  /// No description provided for @viewWebDataNoKeep.
  ///
  /// In en, this message translates to:
  /// **'Web pages on this device don\'t keep sign-ins. They\'re cleared when you close the browser.'**
  String get viewWebDataNoKeep;

  /// Markdown 勾选框的读屏名
  ///
  /// In en, this message translates to:
  /// **'Checked'**
  String get viewChecked;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Not checked'**
  String get viewUnchecked;

  /// 文档里的图没取到
  ///
  /// In en, this message translates to:
  /// **'Missing picture: {name}'**
  String viewNoPicture(String name);

  /// 手机卡片：按下时那一问已经过去了
  ///
  /// In en, this message translates to:
  /// **'It\'s no longer waiting on this question'**
  String get replyGone;

  /// 手机卡片：回复没成功
  ///
  /// In en, this message translates to:
  /// **'Didn\'t work. Go in and look'**
  String get replyGoLook;

  /// 手机卡片：会话太旧，不能在卡片上答
  ///
  /// In en, this message translates to:
  /// **'This session started before the update. Go in and look'**
  String get replyOldRun;

  /// 手机卡片：连不上中枢（A）或设备离线，没有发出去。A 是那台中枢电脑的代号，照抄
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach A. Not sent'**
  String get replyNoLink;

  /// 手机会话底栏：会话在等卡片上的问题时说话不发
  ///
  /// In en, this message translates to:
  /// **'Use the buttons on the card above first'**
  String get replyCardFirst;

  /// 手机卡片：说的话已经发出
  ///
  /// In en, this message translates to:
  /// **'Sent'**
  String get replySent;

  /// 计划审阅卡片：要点是 AI 自己写的
  ///
  /// In en, this message translates to:
  /// **'Points it wrote itself · Tap the text above to read it all'**
  String get replySourceAgent;

  /// 计划审阅卡片：要点是从计划原文里摘的
  ///
  /// In en, this message translates to:
  /// **'Taken from the plan · Tap the text above to read it all'**
  String get replySourceRule;

  /// 卡片：按了拒绝以后
  ///
  /// In en, this message translates to:
  /// **'Denied'**
  String get replyDenied;

  /// 卡片：按了允许以后
  ///
  /// In en, this message translates to:
  /// **'Allowed'**
  String get replyAllowed;

  /// 卡片按钮：打开这个会话看
  ///
  /// In en, this message translates to:
  /// **'Go in'**
  String get replyGoIn;

  /// 确认框按钮（不说这一次还是以后）
  ///
  /// In en, this message translates to:
  /// **'Allow'**
  String get replyAllow;

  /// 选项卡片：按了第 n 个选项以后
  ///
  /// In en, this message translates to:
  /// **'Answered {n}'**
  String replyAnswered(String n);

  /// 计划审阅卡片：按住说要改什么
  ///
  /// In en, this message translates to:
  /// **'Ask for changes'**
  String get replyRevise;

  /// 计划审阅卡片按钮
  ///
  /// In en, this message translates to:
  /// **'Approve'**
  String get replyApprove;

  /// 计划审阅卡片：按了同意以后
  ///
  /// In en, this message translates to:
  /// **'Approved'**
  String get replyApproved;

  /// 做完了的卡片：按住说一句
  ///
  /// In en, this message translates to:
  /// **'Say something'**
  String get replySay;

  /// 做完了的卡片按钮
  ///
  /// In en, this message translates to:
  /// **'Got it'**
  String get replyGotIt;

  /// rapp 卡片：拒绝旁边的输入框提示
  ///
  /// In en, this message translates to:
  /// **'Say why, if you like'**
  String get replyDenyHint;

  /// 手机会话底部的语音按钮（文字终端）
  ///
  /// In en, this message translates to:
  /// **'Hold to talk and reply'**
  String get replyBarVoice;

  /// 手机会话底部的语音按钮（像素终端），术语：按住说话
  ///
  /// In en, this message translates to:
  /// **'Hold to talk'**
  String get replyBarPicture;

  /// 手机会话底部 ＋ 按钮的无障碍标签
  ///
  /// In en, this message translates to:
  /// **'Add attachment'**
  String get replyAttach;

  /// rapp 卡片的警示条：这一类命令每次都要人点
  ///
  /// In en, this message translates to:
  /// **'Always asks'**
  String get replyAlwaysAsk;

  /// Codex / dsh 的确认卡片
  ///
  /// In en, this message translates to:
  /// **'The command may not show in full. Go in and look before you answer'**
  String get replyMaybeCut;

  /// Gemini CLI 要改文件的卡片：手机上只有「拒绝」，允许要进去看过再按
  ///
  /// In en, this message translates to:
  /// **'Changes to files are answered in the session, after you look'**
  String get replyEditGoIn;

  /// Claude Code 启动时问信不信任目录
  ///
  /// In en, this message translates to:
  /// **'Trust this folder? Then Claude Code can read, change and run the files here'**
  String get replyTrustFolder;

  /// 同上，按钮上面的提示
  ///
  /// In en, this message translates to:
  /// **'If you deny, Claude Code quits'**
  String get replyTrustDenyNote;

  /// OpenCode 的确认卡片
  ///
  /// In en, this message translates to:
  /// **'Denying also denies the other requests waiting in this session'**
  String get replyDenyAllNote;

  /// OpenCode 的确认卡片：命令太长
  ///
  /// In en, this message translates to:
  /// **'The command doesn\'t fit here. To allow it, go in and read it all first.'**
  String get replyCutNote;

  /// OpenCode 的「总是允许」范围卡片
  ///
  /// In en, this message translates to:
  /// **'The command, or what won\'t be asked again, doesn\'t fit here. To always allow, go in and read it all first.'**
  String get replyScopeNote;

  /// OpenCode 改文件的确认卡片
  ///
  /// In en, this message translates to:
  /// **'It may change several files at once, and only one shows here. To allow it, go in and read it all first.'**
  String get replyEditNote;

  /// OpenCode：按了总是允许，先看它会放行哪些
  ///
  /// In en, this message translates to:
  /// **'Checking what it covers'**
  String get replyCheckingScope;

  /// OpenCode 卡片按钮（中文和共用词「允许这一次」不同，照原样）
  ///
  /// In en, this message translates to:
  /// **'Allow once'**
  String get replyAllowOnce;

  /// 卡片：按了程序自己的按钮以后；label 是远端屏幕上的按钮名，不译
  ///
  /// In en, this message translates to:
  /// **'Pressed {label}'**
  String replyPressed(String label);

  /// OpenCode 范围卡片按钮
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get replyBack;

  /// 按了返回以后
  ///
  /// In en, this message translates to:
  /// **'Went back'**
  String get replyWentBack;

  /// OpenCode 范围卡片：确认总是允许
  ///
  /// In en, this message translates to:
  /// **'Yes, always allow'**
  String get replyConfirmAlways;

  /// OpenCode 范围卡片的标题，下面是范围
  ///
  /// In en, this message translates to:
  /// **'Won\'t ask again in this project:'**
  String get replyNeverAskInProject;

  /// OpenCode 范围卡片；command 是命令原文
  ///
  /// In en, this message translates to:
  /// **'Once you confirm, this runs right away: {command}'**
  String replyRunsNow(String command);

  /// 确认卡片的警示条标签
  ///
  /// In en, this message translates to:
  /// **'Can\'t undo'**
  String get replyCantUndo;

  /// 确认卡片：用人话说命令要做什么
  ///
  /// In en, this message translates to:
  /// **'Wants to run tests'**
  String get replyPlainTest;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Wants to build'**
  String get replyPlainBuild;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Wants to commit changes'**
  String get replyPlainCommit;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Wants to push changes to the remote'**
  String get replyPlainPush;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Wants to delete files'**
  String get replyPlainDelete;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Wants to install dependencies'**
  String get replyPlainInstall;

  /// 同上（改文件的工具）
  ///
  /// In en, this message translates to:
  /// **'Wants to change files'**
  String get replyPlainEdit;

  /// 同上（读文件的工具）
  ///
  /// In en, this message translates to:
  /// **'Wants to read files'**
  String get replyPlainRead;

  /// 警示条「撤不回」后面的原因
  ///
  /// In en, this message translates to:
  /// **'Deleted files can\'t be brought back'**
  String get replyRiskDeleted;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Once pushed, it can\'t be taken back'**
  String get replyRiskPushed;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Once published, it can\'t be taken back'**
  String get replyRiskPublished;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Undoing a merge takes another step'**
  String get replyRiskMerged;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Others can see a release right away'**
  String get replyRiskReleased;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Once the request is sent, it can\'t be taken back'**
  String get replyRiskRequest;

  /// 同上
  ///
  /// In en, this message translates to:
  /// **'Deleted data can\'t be brought back'**
  String get replyRiskData;

  /// 做完了的卡片没有消息时的一行；术语表 #23
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get replyDone;

  /// 手机首页卡片：AI 出了计划、等你批准时的那一行
  ///
  /// In en, this message translates to:
  /// **'Made a plan. Waiting for your OK.'**
  String get homePlanWaiting;

  /// 手机首页卡片：程序没给消息时的那一行
  ///
  /// In en, this message translates to:
  /// **'It didn\'t say what it needs. Tap the words above to look.'**
  String get homeGoLook;

  /// 手机首页卡片的类别：在等确认框
  ///
  /// In en, this message translates to:
  /// **'Waiting for your OK'**
  String get homeWhatPermission;

  /// 手机首页卡片的类别：程序在问你
  ///
  /// In en, this message translates to:
  /// **'Asking you'**
  String get homeWhatQuestion;

  /// 手机首页卡片的类别：要登录
  ///
  /// In en, this message translates to:
  /// **'Needs sign-in'**
  String get homeWhatAuth;

  /// 手机首页卡片的类别：其他在等你的
  ///
  /// In en, this message translates to:
  /// **'Waiting for you'**
  String get homeWhatWaiting;

  /// 手机首页卡片的类别：会话断开了
  ///
  /// In en, this message translates to:
  /// **'Disconnected'**
  String get homeWhatDisconnected;

  /// 手机首页卡片的类别：设备要输设备密码
  ///
  /// In en, this message translates to:
  /// **'Needs password'**
  String get homeWhatPassword;

  /// 手机首页卡片的类别：设备离线
  ///
  /// In en, this message translates to:
  /// **'Offline'**
  String get homeWhatOffline;

  /// 手机首页卡片的类别：资源（内存、磁盘…）提醒
  ///
  /// In en, this message translates to:
  /// **'Resources'**
  String get homeWhatResource;

  /// 手机首页卡片的类别：AI 额度快用完
  ///
  /// In en, this message translates to:
  /// **'AI quota'**
  String get homeWhatAiQuota;

  /// 手机首页卡片的类别：项目最低档模型提醒
  ///
  /// In en, this message translates to:
  /// **'Model'**
  String get homeWhatModel;

  /// 手机首页卡片的类别：AI 工具因为没选模型没开起来
  ///
  /// In en, this message translates to:
  /// **'Pick a model'**
  String get homeWhatPickModel;

  /// 手机首页卡片的类别：常驻终端设备没再自动重开
  ///
  /// In en, this message translates to:
  /// **'Didn\'t reopen on its own'**
  String get homeWhatNotReopened;

  /// 手机首页卡片的类别：出错了（术语表 #22）
  ///
  /// In en, this message translates to:
  /// **'Error'**
  String get homeWhatError;

  /// 手机首页卡片的类别：做完了（术语表 #23）
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get homeWhatDone;

  /// 手机首页卡片的类别：中心服务来的消息
  ///
  /// In en, this message translates to:
  /// **'Message'**
  String get homeWhatMessage;

  /// 手机首页卡片：出错了、程序没给消息时的那一行
  ///
  /// In en, this message translates to:
  /// **'Something went wrong.'**
  String get homeErrorLine;

  /// 手机首页卡片：做完了、程序没给消息时的那一行
  ///
  /// In en, this message translates to:
  /// **'Done.'**
  String get homeDoneLine;

  /// 手机首页最下面的按住说话：话交给助理
  ///
  /// In en, this message translates to:
  /// **'Hold to talk to the assistant'**
  String get homeHoldAssistant;

  /// 手机首页最下面的按住说话：改卡片上的计划
  ///
  /// In en, this message translates to:
  /// **'Hold to talk to change this plan'**
  String get homeHoldRevise;

  /// 手机首页最下面的按住说话：回卡片一句
  ///
  /// In en, this message translates to:
  /// **'Hold to talk to reply'**
  String get homeHoldSay;

  /// 手机首页最下面左边那个小方块：助理
  ///
  /// In en, this message translates to:
  /// **'Assistant'**
  String get homeAssistantShort;

  /// 手机首页第二行：几个在干活
  ///
  /// In en, this message translates to:
  /// **'{n, plural, other{{n} working}}'**
  String homeBusy(int n);

  /// 手机首页第二行：做完几件
  ///
  /// In en, this message translates to:
  /// **'{n, plural, other{{n} done}}'**
  String homeDoneCount(int n);

  /// 手机首页大标题：没有等你的
  ///
  /// In en, this message translates to:
  /// **'Nothing is waiting for you.'**
  String get homeNothingWaiting;

  /// 手机首页大标题：几件等你；数字用醒目的颜色，所以句子里要有这个数字
  ///
  /// In en, this message translates to:
  /// **'{n, plural, other{{n} waiting for you}}'**
  String homeWaitingCount(int n);

  /// 手机首页：点一下回到刚才看的会话
  ///
  /// In en, this message translates to:
  /// **'You were just in: {name}'**
  String homeCameFrom(String name);

  /// 手机首页：等你的那一列还有几件没列出，点开看全部
  ///
  /// In en, this message translates to:
  /// **'{n, plural, other{{n} more}}'**
  String homeMoreItems(int n);

  /// 手机首页：什么都没有时，下面列设备的小标题
  ///
  /// In en, this message translates to:
  /// **'My devices'**
  String get homeMyDevices;

  /// 手机首页定时任务卡片的按钮：不要这个定时任务
  ///
  /// In en, this message translates to:
  /// **'Decline'**
  String get homeCronReject;

  /// 手机首页定时任务卡片的按钮：去 Host 设置看
  ///
  /// In en, this message translates to:
  /// **'Take a look'**
  String get homeCronLook;

  /// 手机首页在干活的一行：干了多久；time 是 homeUnderAMinute / homeMinutes / homeHours
  ///
  /// In en, this message translates to:
  /// **'Working for {time}'**
  String homeWorkedFor(String time);

  /// 手机首页小标题：在干活的（术语表 #20）
  ///
  /// In en, this message translates to:
  /// **'Working'**
  String get homeWorkingHeading;

  /// 手机首页在干活的那一列还有几个没列出
  ///
  /// In en, this message translates to:
  /// **'{n, plural, other{{n} more}}'**
  String homeRestWorking(int n);

  /// 手机首页小标题：画布（术语表 #46）
  ///
  /// In en, this message translates to:
  /// **'Canvases'**
  String get homeCanvases;

  /// 手机首页画布那一列还有几个没列出
  ///
  /// In en, this message translates to:
  /// **'{n, plural, other{{n} more}}'**
  String homeMoreCanvases(int n);

  /// 手机首页小标题：做完了还没看的
  ///
  /// In en, this message translates to:
  /// **'Done, not seen yet'**
  String get homeDoneUnseenHeading;

  /// 干了多久：不到 1 分钟
  ///
  /// In en, this message translates to:
  /// **'under a minute'**
  String get homeUnderAMinute;

  /// 干了多久：几分钟
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 minute} other{{n} minutes}}'**
  String homeMinutes(int n);

  /// 干了多久：几小时
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 hour} other{{n} hours}}'**
  String homeHours(int n);

  /// 「新建布局 ▾」菜单里的预设
  ///
  /// In en, this message translates to:
  /// **'One cell'**
  String get layoutAreaPresetOne;

  /// No description provided for @layoutAreaPresetLeftRight.
  ///
  /// In en, this message translates to:
  /// **'Left and right'**
  String get layoutAreaPresetLeftRight;

  /// No description provided for @layoutAreaPresetTopBottom.
  ///
  /// In en, this message translates to:
  /// **'Top and bottom'**
  String get layoutAreaPresetTopBottom;

  /// No description provided for @layoutAreaPresetQuad.
  ///
  /// In en, this message translates to:
  /// **'Four cells'**
  String get layoutAreaPresetQuad;

  /// No description provided for @layoutAreaPresetLeftOneRightTwo.
  ///
  /// In en, this message translates to:
  /// **'One left, two right'**
  String get layoutAreaPresetLeftOneRightTwo;

  /// No description provided for @layoutAreaNoLayout.
  ///
  /// In en, this message translates to:
  /// **'No layout'**
  String get layoutAreaNoLayout;

  /// No description provided for @layoutAreaNewMenu.
  ///
  /// In en, this message translates to:
  /// **'New layout ▾'**
  String get layoutAreaNewMenu;

  /// 读屏念的按钮名
  ///
  /// In en, this message translates to:
  /// **'New layout'**
  String get layoutAreaNew;

  /// 会话列表里布局那一组的标题
  ///
  /// In en, this message translates to:
  /// **'Layouts'**
  String get layoutAreaTitle;

  /// 一格的 ⋯ 菜单
  ///
  /// In en, this message translates to:
  /// **'Swap…'**
  String get layoutCellMenuSwap;

  /// No description provided for @layoutCellMenuSplitRow.
  ///
  /// In en, this message translates to:
  /// **'Split left and right'**
  String get layoutCellMenuSplitRow;

  /// No description provided for @layoutCellMenuSplitColumn.
  ///
  /// In en, this message translates to:
  /// **'Split top and bottom'**
  String get layoutCellMenuSplitColumn;

  /// No description provided for @layoutCellMenuMerge.
  ///
  /// In en, this message translates to:
  /// **'Merge with the next cell'**
  String get layoutCellMenuMerge;

  /// No description provided for @layoutCellMenuRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove this cell'**
  String get layoutCellMenuRemove;

  /// No description provided for @layoutCellMenuClear.
  ///
  /// In en, this message translates to:
  /// **'Clear this cell'**
  String get layoutCellMenuClear;

  /// 一格里还没有会话时
  ///
  /// In en, this message translates to:
  /// **'Open the left panel and pick a session, or open an app on a device.'**
  String get layoutCellBodyEmpty;

  /// No description provided for @layoutCellBodyOpenPanel.
  ///
  /// In en, this message translates to:
  /// **'Open panel'**
  String get layoutCellBodyOpenPanel;

  /// No description provided for @layoutCellBodyConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting'**
  String get layoutCellBodyConnecting;

  /// No description provided for @layoutCellBodyOwnWindow.
  ///
  /// In en, this message translates to:
  /// **'{app} is in its own window · {device}'**
  String layoutCellBodyOwnWindow(String app, String device);

  /// No description provided for @layoutCellBodyFocusWindow.
  ///
  /// In en, this message translates to:
  /// **'Go to window'**
  String get layoutCellBodyFocusWindow;

  /// No description provided for @layoutCellBodyAttach.
  ///
  /// In en, this message translates to:
  /// **'Back to main window'**
  String get layoutCellBodyAttach;

  /// No description provided for @layoutCellBodyEndSession.
  ///
  /// In en, this message translates to:
  /// **'End session'**
  String get layoutCellBodyEndSession;

  /// No description provided for @layoutCellBodyEndTerminal.
  ///
  /// In en, this message translates to:
  /// **'End terminal'**
  String get layoutCellBodyEndTerminal;

  /// 布局卡片第二行：几格
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 cell} other{{n} cells}}'**
  String layoutCardCells(int n);

  /// 布局卡片第二行里设备名之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get layoutCardNameSeparator;

  /// No description provided for @layoutCardDuplicate.
  ///
  /// In en, this message translates to:
  /// **'Duplicate'**
  String get layoutCardDuplicate;

  /// No description provided for @layoutCardDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete…'**
  String get layoutCardDelete;

  /// No description provided for @layoutCardDeleteFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t delete: {error}'**
  String layoutCardDeleteFailed(String error);

  /// 读屏念的卡片
  ///
  /// In en, this message translates to:
  /// **'Layout {title}, {second}'**
  String layoutCardSpoken(String title, String second);

  /// No description provided for @layoutCardDeleteTitle.
  ///
  /// In en, this message translates to:
  /// **'Delete layout “{name}”?'**
  String layoutCardDeleteTitle(String name);

  /// No description provided for @layoutCardDeleteBody.
  ///
  /// In en, this message translates to:
  /// **'Its sessions stay open.'**
  String get layoutCardDeleteBody;

  /// No description provided for @layoutCardDeleteOk.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get layoutCardDeleteOk;

  /// 读屏念的：放大一格时角上的小地图
  ///
  /// In en, this message translates to:
  /// **'Back to layout'**
  String get layoutStageBackToLayout;

  /// No description provided for @layoutStageOffline.
  ///
  /// In en, this message translates to:
  /// **'Offline · {device}'**
  String layoutStageOffline(String device);

  /// 读屏念的
  ///
  /// In en, this message translates to:
  /// **'Cell {n} menu'**
  String layoutStageCellMenu(String n);

  /// 空的一格
  ///
  /// In en, this message translates to:
  /// **'Add a session'**
  String get layoutStagePlace;

  /// 终端已结束的一格，后面跟「重开」按钮
  ///
  /// In en, this message translates to:
  /// **'Ended · '**
  String get layoutStageEnded;

  /// No description provided for @layoutStageReopen.
  ///
  /// In en, this message translates to:
  /// **'Reopen'**
  String get layoutStageReopen;

  /// No description provided for @layoutStageSmall.
  ///
  /// In en, this message translates to:
  /// **'Shown smaller · tap to zoom'**
  String get layoutStageSmall;

  /// No description provided for @sessionPickerNone.
  ///
  /// In en, this message translates to:
  /// **'No open sessions yet'**
  String get sessionPickerNone;

  /// 选会话放进一格的对话框标题
  ///
  /// In en, this message translates to:
  /// **'Put in cell {n}'**
  String sessionPickerInto(String n);

  /// 会话 ⋯ 菜单的「布局」组
  ///
  /// In en, this message translates to:
  /// **'Put in cell {n} · {title}'**
  String layoutPeekInto(String n, String title);

  /// 上一条里一格没有会话时的标题
  ///
  /// In en, this message translates to:
  /// **'empty'**
  String get layoutPeekEmpty;

  /// 布局没起名时按规则给的名字
  ///
  /// In en, this message translates to:
  /// **'{dir} · {n, plural, =1{1 terminal} other{{n} terminals}}'**
  String layoutModelAutoTerminals(String dir, int n);

  /// No description provided for @layoutModelAutoSessions.
  ///
  /// In en, this message translates to:
  /// **'{dir} · {n, plural, =1{1 session} other{{n} sessions}}'**
  String layoutModelAutoSessions(String dir, int n);

  /// No description provided for @layoutModelAutoNumbered.
  ///
  /// In en, this message translates to:
  /// **'Layout {n}'**
  String layoutModelAutoNumbered(String n);

  /// 手机页面顶上的断线一行
  ///
  /// In en, this message translates to:
  /// **'Can\'t connect. It comes back on its own once the network is back.'**
  String get widgetsOffline;

  /// 手机主界面顶上一行：打开 app 时没有网络（iOS 分不清没网和没给网络权限，两种都说到）
  ///
  /// In en, this message translates to:
  /// **'No network. It comes back on its own once connected. If Wi‑Fi or cellular data is on, check in Settings that rApp may use the network.'**
  String get homeNoNetwork;

  /// 没有网络时主界面卡片区空着，说连上后才有
  ///
  /// In en, this message translates to:
  /// **'Shows once connected.'**
  String get homeAfterConnect;

  /// 重连后中心服务的消息往前补到 1000 条或 7 天还没补齐：还有更早的
  ///
  /// In en, this message translates to:
  /// **'There are older messages from while you were away. Too many to catch up here.'**
  String get homeEarlier;

  /// No description provided for @widgetsBack.
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get widgetsBack;

  /// 消息时间：昨天
  ///
  /// In en, this message translates to:
  /// **'Yesterday {time}'**
  String widgetsYesterday(String time);

  /// 消息时间：今年更早的日子
  ///
  /// In en, this message translates to:
  /// **'{month}/{day} {time}'**
  String widgetsDate(String month, String day, String time);

  /// 消息时间：往年
  ///
  /// In en, this message translates to:
  /// **'{year}/{month}/{day} {time}'**
  String widgetsDateYear(String year, String month, String day, String time);

  /// 读屏念的一串话之间的分隔
  ///
  /// In en, this message translates to:
  /// **', '**
  String get widgetsSpokenSeparator;

  /// 读屏念的：某个终端在哪台设备上
  ///
  /// In en, this message translates to:
  /// **'{what} on {device}'**
  String widgetsSpokenOn(String what, String device);

  /// No description provided for @widgetsGoLook.
  ///
  /// In en, this message translates to:
  /// **'Take a look'**
  String get widgetsGoLook;

  /// No description provided for @widgetsReconnect.
  ///
  /// In en, this message translates to:
  /// **'Reconnect'**
  String get widgetsReconnect;

  /// No description provided for @widgetsGotIt.
  ///
  /// In en, this message translates to:
  /// **'Got it'**
  String get widgetsGotIt;

  /// No description provided for @widgetsEnterPassword.
  ///
  /// In en, this message translates to:
  /// **'Enter password'**
  String get widgetsEnterPassword;

  /// No description provided for @widgetsShowRaw.
  ///
  /// In en, this message translates to:
  /// **'Show original'**
  String get widgetsShowRaw;

  /// No description provided for @widgetsFiles.
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{This session handed over 1 file} other{This session handed over {n} files}}'**
  String widgetsFiles(int n);

  /// 会话上方的浮动按钮：切到阅读视图
  ///
  /// In en, this message translates to:
  /// **'Reading view'**
  String get sessionViewReading;

  /// No description provided for @sessionViewRaw.
  ///
  /// In en, this message translates to:
  /// **'Raw view'**
  String get sessionViewRaw;

  /// No description provided for @sessionViewMore.
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get sessionViewMore;

  /// No description provided for @sessionViewWritingPanel.
  ///
  /// In en, this message translates to:
  /// **'Writing panel'**
  String get sessionViewWritingPanel;

  /// No description provided for @sessionViewHideKeyboard.
  ///
  /// In en, this message translates to:
  /// **'Hide keyboard'**
  String get sessionViewHideKeyboard;

  /// No description provided for @sessionViewType.
  ///
  /// In en, this message translates to:
  /// **'Type'**
  String get sessionViewType;

  /// 把放大的终端画面还原
  ///
  /// In en, this message translates to:
  /// **'Reset'**
  String get sessionViewZoomReset;

  /// No description provided for @sessionViewOpenTextBox.
  ///
  /// In en, this message translates to:
  /// **'Open text box'**
  String get sessionViewOpenTextBox;

  /// No description provided for @devicesFirstTerminal.
  ///
  /// In en, this message translates to:
  /// **'Open your first terminal'**
  String get devicesFirstTerminal;

  /// 读屏念的：终端卡片是设备上标星的常用
  ///
  /// In en, this message translates to:
  /// **'Favorite'**
  String get devicesFavorite;

  /// No description provided for @devicesAdd.
  ///
  /// In en, this message translates to:
  /// **'Add device'**
  String get devicesAdd;

  /// 页名，也是底部菜单里的一行
  ///
  /// In en, this message translates to:
  /// **'Devices'**
  String get devicesTitle;

  /// No description provided for @settingsComponents.
  ///
  /// In en, this message translates to:
  /// **'Components'**
  String get settingsComponents;

  /// 设置里的一行，也是那一页的标题
  ///
  /// In en, this message translates to:
  /// **'Project manager'**
  String get pmTitle;

  /// No description provided for @settingsLicenses.
  ///
  /// In en, this message translates to:
  /// **'Open source licenses'**
  String get settingsLicenses;

  /// No description provided for @settingsThemeNote.
  ///
  /// In en, this message translates to:
  /// **'The phone and the unfolded Pad view use the same theme.'**
  String get settingsThemeNote;

  /// 底部菜单的一行，也是那一页的标题
  ///
  /// In en, this message translates to:
  /// **'Assistant'**
  String get sheetAssistant;

  /// 底部菜单的一行（会话交出的文件），也是那一页的标题
  ///
  /// In en, this message translates to:
  /// **'Files'**
  String get sheetFiles;

  /// No description provided for @assistantNotYet.
  ///
  /// In en, this message translates to:
  /// **'The assistant can\'t answer yet. It keeps your notes for now.'**
  String get assistantNotYet;

  /// 删一条记下的话
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get assistantDelete;

  /// 输入框里的提示
  ///
  /// In en, this message translates to:
  /// **'Write a note'**
  String get assistantHint;

  /// No description provided for @assistantSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get assistantSave;

  /// 切到平板界面的按钮
  ///
  /// In en, this message translates to:
  /// **'Tablet'**
  String get formPad;

  /// 卡片上按了「编辑」后，按键送出去了
  ///
  /// In en, this message translates to:
  /// **'Sent'**
  String get cardKitSent;

  /// No description provided for @filesSheetFolder.
  ///
  /// In en, this message translates to:
  /// **'Folder'**
  String get filesSheetFolder;

  /// No description provided for @filesSheetLoadFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t get the list'**
  String get filesSheetLoadFailed;

  /// No description provided for @filesSheetRetry.
  ///
  /// In en, this message translates to:
  /// **'Try again'**
  String get filesSheetRetry;

  /// No description provided for @filesSheetEmpty.
  ///
  /// In en, this message translates to:
  /// **'No files left in the list'**
  String get filesSheetEmpty;

  /// No description provided for @pmIntro.
  ///
  /// In en, this message translates to:
  /// **'Each project is looked after by the Host on one device. The gardener looks after the free zone. Tap a row to pick another device, or to remove it.'**
  String get pmIntro;

  /// No description provided for @pmEmpty.
  ///
  /// In en, this message translates to:
  /// **'No projects yet.'**
  String get pmEmpty;

  /// 按钮第一次点下后的字
  ///
  /// In en, this message translates to:
  /// **'Tap again to confirm'**
  String get holdConfirm;

  /// 文档顶栏：批注列表
  ///
  /// In en, this message translates to:
  /// **'Notes'**
  String get viewDocNotes;

  /// 文档顶栏的 ⋯
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get viewDocMore;

  /// 文档菜单：看以前的版本
  ///
  /// In en, this message translates to:
  /// **'Versions'**
  String get docVersions;

  /// 选中一句后，系统菜单里的一项
  ///
  /// In en, this message translates to:
  /// **'Note'**
  String get docNote;

  /// 选中一句后，系统菜单里的一项
  ///
  /// In en, this message translates to:
  /// **'Highlight'**
  String get docHighlight;

  /// 选中一句后，系统菜单里的一项
  ///
  /// In en, this message translates to:
  /// **'Edit paragraph'**
  String get docEditPara;

  /// No description provided for @docSavedHere.
  ///
  /// In en, this message translates to:
  /// **'Saved on this phone. {n} not sent yet.'**
  String docSavedHere(int n);

  /// No description provided for @docSavedTo.
  ///
  /// In en, this message translates to:
  /// **'Saved to {device}'**
  String docSavedTo(String device);

  /// No description provided for @docEditOff.
  ///
  /// In en, this message translates to:
  /// **'Editing is off on {device}. Your changes stay here.'**
  String docEditOff(String device);

  /// No description provided for @docStuck.
  ///
  /// In en, this message translates to:
  /// **'{n} could not be sent'**
  String docStuck(int n);

  /// No description provided for @docConflictOne.
  ///
  /// In en, this message translates to:
  /// **'1 paragraph was changed on both sides. Tap to choose.'**
  String get docConflictOne;

  /// No description provided for @docConflictMany.
  ///
  /// In en, this message translates to:
  /// **'{n} paragraphs were changed on both sides. Tap to choose.'**
  String docConflictMany(int n);

  /// No description provided for @docCovered.
  ///
  /// In en, this message translates to:
  /// **'Your edit was overwritten. Restore it?'**
  String get docCovered;

  /// No description provided for @docSource.
  ///
  /// In en, this message translates to:
  /// **'This file is source material and is read-only'**
  String get docSource;

  /// No description provided for @docNotHere.
  ///
  /// In en, this message translates to:
  /// **'This file can\'t be edited from here'**
  String get docNotHere;

  /// No description provided for @docReadOnly.
  ///
  /// In en, this message translates to:
  /// **'This file is set to read-only'**
  String get docReadOnly;

  /// No description provided for @docDangling.
  ///
  /// In en, this message translates to:
  /// **'The text has changed'**
  String get docDangling;

  /// No description provided for @docWaiting.
  ///
  /// In en, this message translates to:
  /// **'Will be written once the file is quiet'**
  String get docWaiting;

  /// No description provided for @docHand.
  ///
  /// In en, this message translates to:
  /// **'Hand to agent'**
  String get docHand;

  /// No description provided for @docFull.
  ///
  /// In en, this message translates to:
  /// **'Too many unsent changes. Connect first.'**
  String get docFull;

  /// No description provided for @docTakeMine.
  ///
  /// In en, this message translates to:
  /// **'Use mine'**
  String get docTakeMine;

  /// No description provided for @docTakeNow.
  ///
  /// In en, this message translates to:
  /// **'Keep the current one'**
  String get docTakeNow;

  /// No description provided for @docTakeBoth.
  ///
  /// In en, this message translates to:
  /// **'Keep both'**
  String get docTakeBoth;

  /// No description provided for @docTakeFile.
  ///
  /// In en, this message translates to:
  /// **'Save mine as a file'**
  String get docTakeFile;

  /// No description provided for @docNoPlace.
  ///
  /// In en, this message translates to:
  /// **'This text can\'t have a note. Pick a sentence next to it.'**
  String get docNoPlace;

  /// No description provided for @docTooLong.
  ///
  /// In en, this message translates to:
  /// **'Select 1,000 characters or fewer'**
  String get docTooLong;

  /// No description provided for @docNoHighlight.
  ///
  /// In en, this message translates to:
  /// **'This text can\'t be highlighted. Add a note instead.'**
  String get docNoHighlight;

  /// No description provided for @docParaTooLong.
  ///
  /// In en, this message translates to:
  /// **'This paragraph is too long to edit here'**
  String get docParaTooLong;

  /// No description provided for @docEditTooLong.
  ///
  /// In en, this message translates to:
  /// **'Too long to save. Make it shorter.'**
  String get docEditTooLong;

  /// No description provided for @docNotSaved.
  ///
  /// In en, this message translates to:
  /// **'Not saved. Try again.'**
  String get docNotSaved;

  /// No description provided for @docSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get docSave;

  /// No description provided for @docNoteHint.
  ///
  /// In en, this message translates to:
  /// **'Write a note'**
  String get docNoteHint;

  /// No description provided for @docJustNote.
  ///
  /// In en, this message translates to:
  /// **'Just a note'**
  String get docJustNote;

  /// No description provided for @docAskAgent.
  ///
  /// In en, this message translates to:
  /// **'Ask the agent'**
  String get docAskAgent;

  /// No description provided for @docNotesEmpty.
  ///
  /// In en, this message translates to:
  /// **'No notes yet. Select some text to add one.'**
  String get docNotesEmpty;

  /// No description provided for @docNotesNone.
  ///
  /// In en, this message translates to:
  /// **'No notes'**
  String get docNotesNone;

  /// No description provided for @docGroupOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get docGroupOpen;

  /// No description provided for @docGroupDone.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get docGroupDone;

  /// No description provided for @docWaitsAnswer.
  ///
  /// In en, this message translates to:
  /// **'Waiting for an answer'**
  String get docWaitsAnswer;

  /// No description provided for @docAnswered.
  ///
  /// In en, this message translates to:
  /// **'Answered'**
  String get docAnswered;

  /// No description provided for @docAnsweredBy.
  ///
  /// In en, this message translates to:
  /// **'Answered by {who}'**
  String docAnsweredBy(String who);

  /// No description provided for @docClosed.
  ///
  /// In en, this message translates to:
  /// **'Closed'**
  String get docClosed;

  /// No description provided for @docDone.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get docDone;

  /// No description provided for @docAskMore.
  ///
  /// In en, this message translates to:
  /// **'Ask again'**
  String get docAskMore;

  /// No description provided for @docChange.
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get docChange;

  /// No description provided for @docClose.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get docClose;

  /// No description provided for @docReopen.
  ///
  /// In en, this message translates to:
  /// **'Reopen'**
  String get docReopen;

  /// No description provided for @docRepick.
  ///
  /// In en, this message translates to:
  /// **'Choose the text again'**
  String get docRepick;

  /// No description provided for @docHangHint.
  ///
  /// In en, this message translates to:
  /// **'Select the sentence this note is about'**
  String get docHangHint;

  /// No description provided for @docHangHere.
  ///
  /// In en, this message translates to:
  /// **'Attach the note here'**
  String get docHangHere;

  /// No description provided for @docNotFound.
  ///
  /// In en, this message translates to:
  /// **'That text isn\'t on this page'**
  String get docNotFound;

  /// No description provided for @docNotLoaded.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t get this from {device}'**
  String docNotLoaded(String device);

  /// No description provided for @docYou.
  ///
  /// In en, this message translates to:
  /// **'You'**
  String get docYou;

  /// No description provided for @docOnComputer.
  ///
  /// In en, this message translates to:
  /// **'Changed on the computer'**
  String get docOnComputer;

  /// No description provided for @docWentBack.
  ///
  /// In en, this message translates to:
  /// **'{who} · went back to an older version'**
  String docWentBack(String who);

  /// No description provided for @docNow.
  ///
  /// In en, this message translates to:
  /// **'Current version'**
  String get docNow;

  /// No description provided for @docRestoreThis.
  ///
  /// In en, this message translates to:
  /// **'Go back to this version'**
  String get docRestoreThis;

  /// No description provided for @docCompare.
  ///
  /// In en, this message translates to:
  /// **'Show what changed since'**
  String get docCompare;

  /// No description provided for @docVersionsNone.
  ///
  /// In en, this message translates to:
  /// **'No earlier versions'**
  String get docVersionsNone;

  /// No description provided for @docAsksTitle.
  ///
  /// In en, this message translates to:
  /// **'Choose what to keep'**
  String get docAsksTitle;

  /// No description provided for @docMine.
  ///
  /// In en, this message translates to:
  /// **'Yours'**
  String get docMine;

  /// No description provided for @docCurrent.
  ///
  /// In en, this message translates to:
  /// **'Current'**
  String get docCurrent;

  /// No description provided for @docGonePara.
  ///
  /// In en, this message translates to:
  /// **'This paragraph is gone'**
  String get docGonePara;

  /// No description provided for @docCoveredTitle.
  ///
  /// In en, this message translates to:
  /// **'Your edit was overwritten'**
  String get docCoveredTitle;

  /// No description provided for @docRestoreEdit.
  ///
  /// In en, this message translates to:
  /// **'Restore'**
  String get docRestoreEdit;

  /// No description provided for @docLeaveIt.
  ///
  /// In en, this message translates to:
  /// **'No, leave it'**
  String get docLeaveIt;

  /// No description provided for @docNothingLeft.
  ///
  /// In en, this message translates to:
  /// **'All settled'**
  String get docNothingLeft;

  /// No description provided for @docOutTitle.
  ///
  /// In en, this message translates to:
  /// **'Not sent yet'**
  String get docOutTitle;

  /// No description provided for @docCopy.
  ///
  /// In en, this message translates to:
  /// **'Copy'**
  String get docCopy;

  /// No description provided for @docCopied.
  ///
  /// In en, this message translates to:
  /// **'Copied'**
  String get docCopied;

  /// No description provided for @docDrop.
  ///
  /// In en, this message translates to:
  /// **'Discard'**
  String get docDrop;

  /// No description provided for @docOld.
  ///
  /// In en, this message translates to:
  /// **'{device} needs a newer rApp'**
  String docOld(String device);

  /// No description provided for @docNotesGit.
  ///
  /// In en, this message translates to:
  /// **'The notes file has Git conflicts. Fix them on the computer.'**
  String get docNotesGit;

  /// No description provided for @docNoAgent.
  ///
  /// In en, this message translates to:
  /// **'That session has no AI tool'**
  String get docNoAgent;

  /// No description provided for @docCopySentence.
  ///
  /// In en, this message translates to:
  /// **'Copy this sentence'**
  String get docCopySentence;

  /// No description provided for @docHanded.
  ///
  /// In en, this message translates to:
  /// **'The agent has been told'**
  String get docHanded;

  /// No description provided for @docListTitle.
  ///
  /// In en, this message translates to:
  /// **'Documents'**
  String get docListTitle;

  /// No description provided for @docListEmpty.
  ///
  /// In en, this message translates to:
  /// **'No open documents on {device}'**
  String docListEmpty(String device);

  /// No description provided for @docLogin.
  ///
  /// In en, this message translates to:
  /// **'Log in to {device} first'**
  String docLogin(String device);

  /// No description provided for @docKeptFull.
  ///
  /// In en, this message translates to:
  /// **'Old versions on {device} are full. New edits wait.'**
  String docKeptFull(String device);

  /// No description provided for @docDraft.
  ///
  /// In en, this message translates to:
  /// **'You were writing something. Tap to go on.'**
  String get docDraft;

  /// No description provided for @docDropAsk.
  ///
  /// In en, this message translates to:
  /// **'Discard what you wrote?'**
  String get docDropAsk;

  /// No description provided for @docDropKeep.
  ///
  /// In en, this message translates to:
  /// **'Keep writing'**
  String get docDropKeep;

  /// No description provided for @docDropOk.
  ///
  /// In en, this message translates to:
  /// **'Discard'**
  String get docDropOk;

  /// No description provided for @docOverlap.
  ///
  /// In en, this message translates to:
  /// **'This sentence already has a note'**
  String get docOverlap;

  /// No description provided for @docNoNote.
  ///
  /// In en, this message translates to:
  /// **'That note is gone'**
  String get docNoNote;

  /// No description provided for @docNoVersion.
  ///
  /// In en, this message translates to:
  /// **'That version is gone'**
  String get docNoVersion;

  /// No description provided for @docGone.
  ///
  /// In en, this message translates to:
  /// **'The file is gone'**
  String get docGone;

  /// No description provided for @docEnded.
  ///
  /// In en, this message translates to:
  /// **'That terminal has ended, so this can\'t be changed'**
  String get docEnded;

  /// No description provided for @docNoEditHere.
  ///
  /// In en, this message translates to:
  /// **'This text can\'t be changed from here. Pick a paragraph next to it.'**
  String get docNoEditHere;

  /// No description provided for @docVersionGit.
  ///
  /// In en, this message translates to:
  /// **'That version has Git conflict marks, so it can\'t come back'**
  String get docVersionGit;

  /// No description provided for @docUnsent.
  ///
  /// In en, this message translates to:
  /// **'{n} not sent yet'**
  String docUnsent(int n);

  /// No description provided for @docNotesFence.
  ///
  /// In en, this message translates to:
  /// **'A code block in the notes file has no end. Fix it on the computer.'**
  String get docNotesFence;

  /// No description provided for @docNotTaken.
  ///
  /// In en, this message translates to:
  /// **'{device} did not take this change'**
  String docNotTaken(String device);

  /// No description provided for @docLeaveGone.
  ///
  /// In en, this message translates to:
  /// **'Leave it out'**
  String get docLeaveGone;

  /// No description provided for @docSince.
  ///
  /// In en, this message translates to:
  /// **'Changes since {time}'**
  String docSince(String time);

  /// No description provided for @docRestoreAt.
  ///
  /// In en, this message translates to:
  /// **'Go back to the {time} version'**
  String docRestoreAt(String time);

  /// 文档页「⋯」菜单：改离屏幕顶最近的那一节（选中字时是选区所在那一节）；也是编辑框的标题
  ///
  /// In en, this message translates to:
  /// **'Edit section'**
  String get docEditSection;

  /// 文档页「⋯」菜单：改整篇；也是编辑框的标题
  ///
  /// In en, this message translates to:
  /// **'Edit whole document'**
  String get docEditWhole;

  /// 点了「改整篇」，全文太长
  ///
  /// In en, this message translates to:
  /// **'Too long to edit as a whole. Edit a section instead.'**
  String get docWholeTooLong;

  /// 点了「改这一节」，可文档里没有标题
  ///
  /// In en, this message translates to:
  /// **'This document has no headings, so it can\'t be edited by section'**
  String get docNoSection;

  /// 文档页顶上：别的设备正在改的那一节
  ///
  /// In en, this message translates to:
  /// **'{device} is editing \"{section}\"'**
  String docHeld(String device, String section);

  /// 文档页顶上：别的设备正在改整篇
  ///
  /// In en, this message translates to:
  /// **'{device} is editing the whole document'**
  String docHeldWhole(String device);

  /// 送到以后，电脑把这次改动和别人的合在了一起
  ///
  /// In en, this message translates to:
  /// **'Saved to {device}, together with the other changes'**
  String docSavedMerged(String device);

  /// 「选留哪一份」页：被盖掉的改动已经自动补回
  ///
  /// In en, this message translates to:
  /// **'Your edit was overwritten. It has been put back.'**
  String get docPutBack;

  /// 撤掉自动补回，留着盖掉它的那句
  ///
  /// In en, this message translates to:
  /// **'Undo'**
  String get docUndoPutBack;

  /// 自动补回的那句就这样留着，不再提示
  ///
  /// In en, this message translates to:
  /// **'Keep it'**
  String get docKeepPutBack;

  /// 版本页：拿这一版和手机上现在这份比
  ///
  /// In en, this message translates to:
  /// **'Compare with now'**
  String get docCompareNow;

  /// 版本页长按另一版：拿刚才看的那一版和这一版比
  ///
  /// In en, this message translates to:
  /// **'Compare with this one'**
  String get docCompareThis;

  /// 对比页里收起来的几段；n 由页面换成个数
  ///
  /// In en, this message translates to:
  /// **'{n} paragraphs unchanged'**
  String docUnchanged(String n);

  /// 对比页每处改动旁边：最后改到它的是哪一版、谁改的
  ///
  /// In en, this message translates to:
  /// **'Version {n} · {who}'**
  String docVersionOf(int n, String who);

  /// 版本页每一行：谁改了哪一节，还有几处
  ///
  /// In en, this message translates to:
  /// **'{who} changed \"{section}\" and {n} more'**
  String docVersionLine(String who, String section, int n);

  /// 版本页每一行：只改了一处
  ///
  /// In en, this message translates to:
  /// **'{who} changed \"{section}\"'**
  String docVersionLineOne(String who, String section);

  /// 版本页每一行：不知道是谁改的
  ///
  /// In en, this message translates to:
  /// **'Changed \"{section}\" and {n} more on the computer'**
  String docVersionOnComputer(String section, int n);

  /// 版本页每一行：不知道是谁改的，只改了一处
  ///
  /// In en, this message translates to:
  /// **'Changed \"{section}\" on the computer'**
  String docVersionOnComputerOne(String section);

  /// 版本页每一行：rApp 自动补回了被盖掉的一句
  ///
  /// In en, this message translates to:
  /// **'Put back by rApp: \"{section}\"'**
  String docVersionPutBack(String section);

  /// 版本页：rApp 自动补回的那一版是谁改的
  ///
  /// In en, this message translates to:
  /// **'Put back by rApp'**
  String get docByRApp;

  /// 版本页：命令交来的，工具名加终端和设备，比如 Claude Code（rapp-3 · MacBook Air）
  ///
  /// In en, this message translates to:
  /// **'{tool} ({where})'**
  String docByTool(String tool, String where);

  /// 版本页：改的是第一个标题之前那部分
  ///
  /// In en, this message translates to:
  /// **'the beginning'**
  String get docTopPart;

  /// 对比页标题
  ///
  /// In en, this message translates to:
  /// **'Version {n} and now'**
  String docCompareNowTitle(int n);

  /// 对比页标题
  ///
  /// In en, this message translates to:
  /// **'Version {a} and version {b}'**
  String docCompareTwoTitle(int a, int b);

  /// 对比页顶上：改了几处
  ///
  /// In en, this message translates to:
  /// **'{n} changed'**
  String docSumChanged(int n);

  /// 对比页顶上：加了几处
  ///
  /// In en, this message translates to:
  /// **'{n} added'**
  String docSumAdded(int n);

  /// 对比页顶上：删了几处
  ///
  /// In en, this message translates to:
  /// **'{n} removed'**
  String docSumRemoved(int n);

  /// 对比页顶上：两版一样
  ///
  /// In en, this message translates to:
  /// **'No differences'**
  String get docSumSame;

  /// 「选留哪一份」页：冲突是一句
  ///
  /// In en, this message translates to:
  /// **'This sentence was changed on both sides'**
  String get docSentenceBoth;

  /// 「选留哪一份」页：冲突是一句时的「两段都留」
  ///
  /// In en, this message translates to:
  /// **'Keep both'**
  String get docKeepBothSentences;

  /// 文档所在的电脑不在线时，换一台电脑为主
  ///
  /// In en, this message translates to:
  /// **'Use another computer'**
  String get docUseOther;

  /// 换一台为主：正在找
  ///
  /// In en, this message translates to:
  /// **'Looking for this document on your other computers…'**
  String get docLooking;

  /// 换一台为主：找到了一台
  ///
  /// In en, this message translates to:
  /// **'{device}: version of {time}, {n, plural, =1{1 difference} other{{n} differences}} from this phone'**
  String docFoundOn(String device, String time, int n);

  /// 换一台为主：没找到
  ///
  /// In en, this message translates to:
  /// **'None of your other computers has this document'**
  String get docFoundNone;

  /// 换一台为主：不能换
  ///
  /// In en, this message translates to:
  /// **'This document is not in a vault or a Git repository, so other computers can\'t have it'**
  String get docNoHome;

  /// 换一台为主：没送出去的会跟过去
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 change not sent yet will go to {device}} other{{n} changes not sent yet will go to {device}}}'**
  String docUnsentGoes(int n, String device);

  /// 换一台为主：确认
  ///
  /// In en, this message translates to:
  /// **'Make {device} the main one'**
  String docMakeMain(String device);

  /// 换一台为主：再问一次
  ///
  /// In en, this message translates to:
  /// **'Changes made on {old} after this won\'t come over by themselves. Switch?'**
  String docSwitchAsk(String old);

  /// 换过了：文档页顶上
  ///
  /// In en, this message translates to:
  /// **'Now kept on {device} (since {date})'**
  String docSwitched(String device, String date);

  /// 在原来那台上看：文档页顶上
  ///
  /// In en, this message translates to:
  /// **'This document is now kept on {device}'**
  String docMovedTo(String device);

  /// 原来那台还有新的
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{{device} has 1 change made after the switch} other{{device} has {n} changes made after the switch}}'**
  String docBehind(String device, int n);

  /// 原来那台换走以后改的，一处一处拿到新的那台
  ///
  /// In en, this message translates to:
  /// **'Bring over'**
  String get docBringOver;

  /// 换回原来那台
  ///
  /// In en, this message translates to:
  /// **'Switch back to {device}'**
  String docSwitchBack(String device);

  /// 「改这一节」那一节太长
  ///
  /// In en, this message translates to:
  /// **'This section is too long to edit here'**
  String get docSectionTooLong;

  /// 「改整篇」时页面给不出全文
  ///
  /// In en, this message translates to:
  /// **'Can\'t edit it right now. Try again later.'**
  String get docCannotEditNow;

  /// 再问一次的确认按钮
  ///
  /// In en, this message translates to:
  /// **'Switch'**
  String get docSwitchYes;

  /// 找到了，但没拿到内容，不知道差几处
  ///
  /// In en, this message translates to:
  /// **'{device}: version of {time}'**
  String docFoundOnPlain(String device, String time);

  /// 换一台为主没换成
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t switch. Try again later.'**
  String get docSwitchFailed;

  /// 找别的电脑没找成
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t look on your other computers. Try again later.'**
  String get docWhereFailed;

  /// 手机首页最下面的按住说话：话送给大群里接话的那位 Host（和大群里不点名说一样）
  ///
  /// In en, this message translates to:
  /// **'Hold to talk to Everyone'**
  String get homeHoldGroup;

  /// 首页最下面有卡片时，左边那个小方块上的字：按住在大群里说
  ///
  /// In en, this message translates to:
  /// **'Everyone'**
  String get homeGroupShort;

  /// 首页按住说完、话送到了接话的 Host：底下出一句，how 是送到哪了（送进去了…）
  ///
  /// In en, this message translates to:
  /// **'Said to {name} · {how}'**
  String homeGroupSaid(String name, String how);

  /// 「助理」页最上面：这页只读了，以后的话在大群里说
  ///
  /// In en, this message translates to:
  /// **'What you say now goes to Everyone: hold to talk on the home page. Notes kept on this phone before stay here.'**
  String get assistantMoved;

  /// 卡片按钮（审批分档）：这个会话里同一类请求以后都自动放行，会话结束失效
  ///
  /// In en, this message translates to:
  /// **'Allow for this session'**
  String get replyAllowSession;

  /// 卡片按钮（审批分档）：这个项目里同一类请求以后都自动放行；project 是项目目录名
  ///
  /// In en, this message translates to:
  /// **'Allow in {project}'**
  String replyAllowProject(String project);

  /// 卡片：按了「这个会话都允许」以后
  ///
  /// In en, this message translates to:
  /// **'Allowed for this session'**
  String get replyAllowedSession;

  /// 卡片：按了「在某项目里都允许」以后
  ///
  /// In en, this message translates to:
  /// **'Allowed in {project}'**
  String replyAllowedProject(String project);
}

class _PhoneL10nDelegate extends LocalizationsDelegate<PhoneL10n> {
  const _PhoneL10nDelegate();

  @override
  Future<PhoneL10n> load(Locale locale) {
    return SynchronousFuture<PhoneL10n>(lookupPhoneL10n(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>['en', 'ja', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_PhoneL10nDelegate old) => false;
}

PhoneL10n lookupPhoneL10n(Locale locale) {


  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en': return PhoneL10nEn();
    case 'ja': return PhoneL10nJa();
    case 'zh': return PhoneL10nZh();
  }

  throw FlutterError(
    'PhoneL10n.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.'
  );
}
