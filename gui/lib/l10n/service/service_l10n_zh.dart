// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'service_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class ServiceL10nZh extends ServiceL10n {
  ServiceL10nZh([String locale = 'zh']) : super(locale);

  @override
  String get serviceBusy => '正在忙，请稍后再试';

  @override
  String get serviceJoin => '；';

  @override
  String get svcCompBadConfig => '设置有错，先按默认的跑';

  @override
  String get svcCompHostBadConfig => '设置有错，Host 先不动';

  @override
  String get svcCompNoRules => 'Host 的设置文件不见了，也没能自动补上';

  @override
  String get svcCompFixNoRules => '看看 Host 目录在不在、能不能写；或者在 Host 目录里运行 rapp host init';

  @override
  String get svcCompPatrolFailed => '巡检出错了，已经告诉 Host';

  @override
  String get svcCompPatrolSlow => '这一轮巡检没跑完，Host 的文件读得太慢';

  @override
  String get svcCompCronFailed => '定时任务的文件 cron.json 读不了或不对，定时任务先停了';

  @override
  String svcCompUnknownPerms(String prog) {
    return 'rApp 看不懂 $prog 的权限设置，没检查它会不会不问你就做';
  }

  @override
  String get svcCompAllowAll => '启动的程序被设成什么都不问你就做，改回来再开';

  @override
  String get svcCompClaudeNoSandbox => 'Host 用的 Claude Code 没开沙箱，它能自己批准自己的任务。开了沙箱再上岗';

  @override
  String svcCompFixClaudeSandbox(String file) {
    return '在 $file 里把 sandbox.enabled 设成 true（没有就加上）';
  }

  @override
  String svcCompFixClaudeSandboxOff(String file) {
    return '$file 里的 sandbox.enabled 改成 true';
  }

  @override
  String get svcCompFixClaudeSandboxInline => '启动命令的 --settings 里的 sandbox.enabled 改成 true';

  @override
  String svcCompClaudeNoSandboxTools(String tools) {
    return '这台 Linux 没装 $tools，Host 用的 Claude Code 进不了沙箱，它能自己批准自己的任务。装上再上岗';
  }

  @override
  String svcCompFixInstallSandboxTools(String cmd) {
    return '在这台上运行 $cmd';
  }

  @override
  String svcCompFixDropFlag(String flag) {
    return '启动命令里去掉 $flag';
  }

  @override
  String svcCompFixClaudeBypass(String file) {
    return '$file 里的 permissions.defaultMode 不要用 bypassPermissions';
  }

  @override
  String svcCompFixCodexFull(String file) {
    return '$file 里的 sandbox_mode 不要用 danger-full-access';
  }

  @override
  String svcCompFixDshFull(String file) {
    return '$file 里的 defaultPreset 不要用 danger-full-access（在 dsh-tui 里打 /permission workspace-write 也行）';
  }

  @override
  String svcCompFixAgyUnreadable(String file) {
    return '启动命令的 --settings 指向的文件（$file）读不了，改成能读的';
  }

  @override
  String svcCompFixAgyAlways(String file) {
    return '$file 里的 toolPermission 不要用 always-proceed';
  }

  @override
  String get svcCompFixAgyInline => '启动命令的 --settings 里的 toolPermission 不要用 always-proceed';

  @override
  String get svcCompOsascript => 'Host 能模拟按键替你点「允许」，建议关掉';

  @override
  String get svcCompFixOsascript => '在 Host 的 .claude/settings.json 的 permissions.deny 里加 Bash(osascript *)';

  @override
  String svcCompCodexDefault(String model) {
    return 'Host 用的 codex 用不了默认模型 $model';
  }

  @override
  String svcCompFixCodexDefault(String example) {
    return '到 Host 设置的启动命令里写明模型，比如：codex -m $example';
  }

  @override
  String svcCompLoginAgain(String tool) {
    return 'Host 用的 $tool 要重新登录';
  }

  @override
  String svcCompLoginPage(String tool) {
    return 'Host 用的 $tool 停在登录页面';
  }

  @override
  String get svcCompFixLoginPage => '到 Host 的终端里登录';

  @override
  String svcCompFixLoginRun(String cmd) {
    return '运行 $cmd';
  }

  @override
  String svcCompFixLoginRunOr(String cmd, String or) {
    return '运行 $cmd，或者在 Host 的终端里输入 $or';
  }

  @override
  String svcCompFixLoginInside(String prog, String cmd) {
    return '运行 $prog，在里面输入 $cmd';
  }

  @override
  String get svcCompNoDir => 'Host 的目录不见了';

  @override
  String get svcCompNoDesktop => '桌面没有登录，开不出终端窗口';

  @override
  String get svcCompAsking => '系统在问能不能控制终端，到这台电脑上点「允许」';

  @override
  String get svcCompNotOnScreen => '这台电脑的屏幕上不是这个账户，系统没法问授权；先在这台电脑上登录这个账户';

  @override
  String get svcCompDialog => '这台电脑上弹出了系统的询问，去看一下';

  @override
  String get svcCompDenied => '系统不让 rApp 控制终端，到「系统设置 › 隐私与安全性 › 自动化」里打开';

  @override
  String get svcCompUnclear => '有终端没有应答，看不清 Host 在不在，先不开新的';

  @override
  String get svcCompOtherProgram => '叫这个名字的终端里在跑别的程序';

  @override
  String get svcCompSameName => '有不止一个终端叫这个名字';

  @override
  String get svcCompOtherHost => '有不止一个终端叫这个名字，Host 只用标着 Host 的那个，别的没动';

  @override
  String get svcCompLineNotEmpty => '命令行里有没执行的字，或者看不清是不是空的，Host 没启动';

  @override
  String get svcCompOldTerminal => '这个终端是旧版本开的，关掉它就会重新开一个';

  @override
  String get svcCompStartsFailed => '启动命令连续 3 次没能跑起来，10 分钟后再试';

  @override
  String get svcCompNoStatus => '看不到 Host 的状态，定时任务的话先不送';

  @override
  String get svcCompUnsentInput => 'Host 的输入框里有没发出去的字，定时任务的话先停了';

  @override
  String get svcCompTermOff => '文字终端没有打开';

  @override
  String svcCompOpenFailedMin(int n) {
    return '终端窗口没有开出来，$n 分钟后再试';
  }

  @override
  String svcCompOpenFailedSec(int n) {
    return '终端窗口没有开出来，$n 秒后再试';
  }

  @override
  String svcCompCronIgnored(int n) {
    return 'cron.json 里有 $n 条任务写得不对，没有管它们；用 rapp host cron 或 Host 设置重新加';
  }

  @override
  String get svcHactNoAnswer => 'Host 组件没有回应';

  @override
  String get svcHactRunEnded => 'Host 组件刚重新启动，重新上岗没做完，再试一次';

  @override
  String get svcHactUnknownAct => '不认识的操作';

  @override
  String get svcHactNewConvo => '没能接上原来的对话，开了新的';

  @override
  String get svcHactRoundBusy => '另一轮巡检正在跑，等一会儿再试';

  @override
  String get svcHactNoTerm => '终端没出来';

  @override
  String get svcHactNotBack => '终端没回来';

  @override
  String get svcHactEndFailed => '没能关掉 Host 的终端，再试一次';

  @override
  String get svcCronChanged => '这条任务的命令刚改过，再看一眼';

  @override
  String get svcCronNoRev => '批准要带上看到的那条命令（rev）';

  @override
  String get svcCronNoId => '要写任务的 id';

  @override
  String svcCronBadId(String id) {
    return 'id 只能用小写字母开头，由小写字母、数字、- 和 _ 组成，最多 40 个字符：$id';
  }

  @override
  String svcCronBadList(String err) {
    return '任务列表不对：$err';
  }

  @override
  String get svcCronNoDataDir => '这台设备没有数据目录，记不下批准';

  @override
  String svcCronNoJob(String id) {
    return '没有 id 是 $id 的任务';
  }

  @override
  String get svcCronJobStopped => '这条任务停着，先打开再批准';

  @override
  String get svcCronBusy => 'cron.json 刚被改过，再点一次';

  @override
  String get svcCronBadAct => 'act 只能是 list、put、approve、reject 或 run';

  @override
  String svcNoticeRelogin(String why, String how) {
    return '$why，Host 自己登录不了。在 Host 所在的电脑上$how。';
  }

  @override
  String svcNoticeReloginOn(String device, String why, String how) {
    return '$device 上的 $why，Host 自己登录不了。在$device 上$how。';
  }

  @override
  String svcNoticeShareAsk(String name, String rules) {
    return '$name 分享笔记前要先问你，这条设置刚才缺了，已经补上（$rules）';
  }

  @override
  String svcNoticeCronStopped(String name) {
    return '$name 的定时任务停了，输入框里可能有没发出去的字，去看一下';
  }

  @override
  String svcHostStuckTurn(String name, int mins, String cause) {
    return '$name 这一轮已经 $mins 分钟了：$cause';
  }

  @override
  String svcHostStuckTurnBare(String name, int mins) {
    return '$name 这一轮已经 $mins 分钟了';
  }

  @override
  String svcNoticeNotStarted(String name, String why) {
    return '$name 没有启动：$why';
  }

  @override
  String svcCompWhyFix(String say, String fix) {
    return '$say（$fix）';
  }

  @override
  String get svcCompNameLoad => '系统资源';

  @override
  String get svcCompDescLoad => 'CPU、内存、磁盘、温度，快到边界时提醒';

  @override
  String get svcCompNameAiUsage => 'AI 用量';

  @override
  String get svcCompDescAiUsage => '这台机器上 AI 订阅的余量、token、工时和成本';

  @override
  String get svcCompNameHost => 'Host';

  @override
  String get svcCompDescHost => '开机后让这台电脑的 Host 回到岗位，到点做它的定时任务';

  @override
  String get svcCompNameDocs => '实时文档';

  @override
  String get svcCompDescDocs => '手机上开着的文档，电脑上一改就自己更新';

  @override
  String get svcCompDocsFull => '磁盘满了，更新照推，但不留旧版本';

  @override
  String get svcCompDocsUnwritable => '旧版本存不下来，更新照推';

  @override
  String get svcHsetSlow => '读 Host 目录太慢，过一会儿再试';

  @override
  String get svcHsetWriteSlow => '写得太慢，没等到结果：可能已经写进去了，刷新看看';

  @override
  String get svcHsetKept => '已有档案，没改';

  @override
  String svcHsetFileBadJson(String file, String error) {
    return '$file 不是合法的 JSON：$error';
  }

  @override
  String svcHsetFileUnreadable(String file, String error) {
    return '$file 读不了：$error';
  }

  @override
  String get svcHsetAvatarNotBase64 => '头像不是 base64';

  @override
  String get svcHsetSetNotObject => '要改的内容得是一个对象';

  @override
  String get svcHsetSoulAlone => '灵魂矩阵要单独写';

  @override
  String get svcHsetLevelsNotObject => 'levels 要是一个对象';

  @override
  String svcHsetLevelRange(String key) {
    return '$key 的档位要是 1 到 5 的整数';
  }

  @override
  String get svcHsetNoDir => 'Host 目录还不在';

  @override
  String get svcHsetModelsAlone => '模型策略要单独写';

  @override
  String get svcHsetRowsNotList => 'rows 要是一个列表';

  @override
  String get svcHsetUsesNotText => 'uses 要是文字';

  @override
  String svcHsetFlagNotBool(String key) {
    return '$key 要是 true 或 false';
  }

  @override
  String get svcHsetScopeAlone => '范围要单独写';

  @override
  String get svcHsetScopeNotText => '范围要是文字';

  @override
  String get svcHsetProgramRule => '程序名只能用字母、数字、.、_ 和 -，比如 gemini';

  @override
  String get svcHsetToolProgramRule => 'AI 工具的程序名只能用字母、数字、.、_ 和 -，比如 gemini';

  @override
  String get svcHsetDirNotFull => '目录要写完整的路径';

  @override
  String svcHsetNameRule(String max) {
    return '名字要写，最多 $max 个字';
  }

  @override
  String get svcHsetSinceRequired => '入职日要写';

  @override
  String svcHsetMkdirFailed(String error) {
    return '建不了目录：$error';
  }

  @override
  String svcHsetFileChanged(String file) {
    return '$file 刚被改过，再上岗一次';
  }

  @override
  String get svcHsetNoComponent => '这台设备没有 Host 组件';

  @override
  String get svcDiagNoData => '这台设备没有数据目录';

  @override
  String get svcDiagBadAct => 'act 只能是 start、show、apply、log、prompt_get 或 prompt_set';

  @override
  String svcDiagPromptTooLong(String kb) {
    return '提示词太长了（最多 $kb KB）';
  }

  @override
  String svcDiagPromptNotWritten(String error) {
    return '提示词没写进去：$error';
  }

  @override
  String get svcDiagNoFirstLine => 'dsh-tui 不能带第一句话启动，诊断请换一个工具（claude、codex、opencode、agy）';

  @override
  String svcDiagBadTool(String tool) {
    return '工具名不对：$tool；程序名只能用字母、数字、.、_ 和 -，比如 gemini';
  }

  @override
  String get svcDiagTooMany => '诊断的文件夹没建成：这一秒的诊断太多了';

  @override
  String svcDiagDirFailed(String error) {
    return '诊断的文件夹没建成：$error';
  }

  @override
  String get svcDiagTermFailed => '终端没开成';

  @override
  String get svcDiagChanged => '方案刚改过，再看一眼';

  @override
  String get svcDiagDone => '这个方案已经执行过';

  @override
  String get svcDiagNoHost => '这台电脑没有 Host，没有定时任务可停';

  @override
  String get svcDiagAdviceOnly => '这是建议，rApp 不会替你做';

  @override
  String get svcDiagNotOurs => 'rApp 不会做这一类';

  @override
  String get svcDiagAllStopped => '这几条都已经停着了';

  @override
  String get svcDiagBadRun => '诊断编号不对';

  @override
  String svcDiagNoJobs(String jobs) {
    return 'Host 没有这条定时任务：$jobs';
  }

  @override
  String svcDiagNoRun(String run) {
    return '没有这次诊断：$run';
  }

  @override
  String svcDiagPlansBadJson(String error) {
    return 'plans.json 不是合法的 JSON：$error';
  }

  @override
  String get svcDiagPlansNoList => 'plans.json 里没有 plans 列表';

  @override
  String svcDiagJobsCount(String max) {
    return '要停的任务要写 1 到 $max 个 id';
  }

  @override
  String svcDiagBadJobId(String id) {
    return '任务 id 不对：$id';
  }

  @override
  String svcDiagJobsUnreadable(String error) {
    return '读不了 Host 的定时任务：$error';
  }

  @override
  String svcDiagSkipStopped(String jobs) {
    return '已经停着的会跳过：$jobs';
  }

  @override
  String svcDiagFileUnreadable(String file, String error) {
    return '$file 读不了：$error';
  }

  @override
  String svcDiagNotPlain(String file) {
    return '$file 不是普通文件';
  }

  @override
  String svcDiagFileTooBig(String file, String kb) {
    return '$file 太大了（超过 $kb KB）';
  }

  @override
  String get svcDiagPlansNotWritten => '方案还没写好';

  @override
  String svcDiagNoPlan(String n) {
    return '没有第 $n 个方案';
  }

  @override
  String get svcDiagCannotRun => '这个方案不能执行';

  @override
  String get svcDiagCronChanged => 'cron.json 刚被改过，再试一次';

  @override
  String get svcLabelTitleOneLine => '标题只能是一行';

  @override
  String svcLabelTitleTooLong(String max) {
    return '标题最多 $max 个字';
  }

  @override
  String get svcLabelNoteControl => '备注里有不能显示的字符';

  @override
  String svcLabelNoteTooLong(String max) {
    return '备注最多 $max 个字';
  }

  @override
  String svcLabelFull(String max) {
    return '标注已满 $max 条，先还原一些';
  }

  @override
  String svcLabelSaveFailed(String error) {
    return '保存失败：$error';
  }

  @override
  String get svcShareSensitive => '分享这个端口，等于把这台机器能到的网络也交出去';

  @override
  String get svcAiNoLinkNeeded => '这个 CLI 不用接入';

  @override
  String svcAiSettingsUnwritable(String error) {
    return '写不了设置文件：$error';
  }

  @override
  String get svcAiSettingsNotObject => '设置文件不是一个 JSON 对象';

  @override
  String get svcAiSettingsBad => '设置文件里有注释或格式不对，不能自动接入';

  @override
  String svcAiSettingsUnreadable(String error) {
    return '读不了设置文件：$error';
  }

  @override
  String svcAiMkdirFailed(String error) {
    return '建不了目录：$error';
  }

  @override
  String get svcAiSettingsReadOnly => '设置文件是只读的';

  @override
  String svcAiSettingsUndeletable(String error) {
    return '删不了设置文件：$error';
  }

  @override
  String get svcAiWaitLogin => '等用户登录';

  @override
  String get svcAiNoHome => '找不到用户目录';

  @override
  String get svcAiNoLoginHome => '找不到登录用户的目录';

  @override
  String get svcAiSystemNoUsage => '服务以系统身份运行时，这台设备暂时读不到用户的 AI 用量';

  @override
  String get svcAiClaudeNoQuota => 'Claude 未接入额度';

  @override
  String get svcAiAgyNoQuota => 'agy 未接入额度';

  @override
  String svcCenterNotFound(String program) {
    return '找不到 $program';
  }

  @override
  String get svcCenterNotStarted => '没有起来';

  @override
  String svcCenterPortTaken(String port) {
    return '端口 $port 被占用';
  }

  @override
  String svcCenterPortsTaken(String from, String to) {
    return '端口 $from–$to 都被占用';
  }

  @override
  String get svcLoadCpuBusy => 'CPU 持续 90% 以上';

  @override
  String get svcLoadGpuBusy => 'GPU 持续 90% 以上';

  @override
  String svcLoadMemLow(String pct) {
    return '内存只剩 $pct%';
  }

  @override
  String get svcLoadMemPressure => '内存压力高';

  @override
  String svcLoadMemEta(int min) {
    return '内存约 $min 分钟后用完';
  }

  @override
  String get svcLoadOverheat => '过热，系统正在降频';

  @override
  String svcLoadHotFor(int min) {
    return '偏热已持续 $min 分钟';
  }

  @override
  String svcLoadBatteryLow(String pct) {
    return '电池只剩 $pct%，没接电源';
  }

  @override
  String svcLoadDiskEta(int min, String mount, String pct) {
    return '磁盘约 $min 分钟后写满（$mount，剩 $pct%）';
  }

  @override
  String svcLoadDiskEtaIn(int min, String mount, String pct, String path) {
    return '磁盘约 $min 分钟后写满（$mount，剩 $pct%，含 $path）';
  }

  @override
  String svcLoadDiskLow(String gb, String mount, String pct) {
    return '磁盘只剩 $gb GB（$mount，剩 $pct%）';
  }

  @override
  String svcLoadDiskLowIn(String gb, String mount, String pct, String path) {
    return '磁盘只剩 $gb GB（$mount，剩 $pct%，含 $path）';
  }

  @override
  String svcLoadInodeLow(String pct, String mount) {
    return 'inode 只剩 $pct%（$mount）';
  }

  @override
  String get svcUpdManifestNotJson => 'manifest 不是有效的 JSON';

  @override
  String get svcUpdManifestNoVersion => 'manifest 缺少 version';

  @override
  String get svcUpdManifestBadVersion => 'manifest 的版本号无法解析';

  @override
  String get svcUpdManifestBadAsset => 'manifest 的 asset 格式不对';

  @override
  String get svcUpdManifestNoUrl => 'manifest 缺少 asset url';

  @override
  String get svcUpdManifestNoSha => 'manifest 缺少 sha256';

  @override
  String get svcUpdManifestNoSize => 'manifest 缺少 size';

  @override
  String get svcUpdManifestNotHttps => 'asset url 不是 https';

  @override
  String get svcUpdManifestBadSha => 'sha256 不是 64 位十六进制';

  @override
  String get svcUpdManifestZeroSize => 'size 不能为 0';

  @override
  String svcUpdHttp(String status) {
    return '升级源返回 HTTP $status';
  }

  @override
  String svcUpdCurlExit(String exit) {
    return 'curl 退出码 $exit';
  }

  @override
  String get svcUpdBadProxy => '代理地址不对';

  @override
  String get svcUpdNoCacheDir => '建不了缓存目录';

  @override
  String get svcUpdNoCurl => '无法运行 curl';

  @override
  String get svcUpdManifestUnreadable => '读不到 manifest';

  @override
  String get svcUpdNoLatestJson => '最新的 Release 里没有 latest.json（404）';

  @override
  String get svcUpdBadVersion => '版本号无法解析';

  @override
  String get svcUpdNoFreeSpaceInfo => '读不到可用空间';

  @override
  String get svcUpdNoSpace => '可用空间不够';

  @override
  String get svcUpdOldPart => '删不掉旧的下载文件';

  @override
  String get svcUpdWrongSize => '大小不对';

  @override
  String get svcUpdDownloadUnreadable => '读不了下载的文件';

  @override
  String get svcUpdWrongSha => 'sha256 不对';

  @override
  String get svcUpdRenameFailed => '下载完了但改名失败';

  @override
  String get svcUpdOldUnzipDir => '清不掉旧的解压目录';

  @override
  String get svcUpdNoDitto => '无法运行 ditto';

  @override
  String svcUpdUnzipFailed(String exit) {
    return '解压失败（ditto 退出码 $exit）';
  }

  @override
  String get svcUpdNoAppInZip => '包里没有 rapp.app';

  @override
  String get svcUpdNewVersionUnreadable => '读不到新版的版本号';

  @override
  String svcUpdZipVersion(String got, String want) {
    return '包里的版本是 $got，不是 $want';
  }

  @override
  String get svcUpdNoCodesign => '无法运行 codesign';

  @override
  String get svcUpdBadSignature => '签名校验没通过';

  @override
  String get svcUpdBadLocation => '安装位置不对';

  @override
  String get svcUpdStagingStuck => '清不掉上次留下的 .rapp-new.app';

  @override
  String get svcUpdCannotMoveNew => '搬不动新版';

  @override
  String get svcUpdLeftOldPrevious => '原来的上一版留在 previous/.rapp-old.backup';

  @override
  String get svcUpdLeftNew => '要装的那一版留在 .rapp-new.app';

  @override
  String get svcUpdPreviousStuck => '清不掉 previous 里的旧版';

  @override
  String get svcUpdCurrentPartial => '当前版没搬完整，完整的一份在 previous 里';

  @override
  String get svcUpdCannotMoveCurrent => '搬不动当前版';

  @override
  String get svcUpdSwapRestored => '换上新版失败，已还原';

  @override
  String get svcUpdSwapLeftPrevious => '换上新版失败，当前版留在 previous 里';

  @override
  String get svcUpdSwapCopiedBack => '换上新版失败，已从 previous 复制还原';

  @override
  String get svcUpdVersionInvalid => '版本号不对';

  @override
  String get svcUpdSameVersion => '已经是这个版本';

  @override
  String svcUpdNoUnpackDir(String error) {
    return '建不了解包目录：$error';
  }

  @override
  String get svcUpdCannotUnpack => '解不开下载的包';

  @override
  String get svcUpdUnpackDirUnreadable => '读不了解包目录';

  @override
  String get svcUpdPackageWrongDir => '包里的目录不对';

  @override
  String svcUpdPackageMissing(String name) {
    return '包里少了 $name';
  }

  @override
  String get svcUpdNewServiceFails => '新版本的服务起不来';

  @override
  String get svcUpdNewServiceVersion => '新版本的服务报的版本号不对';

  @override
  String svcUpdCannotPlace(String path, String error) {
    return '放不进 $path：$error';
  }

  @override
  String svcUpdNotUnpacked(String version) {
    return '没有解好的 $version';
  }

  @override
  String svcUpdCannotPoint(String link, String error) {
    return '改不了 $link：$error';
  }

  @override
  String get svcNoPrevious => '没有上一版';

  @override
  String get svcUpdPreviousGone => '上一版的程序不在了';

  @override
  String get svcUpdNoTempDir => '建不了临时目录';

  @override
  String get svcUpdNoTar => '无法运行 tar';

  @override
  String svcUpdUntarFailed(String exit) {
    return '解包失败（退出码 $exit）';
  }

  @override
  String svcUpdPkgMissing(String name) {
    return '升级包缺少 $name';
  }

  @override
  String get svcUpdPkgVersionMismatch => '包里的版本号不匹配';

  @override
  String get svcUpdSumsBadLine => 'FILES.sha256 格式不对';

  @override
  String get svcUpdSumsBadHash => 'FILES.sha256 摘要格式不对';

  @override
  String get svcUpdSumsBadPath => 'FILES.sha256 路径非法';

  @override
  String get svcUpdSumsUnreadableFile => 'FILES.sha256 列出的文件读不到';

  @override
  String get svcUpdPkgCheckFailed => '升级包文件校验失败';

  @override
  String get svcUpdSumsEmpty => 'FILES.sha256 为空';

  @override
  String svcUpdSumsMissing(String name) {
    return 'FILES.sha256 未覆盖 $name';
  }

  @override
  String get svcUpdMarkFailed => '写完成标记失败';

  @override
  String get svcUpdMoveVersionDir => '移动版本目录失败';

  @override
  String get svcUpdNoPlatformPkg => 'latest.json 里没有这个平台的包';

  @override
  String get svcUpdManifestChanged => 'latest.json 换了版本，下次再试';

  @override
  String get svcManualInstall => '新版本的签名和现在的不一样，请从 release 页面手动安装';

  @override
  String svcUpdCmdFailed(String what) {
    return '$what 失败';
  }

  @override
  String get svcUpdNoPipe => '无法确定 rapp-svc 管道';

  @override
  String get svcUpdLeftover => '上次升级没收拾干净：请手动删除 rapp.app 同目录的 .rapp-new.app，或 previous 里的 .rapp-old.backup / .rapp-old.app';

  @override
  String get svcStillOpen => 'rApp 还开着';

  @override
  String get svcNotLaunchd => '服务不是由系统启动的，请从 release 页面手动装 pkg';

  @override
  String get svcNeedsAdmin => '这次需要管理员密码';

  @override
  String get svcUpdBadUrl => '更新地址不对';

  @override
  String get svcNothingToInstall => '没有可装的新版本';

  @override
  String get svcUpdTakeOverFailed => '新版本没能启动，已回到上一版';

  @override
  String get svcNotOwner => '由安装 rApp 的账户升级';

  @override
  String get svcUpdUpgrading => '远端正在升级，请稍后再连';

  @override
  String svcUpdRestartVersion(String now, String want) {
    return '重启后是 $now，不是 $want';
  }

  @override
  String svcUpdRestartUnknown(String want) {
    return '重启后是 未知，不是 $want';
  }

  @override
  String svcUpdTaskCrashed(String what) {
    return '$what 任务异常';
  }

  @override
  String svcUpdNotAnswering(String name) {
    return '$name 未响应';
  }

  @override
  String get svcUpdDownloadFailed => '下载失败';

  @override
  String get svcUpdDownloadTimeout => '下载超时';

  @override
  String get svcUpdNoPs => '查不了进程表';

  @override
  String get svcUpdPreviousVersionUnreadable => '读不到上一版的版本号';

  @override
  String get svcNeedsConfirm => '需要确认';

  @override
  String get svcUpdDaemonUnreachable => '连不上 rapp-daemon';

  @override
  String get svcUpdDaemonSend => '发不出请求给 rapp-daemon';

  @override
  String get svcUpdDaemonSilent => 'rapp-daemon 没有回应';

  @override
  String get svcUpdDaemonPartial => 'rapp-daemon 的回应不完整';

  @override
  String get svcUpdDaemonGarbled => 'rapp-daemon 的回应看不懂';

  @override
  String get svcUpdNotDownloaded => '新版还没下载好';

  @override
  String svcUpdCannotMakeDir(String path, String error) {
    return '建不了 $path: $error';
  }

  @override
  String get svcUpdNoMacPkg => '升级源里没有这台 Mac 的安装包';

  @override
  String svcUpdFeedVersion(String got, String want) {
    return '升级源现在给的是 $got，不是 $want';
  }

  @override
  String get svcUpdNewVersionMismatch => '新版的版本号对不上';

  @override
  String get svcUpdNoPermissionApps => '没有权限换掉 /Applications 里的 rapp.app';

  @override
  String svcUpdDirNotDir(String path) {
    return '$path 不是目录（可能是符号链接），不用它';
  }

  @override
  String svcUpdDirOwner(String path, String uid) {
    return '$path 的属主是 uid $uid，不用它';
  }

  @override
  String svcUpdDirWritable(String path) {
    return '$path 别人能写，不用它';
  }

  @override
  String get svcUpdSignatureMismatch => '签名不匹配';

  @override
  String get svcUpdNoWindowsPkg => '清单里没有 Windows 版本';

  @override
  String svcUpdHostFailed(String version, String why) {
    return '这台没能升级到 $version：$why';
  }

  @override
  String get svcUpdHostNotYet => '一天了还没装上';

  @override
  String get svcUpdHostNewSignature => '新版本的签名和原来的不一样，所以没装。要装就在 rApp 的「版本与升级」里点「仍然安装」，或运行 rapp update --yes';

  @override
  String svcUpdHostAutoOff(String version) {
    return '有新版本 $version，自动升级关着，要升就运行 rapp update';
  }

  @override
  String svcUpdClockWrong(String dir, String amount, String os) {
    String _temp0 = intl.Intl.selectLogic(
      dir,
      {
        'slow': '这台电脑的时间慢了约 $amount，新版本的签名看起来在未来',
        'fast': '这台电脑的时间快了约 $amount，新版本的签名时间对不上',
        'other': '这台电脑的时间不对，新版本的签名看起来在未来',
      },
    );
    String _temp1 = intl.Intl.selectLogic(
      os,
      {
        'win': '设置 › 时间和语言 › 日期和时间',
        'linux': '在这台上运行 sudo timedatectl set-ntp true',
        'other': '系统设置 › 通用 › 日期与时间',
      },
    );
    return '$_temp0，所以没装。把系统时间改成自动设置（$_temp1），改好后 rApp 会自己装。';
  }

  @override
  String svcUpdClockHours(int n) {
    return '$n 小时';
  }

  @override
  String svcUpdClockMinutes(int n) {
    return '$n 分钟';
  }

  @override
  String svcGateSays(String who, String act) {
    return '$who 要$act';
  }

  @override
  String svcGateSaysIn(String who, String project, String act) {
    return '$who 要在 $project 里$act';
  }

  @override
  String svcGateSaysWhy(String says, String why) {
    return '$says，$why';
  }

  @override
  String get svcGateWhoHost => 'Host';

  @override
  String get svcGateHalfJoin => '、';

  @override
  String svcGateObjsTwo(String a, String b) {
    return '$a、$b';
  }

  @override
  String svcGateObjsMany(String a, String b, String n) {
    return '$a、$b 等 $n 个';
  }

  @override
  String svcGateActDelete(String objs) {
    return '删 $objs';
  }

  @override
  String get svcGateActDeleteFiles => '删文件';

  @override
  String get svcGateActDeleteFolders => '删文件夹';

  @override
  String svcGateActPushTo(String to) {
    return '把改动推到 $to';
  }

  @override
  String get svcGateActPush => '推改动';

  @override
  String get svcGateActCommit => '提交改动';

  @override
  String get svcGateActClean => '清掉没跟踪的文件';

  @override
  String get svcGateActReset => '重置改动';

  @override
  String get svcGateActInstall => '装依赖';

  @override
  String get svcGateActPublish => '发布包';

  @override
  String get svcGateActMergePr => '合并 PR';

  @override
  String get svcGateActRelease => '发布版本';

  @override
  String svcGateActMove(String from, String to) {
    return '移动 $from 到 $to';
  }

  @override
  String svcGateActCopy(String from, String to) {
    return '复制 $from 到 $to';
  }

  @override
  String svcGateActMake(String objs) {
    return '建 $objs';
  }

  @override
  String svcGateActChange(String objs) {
    return '改 $objs';
  }

  @override
  String get svcGateActChangeFiles => '改文件';

  @override
  String svcGateActOpen(String app) {
    return '开一个 $app';
  }

  @override
  String svcGateActSendTo(String host) {
    return '往 $host 发请求';
  }

  @override
  String get svcGateActSend => '发请求';

  @override
  String svcGateActVisit(String host) {
    return '访问 $host';
  }

  @override
  String get svcGateActVisitAny => '访问网址';

  @override
  String get svcGateActLook => '看看文件和状态';

  @override
  String get svcGateActUnknown => '运行一条认不出的命令';

  @override
  String get svcGateActSeveral => '做几件事';

  @override
  String get svcGateActAsked => '做一件永远要问的事';

  @override
  String svcGateActRun(String kind) {
    return '运行 $kind';
  }

  @override
  String get svcGateHalfGone => '删了找不回来';

  @override
  String get svcGateHalfMoney => '会花钱';

  @override
  String get svcGateHalfPublish => '会以你的名义发出去';

  @override
  String get svcGateHalfSecurity => '会改安全设置';

  @override
  String get svcGateHalfPush => '推上去收不回来';

  @override
  String get svcGateHalfPublishPkg => '发布出去就收不回来';

  @override
  String get svcGateHalfMerge => '合并以后要另做一次才能撤';

  @override
  String get svcGateHalfRelease => '发布了别人马上能看到';

  @override
  String get svcGateHalfRequest => '请求发出去就收不回来';

  @override
  String get svcGateHalfReadFirst => '先看命令再答';

  @override
  String svcGateHeadAppUse(String who) {
    return '$who 要用别处的 app';
  }

  @override
  String svcGateHeadRiskOff(String name) {
    return '取消外部风险：$name';
  }

  @override
  String svcGateHeadAdopt(String name) {
    return '交给 Host：$name';
  }

  @override
  String svcGateAskSend(String who, String device, String app, String chat) {
    return '$who 要往 $device 的 $app（对话「$chat」）发一句话';
  }

  @override
  String svcGateAskSendHost(String device, String app, String chat) {
    return 'Host 要往 $device 的 $app（对话「$chat」）发一句话';
  }

  @override
  String svcGateAskSendSome(String device, String app, String chat) {
    return '一个终端 要往 $device 的 $app（对话「$chat」）发一句话';
  }

  @override
  String svcGateTextRiskOff(String who, String name) {
    return '$who 要取消「$name」的外部风险标';
  }

  @override
  String svcGateTextRiskOffSome(String name) {
    return '一个不在 rapp 终端里的程序 要取消「$name」的外部风险标';
  }

  @override
  String svcGateTextAdoptHost(String name) {
    return 'Host 想要接管「$name」';
  }

  @override
  String svcGateTextAdopt(String who, String name) {
    return '$who 想把「$name」交给 Host';
  }

  @override
  String svcGateTextAdoptSome(String name) {
    return '一个不在 rapp 终端里的程序 想把「$name」交给 Host';
  }

  @override
  String get svcGateByNoTerm => '一个不在 rapp 终端里的程序';

  @override
  String get svcGateByRestart => '自动重开';

  @override
  String get svcGateNoteRestart => '常驻终端重开了，要接着跑原来的命令';

  @override
  String get svcGateNoteRestartAdopted => '交给 Host 的终端重开了，要接着跑原来的命令';

  @override
  String get svcGateAllowUse => '允许使用';

  @override
  String get svcGateAllowSend => '允许发送';

  @override
  String get svcGateAllowOff => '允许取消';

  @override
  String get svcGateAllowOn => '允许交';

  @override
  String get svcGateNeverDelete => '追不回的删改';

  @override
  String get svcGateNeverMoney => '花钱';

  @override
  String get svcGateNeverPublish => '以用户的名义对外';

  @override
  String get svcGateNeverSecurity => '改安全设置本身';

  @override
  String get svcAdoptHost => '这是 Host 自己';

  @override
  String get svcAdoptCrew => '本来就归 Host 管';

  @override
  String get svcAdoptRisk => '外部风险卡片不能交给 Host';

  @override
  String get svcAdoptFar => '是别的电脑开的';

  @override
  String get svcAdoptOld => '这个终端太老，重启后回不来';

  @override
  String get svcLockNoId => '这台还没有设备 ID';

  @override
  String get svcLockStaysPublic => '这台是公共电脑，先设密码，再在设置里改';

  @override
  String get svcLockAlreadySet => '锁已经设过了';

  @override
  String get svcLockPinLength => '密码要 4 到 20 个字符';

  @override
  String get svcLockNeedsPin => '需要密码';

  @override
  String get svcLockShortPin => '这么短的密码容易被试出来';

  @override
  String svcWipeNoMarker(String error) {
    return '没能写下清除记录，被中断后无法接着清：$error';
  }

  @override
  String svcWipeNotDeleted(String path, String error) {
    return '$path 没能删掉：$error';
  }

  @override
  String svcWipeMarkerUnreadable(String path, String error) {
    return '读不了清除记录 $path：$error';
  }

  @override
  String svcWipeMarkerBroken(String path) {
    return '清除记录 $path 损坏，没法接着清';
  }

  @override
  String get svcAiBothNoQuota => 'Claude 未接入额度，agy 未接入额度';

  @override
  String svcMazeAwakeLoad(int n) {
    return '电脑余力只有 $n';
  }

  @override
  String svcMazeAwakeSub(int pct) {
    return '订阅只剩 $pct%';
  }

  @override
  String get svcMazeAwakeQuota => '今天的额度用完了';

  @override
  String svcMazeAwakeTerms(int n) {
    return '$n 个终端在干活';
  }

  @override
  String get svcMazeAwakeCenter => '读不到中心服务';

  @override
  String get svcCompDocsKeptFull => '旧版本占满了 500 MB，先不收新的修改。';
}
