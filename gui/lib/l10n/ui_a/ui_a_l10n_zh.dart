// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'ui_a_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class UiAL10nZh extends UiAL10n {
  UiAL10nZh([String locale = 'zh']) : super(locale);

  @override
  String get firstRunConnectable => '让这台电脑可以被连';

  @override
  String get firstRunAddDevice => '加上你的另一台设备';

  @override
  String get firstRunFirstTerm => '开第一个终端';

  @override
  String firstRunDone(int devices, int terms) {
    return '上手完成：已连上 $devices 台设备，开了 $terms 个终端';
  }

  @override
  String get firstRunAway => '离开 Wi-Fi 也想连？';

  @override
  String get firstRunTermHow => '在手机上点这台电脑的「终端」，再点「新建」';

  @override
  String get firstRunOpenSettings => '打开系统设置';

  @override
  String get firstRunGrantNote => '授权后这里会自动变成 ✓';

  @override
  String get firstRunScan => '用手机上的 rApp 扫一下';

  @override
  String get firstRunScanNote => '它等同于密码，别让别人拍到';

  @override
  String get firstRunShowQr => '显示二维码';

  @override
  String get firstRunCopy => '复制连接串';

  @override
  String get firstRunPasteNote => '另一台是电脑？在它的「添加设备」里粘贴';

  @override
  String get hostSettingsOld => '这台设备的 rApp 版本太旧，升级后才能在这里改';

  @override
  String get hostSettingsNone => '这台设备还没有 Host';

  @override
  String get hostSettingsSoulNote => '这些话 Host 会照着做，但不保证次次照做。';

  @override
  String get hostSettingsTabProfile => '档案';

  @override
  String get hostSettingsTabSoul => '灵魂矩阵';

  @override
  String get hostSettingsTabModels => '模型';

  @override
  String get hostSettingsTabPatrol => '巡检';

  @override
  String get hostSettingsTabPost => '岗位';

  @override
  String get hostSettingsScopeHint => '这台电脑管哪一摊。比如：公司电脑，跑 XX 公司的项目和服务';

  @override
  String get hostSettingsCronOld => '这台设备的 rApp 版本太旧，升级后才能加定时任务';

  @override
  String get hostSettingsPictureUnreadable => '读不了这张图片';

  @override
  String get hostSettingsThisDevice => '本机';

  @override
  String hostSettingsFileUnreadable(String error) {
    return '读不了这个文件：$error';
  }

  @override
  String get hostSettingsNotPicture => '这不是一张能打开的图片';

  @override
  String get hostSettingsOpening => '正在打开 Host 设置…';

  @override
  String get hostSettingsDeviceNotRead => '还没读到这台设备';

  @override
  String hostSettingsHostFileUnreadable(String error) {
    return '读不到 rapp-host.json：$error';
  }

  @override
  String hostSettingsSoulUnreadable(String error) {
    return '读不到灵魂：$error';
  }

  @override
  String get hostSettingsHostFileHealing => 'Host 的设置文件还没写好，开着的 Host 会在一分钟内自动补上';

  @override
  String get hostSettingsHostFileMissing => 'Host 目录里还没有 rapp-host.json';

  @override
  String hostSettingsComponentNotSaved(String error) {
    return '组件设置没写成：$error';
  }

  @override
  String hostSettingsNewDirNotReady(String step, String why) {
    return '新目录没准备好：$step $why';
  }

  @override
  String hostSettingsNewDirProfileNotSaved(String error) {
    return '新目录的档案没写成：$error';
  }

  @override
  String get hostSettingsUnknownError => '未知错误';

  @override
  String get hostSettingsComponentBusy => '组件设置没写成：一直被别处改着，再点一次写入';

  @override
  String get hostSettingsPatrolOff => '巡检关着';

  @override
  String get hostSettingsRoundsUnknown => '上一轮巡检 — · 下一轮 —';

  @override
  String hostSettingsRounds(int ago, int next) {
    return '上一轮巡检 $ago 分钟前 · 下一轮 $next 分钟后';
  }

  @override
  String hostSettingsRoundsNextNow(int ago) {
    return '上一轮巡检 $ago 分钟前 · 下一轮马上';
  }

  @override
  String hostSettingsLeaveAsk(int n) {
    return '有 $n 处没写入，丢掉吗？';
  }

  @override
  String get hostSettingsKeep => '留下';

  @override
  String get hostSettingsDiscard => '丢掉';

  @override
  String get hostSettingsCantRead => '读不到 Host 设置';

  @override
  String get hostSettingsSoulAverage => '四组平均';

  @override
  String hostSettingsModelsUnreadable(String error) {
    return '读不到模型：$error';
  }

  @override
  String get hostSettingsModelsDropBad => '删掉读不懂的行';

  @override
  String get hostSettingsModelsConfirm => '确认';

  @override
  String hostSettingsModelsErrorLine(int line, String text) {
    return '第 $line 行：$text';
  }

  @override
  String hostSettingsModelsErrorLineWhy(int line, String text, String why) {
    return '第 $line 行：$text（$why）';
  }

  @override
  String get hostSettingsAddOne => '＋ 加一个';

  @override
  String get hostSettingsUses => '哪类活用哪一档';

  @override
  String get hostSettingsUsesHint => '比如：写代码用强';

  @override
  String get hostSettingsPatrolLoop => '巡检回路';

  @override
  String get hostSettingsFrequency => '巡检频率';

  @override
  String hostSettingsEveryMinutes(int n) {
    return '$n 分钟';
  }

  @override
  String get hostSettingsPromptness => '卡住就报';

  @override
  String hostSettingsWaitRounds(int n) {
    return '等 $n 轮';
  }

  @override
  String get hostSettingsReports => '叫醒与汇报';

  @override
  String get hostSettingsReportBad => '出事';

  @override
  String get hostSettingsReportBadDesc => '坏了、卡住，马上叫醒 Host';

  @override
  String get hostSettingsReportRecovered => '恢复';

  @override
  String get hostSettingsReportRecoveredDesc => '好了也说一声';

  @override
  String get hostSettingsReportStatus => '现状';

  @override
  String get hostSettingsReportStatusDesc => '每轮巡检记一句';

  @override
  String get hostSettingsReportDecide => '待定有了答复';

  @override
  String hostSettingsReportDecideDesc(String file) {
    return '你答了 $file 里的事';
  }

  @override
  String get hostSettingsReportDaily => '日报';

  @override
  String get hostSettingsReportDailyDesc => '每天一份日报';

  @override
  String get hostSettingsSchedule => '定时任务';

  @override
  String get hostSettingsAddLine => '＋ 加一条';

  @override
  String hostSettingsSayEvery(String minutes) {
    return '每 $minutes 分钟';
  }

  @override
  String hostSettingsSayText(String text) {
    return '送话：$text';
  }

  @override
  String hostSettingsCronUnreadable(String error) {
    return '定时任务读不出来：$error';
  }

  @override
  String get hostSettingsCronNone => '还没有定时任务';

  @override
  String get hostSettingsCronApproved => '批准了，半分钟内开始按时跑';

  @override
  String hostSettingsCronStopFailed(String error) {
    return '没停成：$error';
  }

  @override
  String get hostSettingsCronStopped => '这条任务停了，Host 不能再打开它';

  @override
  String get hostSettingsScope => '范围';

  @override
  String get hostSettingsScopeUnreadable => '读不到 CORE.md，请直接打开文件看看';

  @override
  String get hostSettingsNotSet => '没写';

  @override
  String get hostSettingsDir => 'Host 目录';

  @override
  String get hostSettingsDirHint => '完整的路径';

  @override
  String get hostSettingsTool => 'AI 工具';

  @override
  String hostSettingsToolUnguarded(String tool) {
    return '用 $tool 时，Host 读得到这台电脑上 rApp 的数据，批准拦不住它。要拦，就用 Claude Code 并开沙箱';
  }

  @override
  String get hostSettingsStart => '启动命令';

  @override
  String get hostSettingsTermName => '终端名';

  @override
  String get hostSettingsTermNameFollows => '跟着「档案」里的名字走';

  @override
  String get hostSettingsPostNote => '改了目录或 AI 工具，Host 的终端会重开一次';

  @override
  String get hostSettingsWatch => '盯着的文件';

  @override
  String get hostSettingsWatchHint => '相对 Host 目录的路径';

  @override
  String get hostSettingsIdentity => '身份';

  @override
  String get hostSettingsNameAvatar => '名字和头像';

  @override
  String get hostSettingsName => '名字';

  @override
  String get hostSettingsCall => '它叫你';

  @override
  String get hostSettingsCallUnset => '没写（叫你东家）';

  @override
  String get hostSettingsSince => '入职';

  @override
  String get hostSettingsSinceTitle => '入职日';

  @override
  String hostSettingsDateFormat(String today) {
    return '日期要写成 $today 这样';
  }

  @override
  String get hostSettingsVersion => '版本';

  @override
  String hostSettingsVersionSince(int n, String since) {
    return '第 $n 版 · $since 起';
  }

  @override
  String get hostSettingsVersionUp => '＋ 升一版';

  @override
  String get hostSettingsWorkload => '工作量';

  @override
  String get hostSettingsPeriodWork => '这一期工时';

  @override
  String get hostSettingsPeriodFee => '这一期成本';

  @override
  String get hostSettingsTotalWork => '累计工时';

  @override
  String get hostSettingsToolSelfWritten => '启动命令是你自己写的，没改';

  @override
  String get hostSettingsRename => '改名字';

  @override
  String get hostSettingsChangeAvatar => '换头像';

  @override
  String get hostSettingsAvatarTooBig => '图片太大，最大 512 KB';

  @override
  String hostSettingsAvatarFailed(String why) {
    return '头像没换成：$why';
  }

  @override
  String get hostSettingsCallHint => '空着就叫你东家';

  @override
  String get hostSettingsCallAll => '所有 Host 都这么叫我';

  @override
  String get hostSettingsVersionNote => '这一版改了什么';

  @override
  String get hostSettingsVersionNoteHint => '一行，可以空着';

  @override
  String get hostSettingsNoTool => '这台设备上没找到能用的 AI 工具，可以选「其他…」自己填';

  @override
  String get hostSettingsProgramHint => '程序名，比如 gemini、qwen、kimi';

  @override
  String get hostSettingsOk => '确定';

  @override
  String get hostSettingsNoComponents => '读不到这台设备的组件';

  @override
  String get hostSettingsBack => '返回';

  @override
  String hostSettingsChanges(int n) {
    return '改了 $n 处';
  }

  @override
  String get hostSettingsRevert => '还原';

  @override
  String get hostSettingsWriting => '写入中';

  @override
  String get hostSettingsWrite => '写入';

  @override
  String get hostSettingsOnboard => '上岗';

  @override
  String get hostSettingsRetry => '重试';

  @override
  String get hostSettingsBackToLast => '退回上次';

  @override
  String get hostSettingsHowToFix => '怎么改';

  @override
  String get hostSettingsRestart => '重新上岗…';

  @override
  String get hostSettingsOnboardNow => '立即上岗';

  @override
  String get hostSettingsReadOnly => 'Host 不能改这一页';

  @override
  String hostSettingsCronWaits(String note) {
    return '$note · 等你批准';
  }

  @override
  String get hostSettingsCronReject => '不要';

  @override
  String get hostSettingsCronApprove => '批准';

  @override
  String get hostSettingsModelsDefault => '默认';

  @override
  String hostSettingsModelsAddAt(String vendor, String tier) {
    return '加一个$vendor的模型到$tier档';
  }

  @override
  String hostSettingsModelsPickTitle(String maker, String tier) {
    return '$maker · $tier档';
  }

  @override
  String hostSettingsModelsAddTo(String tier) {
    return '加到$tier档';
  }

  @override
  String get hostSettingsModelsAdd => '加一个模型';

  @override
  String get hostSettingsMore => '更多 ▾';

  @override
  String get hostSettingsModelsMove => '放到别的档';

  @override
  String hostSettingsTier(String tier) {
    return '$tier档';
  }

  @override
  String hostSettingsModelsDelete(String model) {
    return '删掉 $model';
  }

  @override
  String get hostSettingsOnDuty => '● 在岗';

  @override
  String get hostSettingsOffDuty => '● 离岗';

  @override
  String hostSettingsCallChip(String call) {
    return '叫你 $call';
  }

  @override
  String get hostSettingsCallChipOwner => '叫你 东家';

  @override
  String hostSettingsVersionN(int n) {
    return '第 $n 版';
  }

  @override
  String get hostSettingsUnitDays => '天';

  @override
  String get hostSettingsVitalToday => '今天工时';

  @override
  String get hostSettingsVitalFill => '用满率';

  @override
  String get hostSettingsUnitTimes => '倍';

  @override
  String get hostSettingsVitalAsk => '待定';

  @override
  String get hostSettingsUnitItems => '件';

  @override
  String hostSettingsDaysOnDuty(String avg) {
    return '14 天在岗 · 平均 $avg';
  }

  @override
  String get computeTodayHead => '工时 / 忙碌';

  @override
  String get computeTodayTip => '工时是各任务时长相加，忙碌是有任务在跑的真实时间。工时比忙碌长，说明有任务在并行。';

  @override
  String computeTodayPaidEquiv(String real, String equiv) {
    return '实付 $real · 折算 $equiv';
  }

  @override
  String get computeTodayBackfilling => '还在统计，没算';

  @override
  String get computeTodayOfflineNotToday => '离线 · 不是今天的数，没算';

  @override
  String get computeTodayStale => '超过 30 分钟没更新，没算';

  @override
  String computeTodayOfflineAt(String time) {
    return '离线 · $time 的数';
  }

  @override
  String get computeTodayOtherZone => '它那边时区不同，按这里的今天重算';

  @override
  String computeTodayCountedElsewhere(int n) {
    return '$n 个任务别的设备已算过';
  }

  @override
  String get computeTodayNotTodayThere => '它那边不是今天，没算';

  @override
  String computeTodayDateThere(String date) {
    return '它那边是 $date，没算';
  }

  @override
  String get computeTodayTheirDay => '按它那边的今天算';

  @override
  String get computeTodayCounting => '统计中…';

  @override
  String get computeTodayNothingNew => '没有今天的新数';

  @override
  String computeTodayTasks(int n) {
    return '$n 个任务';
  }

  @override
  String computeMenuTasks(int n) {
    return '$n 个任务';
  }

  @override
  String computeMenuUpdated(String when) {
    return '更新 $when';
  }

  @override
  String get computeMenuRefreshing => '正在刷新…';

  @override
  String get computeMenuRefresh => '刷新';

  @override
  String computeMenuRefreshAt(String when) {
    return '刷新 · 最后更新 $when';
  }

  @override
  String computeMenuFailed(String names) {
    return '读不到：$names';
  }

  @override
  String get computeMenuListSep => '、';

  @override
  String computeMenuSummed(int n) {
    return '合计是 $n 台相加，同一个任务只算一次';
  }

  @override
  String aiUsageCardStale(String when) {
    return '最后刷新 $when，已过期';
  }

  @override
  String get aiUsageCardSep => '，';

  @override
  String aiUsageCardSemantics(String label) {
    return 'AI 用量，$label';
  }

  @override
  String get aiUsageCardQuota => '额度';

  @override
  String get aiUsageSourceThisDevice => '本机';

  @override
  String aiUsageSettingsLinkText(String name) {
    return '接入后，rApp 会改 $name 的状态栏设置，让它把额度交给 rApp 读。原来的状态栏照常显示。想改回去，点「还原」，设置会回到原样。';
  }

  @override
  String get aiUsageSettingsFeeNotNumber => '月费要填数字';

  @override
  String get aiUsageSettingsStale => '别的设备刚改过，已换成最新的设置，请再改一次';

  @override
  String get aiUsageSettingsSaved => '已保存';

  @override
  String aiUsageSettingsFailed(String error) {
    return '没做成：$error';
  }

  @override
  String aiUsageSettingsLinkTitle(String name) {
    return '接入 $name 额度';
  }

  @override
  String get aiUsageSettingsLink => '接入';

  @override
  String aiUsageSettingsLinked(String name) {
    return '已接入 $name 额度';
  }

  @override
  String get aiUsageSettingsLinkFailed => '没接入成功';

  @override
  String get aiUsageSettingsRestoreFailed => '没还原成功';

  @override
  String aiUsageSettingsRestored(String name) {
    return '已还原 $name 的状态栏设置';
  }

  @override
  String get aiUsageSettingsClearStats => '清除统计数据';

  @override
  String get aiUsageSettingsClearText => '这台设备的任务明细和每天汇总都会删掉，不能恢复。额度和设置不受影响。';

  @override
  String get aiUsageSettingsClear => '清除';

  @override
  String get aiUsageSettingsCleared => '统计数据已清除';

  @override
  String aiUsageSettingsTitle(String device) {
    return '$device · AI 用量';
  }

  @override
  String get aiUsageSettingsNoTools => '还没探测到 AI 命令行工具';

  @override
  String get aiUsageSettingsCurrency => '显示币种';

  @override
  String get aiUsageSettingsSave => '保存';

  @override
  String get aiUsageSettingsRefreshNow => '立即刷新';

  @override
  String get aiUsageSettingsRefreshed => '已刷新';

  @override
  String get aiUsageSettingsUnsupported => '暂不支持统计';

  @override
  String get aiUsageSettingsNotFound => '没找到';

  @override
  String get aiUsageSettingsFoundUnsupported => '找到了 · 暂不支持统计';

  @override
  String aiUsageSettingsFoundUsed(String ago) {
    return '找到了 · 最近使用 $ago';
  }

  @override
  String get aiUsageSettingsFound => '找到了';

  @override
  String get aiUsageSettingsUnknown => '未知';

  @override
  String aiUsageSettingsAuto(String plan) {
    return '自动：$plan';
  }

  @override
  String get aiUsageSettingsPlan => '订阅';

  @override
  String get aiUsageSettingsFee => '月费';

  @override
  String get aiUsageSettingsOptional => '（可选）';

  @override
  String get aiUsageSettingsQuota => '额度';

  @override
  String get aiUsageSettingsLinkedState => '已接入';

  @override
  String get aiUsageSettingsUnlinkedState => '未接入';

  @override
  String get aiUsageSettingsRestore => '还原';

  @override
  String get aiUsageSettingsAutoRead => '自动读取';

  @override
  String get aiUsageSettingsNoTokens => 'token 暂时读不到，只统计工时';

  @override
  String get aiUsageDetailErrorKey => '任务明细只给拿着同一把钥匙的设备看';

  @override
  String get aiUsageDetailErrorOff => 'AI 用量已关闭';

  @override
  String get aiUsageDetailErrorNoData => '还在统计，稍后再看';

  @override
  String get aiUsageDetailErrorOld => '这台设备的 rApp 版本太旧';

  @override
  String aiUsageDetailErrorOther(String error) {
    return '没读到：$error';
  }

  @override
  String aiUsageDetailTitle(String device) {
    return '$device · AI 用量';
  }

  @override
  String get aiUsageDetailRefreshing => '刷新中…';

  @override
  String get aiUsageDetailRefresh => '刷新';

  @override
  String get aiUsageDetailTabOverview => '概览';

  @override
  String get aiUsageDetailTabTasks => '任务';

  @override
  String get aiUsageDetailTabDaily => '每天';

  @override
  String get aiUsageDetailEmpty => 'AI 用量没开，或还没有数据';

  @override
  String get aiUsageDetailUnknown => '未知';

  @override
  String get aiUsageDetailPayg => '按量付费，没有额度';

  @override
  String get aiUsageDetailTokensOnly => '只统计 token';

  @override
  String get aiUsageDetailQuotaUnlinked => '未接入额度';

  @override
  String get aiUsageDetailOfflineNoQuota => '设备离线，额度不显示';

  @override
  String get aiUsageDetailNoQuotaYet => '还没读到额度';

  @override
  String aiUsageDetailRefreshedAgo(String when, String ago) {
    return '最后刷新 $when（$ago）';
  }

  @override
  String get aiUsageDetailNotReadYet => '还没读到';

  @override
  String get aiUsageDetailRecovered => '已恢复';

  @override
  String aiUsageDetailUsed(int pct) {
    return '用了 $pct%';
  }

  @override
  String aiUsageDetailUsedReset(int pct, String reset) {
    return '用了 $pct% · $reset';
  }

  @override
  String get aiUsageDetailNeverUsed => '没用过';

  @override
  String aiUsageDetailWindowRecovered(String window) {
    return '$window 已恢复';
  }

  @override
  String aiUsageDetailWindowUsed(String window, int pct) {
    return '$window 用了 $pct%';
  }

  @override
  String aiUsageDetailWindowUsedReset(String window, int pct, String reset) {
    return '$window 用了 $pct%（$reset）';
  }

  @override
  String aiUsageDetailEta(String window, String min) {
    return '↑ 照现在的速度，$window窗口约 $min 分钟后用完';
  }

  @override
  String aiUsageDetailRefreshedAgoNoNew(String when, String ago) {
    return '最后刷新 $when（$ago），之后没有新数据';
  }

  @override
  String aiUsageDetailRefreshedAt(String when) {
    return '最后刷新 $when';
  }

  @override
  String get aiUsageDetailCounting => '统计中…';

  @override
  String get aiUsageDetailNoSubs => '没有在统计的订阅';

  @override
  String get aiUsageDetailToday => '今天';

  @override
  String get aiUsageDetailThisWeek => '本周';

  @override
  String get aiUsageDetailThisMonth => '本月';

  @override
  String get aiUsageDetailTasks => '任务';

  @override
  String get aiUsageDetailWork => '工时';

  @override
  String get aiUsageDetailBusy => '忙碌';

  @override
  String get aiUsageDetailCacheRead => '缓存读取';

  @override
  String get aiUsageDetailCost => '成本';

  @override
  String get aiUsageDetailEquivNote => '≈ 按 API 价折算，订阅不按这个扣费';

  @override
  String get aiUsageDetailRateNote => '约 按固定汇率换算';

  @override
  String get aiUsageDetailUnpriced => '有的模型没有价格，成本没算它';

  @override
  String aiUsageDetailPricedAt(String date) {
    return '价格按 $date 的官网价';
  }

  @override
  String get aiUsageDetailAll90 => '全部（90 天）';

  @override
  String get aiUsageDetailSort => '排序';

  @override
  String get aiUsageDetailRecent => '最近';

  @override
  String get aiUsageDetailLoading => '正在读取…';

  @override
  String get aiUsageDetailNoTasks => '这段时间没有任务';

  @override
  String get aiUsageDetailOpenTerm => '● = 还开着的终端';

  @override
  String get aiUsageDetailOpenTermJump => '● = 还开着的终端，点开任务可以跳过去';

  @override
  String get aiUsageDetailUntitled => '（无标题）';

  @override
  String aiUsageDetailTokens(String input, String cacheWrite, String cacheRead, String output) {
    return '输入 $input · 缓存写入 $cacheWrite · 缓存读取 $cacheRead · 输出 $output';
  }

  @override
  String aiUsageDetailStartLast(String start, String last) {
    return '$start 开始 · $last 最后活动';
  }

  @override
  String get aiUsageDetailNoTokens => 'token 读不到，只统计工时';

  @override
  String aiUsageDetailModelLine(String model, String tokens, String cost) {
    return '$model：$tokens · $cost';
  }

  @override
  String aiUsageDetailSubtasks(String tokens, String cost) {
    return '其中子任务 $tokens · $cost';
  }

  @override
  String get aiUsageDetailGoToTerm => '到这个终端';

  @override
  String get aiUsageDetailLast30 => '最近 30 天';

  @override
  String aiUsageDetailMonth(int year, int month) {
    return '$year 年 $month 月';
  }

  @override
  String get aiUsageDetailTotal30 => '30 天合计';

  @override
  String aiUsageDetailMonthTotal(int month) {
    return '$month 月合计';
  }

  @override
  String get aiUsageDetailOlder => '往前一个月';

  @override
  String get aiUsageDetailNewer => '往后一个月';

  @override
  String get aiUsageDetailPickBar => '点柱子看那天';

  @override
  String get aiUsageDetailNoRecords => '这段时间没有记录';

  @override
  String get aiUsageDetailDate => '日期';

  @override
  String aiUsageDetailCacheReadApart(String tokens) {
    return '缓存读取另计：$tokens';
  }

  @override
  String loadRowSemantics(String headroom, String word) {
    return '余力 $headroom，$word';
  }

  @override
  String get loadRowHeadroom => '余力';

  @override
  String loadRowFullInHours(int n) {
    return '约 $n 小时后写满';
  }

  @override
  String loadRowFullInMinutes(int n) {
    return '约 $n 分钟后写满';
  }

  @override
  String get loadRowMemory => '内存';

  @override
  String loadRowInTerm(String term) {
    return '（终端 $term）';
  }

  @override
  String loadRowCoresLoad(String cores, String load) {
    return '（$cores 核，负载 $load）';
  }

  @override
  String loadRowCores(String cores) {
    return '（$cores 核）';
  }

  @override
  String loadRowLoad(String load) {
    return '（负载 $load）';
  }

  @override
  String loadRowMemFree(String avail, String total) {
    return '剩 $avail / $total';
  }

  @override
  String get loadRowPluggedIn => '接着电源';

  @override
  String get loadRowDataFolder => '数据目录';

  @override
  String get loadRowUpdateCache => '升级缓存';

  @override
  String get loadRowHomeFolder => '主目录';

  @override
  String loadRowTermPath(String path, int n) {
    return '$path（终端 $n 个）';
  }

  @override
  String get loadRowListSep => '、';

  @override
  String get loadRowUnreadable => '读不到';

  @override
  String loadRowDiskFree(String avail) {
    return '剩 $avail';
  }

  @override
  String loadRowDiskFreeShare(String avail, String pct) {
    return '剩 $avail ($pct)';
  }

  @override
  String loadRowInodeFree(int pct) {
    return 'inode 剩 $pct%';
  }

  @override
  String get loadRowDisk => '磁盘';

  @override
  String loadRowCovers(String cover) {
    return '覆盖：$cover';
  }

  @override
  String get loadRowHeat => '热度';

  @override
  String get loadRowBattery => '电池';

  @override
  String get loadRowTopProcesses => '看占用最多的进程';

  @override
  String get loadRowFindCause => '找原因';

  @override
  String get lifecycleHubExited => 'rapp-hub 已退出';

  @override
  String get lifecycleHubRestartFailed => 'rapp-hub 没能重启，重新打开 app 试试';

  @override
  String get lifecycleSessionEnded => '这个会话已经结束了';

  @override
  String get lifecycleTakeBack => '拿回来';

  @override
  String get lifecycleReconnect => '重连';

  @override
  String get lifecycleWindowElsewhere => '这个窗口在另一台设备上打开了';

  @override
  String lifecycleWindowOn(String device) {
    return '这个窗口在 $device 上打开了';
  }

  @override
  String get lifecycleOpenElsewhere => '在别的设备上开着';

  @override
  String lifecycleOpenOn(String device) {
    return '在 $device 上开着';
  }

  @override
  String get lifecycleDropUser => '你断开了';

  @override
  String get lifecycleDropBackground => '切到后台';

  @override
  String get lifecycleDropFolded => '在总览里折叠了';

  @override
  String get lifecycleDropRemoteQuit => '远端关闭了 app';

  @override
  String get lifecycleDropPasswordChanged => '对方改了密码，请重新输入';

  @override
  String get lifecycleDropPasswordRequired => '需要密码';

  @override
  String get lifecycleDropBadPassword => '密码不对';

  @override
  String get lifecycleDropRelayNotSet => '没设中继，请用 ID@IP 添加';

  @override
  String get lifecycleDropRelayUnreachable => '中继连不上';

  @override
  String get lifecycleDropRelayIdentity => '中继的身份对不上，检查接入点和 key';

  @override
  String get lifecycleDropKeyChanged => '中继换了 key，请到 本机 → 输入新 key';

  @override
  String get lifecycleDropBadKey => 'key 不对';

  @override
  String get lifecycleDropHostKeyMismatch => '对方的设备密钥变了';

  @override
  String get lifecycleDropNotTrusted => '对方还不认这台设备。重新扫它的二维码，或者用它的设备密码再加一次。';

  @override
  String get lifecycleDropUnknownId => '连不上：对方可能关机了，也可能这个 ID 已经不在了';

  @override
  String get addDeviceNoSuchId => '没有这个 ID，检查一下编号';

  @override
  String get lifecycleDropIdGone => '这个 ID 已经不在了。在设备列表里删掉它，或者重新添加那台设备。';

  @override
  String get lifecycleDropBadAddress => '接入点地址不对';

  @override
  String get lifecycleDropLocked => '试错太多次，稍后再试';

  @override
  String lifecycleDropLockedFor(int seconds) {
    return '试错太多次，$seconds 秒后再试';
  }

  @override
  String get lifecycleDropRelayLimit => '超出中继的限制，稍后再试';

  @override
  String get lifecycleDropRelayClosed => '中继不接受新设备入网';

  @override
  String get lifecycleDropPeerOffline => '对方离线';

  @override
  String get lifecycleDropNoAddress => '没有地址，请用 ID@IP 重新添加';

  @override
  String get lifecycleDropTimeout => '连接超时';

  @override
  String get lifecycleDropNetworkDown => '网络断了';

  @override
  String get lifecycleDropGuiNotConnected => '本机没有接上会话';

  @override
  String get lifecyclePasswordHint => '要输入对方电脑的设备密码（在那台电脑的「本机」页，不是开机密码）';

  @override
  String get lifecycleTimeoutRelayHint => '连接超时，原因尚未确定。请确认对方在线、ID 正确，并检查中继接入点、网络隔离及防火墙是否允许访问中继配置的端口。';

  @override
  String get lifecycleUdpListenPort => 'UDP 监听端口（以对方配置为准）';

  @override
  String lifecycleTimeoutDirectHint(String udp) {
    return '连接超时，原因尚未确定。请确认对方在线、ID/IP 正确，检查网络隔离，并在对方及网络防火墙中允许 rApp 的 $udp。';
  }

  @override
  String get lifecycleReconnecting => '正在重连…';

  @override
  String lifecycleReasonThenReconnecting(String reason) {
    return '$reason，正在重连…';
  }

  @override
  String lifecycleSentenceThenReconnecting(String reason) {
    return '$reason正在重连…';
  }

  @override
  String get lifecycleWaitRelay => '连不上中继，通了自动重连';

  @override
  String get lifecycleWaitPeer => '对方离线，上线后自动连';

  @override
  String get lifecycleWaitPeerNetwork => '对方网络不通，正在重试…';

  @override
  String get inventoryTierWaiting => '等你';

  @override
  String get inventoryTierFault => '出错';

  @override
  String get inventoryTierDone => '做完';

  @override
  String get inventoryTierWorking => '在干活';

  @override
  String get inventoryTierIdle => '空闲';

  @override
  String get inventoryUnderAMinute => '不到 1 分钟';

  @override
  String inventoryMinutes(int n) {
    return '$n 分钟';
  }

  @override
  String inventoryHours(int n) {
    return '$n 小时';
  }

  @override
  String inventoryDays(int n) {
    return '$n 天';
  }

  @override
  String inventoryOpenFor(String span) {
    return '开了 $span';
  }

  @override
  String get inventoryHowParked => '收起';

  @override
  String get inventoryHowEnded => '结束';

  @override
  String get inventoryHowExited => '退出';

  @override
  String get inventoryHowDropped => '断开';

  @override
  String inventoryEndedAgo(String span, String how) {
    return '$span前$how';
  }

  @override
  String get inventoryLineOpen => '打开';

  @override
  String get inventoryLineResumeLatest => '接回（最近一次对话）';

  @override
  String get inventoryLineResume => '接回';

  @override
  String inventoryLineSaid(String text) {
    return '说：$text';
  }

  @override
  String get inventoryLineCommandNotKept => '有一条命令没记';

  @override
  String inventoryLineCommand(String text) {
    return '命令：$text';
  }

  @override
  String get inventoryLineKeys => '有键盘输入';

  @override
  String inventoryLineProgram(String program) {
    return '程序：$program';
  }

  @override
  String inventoryLineStop(String state) {
    return '停下：$state';
  }

  @override
  String inventoryLineLost(int n) {
    return '丢了 $n 条';
  }

  @override
  String get inventoryLineFull => '记录满了，之后只记接回和结束';

  @override
  String get inventoryListViewRecord => '看记录';

  @override
  String get inventoryListParked => '已收起';

  @override
  String get inventoryListHistory => '历史';

  @override
  String inventoryListErrorRetry(String device, String error) {
    return '$device：$error · 点一下再试';
  }

  @override
  String get inventoryListMore => '再列一些';

  @override
  String get inventoryListResume => '接回';

  @override
  String get inventoryListParkBusy => '程序还在干活或在等你，收起会打断它。还要收起吗？';

  @override
  String get logModelPeerTooOld => '对方版本太旧，看不到它的日志';

  @override
  String get logScreenUnreachable => '连不上';

  @override
  String get logScreenRefused => '被拒绝';

  @override
  String get logScreenFault => '服务出错';

  @override
  String logScreenYesterday(String time) {
    return '昨天 $time';
  }

  @override
  String get logScreenBack => '‹ 返回';

  @override
  String get logScreenTitle => '日志';

  @override
  String get logScreenSearch => '搜索…';

  @override
  String get logScreenRefresh => '刷新';

  @override
  String get logScreenOpenFolder => '打开文件夹';

  @override
  String get logScreenThisDevice => '本机';

  @override
  String get logScreenNoneIn24h => '24 小时内没有';

  @override
  String get logScreenProblemsOnly => '只看问题';

  @override
  String get logScreenAll => '全部';

  @override
  String get logScreenSource => '来源：';

  @override
  String logScreenStartupOutput(String arrow) {
    return '启动输出 $arrow';
  }

  @override
  String logScreenAround(String span) {
    return '前后 1 分钟$span';
  }

  @override
  String get logScreenAroundClose => '× 返回';

  @override
  String logScreenPendingNew(int n) {
    return '有 $n 条新的';
  }

  @override
  String get logScreenLoading => '读取中…';

  @override
  String get logScreenLoadOlder => '加载更早的';

  @override
  String get logScreenNoOlder => '没有更早的了';

  @override
  String get logScreenSeeAround => '看前后 ±1 分钟';

  @override
  String get debugPanelTitle => '调试';

  @override
  String debugPanelFps(int fps) {
    return '画面 $fps 帧/秒';
  }

  @override
  String diagPauseOn(String jobs) {
    return '会暂停 Host 的定时任务：$jobs。';
  }

  @override
  String diagPauseOff(String jobs) {
    return '已经停着的不用动：$jobs。';
  }

  @override
  String get diagPauseRestore => '以后要恢复，到 Host 设置里打开。';

  @override
  String get diagListSeparator => '、';

  @override
  String get diagFailed => '没办成';

  @override
  String get diagPromptSaved => '提示词改好了，下次分析时用上';

  @override
  String diagTitle(String device) {
    return '资源诊断 · $device';
  }

  @override
  String get diagAgain => '再分析一次';

  @override
  String get diagEditPrompt => '改提示词';

  @override
  String get diagRunLog => '执行记录';

  @override
  String get diagStarting => '正在开始…';

  @override
  String get diagNoRun => '还没有分析过';

  @override
  String diagWaiting(String device, String terminal, String tool) {
    return '已在 $device 上开了终端「$terminal」，$tool 正在分析。方案写好后会出现在这里。';
  }

  @override
  String diagLookFailed(String error) {
    return '这次没看到：$error';
  }

  @override
  String diagBadPlans(String why) {
    return 'AI 写的方案 rApp 读不懂：$why';
  }

  @override
  String get diagNoReason => '原因没写';

  @override
  String get diagBadRetry => '点「再分析一次」，让它重写。';

  @override
  String get diagNoPlans => 'AI 没写出方案';

  @override
  String diagDoneAt(String time) {
    return '已执行 · $time';
  }

  @override
  String get diagApply => '执行';

  @override
  String get diagAdvice => '建议 · rApp 不会替你做';

  @override
  String diagEffect(String effect) {
    return '做了以后：$effect';
  }

  @override
  String diagPausesJobs(String jobs) {
    return '会暂停的定时任务：$jobs';
  }

  @override
  String diagApplyFailed(String error) {
    return '没执行成：$error';
  }

  @override
  String get diagPromptReset => '已换回默认';

  @override
  String get diagPromptHelp => 'AI 工具分析时照这段话做。rApp 会在后面补上读数、定时任务和方案的写法，这部分不用写。';

  @override
  String get diagPromptDefault => '恢复默认';

  @override
  String get diagSave => '保存';

  @override
  String get diagRunLogEmpty => '还没有执行过方案';

  @override
  String diagPlanNumber(String n) {
    return '方案 $n';
  }

  @override
  String get diagSucceeded => '成功';

  @override
  String get diagFailedShort => '没成';

  @override
  String get hostCronDaily => '每天';

  @override
  String get hostCronWeekdays => '工作日';

  @override
  String get hostCronWeekly => '每周';

  @override
  String get hostCronEvery => '每隔一段时间';

  @override
  String get hostCronOnce => '只一次';

  @override
  String get hostCronOwnExpr => '自己写 cron 表达式';

  @override
  String get hostCronSun => '周日';

  @override
  String get hostCronMon => '周一';

  @override
  String get hostCronTue => '周二';

  @override
  String get hostCronWed => '周三';

  @override
  String get hostCronThu => '周四';

  @override
  String get hostCronFri => '周五';

  @override
  String get hostCronSat => '周六';

  @override
  String get hostCronMinutes => '分钟';

  @override
  String get hostCronHours => '小时';

  @override
  String get hostCronDays => '天';

  @override
  String get hostCronBadTime => '时间要写成 09:00 这样';

  @override
  String get hostCronBadEvery => '间隔要写一个大于 0 的数';

  @override
  String get hostCronBadAt => '时刻要写成 2026-12-12 15:00 这样';

  @override
  String get hostCronNoSuchTime => '没有这个时刻';

  @override
  String get hostCronBadExpr => 'cron 表达式要写 5 段：分 时 日 月 星期';

  @override
  String get hostCronNeedCommand => '命令要写';

  @override
  String get hostCronNeedMessage => '送什么话要写';

  @override
  String get hostCronOneLine => '只能写一行';

  @override
  String get hostCronNameTooLong => '名字最多 40 个字';

  @override
  String get hostCronTime => '几点';

  @override
  String get hostCronAddTitle => '加一条定时任务';

  @override
  String get hostCronEditTitle => '改定时任务';

  @override
  String get hostCronName => '名字';

  @override
  String get hostCronNameHint => '比如：看日志';

  @override
  String get hostCronWhen => '什么时候';

  @override
  String get hostCronDay => '星期几';

  @override
  String get hostCronEveryLabel => '每隔';

  @override
  String get hostCronUnit => '单位';

  @override
  String get hostCronAt => '哪天几点';

  @override
  String get hostCronExpr => 'cron 表达式';

  @override
  String get hostCronWhat => '做什么';

  @override
  String get hostCronSendLine => '给 Host 送一句话';

  @override
  String get hostCronRunCommand => '跑一条命令';

  @override
  String get hostCronCommand => '命令';

  @override
  String get hostCronMessage => '送什么话';

  @override
  String get hostCronCommandHint => '在 Host 目录里跑，比如 ./backup.sh';

  @override
  String get hostCronMessageHint => '比如：看看昨天的日志';

  @override
  String get hostCronCommandNote => '出错了才叫醒 Host，不花它的额度';

  @override
  String get hostCronDelete => '删掉';

  @override
  String get hostCronOk => '确定';

  @override
  String get hostOnboardDoes => 'rApp 会：建目录和 8 个说明文件、装 Host 的技能、打开 Host 组件、开出它的终端';

  @override
  String get hostOnboardDone => '上岗了，Host 正在启动';

  @override
  String get hostOnboardTitleWho => '它叫什么';

  @override
  String get hostOnboardTitleWhere => '在哪儿上岗';

  @override
  String get hostOnboardTitleStart => '上岗';

  @override
  String get hostOnboardStepDir => '建目录';

  @override
  String get hostOnboardStepConfig => '写 rapp-host.json 和档案';

  @override
  String get hostOnboardStepDocs => '写 8 个说明文件';

  @override
  String get hostOnboardStepSkills => '装 Host 的技能';

  @override
  String get hostOnboardStepComponent => '打开 Host 组件、开出它的终端';

  @override
  String hostOnboardStepMore(String step, String more) {
    return '$step：$more';
  }

  @override
  String hostOnboardCantRead(String error) {
    return '读不到这台设备：$error';
  }

  @override
  String hostOnboardFailed(String why) {
    return '没上成：$why';
  }

  @override
  String get hostOnboardNoReason => '设备没说为什么';

  @override
  String get hostOnboardFrequencyStale => '巡检频率没写成：rapp-host.json 刚被改过，到设置页再调';

  @override
  String hostOnboardFrequencyFailed(String error) {
    return '巡检频率没写成：$error，到设置页再调';
  }

  @override
  String get hostOnboardHead => '让 Host 上岗';

  @override
  String get hostOnboardClose => '关掉';

  @override
  String get hostOnboardNext => '下一步';

  @override
  String get hostOnboardToSettings => '去设置页 ›';

  @override
  String get hostOnboardRetry => '再试一次';

  @override
  String get hostOnboardStarting => '上岗中';

  @override
  String get hostOnboardGo => '上岗 ›';

  @override
  String get hostOnboardBack => '上一步';

  @override
  String get hostOnboardAvatarPick => '点头像换一张图片，不换就用这个';

  @override
  String get hostOnboardAvatarLater => '上岗后可以在设置页换头像';

  @override
  String get hostOnboardName => '名字';

  @override
  String get hostOnboardCall => '它叫你';

  @override
  String get hostOnboardCallHint => '空着就叫你东家';

  @override
  String get hostOnboardDir => 'Host 目录';

  @override
  String get hostOnboardTool => 'AI 工具';

  @override
  String get hostOnboardReading => '正在读这台设备…';

  @override
  String get hostOnboardFrequency => '巡检频率';

  @override
  String get hostOnboardRestDefault => '其余照默认，上岗后在设置页调';

  @override
  String get hostOnboardSince => '入职';

  @override
  String get hostOnboardSinceHint => '年-月-日';

  @override
  String get hostOnboardVersion => '版本';

  @override
  String get hostOnboardVersionOne => '第 1 版';

  @override
  String get hostOnboardNote => '备注';

  @override
  String get hostOnboardNoteHint => '可以不写';

  @override
  String get hostCardMenuSettings => '设置…';

  @override
  String get hostCardMenuOnboard => '立即上岗';

  @override
  String get hostCardMenuRestart => '重新上岗…';

  @override
  String get hostCardMenuWho => '能力目录';

  @override
  String get hostCardMenuRetire => '下岗…';

  @override
  String get hostCardMenuQuit => '退出';

  @override
  String hostCardMenuQuitQuestion(String name) {
    return 'Host「$name」退出后不再巡检，要重新上岗才回来。它的终端会关掉，正在做的会停下，恢复终端里也不再有它。目录和档案留着。';
  }

  @override
  String hostCardMenuRetireQuestion(String name) {
    return '让$name下岗？它的终端会关掉，正在做的会停下。目录、档案、它开的终端都留着，以后在设备菜单里点『唤醒』就回来。';
  }

  @override
  String get hostCardMenuRetireUnreachable => '没能下岗：连不上这台设备';

  @override
  String get hostCardMenuRetireStale => '没能下岗：组件刚被改过，请再试一次';

  @override
  String hostCardMenuRetireFailed(String why) {
    return '没能下岗：$why';
  }

  @override
  String get hostCardMenuNoHub => '没连上设备';

  @override
  String hostCardMenuTermStayed(String why) {
    return 'Host 已下岗，但它的终端没关掉：$why';
  }

  @override
  String get hostCardMenuQuitOk => '退出';

  @override
  String get hostCardMenuRetireOk => '下岗';

  @override
  String get hostActOk => '好';

  @override
  String get hostActRetry => '重试';

  @override
  String get hostActNoEffect => '没生效';

  @override
  String get hostActRestartOk => '重新上岗';

  @override
  String get hostBadgeSettings => 'Host 设置';

  @override
  String hostBadgeSettingsOf(String name) {
    return '$name 的设置';
  }

  @override
  String get llmSettingsTitle => 'LLM 接入点';

  @override
  String get llmSettingsTest => '测试';

  @override
  String get llmSettingsTesting => '测试中…';

  @override
  String get componentsSourceUnnamedHere => '本机';

  @override
  String get componentsTooOld => '这台设备的 rApp 版本太旧，只有系统资源';

  @override
  String get componentsOffline => '设备离线，开关暂时不能用';

  @override
  String componentsTitle(String name) {
    return '$name 的组件';
  }

  @override
  String get componentsTitleHere => '本机的组件';

  @override
  String get componentsRefusalNotSupported => '这台设备不让从这里改组件';

  @override
  String get componentsRefusalNoService => '本机服务没在运行';

  @override
  String componentsRefusalOther(String error) {
    return '没改成：$error';
  }

  @override
  String get componentsLoadingOffline => '设备离线，读不到组件';

  @override
  String get componentsLoading => '正在读取…';

  @override
  String get componentsStale => '别的设备刚改过，已换成最新的';

  @override
  String get componentsTurningOn => '正在开启…';

  @override
  String get componentsTurningOff => '正在关闭…';

  @override
  String get componentsHowToFix => '怎么改';

  @override
  String get componentsRetry => '重试';

  @override
  String get componentsSettings => '设置 ›';

  @override
  String get componentsSummaryOld => '版本太旧';

  @override
  String get componentsSummaryOffline => '离线';

  @override
  String get componentsSummaryAllOff => '都关着';

  @override
  String componentsSummaryOn(int n) {
    return '$n 个开着';
  }

  @override
  String get componentsDevicesHere => '本机';

  @override
  String get componentsDevicesTitle => '组件';

  @override
  String get componentsNoDevices => '还没有设备';

  @override
  String get componentsDevicesFooter => '组件在各台设备上跑，每台单独开关。';

  @override
  String devicesTabNameState(String name, String state) {
    return '$name，$state';
  }

  @override
  String get devicesTabNoOthers => '还没有其他设备';

  @override
  String get devicesTabOthers => '其他设备';

  @override
  String devicesTabOthersSemantics(String label) {
    return '其他设备：$label';
  }

  @override
  String devicesTabCount(int n) {
    return '$n 台';
  }

  @override
  String get devicesTabHereUpdate => '本机，有新版本';

  @override
  String get devicesTabHere => '本机';

  @override
  String get devicesTabHideAdd => '收起添加设备';

  @override
  String get devicesTabAdd => '添加设备';

  @override
  String get devicesTabReconnect => '重连';

  @override
  String devicesTabPathWeak(String path) {
    return '$path · 网络弱';
  }

  @override
  String get devicesTabRouteAuto => '恢复自动';

  @override
  String get devicesTabForceRelay => '强制走中继';

  @override
  String get devicesTabRemove => '删除设备';

  @override
  String get devicesTabEnterPassword => '输入密码';

  @override
  String get devicesTabNoAppScreens => '这台设备支持文本终端和端口分享，暂不提供应用画面';

  @override
  String get devicesTabNoWindows => '对方没有可共享的窗口';

  @override
  String devicesTabTermsError(String error) {
    return '终端：$error';
  }

  @override
  String get devicesTabDefaultShell => '默认 shell';

  @override
  String get devicesTabNoTerms => '这台设备上现在没有终端会话。';

  @override
  String devicesTabSavedTerms(int n) {
    return '上次没关的 $n 个终端';
  }

  @override
  String get devicesTabRestore => '恢复…';

  @override
  String get devicesTabOpenNew => '新开';

  @override
  String get devicesTabOpenAs => '打开方式';

  @override
  String get devicesTabText => '文本';

  @override
  String get devicesTabPixels => '画面';

  @override
  String get devicesTabOpening => '正在打开终端…';

  @override
  String get devicesTabUnfavorite => '取消常用';

  @override
  String get devicesTabFavorite => '设为常用';

  @override
  String get devicesTabAppProfile => 'app 配置';

  @override
  String devicesTabOpenSemantics(String verb, String name, String state) {
    return '$verb $name，$state';
  }

  @override
  String devicesTabRenameSemantics(String name) {
    return '改名 $name';
  }

  @override
  String get devicesTabPixelsOnly => '只能用画面看';

  @override
  String devicesTabPixelsSemantics(String name, String state) {
    return '画面 $name，$state';
  }

  @override
  String get cardLinesKindCli => '命令行';

  @override
  String get cardLinesKindGui => '图形界面';

  @override
  String get cardLinesSpokenJoin => '，';

  @override
  String get cardLinesFactProgram => '程序';

  @override
  String get cardLinesFactStatus => '状态';

  @override
  String get cardLinesFactTerminal => '终端';

  @override
  String get cardLinesPermission => '等确认';

  @override
  String get cardLinesQuestion => '在提问';

  @override
  String get cardLinesAuth => '要登录';

  @override
  String get cardLinesWaiting => '在等你';

  @override
  String get cardLinesWorking => '在干活';

  @override
  String cardLinesWorkingProgress(int progress) {
    return '在干活 $progress%';
  }

  @override
  String get cardLinesError => '出错';

  @override
  String get cardLinesDone => '完成';

  @override
  String get cardLinesIdle => '空闲';

  @override
  String get cardDetailNote => '备注';

  @override
  String get cardDetailSpokenJoin => '，';

  @override
  String get cardMenuEditLabel => '改标题和备注…';

  @override
  String get cardMenuReset => '还原';

  @override
  String cardMenuResetDone(String title) {
    return '已还原，标题回到 $title';
  }

  @override
  String cardMenuResetFailed(String error) {
    return '还原失败：$error';
  }

  @override
  String get cardMenuDetail => '详情…';

  @override
  String get cardMenuResetWindow => '复位窗口';

  @override
  String get cardMenuOfflineNote => '设备离线，连上后再改';

  @override
  String get cardMenuMenu => '菜单';

  @override
  String get cardQuitQuit => '退出';

  @override
  String get adoptMenuOld => '这台要先升级';

  @override
  String get adoptMenuNoHost => '这台的 Host 没在岗';

  @override
  String get adoptMenuCrew => '本来就归 Host 管';

  @override
  String get adoptMenuRisk => '外部风险卡片不能交给 Host';

  @override
  String get adoptMenuFar => '是别的电脑开的';

  @override
  String get adoptMenuTakeBack => '从 Host 收回';

  @override
  String get adoptMenuHandOver => '交给 Host';

  @override
  String get adoptMenuTakeOver => '接管终端…';

  @override
  String adoptMenuPickerTitle(String name) {
    return '交给 $name 的终端';
  }

  @override
  String get adoptMenuNoTerms => '这台没有开着的终端';

  @override
  String get adoptMenuDone => '完成';

  @override
  String get adoptDragToHost => '放到这里交给 Host';

  @override
  String get adoptDragBack => '放到这里收回';

  @override
  String get inboundDesktop => '桌面';

  @override
  String get inboundUnderMinute => '不到 1 分钟';

  @override
  String inboundSeconds(int n) {
    return '$n 秒';
  }

  @override
  String inboundMinutes(int n) {
    return '$n 分钟';
  }

  @override
  String inboundHours(int n) {
    return '$n 小时';
  }

  @override
  String get inboundFiles => '传文件';

  @override
  String inboundKickFailed(String error) {
    return '断开失败：$error';
  }

  @override
  String inboundHeading(int count) {
    return '正在被接入 · $count';
  }

  @override
  String inboundSpokenWithFiles(String who) {
    return '$who，传文件';
  }

  @override
  String inboundLabeledHeading(int count) {
    return '有标注的会话 · $count';
  }

  @override
  String inboundSpokenLabeled(String spoken) {
    return '有标注，$spoken';
  }

  @override
  String inboundSpokenCard(String name, String kind, String rest) {
    return '正在被接入，$name，$kind，$rest';
  }

  @override
  String get inboundKick => '断开';

  @override
  String get localTermsTitle => '终端';

  @override
  String get localTermsNew => '新建';

  @override
  String get localTermsEmpty => '用 rapp 开的终端，其他设备也能打开';

  @override
  String localTermsMore(int count) {
    return '还有 $count 个';
  }

  @override
  String localTermsOthers(int count) {
    return '其他 $count';
  }

  @override
  String get localTermsExited => '已退出';

  @override
  String localTermsWatching(int count) {
    return '$count 个在看';
  }

  @override
  String get localTermsModel => '模型';

  @override
  String get localServicesConnecting => '连接中…';

  @override
  String get localServicesNotFound => '没找到';

  @override
  String get localServicesOff => '已关';

  @override
  String get localServicesUnreachable => '连不上';

  @override
  String get localServicesHere => '本机';

  @override
  String get localServicesNotSet => '没设置';

  @override
  String get localServicesTitle => '连上的服务';

  @override
  String get localServicesCenter => '中心服务';

  @override
  String get localServicesDirectory => '能力目录 ›';

  @override
  String get localServicesLlm => 'LLM 网关';

  @override
  String get lanStartNoConnectString => '剪贴板里没有连接串';

  @override
  String lanStartAdded(String name) {
    return '已加上 $name';
  }

  @override
  String get lanStartNoDevices => '还没有设备';

  @override
  String get lanStartScan => '扫码添加';

  @override
  String get lanStartPaste => '粘贴连接串';

  @override
  String lanStartConnecting(String name) {
    return '正在连接 $name…';
  }

  @override
  String get lanStartManual => '手动填 ID 和密码';

  @override
  String get lanStartDemo => '看演示';

  @override
  String get lanStartQrNote => '在电脑的 rApp 里能看到二维码';

  @override
  String get lanStartAway => '离开 Wi-Fi 也想连？';

  @override
  String get lanStartSettings => '去设置';

  @override
  String get deviceNameRule => '名字不能为空，不能有控制字符，最长 64 个字符';

  @override
  String get deviceNameOldService => '后台服务版本太旧，更新后再改';

  @override
  String deviceNameFailed(String error) {
    return '没改成：$error';
  }

  @override
  String get deviceNameTitle => '修改本机名';

  @override
  String get deviceNameField => '名字';

  @override
  String get deviceNameNote => '别的设备上看到的就是这个名字。';

  @override
  String get deviceNameSave => '保存';

  @override
  String get deviceAppsTerminals => '终端';

  @override
  String get deviceAppsDesktop => '桌面';

  @override
  String get deviceAppsFavorites => '常用';

  @override
  String get deviceAppsFrequent => '经常打开';

  @override
  String get deviceAppsRunning => '正在运行';

  @override
  String get deviceAppsRecent => '最近打开过';

  @override
  String get deviceAppsOthers => '其他应用';

  @override
  String get deviceAppsNotRunning => '没在运行';

  @override
  String get addDeviceNoConnectString => '剪贴板里没有连接串';

  @override
  String addDeviceAdded(String name) {
    return '已加上 $name';
  }

  @override
  String get addDevicePaste => '粘贴连接串';

  @override
  String get addDeviceScan => '扫码';

  @override
  String addDeviceConnecting(String name) {
    return '正在连接 $name…';
  }

  @override
  String get addDeviceTheirId => '对方的 ID';

  @override
  String get addDeviceTheirIdIp => '对方的 ID@IP';

  @override
  String get addDevicePassword => '密码';

  @override
  String get addDeviceButton => '添加设备';

  @override
  String get addDeviceSettings => '去设置';

  @override
  String get disconnectedReconnect => '重连';

  @override
  String get disconnectedRetrying => '正在重连…';

  @override
  String get disconnectedConnecting => '正在连接';

  @override
  String get disconnectedStop => '停止';

  @override
  String get disconnectedEnd => '结束会话';

  @override
  String get disconnectedPassword => '输入密码';

  @override
  String get lampActive => '活动';

  @override
  String get lampIdle => '空闲';

  @override
  String get lampConnecting => '连接中';

  @override
  String get lampDisconnected => '已断开';

  @override
  String get lampWaiting => '等你';

  @override
  String get lampOffline => '离线';

  @override
  String get lampNotOpened => '未打开';

  @override
  String get appProfileLoadProblem => 'app 配置没有读到，已从空白开始';

  @override
  String get appProfileSaveProblem => 'app 配置没有存上';

  @override
  String get appProfileBuiltin => '内置';

  @override
  String get appProfileMine => '我的';

  @override
  String get appProfileChanged => '内置 + 我改过';

  @override
  String get allowTitle => '谁能用这个端口';

  @override
  String get allowAll => '所有设备';

  @override
  String get allowSome => '只给勾选的设备';

  @override
  String get allowNone => '别的设备连过这台以后才能选';

  @override
  String get allowSave => '保存';

  @override
  String get accessSetupRelay => '接入点';

  @override
  String get accessSetupGo => '接入';

  @override
  String get accessSetupChange => '修改接入';

  @override
  String get accessSetupSet => '设置接入';

  @override
  String get accessSetupNoNetwork => '没有网络权限';

  @override
  String get hintHistoryLabel => '提示和状态';

  @override
  String hintHistoryLabelWith(String text) {
    return '$text，提示和状态';
  }

  @override
  String get hintHistoryInferred => '推断';

  @override
  String hintHistoryRowInferred(String time, String text) {
    return '$time $text，推断';
  }

  @override
  String hintHistoryRowFresh(String time, String text) {
    return '$time $text，新';
  }

  @override
  String hintHistoryRowInferredFresh(String time, String text) {
    return '$time $text，推断，新';
  }

  @override
  String get askOverTitle => '超过多大先问';

  @override
  String get askOverNote => '点开终端里的文件，要下载的比这大就先问你';

  @override
  String askOverSpoken(String mb) {
    return '超过多大先问，$mb MB';
  }

  @override
  String keepMarkRestarted(String time) {
    return '自动重开 $time';
  }

  @override
  String get keepMarkWord => '常驻';

  @override
  String get keepMarkAdopted => '接管';

  @override
  String get deviceOsAndroidTablet => 'Android 平板';

  @override
  String get deviceOsAndroidPhone => 'Android 手机';

  @override
  String get deviceOsUnknown => '系统未知';

  @override
  String get controlsConfirmAgain => '再点一次确认';

  @override
  String get commandFoldShow => '看命令';

  @override
  String get hostSettingsSetUp => '设置 Host';

  @override
  String get hostRolesHead => '职责';

  @override
  String get hostRolePm => '项目经理';

  @override
  String get hostRolePmNone => '没有管的项目';

  @override
  String get hostRolePmPick => '管这些项目';

  @override
  String get hostRoleGardener => '畅想家';

  @override
  String hostRoleGardenerNow(String host, String device) {
    return '现在是 $host · $device，打开就换成这一台';
  }

  @override
  String get hostRolesPlainNote => '都不担任就是普通 Host，不进迷宫';

  @override
  String hostRoleSwitchConfirm(String host, String device) {
    return '换成这一台当畅想家？$host · $device 就不再是了。';
  }

  @override
  String hostRolePmOffConfirm(int n) {
    return '不再当项目经理？它管的 $n 个项目都会去掉。';
  }

  @override
  String get hostMazeHead => '迷宫';

  @override
  String get hostMazeQuota => '额度';

  @override
  String hostMazeQuotaStop(int pct) {
    return '日预算 $pct%';
  }

  @override
  String get hostMazeQuotaOff => '关';

  @override
  String get hostMazeNap => '小睡';

  @override
  String hostMazeNapDesc(int n) {
    return '空闲 $n 分钟后';
  }

  @override
  String hostMazeDream(String start, String end) {
    return '梦境时段 $start–$end';
  }

  @override
  String get hostMazeDreamAuto => '自动';

  @override
  String get hostMazeDreamTitle => '梦境时段';

  @override
  String get hostMazeDreamStart => '开始';

  @override
  String get hostMazeDreamEnd => '结束';

  @override
  String get hostMazeDreamAdapt => '跟着你的作息自动调';

  @override
  String get hostMazeDreamHour => '时';

  @override
  String get hostMazeDreamMinute => '分';

  @override
  String hostMazeDreamLenH(int h) {
    return '$h 小时';
  }

  @override
  String hostMazeDreamLenHM(int h, int m) {
    return '$h 小时 $m 分';
  }

  @override
  String hostMazeDreamLenM(int m) {
    return '$m 分钟';
  }

  @override
  String hostMazeDreamSpan(String length) {
    return '共 $length';
  }

  @override
  String hostMazeDreamOvernight(String length) {
    return '跨夜，共 $length';
  }

  @override
  String get hostMazeDreamSame => '开始和结束不能一样';

  @override
  String hostMazeAwake(String why) {
    return '现在醒着：$why';
  }

  @override
  String get hostMazeCanEnter => '现在可以进迷宫';

  @override
  String get hostMazeInNap => '正在小睡';

  @override
  String get hostMazeInDream => '正在梦境里';

  @override
  String get hostMazeLocked => '担任项目经理或畅想家后才能进迷宫';

  @override
  String get hostMazeStayAwake => '这些时候不睡';

  @override
  String hostMazeDetailsBudget(String maze, String daily, int pct) {
    return '今晚约 $maze token（上周日均 $daily × $pct%）';
  }

  @override
  String hostMazeDetailsSleep(String asleep, String wake) {
    return '近 14 天你大约 $asleep 睡、$wake 起';
  }

  @override
  String get hostMazeDetailsNoSleep => '还没攒够 7 天的作息';

  @override
  String hostMazeDetailsChecks(String headroom, String sub, int terms) {
    return '余力 $headroom · 订阅余量 $sub · 在干活的终端 $terms';
  }

  @override
  String get hostTagPm => '项目经理';

  @override
  String get hostTagGardener => '畅想家';

  @override
  String get hostRolePmNoProjects => '还没有项目';

  @override
  String hostRolePmMoveConfirm(String list) {
    return '这些项目会换成这台管：$list';
  }

  @override
  String hostRolePmMoveItem(String project, String host, String device) {
    return '$project（$host · $device）';
  }

  @override
  String hostMazeDetailsLeft(String left, String used) {
    return '今天的额度还剩约 $left token（已用 $used）';
  }

  @override
  String get hostMazeDetailsLeftYes => '今天的额度还有';

  @override
  String get hostMazeDetailsLeftNo => '今天的额度用完了';

  @override
  String hostMazeDetailsBudgetShare(String maze, String daily, int pct) {
    return '这一份额度约 $maze token（上周日均 $daily × $pct%）';
  }

  @override
  String get addDeviceMaybeOff => '连不上：对方可能关机了';
}
