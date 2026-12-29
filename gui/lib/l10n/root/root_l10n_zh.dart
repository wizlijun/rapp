// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'root_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class RootL10nZh extends RootL10n {
  RootL10nZh([String locale = 'zh']) : super(locale);

  @override
  String hostSettingsFrequencyStop(int n) {
    return '$n 分钟一轮';
  }

  @override
  String hostSettingsPromptStop(int n) {
    return '等 $n 轮';
  }

  @override
  String get hostSettingsPromptNow => '马上报';

  @override
  String get hostSettingsProgramRule => '程序名只能用字母、数字、.、_ 和 -，比如 gemini';

  @override
  String get hostSettingsAgentsMd => '技能写进 AGENTS.md，这个工具要能读它';

  @override
  String hostSettingsCronRunsIn(String dir) {
    return '在 $dir 里跑';
  }

  @override
  String hostSettingsCronEnv(String name, String value) {
    return '环境变量 $name=$value';
  }

  @override
  String hostSettingsCronRun(String command) {
    return '跑 $command';
  }

  @override
  String hostSettingsCronSend(String message) {
    return '送话：$message';
  }

  @override
  String get hostSettingsCronByHost => 'Host 加的';

  @override
  String get hostSettingsCronByYou => '你加的';

  @override
  String get hostSettingsCronLastOk => '上次跑了';

  @override
  String get hostSettingsCronLastError => '上次出错了';

  @override
  String get hostSettingsCronLastSkipped => '上次错过了';

  @override
  String get hostSettingsCronNeverRan => '还没跑过';

  @override
  String get hostSettingsCronWriteFirst => '改过了，先写入再批准';

  @override
  String get hostSettingsCronScriptNote => '批准后，命令里用到的脚本 Host 以后还能改，改了不用再批准';

  @override
  String get hostSettingsWeek0 => '日';

  @override
  String get hostSettingsWeek1 => '一';

  @override
  String get hostSettingsWeek2 => '二';

  @override
  String get hostSettingsWeek3 => '三';

  @override
  String get hostSettingsWeek4 => '四';

  @override
  String get hostSettingsWeek5 => '五';

  @override
  String get hostSettingsWeek6 => '六';

  @override
  String get hostSettingsMonth1 => '1';

  @override
  String get hostSettingsMonth2 => '2';

  @override
  String get hostSettingsMonth3 => '3';

  @override
  String get hostSettingsMonth4 => '4';

  @override
  String get hostSettingsMonth5 => '5';

  @override
  String get hostSettingsMonth6 => '6';

  @override
  String get hostSettingsMonth7 => '7';

  @override
  String get hostSettingsMonth8 => '8';

  @override
  String get hostSettingsMonth9 => '9';

  @override
  String get hostSettingsMonth10 => '10';

  @override
  String get hostSettingsMonth11 => '11';

  @override
  String get hostSettingsMonth12 => '12';

  @override
  String get hostSettingsListComma => '、';

  @override
  String get hostSettingsListSemicolon => '；';

  @override
  String hostSettingsCronEveryRaw(String every) {
    return '每 $every';
  }

  @override
  String get hostSettingsCronOnceADay => '每天一次';

  @override
  String hostSettingsCronEveryDays(int n) {
    return '每 $n 天';
  }

  @override
  String hostSettingsCronEveryHours(int n) {
    return '每 $n 小时';
  }

  @override
  String hostSettingsCronEveryMinutes(int n) {
    return '每 $n 分钟';
  }

  @override
  String hostSettingsCronOnceAtRaw(String at) {
    return '$at 一次';
  }

  @override
  String hostSettingsCronOnceAt(String month, int day, String time) {
    return '$month 月 $day 日 $time 一次';
  }

  @override
  String hostSettingsCronDaily(String times) {
    return '每天 $times';
  }

  @override
  String hostSettingsCronWeekdays(String times) {
    return '工作日 $times';
  }

  @override
  String hostSettingsCronWeekends(String times) {
    return '周末 $times';
  }

  @override
  String hostSettingsCronWeekly(String days, String times) {
    return '每周$days $times';
  }

  @override
  String hostSettingsCronZone(String when, String zone) {
    return '$when（$zone）';
  }

  @override
  String hostSettingsSoulOld(String who) {
    return '灵魂矩阵没写成：$who的 rApp 版本太旧，升级后再写入';
  }

  @override
  String hostSettingsScopeOld(String who) {
    return '范围没写成：$who的 rApp 版本太旧，升级后再写入';
  }

  @override
  String get hostSettingsWhoThisComputer => '这台电脑';

  @override
  String hostSettingsWhoThisOr(String name) {
    return '这台电脑或「$name」';
  }

  @override
  String hostSettingsWhoNamed(String name) {
    return '「$name」';
  }

  @override
  String get hostSettingsWhoThisDevice => '这台设备';

  @override
  String get hostSettingsStale => '已被别处改过，已换成最新的，你的改动还在，再点一次写入';

  @override
  String hostSettingsPartSlow(String part) {
    return '$part写得太慢：可能已经写进去了，过一会儿刷新看看';
  }

  @override
  String hostSettingsPartSlowNotSeen(String part) {
    return '$part写得太慢，还没看到写进去：可能还在写，过一会儿刷新看看';
  }

  @override
  String hostSettingsPartFailed(String part, String why) {
    return '$part没写成：$why';
  }

  @override
  String get hostSettingsPartSoul => '灵魂矩阵';

  @override
  String get hostSettingsPartScope => '范围';

  @override
  String get hostSettingsPartConfig => 'rapp-host.json ';

  @override
  String get hostSettingsPartComponent => '组件设置';

  @override
  String get hostSettingsPartCron => '定时任务';

  @override
  String get hostSettingsPartModels => '模型';

  @override
  String get hostSettingsUnknownError => '未知错误';

  @override
  String get hostSettingsModelsUnconfirmed => 'Host 标的这一版还没确认，确认后才生效';

  @override
  String get hostSettingsModelsConfirmed => '已确认，卡片和派小弟按这一版';

  @override
  String get hostSettingsModelsErrors => '表里有读不懂的行，先改好再确认';

  @override
  String get hostSettingsModelsEmpty => '表里还没有模型，加一个再确认';

  @override
  String get hostSettingsModelsStale => 'Host 刚改过，已刷新';

  @override
  String get hostSettingsModelsNoUses => '还没写';

  @override
  String hostSettingsModelsOld(String who) {
    return '模型没写成：$who的 rApp 版本太旧，升级后再改';
  }

  @override
  String hostSettingsModelProvider(String name, String provider) {
    return '$name（$provider）';
  }

  @override
  String get hostSettingsNotApplied => '没生效';

  @override
  String get hostSettingsApplyOld => '这台设备的 rApp 版本旧，要等下一轮巡检才用上';

  @override
  String get hostSettingsApplyOff => 'Host 没在岗，下次上岗时用上';

  @override
  String get hostSettingsActOld => '这台设备的 rApp 版本太旧，升级后才能用';

  @override
  String get hostSettingsActNoAnswer => '等了很久没有回音';

  @override
  String get hostSettingsBack => '退回了上次的设置，已生效';

  @override
  String get hostSettingsActNoReply => '那台设备没及时回话，可能已经办了，过一会儿看看 Host 卡片';

  @override
  String get hostSettingsActOffline => '这台设备不在线';

  @override
  String get hostSettingsActNoService => '这台电脑的 rApp 服务没在运行';

  @override
  String get hostSettingsActNotTrusted => '这台设备不让你改它的 Host';

  @override
  String get hostSettingsActOffDuty => 'Host 已经下岗了';

  @override
  String get hostSettingsActUnknownDevice => '找不到这台设备';

  @override
  String get hostSettingsActBadRequest => '这台设备看不懂这个请求，可能要升级 rApp';

  @override
  String get hostSettingsActNotSupported => '这台设备不支持 Host';

  @override
  String hostSettingsActFailedCode(String code) {
    return '这台设备没办成（$code）';
  }

  @override
  String hostSettingsWroteInstead(String instead) {
    return '写好了，$instead';
  }

  @override
  String get hostSettingsApplied => '已生效';

  @override
  String get hostSettingsAppliedTold => '已告诉 Host 重读';

  @override
  String get hostSettingsAppliedLater => '新的启动命令要重新上岗后才用上';

  @override
  String hostSettingsAppliedNotes(String head, String notes) {
    return '$head。提醒：$notes';
  }

  @override
  String get hostSettingsBusyWorking => '干活';

  @override
  String get hostSettingsBusyBlocked => '等你确认';

  @override
  String hostSettingsRestartQuestion(String name) {
    return '让$name重新上岗？它的终端会关掉再开，接着刚才的对话，用现在的设置。';
  }

  @override
  String hostSettingsRestartQuestionBusy(String name, String busy) {
    return '让$name重新上岗？它的终端会关掉再开，接着刚才的对话，用现在的设置。它正在$busy，会被打断。';
  }

  @override
  String hostSettingsRestartedNew(String name, String note) {
    return '$name重新上岗了。$note';
  }

  @override
  String get hostSettingsRestartNoResume => '没能接上原来的对话，开了新的';

  @override
  String hostSettingsRestartedResumed(String name) {
    return '$name重新上岗了，接着刚才的对话';
  }

  @override
  String hostSettingsOnboarded(String name) {
    return '$name上岗了';
  }

  @override
  String hostSettingsNotAppliedWhy(String why) {
    return '没生效：$why';
  }

  @override
  String hostSettingsNotSaved(String why) {
    return '没写成：$why';
  }

  @override
  String hostSettingsBackFailed(String why) {
    return '没退回去：$why';
  }

  @override
  String hostProfileOnDutyPct(String pct) {
    return '在岗 $pct';
  }

  @override
  String hostProfileDaysPct(num days, String pct) {
    return '$days 天 $pct';
  }

  @override
  String hostProfileNoDaysPct(String pct) {
    return '— 天 $pct';
  }

  @override
  String hostProfileDrops(num n, num back) {
    return '$n（自己回来 $back）';
  }

  @override
  String hostProfileTimes(String x) {
    return '$x 倍';
  }

  @override
  String get hostProfileOff => '这台设备的 Host 没打开';

  @override
  String get hostProfileOld => '那台设备的 rApp 版本太旧，升级后才看得到档案';

  @override
  String get hostProfileOffline => '那台设备不在线';

  @override
  String get hostProfileNoData => 'Host 刚打开，还没有档案，过一会儿再看';

  @override
  String hostProfileFailed(String why) {
    return '没取到档案：$why';
  }

  @override
  String get modelTierTop => '顶级';

  @override
  String get modelTierStrong => '强';

  @override
  String get modelTierMid => '中';

  @override
  String get modelTierLight => '轻';

  @override
  String get modelTierEffortNone => '不想';

  @override
  String get modelTierEffortLow => '低';

  @override
  String get modelTierEffortMedium => '中';

  @override
  String get modelTierEffortHigh => '高';

  @override
  String get modelTierEffortXhigh => '很高';

  @override
  String get modelTierEffortMax => '最高';

  @override
  String get modelTierUnread => '模型读不到';

  @override
  String modelTierNotInTable(String model) {
    return '$model，对照表里没有这个型号';
  }

  @override
  String modelTierSpokenTier(String tier) {
    return '$tier档';
  }

  @override
  String get modelTierPricey => '贵';

  @override
  String get modelTierSpokenSep => '，';

  @override
  String get projectPmNoCenter => '这台设备没有用中心服务，所以设不了项目经理。\n项目经理记在中心服务上。同一把钥匙、用着同一个中心服务的设备才能设，也才能当。';

  @override
  String get projectPmUnreachable => '现在连不上中心服务，看不到也设不了项目经理。\n连上以后再试一次。';

  @override
  String get projectPmNoHub => 'rApp 还没准备好，过一会儿再试。';

  @override
  String get projectPmNotSameKey => '这台不在这把钥匙下，没设。\n项目经理只能是同一把钥匙下的设备。';

  @override
  String projectPmNotSameKeyNamed(String name) {
    return '$name 不在这把钥匙下，没设。\n项目经理只能是同一把钥匙下的设备。';
  }

  @override
  String get projectPmBadId => '设备号不对，没有设。';

  @override
  String get projectPmNotSet => '没有设成。';

  @override
  String get projectPmKeepsChanging => '中心服务上的设置一直在变，没写成。\n再试一次。';

  @override
  String get trustReadOnly => '只看不改的命令';

  @override
  String get trustReadFile => '读文件';

  @override
  String get trustWriteInDir => '在任务目录里写';

  @override
  String get trustTrustDir => '信任任务目录';

  @override
  String get trustBadFormat => '放行记录的格式不对，当作什么都没放开';

  @override
  String get trustUnreadable => '放行记录读不了，当作什么都没放开';

  @override
  String get trustNotSeen => '这一类还没在记录里出现过，不能放开';

  @override
  String get hostSettingsOtherTool => '其他…';

  @override
  String get hostSoulGroupResponsibility => '权责';

  @override
  String get hostSoulGroupResources => '资源';

  @override
  String get hostSoulGroupMethod => '方法';

  @override
  String get hostSoulGroupExpression => '表达';

  @override
  String get hostSoulAutonomy => '自主';

  @override
  String get hostSoulAutonomy1 => '事事先问';

  @override
  String get hostSoulAutonomy2 => '多问我';

  @override
  String get hostSoulAutonomy3 => '小事自己定';

  @override
  String get hostSoulAutonomy4 => '多数自己定';

  @override
  String get hostSoulAutonomy5 => '都自己定';

  @override
  String get hostSoulJudgment => '分寸';

  @override
  String get hostSoulJudgment1 => '只做交代的';

  @override
  String get hostSoulJudgment2 => '问了再修';

  @override
  String get hostSoulJudgment3 => '顺手修小错';

  @override
  String get hostSoulJudgment4 => '该做的就做';

  @override
  String get hostSoulJudgment5 => '当自己的事';

  @override
  String get hostSoulOwnership => '担责';

  @override
  String get hostSoulOwnership1 => '做不成就交还';

  @override
  String get hostSoulOwnership2 => '再试 1 次';

  @override
  String get hostSoulOwnership3 => '试两种做法';

  @override
  String get hostSoulOwnership4 => '自己绕过去';

  @override
  String get hostSoulOwnership5 => '兜到底';

  @override
  String get hostSoulDelegation => '派出去';

  @override
  String get hostSoulDelegation1 => '都自己干';

  @override
  String get hostSoulDelegation2 => '长活才派';

  @override
  String get hostSoulDelegation3 => '半小时就派';

  @override
  String get hostSoulDelegation4 => '几分钟就派';

  @override
  String get hostSoulDelegation5 => '全派出去';

  @override
  String get hostSoulSpending => '花费';

  @override
  String get hostSoulSpending1 => '能省就省';

  @override
  String get hostSoulSpending2 => '默认便宜的';

  @override
  String get hostSoulSpending3 => '按难度配';

  @override
  String get hostSoulSpending4 => '默认强的';

  @override
  String get hostSoulSpending5 => '舍得花';

  @override
  String get hostSoulParallel => '并行';

  @override
  String get hostSoulParallel1 => '一次一件';

  @override
  String get hostSoulParallel2 => '最多 2 件';

  @override
  String get hostSoulParallel3 => '不相干的并';

  @override
  String get hostSoulParallel4 => '能并就并';

  @override
  String get hostSoulParallel5 => '尽量铺开';

  @override
  String get hostSoulBoldness => '进取';

  @override
  String get hostSoulBoldness1 => '求稳';

  @override
  String get hostSoulBoldness2 => '偏稳';

  @override
  String get hostSoulBoldness3 => '能撤回就做';

  @override
  String get hostSoulBoldness4 => '敢改';

  @override
  String get hostSoulBoldness5 => '大胆改';

  @override
  String get hostSoulDepth => '深挖';

  @override
  String get hostSoulDepth1 => '够用就行';

  @override
  String get hostSoulDepth2 => '交前过一遍';

  @override
  String get hostSoulDepth3 => '自己验一遍';

  @override
  String get hostSoulDepth4 => '查到根上';

  @override
  String get hostSoulDepth5 => '查到底';

  @override
  String get hostSoulNovelty => '尝新';

  @override
  String get hostSoulNovelty1 => '照老办法';

  @override
  String get hostSoulNovelty2 => '败 2 次再换';

  @override
  String get hostSoulNovelty3 => '好的试一次';

  @override
  String get hostSoulNovelty4 => '常试新的';

  @override
  String get hostSoulNovelty5 => '爱尝新';

  @override
  String get hostSoulBrevity => '话少';

  @override
  String get hostSoulBrevity1 => '事事都报';

  @override
  String get hostSoulBrevity2 => '常报';

  @override
  String get hostSoulBrevity3 => '有变化才报';

  @override
  String get hostSoulBrevity4 => '少报';

  @override
  String get hostSoulBrevity5 => '只报出事';

  @override
  String get hostSoulCandor => '直率';

  @override
  String get hostSoulCandor1 => '委婉';

  @override
  String get hostSoulCandor2 => '轻轻提一句';

  @override
  String get hostSoulCandor3 => '有问题就说';

  @override
  String get hostSoulCandor4 => '直说 1 次';

  @override
  String get hostSoulCandor5 => '有话直说';

  @override
  String get hostSoulHumor => '幽默';

  @override
  String get hostSoulHumor1 => '一本正经';

  @override
  String get hostSoulHumor2 => '偶尔轻松';

  @override
  String get hostSoulHumor3 => '带点玩笑';

  @override
  String get hostSoulHumor4 => '说话风趣';

  @override
  String get hostSoulHumor5 => '爱开玩笑';

  @override
  String get aiUsagePlanApi => 'API 按量';

  @override
  String get aiUsagePlanTokensOnly => '只统计 token';

  @override
  String get aiUsagePlanUnknown => '未知';

  @override
  String get aiUsageThirdParty => '第三方';

  @override
  String get aiUsageWindow5h => '5 小时';

  @override
  String get aiUsageWindowWeek => '本周';

  @override
  String aiUsageWindowHours(int n) {
    return '$n 小时';
  }

  @override
  String aiUsageWindowDays(int n) {
    return '$n 天';
  }

  @override
  String get aiUsageWeekdayMon => '周一';

  @override
  String get aiUsageWeekdayTue => '周二';

  @override
  String get aiUsageWeekdayWed => '周三';

  @override
  String get aiUsageWeekdayThu => '周四';

  @override
  String get aiUsageWeekdayFri => '周五';

  @override
  String get aiUsageWeekdaySat => '周六';

  @override
  String get aiUsageWeekdaySun => '周日';

  @override
  String get aiUsageRecovered => '已恢复';

  @override
  String aiUsageResetsIn(String time) {
    return '$time 后恢复';
  }

  @override
  String aiUsageResetsAt(String when) {
    return '$when 恢复';
  }

  @override
  String get aiUsageRecoveredInSentence => '已恢复';

  @override
  String aiUsageResetInMinutes(int m) {
    return '$m 分钟后恢复';
  }

  @override
  String aiUsageResetInHours(int h) {
    return '$h 小时后恢复';
  }

  @override
  String aiUsageResetInHoursMinutes(int h, int m) {
    return '$h 小时 $m 分后恢复';
  }

  @override
  String aiUsageResetAtInSentence(String when) {
    return '$when 恢复';
  }

  @override
  String aiUsageTodayAt(String time) {
    return '今天 $time';
  }

  @override
  String aiUsageTomorrowAt(String time) {
    return '明天 $time';
  }

  @override
  String aiUsageYesterdayAt(String time) {
    return '昨天 $time';
  }

  @override
  String aiUsageMinutesAgo(int n) {
    return '$n 分钟前';
  }

  @override
  String aiUsageHoursAgo(int n) {
    return '$n 小时前';
  }

  @override
  String aiUsageDaysAgo(int n) {
    return '$n 天前';
  }

  @override
  String get aiUsageJustNow => '刚刚';

  @override
  String get aiUsageCurrencyUsd => '美元';

  @override
  String get aiUsageCurrencyCny => '人民币';

  @override
  String get aiUsageCurrencyJpy => '日元';

  @override
  String aiUsageAbout(String amount) {
    return '约$amount';
  }

  @override
  String aiUsagePaidAndEquiv(String paid, String equiv) {
    return '实付 $paid · 折算 $equiv';
  }

  @override
  String aiUsageFeeTimes(String fee, String times) {
    return '月费 $fee · 约 $times 倍';
  }

  @override
  String aiUsageQuotaNotLinked(String name) {
    return '$name 未接入额度';
  }

  @override
  String aiUsageQuotaLeft(String name, int left) {
    return '$name 剩 $left%';
  }

  @override
  String aiUsageQuotaLeftModel(String name, int left, String model) {
    return '$name 剩 $left%（$model）';
  }

  @override
  String aiUsageQuotaLine(String parts) {
    return '额度 $parts';
  }

  @override
  String aiUsageOfflineAsOf(String time) {
    return '离线 · 截至 $time';
  }

  @override
  String get aiUsageCounting => '统计中…';

  @override
  String aiUsageTodayTasks(int n) {
    return '今天 $n 个任务';
  }

  @override
  String aiUsageWorkTime(String hours) {
    return '工时 $hours';
  }

  @override
  String aiUsageBusyTime(String hours) {
    return '忙碌 $hours';
  }

  @override
  String aiUsageByModel(String parts) {
    return '按模型：$parts';
  }

  @override
  String aiUsageNeedHead(String name, String window, int used) {
    return '$name $window额度用了 $used%';
  }

  @override
  String aiUsageNeedHeadModel(String name, String model, String window, int used) {
    return '$name $model $window额度用了 $used%';
  }

  @override
  String aiUsageRunsOutIn(int n) {
    return '照现在的速度约 $n 分钟后用完';
  }

  @override
  String aiUsageNeedWithTail(String head, String tail, String where) {
    return '$head，$tail$where';
  }

  @override
  String aiUsageNeedShared(String names) {
    return '（$names 共用）';
  }

  @override
  String aiUsageNeedOne(String name) {
    return '（$name）';
  }

  @override
  String get aiUsageNameSep => '、';

  @override
  String get loadHeatNormal => '正常';

  @override
  String get loadHeatHot => '偏热';

  @override
  String get loadHeatSerious => '严重';

  @override
  String get loadHeatCritical => '危急';

  @override
  String get loadMemory => '内存';

  @override
  String get loadDisk => '磁盘';

  @override
  String get loadHeat => '热度';

  @override
  String get loadBattery => '电池';

  @override
  String loadFree(String pct) {
    return '剩 $pct';
  }

  @override
  String get loadPluggedIn => '接着电源';

  @override
  String get sharesOffline => '离线，读不到它的端口';

  @override
  String get sharesRelayDown => '中继连不上，读不到它的端口';

  @override
  String get sharesOldVersion => '对方的 rApp 还不支持分享端口';

  @override
  String get sharesPolicy => '对方的策略不允许远程设置';

  @override
  String get sharesLimit => '最多分享 64 个端口';

  @override
  String get sharesBadPort => '端口号是 1 到 65535 的数字';

  @override
  String get sharesNoService => '本机的 rApp 服务没有在运行';

  @override
  String sharesError(String error) {
    return '出错了：$error';
  }

  @override
  String get cmTitle => 'rApp 连接管理';

  @override
  String cmServiceDown(String error) {
    return '服务未运行（$error）';
  }

  @override
  String get cmNoSessions => '没有会话，5 秒后关闭';

  @override
  String get cmDisconnect => '断开';

  @override
  String cmDisconnectFailed(String error) {
    return '断开失败：$error';
  }

  @override
  String get accessLogPathLan => '局域网';

  @override
  String get accessLogPathDirect => '直连';

  @override
  String get accessLogPathRelay => '中继';

  @override
  String get accessLogStarted => '开始';

  @override
  String get accessLogTakenOverByOther => '被另一台设备接管';

  @override
  String accessLogTakenOverBy(String by) {
    return '被 $by 接管';
  }

  @override
  String get accessLogElevated => '这个窗口以管理员身份运行，这台电脑没装系统服务，不能远程操作';

  @override
  String accessLogInputBlocked(String by) {
    return '输入被挡：$by 正在操作';
  }

  @override
  String get accessLogAnotherDevice => '另一台设备';

  @override
  String accessLogRefused(String reason) {
    return '拒绝：$reason';
  }

  @override
  String accessLogFailed(String result) {
    return '失败：$result';
  }

  @override
  String get accessLogUnlock => '输入了系统密码';

  @override
  String get accessLogAutoLock => '远程 app 都已关闭，已自动锁屏';

  @override
  String accessLogAutoLockFailed(String error) {
    return '自动锁屏失败：$error';
  }

  @override
  String get accessLogNoLockOn => '打开了「不锁屏」';

  @override
  String get accessLogNoLockOff => '关掉了「不锁屏」';

  @override
  String accessLogNoLockRefused(String reason) {
    return '拒绝改「不锁屏」：$reason';
  }

  @override
  String accessLogNoLockHoldFailed(String error) {
    return '没能保持唤醒：$error';
  }

  @override
  String accessLogWhoNamed(String name, String peer) {
    return '$name（自称）· $peer';
  }

  @override
  String get accessLogListApps => '（列出应用）';

  @override
  String get accessLogDesktop => '桌面';

  @override
  String get accessLogDesktopOther => '桌面（其他屏）';

  @override
  String get accessLogEnded => '结束';

  @override
  String get accessLogKicked => '被断开';

  @override
  String accessLogDropped(String reason) {
    return '中断：$reason';
  }

  @override
  String accessLogSecs(int secs) {
    return '$secs秒';
  }

  @override
  String accessLogMinSecs(int m, String s) {
    return '$m分$s秒';
  }

  @override
  String accessLogHourMins(int h, String m) {
    return '$h时$m分';
  }

  @override
  String get logViewFieldPeer => '来源地址';

  @override
  String get logViewFieldPath => '路径';

  @override
  String get logViewFieldReason => '原因';

  @override
  String get logViewFieldSession => '会话';

  @override
  String get logViewFieldDuration => '时长';

  @override
  String get logViewFieldDevice => '设备';

  @override
  String get logViewFieldName => '名称';

  @override
  String get logViewFieldResult => '结果';

  @override
  String get logViewFieldError => '错误';

  @override
  String get logViewFieldMessage => '消息';

  @override
  String get logViewRefused => '拒绝';

  @override
  String get logViewMapRefused => '端口映射被拒绝';

  @override
  String logViewLocalPort(String port) {
    return '本地 $port';
  }

  @override
  String logViewPort(String port) {
    return '端口 $port';
  }

  @override
  String get logViewForwardRefused => '端口转发被拒绝';

  @override
  String get logViewRelayRevoked => '中继撤销了本机';

  @override
  String get logViewRequest => '请求';

  @override
  String get logViewRequestFailed => '请求失败';

  @override
  String get logViewTrustRefused => '信任被拒绝';

  @override
  String get logViewTrust => '信任';

  @override
  String get logViewRouteFailed => '路由失败';

  @override
  String get logViewRelay => '中继';

  @override
  String get logViewRelayError => '出错';

  @override
  String get logViewSessionStart => '会话开始';

  @override
  String get logViewSessionEnd => '会话结束';

  @override
  String get logViewTermInputs => '终端输入';

  @override
  String logViewTimes(int n) {
    return '$n 次';
  }

  @override
  String get logViewServiceStart => '服务启动';

  @override
  String get logViewServiceStop => '服务停止';

  @override
  String get logViewUpdateCheck => '检查更新';

  @override
  String get logViewUpdateAvailable => '有新版本';

  @override
  String get logViewUpToDate => '已是最新';

  @override
  String get logViewUpdateCheckFailed => '检查更新失败';

  @override
  String get logViewUpdateFailed => '更新失败';

  @override
  String get logViewUpdateApplied => '更新已安装';

  @override
  String logViewOffline(String name) {
    return '$name 离线';
  }

  @override
  String logViewOnline(String name) {
    return '$name 上线';
  }

  @override
  String get logViewOpened => '已打开';

  @override
  String get logViewClosed => '已关闭';

  @override
  String get logViewWorkerExit => 'worker 退出';

  @override
  String logViewExitCode(String code) {
    return '代码 $code';
  }

  @override
  String logViewRepeated(int n) {
    return '（又重复 $n 次）';
  }

  @override
  String logViewSecs(int n) {
    return '$n 秒';
  }

  @override
  String get diagModelNotSupported => '这台设备上还不能做资源诊断（现在只支持 macOS 和 Linux）';

  @override
  String get diagModelNoTool => '这台电脑上没找到 AI 工具（Claude Code、Codex、OpenCode、Antigravity）';

  @override
  String get diagModelOld => '这台设备的 rApp 版本太旧，升级后才能用资源诊断';

  @override
  String get diagModelNotTrusted => '资源诊断只给拿着同一把钥匙的设备用';

  @override
  String get diagModelTermName => '资源诊断';

  @override
  String get diagModelOffline => '这台设备不在线';

  @override
  String get diagModelServiceNotRunning => '这台电脑的 rApp 服务没在运行';

  @override
  String get diagModelHubNotRunning => '没连上，等连上再试';

  @override
  String get diagModelNameTaken => '这台设备上已经有一个同名的终端，过一会儿再试';

  @override
  String get diagModelUnknownDevice => '找不到这台设备';

  @override
  String get diagModelNotDone => '没办成';

  @override
  String get diagModelAiTool => 'AI 工具';

  @override
  String get diagModelNoReply => '没有回音';

  @override
  String get diagModelByCli => '在命令行确认的';

  @override
  String diagModelByRemote(String who) {
    return '从 $who 点的';
  }

  @override
  String get diagModelAnotherDevice => '别的设备';

  @override
  String get diagModelByApp => '在 rApp 里点的';

  @override
  String diagModelPaused(String jobs) {
    return '停了：$jobs';
  }

  @override
  String diagModelAlreadyOff(String jobs) {
    return '本来就停着：$jobs';
  }

  @override
  String diagModelJobs(String jobs) {
    return '定时任务：$jobs';
  }

  @override
  String get diagModelNoReason => '原因没写';

  @override
  String get diagModelListSep => '、';

  @override
  String get diagModelPartSep => '；';

  @override
  String diagModelJobWord(String name, String id) {
    return '$name（$id）';
  }

  @override
  String llmApiProbeOk(int ms, String apps) {
    return '已连通 · $ms ms · $apps';
  }

  @override
  String get llmApiNoApps => '没有小 API';

  @override
  String get llmApiListSep => '、';

  @override
  String get llmApiBadAddress => '接入点不是有效的地址';

  @override
  String get llmApiNoKey => '还没有填 key';

  @override
  String get llmApiWrongKey => 'key 不对';

  @override
  String get llmApiNotGateway => '这个地址上不是 rapp-llm 网关';

  @override
  String llmApiGatewayStatus(int status, String code) {
    return '网关返回 $status$code';
  }

  @override
  String llmApiNoAnswerIn(int secs) {
    return '$secs 秒没有回应';
  }

  @override
  String llmApiCantConnect(String error) {
    return '连不上：$error';
  }

  @override
  String get llmApiTls => 'TLS 握手失败';

  @override
  String llmApiError(String error) {
    return '出错：$error';
  }

  @override
  String get llmApiNotSetUp => '没有设置 LLM 接入点';

  @override
  String get llmApiTimeout => 'LLM 没有及时回应';

  @override
  String get llmApiUnreachable => '连不上 LLM 接入点';

  @override
  String get llmApiDropped => 'LLM 中途断开';

  @override
  String get llmApiFailed => 'LLM 出错';

  @override
  String get llmApiWrongEndpointKey => 'LLM 接入点的 key 不对';

  @override
  String get llmApiNoFeature => 'LLM 网关没有这个功能';

  @override
  String get llmApiNoModel => 'LLM 网关连不上模型';

  @override
  String get llmApiBusy => 'LLM 正忙（限流）';

  @override
  String llmApiFailedStatus(int status) {
    return 'LLM 出错（$status）';
  }

  @override
  String llmApiLearnKeep(String observed) {
    return '不改：$observed';
  }

  @override
  String get appsSyncLabel => '我的 app 配置';

  @override
  String get hostCallDocLabel => 'Host 怎么叫你';

  @override
  String get needsQuietLabel => '忽略的提醒';

  @override
  String get panesSyncLabel => '布局';

  @override
  String get workspaceSyncLabel => '项目和常用';

  @override
  String get inputsSyncLabel => '输入历史';

  @override
  String get rulesSyncLabel => '状态规则';

  @override
  String get pinsSyncLabel => '钉住的文字';

  @override
  String get shareLinkDocLabel => '分享外链';

  @override
  String get shareLinkDocNever => '永久';

  @override
  String shareLinkDocDays(int days) {
    return '$days 天';
  }

  @override
  String get stateConfigBadUrl => '地址要以 http:// 或 https:// 开头';

  @override
  String get serviceWatchRelay => '中继';

  @override
  String get serviceWatchCenter => '中心服务';

  @override
  String get serviceWatchShareLink => '分享外链服务';

  @override
  String get serviceWatchRelayEffect => '走中继的设备暂时连不上；同一局域网的照常用';

  @override
  String get serviceWatchCenterEffect => '设置和记录暂时不同步；本机的照常用';

  @override
  String get serviceWatchShareLinkEffect => '暂时生成不了外链；其他照常用';

  @override
  String get serviceWatchCauseTimeout => '连接超时';

  @override
  String get serviceWatchCauseRefused => '拒绝连接';

  @override
  String get serviceWatchCauseKey => '证书或 key 不对';

  @override
  String get serviceWatchCauseDns => 'DNS 解析失败';

  @override
  String get serviceWatchCauseUnknown => '原因不明';

  @override
  String serviceWatchHttpStatus(int status) {
    return '服务回了 HTTP $status';
  }

  @override
  String get serviceWatchNoAnswer => '没有回应';

  @override
  String serviceWatchDown(String service, String where, String effect) {
    return '$service连不上（$where），$effect';
  }

  @override
  String serviceWatchLocalDown(String where, String effect) {
    return '本机的服务连不上中继（$where），$effect';
  }

  @override
  String serviceWatchWhere(String addr, String cause) {
    return '$addr，$cause';
  }

  @override
  String serviceWatchRecovered(String service) {
    return '$service恢复了';
  }

  @override
  String get serviceWatchListSep => '、';

  @override
  String get serviceWatchAffectedNone => '受影响的设备：现在没有';

  @override
  String serviceWatchAffectedDevices(String devices) {
    return '受影响的设备：$devices';
  }

  @override
  String get serviceWatchAffectedCenter => '受影响的：同步、需要你的提醒、设备名字';

  @override
  String get serviceWatchAffectedShareLink => '受影响的：生成外链';

  @override
  String get serviceWatchRetryShareLink => '你下次生成外链时再试，或者点「重试」';

  @override
  String serviceWatchRetryAt(String time, int secs) {
    return '正在重试，下一次 $time（$secs 秒后）';
  }

  @override
  String get serviceWatchRetrying => '正在自动重试';

  @override
  String serviceWatchDownSince(String time) {
    return '从 $time 起连不上';
  }

  @override
  String get serviceWatchNeverConnected => '这次打开 rApp 以后还没连上过';

  @override
  String serviceWatchLastOk(String time) {
    return '最后一次连上：$time';
  }

  @override
  String get demoHubRefusal => '演示里没有这一项';

  @override
  String get demoHubStudioMac => '工作室 Mac';

  @override
  String get demoHubHomeComputer => '家里的主机';

  @override
  String get demoHubTermDeploy => '发布';

  @override
  String get demoHubTermTests => '测试';

  @override
  String get demoHubTermNotes => '笔记';

  @override
  String demoHubTermNumbered(int n) {
    return '终端 $n';
  }

  @override
  String get demoModeBar => '演示 · 没有连真的电脑';

  @override
  String get demoModeExit => '退出';

  @override
  String get demoTermShellIntro => '这是演示，命令不会真的执行';

  @override
  String get demoTermShellHelpHint => '输入 help 看能试什么';

  @override
  String get demoTermHelpLs => '看文件';

  @override
  String get demoTermHelpCat => '看 todo.txt';

  @override
  String get demoTermHelpEcho => '原样显示';

  @override
  String get demoTermHelpDate => '现在几点';

  @override
  String get demoTermHelpClear => '清屏';

  @override
  String get demoTermTodo1 => '备份照片';

  @override
  String get demoTermTodo2 => '给路由器升级';

  @override
  String get demoTermTodo3 => '写周报';

  @override
  String demoTermNoCommand(String command) {
    return '演示里没有这个命令：$command';
  }

  @override
  String demoTermTestsTotal(int n) {
    return '共 $n 项';
  }

  @override
  String get demoTermSuiteCart => '购物车';

  @override
  String get demoTermSuiteCheckout => '结算';

  @override
  String get demoTermSuiteCoupons => '优惠券';

  @override
  String get demoTermSuiteSignIn => '登录';

  @override
  String get demoTermSuiteSearch => '搜索';

  @override
  String get demoTermSuiteOrders => '订单';

  @override
  String get demoTermSuiteAddresses => '地址';

  @override
  String get demoTermSuiteRefunds => '退款';

  @override
  String demoTermSuiteCount(int n) {
    return '$n 项';
  }

  @override
  String get demoTermTestsRunning => '正在跑测试';

  @override
  String demoTermTestsPassedMsg(int n) {
    return '$n 项测试全部通过';
  }

  @override
  String demoTermTestsPassedLine(int n) {
    return '$n 项全部通过';
  }

  @override
  String get demoTermDeployBuilt => '打包完成';

  @override
  String get demoTermDeployChecked => '检查通过';

  @override
  String get demoTermDeployAsk => '要发布到测试环境吗？';

  @override
  String get demoTermDeployHowToAnswer => '输入 y 发布，n 取消';

  @override
  String get demoTermDeployPrompt => '回答：';

  @override
  String get demoTermDeploying => '正在发布';

  @override
  String get demoTermDeployed => '已发布到测试环境';

  @override
  String get demoTermDeployCancelled => '已取消';

  @override
  String get demoTermDeployingLine => '正在发布…';

  @override
  String get demoTermDeployCancelledLine => '已取消，什么都没发布';

  @override
  String get demoTermDeployYesOrNo => '请输入 y 或 n';

  @override
  String get fromListGone => '文件已经不在了';

  @override
  String get fromListNotShared => '没有分享出去';

  @override
  String get fromListFolderNotOpened => '没有打开文件夹';

  @override
  String get fromListDeleteAsk => '删掉本机这一份？';

  @override
  String get fromListDelete => '删除';

  @override
  String get fromListNotDeleted => '没有删掉';

  @override
  String get fromListShare => '分享';

  @override
  String get fromListSentHere => '送来的';

  @override
  String get fromListOpen => '打开';

  @override
  String get fromListShareFile => '分享文件';

  @override
  String get fromListReveal => '显示位置';

  @override
  String fromListMore(int n) {
    return '还有 $n 个';
  }

  @override
  String get fromListTitle => '取到本机的文件';

  @override
  String get fromListEmpty => '还没有从别的设备取来的文件';

  @override
  String get fromListClearAsk => '清空取来和送来的文件？原设备上的不动';

  @override
  String get fromListClear => '清空';

  @override
  String get fromListSomeNotDeleted => '有些文件没有删掉';

  @override
  String historyListDate(int month, int day, String time) {
    return '$month月$day日 $time';
  }

  @override
  String get historyListSearchHint => '搜索输入过的内容';

  @override
  String get historyListScopeSession => '这个会话';

  @override
  String get historyListScopeHost => '这台主机';

  @override
  String get historyListScopeAll => '全部';

  @override
  String get historyListEmpty => '还没有输入记录';

  @override
  String get historyListNoMatch => '没有匹配的记录';

  @override
  String historyListShowMore(int n) {
    return '再显示 $n 条';
  }

  @override
  String get historyListPut => '放进输入框';

  @override
  String get historyListPutOriginal => '原话放进输入框';

  @override
  String get historyListCopyOriginal => '复制原话';

  @override
  String get historyListCopy => '复制到本机';

  @override
  String get historyListAddPhrase => '加到常用语';

  @override
  String get historyListRemove => '从记录里去掉';

  @override
  String historyListMoreLines(int n) {
    return '+$n 行';
  }

  @override
  String get historyListPhraseBadge => '常用语';

  @override
  String get historyListDraftBadge => '没发出';

  @override
  String get historyListMoreActions => '更多操作';

  @override
  String inputRecorderNotWritten(String why) {
    return '输入记录没写进去：$why';
  }

  @override
  String get inputRecorderNoDeviceId => '还不知道这台设备的 id';

  @override
  String get posReporterFailDenied => '没给 rApp 定位权限';

  @override
  String get posReporterFailOffMac => '这台 Mac 的定位服务关着';

  @override
  String get posReporterFailOffPhone => '手机的定位服务关着';

  @override
  String get posReporterFailTimeout => '15 秒没定到，换个地方再试';

  @override
  String get posReporterFailError => '定位出了错，过一会儿再试';

  @override
  String get posReporterIdle => '点一下卡片就会记下位置';

  @override
  String posReporterSent(String time, String where) {
    return '$time 记下：$where';
  }

  @override
  String posReporterSame(String time, String where) {
    return '$time 看过，还在：$where';
  }

  @override
  String posReporterQueued(String time, int count) {
    return '$time 记下了，还没交给中心服务（攒了 $count 条）';
  }

  @override
  String get posReporterOldCenter => '中心服务还不认位置，先升级中心服务';

  @override
  String posReporterFailed(String reason) {
    return '取不到位置：$reason';
  }

  @override
  String posReporterNoPlace(String lat, String lon) {
    return '$lat, $lon（查不出地名）';
  }

  @override
  String posReporterFetchFailed(String reason) {
    return '位置没取到：$reason';
  }

  @override
  String get posSettingsRowOffNote => '打开后，你点卡片时顺带记下所在位置，交给中心服务。30 分钟最多记一次，没挪地方不重复交。';

  @override
  String get posSettingsRowSection => '位置';

  @override
  String get posSettingsRowSwitch => '汇报位置';

  @override
  String get posSettingsRowOpenSettings => '去设置';

  @override
  String get connectTextNone => '剪贴板里没有连接串';

  @override
  String get connectTextIncomplete => '连接串不完整，请重新复制';

  @override
  String get connectTextTooNew => '这个连接串要更新 rApp 才能用';

  @override
  String get connectTextBadPassword => '密码已经改过，请向对方要新的连接串';

  @override
  String connectTextSavedBefore(String name) {
    return '$name 以前加过，现在登录不上：先删除这台设备，再粘贴一次';
  }

  @override
  String connectTextUnreachable(String name) {
    return '连不上 $name：要和它在同一个局域网，并且它的 rApp 在运行';
  }

  @override
  String get connectQrHint => '用另一台设备的 rApp 扫一下就能加上。它等同于密码，别让别人拍到';

  @override
  String get connectQrNotRapp => '这不是 rApp 的设备码';

  @override
  String get connectQrTitle => '扫码加上这台设备';

  @override
  String get quickPrefsKeepUnreadable => '快捷区设置文件读不了，也挪不开，原样留着';

  @override
  String get quickPrefsKeepNewer => '快捷区设置文件是更新的版本写的，原样留着';

  @override
  String get trayMenuShow => '显示 rApp';

  @override
  String get trayMenuQuit => '退出';

  @override
  String get trayMenuNoSessions => '没有打开的会话';

  @override
  String trayMenuHostOffline(String host) {
    return '$host（离线）';
  }

  @override
  String trayMenuSessionDisconnected(String title) {
    return '$title（已断开）';
  }

  @override
  String get mainCmTitle => 'rApp 连接管理';

  @override
  String mainHubNotFound(String bin) {
    return 'rapp-hub not found in $bin（可用 RAPP_BIN_DIR 指定）';
  }

  @override
  String get mainNoService => '找不到 rapp-service';

  @override
  String get mainQuitTitle => '退出 rApp？';

  @override
  String mainQuitBody(int n) {
    return '还有 $n 个远程窗口，退出后都会断开。';
  }

  @override
  String get mainQuitOk => '退出';

  @override
  String get mainUpgradeTitle => '升级 rApp？';

  @override
  String mainUpgradeBody(int n) {
    return '还有 $n 个远程窗口，升级时会断开。';
  }

  @override
  String get mainUpgradeOk => '升级';

  @override
  String mainMobileNoDataDir(String error) {
    return '找不到数据目录：$error';
  }

  @override
  String mainMobileHubFailed(String error) {
    return 'hub 起不来：$error';
  }

  @override
  String updateCurrent(String version) {
    return '当前 $version';
  }

  @override
  String get updateDevBuild => '开发构建，不检查更新';

  @override
  String get updateChecking => '正在检查';

  @override
  String updateDownloading(String version, int percent) {
    return '正在下载 $version（$percent%）';
  }

  @override
  String updateInstalling(String version) {
    return '正在安装 $version';
  }

  @override
  String get updateByInstaller => '由安装 rApp 的账户升级';

  @override
  String get updateNeedsReinstall => '这一版要重新运行一次安装包，才能在终端里用 rapp 命令';

  @override
  String updateFailed(String error) {
    return '升级没有完成：$error';
  }

  @override
  String updateSkipped(String version) {
    return '$version 先不装';
  }

  @override
  String get updateNeedsAdmin => '这次需要管理员密码';

  @override
  String get updateNewSignature => '这一版换了签名，装上以后要重新授权屏幕录制和辅助功能';

  @override
  String updateReadyAuto(String version) {
    return '$version 已下载，10 分钟没人操作时会自动装好';
  }

  @override
  String updateReady(String version) {
    return '$version 已下载';
  }

  @override
  String updateNewVersion(String version) {
    return '有新版本 $version';
  }

  @override
  String get updateUpToDate => '已是最新';

  @override
  String get androidUpdateInstallNote => '系统可能要你勾选一项风险提示、输入锁屏密码。装完会回到桌面，请再打开 rApp。';

  @override
  String androidUpdateCurrent(String version) {
    return '当前 $version';
  }

  @override
  String get androidUpdateUpToDate => '已是最新';

  @override
  String get androidUpdateChecking => '正在检查';

  @override
  String androidUpdateAvailable(String version, String size) {
    return '有新版本 $version（$size MB）';
  }

  @override
  String androidUpdateDownloading(String version, int percent) {
    return '正在下载 $version · $percent%';
  }

  @override
  String get androidUpdateNeedsPermission => '需要允许 rApp 安装应用';

  @override
  String androidUpdateReady(String version) {
    return '$version 已下载';
  }

  @override
  String androidUpdateInstalling(String version) {
    return '正在安装 $version';
  }

  @override
  String get androidUpdateDownloadFailed => '下载失败';

  @override
  String get androidUpdateHashMismatch => '校验不对';

  @override
  String get androidUpdateRejected => '被系统拒绝';

  @override
  String get androidUpdateCheckFailed => '检查失败';

  @override
  String get androidVoiceDenied => '需要麦克风权限';

  @override
  String get androidVoiceUnavailable => '语音识别暂时不可用，请重试，或用输入法上的语音键';

  @override
  String get androidVoiceLanguageHint => '识别语言跟随系统，系统语言里有中文就用中文。用的是系统自带的识别服务';

  @override
  String get androidVoiceXasrLanguageHint => '现在用系统识别；在设置的「语音识别」里下载离线模型后，改在本机识别中文和英文';

  @override
  String get labelsTitleOneLine => '标题只能是一行';

  @override
  String labelsTitleTooLong(int max) {
    return '标题最多 $max 个字';
  }

  @override
  String get labelsNoteBadCharacter => '备注里有不能显示的字符';

  @override
  String labelsNoteTooLong(int max) {
    return '备注最多 $max 个字';
  }

  @override
  String get dataRelocateSamePlace => '已经是这个位置';

  @override
  String get dataRelocateNested => '新位置不能在当前数据目录里面，也不能包着它';

  @override
  String get dataRelocateNotEmpty => '这个文件夹里已经有别的东西，选一个空文件夹';

  @override
  String dataRelocateCopyFailed(String error) {
    return '复制没成功：$error';
  }

  @override
  String dataRelocateChangeFailed(String error) {
    return '没改成：$error';
  }

  @override
  String dataRelocateDone(String path) {
    return '数据目录已改到 $path，服务已重启';
  }

  @override
  String dataRelocateDoneNoRestart(String path, String error) {
    return '数据目录已改到 $path，服务没重启成功：$error';
  }

  @override
  String get permissionsScreenRecording => '屏幕录制';

  @override
  String get permissionsScreenRecordingPurpose => '把这台电脑上 app 窗口的画面传给另一台电脑';

  @override
  String get permissionsAccessibility => '辅助功能';

  @override
  String get permissionsAccessibilityPurpose => '让另一台电脑的鼠标键盘操作这里的 app，并移动窗口、使用菜单';

  @override
  String get permissionsNoDisplay => '这台电脑没有接显示器，画面出不来；文本终端和端口共享不受影响';

  @override
  String get permissionsSessionDisconnected => '这台电脑的桌面不在本机屏幕上（远程桌面断开，或被别的用户切走了）';

  @override
  String get permissionsNotInteractive => '这台电脑还没有登录的桌面';

  @override
  String get permissionsOtherUser => '别的用户正在使用这台电脑';

  @override
  String get permissionsListSeparator => '、';

  @override
  String permissionsRemoteHint(String host, String permissions) {
    return '「$host」缺少 $permissions 权限。请在那台电脑上打开 rApp，在 本机 › 权限 里点「打开系统设置」。';
  }

  @override
  String get hubFfiRunning => 'hub 已经在运行';

  @override
  String get hubFfiBadArguments => 'hub 的参数不对';

  @override
  String get hubFfiInternalError => 'hub 内部出错（-4）';

  @override
  String get hubFfiWipeUnfinished => '上一次清除没做完';

  @override
  String hubFfiStartFailed(int code) {
    return 'hub 起不来（$code）';
  }

  @override
  String get hubFfiExited => 'hub 已退出';

  @override
  String hubFfiRefused(int code) {
    return 'hub 不收这一行（$code）';
  }

  @override
  String hubFfiOpenFailed(String library, String error) {
    return '打不开 $library：$error';
  }

  @override
  String get hubClientLoginWindow => '登录窗口';

  @override
  String get hubClientOtherAccount => '另一个账户';

  @override
  String get hubClientNoAnswer => '没有回应';

  @override
  String get hubClientNotDone => '没有成功';

  @override
  String get platformCapsKeystore => '系统密钥库';

  @override
  String get platformCapsCredentialManager => '凭据管理器';

  @override
  String get platformCapsKeychain => '钥匙串';

  @override
  String serviceControlConfigFailed(String error) {
    return '服务配置没写成功：$error';
  }

  @override
  String serviceControlCommandFailed(String error) {
    return '服务命令没执行成功：$error';
  }

  @override
  String get componentStatusUnsupported => '这台设备不支持';

  @override
  String get componentStatusStarting => '正在开启…';

  @override
  String get componentStatusRunning => '运行中';

  @override
  String get componentStatusDegraded => '部分可用';

  @override
  String get componentStatusError => '出错';

  @override
  String get componentStatusOff => '关';

  @override
  String get rtSpotsDocLabel => '圆桌上座位的摆法';

  @override
  String get ownerFaceSection => '你的头像';

  @override
  String get ownerFaceNote => '圆桌上你的座位显示它，你的几台设备都一样。';

  @override
  String get ownerFaceNone => '还没有。座位上显示你名字的第一个字。';

  @override
  String get ownerFacePick => '选一张图';

  @override
  String get ownerFaceChange => '换一张';

  @override
  String get ownerFaceClear => '清掉';

  @override
  String get ownerFaceNotPicture => '这不是图片';

  @override
  String get ownerFaceTooBig => '缩小以后还是超过 64 KB';

  @override
  String ownerFaceFailed(String why) {
    return '这张图用不了：$why';
  }
}
