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

  /// 聊天列表最下面：「助理」页里记在这台手机上的几条（首页按住「跟助理说」还会往里记），点进去看
  ///
  /// In en, this message translates to:
  /// **'Notes on this phone ({n}) ›'**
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

  /// 「需要你」列表里的一项（在「圆桌骑士」下面）、圆桌页的标题：所有 Host 围着东家坐的那张画布（圆桌规格 §5）
  ///
  /// In en, this message translates to:
  /// **'Round table canvas'**
  String get rtTitle;

  /// 桌面中间的汇总按钮的前半：几位 Host 在等东家回答（规格 §5.5）
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 waiting for you} other{{n} waiting for you}}'**
  String rtSummaryNeeds(int n);

  /// 汇总按钮的后半：几位 Host 有东家没看过的回答
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 has news} other{{n} have news}}'**
  String rtSummaryNews(int n);

  /// 汇总按钮：两半连起来（页面和原生按钮能点时自己在末尾加 ›）
  ///
  /// In en, this message translates to:
  /// **'{a} · {b}'**
  String rtSummaryJoin(String a, String b);

  /// 汇总按钮：没有人在等东家、也没人有话说；这时按钮点不了
  ///
  /// In en, this message translates to:
  /// **'All quiet'**
  String get rtAllQuiet;

  /// 东家座位上的称呼：上位那位 Host 和另一侧最近那位都没设对东家的称呼时用（规格 §5.2）
  ///
  /// In en, this message translates to:
  /// **'You'**
  String get rtYou;

  /// 座位上的小标签：这一位是上位（东家左手边最近那位，规格 §5.1）
  ///
  /// In en, this message translates to:
  /// **'Senior'**
  String get rtHonor;

  /// 座位上的小标签：对整张桌子说的话由这一位接（规格 §11）
  ///
  /// In en, this message translates to:
  /// **'Lead'**
  String get rtLead;

  /// 座位上代替最近一句：这位 Host 离线，ago 是最后看到它的时间，比如「3 小时前」
  ///
  /// In en, this message translates to:
  /// **'Offline · {ago}'**
  String rtOfflineSince(String ago);

  /// 等你卡片：问的那句太长装不下，只给这个按钮，打开它的聊天记录
  ///
  /// In en, this message translates to:
  /// **'See all'**
  String get rtSeeAll;

  /// 等你卡片：这台设备不能直接在卡片上回答时，给这个按钮去聊天记录
  ///
  /// In en, this message translates to:
  /// **'Open chat'**
  String get rtOpenChat;

  /// 按住头像说话时浮出的那一层：这句话是对谁说的（名字取自应用自己的数据）
  ///
  /// In en, this message translates to:
  /// **'Talking to {name}:'**
  String rtTalkTo(String name);

  /// 按住头像说话的那一层下面的提示
  ///
  /// In en, this message translates to:
  /// **'Let go to send · Slide off to cancel'**
  String get rtHoldHint;

  /// 按住了头像，但这台设备没有语音识别或「内置语音输入」关着
  ///
  /// In en, this message translates to:
  /// **'Hold to talk is off on this device'**
  String get rtNoVoice;

  /// 按住头像说话：语音识别没能开始（没给麦克风权限、识别器不可用）
  ///
  /// In en, this message translates to:
  /// **'Could not start listening'**
  String get rtVoiceFailed;

  /// 按住说话：系统把这次按住收走了（窗口切走、画布被挪开等），听到的话没发出去，放进聊天页（大群或那位 Host 的）输入框
  ///
  /// In en, this message translates to:
  /// **'Not sent: the hold was cut off. Your words are in the box below'**
  String get rtTalkInterrupted;

  /// 按住说话：松手的地方离头像太远，算取消；告诉东家这句没发
  ///
  /// In en, this message translates to:
  /// **'Let go off the avatar, so nothing was sent'**
  String get rtTalkSlidOff;

  /// 按住说话：松手时语音识别什么字都没有
  ///
  /// In en, this message translates to:
  /// **'Heard nothing, so nothing was sent'**
  String get rtHeardNothing;

  /// 按住说话时圆桌页关掉了：听到的话没发出去
  ///
  /// In en, this message translates to:
  /// **'You left the round table while holding. What you said was not sent'**
  String get rtTalkDropped;

  /// 按住说话：发出去了但不确定对方收到（超时、断线），话放进输入框，东家可以再说一次
  ///
  /// In en, this message translates to:
  /// **'Not sure it arrived. Your words are in the box below. Say them again if no answer comes'**
  String get rtTalkUnsure;

  /// 按住说的话没送：那位 Host 在等东家回答（确认框），这句话不能当回答送进去；话放进聊天页的输入框
  ///
  /// In en, this message translates to:
  /// **'It is waiting for your answer. Answer its question first'**
  String get rtAnswerFirst;

  /// 圆桌里打开聊天记录的占位：聊天记录页还没做好
  ///
  /// In en, this message translates to:
  /// **'The chat page is not connected yet'**
  String get rtChatNotReady;

  /// 聊天记录页占位里：没送出去的那句话的标题
  ///
  /// In en, this message translates to:
  /// **'What you said'**
  String get rtDraftLabel;

  /// 圆桌没有取数的路：这台没有本机服务，也没有在线的设备可以问
  ///
  /// In en, this message translates to:
  /// **'This device cannot reach the Hosts'**
  String get rtNoSource;

  /// 圆桌第一次取数就失败了；why 是原因
  ///
  /// In en, this message translates to:
  /// **'Could not get the round table: {why}'**
  String rtLoadFailed(String why);

  /// 圆桌刚打开、还没取到数据
  ///
  /// In en, this message translates to:
  /// **'Finding the Hosts…'**
  String get rtLoading;

  /// 圆桌上一位 Host 都没有
  ///
  /// In en, this message translates to:
  /// **'No Host has a seat yet'**
  String get rtNoHosts;

  /// 圆桌页里盖上来的聊天页的关闭按钮
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get rtClose;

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

  /// 大群的标题：所有在岗的 Host 都在这一个群里（圆桌规格 §7.3）；手机聊天列表最上面那一行也用它
  ///
  /// In en, this message translates to:
  /// **'Everyone'**
  String get everyoneTitle;

  /// 大群标题下面一行：几位 Host 在岗；提醒一句话只送给一位
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 Host on duty} other{{n} Hosts on duty}} · each line goes to one'**
  String everyoneOnDuty(int n);

  /// 东家在大群里说的一句没用 @ 点名，送给了接话的人；写在那一句下面
  ///
  /// In en, this message translates to:
  /// **'No name · {name} takes it'**
  String everyoneTakesIt(String name);

  /// 大群里回答上的小标签：东家那句话是送给它的，这件事归它
  ///
  /// In en, this message translates to:
  /// **'In charge'**
  String get everyoneInCharge;

  /// 大群里一位 Host 送给另一位的那句，标是谁对谁说的
  ///
  /// In en, this message translates to:
  /// **'{from} to {to}'**
  String everyoneSaidTo(String from, String to);

  /// 大群里别的 Host 放的一条建议（rapp chat note）的小标签；它不送进谁的终端
  ///
  /// In en, this message translates to:
  /// **'Suggestion'**
  String get everyoneNote;

  /// 大群输入框上方钉住的卡片：哪位 Host 在等东家回答
  ///
  /// In en, this message translates to:
  /// **'{name} needs you'**
  String everyoneWaits(String name);

  /// 东家点名的那位正在等他回答，这一句算回答它；写在输入框上方（规格 §7.3、§9 第 4 条）
  ///
  /// In en, this message translates to:
  /// **'You are answering {name}: {ask}'**
  String everyoneAnswering(String name, String ask);

  /// 大群里看不到一位 Host 的那一段，因为它的设备离线
  ///
  /// In en, this message translates to:
  /// **'Can’t see {name}: {device} is offline'**
  String everyoneOffline(String name, String device);

  /// 没有中心服务时大群照样能看能说，只是没有建议
  ///
  /// In en, this message translates to:
  /// **'No center service, so no suggestions here'**
  String get everyoneNoNotes;

  /// 东家用 @ 点了一个不是任何 Host 的名字；这一句没送出去，留在输入框里
  ///
  /// In en, this message translates to:
  /// **'No Host is called {name}'**
  String everyoneUnknownName(String name);

  /// 没有接话的人（还没有座位），没点名的一句没地方送
  ///
  /// In en, this message translates to:
  /// **'Nobody takes unnamed lines yet. Name a Host with @'**
  String get everyoneNoLead;

  /// 在圆桌上点两个座位之间的淡线打开的大群：只显示这两位之间的几句（规格 §5.7）
  ///
  /// In en, this message translates to:
  /// **'Only what {a} and {b} said to each other'**
  String everyonePair(String a, String b);

  /// 全局设置（手机：设置页）里的一项：Host 在干活时，点「说」发的话是现在说还是排到后面（规格 §12）
  ///
  /// In en, this message translates to:
  /// **'Words to a working Host'**
  String get chatBusyTitle;

  /// 电脑和 Pad 全局设置里的下拉框：choice 是「现在说」或「排到后面」
  ///
  /// In en, this message translates to:
  /// **'Words to a working Host: {choice}'**
  String chatBusyIs(String choice);

  /// 这一项下面的小字：在聊天页长按「说」随时能选另一种
  ///
  /// In en, this message translates to:
  /// **'Press and hold \"Say\" to pick the other one.'**
  String get chatBusyNote;

  /// 聊天页里东家自己说的那一句上面：「你 · 10:12」
  ///
  /// In en, this message translates to:
  /// **'You'**
  String get chatYou;

  /// 圆桌上盖着的聊天页右上角 × 的提示字
  ///
  /// In en, this message translates to:
  /// **'Close the chat and go back to the round table'**
  String get chatCloseToTable;

  /// 聊天页、圆桌卡片上回答等你那件事的左边按钮（草图「不要 / 好」）
  ///
  /// In en, this message translates to:
  /// **'No'**
  String get chatAskNo;

  /// 聊天页、圆桌卡片上回答等你那件事的右边按钮（草图「不要 / 好」）
  ///
  /// In en, this message translates to:
  /// **'OK'**
  String get chatAskYes;

  /// 手机聊天列表一行的最近一句是别的 Host 送来的：句子前面标来源（草图 09）
  ///
  /// In en, this message translates to:
  /// **'From {who}'**
  String chatListFrom(String who);

  /// 聊天记录里东家选了「排到后面」的一句：它用的工具（Claude Code）没有排到后面的键，rApp 替它排着，等这一轮做完（空着）再送进去（圆桌规格 §9）
  ///
  /// In en, this message translates to:
  /// **'Queued · goes in when this turn is done'**
  String get chatHeld;

  /// 排着的那一句旁边的按钮：撤回，不送了，字放回输入框
  ///
  /// In en, this message translates to:
  /// **'Take back'**
  String get chatUnsay;

  /// 排着的一句没送：Host 那台设备的 rApp 重启了，排着的作废，不悄悄送
  ///
  /// In en, this message translates to:
  /// **'Not sent · the device restarted, so the queued line was dropped'**
  String get chatHeldRestarted;

  /// 排着的一句没送：Host 换了终端（重新上岗等），排着的作废，不送进新终端
  ///
  /// In en, this message translates to:
  /// **'Not sent · the Host moved to another terminal, so the queued line was dropped'**
  String get chatHeldMoved;

  /// 排着的一句没送：等了 4 小时这一轮还没做完，丢掉了
  ///
  /// In en, this message translates to:
  /// **'Not sent · waited 4 hours and this turn still wasn\'t done'**
  String get chatHeldExpired;

  /// 排着的一句被东家撤回了
  ///
  /// In en, this message translates to:
  /// **'Taken back · not sent'**
  String get chatHeldCancelled;

  /// 点了「撤」没成功：这一句可能刚好送进去了，或者那台设备连不上、版本太旧
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t take it back · it may have gone in already'**
  String get chatUnsayFailed;

  /// 圆桌顶栏：有几位 Host 入座且在线（草图 03「5 位在」）
  ///
  /// In en, this message translates to:
  /// **'{n} here'**
  String rtHere(int n);

  /// 圆桌顶栏：入座的 Host 里有几位离线（草图 03「1 位离线」），没有离线的不出
  ///
  /// In en, this message translates to:
  /// **'{n} offline'**
  String rtAway(int n);

  /// 长按圆桌上的座位（头像以外）、窄窗口或手机聊天列表的一行，菜单里的一项：把这位 Host 设为上位；已是上位的打勾。上位见规格 §2 名字表
  ///
  /// In en, this message translates to:
  /// **'Seat of honor'**
  String get chatSetHonor;

  /// 设为上位没成：为什么
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t make it the seat of honor: {why}'**
  String chatHonorNot(String why);

  /// 圆桌顶栏设置菜单、全局设置里的一项：上位在东家哪只手边（规格 §5.1，默认左手）；side 是 rtLeftHand 或 rtRightHand
  ///
  /// In en, this message translates to:
  /// **'Seat of honor: {side}'**
  String rtHonorSide(String side);

  /// 上位在东家左手边（屏幕左边）
  ///
  /// In en, this message translates to:
  /// **'on your left'**
  String get rtLeftHand;

  /// 上位在东家右手边（屏幕右边），圆桌左右镜像
  ///
  /// In en, this message translates to:
  /// **'on your right'**
  String get rtRightHand;

  /// 圆桌顶栏右边设置按钮的提示字
  ///
  /// In en, this message translates to:
  /// **'Round table settings'**
  String get rtSettings;

  /// 圆桌顶栏按钮（有座位被手动拖过时才有）：把大家按现在的远近和左右排回圈上，座位先后跟着改，清掉手动位置
  ///
  /// In en, this message translates to:
  /// **'Tidy up'**
  String get rtTidy;

  /// 排整齐按钮的提示字
  ///
  /// In en, this message translates to:
  /// **'Put everyone back in the ring, nearest place first. The seat order changes to match'**
  String get rtTidyTip;

  /// 排整齐以后顶栏短暂出现几秒：回到排之前的位置和座位先后
  ///
  /// In en, this message translates to:
  /// **'Undo'**
  String get rtUndo;

  /// 排整齐（或撤销）没成：为什么
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t tidy up: {why}'**
  String rtTidyNot(String why);

  /// 职责标签的开头：项目经理。后面用 · 接它管的项目名（「PM · rApp · wiz」）。中英日都写 PM
  ///
  /// In en, this message translates to:
  /// **'PM'**
  String get chatRolePmShort;

  /// 从后排拖进已满的第一圈、和那里最近的一位换座位，没换成：为什么
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t swap seats: {why}'**
  String rtSwapNot(String why);

  /// 圆桌上一位 Host 的设备，这台设备从来没连过（座位表是别的设备排的）：说不了话、看不了记录，要先连上
  ///
  /// In en, this message translates to:
  /// **'This device has never connected to {device}. Connect it to talk'**
  String chatWhyNotLinked(String device);

  /// rt-reach（峻哥 12-26）：手机或平板自己连不上这位 Host 的电脑。座位变灰；聊天列表这一行、圆桌座位下面、聊天页输入框的提示都写这句。不写「离线」：它可能好好的，别的连上它的设备照样能和它说话
  ///
  /// In en, this message translates to:
  /// **'This device isn\'t connected to it'**
  String get chatNotReached;

  /// rt-reach：点开一位灰色（本机连不上）的 Host 的聊天页时，顶上的提示；在圆桌上按住它的头像说话时也说这句
  ///
  /// In en, this message translates to:
  /// **'This device isn\'t connected to it, so you can\'t talk to it here'**
  String get chatNotReachedHere;

  /// 全局设置里的下拉框：圆桌第一圈坐几位（含上位），其余按入职先后坐后排
  ///
  /// In en, this message translates to:
  /// **'First ring: {n} seats'**
  String rtFirstIs(int n);

  /// 第一圈坐几位的下拉选项
  ///
  /// In en, this message translates to:
  /// **'{n} seats'**
  String rtFirstSeats(int n);

  /// 改第一圈坐几位没改成：为什么
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t change the first ring: {why}'**
  String rtFirstNot(String why);

  /// 在圆桌上点两位 Host 之间的线，卡片还在取他们说的话
  ///
  /// In en, this message translates to:
  /// **'Looking…'**
  String get rtLineLoading;

  /// 点线弹出的卡片：这两位之间还没有说过话
  ///
  /// In en, this message translates to:
  /// **'Nothing between them yet'**
  String get rtLineNone;

  /// 点线弹出的卡片：这台设备问不到聊天记录
  ///
  /// In en, this message translates to:
  /// **'Can\'t be looked up from here'**
  String get rtLineNowhere;

  /// 点线弹出的卡片上的按钮：打开大群，只显示这两位之间说的
  ///
  /// In en, this message translates to:
  /// **'See all'**
  String get rtLineAll;

  /// 点线弹出的卡片：没取到这两位说的话，为什么
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t get it: {why}'**
  String rtLineFailed(String why);

  /// 点线弹出的卡片上，名字和那句话之间的冒号（中文、日文用全角）
  ///
  /// In en, this message translates to:
  /// **': '**
  String get rtLineColon;

  /// 角色圆桌（手机、平板）点座位开的聊天：它在等你，但这个问题没有按钮可按，这里也不让打字答
  ///
  /// In en, this message translates to:
  /// **'Can\'t answer this here. Answer it in its chat.'**
  String get charTableAnswerElsewhere;

  /// 角色圆桌点座位开的聊天：它在等重新登录（auth），只能东家自己在它的终端里登
  ///
  /// In en, this message translates to:
  /// **'It needs to sign in again, in its terminal.'**
  String get charTableSignInThere;

  /// 角色圆桌点座位开的聊天：命令没读全，答复卡上只有「不要」，这一行说明这里只能拒绝
  ///
  /// In en, this message translates to:
  /// **'The command didn\'t come through in full, so here you can only refuse it.'**
  String get charTableRefuseOnly;

  /// 「圆桌骑士」：手机、平板上角色圆桌这一页的标题和入口；电脑上「需要你」里「圆桌画布」上面那一项，点了打开圆桌自己的窗口（rt-mac-pack 规格 §4）
  ///
  /// In en, this message translates to:
  /// **'Round table knights'**
  String get charTable;

  /// 角色圆桌标题旁的小字：角色的图是从哪台电脑拿来的
  ///
  /// In en, this message translates to:
  /// **'Characters from {device}'**
  String charTableFrom(String device);

  /// 角色圆桌的网页一再崩掉时整页换成这一句，点了重开
  ///
  /// In en, this message translates to:
  /// **'This page ran into a problem. Tap to open it again.'**
  String get charTableFailed;

  /// 角色圆桌头一次打开、网页还没画出来时，替身桌子上的一句（「正在摆桌子…」）
  ///
  /// In en, this message translates to:
  /// **'Setting the table…'**
  String get charTableLaying;

  /// 电脑上点「圆桌骑士」，这台的 rApp 里没有圆桌的窗口（自己编的版本没带上），自己的电脑上也没装（rt-mac-pack 规格 §4）
  ///
  /// In en, this message translates to:
  /// **'This rApp doesn\'t include Round table knights. Install the latest rApp to get it'**
  String get charTableMissing;

  /// 电脑上点「圆桌骑士」，圆桌的窗口找到了但打不开；why 是系统给的原因
  ///
  /// In en, this message translates to:
  /// **'Round table knights didn\'t open: {why}'**
  String charTableOpenFailed(String why);

  /// 电脑上点「圆桌骑士」时开着的不是 rApp 带的那份（升级前的旧版，或自己另装的）：问要不要换（rt-update）
  ///
  /// In en, this message translates to:
  /// **'Another Round table knights is open'**
  String get charTableOtherTitle;

  /// 同上，两边的版本都看得出来时的正文；old 是开着的那份的版本，now 是 rApp 带的
  ///
  /// In en, this message translates to:
  /// **'The open one is version {old}. rApp includes version {now}. To switch, the open one closes first, and anything you haven\'t sent in it is lost.'**
  String charTableOldBody(String old, String now);

  /// 同上，看不出版本（或版本一样、只是另一份）时的正文
  ///
  /// In en, this message translates to:
  /// **'The open one isn\'t the one rApp includes, so it doesn\'t update with rApp. To switch, the open one closes first, and anything you haven\'t sent in it is lost.'**
  String get charTableOtherBody;

  /// 上面那个问话的按钮：不换，把开着的那份带到前面
  ///
  /// In en, this message translates to:
  /// **'Keep using it'**
  String get charTableKeepOpen;

  /// 上面那个问话的按钮：关掉开着的那份，打开 rApp 带的
  ///
  /// In en, this message translates to:
  /// **'Close it and switch'**
  String get charTableSwitch;

  /// rApp 启动（比如升级后重开）时发现开着的圆桌骑士不是 rApp 带的那份，底下一行字，旁边有「换成新的」
  ///
  /// In en, this message translates to:
  /// **'The open Round table knights isn\'t the one rApp includes'**
  String get charTableOtherLine;

  /// 上面那行字旁边的按钮，点了出那个问话
  ///
  /// In en, this message translates to:
  /// **'Switch'**
  String get charTableSwitchShort;

  /// 点了「关掉，换成新的」，开着的那份 5 秒内没关掉
  ///
  /// In en, this message translates to:
  /// **'The open Round table knights didn\'t close. Close its window, then open Round table knights again'**
  String get charTableNotClosed;

  /// 圆桌电视（rt 桥 tv）：手机没接中心服务
  ///
  /// In en, this message translates to:
  /// **'There\'s no center service, so the TV can\'t be used'**
  String get rtTvNoCenter;

  /// 圆桌电视：读写中心服务的 tv 文档失败
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the center service. Try again in a moment'**
  String get rtTvUnreachable;

  /// 圆桌电视：点的台已经被删了
  ///
  /// In en, this message translates to:
  /// **'There\'s no channel called {name}'**
  String rtTvNoChannel(String name);

  /// 圆桌电视：写的时候中心服务里的文档一直在变（两次都撞上）
  ///
  /// In en, this message translates to:
  /// **'Someone else kept switching the TV. Try again'**
  String get rtTvKeepsChanging;

  /// Host 出声（rt 桥 speak）：设置里没填大模型网关
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway isn\'t set up. Fill in its address and key in rApp\'s settings'**
  String get rtSpeakNoGateway;

  /// Host 出声：接入点是 https（照 rapp speak 这一版不连 https）
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway\'s address is https. Host voices only use http for now; a gateway shared through rApp is http'**
  String get rtSpeakHttps;

  /// Host 出声：连不上网关；addr 是主机:端口
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the LLM gateway ({addr})'**
  String rtSpeakUnreachable(String addr);

  /// Host 出声：网关回 401
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway doesn\'t accept this key'**
  String get rtSpeakAuth;

  /// Host 出声：网关里没配合成模型
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway has no tts-lite'**
  String get rtSpeakNoTts;

  /// Host 出声：等第一块声音超时
  ///
  /// In en, this message translates to:
  /// **'No sound for {seconds} seconds. Gave up'**
  String rtSpeakNoSound(int seconds);

  /// Host 出声：说到一半卡住
  ///
  /// In en, this message translates to:
  /// **'No new sound for {seconds} seconds. Gave up'**
  String rtSpeakStalled(int seconds);

  /// Host 出声：一句太久
  ///
  /// In en, this message translates to:
  /// **'Still not done after {seconds} seconds. Gave up'**
  String rtSpeakTooLong(int seconds);

  /// Host 出声：回的不是 WAV（16 位单声道）
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway didn\'t send WAV sound'**
  String get rtSpeakBadAudio;

  /// Host 出声：只有文件头没有声音
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway sent no sound'**
  String get rtSpeakEmpty;

  /// Host 出声：回答断在半中间
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway\'s answer was cut off'**
  String get rtSpeakCut;

  /// Host 出声：网关回了别的 HTTP 码（含转向，不跟）
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway answered HTTP {status}'**
  String rtSpeakStatus(int status);

  /// Host 出声：网关自己的错，message 是网关的话（已去掉 key）
  ///
  /// In en, this message translates to:
  /// **'The LLM gateway says: {message}'**
  String rtSpeakGatewaySays(String message);

  /// Host 出声：合成服务回了 E- 码但没带话
  ///
  /// In en, this message translates to:
  /// **'The speech service didn\'t say it ({code})'**
  String rtSpeakServiceFailed(String code);

  /// Host 出声：这一句被停了（网页点了停，或页面走了）
  ///
  /// In en, this message translates to:
  /// **'Stopped'**
  String get rtSpeakStopped;

  /// 入职定制：那台电脑没有接中心服务
  ///
  /// In en, this message translates to:
  /// **'Onboarding is kept in the center service, and that computer isn\'t connected to one'**
  String get rtOnboardNoCenter;

  /// 入职定制：中心服务连不上，什么也没做
  ///
  /// In en, this message translates to:
  /// **'Can\'t reach the center service. Nothing was written or sent. Try again in a moment'**
  String get rtOnboardCenterDown;

  /// 入职定制：再来三个之前没发起过入职
  ///
  /// In en, this message translates to:
  /// **'Onboarding hasn\'t been started for this Host yet'**
  String get rtOnboardNoTask;

  /// 入职定制：再来三个的那一半不在任务单里
  ///
  /// In en, this message translates to:
  /// **'This onboarding didn\'t ask for that'**
  String get rtOnboardNotWanted;

  /// 入职定制：长相挑定后不能再来三个
  ///
  /// In en, this message translates to:
  /// **'The face is already picked, so you can\'t ask for three more'**
  String get rtOnboardFacePicked;

  /// 入职定制：声音挑定后，东家没说再来三个
  ///
  /// In en, this message translates to:
  /// **'The voice is already picked. Ask for three more voices first'**
  String get rtOnboardVoicePicked;

  /// 入职定制：挑之前那位还没有卡
  ///
  /// In en, this message translates to:
  /// **'This Host doesn\'t have an identity card yet'**
  String get rtOnboardNoCard;

  /// 入职定制：手机要交给一台电脑做，可一台在线的都没有
  ///
  /// In en, this message translates to:
  /// **'No computer is online to do this'**
  String get rtOnboardNoComputer;

  /// 入职定制：没认出来的失败，code 是服务回的码
  ///
  /// In en, this message translates to:
  /// **'Didn\'t work: {code}'**
  String rtOnboardFailed(String code);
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
