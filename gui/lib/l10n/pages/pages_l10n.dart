import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'pages_l10n_en.dart';
import 'pages_l10n_ja.dart';
import 'pages_l10n_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of PagesL10n
/// returned by `PagesL10n.of(context)`.
///
/// Applications need to include `PagesL10n.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'pages/pages_l10n.dart';
///
/// return MaterialApp(
///   localizationsDelegates: PagesL10n.localizationsDelegates,
///   supportedLocales: PagesL10n.supportedLocales,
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
/// be consistent with the languages listed in the PagesL10n.supportedLocales
/// property.
abstract class PagesL10n {
  PagesL10n(String locale) : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static PagesL10n? of(BuildContext context) {
    return Localizations.of<PagesL10n>(context, PagesL10n);
  }

  static const LocalizationsDelegate<PagesL10n> delegate = _PagesL10nDelegate();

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

  /// app 配置「画面 › 档位」的一项
  ///
  /// In en, this message translates to:
  /// **'Two-tone · gray'**
  String get appProfileModeDuogray;

  /// 档位的一项
  ///
  /// In en, this message translates to:
  /// **'Two-tone · color'**
  String get appProfileModeDuocolor;

  /// 档位的一项
  ///
  /// In en, this message translates to:
  /// **'Full color'**
  String get appProfileModeColor16;

  /// 「画面 › 密度」的一项
  ///
  /// In en, this message translates to:
  /// **'Data saver 1x'**
  String get appProfileDensitySaver1x;

  /// 密度的一项
  ///
  /// In en, this message translates to:
  /// **'Adaptive'**
  String get appProfileDensityAdaptive;

  /// 密度的一项
  ///
  /// In en, this message translates to:
  /// **'Original'**
  String get appProfileDensityOriginal;

  /// 窗口规则：窗口种类菜单的一项
  ///
  /// In en, this message translates to:
  /// **'Any kind'**
  String get appProfileKindAny;

  /// 窗口种类
  ///
  /// In en, this message translates to:
  /// **'Normal window'**
  String get appProfileKindNormal;

  /// 窗口种类
  ///
  /// In en, this message translates to:
  /// **'Dialog'**
  String get appProfileKindDialog;

  /// 窗口种类
  ///
  /// In en, this message translates to:
  /// **'Floating window'**
  String get appProfileKindFloating;

  /// 窗口种类：macOS 附着在窗口上的对话框
  ///
  /// In en, this message translates to:
  /// **'Sheet'**
  String get appProfileKindSheet;

  /// 窗口种类
  ///
  /// In en, this message translates to:
  /// **'Popover'**
  String get appProfileKindPopover;

  /// 窗口种类
  ///
  /// In en, this message translates to:
  /// **'Menu'**
  String get appProfileKindMenu;

  /// 窗口种类
  ///
  /// In en, this message translates to:
  /// **'Tooltip'**
  String get appProfileKindTooltip;

  /// 窗口规则的动作：不显示这种窗口
  ///
  /// In en, this message translates to:
  /// **'Hide'**
  String get appProfileActionHide;

  /// 窗口规则的动作
  ///
  /// In en, this message translates to:
  /// **'No input area'**
  String get appProfileActionNoComposer;

  /// app 配置页的标题（新建时）
  ///
  /// In en, this message translates to:
  /// **'New app profile'**
  String get appProfileNewTitle;

  /// app 配置页的标题；name 是 app 的名字
  ///
  /// In en, this message translates to:
  /// **'App profile · {name}'**
  String appProfileTitle(String name);

  /// 状态规则的情况
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get appProfileHealthOk;

  /// 状态规则的情况
  ///
  /// In en, this message translates to:
  /// **'Switched to another variant'**
  String get appProfileHealthSwitched;

  /// 状态规则的情况
  ///
  /// In en, this message translates to:
  /// **'Doesn\'t match'**
  String get appProfileHealthUnfit;

  /// 状态规则的情况
  ///
  /// In en, this message translates to:
  /// **'Can\'t read the rules'**
  String get appProfileHealthInvalid;

  /// 小标题：按画面认 app 状态的规则包
  ///
  /// In en, this message translates to:
  /// **'State rules'**
  String get appProfileStateRules;

  /// No description provided for @appProfileRulesAuto.
  ///
  /// In en, this message translates to:
  /// **'Auto'**
  String get appProfileRulesAuto;

  /// No description provided for @appProfileRulesOff.
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get appProfileRulesOff;

  /// 自己指定用哪一个规则包
  ///
  /// In en, this message translates to:
  /// **'Choose'**
  String get appProfileRulesPack;

  /// No description provided for @appProfileRulesPackHint.
  ///
  /// In en, this message translates to:
  /// **'Pack name'**
  String get appProfileRulesPackHint;

  /// No description provided for @appProfileRulesNoSession.
  ///
  /// In en, this message translates to:
  /// **'No session is open, so the pack in use isn\'t known'**
  String get appProfileRulesNoSession;

  /// No description provided for @appProfileRulesNone.
  ///
  /// In en, this message translates to:
  /// **'Pack in use: none'**
  String get appProfileRulesNone;

  /// source 是 appProfileLayerBuiltin 或 appProfileLayerMine
  ///
  /// In en, this message translates to:
  /// **'Pack in use: {pack} · rev {rev} · {source}'**
  String appProfileRulesUsed(String pack, int rev, String source);

  /// 同 appProfileRulesUsed，这一包打了补丁
  ///
  /// In en, this message translates to:
  /// **'Pack in use: {pack} · rev {rev} · {source} (patched)'**
  String appProfileRulesUsedPatched(String pack, int rev, String source);

  /// 规则包来自 app 自带的
  ///
  /// In en, this message translates to:
  /// **'built-in'**
  String get appProfileLayerBuiltin;

  /// 规则包来自用户自己的那一层（「我的」）
  ///
  /// In en, this message translates to:
  /// **'mine'**
  String get appProfileLayerMine;

  /// 规则包里各条信号验到哪一步的条数
  ///
  /// In en, this message translates to:
  /// **'Checks: tested {tested} · seen {seen} · reported {reported} · untested {untested}'**
  String appProfileRulesTally(int tested, int seen, int reported, int untested);

  /// health 是 appProfileHealth* 之一
  ///
  /// In en, this message translates to:
  /// **'Status: {health}'**
  String appProfileRulesHealth(String health);

  /// No description provided for @appProfileRulesStale.
  ///
  /// In en, this message translates to:
  /// **'The state rules may be out of date'**
  String get appProfileRulesStale;

  /// No description provided for @appProfileAppVersion.
  ///
  /// In en, this message translates to:
  /// **'App version: {version}'**
  String appProfileAppVersion(String version);

  /// No description provided for @appProfileRulesUnreadable.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 file in “mine” can\'t be read} other{{count} files in “mine” can\'t be read}}'**
  String appProfileRulesUnreadable(int count);

  /// 窗口规则里标题框的提示
  ///
  /// In en, this message translates to:
  /// **'Title (* matches anything); leave empty to ignore the title'**
  String get appProfileRuleTitleHint;

  /// No description provided for @appProfileMoveUp.
  ///
  /// In en, this message translates to:
  /// **'Move up'**
  String get appProfileMoveUp;

  /// No description provided for @appProfileMoveDown.
  ///
  /// In en, this message translates to:
  /// **'Move down'**
  String get appProfileMoveDown;

  /// 删除按钮；app 配置、窗口规则、命令和常用语的列表都用
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get appProfileDelete;

  /// No description provided for @appProfileRuleAllWindows.
  ///
  /// In en, this message translates to:
  /// **'This applies to every window of this app'**
  String get appProfileRuleAllWindows;

  /// 隐藏对话框的规则下面的提醒
  ///
  /// In en, this message translates to:
  /// **'It may be waiting for you to respond'**
  String get appProfileRuleMayWait;

  /// 这个 app 的配置还没在真机上试过
  ///
  /// In en, this message translates to:
  /// **'Not tested'**
  String get appProfileUntested;

  /// No description provided for @appProfileName.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get appProfileName;

  /// app 的 bundle id 等标识
  ///
  /// In en, this message translates to:
  /// **'IDs (separated by commas)'**
  String get appProfileIds;

  /// No description provided for @appProfileIdsMissing.
  ///
  /// In en, this message translates to:
  /// **'Enter at least one ID'**
  String get appProfileIdsMissing;

  /// 小标题：远端画面怎么传
  ///
  /// In en, this message translates to:
  /// **'Picture'**
  String get appProfilePicture;

  /// 画面的档位（双色/高彩）；标签宽 56
  ///
  /// In en, this message translates to:
  /// **'Mode'**
  String get appProfileMode;

  /// 标签宽 56
  ///
  /// In en, this message translates to:
  /// **'Density'**
  String get appProfileDensity;

  /// 帧率；标签宽 56
  ///
  /// In en, this message translates to:
  /// **'FPS'**
  String get appProfileFps;

  /// No description provided for @appProfileFocusPane.
  ///
  /// In en, this message translates to:
  /// **'In Smart mode, split by focus'**
  String get appProfileFocusPane;

  /// No description provided for @appProfileAfterSend.
  ///
  /// In en, this message translates to:
  /// **'After sending'**
  String get appProfileAfterSend;

  /// No description provided for @appProfilePasteOnly.
  ///
  /// In en, this message translates to:
  /// **'Paste only, no Enter'**
  String get appProfilePasteOnly;

  /// No description provided for @appProfilePasteEnter.
  ///
  /// In en, this message translates to:
  /// **'Paste, press Enter and close the input panel'**
  String get appProfilePasteEnter;

  /// 小标题
  ///
  /// In en, this message translates to:
  /// **'Input area'**
  String get appProfileComposer;

  /// 「输入」是会话里打开写作面板的按钮
  ///
  /// In en, this message translates to:
  /// **'Show “Input”'**
  String get appProfileShowComposer;

  /// No description provided for @appProfileRecordInput.
  ///
  /// In en, this message translates to:
  /// **'Keep what you send to this app'**
  String get appProfileRecordInput;

  /// No description provided for @appProfileRecordInputNote.
  ///
  /// In en, this message translates to:
  /// **'When off, drafts stay on this device only'**
  String get appProfileRecordInputNote;

  /// No description provided for @appProfileTypeToCompose.
  ///
  /// In en, this message translates to:
  /// **'Open the writing panel when you type a letter on the picture'**
  String get appProfileTypeToCompose;

  /// No description provided for @appProfileTypeToComposeNote.
  ///
  /// In en, this message translates to:
  /// **'When off, letters go straight to this app. Good for Figma, games and password managers'**
  String get appProfileTypeToComposeNote;

  /// 小标题：本机用中文输入法时，在画面上按字母会怎样
  ///
  /// In en, this message translates to:
  /// **'Typing Chinese on the picture'**
  String get appProfileChinese;

  /// No description provided for @appProfileChineseLiveNote.
  ///
  /// In en, this message translates to:
  /// **'Send on commit: each committed chunk goes out and skips the input history. Not ready in this version; works like the inline writing bar for now'**
  String get appProfileChineseLiveNote;

  /// No description provided for @appProfileChinesePanelNote.
  ///
  /// In en, this message translates to:
  /// **'With this device on a Chinese input method, a letter opens the writing panel and goes into pinyin'**
  String get appProfileChinesePanelNote;

  /// No description provided for @appProfileChineseBarNote.
  ///
  /// In en, this message translates to:
  /// **'With this device on a Chinese input method, a letter opens a writing bar at the cursor; Enter sends it'**
  String get appProfileChineseBarNote;

  /// No description provided for @appProfileRemoteIme.
  ///
  /// In en, this message translates to:
  /// **'Use the remote computer\'s input method'**
  String get appProfileRemoteIme;

  /// No description provided for @appProfileRemoteImeNote.
  ///
  /// In en, this message translates to:
  /// **'Keys go over as they are and the remote computer\'s input method types; no writing bar'**
  String get appProfileRemoteImeNote;

