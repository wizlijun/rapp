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

  /// 手机底部菜单里的一行和聊天列表页的标题（以前叫「助理」）
  ///
  /// In en, this message translates to:
  /// **'Chat'**
  String get chatTitle;

  /// Host 的状态：停在确认框或提问上，等东家回答（圆桌规格 §2）
  ///
  /// In en, this message translates to:
  /// **'Waiting for you'**
  String get chatStatusNeedsYou;

  /// Host 的状态：东家送的话有了回答，东家还没看
  ///
  /// In en, this message translates to:
  /// **'Has news'**
  String get chatStatusNews;

  /// Host 的状态：正在干活
  ///
  /// In en, this message translates to:
  /// **'Working'**
  String get chatStatusWorking;

  /// Host 的状态：空着，没在干活
  ///
  /// In en, this message translates to:
  /// **'Free'**
  String get chatStatusIdle;

  /// Host 的状态：它的设备连不上，或者没有在岗的 Host
  ///
  /// In en, this message translates to:
  /// **'Offline'**
  String get chatStatusOffline;

  /// 聊天列表是空的：哪台设备都没有在岗的 Host
  ///
  /// In en, this message translates to:
  /// **'No Host is on duty yet'**
  String get chatNoHosts;

  /// 聊天列表取不到时的一句，why 是原因
  ///
  /// In en, this message translates to:
  /// **'Could not get the list: {why}'**
  String chatListFailed(String why);

  /// 聊天列表最下面：以前「助理」页里记下的几条，点进去还能看
  ///
  /// In en, this message translates to:
  /// **'Notes you kept earlier ({n}) ›'**
  String chatEarlierNotes(int n);

  /// 聊天页顶栏右边：切到这位 Host 的终端
  ///
  /// In en, this message translates to:
  /// **'Terminal ›'**
  String get chatGoTerminal;

  /// 点「进终端」找不到这位 Host 的终端时，聊天页顶上的一条（不猜原因）
  ///
  /// In en, this message translates to:
  /// **'Can\'t find {name}\'s terminal.'**
  String chatTermNotFound(String name);

  /// 找不到终端、取不到聊天记录时右边的按钮
  ///
  /// In en, this message translates to:
  /// **'Try again'**
  String get chatTryAgain;

  /// 它的设备离线时聊天页顶上的一条：下面是本机上次看到的几轮，不能发话
  ///
  /// In en, this message translates to:
  /// **'Offline · last seen'**
  String get chatOfflineSeen;

  /// 别的设备是旧版本，取回来的可能是最早的几轮
  ///
  /// In en, this message translates to:
  /// **'That device runs an older rApp: these may not be the latest turns'**
  String get chatOldDevice;

  /// 聊天记录取不到时的一句
  ///
  /// In en, this message translates to:
  /// **'Could not get the chat: {why}'**
  String chatLogFailed(String why);

  /// 这位 Host 的聊天记录是空的
  ///
  /// In en, this message translates to:
  /// **'Nothing said yet'**
  String get chatNoHistory;

  /// 聊天记录中间的分隔：它的终端重开、/new、/compact、换了工具
  ///
  /// In en, this message translates to:
  /// **'New conversation'**
  String get chatNewConvo;

  /// 回答太长只显示开头几行时，下面的按钮
  ///
  /// In en, this message translates to:
  /// **'Show all'**
  String get chatShowAll;

  /// 看全文以后收回去
  ///
  /// In en, this message translates to:
  /// **'Show less'**
  String get chatShowLess;

  /// 回答下面的一行：点了进终端看它做了什么
  ///
  /// In en, this message translates to:
  /// **'Steps ›'**
  String get chatProcess;

  /// 别的终端（别的 Host、小弟）送来的一句，左边标来源
  ///
  /// In en, this message translates to:
  /// **'(from {who})'**
  String chatFrom(String who);

  /// 定时巡检送进来的一句
  ///
  /// In en, this message translates to:
  /// **'(patrol)'**
  String get chatFromAuto;

  /// Host 自己开始的一轮，没人送话
  ///
  /// In en, this message translates to:
  /// **'(on its own)'**
  String get chatFromOwn;

  /// 东家在终端里直接敲的，时间线里没有字
  ///
  /// In en, this message translates to:
  /// **'(typed in the terminal)'**
  String get chatTypedInTerm;

  /// 回复栏左边：按住说话，松手就发
  ///
  /// In en, this message translates to:
  /// **'Hold to talk'**
  String get chatHold;

  /// 回复栏输入框里的提示字
  ///
  /// In en, this message translates to:
  /// **'Type…'**
  String get chatInputHint;

  /// 回复栏的发送键：尽快让它知道（长按出两项）
  ///
  /// In en, this message translates to:
  /// **'Say'**
  String get chatSay;

  /// 长按发送键出的一项：尽快让它知道
  ///
  /// In en, this message translates to:
  /// **'Say now'**
  String get chatSayNow;

  /// 长按发送键出的一项：不打断它，它这一轮做完才到
  ///
  /// In en, this message translates to:
  /// **'After this turn'**
  String get chatQueue;

  /// 回复栏的「停」：只在它干活时亮
  ///
  /// In en, this message translates to:
  /// **'Stop'**
  String get chatStop;

  /// 点「停」没成功
  ///
  /// In en, this message translates to:
  /// **'Didn\'t stop: {why}'**
  String chatStopNot(String why);

  /// 没停的原因：它不在干活
  ///
  /// In en, this message translates to:
  /// **'it isn\'t working now'**
  String get chatWhyNotWorking;

  /// 没停的原因：这个工具不在工具表里
  ///
  /// In en, this message translates to:
  /// **'its program has no stop key rApp knows'**
  String get chatWhyNoStop;

  /// 它在等你时，钉住的卡片上方写它问的那一句
  ///
  /// In en, this message translates to:
  /// **'You\'re answering: {ask}'**
  String chatAnswering(String ask);

  /// 送达结果：它空着，马上读到
  ///
  /// In en, this message translates to:
  /// **'Sent'**
  String get chatSentNow;

  /// 送达结果：它在干活，这一步做完就读到
  ///
  /// In en, this message translates to:
  /// **'Sent · it reads this when this step is done'**
  String get chatSentStep;

  /// 送达结果：排到后面，它这一轮做完才读到
  ///
  /// In en, this message translates to:
  /// **'Sent · it reads this when this turn is done'**
  String get chatSentRound;

  /// 送达结果：有人在它的终端里打字，rApp 排着，没人打字就送
  ///
  /// In en, this message translates to:
  /// **'Sent · it goes in once nobody types in its terminal'**
  String get chatSentTyping;

  /// 送达结果：聊天记录里出现了这一句
  ///
  /// In en, this message translates to:
  /// **'It read this'**
  String get chatRead;

  /// 送达结果：没送到，why 是原因；这句话放回输入框
  ///
  /// In en, this message translates to:
  /// **'Not sent · {why}'**
  String chatNotSent(String why);

  /// 送达结果：送了，没等到成功也没等到拒绝
  ///
  /// In en, this message translates to:
  /// **'Not sure · sent, no answer yet'**
  String get chatUnsure;

  /// 没送到（它在忙）旁边的按钮：在这台手机上等它空了再送，看得见、能取消
  ///
  /// In en, this message translates to:
  /// **'Send when it\'s free'**
  String get chatWaitFree;

  /// 正在等它空了再送
  ///
  /// In en, this message translates to:
  /// **'Waiting till it\'s free…'**
  String get chatWaitingFree;

  /// 取消等它空了再送
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get chatCancel;

  /// 没送到的原因：它在干活，这个工具不能排到后面
  ///
  /// In en, this message translates to:
  /// **'it\'s busy and can\'t take this now'**
  String get chatWhyWorking;

  /// 没送到的原因：它停在确认框或提问上
  ///
  /// In en, this message translates to:
  /// **'it\'s waiting for your answer'**
  String get chatWhyBlocked;

  /// 没送到的原因：终端输入框里有没发的字
  ///
  /// In en, this message translates to:
  /// **'someone is typing in its terminal'**
  String get chatWhyTyped;

  /// 没送到的原因：状态刚变
  ///
  /// In en, this message translates to:
  /// **'it just changed what it\'s doing; try again'**
  String get chatWhyBusy;

  /// 没送到的原因：没有 Host
  ///
  /// In en, this message translates to:
  /// **'no Host is on duty there'**
  String get chatWhyNoHost;

  /// 没送到的原因：Host 刚启动
  ///
  /// In en, this message translates to:
  /// **'the Host just started; try again in a moment'**
  String get chatWhyStarting;

  /// 没送到的原因：Host 的程序没在跑
  ///
  /// In en, this message translates to:
  /// **'the Host\'s program isn\'t running'**
  String get chatWhyDown;

  /// 没送到的原因：太长
  ///
  /// In en, this message translates to:
  /// **'too long'**
  String get chatWhyTooLong;

  /// 没送到的原因：空的
  ///
  /// In en, this message translates to:
  /// **'nothing to send'**
  String get chatWhyEmpty;

  /// 没送到的原因：排着的已经满了
  ///
  /// In en, this message translates to:
  /// **'too many lines wait already'**
  String get chatWhyQueueFull;

  /// 没送到、取不到的原因：连不上那台设备
  ///
  /// In en, this message translates to:
  /// **'can\'t reach {device}'**
  String chatWhyOffline(String device);

  /// 没送到、取不到的原因：那台设备是旧版本
  ///
  /// In en, this message translates to:
  /// **'that device\'s rApp is too old for this'**
  String get chatWhyOld;

  /// 没送到的原因：别的，code 是原样的代码
  ///
  /// In en, this message translates to:
  /// **'something went wrong ({code})'**
  String chatWhyOther(String code);

  /// 聊天页顶栏的职责：管这个项目
  ///
  /// In en, this message translates to:
  /// **'PM of {project}'**
  String chatRolePm(String project);

  /// 聊天页顶栏的职责：照看自由区
  ///
  /// In en, this message translates to:
  /// **'Gardener'**
  String get chatRoleGardener;

  /// 聊天列表一行右边：几句回答没看过（读屏念）
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 new answer} other{{n} new answers}}'**
  String chatUnseen(int n);

  /// 它在等你时输入框里的提示字：写的话是在回答那件事
  ///
  /// In en, this message translates to:
  /// **'Say something, or how it should change…'**
  String get chatAnswerHint;

  /// 回答没送到（问题过期、连不上）
  ///
  /// In en, this message translates to:
  /// **'Not sent · the question may be gone; look in the terminal'**
  String get chatAnswerNot;

  /// 钉住的等你卡片第一行：谁在等你
  ///
  /// In en, this message translates to:
  /// **'{name} is waiting for you'**
  String chatWaitsFor(String name);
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
