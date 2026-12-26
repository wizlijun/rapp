import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'embed_l10n_en.dart';
import 'embed_l10n_ja.dart';
import 'embed_l10n_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of EmbedL10n
/// returned by `EmbedL10n.of(context)`.
///
/// Applications need to include `EmbedL10n.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'embed/embed_l10n.dart';
///
/// return MaterialApp(
///   localizationsDelegates: EmbedL10n.localizationsDelegates,
///   supportedLocales: EmbedL10n.supportedLocales,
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
/// be consistent with the languages listed in the EmbedL10n.supportedLocales
/// property.
abstract class EmbedL10n {
  EmbedL10n(String locale) : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static EmbedL10n? of(BuildContext context) {
    return Localizations.of<EmbedL10n>(context, EmbedL10n);
  }

  static const LocalizationsDelegate<EmbedL10n> delegate = _EmbedL10nDelegate();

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

  /// After the traffic rate: both ends are weak
  ///
  /// In en, this message translates to:
  /// **'Weak network'**
  String get trafficLabelWeakBoth;

  /// No description provided for @trafficLabelWeakHere.
  ///
  /// In en, this message translates to:
  /// **'Weak network here'**
  String get trafficLabelWeakHere;

  /// No description provided for @trafficLabelWeakPeer.
  ///
  /// In en, this message translates to:
  /// **'Weak network on the other end'**
  String get trafficLabelWeakPeer;

  /// The data-saving level the remote computer is at (1, 2…)
  ///
  /// In en, this message translates to:
  /// **'Saving data·{level}'**
  String trafficLabelSaving(int level);

  /// rate is like "12.3 KB/s"
  ///
  /// In en, this message translates to:
  /// **'Traffic {rate}'**
  String trafficLabelRate(String rate);

  /// No description provided for @trafficLabelRoundTripUnknown.
  ///
  /// In en, this message translates to:
  /// **'Round trip unknown'**
  String get trafficLabelRoundTripUnknown;

  /// No description provided for @trafficLabelRoundTrip.
  ///
  /// In en, this message translates to:
  /// **'Round trip {whole}ms'**
  String trafficLabelRoundTrip(int whole);

  /// Through the relay: whole = round trip, local = this device to the relay, peer = the relay to the other device, all in ms
  ///
  /// In en, this message translates to:
  /// **'Round trip {whole}ms (this device {local} · other end about {peer})'**
  String trafficLabelRoundTripSplit(int whole, int local, int peer);

  /// Screen reader label of the traffic button; row is the traffic row ("Traffic 12.3 KB/s · Weak network here")
  ///
  /// In en, this message translates to:
  /// **'{row}, open the traffic menu'**
  String trafficLabelOpenMenu(String row);

  /// No description provided for @quickToggleHide.
  ///
  /// In en, this message translates to:
  /// **'Hide the quick bar'**
  String get quickToggleHide;

  /// No description provided for @quickToggleShow.
  ///
  /// In en, this message translates to:
  /// **'Show the quick bar'**
  String get quickToggleShow;

  /// Shown once when the writing panel folds and keys go straight to the remote
  ///
  /// In en, this message translates to:
  /// **'Your keyboard now types straight into the remote computer'**
  String get directKeysHint;

  /// No description provided for @sessionCopyTooBig.
  ///
  /// In en, this message translates to:
  /// **'This item is over 256 MB'**
  String get sessionCopyTooBig;

  /// No description provided for @sessionCopyNotAFile.
  ///
  /// In en, this message translates to:
  /// **'The file is missing or is a folder'**
  String get sessionCopyNotAFile;

  /// No description provided for @sessionCopyUnsupported.
  ///
  /// In en, this message translates to:
  /// **'This item isn\'t supported'**
  String get sessionCopyUnsupported;

  /// The ✕ on an attachment in the writing panel; name is the file name
  ///
  /// In en, this message translates to:
  /// **'Remove {name}'**
  String attachStripRemove(String name);

  /// Hover tooltip on the writing panel grip
  ///
  /// In en, this message translates to:
  /// **'Drag to move. Double-click to put it back at the bottom center'**
  String get composerFloatGripTip;

  /// No description provided for @composerFloatMove.
  ///
  /// In en, this message translates to:
  /// **'Move the writing panel'**
  String get composerFloatMove;

  /// No description provided for @picturePopupCloseTip.
  ///
  /// In en, this message translates to:
  /// **'Close this pop-up (sends Esc to the remote computer)'**
  String get picturePopupCloseTip;

  /// No description provided for @picturePopupClose.
  ///
  /// In en, this message translates to:
  /// **'Close pop-up'**
  String get picturePopupClose;

  /// No description provided for @picturePopupHideLike.
  ///
  /// In en, this message translates to:
  /// **'Hide windows like this'**
  String get picturePopupHideLike;

  /// Snack bar with Undo; "Per-app settings" is the page streamMenuAppProfile opens
  ///
  /// In en, this message translates to:
  /// **'Pop-ups like this are hidden now. You can change it in Per-app settings'**
  String get picturePopupHidden;

  /// Why pinning a remote clipboard item failed: the native session part (runner) did not answer. Shown after "固定没成功："
  ///
  /// In en, this message translates to:
  /// **'Not connected to the session'**
  String get sessionPortNoRunner;

  /// No description provided for @streamMenuReconnect.
  ///
  /// In en, this message translates to:
  /// **'Reconnect'**
  String get streamMenuReconnect;

  /// Tag beside the traffic bars, and the menu group heading
  ///
  /// In en, this message translates to:
  /// **'Remote input method'**
  String get streamMenuRemoteIme;

  /// Screen reader label of the ≡ button
  ///
  /// In en, this message translates to:
  /// **'Remote menu (the remote app\'s menus)'**
  String get streamMenuRemoteLabel;

  /// Screen reader label of the ⋯ button
  ///
  /// In en, this message translates to:
  /// **'This device\'s menu (session, clipboard, input method)'**
  String get streamMenuLocalLabel;

  /// No description provided for @streamMenuRemoteTip.
  ///
  /// In en, this message translates to:
  /// **'Remote menu: the remote app\'s own menus'**
  String get streamMenuRemoteTip;

  /// No description provided for @streamMenuLocalTip.
  ///
  /// In en, this message translates to:
  /// **'This device\'s menu: session, clipboard, input method'**
  String get streamMenuLocalTip;

  /// What the stream was lowered to, inside streamMenuSavingDown
  ///
  /// In en, this message translates to:
  /// **'two-tone gray'**
  String get streamMenuDuoGrayShort;

  /// No description provided for @streamMenuSavingData.
  ///
  /// In en, this message translates to:
  /// **'(Weak network: saving data for now)'**
  String get streamMenuSavingData;

  /// what: "two-tone gray", "5 fps", or both joined by " · "
  ///
  /// In en, this message translates to:
  /// **'(Weak network: down to {what} for now)'**
  String streamMenuSavingDown(String what);

  /// path is the route word (LAN, relay…)
  ///
  /// In en, this message translates to:
  /// **'Path {path}'**
  String streamMenuPath(String path);

  /// Group heading in a terminal traffic menu
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get streamMenuThisDevice;

  /// The terminal resizes to this window
  ///
  /// In en, this message translates to:
  /// **'Follow my window'**
  String get streamMenuFollowWindow;

  /// No description provided for @streamMenuCantWhileDown.
  ///
  /// In en, this message translates to:
  /// **'Can\'t change this while disconnected'**
  String get streamMenuCantWhileDown;

  /// No description provided for @streamMenuRemote.
  ///
  /// In en, this message translates to:
  /// **'Remote menu'**
  String get streamMenuRemote;

  /// No description provided for @streamMenuRemoteDown.
  ///
  /// In en, this message translates to:
  /// **'Disconnected. The remote menu isn\'t available'**
  String get streamMenuRemoteDown;

  /// No description provided for @streamMenuRemoteNone.
  ///
  /// In en, this message translates to:
  /// **'The remote app has no menu yet'**
  String get streamMenuRemoteNone;

  /// Heading; app is the remote app name
  ///
  /// In en, this message translates to:
  /// **'{app} menus'**
  String streamMenuAppMenu(String app);

  /// No description provided for @streamMenuLayout.
  ///
  /// In en, this message translates to:
  /// **'Layout'**
  String get streamMenuLayout;

  /// Put this session into a cell of the layout
  ///
  /// In en, this message translates to:
  /// **'Put in a cell'**
  String get streamMenuPlaceInCell;

  /// No description provided for @streamMenuBackToLayout.
  ///
  /// In en, this message translates to:
  /// **'Back to layout'**
  String get streamMenuBackToLayout;