  /// 按键区上方那一排常用语
  ///
  /// In en, this message translates to:
  /// **'Phrases bar'**
  String get appProfilePhraseStrip;

  /// No description provided for @appProfilePhraseStripNote.
  ///
  /// In en, this message translates to:
  /// **'A row of your phrases above the key bar; tap one to send it and press Enter'**
  String get appProfilePhraseStripNote;

  /// No description provided for @appProfileRime.
  ///
  /// In en, this message translates to:
  /// **'Use the built-in input method with a hardware keyboard'**
  String get appProfileRime;

  /// No description provided for @appProfileRimeNote.
  ///
  /// In en, this message translates to:
  /// **'When off, this app\'s input panel uses the system input method'**
  String get appProfileRimeNote;

  /// No description provided for @appProfileInputPointNone.
  ///
  /// In en, this message translates to:
  /// **'Input box: not marked (use “Mark input area” in the session\'s “This device” menu)'**
  String get appProfileInputPointNone;

  /// x 是百分比，dy 是点数
  ///
  /// In en, this message translates to:
  /// **'Input box: {x}% from the left, {dy} pt from the bottom; tapped before sending'**
  String appProfileInputPointBottom(int x, int dy);

  /// No description provided for @appProfileInputPointTop.
  ///
  /// In en, this message translates to:
  /// **'Input box: {x}% from the left, {dy} pt from the top; tapped before sending'**
  String appProfileInputPointTop(int x, int dy);

  /// No description provided for @appProfileClear.
  ///
  /// In en, this message translates to:
  /// **'Clear'**
  String get appProfileClear;

  /// No description provided for @appProfileComposerAtDefault.
  ///
  /// In en, this message translates to:
  /// **'Writing panel: bottom center (default)'**
  String get appProfileComposerAtDefault;

  /// No description provided for @appProfileComposerAtBottom.
  ///
  /// In en, this message translates to:
  /// **'Writing panel: {x}% from the left, {dy} from the bottom'**
  String appProfileComposerAtBottom(int x, int dy);

  /// No description provided for @appProfileComposerAtTop.
  ///
  /// In en, this message translates to:
  /// **'Writing panel: {x}% from the left, {dy} from the top'**
  String appProfileComposerAtTop(int x, int dy);

  /// No description provided for @appProfileBackToDefault.
  ///
  /// In en, this message translates to:
  /// **'Back to default'**
  String get appProfileBackToDefault;

  /// 小标题
  ///
  /// In en, this message translates to:
  /// **'Window rules'**
  String get appProfileWindowRules;

  /// No description provided for @appProfileAddRule.
  ///
  /// In en, this message translates to:
  /// **'Add a rule'**
  String get appProfileAddRule;

  /// 保存按钮；app 配置、命令、常用语的编辑都用
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get appProfileSave;

  /// 「本机」页里一组的标题
  ///
  /// In en, this message translates to:
  /// **'App profiles'**
  String get appProfilesTitle;

  /// No description provided for @appProfilesNew.
  ///
  /// In en, this message translates to:
  /// **'New'**
  String get appProfilesNew;

  /// No description provided for @appProfilesOpenFolder.
  ///
  /// In en, this message translates to:
  /// **'Open profiles folder'**
  String get appProfilesOpenFolder;

  /// 两个配置用了同一个标识
  ///
  /// In en, this message translates to:
  /// **'Same as {name}'**
  String appProfilesDuplicate(String name);

  /// No description provided for @appProfilesEdit.
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get appProfilesEdit;

  /// No description provided for @appProfilesRestoreBuiltin.
  ///
  /// In en, this message translates to:
  /// **'Restore built-in'**
  String get appProfilesRestoreBuiltin;

  /// 「全局设置 › 键盘布局」页的标题：按键区两行放哪些键
  ///
  /// In en, this message translates to:
  /// **'Keyboard layout'**
  String get layoutTitle;

  /// No description provided for @layoutRow.
  ///
  /// In en, this message translates to:
  /// **'Row {n}'**
  String layoutRow(int n);

  /// No description provided for @layoutRow2Blocked.
  ///
  /// In en, this message translates to:
  /// **'Row 2 can\'t take keys while row 1 has 10: ⋯ needs a place in row 1'**
  String get layoutRow2Blocked;

  /// No description provided for @layoutHintReplace.
  ///
  /// In en, this message translates to:
  /// **'Tap a key below to replace this one'**
  String get layoutHintReplace;

  /// No description provided for @layoutHintAdd.
  ///
  /// In en, this message translates to:
  /// **'Tap a key below to add it to the end of row {n}'**
  String layoutHintAdd(int n);

  /// No description provided for @layoutHintStart.
  ///
  /// In en, this message translates to:
  /// **'Tap a key first, or the ＋ at the end of a row'**
  String get layoutHintStart;

  /// No description provided for @layoutDeleteCell.
  ///
  /// In en, this message translates to:
  /// **'Delete this key'**
  String get layoutDeleteCell;

  /// No description provided for @layoutRules.
  ///
  /// In en, this message translates to:
  /// **'Up to 10 keys a row. While row 2 has keys, row 1 holds 9 and ⋯ goes at its end. Dragging only moves a key within its row; to move it to the other row, delete it and add it there.'**
  String get layoutRules;

  /// No description provided for @layoutRestore.
  ///
  /// In en, this message translates to:
  /// **'Restore default layout'**
  String get layoutRestore;

  /// 「全局设置 › 命令」页的标题；术语表「命令▾」
  ///
  /// In en, this message translates to:
  /// **'Commands'**
  String get cmdsTitle;

  /// No description provided for @cmdsNewTitle.
  ///
  /// In en, this message translates to:
  /// **'New command'**
  String get cmdsNewTitle;

  /// No description provided for @cmdsEditTitle.
  ///
  /// In en, this message translates to:
  /// **'Edit command'**
  String get cmdsEditTitle;

  /// No description provided for @cmdsLabelHint.
  ///
  /// In en, this message translates to:
  /// **'Key label (what the bar shows)'**
  String get cmdsLabelHint;

  /// No description provided for @cmdsPickKey.
  ///
  /// In en, this message translates to:
  /// **'Pick a key'**
  String get cmdsPickKey;

  /// /clear 是送进终端的命令，不译
  ///
  /// In en, this message translates to:
  /// **'What to send, like /clear; empty = none'**
  String get cmdsTextHint;

  /// 切换：这个工具送文字
  ///
  /// In en, this message translates to:
  /// **'Text'**
  String get cmdsModeText;

  /// 切换：这个工具送一个按键
  ///
  /// In en, this message translates to:
  /// **'Key'**
  String get cmdsModeKey;

  /// No description provided for @cmdsResetRow.
  ///
  /// In en, this message translates to:
  /// **'Restore this one'**
  String get cmdsResetRow;

  /// No description provided for @cmdsAdd.
  ///
  /// In en, this message translates to:
  /// **'＋ New command'**
  String get cmdsAdd;

  /// No description provided for @cmdsReset.
  ///
  /// In en, this message translates to:
  /// **'Restore defaults'**
  String get cmdsReset;

  /// No description provided for @cmdsNote.
  ///
  /// In en, this message translates to:
  /// **'Commands show up only in text terminals where Claude Code, Codex, OpenCode or a similar tool is recognized.'**
  String get cmdsNote;

  /// 「全局设置 › 常用语」页的标题；术语表「常用语▾」
  ///
  /// In en, this message translates to:
  /// **'Phrases'**
  String get phrasesTitle;

  /// No description provided for @phrasesNewTitle.
  ///
  /// In en, this message translates to:
  /// **'New phrase'**
  String get phrasesNewTitle;

  /// No description provided for @phrasesEditTitle.
  ///
  /// In en, this message translates to:
  /// **'Edit phrase'**
  String get phrasesEditTitle;

  /// No description provided for @phrasesTextHint.
  ///
  /// In en, this message translates to:
  /// **'What to send'**
  String get phrasesTextHint;

  /// No description provided for @phrasesAfterTap.
  ///
  /// In en, this message translates to:
  /// **'When tapped'**
  String get phrasesAfterTap;

  /// No description provided for @phrasesSend.
  ///
  /// In en, this message translates to:
  /// **'Send and press Enter'**
  String get phrasesSend;

  /// No description provided for @phrasesPut.
  ///
  /// In en, this message translates to:
  /// **'Put in the input box'**
  String get phrasesPut;

  /// No description provided for @phrasesShowStrip.
  ///
  /// In en, this message translates to:
  /// **'Show the phrases bar'**
  String get phrasesShowStrip;

  /// No description provided for @phrasesShowStripNote.
  ///
  /// In en, this message translates to:
  /// **'Above the key bar. Tap one to send it and press Enter; your draft stays as it is'**
  String get phrasesShowStripNote;

  /// No description provided for @phrasesAdd.
  ///
  /// In en, this message translates to:
  /// **'＋ New phrase'**
  String get phrasesAdd;

  /// No description provided for @phrasesReset.
  ///
  /// In en, this message translates to:
  /// **'Restore defaults'**
  String get phrasesReset;

  /// No description provided for @phrasesNote.
  ///
  /// In en, this message translates to:
  /// **'A phrase always ends with Enter. If the remote computer is on a menu or a list, Enter picks the highlighted item, so look at the screen before you tap.'**
  String get phrasesNote;

  /// 快捷区设置页底下的灰字：设置存在哪
  ///
  /// In en, this message translates to:
  /// **'Only on this device (no center service)'**
  String get quickSyncLocal;

  /// No description provided for @quickSyncSynced.
  ///
  /// In en, this message translates to:
  /// **'Synced with the center service'**
  String get quickSyncSynced;

  /// device 是设备名
  ///
  /// In en, this message translates to:
  /// **'Synced with the center service on {device}'**
  String quickSyncSyncedOn(String device);

  /// No description provided for @quickSyncWaiting.
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the center service. Changes sync once it\'s back.'**
  String get quickSyncWaiting;

  /// 改名框里名字不合格时的提示
  ///
  /// In en, this message translates to:
  /// **'Names are 1–64 characters, on one line'**
  String get renameNameRule;

  /// No description provided for @renameFailed.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t rename. Try again later.'**
  String get renameFailed;

  /// 本机服务太旧，不支持这件事
  ///
  /// In en, this message translates to:
  /// **'Update this device\'s rApp service first'**
  String get renameUpgradeService;

  /// 改名笔灰着的原因
  ///
  /// In en, this message translates to:
  /// **'Not connected to the center service'**
  String get renameNoCenter;

  /// 改名笔灰着的原因
  ///
  /// In en, this message translates to:
  /// **'The center service is too old. Update it to rename.'**
  String get renameOldCenter;

  /// No description provided for @renameReopen.
  ///
  /// In en, this message translates to:
  /// **'Takes effect after you reopen the app'**
  String get renameReopen;

  /// 改名笔的提示和改名框的标题
  ///
  /// In en, this message translates to:
  /// **'Rename'**
  String get renameAction;

  /// No description provided for @renameNewName.
  ///
  /// In en, this message translates to:
  /// **'New name'**
  String get renameNewName;

  /// 本机卡片顶上的提示；id 是新设备号
  ///
  /// In en, this message translates to:
  /// **'Another device had the same device ID, so this one now has a new ID: {id}. Devices that added this one before need to add it again.'**
  String renameIdChanged(String id);

  /// 关掉提示的按钮
  ///
  /// In en, this message translates to:
  /// **'Got it'**
  String get renameGotIt;

  /// No description provided for @dataCantOpenFolder.
  ///
  /// In en, this message translates to:
  /// **'Can\'t open the folder'**
  String get dataCantOpenFolder;

  /// 输入数据目录新位置的框的标题
  ///
  /// In en, this message translates to:
  /// **'New location'**
  String get dataNewLocation;

  /// No description provided for @dataPathHint.
  ///
  /// In en, this message translates to:
  /// **'Full path to the folder'**
  String get dataPathHint;

  /// No description provided for @dataOk.
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get dataOk;

