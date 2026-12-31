// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'chat_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class ChatL10nZh extends ChatL10n {
  ChatL10nZh([String locale = 'zh']) : super(locale);

  @override
  String get metricNotLinked => '还没接入';

  @override
  String get metricJustNow => '刚才';

  @override
  String metricMinutesAgo(int n) {
    return '$n 分钟前';
  }

  @override
  String metricHoursAgo(int n) {
    return '$n 小时前';
  }

  @override
  String metricDaysAgo(int n) {
    return '$n 天前';
  }

  @override
  String metricLeft(String abbr, int value) {
    return '$abbr 还剩 $value';
  }

  @override
  String get chatTitle => '聊天';

  @override
  String get chatStatusNeedsYou => '等你';

  @override
  String get chatStatusNews => '有话说';

  @override
  String get chatStatusWorking => '在干活';

  @override
  String get chatStatusIdle => '空着';

  @override
  String get chatStatusOffline => '离线';

  @override
  String get chatNoHosts => '还没有在岗的 Host';

  @override
  String chatListFailed(String why) {
    return '取不到列表：$why';
  }

  @override
  String chatEarlierNotes(int n) {
    return '记在手机上的（$n）›';
  }

  @override
  String get chatGoTerminal => '进终端 ›';

  @override
  String chatTermNotFound(String name) {
    return '找不到 $name 的终端。';
  }

  @override
  String get chatTryAgain => '再试一次';

  @override
  String get chatOfflineSeen => '离线 · 上次看到的';

  @override
  String get chatOldDevice => '那台设备的 rApp 是旧版：这几轮可能不是最近的';

  @override
  String chatLogFailed(String why) {
    return '取不到聊天记录：$why';
  }

  @override
  String get chatNoHistory => '还没有说过话';

  @override
  String get chatNewConvo => '新对话';

  @override
  String get chatShowAll => '看全文';

  @override
  String get chatShowLess => '收起';

  @override
  String get chatProcess => '过程 ›';

  @override
  String chatFrom(String who) {
    return '（来自 $who）';
  }

  @override
  String get chatFromAuto => '（巡检）';

  @override
  String get chatFromOwn => '（它自己）';

  @override
  String get chatTypedInTerm => '（在终端里敲的）';

  @override
  String get chatHold => '按住说话';

  @override
  String get chatInputHint => '打字…';

  @override
  String get chatSay => '说';

  @override
  String get chatSayNow => '现在说';

  @override
  String get chatQueue => '排到后面';

  @override
  String get chatStop => '停';

  @override
  String chatStopNot(String why) {
    return '没停：$why';
  }

  @override
  String get chatWhyNotWorking => '它现在没在干活';

  @override
  String get chatWhyNoStop => '它的程序没有 rApp 认得的停法';

  @override
  String chatAnswering(String ask) {
    return '你在回答：$ask';
  }

  @override
  String get chatSentNow => '送进去了';

  @override
  String get chatSentStep => '送进去了 · 它这一步做完就读到';

  @override
  String get chatSentRound => '送进去了 · 它这一轮做完才读到';

  @override
  String get chatSentTyping => '送进去了 · 等终端里没人打字就送';

  @override
  String get chatRead => '它读到了';

  @override
  String chatNotSent(String why) {
    return '没送到 · $why';
  }

  @override
  String get chatUnsure => '不确定 · 送了，还没回音';

  @override
  String get chatWaitFree => '等它空了再送';

  @override
  String get chatWaitingFree => '等它空了再送…';

  @override
  String get chatCancel => '取消';

  @override
  String get chatWhyWorking => '它在忙，现在收不下';

  @override
  String get chatWhyBlocked => '它在等你回答';

  @override
  String get chatWhyTyped => '有人正在它的终端里打字';

  @override
  String get chatWhyBusy => '它的状态刚变了，再送一次';

  @override
  String get chatWhyNoHost => '那边没有在岗的 Host';

  @override
  String get chatWhyStarting => 'Host 刚启动，过一会再送';

  @override
  String get chatWhyDown => 'Host 的程序没在跑';

  @override
  String get chatWhyTooLong => '太长了';

  @override
  String get chatWhyEmpty => '没有字';

  @override
  String get chatWhyQueueFull => '排着的话已经太多了';

  @override
  String chatWhyOffline(String device) {
    return '连不上 $device';
  }

  @override
  String get chatWhyOld => '那台设备的 rApp 太旧，还不能这样做';

  @override
  String chatWhyOther(String code) {
    return '出了点问题（$code）';
  }

  @override
  String get chatRoleGardener => '畅想家';

  @override
  String chatUnseen(int n) {
    return '$n 句没看过';
  }

  @override
  String get rtTitle => '圆桌画布';

  @override
  String rtSummaryNeeds(int n) {
    return '$n 件等你';
  }

  @override
  String rtSummaryNews(int n) {
    return '$n 位有话说';
  }

  @override
  String rtSummaryJoin(String a, String b) {
    return '$a · $b';
  }

  @override
  String get rtAllQuiet => '都没事';

  @override
  String get rtYou => '你';

  @override
  String get rtHonor => '上位';

  @override
  String get rtLead => '接话';

  @override
  String rtOfflineSince(String ago) {
    return '离线 · $ago';
  }

  @override
  String get rtSeeAll => '看全文';

  @override
  String get rtOpenChat => '打开聊天';

  @override
  String rtTalkTo(String name) {
    return '正在对 $name 说：';
  }

  @override
  String get rtHoldHint => '松手发送 · 滑开取消';

  @override
  String get rtNoVoice => '这台设备没开按住说话';

  @override
  String get rtVoiceFailed => '没能开始听';

  @override
  String get rtTalkInterrupted => '按住被打断了，没发。刚才的话在下面的输入框里';

  @override
  String get rtTalkSlidOff => '松手时不在头像上，没发';

  @override
  String get rtHeardNothing => '没听到话，没发';

  @override
  String get rtTalkDropped => '按住时离开了圆桌，刚才的话没发';

  @override
  String get rtTalkUnsure => '不确定送到没有。话在下面的输入框里，没回音就再说一次';

  @override
  String get rtAnswerFirst => '它在等你回答，先回答它问的那件事';

  @override
  String get rtChatNotReady => '聊天记录页还没接上';

  @override
  String get rtDraftLabel => '你说的';

  @override
  String get rtNoSource => '这台设备找不到各位 Host';

  @override
  String rtLoadFailed(String why) {
    return '取不到圆桌：$why';
  }

  @override
  String get rtLoading => '正在找各位 Host…';

  @override
  String get rtNoHosts => '还没有 Host 入座';

  @override
  String get rtClose => '关闭';

  @override
  String get chatAnswerHint => '说一句，或写要怎么改…';

  @override
  String get chatAnswerNot => '没送到 · 它可能已经不在等这一问了，进终端看看';

  @override
  String chatWaitsFor(String name) {
    return '$name 等你';
  }

  @override
  String get everyoneTitle => '大群';

  @override
  String everyoneOnDuty(int n) {
    return '$n 位在岗 · 一句只送一位';
  }

  @override
  String everyoneTakesIt(String name) {
    return '没点名 · $name 接话';
  }

  @override
  String get everyoneInCharge => '负责';

  @override
  String everyoneSaidTo(String from, String to) {
    return '$from 对 $to';
  }

  @override
  String get everyoneNote => '建议';

  @override
  String everyoneWaits(String name) {
    return '$name 等你';
  }

  @override
  String everyoneAnswering(String name, String ask) {
    return '你在回答 $name：$ask';
  }

  @override
  String everyoneOffline(String name, String device) {
    return '看不到 $name：$device 连不上';
  }

  @override
  String get everyoneNoNotes => '没有中心服务，这里没有建议';

  @override
  String everyoneUnknownName(String name) {
    return '没有叫 $name 的 Host';
  }

  @override
  String get everyoneNoLead => '还没有接话的人。用 @ 点一位';

  @override
  String everyonePair(String a, String b) {
    return '只看 $a 和 $b 之间说的';
  }

  @override
  String get chatBusyTitle => 'Host 在干活时发的话';

  @override
  String chatBusyIs(String choice) {
    return 'Host 在干活时发的话：$choice';
  }

  @override
  String get chatBusyNote => '长按「说」能换另一种。';

  @override
  String get chatYou => '你';

  @override
  String get chatCloseToTable => '收起聊天记录，回到圆桌';

  @override
  String get chatAskNo => '不要';

  @override
  String get chatAskYes => '好';

  @override
  String chatListFrom(String who) {
    return '来自 $who';
  }

  @override
  String get chatHeld => '排着，这一轮完了送';

  @override
  String get chatUnsay => '撤';

  @override
  String get chatHeldRestarted => '没送 · 设备重启了，排着的这句作废了';

  @override
  String get chatHeldMoved => '没送 · Host 换了终端，排着的这句作废了';

  @override
  String get chatHeldExpired => '没送 · 排了 4 小时，这一轮还没完';

  @override
  String get chatHeldCancelled => '撤回了，没送';

  @override
  String get chatUnsayFailed => '没撤成 · 它可能已经送进去了';

  @override
  String rtHere(int n) {
    return '$n 位在';
  }

  @override
  String rtAway(int n) {
    return '$n 位离线';
  }

  @override
  String get chatSetHonor => '设为上位';

  @override
  String chatHonorNot(String why) {
    return '没设成上位：$why';
  }

  @override
  String rtHonorSide(String side) {
    return '上位在：$side';
  }

  @override
  String get rtLeftHand => '左手';

  @override
  String get rtRightHand => '右手';

  @override
  String get rtSettings => '圆桌设置';

  @override
  String get rtTidy => '排整齐';

  @override
  String get rtTidyTip => '按现在的远近和左右，把大家排回圈上，座位先后跟着变';

  @override
  String get rtUndo => '撤销';

  @override
  String rtTidyNot(String why) {
    return '没排成：$why';
  }

  @override
  String get chatRolePmShort => 'PM';

  @override
  String rtSwapNot(String why) {
    return '没换成座位：$why';
  }

  @override
  String chatWhyNotLinked(String device) {
    return '这台设备没连过 $device，连上才能说话';
  }

  @override
  String get chatNotReached => '本机没连上它';

  @override
  String get chatNotReachedHere => '本机没连上它，这里不能和它说话';

  @override
  String rtFirstIs(int n) {
    return '第一圈坐 $n 位';
  }

  @override
  String rtFirstSeats(int n) {
    return '$n 位';
  }

  @override
  String rtFirstNot(String why) {
    return '第一圈没改成：$why';
  }

  @override
  String get rtLineLoading => '在看他们说了什么…';

  @override
  String get rtLineNone => '他们之间还没有记录';

  @override
  String get rtLineNowhere => '这里查不到';

  @override
  String get rtLineAll => '看全部';

  @override
  String rtLineFailed(String why) {
    return '没取到：$why';
  }

  @override
  String get rtLineColon => '：';

  @override
  String get charTableAnswerElsewhere => '在这里答不了，请在它的聊天里答。';

  @override
  String get charTableSignInThere => '它要重新登录，请在它的终端里登。';

  @override
  String get charTableRefuseOnly => '命令没读全，这里只能拒绝。';

  @override
  String get charTable => '圆桌骑士';

  @override
  String charTableFrom(String device) {
    return '角色来自 $device';
  }

  @override
  String get charTableFailed => '这一页出了问题，点这里再开一次。';

  @override
  String get charTableLaying => '正在摆桌子…';

  @override
  String get charTableMissing => '这个 rApp 里没有圆桌骑士，装上最新版的 rApp 就有了';

  @override
  String charTableOpenFailed(String why) {
    return '圆桌骑士没打开：$why';
  }

  @override
  String get charTableOtherTitle => '开着的圆桌骑士是另一份';

  @override
  String charTableOldBody(String old, String now) {
    return '开着的是 $old 版，rApp 带的是 $now 版。换成新的要先关掉开着的那个，里面没发出去的字会丢。';
  }

  @override
  String get charTableOtherBody => '开着的不是 rApp 带的那份，它不跟着 rApp 升级。换成 rApp 带的要先关掉开着的那个，里面没发出去的字会丢。';

  @override
  String get charTableKeepOpen => '先用开着的';

  @override
  String get charTableSwitch => '关掉，换成新的';

  @override
  String get charTableOtherLine => '开着的圆桌骑士不是 rApp 带的那份';

  @override
  String get charTableSwitchShort => '换成新的';

  @override
  String get charTableNotClosed => '开着的圆桌骑士没关掉。先关掉它的窗口，再打开圆桌骑士';

  @override
  String get rtTvNoCenter => '没有中心服务，电视用不了';

  @override
  String get rtTvUnreachable => '连不上中心服务，过一会儿再试';

  @override
  String rtTvNoChannel(String name) {
    return '没有叫 $name 的台';
  }

  @override
  String get rtTvKeepsChanging => '电视一直在被别人切，没切成，再试一次';

  @override
  String get rtSpeakNoGateway => '还没填大模型网关的接入点。在 rApp 的设置里填上地址和 key';

  @override
  String get rtSpeakHttps => '大模型网关的接入点是 https 的。出声这一版只连 http，经 rApp 分享来的网关就是 http';

  @override
  String rtSpeakUnreachable(String addr) {
    return '连不上大模型网关（$addr）';
  }

  @override
  String get rtSpeakAuth => '大模型网关不认这把 key';

  @override
  String get rtSpeakNoTts => '大模型网关里没有配 tts-lite';

  @override
  String rtSpeakNoSound(int seconds) {
    return '$seconds 秒没有声音，放弃了';
  }

  @override
  String rtSpeakStalled(int seconds) {
    return '$seconds 秒没有新的声音，放弃了';
  }

  @override
  String rtSpeakTooLong(int seconds) {
    return '$seconds 秒还没说完，放弃了';
  }

  @override
  String get rtSpeakBadAudio => '大模型网关回的不是 WAV 声音';

  @override
  String get rtSpeakEmpty => '大模型网关回了空的声音';

  @override
  String get rtSpeakCut => '大模型网关的回答断在半中间';

  @override
  String rtSpeakStatus(int status) {
    return '大模型网关回了 HTTP $status';
  }

  @override
  String rtSpeakGatewaySays(String message) {
    return '大模型网关说：$message';
  }

  @override
  String rtSpeakServiceFailed(String code) {
    return '合成服务没有说成（$code）';
  }

  @override
  String get rtSpeakStopped => '停了';

  @override
  String get rtOnboardNoCenter => '没做 · 那台电脑没有接中心服务：入职记录放在中心服务里';

  @override
  String get rtOnboardCenterDown => '中心服务连不上，什么也没写、什么也没送；过一会再来';

  @override
  String get rtOnboardNoTask => '还没有给这位发过入职任务单';

  @override
  String get rtOnboardNotWanted => '这次入职没要这一项';

  @override
  String get rtOnboardFacePicked => '长相已经挑定了，不能再来三个';

  @override
  String get rtOnboardVoicePicked => '声音已经定了，要先说再来三个';

  @override
  String get rtOnboardNoCard => '这位还没有身份卡';

  @override
  String get rtOnboardNoComputer => '没有在线的电脑能做这件事';

  @override
  String rtOnboardFailed(String code) {
    return '没做成：$code';
  }
}