  /// No description provided for @streamMenuSession.
  ///
  /// In en, this message translates to:
  /// **'Session'**
  String get streamMenuSession;

  /// No description provided for @streamMenuAutoRoute.
  ///
  /// In en, this message translates to:
  /// **'Pick the route automatically again'**
  String get streamMenuAutoRoute;

  /// No description provided for @streamMenuViaRelay.
  ///
  /// In en, this message translates to:
  /// **'Go through the relay'**
  String get streamMenuViaRelay;

  /// No description provided for @streamMenuDisconnect.
  ///
  /// In en, this message translates to:
  /// **'Disconnect'**
  String get streamMenuDisconnect;

  /// No description provided for @streamMenuAttach.
  ///
  /// In en, this message translates to:
  /// **'Put back in the main window'**
  String get streamMenuAttach;

  /// No description provided for @streamMenuDetach.
  ///
  /// In en, this message translates to:
  /// **'Open in its own window'**
  String get streamMenuDetach;

  /// No description provided for @streamMenuTopLeft.
  ///
  /// In en, this message translates to:
  /// **'Move to the top left'**
  String get streamMenuTopLeft;

  /// No description provided for @streamMenuLoginWindow.
  ///
  /// In en, this message translates to:
  /// **'Login window'**
  String get streamMenuLoginWindow;

  /// owner is the macOS user name
  ///
  /// In en, this message translates to:
  /// **'The Mac\'s screen goes back to the login window. {owner} stays logged in and apps keep running.'**
  String streamMenuLoginConfirm(String owner);

  /// Confirm button: go to the login window
  ///
  /// In en, this message translates to:
  /// **'Go'**
  String get streamMenuLoginGo;

  /// No description provided for @streamMenuEndSession.
  ///
  /// In en, this message translates to:
  /// **'End session'**
  String get streamMenuEndSession;

  /// Ends the text terminal on its device for good
  ///
  /// In en, this message translates to:
  /// **'End terminal'**
  String get streamMenuEndTerm;

  /// No description provided for @streamMenuClipboard.
  ///
  /// In en, this message translates to:
  /// **'Remote clipboard'**
  String get streamMenuClipboard;

  /// No description provided for @streamMenuEmpty.
  ///
  /// In en, this message translates to:
  /// **'(Empty)'**
  String get streamMenuEmpty;

  /// No description provided for @streamMenuAllClips.
  ///
  /// In en, this message translates to:
  /// **'All clipboard items'**
  String get streamMenuAllClips;

  /// No description provided for @streamMenuUseRemoteIme.
  ///
  /// In en, this message translates to:
  /// **'Use the remote input method (keys go as they are)'**
  String get streamMenuUseRemoteIme;

  /// name: the remote input method, or streamMenuInputEnglish
  ///
  /// In en, this message translates to:
  /// **'Now: {name}'**
  String streamMenuInputNow(String name);

  /// name: the remote ASCII input source, like "ABC"
  ///
  /// In en, this message translates to:
  /// **'English ({name})'**
  String streamMenuInputEnglish(String name);

  /// No description provided for @streamMenuToEnglish.
  ///
  /// In en, this message translates to:
  /// **'Switch to English'**
  String get streamMenuToEnglish;

  /// name: the input method used last
  ///
  /// In en, this message translates to:
  /// **'Switch back to {name}'**
  String streamMenuBackTo(String name);

  /// No description provided for @streamMenuRemember.
  ///
  /// In en, this message translates to:
  /// **'Make this the app\'s default'**
  String get streamMenuRemember;

  /// No description provided for @streamMenuInputArea.
  ///
  /// In en, this message translates to:
  /// **'Input area'**
  String get streamMenuInputArea;

  /// No description provided for @streamMenuRemarkInput.
  ///
  /// In en, this message translates to:
  /// **'Mark the input area again (then tap the screen)'**
  String get streamMenuRemarkInput;

  /// No description provided for @streamMenuMarkInput.
  ///
  /// In en, this message translates to:
  /// **'Mark the input area (then tap the screen)'**
  String get streamMenuMarkInput;

  /// No description provided for @streamMenuClearInput.
  ///
  /// In en, this message translates to:
  /// **'Clear the input area mark'**
  String get streamMenuClearInput;

  /// No description provided for @streamMenuRulesSwitched.
  ///
  /// In en, this message translates to:
  /// **'Status rules switched to another variant'**
  String get streamMenuRulesSwitched;

  /// No description provided for @streamMenuRulesStale.
  ///
  /// In en, this message translates to:
  /// **'Status rules may be out of date'**
  String get streamMenuRulesStale;

  /// Opens this app's profile page (stream, input area, status rules for this remote app)
  ///
  /// In en, this message translates to:
  /// **'Per-app settings…'**
  String get streamMenuAppProfile;

  /// No description provided for @streamMenuPresets.
  ///
  /// In en, this message translates to:
  /// **'Presets'**
  String get streamMenuPresets;

  /// No description provided for @streamMenuPresetLeast.
  ///
  /// In en, this message translates to:
  /// **'Least data (two-tone gray + adaptive + 1 fps)'**
  String get streamMenuPresetLeast;

  /// No description provided for @streamMenuPresetSmart.
  ///
  /// In en, this message translates to:
  /// **'Smart (adjusts to the network and focus)'**
  String get streamMenuPresetSmart;

  /// No description provided for @streamMenuPresetSharpest.
  ///
  /// In en, this message translates to:
  /// **'Sharpest (full color + original + 15 fps)'**
  String get streamMenuPresetSharpest;

  /// No description provided for @streamMenuMode.
  ///
  /// In en, this message translates to:
  /// **'Colors'**
  String get streamMenuMode;

  /// No description provided for @streamMenuModeDuoGray.
  ///
  /// In en, this message translates to:
  /// **'Two-tone gray (best for text)'**
  String get streamMenuModeDuoGray;

  /// No description provided for @streamMenuModeDuoColor.
  ///
  /// In en, this message translates to:
  /// **'Two-tone color'**
  String get streamMenuModeDuoColor;

  /// No description provided for @streamMenuModeColor.
  ///
  /// In en, this message translates to:
  /// **'Full color (best for images)'**
  String get streamMenuModeColor;

  /// No description provided for @streamMenuDensity.
  ///
  /// In en, this message translates to:
  /// **'Density'**
  String get streamMenuDensity;

  /// No description provided for @streamMenuDensitySaver.
  ///
  /// In en, this message translates to:
  /// **'Data saver 1x'**
  String get streamMenuDensitySaver;

  /// No description provided for @streamMenuDensityAdaptive.
  ///
  /// In en, this message translates to:
  /// **'Adaptive'**
  String get streamMenuDensityAdaptive;

  /// No description provided for @streamMenuDensityOriginal.
  ///
  /// In en, this message translates to:
  /// **'Original'**
  String get streamMenuDensityOriginal;

  /// No description provided for @streamMenuFrameRate.
  ///
  /// In en, this message translates to:
  /// **'Frame rate'**
  String get streamMenuFrameRate;

  /// No description provided for @streamMenuFps30.
  ///
  /// In en, this message translates to:
  /// **'30 fps (for video)'**
  String get streamMenuFps30;

  /// Put this clipboard item into the writing panel
  ///
  /// In en, this message translates to:
  /// **'Insert'**
  String get streamMenuInsert;

  /// Screen reader: a greyed menu item and why it is greyed
  ///
  /// In en, this message translates to:
  /// **'{label}, {note}'**
  String streamMenuItemNote(String label, String note);

  /// Linux 独立窗口状态栏；reason 是原始断线原因
  ///
  /// In en, this message translates to:
  /// **'Disconnected: {reason}'**
  String workerSessionPortDisconnected(String reason);

  /// No description provided for @workerSessionPortCopyDisconnected.
  ///
  /// In en, this message translates to:
  /// **'Disconnected from the remote computer, so nothing was copied'**
  String get workerSessionPortCopyDisconnected;

  /// No description provided for @workerSessionPortSessionEnded.
  ///
  /// In en, this message translates to:
  /// **'The session has ended'**
  String get workerSessionPortSessionEnded;

  /// No description provided for @workerSessionPortConnectionLost.
  ///
  /// In en, this message translates to:
  /// **'The connection dropped'**
  String get workerSessionPortConnectionLost;

  /// No description provided for @workerSessionPortAttachReopened.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t add it: the connection reopened. Please add it again'**
  String get workerSessionPortAttachReopened;