  /// 改数据目录确认框：新位置已有数据
  ///
  /// In en, this message translates to:
  /// **'{to} already has rApp data. It will be used as is, and nothing is copied from {from}. The service restarts, so open sessions drop once.'**
  String dataAdoptBody(String to, String from);

  /// 改数据目录确认框：复制过去
  ///
  /// In en, this message translates to:
  /// **'Copies the data in {from} to {to} and leaves the original where it is. The service restarts, so open sessions drop once.'**
  String dataCopyBody(String from, String to);

  /// No description provided for @dataMoveTitle.
  ///
  /// In en, this message translates to:
  /// **'Move the data folder?'**
  String get dataMoveTitle;

  /// 确认改数据目录的按钮
  ///
  /// In en, this message translates to:
  /// **'Move'**
  String get dataMoveConfirm;

  /// No description provided for @dataEnvSet.
  ///
  /// In en, this message translates to:
  /// **'Location set by the RAPP_HOME environment variable'**
  String get dataEnvSet;

  /// No description provided for @dataChangeLocation.
  ///
  /// In en, this message translates to:
  /// **'Change location…'**
  String get dataChangeLocation;

  /// No description provided for @dataBackToDefault.
  ///
  /// In en, this message translates to:
  /// **'Back to default'**
  String get dataBackToDefault;

  /// 术语：数据目录
  ///
  /// In en, this message translates to:
  /// **'Data folder'**
  String get dataTitle;

  /// 数据目录卡片的一行
  ///
  /// In en, this message translates to:
  /// **'Location'**
  String get dataLocation;

  /// No description provided for @dataOpen.
  ///
  /// In en, this message translates to:
  /// **'Open data folder'**
  String get dataOpen;

  /// 手机、平板本机卡片：本机的名字
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get iosLocalName;

  /// No description provided for @iosLocalDataUsage.
  ///
  /// In en, this message translates to:
  /// **'Data used'**
  String get iosLocalDataUsage;

  /// No description provided for @iosLocalCounting.
  ///
  /// In en, this message translates to:
  /// **'Counting…'**
  String get iosLocalCounting;

  /// No description provided for @iosLocalVersion.
  ///
  /// In en, this message translates to:
  /// **'Version'**
  String get iosLocalVersion;

  /// No description provided for @iosLocalKeepAwake.
  ///
  /// In en, this message translates to:
  /// **'Keep screen on'**
  String get iosLocalKeepAwake;

  /// No description provided for @iosLocalKeepAwakeNote.
  ///
  /// In en, this message translates to:
  /// **'The screen stays on while a session is open'**
  String get iosLocalKeepAwakeNote;

  /// 按钮：改中继地址和 key
  ///
  /// In en, this message translates to:
  /// **'Change access'**
  String get iosLocalChangeAccess;

  /// 按钮：设中继地址和 key
  ///
  /// In en, this message translates to:
  /// **'Set up access'**
  String get iosLocalSetUpAccess;

  /// 术语：本机；本机卡片标题
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get localTitle;

  /// 显示 key
  ///
  /// In en, this message translates to:
  /// **'Show'**
  String get localShow;

  /// 藏起 key（不是收起卡片）
  ///
  /// In en, this message translates to:
  /// **'Hide'**
  String get localHide;

  /// No description provided for @localNotSet.
  ///
  /// In en, this message translates to:
  /// **'Not set'**
  String get localNotSet;

  /// 中继的地址
  ///
  /// In en, this message translates to:
  /// **'Relay address'**
  String get localRelayAddress;

  /// No description provided for @localSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get localSave;

  /// No description provided for @localMultiAccount.
  ///
  /// In en, this message translates to:
  /// **'Several accounts are logged in on this Mac at once. Anyone who knows the rApp device password can work a background account remotely, without its login password. Give each account its own device password.'**
  String get localMultiAccount;

  /// No description provided for @localBadInstallerUrl.
  ///
  /// In en, this message translates to:
  /// **'Invalid installer link'**
  String get localBadInstallerUrl;

  /// No description provided for @localCantOpenBrowser.
  ///
  /// In en, this message translates to:
  /// **'Can\'t open the browser'**
  String get localCantOpenBrowser;

  /// No description provided for @localCheckFileVault.
  ///
  /// In en, this message translates to:
  /// **'FileVault is on: after a restart, the disk must be unlocked on this Mac first, so remote connections won\'t work'**
  String get localCheckFileVault;

  /// No description provided for @localCheckDaemon.
  ///
  /// In en, this message translates to:
  /// **'The background service isn\'t running: turn on rApp in System Settings → General → Login Items'**
  String get localCheckDaemon;

  /// No description provided for @localCheckData.
  ///
  /// In en, this message translates to:
  /// **'The data location can\'t be read at startup: this Mac can\'t be reached until someone logs in'**
  String get localCheckData;

  /// No description provided for @localCheckAutoRestart.
  ///
  /// In en, this message translates to:
  /// **'Won\'t start up by itself after a power failure: turn it on in System Settings → Energy'**
  String get localCheckAutoRestart;

  /// No description provided for @localCopiedConnect.
  ///
  /// In en, this message translates to:
  /// **'Connect string copied. It works like a password: send it only to yourself.'**
  String get localCopiedConnect;

  /// No description provided for @localAwake.
  ///
  /// In en, this message translates to:
  /// **'Stay awake while a terminal is working'**
  String get localAwake;

  /// No description provided for @localAwakeNote.
  ///
  /// In en, this message translates to:
  /// **'While a terminal is working or waiting for you, this computer won\'t go to sleep by itself. Closing the lid or a low battery still puts it to sleep.'**
  String get localAwakeNote;

  /// No description provided for @localAwakeHeld.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 terminal is working, so this computer stays awake} other{{count} terminals are working, so this computer stays awake}}'**
  String localAwakeHeld(int count);

  /// No description provided for @localAwakeHeldIdle.
  ///
  /// In en, this message translates to:
  /// **'The terminals just went idle. This computer can sleep again in about 2 minutes'**
  String get localAwakeHeldIdle;

  /// No description provided for @localAwakeFailing.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t keep this computer awake. It may go to sleep as usual.'**
  String get localAwakeFailing;

  /// No description provided for @localAutoLock.
  ///
  /// In en, this message translates to:
  /// **'Lock the screen when all remote apps close'**
  String get localAutoLock;

  /// 「不锁屏」是另一处开关的名字
  ///
  /// In en, this message translates to:
  /// **'“Don\'t lock” is on, so the screen won\'t lock for now'**
  String get localNoLockOn;

  /// No description provided for @localAutoLockNoteMac.
  ///
  /// In en, this message translates to:
  /// **'Once locked, B needs this Mac\'s login password to open the app.'**
  String get localAutoLockNoteMac;

  /// No description provided for @localAutoLockNotePc.
  ///
  /// In en, this message translates to:
  /// **'Once locked, B needs this computer\'s login password to open the app.'**
  String get localAutoLockNotePc;

  /// No description provided for @localNoServiceBinary.
  ///
  /// In en, this message translates to:
  /// **'Can\'t find rapp-service'**
  String get localNoServiceBinary;

  /// action 是 start / stop / restart（代码里的名字）
  ///
  /// In en, this message translates to:
  /// **'Done: {action}'**
  String localDone(String action);

  /// No description provided for @localCopiedId.
  ///
  /// In en, this message translates to:
  /// **'ID copied'**
  String get localCopiedId;

  /// No description provided for @localCopiedPassword.
  ///
  /// In en, this message translates to:
  /// **'Password copied'**
  String get localCopiedPassword;

  /// No description provided for @localCopiedKey.
  ///
  /// In en, this message translates to:
  /// **'Key copied'**
  String get localCopiedKey;

  /// No description provided for @localShowQr.
  ///
  /// In en, this message translates to:
  /// **'Show QR code'**
  String get localShowQr;

  /// No description provided for @localCopyId.
  ///
  /// In en, this message translates to:
  /// **'Copy ID'**
  String get localCopyId;

  /// No description provided for @localNoIdYet.
  ///
  /// In en, this message translates to:
  /// **'(none yet)'**
  String get localNoIdYet;

