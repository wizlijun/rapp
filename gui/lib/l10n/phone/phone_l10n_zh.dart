// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'phone_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class PhoneL10nZh extends PhoneL10n {
  PhoneL10nZh([String locale = 'zh']) : super(locale);

  @override
  String get canvasLookLight => '浅色';

  @override
  String get canvasLookDark => '深色';

  @override
  String get canvasLookTitle => '外观';

  @override
  String canvasEmptyTitle(String name) {
    return '$name 还没有画布';
  }

  @override
  String get canvasEmptyAbout => '画布把 Host 和你做完的事排成时间线和看板，点一张卡片就能看到当时的汇报。';

  @override
  String canvasEmptyOnPhone(String name) {
    return '手机上建不了。在一台有 $name 仓库的电脑上，进到仓库里运行：';
  }

  @override
  String canvasEmptyOnComputer(String name) {
    return '在 $name 的仓库里打开终端，运行：';
  }

  @override
  String get canvasEmptyAfter => '建好以后，这里会自动显示。';

  @override
  String canvasNoRepoTitle(String name) {
    return '找不到 $name 的仓库';
  }

  @override
  String get canvasNoRepoRun => '在有这个仓库的电脑上，进到仓库里运行：';

  @override
  String get canvasNoRepoAfter => '运行以后，这里会自动显示。';

  @override
  String get canvasOfflineBody => '画布的文件在它上面。它上线以后，这里会自动显示。';

  @override
  String get canvasExamplesLead => '先看看示例：';

  @override
  String get canvasExampleDelete => '删除';

  @override
  String get canvasExampleMark => '示例';

  @override
  String get canvasExampleBoardName => '项目看板';

  @override
  String get canvasExampleBoardAbout => '待办、在做、做完三列，每张卡片是一件事';

  @override
  String get canvasExampleDevicesName => '设备和终端';

  @override
  String get canvasExampleDevicesAbout => '这个项目用到哪些设备和终端，它们怎么连';

  @override
  String get canvasExampleWeekName => '本周计划';

  @override
  String get canvasExampleWeekAbout => '一条时间线排这周的事，旁边贴几张便签';

  @override
  String get canvasExampleNote => '**这是示例**\n不是你项目里的数据，只在这台设备上看得到。不想要了，回到列表点「删除」。';

  @override
  String get canvasLaneTodo => '待办';

  @override
  String get canvasLaneDoing => '在做';

  @override
  String get canvasLaneDone => '做完';

  @override
  String get canvasExampleYou => '你';

  @override
  String get canvasExampleCardGuide => '写画布的使用说明';

  @override
  String get canvasExampleCardPhone => '手机上试一遍';

  @override
  String get canvasExampleCardEntry => '项目里加画布入口';

  @override
  String get canvasExampleCardLogin => '修登录超时';

  @override
  String get canvasExampleCardGoals => '定本周目标';

  @override
  String get canvasExampleCardTests => '跑完全量测试';

  @override
  String get canvasExampleCardMerge => '合进 main';

  @override
  String get canvasExampleThisProject => '这个项目';

  @override
  String canvasExampleThisComputer(String name) {
    return '**这台电脑**\n$name 的仓库在这里';
  }

  @override
  String get canvasExampleTermCode => '**终端 · Claude Code**\n写代码';

  @override
  String get canvasExampleTermTest => '**终端 · 跑测试**\n测试和门禁';

  @override
  String get canvasExampleCenter => '**中心服务**\n收 Host 推来的记录';

  @override
  String get canvasExamplePhone => '**手机**\n看画布，点卡片进终端';

  @override
  String get canvasExampleOtherComputer => '**另一台电脑**\n跑别的系统的门禁';

  @override
  String get canvasExampleEdgeOpens => '开';

  @override
  String get canvasExampleEdgeSends => '推记录';

  @override
  String get canvasExampleEdgeGets => '取记录';

  @override
  String get canvasExampleEdgeEnters => '点进终端';

  @override
  String get canvasExampleEdgeSameRepo => '同一个仓库';

  @override
  String get canvasExampleWeekEntry => '画布入口做完';

  @override
  String get canvasExampleWeekDevices => '真机验收';

  @override
  String get canvasExampleWeekRelease => '发版';

  @override
  String get canvasExampleWeekReview => '周结';

  @override
  String get canvasExampleNoteRemember => '**别忘了**\n周四发版前把全量测试跑完';

  @override
  String get canvasExampleNoteAsk => '**要问的**\n示例画布要不要多几个？';

  @override
  String get canvasExampleNoteNext => '**下周**\nWindows 上也能看画布';

  @override
  String canvasExampleTitle(String name) {
    return '$name（示例）';
  }

  @override
  String canvasExampleStrip(String project) {
    return '示例：不是 $project 的数据，只在这台设备上';
  }

  @override
  String get canvasBackToExamples => '回到示例列表';

  @override
  String canvasFrames(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 个图',
    );
    return '$_temp0';
  }

  @override
  String canvasReadyLatest(String frames, String time) {
    return '$frames · 最新 $time';
  }

  @override
  String get canvasInOwnWindow => '在独立窗口里';

  @override
  String get canvasWord => '画布';

  @override
  String get canvasNoneYet => '还没有';

  @override
  String get canvasNoneHint => '点开看怎么建';

  @override
  String get canvasNoRepoShort => '找不到仓库';

  @override
  String get canvasRepoDeviceOffline => '有仓库的设备不在线';

  @override
  String canvasDeviceOffline(String name) {
    return '$name 不在线';
  }

  @override
  String canvasStaleSince(String away, String time) {
    return '$away，这是 $time 的样子';
  }

  @override
  String canvasFromDevice(String project, String device) {
    return '$project 的画布 · 画面来自 $device';
  }

  @override
  String get canvasCenterOld => '中心服务要升级，画布上才有卡片';

  @override
  String get canvasPlaceNoRepo => '没放成：找不到这个项目的仓库';

  @override
  String canvasPlaceFailed(String why) {
    return '没放成：$why';
  }

  @override
  String canvasPlaceOldApp(String device) {
    return '没放成：$device 上的 rApp 版本旧';
  }

  @override
  String get canvasPlaceNotWritten => '没放成：画布文件没改成';

  @override
  String get canvasFileTooBig => '这张画布的文件太大，打不开';

  @override
  String get canvasCantConnect => '现在连不上';

  @override
  String get canvasSyncData => '画布的数据';

  @override
  String get canvasRuntimeAgain => '装好以后，关掉画布再开一次。';

  @override
  String get canvasNoWebView2 => '这台电脑缺少 WebView2';

  @override
  String get canvasWebView2About => '画布要用微软的 WebView2 来显示。Windows 11 自带，有的 Windows 10 没有。';

  @override
  String get canvasWebView2Get => '去微软网站下载 ›';

  @override
  String get viewNeedsWebView2 => '图、公式和代码颜色要用微软的 WebView2 才显示，现在是简单版。Windows 11 自带，有的 Windows 10 没有。';

  @override
  String get canvasNoWebKitGtk => '这台电脑缺少 WebKitGTK';

  @override
  String get canvasWebKitGtkAbout => '画布要用 WebKitGTK 来显示。在终端运行：';

  @override
  String get canvasKindDelivery => '交付';

  @override
  String get canvasKindMilestone => '里程碑';

  @override
  String get canvasKindItem => '工作项';

  @override
  String get canvasKindGate => '验收';

  @override
  String get canvasKindDefect => '缺陷';

  @override
  String get canvasKindTestrun => '测试';

  @override
  String get canvasKindAlert => '告警';

  @override
  String get canvasKindDeploy => '部署';

  @override
  String get canvasKindAction => '处置';

  @override
  String get canvasKindMessage => '消息';

  @override
  String get canvasKindRecovery => '恢复';

  @override
  String get canvasKindRisk => '风险';

  @override
  String get canvasKindMetric => '指标';

  @override
  String get canvasStateDone => '完成';

  @override
  String get canvasStateBlocked => '卡住了';

  @override
  String get canvasStatePlanned => '计划中';

  @override
  String get canvasStateHit => '达成';

  @override
  String get canvasStateMissed => '没赶上';

  @override
  String get canvasStateTodo => '待办';

  @override
  String get canvasStateDoing => '进行中';

  @override
  String get canvasStateReview => '评审';

  @override
  String get canvasStatePassed => '通过';

  @override
  String get canvasStateFailed => '没通过';

  @override
  String get canvasStateWaived => '豁免';

  @override
  String get canvasStateOpen => '未解决';

  @override
  String get canvasStateFixed => '已修复';

  @override
  String get canvasStateClosed => '已关闭';

  @override
  String get canvasStateMitigating => '处理中';

  @override
  String get canvasStateOk => '正常';

  @override
  String get canvasStateWarn => '要留意';

  @override
  String get canvasStateBreach => '超标';

  @override
  String canvasFetchOffline(String away) {
    return '$away，取不到这个文件';
  }

  @override
  String get canvasFetchNotFound => '仓库里没有这个文件';

  @override
  String get canvasFetchOutside => '这个文件不在项目里，不能取';

  @override
  String get canvasFetchTooBig => '文件太大，超过 768 KB';

  @override
  String canvasFetchOldApp(String device) {
    return '$device 上的 rApp 版本旧，取不到文件';
  }

  @override
  String get canvasFetchOldAppRepo => '有仓库的设备上的 rApp 版本旧，取不到文件';

  @override
  String get canvasFetchFailed => '没取到这个文件';

  @override
  String get canvasReportClosed => '汇报关了，文件没有打开';

  @override
  String canvasTimeRange(String from, String to) {
    return '$from 到 $to';
  }

  @override
  String get canvasReportTime => '时间';

  @override
  String get canvasReportBy => '谁做的';

  @override
  String get canvasReportBySomeone => '有人';

  @override
  String get canvasReportByProgram => '程序';

  @override
  String get canvasSessionDeviceOffline => '设备不在线';

  @override
  String get canvasSessionOpen => '还开着';

  @override
  String get canvasSessionEnded => '已经结束';

  @override
  String get canvasReportSession => '会话';

  @override
  String get canvasReportCommit => '提交';

  @override
  String get canvasReportPersonal => '个人';

  @override
  String get canvasReportTitle => '这件事的汇报';

  @override
  String get canvasLinkFile => '文件';

  @override
  String get canvasLinkUrl => '网址';

  @override
  String get canvasOpenHere => '打开 ›';

  @override
  String get canvasOpenInReader => '在阅读页打开 ›';

  @override
  String get canvasOpenInBrowser => '在浏览器打开 ›';

  @override
  String get canvasSwitch => '换一张画布';

  @override
  String get canvasBackToOverview => '回到全景';

  @override
  String get canvasMore => '更多';

  @override
  String get canvasAttach => '放回主窗口';

  @override
  String get canvasDetach => '分离成独立窗口';

  @override
  String get canvasPageError => '画布页出错了，关掉再开一次';

  @override
  String get canvasAwayInWindow => '画布在独立窗口里';

  @override
  String get canvasRaise => '切到窗口';

  @override
  String get viewDocBack => '返回';

  @override
  String get viewDocOutline => '大纲';

  @override
  String get viewDocCard => '卡片';

  @override
  String get viewDocAskCard => '生成卡片';

  @override
  String get viewDocOriginal => '原图';

  @override
  String get viewDocShare => '分享';

  @override
  String get viewDocForward => '前进';

  @override
  String get viewDocBrowser => '在浏览器打开';

  @override
  String get viewDocOutside => '用外部程序打开';

  @override
  String get viewDocFit => '适合窗口';

  @override
  String get viewDocLook => '外观';

  @override
  String get viewDocDone => '完成';

  @override
  String get viewDocRefresh => '刷新';

  @override
  String viewLiveUpdated(String time, String device) {
    return '$time 改过 · 在 $device 上';
  }

  @override
  String viewLiveNoNet(String time) {
    return '手机没网，这是 $time 的内容';
  }

  @override
  String viewLiveOffline(String device, String time) {
    return '$device 不在线，这是 $time 的内容';
  }

  @override
  String get viewLiveCatching => '正在更新…';

  @override
  String get viewLiveLate => '还没更新好';

  @override
  String get viewLiveOff => '不再自动更新';

  @override
  String get viewLiveGone => '文件不见了，这是最后看到的内容';

  @override
  String get viewLiveEnded => '那个终端结束了，不再更新';

  @override
  String get viewLiveTooBig => '文件太大，不再自动更新';

  @override
  String viewLiveLogin(String device) {
    return '先登录 $device，才能自动更新';
  }

  @override
  String get viewLiveGit => '这篇有 Git 冲突，要到电脑上处理';

  @override
  String get viewLiveBelowOne => '下面改了 1 处';

  @override
  String viewLiveBelowMany(String n) {
    return '下面改了 $n 处';
  }

  @override
  String get viewLiveAboveOne => '上面改了 1 处';

  @override
  String viewLiveAboveMany(String n) {
    return '上面改了 $n 处';
  }

  @override
  String get viewBesideOffline => '连不上对方';

  @override
  String get viewSessionEnded => '那个会话已经结束';

  @override
  String get viewBesideNoAiTool => '那个会话里没有能写卡片的 AI 工具';

  @override
  String get viewBesideAnswerFirst => '它在等你回答，先去回答';

  @override
  String get viewBesideBadName => '这个文件名没法写进命令';

  @override
  String viewBesideUpgrade(String version) {
    return '对方的 rApp 升级到 $version 才能写卡片';
  }

  @override
  String get viewBesideBusy => '那个会话正忙，等一下再试';

  @override
  String get viewBesideTyped => '那个会话里有人打过字，去那里说吧';

  @override
  String get viewBesideFailed => '没成功，去那个会话看看';

  @override
  String get viewCardAsked => '已经请它写了，写好会出现在这里';

  @override
  String get viewCardNotYet => '还没有写好，可以去那个会话看看';

  @override
  String get viewNotOpened => '没有打开';

  @override
  String get viewNotShared => '没有分享出去';

  @override
  String get viewLinkLeadsOut => '这里打不开这个链接';

  @override
  String get viewLinkNotFetched => '这个文件没有取来';

  @override
  String get viewLinkCannot => '这种文件还不能生成链接';

  @override
  String get viewLinkFailed => '没有生成链接';

  @override
  String get viewLinkTooBig => '这个文件太大了：网页最多 25 MB，图片和视频最多 50 MB';

  @override
  String viewLinkTooBigNamed(String name) {
    return '$name 太大了：网页最多 25 MB，图片和视频最多 50 MB';
  }

  @override
  String get viewLinkOldPeer => '对方的 rApp 要升级才能生成外链';

  @override
  String get viewLinkOldService => '本机的 rApp 服务太旧，重启 rApp 再试';

  @override
  String get viewLinkBadKey => '分享外链的密钥不对，在中心服务设置里改';

  @override
  String get viewLinkNotWorker => '分享外链的服务地址不对，在中心服务设置里改';

  @override
  String get viewLinkNoWorker => '连不上分享外链的服务';

  @override
  String get viewLinkWorkerFailed => '分享外链的服务出错了，等一会再试';

  @override
  String get viewLinkBadSettings => '分享外链的设置不对，在中心服务设置里改';

  @override
  String get viewLinkNotListed => '这个文件不在清单里了，等一下再点';

  @override
  String get viewLinkCopied => '链接已复制';

  @override
  String viewLinkCopiedExpires(int days) {
    String _temp0 = intl.Intl.pluralLogic(
      days,
      locale: localeName,
      other: '$days 天后失效',
    );
    return '链接已复制，$_temp0';
  }

  @override
  String get viewLinkMaking => '正在生成链接…';

  @override
  String get viewShareFile => '分享文件';

  @override
  String get viewShareLink => '分享外链';

  @override
  String viewLeasing(String port) {
    return '正在借 $port…';
  }

  @override
  String viewLoopbackOn(String device) {
    return '这个地址在 $device 上，这里打不开';
  }

  @override
  String get viewLoopback => '这个地址在那台设备上，这里打不开';

  @override
  String viewGotSent(String month, String day, String time) {
    return '这是 $month月$day日 $time 送来的';
  }

  @override
  String viewGotFetched(String month, String day, String time) {
    return '这是 $month月$day日 $time 取的';
  }

  @override
  String get viewRunnable => '这个文件能运行，没有直接打开';

  @override
  String get viewRevealed => '这个格式打不开，已在文件夹里显示，可以另存到别处';

  @override
  String get viewNoApp => '没有能打开它的应用';

  @override
  String get viewVideoPreview => '预览视频';

  @override
  String viewVideoSizeOrig(String size, String orig) {
    return '$size（原视频 $orig）';
  }

  @override
  String get viewNoPlayer => '没有能播放它的应用';

  @override
  String get viewVideoGot => '原视频取到了';

  @override
  String get viewVideoPlay => '播放';

  @override
  String get viewVideoOriginal => '原视频';

  @override
  String get viewOpenThere => '在远端打开';

  @override
  String viewOriginalSize(String name, String size) {
    return '$name 有 $size';
  }

  @override
  String get viewDownloadAnyway => '仍然下载';

  @override
  String get viewGone => '文件已经不在了';

  @override
  String get viewPreviewPicture => '预览图';

  @override
  String viewPreviewPictureOrig(String size) {
    return '预览图 · 原图 $size';
  }

  @override
  String get viewOpening => '正在打开…';

  @override
  String get viewCantOpenFormat => '这个格式打不开';

  @override
  String get viewSaveHint => '另存为文件，再用别的应用打开。';

  @override
  String get viewSaveAs => '另存为文件';

  @override
  String get viewBadPicture => '这张图打不开';

  @override
  String get viewDocChanged => '文档后来改过';

  @override
  String get viewWebDataAsk => '清除网页数据？';

  @override
  String get viewWebDataLogout => '网页里的登录会退出';

  @override
  String get viewWebDataClear => '清除';

  @override
  String get viewWebDataCleared => '网页数据已清除';

  @override
  String get viewWebDataNotCleared => '没有清掉';

  @override
  String get viewWebDataRow => '清除网页数据';

  @override
  String get viewWebDataNoKeep => '这台设备的网页不留登录，关掉浏览器就清掉';

  @override
  String get viewChecked => '已完成';

  @override
  String get viewUnchecked => '未完成';

  @override
  String viewNoPicture(String name) {
    return '缺图：$name';
  }

  @override
  String get replyGone => '它已经不在等这一问了';

  @override
  String get replyGoLook => '没成功，进去看看';

  @override
  String get replyOldRun => '这个会话是升级前开的，进去看看';

  @override
  String get replyNoLink => '连不上 A，没发';

  @override
  String get replyCardFirst => '先点上面卡片的按钮';

  @override
  String get replySent => '已发出';

  @override
  String get replySourceAgent => '它自己写的要点 · 点上面的字看全文';

  @override
  String get replySourceRule => '取自计划原文 · 点上面的字看全文';

  @override
  String get replyDenied => '已拒绝';

  @override
  String get replyAllowed => '已允许';

  @override
  String get replyGoIn => '进去看';

  @override
  String get replyAllow => '允许';

  @override
  String replyAnswered(String n) {
    return '已回复 $n';
  }

  @override
  String get replyRevise => '要改';

  @override
  String get replyApprove => '同意';

  @override
  String get replyApproved => '已同意';

  @override
  String get replySay => '说一句';

  @override
  String get replyGotIt => '知道了';

  @override
  String get replyDenyHint => '拒绝时可以说一句（不填也行）';

  @override
  String get replyBarVoice => '按住说话，回一句';

  @override
  String get replyBarPicture => '按住说话';

  @override
  String get replyAttach => '加附件';

  @override
  String get replyAlwaysAsk => '永远要问';

  @override
  String get replyMaybeCut => '命令可能没显示全，进去看过再答';

  @override
  String get replyEditGoIn => '改文件要进去看过再答';

  @override
  String get replyTrustFolder => '信任这个目录吗？信任后 Claude Code 能读、改、运行这里的文件';

  @override
  String get replyTrustDenyNote => '拒绝的话 Claude Code 会退出';

  @override
  String get replyDenyAllNote => '拒绝的话，这个会话里其他在等的请求也会一起拒绝';

  @override
  String get replyCutNote => '命令在这里显示不全。要允许，进去看完再按。';

  @override
  String get replyScopeNote => '命令或以后不再问的范围在这里显示不全。要总是允许，进去看完再按。';

  @override
  String get replyEditNote => '它可能一次改好几个文件，这里只看得到一个。要允许，进去看完再按。';

  @override
  String get replyCheckingScope => '在看范围';

  @override
  String get replyAllowOnce => '允许一次';

  @override
  String replyPressed(String label) {
    return '已按 $label';
  }

  @override
  String get replyBack => '返回';

  @override
  String get replyWentBack => '已返回';

  @override
  String get replyConfirmAlways => '确定总是允许';

  @override
  String get replyNeverAskInProject => '以后这个项目里都不再问：';

  @override
  String replyRunsNow(String command) {
    return '确定后，这一条马上执行：$command';
  }

  @override
  String get replyCantUndo => '撤不回';

  @override
  String get replyPlainTest => '想跑测试';

  @override
  String get replyPlainBuild => '想编译';

  @override
  String get replyPlainCommit => '想提交改动';

  @override
  String get replyPlainPush => '想把改动推到远端';

  @override
  String get replyPlainDelete => '想删文件';

  @override
  String get replyPlainInstall => '想装依赖';

  @override
  String get replyPlainEdit => '想改文件';

  @override
  String get replyPlainRead => '想读文件';

  @override
  String get replyRiskDeleted => '删了找不回来';

  @override
  String get replyRiskPushed => '推上去收不回来';

  @override
  String get replyRiskPublished => '发布出去就收不回来';

  @override
  String get replyRiskMerged => '合并以后要另做一次才能撤';

  @override
  String get replyRiskReleased => '发布了别人马上能看到';

  @override
  String get replyRiskRequest => '请求发出去就收不回来';

  @override
  String get replyRiskData => '数据删了找不回来';

  @override
  String get replyDone => '做完了';

  @override
  String get homePlanWaiting => '出了计划，等你点头';

  @override
  String get homeGoLook => '它没说要做什么。点上面的字进去看。';

  @override
  String get homeWhatPermission => '在等确认';

  @override
  String get homeWhatQuestion => '在问你';

  @override
  String get homeWhatAuth => '要登录';

  @override
  String get homeWhatWaiting => '在等你';

  @override
  String get homeWhatDisconnected => '断开了';

  @override
  String get homeWhatPassword => '需要密码';

  @override
  String get homeWhatOffline => '离线';

  @override
  String get homeWhatResource => '资源';

  @override
  String get homeWhatAiQuota => 'AI 额度';

  @override
  String get homeWhatModel => '模型';

  @override
  String get homeWhatPickModel => '等你选模型';

  @override
  String get homeWhatNotReopened => '没再自动重开';

  @override
  String get homeWhatError => '出错了';

  @override
  String get homeWhatDone => '做完了';

  @override
  String get homeWhatMessage => '消息';

  @override
  String get homeErrorLine => '出错了';

  @override
  String get homeDoneLine => '做完了';

  @override
  String get homeHoldAssistant => '按住说话，跟助理说';

  @override
  String get homeHoldRevise => '按住说话，改这份计划';

  @override
  String get homeHoldSay => '按住说话，回一句';

  @override
  String get homeAssistantShort => '助理';

  @override
  String homeBusy(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 个在干活',
    );
    return '$_temp0';
  }

  @override
  String homeDoneCount(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '做完 $n 件',
    );
    return '$_temp0';
  }

  @override
  String get homeNothingWaiting => '没有等你的。';

  @override
  String homeWaitingCount(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 件等你',
    );
    return '$_temp0';
  }

  @override
  String homeCameFrom(String name) {
    return '刚才在：$name';
  }

  @override
  String homeMoreItems(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '还有 $n 件',
    );
    return '$_temp0';
  }

  @override
  String get homeMyDevices => '我的设备';

  @override
  String get homeCronReject => '不要';

  @override
  String get homeCronLook => '去看看';

  @override
  String homeWorkedFor(String time) {
    return '干了 $time';
  }

  @override
  String get homeWorkingHeading => '在干活的';

  @override
  String homeRestWorking(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '其余 $n 个',
    );
    return '$_temp0';
  }

  @override
  String get homeCanvases => '画布';

  @override
  String homeMoreCanvases(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '还有 $n 个',
    );
    return '$_temp0';
  }

  @override
  String get homeDoneUnseenHeading => '做完没看的';

  @override
  String get homeUnderAMinute => '不到 1 分钟';

  @override
  String homeMinutes(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 分钟',
    );
    return '$_temp0';
  }

  @override
  String homeHours(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 小时',
    );
    return '$_temp0';
  }

  @override
  String get layoutAreaPresetOne => '一格';

  @override
  String get layoutAreaPresetLeftRight => '左右';

  @override
  String get layoutAreaPresetTopBottom => '上下';

  @override
  String get layoutAreaPresetQuad => '田字';

  @override
  String get layoutAreaPresetLeftOneRightTwo => '左一右二';

  @override
  String get layoutAreaNoLayout => '不用布局';

  @override
  String get layoutAreaNewMenu => '新建布局 ▾';

  @override
  String get layoutAreaNew => '新建布局';

  @override
  String get layoutAreaTitle => '布局';

  @override
  String get layoutCellMenuSwap => '换一个…';

  @override
  String get layoutCellMenuSplitRow => '左右切开';

  @override
  String get layoutCellMenuSplitColumn => '上下切开';

  @override
  String get layoutCellMenuMerge => '合并到旁边';

  @override
  String get layoutCellMenuRemove => '删掉这一格';

  @override
  String get layoutCellMenuClear => '清空这格';

  @override
  String get layoutCellBodyEmpty => '打开左侧面板，选一个会话或到设备里打开 app';

  @override
  String get layoutCellBodyOpenPanel => '打开面板';

  @override
  String get layoutCellBodyConnecting => '正在连接';

  @override
  String layoutCellBodyOwnWindow(String app, String device) {
    return '$app 在单独的窗口里 · $device';
  }

  @override
  String get layoutCellBodyFocusWindow => '切到窗口';

  @override
  String get layoutCellBodyAttach => '放回主窗口';

  @override
  String get layoutCellBodyEndSession => '结束会话';

  @override
  String get layoutCellBodyEndTerminal => '结束终端';

  @override
  String layoutCardCells(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 格',
    );
    return '$_temp0';
  }

  @override
  String get layoutCardNameSeparator => '、';

  @override
  String get layoutCardDuplicate => '复制一份';

  @override
  String get layoutCardDelete => '删除…';

  @override
  String layoutCardDeleteFailed(String error) {
    return '删除失败：$error';
  }

  @override
  String layoutCardSpoken(String title, String second) {
    return '布局 $title，$second';
  }

  @override
  String layoutCardDeleteTitle(String name) {
    return '删除布局「$name」？';
  }

  @override
  String get layoutCardDeleteBody => '里面的会话不会关掉';

  @override
  String get layoutCardDeleteOk => '删除';

  @override
  String get layoutStageBackToLayout => '回到布局';

  @override
  String layoutStageOffline(String device) {
    return '离线 · $device';
  }

  @override
  String layoutStageCellMenu(String n) {
    return '第 $n 格的菜单';
  }

  @override
  String get layoutStagePlace => '放一个会话';

  @override
  String get layoutStageEnded => '已结束 · ';

  @override
  String get layoutStageReopen => '重开';

  @override
  String get layoutStageSmall => '缩小了 · 点一下看清';

  @override
  String get sessionPickerNone => '还没有开着的会话';

  @override
  String sessionPickerInto(String n) {
    return '放进第 $n 格';
  }

  @override
  String layoutPeekInto(String n, String title) {
    return '放进第 $n 格 · $title';
  }

  @override
  String get layoutPeekEmpty => '空';

  @override
  String layoutModelAutoTerminals(String dir, int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 个终端',
    );
    return '$dir · $_temp0';
  }

  @override
  String layoutModelAutoSessions(String dir, int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n 个会话',
    );
    return '$dir · $_temp0';
  }

  @override
  String layoutModelAutoNumbered(String n) {
    return '布局 $n';
  }

  @override
  String get widgetsOffline => '连不上，通了自动恢复';

  @override
  String get homeNoNetwork => '没有网络，通了自动恢复。Wi‑Fi 或蜂窝数据开着的话，到「设置」里看看是否允许 rApp 使用网络。';

  @override
  String get homeAfterConnect => '连上后显示。';

  @override
  String get homeEarlier => '还有更早的消息，断开太久，这里没补上。';

  @override
  String get widgetsBack => '返回';

  @override
  String widgetsYesterday(String time) {
    return '昨天 $time';
  }

  @override
  String widgetsDate(String month, String day, String time) {
    return '$month月$day日 $time';
  }

  @override
  String widgetsDateYear(String year, String month, String day, String time) {
    return '$year年$month月$day日 $time';
  }

  @override
  String get widgetsSpokenSeparator => '，';

  @override
  String widgetsSpokenOn(String what, String device) {
    return '$what 在 $device';
  }

  @override
  String get widgetsGoLook => '进去看';

  @override
  String get widgetsReconnect => '重连';

  @override
  String get widgetsGotIt => '知道了';

  @override
  String get widgetsEnterPassword => '输入密码';

  @override
  String get widgetsShowRaw => '看原文';

  @override
  String widgetsFiles(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '这个会话交出了 $n 个文件',
    );
    return '$_temp0';
  }

  @override
  String get sessionViewReading => '看阅读视图';

  @override
  String get sessionViewRaw => '看原样';

  @override
  String get sessionViewMore => '更多';

  @override
  String get sessionViewWritingPanel => '输入板';

  @override
  String get sessionViewHideKeyboard => '收键盘';

  @override
  String get sessionViewType => '打字输入';

  @override
  String get sessionViewZoomReset => '还原';

  @override
  String get sessionViewOpenTextBox => '打开输入框';

  @override
  String get devicesFirstTerminal => '开第一个终端';

  @override
  String get devicesFavorite => '常用';

  @override
  String get devicesAdd => '添加设备';

  @override
  String get devicesTitle => '设备';

  @override
  String get settingsComponents => '组件';

  @override
  String get pmTitle => '项目经理';

  @override
  String get settingsLicenses => '开源许可';

  @override
  String get settingsThemeNote => '手机和展开后的 Pad 界面用同一个主题。';

  @override
  String get sheetAssistant => '助理';

  @override
  String get sheetFiles => '资源';

  @override
  String get assistantNotYet => '助理还不会回答，先替你记着。';

  @override
  String get assistantDelete => '删';

  @override
  String get assistantHint => '写一句，记下来';

  @override
  String get assistantSave => '存下';

  @override
  String get formPad => '平板';

  @override
  String get cardKitSent => '已发出';

  @override
  String get filesSheetFolder => '文件夹';

  @override
  String get filesSheetLoadFailed => '没有取到清单';

  @override
  String get filesSheetRetry => '再试一次';

  @override
  String get filesSheetEmpty => '清单里没有文件了';

  @override
  String get pmIntro => '每个项目归一台设备上的 Host 管，自由区归畅想家照看。点一行换一台，或者去掉。';

  @override
  String get pmEmpty => '还没有项目。';

  @override
  String get holdConfirm => '再点一次确认';

  @override
  String get viewDocNotes => '批注';

  @override
  String get viewDocMore => '更多';

  @override
  String get docVersions => '版本';

  @override
  String get docNote => '批注';

  @override
  String get docHighlight => '高亮';

  @override
  String get docEditPara => '改这一段';

  @override
  String docSavedHere(int n) {
    return '已保存在手机上，$n 处还没送出去';
  }

  @override
  String docSavedTo(String device) {
    return '已写进 $device';
  }

  @override
  String docEditOff(String device) {
    return '$device 关了修改。你写的都留在手机上';
  }

  @override
  String docStuck(int n) {
    return '有 $n 处送不出去';
  }

  @override
  String get docConflictOne => '有 1 处两边都改了，点开选';

  @override
  String docConflictMany(int n) {
    return '有 $n 处两边都改了，点开选';
  }

  @override
  String get docCovered => '你改的那句被盖掉了，要恢复吗？';

  @override
  String get docSource => '这篇是原始资料，只能看';

  @override
  String get docNotHere => '这篇不能在这里改';

  @override
  String get docReadOnly => '这篇设成了只读，不能改';

  @override
  String get docDangling => '原文已经变了';

  @override
  String get docWaiting => '等文件没人动了就写进去';

  @override
  String get docHand => '交给 Agent';

  @override
  String get docFull => '没送出去的太多了，先连上网';

  @override
  String get docTakeMine => '用我的';

  @override
  String get docTakeNow => '用现在的';

  @override
  String get docTakeBoth => '两段都留';

  @override
  String get docTakeFile => '另存到旁边';

  @override
  String get docNoPlace => '这里的字批注不了，选旁边的一句';

  @override
  String get docTooLong => '一次最多选 1000 个字';

  @override
  String get docNoHighlight => '这里不能高亮，可以写批注';

  @override
  String get docParaTooLong => '这一段太长，不能在这里改';

  @override
  String get docEditTooLong => '太长了，存不下，删短一点';

  @override
  String get docNotSaved => '没存上，再试一次';

  @override
  String get docSave => '存';

  @override
  String get docNoteHint => '写批注';

  @override
  String get docJustNote => '只记一句';

  @override
  String get docAskAgent => '要 Agent 回答';

  @override
  String get docNotesEmpty => '还没有批注。选中一句话就能加';

  @override
  String get docNotesNone => '没有批注';

  @override
  String get docGroupOpen => '还没处理';

  @override
  String get docGroupDone => '处理过了';

  @override
  String get docWaitsAnswer => '等回答';

  @override
  String get docAnswered => '已回答';

  @override
  String docAnsweredBy(String who) {
    return '$who 回答了';
  }

  @override
  String get docClosed => '已关掉';

  @override
  String get docDone => '改好了';

  @override
  String get docAskMore => '追问';

  @override
  String get docChange => '改';

  @override
  String get docClose => '关掉';

  @override
  String get docReopen => '重新打开';

  @override
  String get docRepick => '重新选一句';

  @override
  String get docHangHint => '选中这条批注说的那句话';

  @override
  String get docHangHere => '挂到这里';

  @override
  String get docNotFound => '这一页上找不到那句话';

  @override
  String docNotLoaded(String device) {
    return '没能从 $device 取到';
  }

  @override
  String get docYou => '你';

  @override
  String get docOnComputer => '在电脑上改的';

  @override
  String docWentBack(String who) {
    return '$who · 退回旧版本';
  }

  @override
  String get docNow => '现在这一版';

  @override
  String get docRestoreThis => '退回到这一版';

  @override
  String get docCompare => '看后来改了哪里';

  @override
  String get docVersionsNone => '还没有旧版本';

  @override
  String get docAsksTitle => '选留哪一份';

  @override
  String get docMine => '你写的';

  @override
  String get docCurrent => '现在的';

  @override
  String get docGonePara => '这一段已经没了';

  @override
  String get docCoveredTitle => '你改的那句被盖掉了';

  @override
  String get docRestoreEdit => '恢复';

  @override
  String get docLeaveIt => '不用了';

  @override
  String get docNothingLeft => '都处理好了';

  @override
  String get docOutTitle => '还没送出去的';

  @override
  String get docCopy => '复制';

  @override
  String get docCopied => '已复制';

  @override
  String get docDrop => '丢掉';

  @override
  String docOld(String device) {
    return '$device 的 rApp 要升级';
  }

  @override
  String get docNotesGit => '批注文件有 Git 冲突，要到电脑上处理';

  @override
  String get docNoAgent => '那个会话里没有 AI 工具';

  @override
  String get docCopySentence => '复制这句话';

  @override
  String get docHanded => '已经告诉 Agent 了';

  @override
  String get docListTitle => '文档';

  @override
  String docListEmpty(String device) {
    return '$device 上没有打开的文档';
  }

  @override
  String docLogin(String device) {
    return '先登录 $device';
  }

  @override
  String docKeptFull(String device) {
    return '$device 上的旧版本占满了，先不收新的修改';
  }

  @override
  String get docDraft => '有一段还没写完，点开接着写';

  @override
  String get docDropAsk => '不要这段了？';

  @override
  String get docDropKeep => '接着写';

  @override
  String get docDropOk => '不要了';

  @override
  String get docOverlap => '这句已经有批注了';

  @override
  String get docNoNote => '这条批注已经不在了';

  @override
  String get docNoVersion => '那一版已经清掉了';

  @override
  String get docGone => '文件不见了';

  @override
  String get docEnded => '那个终端结束了，改不了了';

  @override
  String get docNoEditHere => '这里改不了，选旁边的一段';

  @override
  String get docVersionGit => '那一版里有 Git 冲突记号，不能退回';

  @override
  String docUnsent(int n) {
    return '$n 处还没送出去';
  }

  @override
  String get docNotesFence => '批注文件里有一段代码没收尾，要到电脑上处理';

  @override
  String docNotTaken(String device) {
    return '$device 没有收下这处修改';
  }

  @override
  String get docLeaveGone => '就这样，不加回来';

  @override
  String docSince(String time) {
    return '$time 以来的改动';
  }

  @override
  String docRestoreAt(String time) {
    return '退回到 $time 那一版';
  }

  @override
  String get docEditSection => '改这一节';

  @override
  String get docEditWhole => '改整篇';

  @override
  String get docWholeTooLong => '太长了，不能整篇改，改一节吧';

  @override
  String get docNoSection => '这篇没有标题，没法按节改';

  @override
  String docHeld(String device, String section) {
    return '$device 正在改「$section」';
  }

  @override
  String docHeldWhole(String device) {
    return '$device 正在改整篇';
  }

  @override
  String docSavedMerged(String device) {
    return '已写进 $device，和别人的改动合在一起了';
  }

  @override
  String get docPutBack => '你改的那句被盖掉了，已经补回去了';

  @override
  String get docUndoPutBack => '不用了';

  @override
  String get docKeepPutBack => '留着';

  @override
  String get docCompareNow => '和现在比';

  @override
  String get docCompareThis => '和这一版比';

  @override
  String docUnchanged(String n) {
    return '没变的 $n 段';
  }

  @override
  String docVersionOf(int n, String who) {
    return '第 $n 版 · $who';
  }

  @override
  String docVersionLine(String who, String section, int n) {
    return '$who改了「$section」等 $n 处';
  }

  @override
  String docVersionLineOne(String who, String section) {
    return '$who改了「$section」';
  }

  @override
  String docVersionOnComputer(String section, int n) {
    return '在电脑上改了「$section」等 $n 处';
  }

  @override
  String docVersionOnComputerOne(String section) {
    return '在电脑上改了「$section」';
  }

  @override
  String docVersionPutBack(String section) {
    return '自动补回了「$section」';
  }

  @override
  String get docByRApp => '自动补回';

  @override
  String docByTool(String tool, String where) {
    return '$tool（$where）';
  }

  @override
  String get docTopPart => '开头';

  @override
  String docCompareNowTitle(int n) {
    return '第 $n 版和现在';
  }

  @override
  String docCompareTwoTitle(int a, int b) {
    return '第 $a 版和第 $b 版';
  }

  @override
  String docSumChanged(int n) {
    return '改了 $n 处';
  }

  @override
  String docSumAdded(int n) {
    return '加了 $n 处';
  }

  @override
  String docSumRemoved(int n) {
    return '删了 $n 处';
  }

  @override
  String get docSumSame => '两版一样';

  @override
  String get docSentenceBoth => '这一句两边都改了';

  @override
  String get docKeepBothSentences => '两句都留';

  @override
  String get docUseOther => '换一台为主';

  @override
  String get docLooking => '正在你别的电脑上找这一篇…';

  @override
  String docFoundOn(String device, String time, int n) {
    return '$device：$time 的版本，和手机上的差 $n 处';
  }

  @override
  String get docFoundNone => '你别的电脑上都没有这一篇';

  @override
  String get docNoHome => '这篇不在 Vault 或 Git 仓库里，别的电脑上找不到同一篇';

  @override
  String docUnsentGoes(int n, String device) {
    return '手机上还有 $n 处没送出去，换了以后送到 $device';
  }

  @override
  String docMakeMain(String device) {
    return '以 $device 为主';
  }

  @override
  String docSwitchAsk(String old) {
    return '$old 上线后，它那里新改的不会自动过来，要等它同步。换吗？';
  }

  @override
  String docSwitched(String device, String date) {
    return '现在以 $device 为主（$date 换的）';
  }

  @override
  String docMovedTo(String device) {
    return '这篇现在以 $device 为主';
  }

  @override
  String docBehind(String device, int n) {
    return '$device 上还有 $n 处是换走以后改的';
  }

  @override
  String get docBringOver => '拿过来';

  @override
  String docSwitchBack(String device) {
    return '换回 $device';
  }

  @override
  String get docSectionTooLong => '这一节太长，不能在这里改';

  @override
  String get docCannotEditNow => '现在改不了，过一会再试';

  @override
  String get docSwitchYes => '换';

  @override
  String docFoundOnPlain(String device, String time) {
    return '$device：$time 的版本';
  }

  @override
  String get docSwitchFailed => '没换成，过一会再试';

  @override
  String get docWhereFailed => '没能去别的电脑上找，过一会再试';

  @override
  String get homeHoldGroup => '按住说话，在大群里说';

  @override
  String get homeGroupShort => '大群';

  @override
  String homeGroupSaid(String name, String how) {
    return '说给了 $name · $how';
  }

  @override
  String get assistantMoved => '以后的话在大群里：首页按住说话，就是在大群里说。这里留着以前记在手机上的。';

  @override
  String get replyAllowSession => '这个会话都允许';

  @override
  String replyAllowProject(String project) {
    return '在 $project 里都允许';
  }

  @override
  String get replyAllowedSession => '这个会话都允许了';

  @override
  String replyAllowedProject(String project) {
    return '在 $project 里都允许了';
  }
}