  /// No description provided for @workerSessionPortAttachFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t add it: {error}'**
  String workerSessionPortAttachFailed(String error);

  /// 从「远程剪贴板」取一项失败
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t get it: {reason}'**
  String workerSessionPortTakeFailed(String reason);

  /// 接在 workerSessionPortTakeFailed 的冒号后面
  ///
  /// In en, this message translates to:
  /// **'it is too old, and the remote computer no longer keeps it'**
  String get workerSessionPortClipTooOld;

  /// No description provided for @workerSessionPortDownloading.
  ///
  /// In en, this message translates to:
  /// **'Downloading {name} {percent}%'**
  String workerSessionPortDownloading(String name, String percent);

  /// No description provided for @workerSessionPortUploading.
  ///
  /// In en, this message translates to:
  /// **'Uploading {name} {percent}%'**
  String workerSessionPortUploading(String name, String percent);

  /// No description provided for @workerSessionPortTransferFailed.
  ///
  /// In en, this message translates to:
  /// **'Transfer failed: {error}'**
  String workerSessionPortTransferFailed(String error);

  /// 断线原因；英文不要写 offline / timed out / connection failed 这类词，lifecycle.dart 的 dropOf 按这些英文分类
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t decode the picture: {error}'**
  String workerSessionPortDecodeFailed(String error);

  /// No description provided for @workerSessionPortBadInput.
  ///
  /// In en, this message translates to:
  /// **'This input is invalid'**
  String get workerSessionPortBadInput;

  /// No description provided for @workerSessionPortAttachmentRemoved.
  ///
  /// In en, this message translates to:
  /// **'The attachment was removed'**
  String get workerSessionPortAttachmentRemoved;

  /// 中文里的 A 指被控端（旧叫法），英日按被控端译
  ///
  /// In en, this message translates to:
  /// **'Disconnected from the remote computer. Not sent'**
  String get workerSessionPortHostGoneNotSent;

  /// No description provided for @workerSessionPortReconnectToSend.
  ///
  /// In en, this message translates to:
  /// **'Reconnect, then send'**
  String get workerSessionPortReconnectToSend;

  /// No description provided for @workerSessionPortNotSent.
  ///
  /// In en, this message translates to:
  /// **'Disconnected from the remote computer. Not sent'**
  String get workerSessionPortNotSent;

  /// No description provided for @workerSessionPortNoConfirm.
  ///
  /// In en, this message translates to:
  /// **'The remote computer didn\'t confirm. Check what\'s there before you try again'**
  String get workerSessionPortNoConfirm;

  /// No description provided for @workerSessionPortSendFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t send: {error}'**
  String workerSessionPortSendFailed(String error);

  /// 传输进度里的名字：「下载 图片 40%」
  ///
  /// In en, this message translates to:
  /// **'image'**
  String get workerSessionPortImageName;

  /// 传输进度里的名字：「下载 数据 40%」
  ///
  /// In en, this message translates to:
  /// **'data'**
  String get workerSessionPortDataName;

  /// No description provided for @workerSessionPortFolderOrGone.
  ///
  /// In en, this message translates to:
  /// **'Folders aren\'t supported, or the file no longer exists'**
  String get workerSessionPortFolderOrGone;

  /// Linux 写作面板里的块标签，只在本机显示，不发给远端
  ///
  /// In en, this message translates to:
  /// **'[Pasted text #{n} +{lines, plural, =1{1 line} other{{lines} lines}}]'**
  String workerSessionPortPastedTextChip(String n, int lines);

  /// 块标签，只在本机显示
  ///
  /// In en, this message translates to:
  /// **'[File {name}]'**
  String workerSessionPortFileChip(String name);

  /// 块标签，只在本机显示
  ///
  /// In en, this message translates to:
  /// **'[Image #{n}]'**
  String workerSessionPortImageChip(String n);

  /// 块标签，只在本机显示；uti 是类型标识，如 public.png
  ///
  /// In en, this message translates to:
  /// **'[Data #{n} {uti}]'**
  String workerSessionPortDataChip(String n, String uti);

  /// No description provided for @workerSessionPortRemoteDisconnected.
  ///
  /// In en, this message translates to:
  /// **'Disconnected from the remote computer'**
  String get workerSessionPortRemoteDisconnected;

  /// No description provided for @workerSessionPortNoAnswer.
  ///
  /// In en, this message translates to:
  /// **'The remote computer didn\'t answer'**
  String get workerSessionPortNoAnswer;

  /// 断线原因；英文不要以小写 connection failed: 开头（dropOf 会把它当成网络断了）
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t connect: {error}'**
  String workerSessionPortConnectFailed(String error);

  /// No description provided for @workerSessionPortSendUnconfirmed.
  ///
  /// In en, this message translates to:
  /// **'Disconnected before the remote computer confirmed. Check what\'s there before you try again'**
  String get workerSessionPortSendUnconfirmed;

  /// 「远程剪贴板」菜单里一项的标题
  ///
  /// In en, this message translates to:
  /// **'Image {width}×{height} · {bytes} B'**
  String workerSessionPortClipImage(String width, String height, String bytes);