  /// 可展开的一行，前面有 ▸/▾
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 LAN address} other{{count} LAN addresses}}'**
  String localLanAddresses(int count);

  /// No description provided for @localPassword.
  ///
  /// In en, this message translates to:
  /// **'Password'**
  String get localPassword;

  /// No description provided for @localHidePassword.
  ///
  /// In en, this message translates to:
  /// **'Hide password'**
  String get localHidePassword;

  /// No description provided for @localShowPassword.
  ///
  /// In en, this message translates to:
  /// **'Show password'**
  String get localShowPassword;

  /// No description provided for @localCopyPassword.
  ///
  /// In en, this message translates to:
  /// **'Copy password'**
  String get localCopyPassword;

  /// No description provided for @localChangePassword.
  ///
  /// In en, this message translates to:
  /// **'Change password'**
  String get localChangePassword;

  /// No description provided for @localCopyConnect.
  ///
  /// In en, this message translates to:
  /// **'Copy connect string'**
  String get localCopyConnect;

  /// No description provided for @localName.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get localName;

  /// No description provided for @localNewPassword.
  ///
  /// In en, this message translates to:
  /// **'New password'**
  String get localNewPassword;

  /// No description provided for @localPasswordNote.
  ///
  /// In en, this message translates to:
  /// **'Once changed, every device connected to this computer is disconnected and needs the new password to connect again.'**
  String get localPasswordNote;

  /// No description provided for @localSaved.
  ///
  /// In en, this message translates to:
  /// **'Saved'**
  String get localSaved;

  /// No description provided for @localPasswordSavedAnyway.
  ///
  /// In en, this message translates to:
  /// **'The new password is in effect, but the list of logged-in devices wasn\'t cleared'**
  String get localPasswordSavedAnyway;

  /// No description provided for @localRelayConnected.
  ///
  /// In en, this message translates to:
  /// **'Connected'**
  String get localRelayConnected;

  /// No description provided for @localRelayConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting'**
  String get localRelayConnecting;

  /// reason 是断开的原因
  ///
  /// In en, this message translates to:
  /// **'Connecting: {reason}'**
  String localRelayConnectingWhy(String reason);

  /// No description provided for @localRelayError.
  ///
  /// In en, this message translates to:
  /// **'Error: {reason}'**
  String localRelayError(String reason);

  /// 术语：中继
  ///
  /// In en, this message translates to:
  /// **'Relay'**
  String get localRelay;

  /// No description provided for @localChangeRelay.
  ///
  /// In en, this message translates to:
  /// **'Change relay'**
  String get localChangeRelay;

  /// No description provided for @localStatus.
  ///
  /// In en, this message translates to:
  /// **'Status'**
  String get localStatus;

  /// No description provided for @localKeyChanged.
  ///
  /// In en, this message translates to:
  /// **'Security change: the relay\'s key changed'**
  String get localKeyChanged;

  /// No description provided for @localNewKeyBad.
  ///
  /// In en, this message translates to:
  /// **'Error: the new key is wrong'**
  String get localNewKeyBad;

  /// No description provided for @localKeyChangedNote.
  ///
  /// In en, this message translates to:
  /// **'This device is disconnected from the relay. Ask whoever runs the relay for the new key, then enter it.'**
  String get localKeyChangedNote;

  /// No description provided for @localEnterNewKey.
  ///
  /// In en, this message translates to:
  /// **'Enter new key'**
  String get localEnterNewKey;

  /// No description provided for @localPaste.
  ///
  /// In en, this message translates to:
  /// **'Paste'**
  String get localPaste;

  /// No description provided for @localCopyKey.
  ///
  /// In en, this message translates to:
  /// **'Copy key'**
  String get localCopyKey;

  /// No description provided for @localStart.
  ///
  /// In en, this message translates to:
  /// **'Start'**
  String get localStart;

  /// No description provided for @localStop.
  ///
  /// In en, this message translates to:
  /// **'Stop'**
  String get localStop;

  /// No description provided for @localRestart.
  ///
  /// In en, this message translates to:
  /// **'Restart'**
  String get localRestart;

  /// No description provided for @localService.
  ///
  /// In en, this message translates to:
  /// **'Service'**
  String get localService;

  /// No description provided for @localServiceDown.
  ///
  /// In en, this message translates to:
  /// **'Not running ({reason})'**
  String localServiceDown(String reason);

  /// No description provided for @localServiceUp.
  ///
  /// In en, this message translates to:
  /// **'Running'**
  String get localServiceUp;

  /// No description provided for @localPairedUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Can\'t read the list of logged-in devices. For now, the key alone lets devices in.'**
  String get localPairedUnreadable;

  /// No description provided for @localPermissions.
  ///
  /// In en, this message translates to:
  /// **'Permissions'**
  String get localPermissions;

  /// No description provided for @localDesktop.
  ///
  /// In en, this message translates to:
  /// **'Desktop'**
  String get localDesktop;

  /// No description provided for @localDesktopReady.
  ///
  /// In en, this message translates to:
  /// **'Other devices can connect'**
  String get localDesktopReady;

  /// No description provided for @localNoDesktop.
  ///
  /// In en, this message translates to:
  /// **'No desktop to share found'**
  String get localNoDesktop;

  /// Windows：服务装成哪种（不是终端的「常驻」）
  ///
  /// In en, this message translates to:
  /// **'Runs as'**
  String get localResident;

  /// No description provided for @localResidentSystem.
  ///
  /// In en, this message translates to:
  /// **'With system service'**
  String get localResidentSystem;

  /// No description provided for @localResidentUser.
  ///
  /// In en, this message translates to:
  /// **'Just for me'**
  String get localResidentUser;

  /// No description provided for @localDisplay.
  ///
  /// In en, this message translates to:
  /// **'Display'**
  String get localDisplay;

  /// No description provided for @localDisplayOn.
  ///
  /// In en, this message translates to:
  /// **'Display connected'**
  String get localDisplayOn;

  /// No description provided for @localNoDisplay.
  ///
  /// In en, this message translates to:
  /// **'No display found'**
  String get localNoDisplay;

  /// screen、access 是 ✓ 或 ✗
  ///
  /// In en, this message translates to:
  /// **'Screen Recording {screen}   Accessibility {access}'**
  String localPermissionMarks(String screen, String access);

  /// No description provided for @localSessions.
  ///
  /// In en, this message translates to:
  /// **'Sessions'**
  String get localSessions;

  /// 被别的设备连着的会话数
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 in use} other{{count} in use}}'**
  String localSessionsOpen(int count);

  /// No description provided for @localCapsUnknown.
  ///
  /// In en, this message translates to:
  /// **'Start or update the background service to see what this device can share.'**
  String get localCapsUnknown;

  /// No description provided for @localCapsDesktopTerminal.
  ///
  /// In en, this message translates to:
  /// **'This device can share its desktop, ports and text terminals. Sharing a single app isn\'t supported yet.'**
  String get localCapsDesktopTerminal;

  /// No description provided for @localCapsDesktop.
  ///
  /// In en, this message translates to:
  /// **'This device can share its desktop and ports. Sharing a single app isn\'t supported yet.'**
  String get localCapsDesktop;

  /// No description provided for @localCapsTerminal.
  ///
  /// In en, this message translates to:
  /// **'This device can share ports and text terminals. This service doesn\'t offer desktop sharing.'**
  String get localCapsTerminal;

  /// No description provided for @localCapsPorts.
  ///
  /// In en, this message translates to:
  /// **'This device can share ports. This service doesn\'t offer desktop sharing.'**
  String get localCapsPorts;

  /// 放行页顶上的说明
  ///
  /// In en, this message translates to:
  /// **'Kinds you open only apply to this device\'s Host; other terminals still ask you. 4 kinds always ask and can\'t be opened: changes you can\'t undo, spending money, acting in your name, and changing security settings themselves.'**
  String get trustNote;

  /// 放行给 Host 的一个 app；device 是设备名或设备号，app 是 app 名
  ///
  /// In en, this message translates to:
  /// **'Let Host use {app} on {device}'**
  String trustAppLabel(String device, String app);

  /// 放行设备列表里自己这一台（术语表：本机）
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get trustThisDevice;

  /// 术语表：放行；设置里那一行和设备列表页的标题
  ///
  /// In en, this message translates to:
  /// **'Auto-approve'**
  String get trustTitle;

  /// No description provided for @trustNoDevices.
  ///
  /// In en, this message translates to:
  /// **'No devices yet'**
  String get trustNoDevices;

  /// 放行改动失败
  ///
  /// In en, this message translates to:
  /// **'Didn\'t work: {error}'**
  String trustFailed(String error);

  /// 「这次不该放」确认框：没有要收回的
  ///
  /// In en, this message translates to:
  /// **'What already went through stays. This only resets the count for this kind of command.'**
  String get trustRegretNoClose;

  /// 「这次不该放」确认框；kind 是「只看不改的命令」那一类的名字
  ///
  /// In en, this message translates to:
  /// **'This turns off {kind}; those commands go back to asking you'**
  String trustRegretReadOnly(String kind);

  /// 同上，另外还收回几类；others 是用分隔符连起来的类名
  ///
  /// In en, this message translates to:
  /// **'This turns off {kind}; those commands go back to asking you. Also revokes {others}'**
  String trustRegretReadOnlyMore(String kind, String others);

  /// 「这次不该放」确认框
  ///
  /// In en, this message translates to:
  /// **'Revoke {others} and reset the count?'**
  String trustRegretOthers(String others);

  /// 确认框的确定按钮
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get trustConfirm;

  /// 只放行一条命令
  ///
  /// In en, this message translates to:
  /// **'This command: {command}'**
  String trustOneCommand(String command);

  /// 一台设备的放行页标题
  ///
  /// In en, this message translates to:
  /// **'Auto-approve · {device}'**
  String trustPageTitle(String device);

  /// No description provided for @trustLoading.
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get trustLoading;

  /// No description provided for @trustTooOld.
  ///
  /// In en, this message translates to:
  /// **'This device\'s rApp is too old for auto-approve'**
  String get trustTooOld;

  /// No description provided for @trustCantRead.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read: {error}'**
  String trustCantRead(String error);

  /// No description provided for @trustBuiltinHeading.
  ///
  /// In en, this message translates to:
  /// **'The 4 built-in kinds'**
  String get trustBuiltinHeading;

  /// 小标题：已经放开的种类
  ///
  /// In en, this message translates to:
  /// **'Opened'**
  String get trustOpenHeading;

  /// No description provided for @trustNoOthers.
  ///
  /// In en, this message translates to:
  /// **'Nothing else'**
  String get trustNoOthers;

  /// No description provided for @trustDefaultOpen.
  ///
  /// In en, this message translates to:
  /// **'Open by default in rApp'**
  String get trustDefaultOpen;

  /// 按钮：收回一类放行
  ///
  /// In en, this message translates to:
  /// **'Revoke'**
  String get trustRevoke;

  /// No description provided for @trustRecentHeading.
  ///
  /// In en, this message translates to:
  /// **'Recent'**
  String get trustRecentHeading;

  /// No description provided for @trustNoRecent.
  ///
  /// In en, this message translates to:
  /// **'Nothing in the last 7 days'**
  String get trustNoRecent;

  /// No description provided for @trustProposalsHeading.
  ///
  /// In en, this message translates to:
  /// **'You could hand these to Host'**
  String get trustProposalsHeading;

  /// No description provided for @trustProposalCount.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{You allowed this once and never denied it} other{You allowed this {count} times and never denied it}}'**
  String trustProposalCount(int count);

  /// No description provided for @trustNotNeeded.
  ///
  /// In en, this message translates to:
  /// **'No thanks'**
  String get trustNotNeeded;

  /// No description provided for @trustHandToHost.
  ///
  /// In en, this message translates to:
  /// **'Hand to Host'**
  String get trustHandToHost;

  /// 一条记录的时间；time 是 14:05 这样的时分
  ///
  /// In en, this message translates to:
  /// **'{month}/{day} {time}'**
  String trustWhen(int month, int day, String time);

  /// No description provided for @trustDecisionOpen.
  ///
  /// In en, this message translates to:
  /// **'Open, done without asking'**
  String get trustDecisionOpen;

  /// No description provided for @trustDecisionAllowedOnce.
  ///
  /// In en, this message translates to:
  /// **'Allowed once'**
  String get trustDecisionAllowedOnce;

  /// No description provided for @trustDecisionDenied.
  ///
  /// In en, this message translates to:
  /// **'Denied'**
  String get trustDecisionDenied;

  /// No description provided for @trustDecisionVoid.
  ///
  /// In en, this message translates to:
  /// **'Void'**
  String get trustDecisionVoid;

  /// No description provided for @trustDecisionExpired.
  ///
  /// In en, this message translates to:
  /// **'Expired'**
  String get trustDecisionExpired;

  /// No description provided for @trustDecisionRefused.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t let the terminal answer'**
  String get trustDecisionRefused;

  /// No description provided for @trustDecisionAnswered.
  ///
  /// In en, this message translates to:
  /// **'A person answered the prompt'**
  String get trustDecisionAnswered;

  /// No description provided for @trustDecisionOpened.
  ///
  /// In en, this message translates to:
  /// **'Opened'**
  String get trustDecisionOpened;

  /// No description provided for @trustDecisionClosed.
  ///
  /// In en, this message translates to:
  /// **'Revoked'**
  String get trustDecisionClosed;

  /// 记录里是谁：你自己
  ///
  /// In en, this message translates to:
  /// **'You'**
  String get trustWhoYou;

  /// 记录里是谁：不知道名字的终端
  ///
  /// In en, this message translates to:
  /// **'A terminal'**
  String get trustWhoTerminal;

  /// No description provided for @trustAlwaysAsk.
  ///
  /// In en, this message translates to:
  /// **'Always asks'**
  String get trustAlwaysAsk;

  /// No description provided for @trustUnknownCommand.
  ///
  /// In en, this message translates to:
  /// **'Unrecognized command'**
  String get trustUnknownCommand;

  /// 把几类的名字连起来的分隔符
  ///
  /// In en, this message translates to:
  /// **', '**
  String get trustListSeparator;

  /// No description provided for @trustYouSaid.
  ///
  /// In en, this message translates to:
  /// **'You said: {said}'**
  String trustYouSaid(String said);

  /// No description provided for @trustRegretted.
  ///
  /// In en, this message translates to:
  /// **'Marked: shouldn\'t have allowed'**
  String get trustRegretted;

  /// 按钮：标记这一次不该放
  ///
  /// In en, this message translates to:
  /// **'Shouldn\'t have allowed this'**
  String get trustRegret;

  /// No description provided for @trustOpenThisKind.
  ///
  /// In en, this message translates to:
  /// **'Open this kind'**
  String get trustOpenThisKind;

  /// kind 是命令种类的名字（照原样）
  ///
  /// In en, this message translates to:
  /// **'Open {kind}'**
  String trustOpenKind(String kind);

  /// No description provided for @trustOpenThisOne.
  ///
  /// In en, this message translates to:
  /// **'Open this one'**
  String get trustOpenThisOne;

  /// 中心服务里的一块数据
  ///
  /// In en, this message translates to:
  /// **'Settings'**
  String get syncBlockPrefs;

  /// No description provided for @syncBlockInputs.
  ///
  /// In en, this message translates to:
  /// **'Input history'**
  String get syncBlockInputs;

  /// No description provided for @syncBlockPins.
  ///
  /// In en, this message translates to:
  /// **'Pinned text'**
  String get syncBlockPins;

  /// No description provided for @syncBlockRules.
  ///
  /// In en, this message translates to:
  /// **'Status rules'**
  String get syncBlockRules;

  /// No description provided for @syncBlockState.
  ///
  /// In en, this message translates to:
  /// **'State'**
  String get syncBlockState;

  /// No description provided for @syncBlockDevices.
  ///
  /// In en, this message translates to:
  /// **'Device names'**
  String get syncBlockDevices;

  /// No description provided for @syncBlockGather.
  ///
  /// In en, this message translates to:
  /// **'Project data'**
  String get syncBlockGather;

  /// 术语表：能力目录
  ///
  /// In en, this message translates to:
  /// **'Directory'**
  String get syncBlockWho;

  /// No description provided for @syncSynced.
  ///
  /// In en, this message translates to:
  /// **'Synced'**
  String get syncSynced;

  /// No description provided for @syncPending.
  ///
  /// In en, this message translates to:
  /// **'Changes not sent yet'**
  String get syncPending;

  /// No description provided for @syncPendingFor.
  ///
  /// In en, this message translates to:
  /// **'Changes not sent yet ({minutes} min)'**
  String syncPendingFor(int minutes);

  /// No description provided for @syncLocal.
  ///
  /// In en, this message translates to:
  /// **'Only on this device'**
  String get syncLocal;

  /// No description provided for @syncOld.
  ///
  /// In en, this message translates to:
  /// **'Only on this device (center service too old)'**
  String get syncOld;

  /// No description provided for @syncWaiting.
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the center service; syncs once connected'**
  String get syncWaiting;

  /// No description provided for @syncQuickItems.
  ///
  /// In en, this message translates to:
  /// **'Phrases, commands, stars, keyboard layouts'**
  String get syncQuickItems;

  /// No description provided for @syncTitle.
  ///
  /// In en, this message translates to:
  /// **'Sync'**
  String get syncTitle;

  /// No description provided for @syncViaCenter.
  ///
  /// In en, this message translates to:
  /// **'Devices sync their data through the center service'**
  String get syncViaCenter;

  /// No description provided for @syncUsingCenter.
  ///
  /// In en, this message translates to:
  /// **'Using the center service on {device}'**
  String syncUsingCenter(String device);

  /// No description provided for @syncOtherCenter.
  ///
  /// In en, this message translates to:
  /// **'{device} also runs a center service. Devices may connect to different ones, and settings won\'t match'**
  String syncOtherCenter(String device);

  /// No description provided for @syncTurnItOff.
  ///
  /// In en, this message translates to:
  /// **'Turn it off'**
  String get syncTurnItOff;

  /// size 如 12.3 MB
  ///
  /// In en, this message translates to:
  /// **'The center service holds {size}'**
  String syncCenterSize(String size);

  /// No description provided for @syncCenterSizeOver.
  ///
  /// In en, this message translates to:
  /// **'The center service holds {size}. That\'s a lot; you could clean it up'**
  String syncCenterSizeOver(String size);

  /// No description provided for @syncCleanup.
  ///
  /// In en, this message translates to:
  /// **'Clean up…'**
  String get syncCleanup;

  /// No description provided for @syncRulesHistory.
  ///
  /// In en, this message translates to:
  /// **'Status rule history…'**
  String get syncRulesHistory;

  /// month 如 2026-11
  ///
  /// In en, this message translates to:
  /// **'Delete input history before {month}? It\'s deleted on every device and can\'t be recovered.'**
  String syncDropInputsConfirm(String month);

  /// No description provided for @syncDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get syncDelete;

  /// No description provided for @syncDropFailed.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t delete. Try again later'**
  String get syncDropFailed;

  /// No description provided for @syncDroppedEntries.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Deleted 1 entry} other{Deleted {count} entries}}'**
  String syncDroppedEntries(int count);

  /// No description provided for @syncCleanupTitle.
  ///
  /// In en, this message translates to:
  /// **'Clean up center service data'**
  String get syncCleanupTitle;

  /// No description provided for @syncBlockSize.
  ///
  /// In en, this message translates to:
  /// **'{name}: {size}'**
  String syncBlockSize(String name, String size);

  /// No description provided for @syncInputsHint.
  ///
  /// In en, this message translates to:
  /// **'Pick a month to delete all input history before it.'**
  String get syncInputsHint;

  /// No description provided for @syncLoading.
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get syncLoading;

  /// No description provided for @syncNoInputs.
  ///
  /// In en, this message translates to:
  /// **'No input history on the center service'**
  String get syncNoInputs;

  /// No description provided for @syncMonthLine.
  ///
  /// In en, this message translates to:
  /// **'{month}: {count, plural, =1{1 entry} other{{count} entries}}, {size}'**
  String syncMonthLine(String month, int count, String size);

  /// No description provided for @syncDropBeforeMonth.
  ///
  /// In en, this message translates to:
  /// **'Delete before {month}'**
  String syncDropBeforeMonth(String month);

  /// No description provided for @syncPinsHint.
  ///
  /// In en, this message translates to:
  /// **'Unpin it in the clipboard and it\'s deleted on every device.'**
  String get syncPinsHint;

  /// No description provided for @syncOldRules.
  ///
  /// In en, this message translates to:
  /// **'Old status rule versions'**
  String get syncOldRules;

  /// No description provided for @syncOpenRulesHistory.
  ///
  /// In en, this message translates to:
  /// **'Open status rule history…'**
  String get syncOpenRulesHistory;

  /// No description provided for @syncVersionDeleted.
  ///
  /// In en, this message translates to:
  /// **'(This version is a deletion)'**
  String get syncVersionDeleted;

  /// No description provided for @syncVersionUnreadable.
  ///
  /// In en, this message translates to:
  /// **'Can\'t read this version'**
  String get syncVersionUnreadable;

  /// No description provided for @syncRestored.
  ///
  /// In en, this message translates to:
  /// **'Restored this version'**
  String get syncRestored;

  /// No description provided for @syncRestoreFailed.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t restore'**
  String get syncRestoreFailed;

  /// No description provided for @syncRestore.
  ///
  /// In en, this message translates to:
  /// **'Restore this version'**
  String get syncRestore;

  /// No description provided for @syncDropVersionsConfirm.
  ///
  /// In en, this message translates to:
  /// **'Delete old versions before {when}? The one in use stays.'**
  String syncDropVersionsConfirm(String when);

  /// No description provided for @syncDropVersionsFailed.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t delete'**
  String get syncDropVersionsFailed;

  /// No description provided for @syncDroppedVersions.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{Deleted 1 old version} other{Deleted {count} old versions}}'**
  String syncDroppedVersions(int count);

  /// No description provided for @syncRulesHistoryTitle.
  ///
  /// In en, this message translates to:
  /// **'Status rule history'**
  String get syncRulesHistoryTitle;

  /// No description provided for @syncHistoryNeedsCenter.
  ///
  /// In en, this message translates to:
  /// **'Connect to a center service that keeps history to see this'**
  String get syncHistoryNeedsCenter;

  /// No description provided for @syncNoRules.
  ///
  /// In en, this message translates to:
  /// **'You have no status rules yet'**
  String get syncNoRules;

  /// No description provided for @syncAllRules.
  ///
  /// In en, this message translates to:
  /// **'All rules'**
  String get syncAllRules;

  /// 跟在版本时间后面的标记
  ///
  /// In en, this message translates to:
  /// **' (in use)'**
  String get syncVersionInUse;

  /// 跟在版本时间后面的标记
  ///
  /// In en, this message translates to:
  /// **' (deleted)'**
  String get syncVersionDeletedMark;

  /// No description provided for @syncDropBeforeTooltip.
  ///
  /// In en, this message translates to:
  /// **'Delete old versions before this one'**
  String get syncDropBeforeTooltip;

  /// 重启 rapp-service 的按钮名（脚注里引用）
  ///
  /// In en, this message translates to:
  /// **'Restart'**
  String get permRestart;

  /// No description provided for @permOpenSettings.
  ///
  /// In en, this message translates to:
  /// **'Open System Settings'**
  String get permOpenSettings;

  /// No description provided for @permResetRecords.
  ///
  /// In en, this message translates to:
  /// **'Still ✗ after turning it on in Settings? Reset the records'**
  String get permResetRecords;

  /// No description provided for @permAccessibilityManual.
  ///
  /// In en, this message translates to:
  /// **'Remove the old Accessibility record in System Settings: select rApp, click “−”, then add it again.'**
  String get permAccessibilityManual;

  /// button 是旁边那个重启按钮的名字
  ///
  /// In en, this message translates to:
  /// **'This turns ✓ by itself once allowed. If it doesn\'t, click “{button}”.'**
  String permAutoCheck(String button);

  /// No description provided for @permGuideTitle.
  ///
  /// In en, this message translates to:
  /// **'Let another computer use the apps on this one'**
  String get permGuideTitle;

  /// No description provided for @permServiceNotRunning.
  ///
  /// In en, this message translates to:
  /// **'Service isn\'t running'**
  String get permServiceNotRunning;

  /// No description provided for @permRestartService.
  ///
  /// In en, this message translates to:
  /// **'Restart service'**
  String get permRestartService;

  /// No description provided for @permLater.
  ///
  /// In en, this message translates to:
  /// **'Later'**
  String get permLater;

  /// No description provided for @permDone.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get permDone;

  /// No description provided for @stateConnected.
  ///
  /// In en, this message translates to:
  /// **'Connected to {url}'**
  String stateConnected(String url);

  /// No description provided for @stateUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Can\'t connect'**
  String get stateUnreachable;

  /// No description provided for @stateNone.
  ///
  /// In en, this message translates to:
  /// **'No center service found'**
  String get stateNone;

  /// 状态：中心服务关了
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get stateOff;

  /// No description provided for @stateConnecting.
  ///
  /// In en, this message translates to:
  /// **'Connecting…'**
  String get stateConnecting;

  /// 术语表：分享外链
  ///
  /// In en, this message translates to:
  /// **'Share link'**
  String get stateShareLink;

  /// No description provided for @stateShareForever.
  ///
  /// In en, this message translates to:
  /// **'Never expires by default'**
  String get stateShareForever;

  /// No description provided for @stateShareDays.
  ///
  /// In en, this message translates to:
  /// **'{days, plural, =1{Expires in 1 day by default} other{Expires in {days} days by default}}'**
  String stateShareDays(int days);

  /// No description provided for @stateShareNotSet.
  ///
  /// In en, this message translates to:
  /// **'Not set up yet'**
  String get stateShareNotSet;

  /// 术语表：中心服务
  ///
  /// In en, this message translates to:
  /// **'Center service'**
  String get stateTitle;

  /// No description provided for @stateAuto.
  ///
  /// In en, this message translates to:
  /// **'Automatic'**
  String get stateAuto;

  /// 选项：不找中心服务
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get stateModeOff;

  /// No description provided for @stateManual.
  ///
  /// In en, this message translates to:
  /// **'Enter address'**
  String get stateManual;

  /// No description provided for @accessLogTitle.
  ///
  /// In en, this message translates to:
  /// **'Access log'**
  String get accessLogTitle;

  /// No description provided for @accessLogRefresh.
  ///
  /// In en, this message translates to:
  /// **'Refresh'**
  String get accessLogRefresh;

  /// No description provided for @accessLogReadFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read: {error}'**
  String accessLogReadFailed(String error);

  /// No description provided for @accessLogLoading.
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get accessLogLoading;

  /// No description provided for @accessLogEmpty.
  ///
  /// In en, this message translates to:
  /// **'(Nothing yet)'**
  String get accessLogEmpty;

  /// No description provided for @accessLogMore.
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get accessLogMore;

  /// No description provided for @accessLogOpenFolder.
  ///
  /// In en, this message translates to:
  /// **'Open log folder'**
  String get accessLogOpenFolder;

  /// Settings section title
  ///
  /// In en, this message translates to:
  /// **'App lock'**
  String get appLockTitle;

  /// Switch that turns the app lock on
  ///
  /// In en, this message translates to:
  /// **'Ask for the password when rApp opens'**
  String get appLockAskFirst;

  /// Label above the Mine / Not mine choice. kind: device (phone, tablet) or computer
  ///
  /// In en, this message translates to:
  /// **'{kind, select, device{Whose device is this} other{Whose computer is this}}'**
  String appLockWhose(String kind);

  /// Answer: this device is mine
  ///
  /// In en, this message translates to:
  /// **'Mine'**
  String get appLockMine;

  /// Answer: a public / borrowed device. kind: device or computer
  ///
  /// In en, this message translates to:
  /// **'{kind, select, device{This isn\'t my device} other{This isn\'t my computer}}'**
  String appLockNotMine(String kind);

  /// Switch / icon label. method: face or fingerprint
  ///
  /// In en, this message translates to:
  /// **'{method, select, face{Unlock with face} other{Unlock with fingerprint}}'**
  String appLockQuick(String method);

  /// What a device marked not mine does. kind: device or computer
  ///
  /// In en, this message translates to:
  /// **'{kind, select, device{Others can\'t connect in. Erased once you\'re away over 1 minute.} other{Others can\'t connect in. Erased when you close the window.}}'**
  String appLockPublicNote(String kind);

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Change password'**
  String get appLockChangePin;

  /// Button: erase rApp data on this device and quit
  ///
  /// In en, this message translates to:
  /// **'Erase and quit'**
  String get appLockWipeQuit;

  /// Confirm dialog title
  ///
  /// In en, this message translates to:
  /// **'Erase and quit?'**
  String get appLockWipeAsk;

  /// Confirm dialog body. kind: device or computer
  ///
  /// In en, this message translates to:
  /// **'{kind, select, device{This deletes rApp\'s data on this device, then quits.} other{This deletes rApp\'s data on this computer, then quits.}}'**
  String appLockWipeBody(String kind);

  /// A wipe failed; why comes from the service
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t erase: {why}'**
  String appLockWipeFailed(String why);

  /// Password prompt
  ///
  /// In en, this message translates to:
  /// **'New password (4 to 20 characters)'**
  String get appLockNewPin;

  /// Under the password field
  ///
  /// In en, this message translates to:
  /// **'Wrong password. Try again.'**
  String get appLockWrong;

  /// Wait after wrong passwords
  ///
  /// In en, this message translates to:
  /// **'Too many wrong tries. Try again in {seconds, plural, =1{1 second} other{{seconds} seconds}}.'**
  String appLockWait(int seconds);

  /// Password prompt
  ///
  /// In en, this message translates to:
  /// **'Enter password'**
  String get appLockEnterPin;

  /// Password prompt, second time
  ///
  /// In en, this message translates to:
  /// **'Enter it again'**
  String get appLockAgain;

  /// The two passwords differ
  ///
  /// In en, this message translates to:
  /// **'They don\'t match. Enter it again.'**
  String get appLockMismatch;

  /// Turning the lock on failed; error from the service
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t turn it on: {error}'**
  String appLockNotSet(String error);

  /// Password prompt
  ///
  /// In en, this message translates to:
  /// **'Enter your current password'**
  String get appLockEnterCurrent;

  /// Snack bar
  ///
  /// In en, this message translates to:
  /// **'Password changed'**
  String get appLockChanged;

  /// Snack bar
  ///
  /// In en, this message translates to:
  /// **'Current password is wrong. Nothing changed.'**
  String get appLockCurrentWrong;

  /// First-run password prompt
  ///
  /// In en, this message translates to:
  /// **'Set a password (4 to 20 characters)'**
  String get lockFirstRunSetPin;

  /// The service has no device ID yet
  ///
  /// In en, this message translates to:
  /// **'This device is still getting ready. Try again in a few seconds.'**
  String get lockFirstRunPreparing;

  /// The two passwords differ
  ///
  /// In en, this message translates to:
  /// **'They don\'t match. Set it again.'**
  String get lockFirstRunMismatch;

  /// Answer button
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get lockFirstRunOk;

  /// method: face or fingerprint
  ///
  /// In en, this message translates to:
  /// **'{method, select, face{Unlock with face from now on?} other{Unlock with fingerprint from now on?}}'**
  String lockFirstRunQuickAsk(String method);

  /// Answer: no face / fingerprint unlock
  ///
  /// In en, this message translates to:
  /// **'No'**
  String get lockFirstRunNo;

  /// First-run question. kind: device or computer
  ///
  /// In en, this message translates to:
  /// **'{kind, select, device{Whose device is this?} other{Whose computer is this?}}'**
  String lockFirstRunWhose(String kind);

  /// Skip setting a lock
  ///
  /// In en, this message translates to:
  /// **'Later'**
  String get lockFirstRunLater;

  /// Lock screen when the hub never answers
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach rApp\'s background service. Quit and open it again.'**
  String get lockScreenHubStuck;

  /// Reason shown in the system face / fingerprint prompt
  ///
  /// In en, this message translates to:
  /// **'Unlock rApp'**
  String get lockScreenUnlockReason;

  /// Lock screen during a wipe
  ///
  /// In en, this message translates to:
  /// **'Erasing…'**
  String get lockScreenWiping;

  /// Link on the lock screen
  ///
  /// In en, this message translates to:
  /// **'Erase this device\'s data'**
  String get lockScreenWipeData;

  /// Link on the lock screen
  ///
  /// In en, this message translates to:
  /// **'Quit'**
  String get lockScreenQuit;

  /// Lock screen
  ///
  /// In en, this message translates to:
  /// **'The lock\'s record can\'t be read'**
  String get lockScreenBroken;

  /// E-ink screens: the wait in minutes
  ///
  /// In en, this message translates to:
  /// **'Too many wrong tries. You can try again in under {minutes, plural, =1{1 minute} other{{minutes} minutes}}.'**
  String lockScreenWaitMinutes(int minutes);

  /// Link on the lock screen
  ///
  /// In en, this message translates to:
  /// **'Forgot password'**
  String get lockScreenForgot;

  /// What Forgot password says before it wipes
  ///
  /// In en, this message translates to:
  /// **'This deletes rApp\'s data on this device: the devices you added, access keys, saved passwords, and files sent and received. Your other files stay. It can\'t delete what\'s already been copied off. If you think something leaked, change the remote computer\'s password.'**
  String get wipeForgotBody;

  /// The last wipe failed without a reason
  ///
  /// In en, this message translates to:
  /// **'No reason was recorded'**
  String get wipeNoReason;

  /// At start, after a wipe that did not finish; items joined by wipeJoin
  ///
  /// In en, this message translates to:
  /// **'The last erase didn\'t finish: {items}'**
  String wipeLastLeft(String items);

  /// Separator between the items of wipeLastLeft
  ///
  /// In en, this message translates to:
  /// **'; '**
  String get wipeJoin;

  /// Wipe could not start
  ///
  /// In en, this message translates to:
  /// **'Can\'t find the rapp command, so can\'t erase'**
  String get wipeNoCli;

  /// Confirm button of Forgot password
  ///
  /// In en, this message translates to:
  /// **'Erase'**
  String get wipeYes;

  /// Screen reader label of the backspace key
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get keypadDelete;

  /// Screen reader label of the check key
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get keypadDone;

  /// Idle lock countdown
  ///
  /// In en, this message translates to:
  /// **'Locking in {secs, plural, =1{1 second} other{{secs} seconds}}. Move to keep it open.'**
  String idleNotice(int secs);

  /// Page title
  ///
  /// In en, this message translates to:
  /// **'Open source licenses'**
  String get licensesTitle;

  /// Top of the page
  ///
  /// In en, this message translates to:
  /// **'rApp is built on these open source projects. Thanks to their authors.'**
  String get licensesThanks;

  /// Under a project name: what it does here and its licence
  ///
  /// In en, this message translates to:
  /// **'{use}. {license} license'**
  String licensesLine(String use, String license);

  /// Opens the licence texts
  ///
  /// In en, this message translates to:
  /// **'Full license texts'**
  String get licensesFullTexts;

  /// Project name
  ///
  /// In en, this message translates to:
  /// **'sherpa-onnx (k2-fsa)'**
  String get licensesNameSherpaOnnx;

  /// Project name
  ///
  /// In en, this message translates to:
  /// **'ONNX Runtime (Microsoft)'**
  String get licensesNameOnnxRuntime;

  /// Project name
  ///
  /// In en, this message translates to:
  /// **'ort (pyke)'**
  String get licensesNameOrt;

  /// Project name
  ///
  /// In en, this message translates to:
  /// **'rime-ice'**
  String get licensesNameRimeIce;

  /// Project name
  ///
  /// In en, this message translates to:
  /// **'markdown (Dart)'**
  String get licensesNameMarkdown;

  /// Project name
  ///
  /// In en, this message translates to:
  /// **'ConPTY (Microsoft)'**
  String get licensesNameConpty;

  /// Project name
  ///
  /// In en, this message translates to:
  /// **'WebView2 SDK (Microsoft)'**
  String get licensesNameWebview2;

  /// Project names
  ///
  /// In en, this message translates to:
  /// **'Tokio, Quinn, rustls'**
  String get licensesNameNet;

  /// Project name
  ///
  /// In en, this message translates to:
  /// **'PSD2Live web player'**
  String get licensesNameP2l;

  /// Licence of Nerd Fonts
  ///
  /// In en, this message translates to:
  /// **'MIT (icons have their own licenses)'**
  String get licensesNerdLicense;

  /// What X-ASR does in rApp
  ///
  /// In en, this message translates to:
  /// **'Offline speech recognition models for Chinese and English. They aren\'t in the installer: they download from GitHub or ModelScope only after you tap Download'**
  String get licensesUseXAsr;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Provides the converted X-ASR models for download; the recognition decoding follows it'**
  String get licensesUseSherpaOnnx;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Runs the speech models on this device'**
  String get licensesUseOnnxRuntime;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Rust bindings and prebuilt libraries for ONNX Runtime'**
  String get licensesUseOrt;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Android\'s recording and recognition interface, adapted from it'**
  String get licensesUseVoicekey;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Engine of the built-in input method'**
  String get licensesUseLibrime;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Dictionary and schema of the built-in input method'**
  String get licensesUseRimeIce;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Parses fetched Markdown documents'**
  String get licensesUseMarkdown;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Detecting and scanning what terminal programs are doing, ported from it'**
  String get licensesUseGascity;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Parsing terminal programs\' status reports, ported from it'**
  String get licensesUseZellij;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Runtime for Windows text terminals'**
  String get licensesUseConpty;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Shows the project canvas on Windows'**
  String get licensesUseWebview2;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Shows the project canvas on Linux, using the system\'s own copy'**
  String get licensesUseWebkitgtk;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Font for terminals and monospaced text'**
  String get licensesUseJetbrainsMono;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Icons and Powerline symbols in terminals'**
  String get licensesUseNerdFonts;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Network connections'**
  String get licensesUseNet;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'The Round table knights page on iPhone and iPad'**
  String get licensesUseRoundtable;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'Makes the characters at Round table knights move'**
  String get licensesUseP2l;

  /// What it does in rApp
  ///
  /// In en, this message translates to:
  /// **'User interface'**
  String get licensesUseFlutter;

  /// Dialog title
  ///
  /// In en, this message translates to:
  /// **'Allow UDP {port}'**
  String firewallAllowTitle(String port);

  /// Firewall help
  ///
  /// In en, this message translates to:
  /// **'With UFW, run this command in a terminal on this device to allow only that device. With another firewall, add a matching inbound UDP rule.'**
  String get firewallUfwHelp;

  /// Text field label
  ///
  /// In en, this message translates to:
  /// **'IP of the device to allow'**
  String get firewallPeerLabel;

  /// Firewall help
  ///
  /// In en, this message translates to:
  /// **'Enter the other device\'s IPv4 or IPv6 address to see the command.'**
  String get firewallPeerEmpty;

  /// Firewall help
  ///
  /// In en, this message translates to:
  /// **'After changing the rule, have the other device try connecting again. Old block records stay for a while; no block record doesn\'t mean the network is clear.'**
  String get firewallAfter;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Copy command'**
  String get firewallCopyCommand;

  /// Snack bar
  ///
  /// In en, this message translates to:
  /// **'Allow command copied'**
  String get firewallCopied;

  /// peers: IP addresses joined by firewallPeerJoin
  ///
  /// In en, this message translates to:
  /// **'In the last 10 minutes UFW blocked UDP {port} requests from {peers}. Make sure these devices are allowed, then try connecting again.'**
  String firewallBlocked(String peers, String port);

  /// Separator between IP addresses in firewallBlocked
  ///
  /// In en, this message translates to:
  /// **', '**
  String get firewallPeerJoin;

  /// Firewall status
  ///
  /// In en, this message translates to:
  /// **'UFW is on. Make sure other devices may reach UDP {port} on this device; the service running doesn\'t mean the port is open.'**
  String firewallUfwOn(String port);

  /// Firewall status
  ///
  /// In en, this message translates to:
  /// **'Direct LAN connections use UDP {port}. If other devices time out, check that this device\'s firewall allows this port.'**
  String firewallLan(String port);

  /// Firewall status
  ///
  /// In en, this message translates to:
  /// **'No recent UFW block records. That doesn\'t mean the port is open.'**
  String get firewallNoRecord;

  /// Firewall status
  ///
  /// In en, this message translates to:
  /// **'Block records not checked yet. With your permission, the system log can be checked.'**
  String get firewallUnchecked;

  /// Button while checking
  ///
  /// In en, this message translates to:
  /// **'Checking…'**
  String get firewallChecking;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Check block records (asks permission)'**
  String get firewallCheck;

  /// Button: how to open the port
  ///
  /// In en, this message translates to:
  /// **'How to allow'**
  String get firewallHowTo;

  /// Small print
  ///
  /// In en, this message translates to:
  /// **'The check only reads recent UFW logs. It may ask for an admin password and never changes firewall rules.'**
  String get firewallCheckNote;

  /// Error
  ///
  /// In en, this message translates to:
  /// **'Can\'t check for updates right now. You can open the releases page.'**
  String get linuxUpdateNoCheck;

  /// Error
  ///
  /// In en, this message translates to:
  /// **'Can\'t open the browser'**
  String get linuxUpdateNoBrowser;

  /// Installed version
  ///
  /// In en, this message translates to:
  /// **'Current {version} · Omarchy / Linux'**
  String linuxUpdateCurrent(String version);

  /// Status
  ///
  /// In en, this message translates to:
  /// **'Checking'**
  String get linuxUpdateChecking;

  /// Status
  ///
  /// In en, this message translates to:
  /// **'{version} has no Linux package yet'**
  String linuxUpdateNoAsset(String version);

  /// Status
  ///
  /// In en, this message translates to:
  /// **'The released Linux version {version} is older than this one. No need to downgrade.'**
  String linuxUpdateOlder(String version);

  /// Status
  ///
  /// In en, this message translates to:
  /// **'Already on the latest Linux release {version}'**
  String linuxUpdateLatest(String version);

  /// Status: on the newest Linux package, but a later release (Mac, phones, headless) has no Linux package yet
  ///
  /// In en, this message translates to:
  /// **'The Linux package stops at {version}. The latest release, {newest}, has no Linux package yet'**
  String linuxUpdateBehind(String version, String newest);

  /// Status
  ///
  /// In en, this message translates to:
  /// **'Latest Linux release {version} · install the package with your system package manager'**
  String linuxUpdateNewer(String version);

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Releases page'**
  String get linuxUpdatePage;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Download Linux package'**
  String get linuxUpdatePackage;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Download portable Linux build'**
  String get linuxUpdatePortable;

  /// Section title (glossary: 版本升级)
  ///
  /// In en, this message translates to:
  /// **'Updates'**
  String get updateTitle;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Check for updates'**
  String get updateCheck;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Update now'**
  String get updateApply;

  /// Button: accept a signature change
  ///
  /// In en, this message translates to:
  /// **'Install anyway'**
  String get updateApplyAnyway;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Skip this version'**
  String get updateDismiss;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Open installer'**
  String get updateOpenPage;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Download installer'**
  String get updateReinstall;

  /// Switch
  ///
  /// In en, this message translates to:
  /// **'Update automatically'**
  String get updateAuto;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Go back to the previous version'**
  String get updateRollback;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Update'**
  String get androidUpdateUpdate;

  /// Button: the system setting that allows installing
  ///
  /// In en, this message translates to:
  /// **'Open settings'**
  String get androidUpdateOpenSettings;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Install'**
  String get androidUpdateInstall;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get androidUpdateRetry;

  /// Dialog title (glossary)
  ///
  /// In en, this message translates to:
  /// **'Share link'**
  String get shareTitle;

  /// Field error
  ///
  /// In en, this message translates to:
  /// **'Use an address that starts with https://'**
  String get shareBadBase;

  /// Field error
  ///
  /// In en, this message translates to:
  /// **'Enter the key'**
  String get shareNoKey;

  /// Save failed
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t save: {error}'**
  String shareNotSaved(String error);

  /// Field label
  ///
  /// In en, this message translates to:
  /// **'Service address'**
  String get shareBase;

  /// Field label
  ///
  /// In en, this message translates to:
  /// **'Key'**
  String get shareKey;

  /// Label above the expiry choices
  ///
  /// In en, this message translates to:
  /// **'Default expiry'**
  String get shareExpiry;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get shareSave;

  /// Android: where My folder comes from
  ///
  /// In en, this message translates to:
  /// **'Put a Rime folder in Android/data/com.rapphub.rapp/files/Rime to choose it'**
  String get rimeFolderHintAndroid;

  /// iOS: where My folder comes from (the Files app)
  ///
  /// In en, this message translates to:
  /// **'Put a Rime folder in Files → rApp → Rime to choose it'**
  String get rimeFolderHintIos;

  /// Input method status
  ///
  /// In en, this message translates to:
  /// **'Deploying…'**
  String get rimeDeploying;

  /// Input method status
  ///
  /// In en, this message translates to:
  /// **'Ready'**
  String get rimeReady;

  /// Input method status; message from the engine
  ///
  /// In en, this message translates to:
  /// **'Error: {message}'**
  String rimeError(String message);

  /// Dictionary choice
  ///
  /// In en, this message translates to:
  /// **'Built-in rime-ice'**
  String get rimeBundled;

  /// Dictionary choice
  ///
  /// In en, this message translates to:
  /// **'My folder'**
  String get rimeMine;

  /// Button
  ///
  /// In en, this message translates to:
  /// **'Redeploy'**
  String get rimeRedeploy;

  /// 「全局设置」里的一页和手机设置里的一行：推送通知 / 后台提醒
  ///
  /// In en, this message translates to:
  /// **'Notifications'**
  String get pushPage;

  /// iOS 的开关
  ///
  /// In en, this message translates to:
  /// **'Push notifications'**
  String get pushSwitchIos;

  /// 安卓的开关
  ///
  /// In en, this message translates to:
  /// **'Background alerts'**
  String get pushSwitchAndroid;

  /// 开关下面的说明：发什么、不发什么
  ///
  /// In en, this message translates to:
  /// **'When something needs you, your phone shows “Something needs you”, even when rApp is closed. Only the count is sent: no commands, session names or computer names.'**
  String get pushNoteIos;

  /// 开关下面的说明：发什么、耗电
  ///
  /// In en, this message translates to:
  /// **'When something needs you, your phone shows “Something needs you”, even when rApp is in the background. rApp keeps running for this, so it uses more battery.'**
  String get pushNoteAndroid;

  /// 正在打开
  ///
  /// In en, this message translates to:
  /// **'Turning on…'**
  String get pushWorking;

  /// 系统通知权限没给
  ///
  /// In en, this message translates to:
  /// **'Notifications are off for rApp. Turn them on in Settings.'**
  String get pushDenied;

  /// 这个包没有推送权限（entitlement）
  ///
  /// In en, this message translates to:
  /// **'This version can\'t receive push yet.'**
  String get pushNoEntitlement;

  /// 推送网关还没配密钥
  ///
  /// In en, this message translates to:
  /// **'Push service isn\'t set up yet.'**
  String get pushNotSetUp;

  /// 领票或令牌失败
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t turn it on. Try again later.'**
  String get pushFailed;

  /// 安静时段开关
  ///
  /// In en, this message translates to:
  /// **'Quiet hours'**
  String get pushQuiet;

  /// 安静时段的说明
  ///
  /// In en, this message translates to:
  /// **'No notifications from {from} to {to}.'**
  String pushQuietNote(String from, String to);

  /// 安静时段开始时间按钮的前缀
  ///
  /// In en, this message translates to:
  /// **'Start'**
  String get pushQuietFrom;

  /// 安静时段结束时间按钮的前缀
  ///
  /// In en, this message translates to:
  /// **'End'**
  String get pushQuietTo;

  /// 安卓：打开厂商的自启动/后台/电池设置
  ///
  /// In en, this message translates to:
  /// **'Allow background running'**
  String get pushVendor;

  /// 安卓：为什么要去厂商设置
  ///
  /// In en, this message translates to:
  /// **'Some phones close apps in the background. Let rApp start on its own and run in the background, and don\'t limit its battery.'**
  String get pushVendorNote;

  /// 安卓：厂商设置页一个都没打开
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t open the settings. Find rApp under Apps in Settings.'**
  String get pushVendorNone;

  /// 安卓通知的标题
  ///
  /// In en, this message translates to:
  /// **'rApp'**
  String get pushTitle;

  /// 安卓通知的正文：有几件事等你
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Something needs you} other{{n} things need you}}'**
  String pushNeeds(int n);

  /// 安卓常驻通知：替你看着几台电脑
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =0{rApp is watching for things that need you} =1{rApp is watching 1 computer} other{rApp is watching {n} computers}}'**
  String pushWatching(int n);

  /// 安卓通知渠道名：等你的事
  ///
  /// In en, this message translates to:
  /// **'Something needs you'**
  String get pushChannelNeeds;

  /// 安卓通知渠道名：常驻的那一条
  ///
  /// In en, this message translates to:
  /// **'Background alerts'**
  String get pushChannelWatch;

  /// 安卓通知渠道名：安全巡检的提醒，系统设置里能单独关
  ///
  /// In en, this message translates to:
  /// **'Security check'**
  String get pushChannelSec;

  /// 放行页一节的标题（审批分档）：人在卡片上按了「这个会话都允许」「在项目里都允许」留下的规则
  ///
  /// In en, this message translates to:
  /// **'Approvals you allowed'**
  String get trustApproveHeading;

  /// 审批放行一节的说明
  ///
  /// In en, this message translates to:
  /// **'AI tools get these kinds of requests allowed without asking you. Dangerous commands are still asked every time.'**
  String get trustApproveNote;

  /// 一条会话规则的范围；term 是终端名
  ///
  /// In en, this message translates to:
  /// **'This session · {term}'**
  String trustApproveSession(String term);

  /// 一条项目规则的范围；project 是项目目录名
  ///
  /// In en, this message translates to:
  /// **'This project · {project}'**
  String trustApproveProject(String project);

  /// 记录：人按了「这个会话都允许」
  ///
  /// In en, this message translates to:
  /// **'allowed for the session'**
  String get trustDecisionAllowedSession;

  /// 记录：人按了「在项目里都允许」
  ///
  /// In en, this message translates to:
  /// **'allowed in the project'**
  String get trustDecisionAllowedProject;

  /// 记录：审批放行的规则自动放行了这一问
  ///
  /// In en, this message translates to:
  /// **'allowed by your approval'**
  String get trustDecisionAllowedByRule;

  /// 记录里「谁」：审批放行的规则
  ///
  /// In en, this message translates to:
  /// **'Approval'**
  String get trustWhoRule;

  /// 「全局设置」里的一行和安全巡检页的标题 (security patrol spec §5.2)
  ///
  /// In en, this message translates to:
  /// **'Security check'**
  String get secTitle;

  /// 安全巡检页顶上的开关：打开后这台电脑就是汇总的那台
  ///
  /// In en, this message translates to:
  /// **'Scheduled check'**
  String get secScheduled;

  /// 手机上的安全巡检页没有开关时的说明
  ///
  /// In en, this message translates to:
  /// **'Scheduled check is turned on from a computer'**
  String get secPhoneNote;

  /// 按钮：让汇总的那台马上查一遍
  ///
  /// In en, this message translates to:
  /// **'Check now'**
  String get secCheckNow;

  /// 「现在查一次」跑着时按钮上的字
  ///
  /// In en, this message translates to:
  /// **'Checking…'**
  String get secChecking;

  /// 开关下面：别的设备在汇总
  ///
  /// In en, this message translates to:
  /// **'{name} is checking now'**
  String secWhoChecks(String name);

  /// 没有设备在汇总
  ///
  /// In en, this message translates to:
  /// **'No device is checking'**
  String get secNobody;

  /// 没有中心服务、好几台都开了定时巡检；names 用 secAnd 连起来
  ///
  /// In en, this message translates to:
  /// **'{names} are all checking. Turn one off'**
  String secBoth(String names);

  /// 把几台设备的名字连起来（secBoth 里用）
  ///
  /// In en, this message translates to:
  /// **' and '**
  String get secAnd;

  /// 打开定时巡检时，别的设备拿着汇总
  ///
  /// In en, this message translates to:
  /// **'{name} is checking now. Switch to this device?'**
  String secTakeAsk(String name);

  /// 上面那个问题的确认按钮
  ///
  /// In en, this message translates to:
  /// **'Switch here'**
  String get secTake;

  /// 「现在查一次」发给了不在汇总的设备
  ///
  /// In en, this message translates to:
  /// **'This device isn\'t checking. Check on {name}'**
  String secNotHere(String name);

  /// 「现在查一次」时谁也没在汇总
  ///
  /// In en, this message translates to:
  /// **'No device is checking. Turn on Scheduled check on a computer'**
  String get secNotHereNobody;

  /// 「现在查一次」时已经在跑
  ///
  /// In en, this message translates to:
  /// **'A check is already running. Try again in a moment'**
  String get secBusy;

  /// 安全巡检的操作失败；why 是原因
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t do it: {why}'**
  String secFailed(String why);

  /// 安全巡检页读不到发现
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t read it: {why}'**
  String secCantRead(String why);

  /// 安全巡检页正在读
  ///
  /// In en, this message translates to:
  /// **'Loading…'**
  String get secLoading;

  /// 早报那一行 (spec §6.3)：只有件数
  ///
  /// In en, this message translates to:
  /// **'Security check: yesterday {high} high, {medium} medium, {low} low'**
  String secDaily(int high, int medium, int low);

  /// 早报那一行，基线还没学够 14 天
  ///
  /// In en, this message translates to:
  /// **'Security check: yesterday {high} high, {medium} medium, {low} low. Still getting to know your devices'**
  String secDailyLearning(int high, int medium, int low);

  /// 标题：这次哪些来源没查到，下面每条一行
  ///
  /// In en, this message translates to:
  /// **'Not fully checked'**
  String get secCoverage;

  /// 列表是空的
  ///
  /// In en, this message translates to:
  /// **'Nothing found'**
  String get secNone;

  /// 折叠：90 天里的全部发现
  ///
  /// In en, this message translates to:
  /// **'History'**
  String get secHistory;

  /// 折叠：名单，每条带到期日
  ///
  /// In en, this message translates to:
  /// **'Marked normal'**
  String get secMarkedNormal;

  /// 名单一条的到期日
  ///
  /// In en, this message translates to:
  /// **'until {date}'**
  String secUntil(String date);

  /// 名单一条没有到期日（是我加的）
  ///
  /// In en, this message translates to:
  /// **'for good'**
  String get secForGood;

  /// 程度：高
  ///
  /// In en, this message translates to:
  /// **'High'**
  String get secLevelHigh;

  /// 程度：中
  ///
  /// In en, this message translates to:
  /// **'Medium'**
  String get secLevelMedium;

  /// 程度：低
  ///
  /// In en, this message translates to:
  /// **'Low'**
  String get secLevelLow;

  /// 详情顶上
  ///
  /// In en, this message translates to:
  /// **'Security check · {level}'**
  String secHeading(String level);

  /// 详情的一行：标签和内容
  ///
  /// In en, this message translates to:
  /// **'{label}: {value}'**
  String secLine(String label, String value);

  /// 详情：哪台设备
  ///
  /// In en, this message translates to:
  /// **'Who'**
  String get secWho;

  /// 详情：IP（完整的）
  ///
  /// In en, this message translates to:
  /// **'From'**
  String get secFrom;

  /// 详情：连的编号或端口
  ///
  /// In en, this message translates to:
  /// **'Went for'**
  String get secTarget;

  /// 详情：次数和时间
  ///
  /// In en, this message translates to:
  /// **'How many'**
  String get secCount;

  /// 详情：锁了几波、连累了谁
  ///
  /// In en, this message translates to:
  /// **'What it caused'**
  String get secEffect;

  /// 详情：建议
  ///
  /// In en, this message translates to:
  /// **'What to do'**
  String get secFix;

  /// 详情：小弟交回的说明
  ///
  /// In en, this message translates to:
  /// **'Note'**
  String get secNote;

  /// 详情「谁」：是自家的设备
  ///
  /// In en, this message translates to:
  /// **'your device'**
  String get secMine;

  /// 详情「谁」：不认得
  ///
  /// In en, this message translates to:
  /// **'a device you don\'t know'**
  String get secNotMine;

  /// 详情「从哪」：这个 IP 段以前见过
  ///
  /// In en, this message translates to:
  /// **'seen before'**
  String get secSeenBefore;

  /// 详情「从哪」：以前没见过
  ///
  /// In en, this message translates to:
  /// **'never seen before'**
  String get secNeverSeen;

  /// 详情「连了谁」
  ///
  /// In en, this message translates to:
  /// **'ID {id}'**
  String secTargetId(String id);

  /// 详情「几次」；span 是时间段
  ///
  /// In en, this message translates to:
  /// **'{span}, {n} times'**
  String secCountSpan(String span, int n);

  /// 详情「后果」：这台设备被锁
  ///
  /// In en, this message translates to:
  /// **'locked {waves} times, the longest {max} s'**
  String secLocks(int waves, int max);

  /// 详情「后果」：同一个公网 IP 后面的设备都被锁
  ///
  /// In en, this message translates to:
  /// **'the same public IP was locked {waves} times, the longest {max} s'**
  String secLocksIp(int waves, int max);

  /// 详情「后果」：锁了但没数到几波
  ///
  /// In en, this message translates to:
  /// **'some connections were locked'**
  String get secLocked;

  /// 详情「后果」：连累的自家设备
  ///
  /// In en, this message translates to:
  /// **'{names} couldn\'t connect then'**
  String secHit(String names);

  /// 把几样东西连起来
  ///
  /// In en, this message translates to:
  /// **', '**
  String get secListSep;

  /// 详情：点过「30 天别报」
  ///
  /// In en, this message translates to:
  /// **'Quiet until {date}. Still recorded'**
  String secQuietUntil(String date);

  /// 按钮：这是正常的，90 天不报
  ///
  /// In en, this message translates to:
  /// **'Normal'**
  String get secActOk;

  /// 按钮：30 天不提醒，照样记
  ///
  /// In en, this message translates to:
  /// **'Quiet 30 days'**
  String get secActQuiet;

  /// 按钮：新设备是我加的
  ///
  /// In en, this message translates to:
  /// **'I added it'**
  String get secActMine;

  /// 按钮：吊销这台设备（电脑上先问再吊销，手机上只弹说明）
  ///
  /// In en, this message translates to:
  /// **'Revoke'**
  String get secActRevoke;

  /// 按钮：先不管，标成已看
  ///
  /// In en, this message translates to:
  /// **'Later'**
  String get secActLater;

  /// 「吊销这台」弹出的说明，下面是一条命令
  ///
  /// In en, this message translates to:
  /// **'This device has to be revoked on the relay. Give this command to the relay\'s admin:'**
  String get secRevokeBody;

  /// 手机上「吊销这台」说明的最后一句：到电脑上吊销
  ///
  /// In en, this message translates to:
  /// **'You can also revoke it in rApp on a computer: open this finding and tap Revoke'**
  String get secRevokeOnComputer;

  /// 电脑上「吊销这台」确认框的标题；name 是设备名或编号
  ///
  /// In en, this message translates to:
  /// **'Revoke {name}?'**
  String secRevokeAsk(String name);

  /// 电脑上「吊销这台」确认框的正文
  ///
  /// In en, this message translates to:
  /// **'Once revoked, it has to be added again before it can connect. The relay disconnects it right away.'**
  String get secRevokeAskBody;

  /// 确认框里的吊销按钮（危险色）
  ///
  /// In en, this message translates to:
  /// **'Revoke'**
  String get secRevokeYes;

  /// 吊销成功
  ///
  /// In en, this message translates to:
  /// **'{name} is revoked. It has to be added again to connect'**
  String secRevokeDone(String name);

  /// 吊销时它已经是吊销的
  ///
  /// In en, this message translates to:
  /// **'{name} was already revoked'**
  String secRevokeAlready(String name);

  /// 发现的状态：新
  ///
  /// In en, this message translates to:
  /// **'New'**
  String get secStateNew;

  /// 发现的状态：已看
  ///
  /// In en, this message translates to:
  /// **'Seen'**
  String get secStateSeen;

  /// 发现的状态：正常
  ///
  /// In en, this message translates to:
  /// **'Normal'**
  String get secStateNormal;

  /// 发现的状态：已处理
  ///
  /// In en, this message translates to:
  /// **'Dealt with'**
  String get secStateDone;

  /// 手机设备列表：hub 说这台的编号不在了 (spec §7.3.3)
  ///
  /// In en, this message translates to:
  /// **'This ID is gone'**
  String get devicesIdGone;

  /// 编号不在了那一行的按钮：从列表删掉
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get devicesIdGoneRemove;

  /// 编号不在了那一行的按钮：打开加设备表单
  ///
  /// In en, this message translates to:
  /// **'Add again'**
  String get devicesIdGoneReadd;

  /// 一样东西后面加括号说明
  ///
  /// In en, this message translates to:
  /// **'{text} ({note})'**
  String secParen(String text, String note);

  /// 一句里接着说第二件
  ///
  /// In en, this message translates to:
  /// **'{a}, {b}'**
  String secAlso(String a, String b);

  /// 安全巡检页的按钮：让本机 Host 开一个安全巡检小弟
  ///
  /// In en, this message translates to:
  /// **'Hand to Host'**
  String get secHand;

  /// 点了「交给 Host」以后，按钮旁边的字
  ///
  /// In en, this message translates to:
  /// **'Sent to Host'**
  String get secHandSent;

  /// 这台在汇总安全巡检，但没有 Host
  ///
  /// In en, this message translates to:
  /// **'This computer has no Host. Switch to one that has'**
  String get secNoHost;

  /// 当班的安全巡检小弟
  ///
  /// In en, this message translates to:
  /// **'Security crew: {name} is on duty'**
  String secCrewOn(String name);

  /// 当班的安全巡检小弟，连着两轮没交回说明
  ///
  /// In en, this message translates to:
  /// **'Security crew: {name} is on duty, but didn\'t answer the last two times'**
  String secCrewMissed(String name);

  /// 安卓通知的正文：安全巡检有几件高的要看（只有件数）
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{Security check: 1 thing needs you} other{Security check: {n} things need you}}'**
  String pushSec(int n);
}

class _PagesL10nDelegate extends LocalizationsDelegate<PagesL10n> {
  const _PagesL10nDelegate();

  @override
  Future<PagesL10n> load(Locale locale) {
    return SynchronousFuture<PagesL10n>(lookupPagesL10n(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>['en', 'ja', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_PagesL10nDelegate old) => false;
}

PagesL10n lookupPagesL10n(Locale locale) {


  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en': return PagesL10nEn();
    case 'ja': return PagesL10nJa();
    case 'zh': return PagesL10nZh();
  }

  throw FlutterError(
    'PagesL10n.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.'
  );
}