  /// 「远程剪贴板」菜单里一项的标题；name 是第一个文件名
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 file} other{{count} files}} · {name}'**
  String workerSessionPortClipFiles(int count, String name);

  /// No description provided for @workerSessionPortClipData.
  ///
  /// In en, this message translates to:
  /// **'Data {uti} · {bytes} B'**
  String workerSessionPortClipData(String uti, String bytes);

  /// No description provided for @workerSessionPortClipUnsupported.
  ///
  /// In en, this message translates to:
  /// **'Unsupported content'**
  String get workerSessionPortClipUnsupported;

  /// No description provided for @clipSyncPasteSecret.
  ///
  /// In en, this message translates to:
  /// **'You copied a password on this device. It wasn\'t pasted on the remote computer'**
  String get clipSyncPasteSecret;

  /// No description provided for @clipSyncPasteTooLong.
  ///
  /// In en, this message translates to:
  /// **'The text you copied on this device is over 1 MB. It wasn\'t pasted on the remote computer'**
  String get clipSyncPasteTooLong;

  /// No description provided for @clipSyncPasteNotText.
  ///
  /// In en, this message translates to:
  /// **'You copied something that isn\'t text on this device. For now, only text can be pasted on the remote computer'**
  String get clipSyncPasteNotText;

  /// No description provided for @clipSyncCopyTooLong.
  ///
  /// In en, this message translates to:
  /// **'The text copied on the remote computer is over 1 MB. It wasn\'t brought to this device'**
  String get clipSyncCopyTooLong;

  /// clip_sync.dart 和 worker_session_port.dart 共用
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t paste: {reason}'**
  String clipSyncPasteFailed(String reason);

  /// 接在 clipSyncPasteFailed 的冒号后面
  ///
  /// In en, this message translates to:
  /// **'the target window on the remote computer isn\'t in front'**
  String get clipSyncTargetNotFrontmost;

  /// 接在 clipSyncPasteFailed 的冒号后面
  ///
  /// In en, this message translates to:
  /// **'the remote computer is locked. Unlock it there'**
  String get clipSyncScreenLocked;

  /// 接在冒号后面；中文里的 A 指被控端（旧叫法）
  ///
  /// In en, this message translates to:
  /// **'the remote computer hasn\'t received all of this item yet'**
  String get clipSyncNotUploaded;

  /// 接在冒号后面；中文里的 A 指被控端（旧叫法）
  ///
  /// In en, this message translates to:
  /// **'the remote computer doesn\'t support pasting'**
  String get clipSyncNotSupported;

  /// No description provided for @linuxTransferCancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get linuxTransferCancelled;

  /// No description provided for @linuxTransferTooBig.
  ///
  /// In en, this message translates to:
  /// **'This item is over 256 MB'**
  String get linuxTransferTooBig;

  /// linux_transfer.dart 和 worker_session_port.dart 共用
  ///
  /// In en, this message translates to:
  /// **'This item isn\'t supported'**
  String get linuxTransferUnsupported;

  /// 传输失败原因，会显示在「传输没成功：…」后面
  ///
  /// In en, this message translates to:
  /// **'The remote computer didn\'t start the upload'**
  String get linuxTransferNoUploadStart;

  /// No description provided for @linuxTransferBadUploadOffset.
  ///
  /// In en, this message translates to:
  /// **'The upload\'s resume point is invalid'**
  String get linuxTransferBadUploadOffset;

  /// No description provided for @linuxTransferFileChanged.
  ///
  /// In en, this message translates to:
  /// **'The file changed, so the upload can\'t continue'**
  String get linuxTransferFileChanged;

  /// No description provided for @linuxTransferNoUploadAck.
  ///
  /// In en, this message translates to:
  /// **'The remote computer didn\'t confirm the upload finished'**
  String get linuxTransferNoUploadAck;

  /// No description provided for @linuxTransferNoDownloadStart.
  ///
  /// In en, this message translates to:
  /// **'The remote computer didn\'t start the download'**
  String get linuxTransferNoDownloadStart;

  /// No description provided for @linuxTransferRemoteKeepsChanging.
  ///
  /// In en, this message translates to:
  /// **'The file on the remote computer keeps changing'**
  String get linuxTransferRemoteKeepsChanging;

  /// No description provided for @linuxTransferRemoteChanged.
  ///
  /// In en, this message translates to:
  /// **'The file on the remote computer changed. Downloading it again'**
  String get linuxTransferRemoteChanged;

  /// No description provided for @linuxTransferBadDownloadData.
  ///
  /// In en, this message translates to:
  /// **'The downloaded data is invalid'**
  String get linuxTransferBadDownloadData;

  /// No description provided for @linuxTransferStringTooLong.
  ///
  /// In en, this message translates to:
  /// **'The text is too long'**
  String get linuxTransferStringTooLong;

  /// No description provided for @linuxTransferConnectionLost.
  ///
  /// In en, this message translates to:
  /// **'The transfer connection dropped'**
  String get linuxTransferConnectionLost;

  /// No description provided for @linuxTransferBadReply.
  ///
  /// In en, this message translates to:
  /// **'The remote computer\'s transfer reply is invalid'**
  String get linuxTransferBadReply;

  /// No description provided for @linuxTransferBadErrorReply.
  ///
  /// In en, this message translates to:
  /// **'The remote computer\'s error reply is invalid'**
  String get linuxTransferBadErrorReply;

  /// 无障碍 label：Linux 输入法候选条的翻页箭头
  ///
  /// In en, this message translates to:
  /// **'Next candidates'**
  String get linuxCandidatesNextPage;

  /// 无障碍 label：Linux 输入法候选条的翻页箭头
  ///
  /// In en, this message translates to:
  /// **'Previous candidates'**
  String get linuxCandidatesPreviousPage;

  /// Default phrase. Sent to the AI tool as typed, and shown as the chip. Only seeds a fresh install; a saved list is never rewritten.
  ///
  /// In en, this message translates to:
  /// **'Continue'**
  String get phrasesDefaultContinue;

  /// Default phrase, sent to the AI tool as typed (see phrasesDefaultContinue).
  ///
  /// In en, this message translates to:
  /// **'Go with your recommendation'**
  String get phrasesDefaultYourCall;

  /// Default phrase, sent to the AI tool as typed: asking how far it got.
  ///
  /// In en, this message translates to:
  /// **'Progress?'**
  String get phrasesDefaultProgress;

  /// Default phrase, sent to the AI tool as typed.
  ///
  /// In en, this message translates to:
  /// **'Finish it all, don\'t ask me'**
  String get phrasesDefaultFinishAll;

  /// Default phrase, sent to the AI tool as typed.
  ///
  /// In en, this message translates to:
  /// **'Write a plan first, don\'t change code'**
  String get phrasesDefaultPlanFirst;

  /// Default phrase, sent to the AI tool as typed.
  ///
  /// In en, this message translates to:
  /// **'Run the tests'**
  String get phrasesDefaultRunTests;

  /// Default phrase, sent to the AI tool as typed.
  ///
  /// In en, this message translates to:
  /// **'Commit and push'**
  String get phrasesDefaultCommitPush;

  /// Built-in command chip: starts a new conversation in the AI tool (/clear, /new). Only the face is translated.
  ///
  /// In en, this message translates to:
  /// **'New conversation'**
  String get stripCmdsNew;

  /// Built-in command chip (sends ⇧Tab).
  ///
  /// In en, this message translates to:
  /// **'Switch mode'**
  String get stripCmdsMode;

  /// Built-in command chip (/model).
  ///
  /// In en, this message translates to:
  /// **'Change model'**
  String get stripCmdsModel;

  /// Built-in command chip (/compact): shrink the conversation.
  ///
  /// In en, this message translates to:
  /// **'Compact'**
  String get stripCmdsCompact;

  /// Built-in command chip (/resume): pick an earlier conversation.
  ///
  /// In en, this message translates to:
  /// **'Resume'**
  String get stripCmdsResume;

  /// Built-in command chip (/usage).
  ///
  /// In en, this message translates to:
  /// **'Usage'**
  String get stripCmdsUsage;

  /// Built-in command chip (⌃R in the AI tool).
  ///
  /// In en, this message translates to:
  /// **'Search history'**
  String get stripCmdsSearch;

  /// Why a phrase tap did nothing.
  ///
  /// In en, this message translates to:
  /// **'Disconnected'**
  String get phraseSendOffline;

  /// No description provided for @phraseSendBusy.
  ///
  /// In en, this message translates to:
  /// **'Still sending the last one'**
  String get phraseSendBusy;

  /// tool: an AI tool name such as Codex.
  ///
  /// In en, this message translates to:
  /// **'{tool} doesn\'t have this command'**
  String phraseSendMissing(String tool);

  /// No description provided for @phraseStripNoTool.
  ///
  /// In en, this message translates to:
  /// **'No AI tool here that rApp knows, so commands can\'t be sent'**
  String get phraseStripNoTool;

  /// Title of the Commands▾ sheet.
  ///
  /// In en, this message translates to:
  /// **'Commands'**
  String get phraseStripCommands;

  /// Title of the Phrases▾ sheet.
  ///
  /// In en, this message translates to:
  /// **'Phrases'**
  String get phraseStripPhrases;

  /// Last row of the sheet: opens that kind's settings page.
  ///
  /// In en, this message translates to:
  /// **'Settings…'**
  String get phraseStripSettings;

  /// No description provided for @phraseStripStar.
  ///
  /// In en, this message translates to:
  /// **'Star'**
  String get phraseStripStar;

  /// No description provided for @phraseStripUnstar.
  ///
  /// In en, this message translates to:
  /// **'Unstar'**
  String get phraseStripUnstar;

  /// Long-press menu on a phrase: puts it in the writing panel instead of sending.
  ///
  /// In en, this message translates to:
  /// **'Put in the box to edit'**
  String get phraseStripPut;

  /// No description provided for @phraseStripEdit.
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get phraseStripEdit;

  /// No description provided for @phraseStripMoveFirst.
  ///
  /// In en, this message translates to:
  /// **'Move to front'**
  String get phraseStripMoveFirst;

  /// No description provided for @phraseStripDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get phraseStripDelete;

  /// Screen reader label of a command chip.
  ///
  /// In en, this message translates to:
  /// **'Command: {label}'**
  String phraseStripCommandSpoken(String label);

  /// Quick bar menu name, with ▾.
  ///
  /// In en, this message translates to:
  /// **'Commands▾'**
  String get phraseStripCommandsMenu;

  /// Quick bar menu name, with ▾.
  ///
  /// In en, this message translates to:
  /// **'Phrases▾'**
  String get phraseStripPhrasesMenu;

  /// Screen reader name of the ← key.
  ///
  /// In en, this message translates to:
  /// **'Left'**
  String get keyBarKeysLeft;

  /// Screen reader name of the ↑ key.
  ///
  /// In en, this message translates to:
  /// **'Up'**
  String get keyBarKeysUp;

  /// Screen reader name of the ↓ key.
  ///
  /// In en, this message translates to:
  /// **'Down'**
  String get keyBarKeysDown;

  /// Screen reader name of the → key.
  ///
  /// In en, this message translates to:
  /// **'Right'**
  String get keyBarKeysRight;

  /// Screen reader name of the ⏎ key.
  ///
  /// In en, this message translates to:
  /// **'Return'**
  String get keyBarKeysReturn;

  /// Screen reader name of the ⌫ key.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get keyBarKeysDelete;

  /// Screen reader name of the ⌘V key.
  ///
  /// In en, this message translates to:
  /// **'Paste'**
  String get keyBarKeysPaste;

  /// Screen reader name of the ⋯ key, and the switch in the ＋ menu.
  ///
  /// In en, this message translates to:
  /// **'More keys'**
  String get keyBarKeysMore;

  /// Label on the inline writing bar: the text is typed with this device's own input method.
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get inlineBarLocalTag;

  /// Faint key hint under the inline writing bar. Keep the key symbols.
  ///
  /// In en, this message translates to:
  /// **'⏎ Send　⌃⏎ Expand　Esc Hide'**
  String get inlineBarKeysHint;

  /// No description provided for @inlineBarOfflineNote.
  ///
  /// In en, this message translates to:
  /// **'Disconnected. Your text stays; press ⏎ to send once reconnected'**
  String get inlineBarOfflineNote;

  /// Input method name (ByteDance Doubao).
  ///
  /// In en, this message translates to:
  /// **'Doubao'**
  String get inlineBarImeDoubao;

  /// Input method name (iFlytek / 讯飞).
  ///
  /// In en, this message translates to:
  /// **'iFlytek'**
  String get inlineBarImeIflytek;

  /// Input method name.
  ///
  /// In en, this message translates to:
  /// **'Sogou'**
  String get inlineBarImeSogou;

  /// Input method name (WeType / 微信输入法).
  ///
  /// In en, this message translates to:
  /// **'WeChat Keyboard'**
  String get inlineBarImeWechat;

  /// Input method name.
  ///
  /// In en, this message translates to:
  /// **'Baidu'**
  String get inlineBarImeBaidu;

  /// Input method name (Rime on macOS).
  ///
  /// In en, this message translates to:
  /// **'Squirrel'**
  String get inlineBarImeSquirrel;

  /// Choice for typing Chinese on a remote picture: a one-line bar where you type.
  ///
  /// In en, this message translates to:
  /// **'Inline writing bar'**
  String get inlineBarChoiceBar;

  /// Choice for typing Chinese on a remote picture.
  ///
  /// In en, this message translates to:
  /// **'Open the writing panel'**
  String get inlineBarChoicePanel;

  /// Choice for typing Chinese on a remote picture: each committed word goes at once. Not built yet.
  ///
  /// In en, this message translates to:
  /// **'Send as you commit (LAN only)'**
  String get inlineBarChoiceLive;

  /// No description provided for @composerModelAttachComing.
  ///
  /// In en, this message translates to:
  /// **'Getting attachments ready…'**
  String get composerModelAttachComing;

  /// No description provided for @composerModelAttachNone.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t add the attachments'**
  String get composerModelAttachNone;

  /// why: a reason such as composerModelAttachNone.
  ///
  /// In en, this message translates to:
  /// **'{why}. Not sent yet'**
  String composerModelNotSentWhy(String why);

  /// Send is composerPanelSend.
  ///
  /// In en, this message translates to:
  /// **'The connection dropped and nothing was sent. Press Send again'**
  String get composerModelWaitCutOff;

  /// label: the name of a pasted block (a file, an image).
  ///
  /// In en, this message translates to:
  /// **'Too many pasted blocks: {label} wasn\'t added'**
  String composerModelTooManyBlocks(String label);

  /// An outgoing item that failed, when nobody says why.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t send'**
  String get composerModelNotSent;

  /// No description provided for @composerModelRemoteCopiedNothing.
  ///
  /// In en, this message translates to:
  /// **'Nothing was copied on the remote computer'**
  String get composerModelRemoteCopiedNothing;

  /// No description provided for @composerPanelCutOff.
  ///
  /// In en, this message translates to:
  /// **'Disconnected or moving. Nothing was sent'**
  String get composerPanelCutOff;

  /// name: the input method on the remote computer.
  ///
  /// In en, this message translates to:
  /// **'The remote computer is using {name}. It switches to English before sending · Tap to switch now'**
  String composerPanelRemoteIme(String name);

  /// Also the inline writing bar label while sending.
  ///
  /// In en, this message translates to:
  /// **'Sending…'**
  String get composerPanelSending;

  /// No description provided for @composerPanelRetry.
  ///
  /// In en, this message translates to:
  /// **'Retry'**
  String get composerPanelRetry;

  /// A failed item goes back into the writing panel to edit.
  ///
  /// In en, this message translates to:
  /// **'Put back in the box'**
  String get composerPanelPutBack;

  /// Short form of composerPanelPutBack, on the inline bar.
  ///
  /// In en, this message translates to:
  /// **'Put back'**
  String get composerPanelPutBackShort;

  /// Editor placeholder. to: the terminal's command or the app's name, e.g. claude, Safari.
  ///
  /// In en, this message translates to:
  /// **'Write to {to}'**
  String composerPanelWriteTo(String to);

  /// Like composerPanelWriteTo; ↑ brings back the last one sent.
  ///
  /// In en, this message translates to:
  /// **'Write to {to} · ↑ last one'**
  String composerPanelWriteToRecall(String to);

  /// No description provided for @composerPanelSend.
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get composerPanelSend;

  /// Button on a zoomed picture: back to fit.
  ///
  /// In en, this message translates to:
  /// **'Reset zoom'**
  String get composerPanelRestore;

  /// Opens the writing panel (closed state of the one toggle button).
  ///
  /// In en, this message translates to:
  /// **'Type'**
  String get composerPanelType;

  /// No description provided for @composerPanelHideKeyboard.
  ///
  /// In en, this message translates to:
  /// **'Hide keyboard'**
  String get composerPanelHideKeyboard;

  /// No description provided for @composerPlusPhotos.
  ///
  /// In en, this message translates to:
  /// **'Photos'**
  String get composerPlusPhotos;

  /// No description provided for @composerPlusCamera.
  ///
  /// In en, this message translates to:
  /// **'Take photo'**
  String get composerPlusCamera;

  /// No description provided for @composerPlusFiles.
  ///
  /// In en, this message translates to:
  /// **'Files'**
  String get composerPlusFiles;

  /// Beside an attach row when the remote computer's rApp is too old to take files.
  ///
  /// In en, this message translates to:
  /// **'Their rApp is too old'**
  String get composerPlusTooOld;

  /// No description provided for @composerPlusAttach.
  ///
  /// In en, this message translates to:
  /// **'Attach…'**
  String get composerPlusAttach;

  /// No description provided for @composerPlusOrPaste.
  ///
  /// In en, this message translates to:
  /// **'Or just paste'**
  String get composerPlusOrPaste;

  /// Switch: after a send is pasted, press Return, then hide the panel.
  ///
  /// In en, this message translates to:
  /// **'Press Return and hide'**
  String get composerPlusReturnHide;

  /// No description provided for @composerPlusReturnHideNote.
  ///
  /// In en, this message translates to:
  /// **'After pasting, press Return, then hide'**
  String get composerPlusReturnHideNote;

  /// Zoom slider of the writing panel.
  ///
  /// In en, this message translates to:
  /// **'Size'**
  String get composerPlusSize;

  /// No description provided for @composerPlusQuick.
  ///
  /// In en, this message translates to:
  /// **'Quick bar'**
  String get composerPlusQuick;

  /// Quick bar switch.
  ///
  /// In en, this message translates to:
  /// **'Hide after typing'**
  String get composerPlusAutoHide;

  /// Quick bar switch: the row of phrase and command chips.
  ///
  /// In en, this message translates to:
  /// **'Show the phrases row'**
  String get composerPlusShowStrip;

  /// No description provided for @composerPlusEditPhrases.
  ///
  /// In en, this message translates to:
  /// **'Edit phrases…'**
  String get composerPlusEditPhrases;

  /// No description provided for @composerPlusCopyRemote.
  ///
  /// In en, this message translates to:
  /// **'Copy on the remote computer'**
  String get composerPlusCopyRemote;

  /// No description provided for @composerPlusHistory.
  ///
  /// In en, this message translates to:
  /// **'Input history'**
  String get composerPlusHistory;

  /// Screen reader label of the ＋ button.
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get composerPlusMore;

  /// 按住说话：系统识别没有回应时的提示
  ///
  /// In en, this message translates to:
  /// **'Speech recognition on this device isn\'t responding. Use the mic key on your keyboard instead.'**
  String get voiceButtonNoResponse;

  /// No description provided for @voiceButtonLinuxPreparing.
  ///
  /// In en, this message translates to:
  /// **'Downloading the on-device speech model for first use (about 142MB). Try again in a moment.'**
  String get voiceButtonLinuxPreparing;

  /// No description provided for @voiceButtonLinuxUnavailable.
  ///
  /// In en, this message translates to:
  /// **'On-device speech isn\'t available. Check your network, microphone and libpulse, then try again.'**
  String get voiceButtonLinuxUnavailable;

  /// No description provided for @voiceButtonLinuxLanguageHint.
  ///
  /// In en, this message translates to:
  /// **'Speech is recognized on this computer, in your system language. Recordings aren\'t saved or uploaded.'**
  String get voiceButtonLinuxLanguageHint;

  /// No description provided for @voiceButtonWindowsLanguageHint.
  ///
  /// In en, this message translates to:
  /// **'Speech is recognized on this computer. Windows speech recognition is used until the WeChat model has downloaded, then it switches over.'**
  String get voiceButtonWindowsLanguageHint;

  /// No description provided for @voiceButtonBlank.
  ///
  /// In en, this message translates to:
  /// **'Didn\'t catch that'**
  String get voiceButtonBlank;

  /// No description provided for @voiceButtonNoMic.
  ///
  /// In en, this message translates to:
  /// **'Can\'t turn on the microphone. Try again in a moment.'**
  String get voiceButtonNoMic;

  /// 里面的「正在听…」要和 voiceButtonListening 一致
  ///
  /// In en, this message translates to:
  /// **'Start talking once you see “Listening…”'**
  String get voiceButtonTooEarly;

  /// No description provided for @voiceButtonListening.
  ///
  /// In en, this message translates to:
  /// **'Listening…'**
  String get voiceButtonListening;

  /// No description provided for @voiceButtonGettingReady.
  ///
  /// In en, this message translates to:
  /// **'Getting ready…'**
  String get voiceButtonGettingReady;

  /// No description provided for @voiceButtonBlocked.
  ///
  /// In en, this message translates to:
  /// **'The connection is down or the session is moving. Nothing was sent yet.'**
  String get voiceButtonBlocked;

  /// No description provided for @voiceButtonBusy.
  ///
  /// In en, this message translates to:
  /// **'The last one is still sending, so this went into the writing panel.'**
  String get voiceButtonBusy;

  /// No description provided for @voiceButtonKept.
  ///
  /// In en, this message translates to:
  /// **'Recording stopped. What was heard is in the writing panel.'**
  String get voiceButtonKept;

  /// No description provided for @voiceButtonOfflineMissed.
  ///
  /// In en, this message translates to:
  /// **'Offline, so this wasn\'t taken down.'**
  String get voiceButtonOfflineMissed;

  /// No description provided for @voiceButtonWithAttachments.
  ///
  /// In en, this message translates to:
  /// **'Put in the writing panel to send with your attachments.'**
  String get voiceButtonWithAttachments;

  /// No description provided for @voiceButtonDenied.
  ///
  /// In en, this message translates to:
  /// **'Needs microphone and speech recognition access.'**
  String get voiceButtonDenied;

  /// No description provided for @voiceButtonPreparing.
  ///
  /// In en, this message translates to:
  /// **'Speech recognition is getting ready. Try again in a moment.'**
  String get voiceButtonPreparing;

  /// No description provided for @voiceButtonUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Speech recognition doesn\'t support this system language yet. You can pick another one in System Settings.'**
  String get voiceButtonUnavailable;

  /// macOS 系统设置里的路径，英日用系统自己的名字
  ///
  /// In en, this message translates to:
  /// **'Speech recognition follows your system language. To change it: System Settings → General → Language & Region.'**
  String get voiceButtonLanguageHint;

  /// 语音按钮的名字 / 无障碍 label
  ///
  /// In en, this message translates to:
  /// **'Voice'**
  String get voiceButtonVoice;

  /// 提示框里打开系统设置的按钮
  ///
  /// In en, this message translates to:
  /// **'Open Settings'**
  String get voiceButtonOpenSettings;

  /// No description provided for @voiceDesktopHoldToTalk.
  ///
  /// In en, this message translates to:
  /// **'Hold to talk'**
  String get voiceDesktopHoldToTalk;

  /// 语音面板和 AI 整理卡片上的「编辑」
  ///
  /// In en, this message translates to:
  /// **'Edit'**
  String get voiceOverlayEdit;

  /// No description provided for @voiceOverlayReleaseSend.
  ///
  /// In en, this message translates to:
  /// **'Release to send'**
  String get voiceOverlayReleaseSend;

  /// No description provided for @voiceOverlayReleaseCancel.
  ///
  /// In en, this message translates to:
  /// **'Release to cancel'**
  String get voiceOverlayReleaseCancel;

  /// No description provided for @voiceOverlayReleaseEdit.
  ///
  /// In en, this message translates to:
  /// **'Release to edit first'**
  String get voiceOverlayReleaseEdit;

  /// No description provided for @voiceOverlayReleaseSendBelow.
  ///
  /// In en, this message translates to:
  /// **'Release to send, or drag down to cancel or edit'**
  String get voiceOverlayReleaseSendBelow;

  /// No description provided for @voiceInputMicAsked.
  ///
  /// In en, this message translates to:
  /// **'Allow the microphone, then tap again.'**
  String get voiceInputMicAsked;

  /// No description provided for @voiceInputMicDenied.
  ///
  /// In en, this message translates to:
  /// **'Needs microphone access. Turn it on in System Settings.'**
  String get voiceInputMicDenied;

  /// No description provided for @voiceInputMicUnavailable.
  ///
  /// In en, this message translates to:
  /// **'Can\'t open the microphone right now. Try again in a moment.'**
  String get voiceInputMicUnavailable;

  /// No description provided for @voiceTidyVocabularyHint.
  ///
  /// In en, this message translates to:
  /// **'This word is in your vocabulary list. To change it, edit note.md.'**
  String get voiceTidyVocabularyHint;

  /// No description provided for @voiceTidyCardRemembered.
  ///
  /// In en, this message translates to:
  /// **'Remembered'**
  String get voiceTidyCardRemembered;

  /// No description provided for @voiceTidyCardRememberAsk.
  ///
  /// In en, this message translates to:
  /// **'Remember this fix?'**
  String get voiceTidyCardRememberAsk;

  /// No description provided for @voiceTidyCardIgnore.
  ///
  /// In en, this message translates to:
  /// **'Ignore'**
  String get voiceTidyCardIgnore;

  /// No description provided for @voiceTidyCardRemember.
  ///
  /// In en, this message translates to:
  /// **'Remember'**
  String get voiceTidyCardRemember;

  /// observed：用户说的词；avoid：AI 改成的、以后别再改成的词
  ///
  /// In en, this message translates to:
  /// **'Remember: don’t change “{observed}” to “{avoid}”?'**
  String voiceTidyCardRememberKeep(String observed, String avoid);

  /// No description provided for @voiceTidyCardSend.
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get voiceTidyCardSend;

  /// AI 还没整理完时，直接发原话
  ///
  /// In en, this message translates to:
  /// **'Send as is'**
  String get voiceTidyCardSendAsIs;

  /// 不用 AI 整理的结果，改发原话
  ///
  /// In en, this message translates to:
  /// **'Revert'**
  String get voiceTidyCardRestore;

  /// No description provided for @voiceTidyCardTidying.
  ///
  /// In en, this message translates to:
  /// **'AI is tidying up…'**
  String get voiceTidyCardTidying;

  /// No description provided for @voiceTidyCardTidied.
  ///
  /// In en, this message translates to:
  /// **'Tidied up'**
  String get voiceTidyCardTidied;

  /// No description provided for @voiceTidyCardTidiedSending.
  ///
  /// In en, this message translates to:
  /// **'Tidied up, sending now'**
  String get voiceTidyCardTidiedSending;

  /// 后面紧跟识别出来的原话；结尾的「 · 」和空格要留着
  ///
  /// In en, this message translates to:
  /// **'Heard · '**
  String get voiceTidyCardOriginal;

  /// AI 整理的用途：发给人看的（聊天、邮件），保留语气
  ///
  /// In en, this message translates to:
  /// **'For people'**
  String get tidyModeChat;

  /// AI 整理的用途：发给 AI 的提示词
  ///
  /// In en, this message translates to:
  /// **'Prompt'**
  String get tidyModePrompt;

  /// 要记住的一条：这个词以后不改
  ///
  /// In en, this message translates to:
  /// **'Keep: {word}'**
  String tidyDiffKeep(String word);

  /// key 是 ⌥ ⌃ ⇧ ⌘ 这些符号；Windows/Linux 上代码会把符号换成 Alt/Ctrl/Shift/Win，所以符号要原样留在句子里
  ///
  /// In en, this message translates to:
  /// **'Right {key}'**
  String voiceHotkeyRight(String key);

  /// No description provided for @voiceHotkeyLeft.
  ///
  /// In en, this message translates to:
  /// **'Left {key}'**
  String voiceHotkeyLeft(String key);

  /// 没有名字的按键，按键码
  ///
  /// In en, this message translates to:
  /// **'Key {code}'**
  String voiceHotkeyKeyCode(int code);

  /// No description provided for @voiceHotkeyOff.
  ///
  /// In en, this message translates to:
  /// **'Off'**
  String get voiceHotkeyOff;

  /// 快捷键是单个修饰键：长按它说话
  ///
  /// In en, this message translates to:
  /// **'Hold {name}'**
  String voiceHotkeyLongPress(String name);

  /// 快捷键是组合键：按住它说话
  ///
  /// In en, this message translates to:
  /// **'Hold {combo}'**
  String voiceHotkeyHold(String combo);

  /// No description provided for @endTermDialogTitle.
  ///
  /// In en, this message translates to:
  /// **'End terminal?'**
  String get endTermDialogTitle;

  /// 设备没报出前台程序名时
  ///
  /// In en, this message translates to:
  /// **'A program is still running in it. Ending the terminal closes it too.'**
  String get endTermDialogRunning;

  /// program 是前台程序名，如 claude、codex
  ///
  /// In en, this message translates to:
  /// **'{program} is still running in it. Ending the terminal closes it too.'**
  String endTermDialogRunningNamed(String program);

  /// 结束终端的按钮
  ///
  /// In en, this message translates to:
  /// **'End'**
  String get endTermDialogEnd;

  /// 对方 = 文件、终端所在的那台设备
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the other device'**
  String get termSessionPortOffline;

  /// No description provided for @termSessionPortOldService.
  ///
  /// In en, this message translates to:
  /// **'The rApp service on this device is too old. Restart rApp and try again.'**
  String get termSessionPortOldService;

  /// No description provided for @termSessionPortTermOver.
  ///
  /// In en, this message translates to:
  /// **'That terminal has ended'**
  String get termSessionPortTermOver;

  /// No description provided for @folderPageOldVersion.
  ///
  /// In en, this message translates to:
  /// **'The other device\'s rApp is too old'**
  String get folderPageOldVersion;

  /// No description provided for @folderPageNotHanded.
  ///
  /// In en, this message translates to:
  /// **'That folder is no longer in the terminal, so it can\'t be opened'**
  String get folderPageNotHanded;

  /// No description provided for @folderPageNotListed.
  ///
  /// In en, this message translates to:
  /// **'This folder is no longer on the list'**
  String get folderPageNotListed;

  /// No description provided for @folderPageGone.
  ///
  /// In en, this message translates to:
  /// **'The folder is gone'**
  String get folderPageGone;

  /// No description provided for @folderPageDenied.
  ///
  /// In en, this message translates to:
  /// **'Folders in this location can\'t be viewed'**
  String get folderPageDenied;

  /// No description provided for @folderPageCannotRead.
  ///
  /// In en, this message translates to:
  /// **'This folder can\'t be read'**
  String get folderPageCannotRead;

  /// No description provided for @folderPageFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t list the folder'**
  String get folderPageFailed;

  /// No description provided for @folderPageNeverShown.
  ///
  /// In en, this message translates to:
  /// **'This folder hasn\'t appeared on the screen'**
  String get folderPageNeverShown;

  /// No description provided for @folderPageTryAgain.
  ///
  /// In en, this message translates to:
  /// **'Try again'**
  String get folderPageTryAgain;

  /// No description provided for @folderPageEmpty.
  ///
  /// In en, this message translates to:
  /// **'This folder is empty'**
  String get folderPageEmpty;

  /// No description provided for @folderPageMore.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 more item not listed} other{{count} more items not listed}}'**
  String folderPageMore(int count);

  /// No description provided for @folderPageBack.
  ///
  /// In en, this message translates to:
  /// **'Back'**
  String get folderPageBack;

  /// 设备名不知道时
  ///
  /// In en, this message translates to:
  /// **'The other device hasn\'t allowed sharing its ports with this device'**
  String get leaseNotAllowed;

  /// device 是被问的那台设备的名字
  ///
  /// In en, this message translates to:
  /// **'{device} hasn\'t allowed sharing its ports with this device'**
  String leaseNotAllowedNamed(String device);

  /// No description provided for @leaseNotForThis.
  ///
  /// In en, this message translates to:
  /// **'This port is shared, but not with this device'**
  String get leaseNotForThis;

  /// No description provided for @leaseLimit.
  ///
  /// In en, this message translates to:
  /// **'The other device has shared as many ports as it can'**
  String get leaseLimit;

  /// No description provided for @leaseNoAnswer.
  ///
  /// In en, this message translates to:
  /// **'No answer from the other device'**
  String get leaseNoAnswer;

  /// No description provided for @leaseFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t borrow the port'**
  String get leaseFailed;

  /// 对方的端口号 → 本机上用的端口号
  ///
  /// In en, this message translates to:
  /// **'Shared for now: {port} → {local}'**
  String leaseSharedTemp(String port, String local);

  /// 对方的端口号 → 本机上用的端口号
  ///
  /// In en, this message translates to:
  /// **'Shared: {port} → {local}'**
  String leaseShared(String port, String local);

  /// far 是「a.png 3.2 / 12 MB」，rate 是「1.1 MB」，left 是 getProgressSeconds/Minutes/Hours
  ///
  /// In en, this message translates to:
  /// **'{far} · {rate}/s · {left} left'**
  String getProgressLeft(String far, String rate, String left);

  /// No description provided for @getProgressSeconds.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 second} other{{count} seconds}}'**
  String getProgressSeconds(int count);

  /// No description provided for @getProgressMinutes.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 minute} other{{count} minutes}}'**
  String getProgressMinutes(int count);

  /// No description provided for @getProgressHours.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 hour} other{{count} hours}}'**
  String getProgressHours(int count);

  /// 对方设备给大文件做压缩预览，排队中
  ///
  /// In en, this message translates to:
  /// **'{ahead, plural, =1{Waiting to compress {name} (1 ahead)} other{Waiting to compress {name} ({ahead} ahead)}}'**
  String getProgressQueued(String name, int ahead);

  /// No description provided for @getProgressMaking.
  ///
  /// In en, this message translates to:
  /// **'Compressing {name} {pct}%'**
  String getProgressMaking(String name, int pct);

  /// No description provided for @attachStoreTooBig.
  ///
  /// In en, this message translates to:
  /// **'Too big: 256 MB at most'**
  String get attachStoreTooBig;

  /// No description provided for @attachStoreDenied.
  ///
  /// In en, this message translates to:
  /// **'Files in this location can\'t be sent'**
  String get attachStoreDenied;

  /// name 是文件名
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t add {name}'**
  String attachStoreNotAdded(String name);

  /// No description provided for @attachStoreGone.
  ///
  /// In en, this message translates to:
  /// **'{name} is gone'**
  String attachStoreGone(String name);

  /// No description provided for @attachStoreFolder.
  ///
  /// In en, this message translates to:
  /// **'Folders can\'t be added: {name}'**
  String attachStoreFolder(String name);

  /// 把几条原因连成一行时中间的分隔符（英文带空格）
  ///
  /// In en, this message translates to:
  /// **'; '**
  String get attachStoreSep;

  /// No description provided for @attachChannelNoCamera.
  ///
  /// In en, this message translates to:
  /// **'rApp doesn\'t have access to the camera. Turn it on in system settings.'**
  String get attachChannelNoCamera;

  /// No description provided for @attachChannelSomeFailed.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 couldn\'t be added} other{{count} couldn\'t be added}}'**
  String attachChannelSomeFailed(int count);

  /// No description provided for @termSessionPortTooLong.
  ///
  /// In en, this message translates to:
  /// **'Too long: a terminal takes at most 1 MiB per paste'**
  String get termSessionPortTooLong;

  /// 「附件…」那一行后面的原因
  ///
  /// In en, this message translates to:
  /// **'Terminal sessions don\'t support this'**
  String get termSessionPortNoAttach;

  /// No description provided for @termSessionPortNoText.
  ///
  /// In en, this message translates to:
  /// **'No text on the clipboard: terminal sessions can\'t paste images or files'**
  String get termSessionPortNoText;

  /// No description provided for @termSessionPortPasteFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t paste'**
  String get termSessionPortPasteFailed;

  /// No description provided for @termSessionPortLinkGone.
  ///
  /// In en, this message translates to:
  /// **'Connection lost'**
  String get termSessionPortLinkGone;

  /// No description provided for @termSessionPortNothingToPaste.
  ///
  /// In en, this message translates to:
  /// **'Nothing on the clipboard to paste'**
  String get termSessionPortNothingToPaste;

  /// No description provided for @termSessionPortAttachFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t add the attachment'**
  String get termSessionPortAttachFailed;

  /// No description provided for @termSessionPortPickFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t add it. Try again.'**
  String get termSessionPortPickFailed;

  /// 「这台设备」指正在看的那台被控端
  ///
  /// In en, this message translates to:
  /// **'rApp on this device is too old to reset the window. Update it first.'**
  String get termSessionPortResetTooOld;

  /// No description provided for @termSessionPortTabOver.
  ///
  /// In en, this message translates to:
  /// **'That tab has ended. Nothing was pasted.'**
  String get termSessionPortTabOver;

  /// No description provided for @termSessionPortCancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get termSessionPortCancelled;

  /// No description provided for @termSessionPortPutTooOld.
  ///
  /// In en, this message translates to:
  /// **'The other device\'s rApp is too old to take attachments. Update it first.'**
  String get termSessionPortPutTooOld;

  /// No description provided for @termSessionPortNoSpace.
  ///
  /// In en, this message translates to:
  /// **'The other device is out of space'**
  String get termSessionPortNoSpace;

  /// No description provided for @termSessionPortBrokenOff.
  ///
  /// In en, this message translates to:
  /// **'The transfer broke off. Retry to pick up where it stopped.'**
  String get termSessionPortBrokenOff;

  /// No description provided for @termSessionPortNoAnswer.
  ///
  /// In en, this message translates to:
  /// **'No answer from the other device. The attachment may have arrived; retrying won\'t send it twice.'**
  String get termSessionPortNoAnswer;

  /// No description provided for @termSessionPortPutFailed.
  ///
  /// In en, this message translates to:
  /// **'The attachment didn\'t get there'**
  String get termSessionPortPutFailed;

  /// 写作面板里一大段贴入文字的块，只在本机显示，不送进终端；和 worker_session_port.dart 的同一个块一致
  ///
  /// In en, this message translates to:
  /// **'[Pasted text #{n} +{lines, plural, =1{1 line} other{{lines} lines}}]'**
  String termSessionPortTextBlock(int n, int lines);

  /// 写作面板里图片的块，只在本机显示，不送进终端
  ///
  /// In en, this message translates to:
  /// **'[Image #{n}]'**
  String termSessionPortImageBlock(int n);

  /// 附件一个一个送到对方设备；后面可能再接「 45%」
  ///
  /// In en, this message translates to:
  /// **'Sending {index}/{total} {name}'**
  String termSessionPortSending(int index, int total, String name);

  /// 终端标签（tmux 窗格）的名字：命令名，那个窗格已经退出时
  ///
  /// In en, this message translates to:
  /// **'{command} · exited'**
  String termWireExited(String command);

  /// 终端里选中文字后左上角的小条，点它复制
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 character selected · Copy to this device} other{{count} characters selected · Copy to this device}}'**
  String termStageSelected(int count);

  /// No description provided for @termStageKeptWhileDown.
  ///
  /// In en, this message translates to:
  /// **'The connection dropped. What you type goes into the input box: send it once you\'re back'**
  String get termStageKeptWhileDown;

  /// No description provided for @termStageAtEarliest.
  ///
  /// In en, this message translates to:
  /// **'At the start · Back to latest'**
  String get termStageAtEarliest;

  /// No description provided for @termStageNewOutput.
  ///
  /// In en, this message translates to:
  /// **'New output · Back to latest'**
  String get termStageNewOutput;

  /// No description provided for @termStageHistory.
  ///
  /// In en, this message translates to:
  /// **'Viewing history · Back to latest'**
  String get termStageHistory;

  /// No description provided for @termStageDrop.
  ///
  /// In en, this message translates to:
  /// **'Drop to attach'**
  String get termStageDrop;

  /// No description provided for @openFileNotHanded.
  ///
  /// In en, this message translates to:
  /// **'That path is no longer in the terminal, so it can\'t be fetched'**
  String get openFileNotHanded;

  /// No description provided for @openFileNotListed.
  ///
  /// In en, this message translates to:
  /// **'This file is no longer on the list. Wait a moment and tap again.'**
  String get openFileNotListed;

  /// No description provided for @openFileGone.
  ///
  /// In en, this message translates to:
  /// **'The file is gone'**
  String get openFileGone;

  /// No description provided for @openFileDenied.
  ///
  /// In en, this message translates to:
  /// **'Files in this location can\'t be fetched'**
  String get openFileDenied;

  /// No description provided for @openFileNoSpace.
  ///
  /// In en, this message translates to:
  /// **'This device is out of space'**
  String get openFileNoSpace;

  /// No description provided for @openFileChanged.
  ///
  /// In en, this message translates to:
  /// **'The file is being written. Wait a moment and tap again.'**
  String get openFileChanged;

  /// No description provided for @openFileBrokenOff.
  ///
  /// In en, this message translates to:
  /// **'The transfer broke off. Tap again to pick up where it stopped.'**
  String get openFileBrokenOff;

  /// No description provided for @openFileFailed.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t fetch it'**
  String get openFileFailed;

  /// No description provided for @openFileRunnable.
  ///
  /// In en, this message translates to:
  /// **'This file can run, so it wasn\'t opened on the other device'**
  String get openFileRunnable;

  /// No description provided for @openFileNoApp.
  ///
  /// In en, this message translates to:
  /// **'No app on that device can open it'**
  String get openFileNoApp;

  /// No description provided for @openFileNotSupported.
  ///
  /// In en, this message translates to:
  /// **'That device can\'t open files'**
  String get openFileNotSupported;

  /// No description provided for @openFileThereDenied.
  ///
  /// In en, this message translates to:
  /// **'Files in this location can\'t be opened'**
  String get openFileThereDenied;

  /// No description provided for @openFileThereFailed.
  ///
  /// In en, this message translates to:
  /// **'The app on that device didn\'t open it. Try again.'**
  String get openFileThereFailed;

  /// No description provided for @openFileThereNot.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t open it on the other device'**
  String get openFileThereNot;

  /// why 是没取到新文件的原因；when 是「这是以前取的」或「这是 12月3日 14:05 取的」
  ///
  /// In en, this message translates to:
  /// **'{why}. {when}'**
  String openFileStale(String why, String when);

  /// No description provided for @openFileGotEarlier.
  ///
  /// In en, this message translates to:
  /// **'This copy was fetched earlier'**
  String get openFileGotEarlier;

  /// No description provided for @openFileGotTapAgain.
  ///
  /// In en, this message translates to:
  /// **'Got {name}. Tap it again to open.'**
  String openFileGotTapAgain(String name);

  /// No description provided for @openFileOpeningThereWait.
  ///
  /// In en, this message translates to:
  /// **'Opening on that device… (tap here to stop waiting)'**
  String get openFileOpeningThereWait;

  /// No description provided for @openFileOpeningThere.
  ///
  /// In en, this message translates to:
  /// **'Opening on that device…'**
  String get openFileOpeningThere;

  /// words 是「正在压缩 a.mov 40%」
  ///
  /// In en, this message translates to:
  /// **'{words} (tap here to cancel)'**
  String openFileTapToCancel(String words);

  /// 还不知道进度时
  ///
  /// In en, this message translates to:
  /// **'Getting {name}… (tap here to cancel)'**
  String openFileGettingCancel(String name);

  /// far 是「a.png 3.2 / 12 MB · 1.1 MB/s · 还要 8 秒」
  ///
  /// In en, this message translates to:
  /// **'Getting {far} (tap here to cancel)'**
  String openFileGettingFarCancel(String far);

  /// No description provided for @openFileGetting.
  ///
  /// In en, this message translates to:
  /// **'Getting {name}…'**
  String openFileGetting(String name);

  /// 大文件先问一句；size 如「120 MB」
  ///
  /// In en, this message translates to:
  /// **'{name} is {size}'**
  String openFileBigTitle(String name, String size);

  /// No description provided for @openFileDownloadAnyway.
  ///
  /// In en, this message translates to:
  /// **'Download anyway'**
  String get openFileDownloadAnyway;

  /// 大文件：不下载，在文件所在的那台设备上打开
  ///
  /// In en, this message translates to:
  /// **'Open on the other device'**
  String get openFileOpenThere;
}

class _EmbedL10nDelegate extends LocalizationsDelegate<EmbedL10n> {
  const _EmbedL10nDelegate();

  @override
  Future<EmbedL10n> load(Locale locale) {
    return SynchronousFuture<EmbedL10n>(lookupEmbedL10n(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>['en', 'ja', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_EmbedL10nDelegate old) => false;
}

EmbedL10n lookupEmbedL10n(Locale locale) {


  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en': return EmbedL10nEn();
    case 'ja': return EmbedL10nJa();
    case 'zh': return EmbedL10nZh();
  }

  throw FlutterError(
    'EmbedL10n.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.'
  );
}
