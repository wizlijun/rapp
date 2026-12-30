// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'pages_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class PagesL10nZh extends PagesL10n {
  PagesL10nZh([String locale = 'zh']) : super(locale);

  @override
  String get appProfileModeDuogray => '双色·灰度';

  @override
  String get appProfileModeDuocolor => '双色·彩色';

  @override
  String get appProfileModeColor16 => '高彩';

  @override
  String get appProfileDensitySaver1x => '省流 1x';

  @override
  String get appProfileDensityAdaptive => '自适应';

  @override
  String get appProfileDensityOriginal => '原画';

  @override
  String get appProfileKindAny => '任意种类';

  @override
  String get appProfileKindNormal => '普通窗口';

  @override
  String get appProfileKindDialog => '对话框';

  @override
  String get appProfileKindFloating => '浮动窗口';

  @override
  String get appProfileKindSheet => '附着对话框';

  @override
  String get appProfileKindPopover => '弹出框';

  @override
  String get appProfileKindMenu => '菜单';

  @override
  String get appProfileKindTooltip => '提示条';

  @override
  String get appProfileActionHide => '隐藏';

  @override
  String get appProfileActionNoComposer => '不要输入区';

  @override
  String get appProfileNewTitle => '新建 app 配置';

  @override
  String appProfileTitle(String name) {
    return 'app 配置 · $name';
  }

  @override
  String get appProfileHealthOk => '正常';

  @override
  String get appProfileHealthSwitched => '自动换了变体';

  @override
  String get appProfileHealthUnfit => '对不上';

  @override
  String get appProfileHealthInvalid => '规则读不了';

  @override
  String get appProfileStateRules => '状态规则';

  @override
  String get appProfileRulesAuto => '自动';

  @override
  String get appProfileRulesOff => '关';

  @override
  String get appProfileRulesPack => '指定';

  @override
  String get appProfileRulesPackHint => '包名';

  @override
  String get appProfileRulesNoSession => '会话没开，看不到用的是哪一包';

  @override
  String get appProfileRulesNone => '用的包：没有';

  @override
  String appProfileRulesUsed(String pack, int rev, String source) {
    return '用的包：$pack · 修订 $rev · $source';
  }

  @override
  String appProfileRulesUsedPatched(String pack, int rev, String source) {
    return '用的包：$pack · 修订 $rev · $source（有补丁）';
  }

  @override
  String get appProfileLayerBuiltin => '内置';

  @override
  String get appProfileLayerMine => '我的';

  @override
  String appProfileRulesTally(int tested, int seen, int reported, int untested) {
    return '验到：验过 $tested · 见过 $seen · 有人报过 $reported · 未验 $untested';
  }

  @override
  String appProfileRulesHealth(String health) {
    return '情况：$health';
  }

  @override
  String get appProfileRulesStale => '状态规则可能过期';

  @override
  String appProfileAppVersion(String version) {
    return 'app 版本：$version';
  }

  @override
  String appProfileRulesUnreadable(int count) {
    return '“我的”里有 $count 个文件读不了';
  }

  @override
  String get appProfileRuleTitleHint => '标题，* 配任意字；空着就不看标题';

  @override
  String get appProfileMoveUp => '上移';

  @override
  String get appProfileMoveDown => '下移';

  @override
  String get appProfileDelete => '删除';

  @override
  String get appProfileRuleAllWindows => '这条会作用于这个 app 的所有子窗口';

  @override
  String get appProfileRuleMayWait => '它可能在等你回应';

  @override
  String get appProfileUntested => '未实测';

  @override
  String get appProfileName => '名字';

  @override
  String get appProfileIds => '标识（用逗号分开）';

  @override
  String get appProfileIdsMissing => '至少写一个标识';

  @override
  String get appProfilePicture => '画面';

  @override
  String get appProfileMode => '档位';

  @override
  String get appProfileDensity => '密度';

  @override
  String get appProfileFps => '帧率';

  @override
  String get appProfileFocusPane => '智能时按焦点分区';

  @override
  String get appProfileAfterSend => '发送后';

  @override
  String get appProfilePasteOnly => '只贴，不按回车';

  @override
  String get appProfilePasteEnter => '贴完按回车并收起输入板';

  @override
  String get appProfileComposer => '输入区';

  @override
  String get appProfileShowComposer => '显示「输入」';

  @override
  String get appProfileRecordInput => '记下发给这个 app 的话';

  @override
  String get appProfileRecordInputNote => '关掉后草稿只存在本机';

  @override
  String get appProfileTypeToCompose => '在画面上按字母键时打开写作面板';

  @override
  String get appProfileTypeToComposeNote => '关掉后字母直接发给这个 app，适合 Figma、游戏、密码管理器';

  @override
  String get appProfileChinese => '在画面上打中文';

  @override
  String get appProfileChineseLiveNote => '上屏就发：每上屏一段就发出，不进输入历史。这一版还没做好，先按「就地写作条」处理';

  @override
  String get appProfileChinesePanelNote => '本机切到中文后按字母，打开写作版，字母进拼音';

  @override
  String get appProfileChineseBarNote => '本机切到中文后按字母，在光标处出现一行写作条，回车才发出';

  @override
  String get appProfileRemoteIme => '用远端输入法';

  @override
  String get appProfileRemoteImeNote => '按键原样发过去，由远端的输入法打字；写作条不出现';

  @override
  String get appProfilePhraseStrip => '常用语条';

  @override
  String get appProfilePhraseStripNote => '按键区上方一排常用的话，点一下就发出并回车';

  @override
  String get appProfileRime => '接实体键盘时用内置输入法';

  @override
  String get appProfileRimeNote => '关掉后这个 app 的输入板用系统输入法';

  @override
  String get appProfileInputPointNone => '输入框位置：没标记（会话的「本机」菜单里「标记输入区」）';

  @override
  String appProfileInputPointBottom(int x, int dy) {
    return '输入框位置：左起 $x%，距底 $dy 点；发送前先点它';
  }

  @override
  String appProfileInputPointTop(int x, int dy) {
    return '输入框位置：左起 $x%，距顶 $dy 点；发送前先点它';
  }

  @override
  String get appProfileClear => '清除';

  @override
  String get appProfileComposerAtDefault => '写作面板位置：底部居中（默认）';

  @override
  String appProfileComposerAtBottom(int x, int dy) {
    return '写作面板位置：左起 $x%，距底 $dy';
  }

  @override
  String appProfileComposerAtTop(int x, int dy) {
    return '写作面板位置：左起 $x%，距顶 $dy';
  }

  @override
  String get appProfileBackToDefault => '回到默认';

  @override
  String get appProfileWindowRules => '窗口规则';

  @override
  String get appProfileAddRule => '加一条';

  @override
  String get appProfileSave => '保存';

  @override
  String get appProfilesTitle => 'app 配置';

  @override
  String get appProfilesNew => '新建';

  @override
  String get appProfilesOpenFolder => '打开配置文件夹';

  @override
  String appProfilesDuplicate(String name) {
    return '和 $name 重复';
  }

  @override
  String get appProfilesEdit => '改';

  @override
  String get appProfilesRestoreBuiltin => '恢复内置';

  @override
  String get layoutTitle => '键盘布局';

  @override
  String layoutRow(int n) {
    return '第 $n 行';
  }

  @override
  String get layoutRow2Blocked => '第 1 行满 10 格时，第 2 行加不了：⋯ 要占第 1 行一格';

  @override
  String get layoutHintReplace => '点下面的键换掉这一格';

  @override
  String layoutHintAdd(int n) {
    return '点下面的键加到第 $n 行末尾';
  }

  @override
  String get layoutHintStart => '先点一格或行末的＋';

  @override
  String get layoutDeleteCell => '删除这一格';

  @override
  String get layoutRules => '每行最多 10 格；第 2 行有键时，第 1 行最多 9 格，⋯ 自动排在第 1 行末尾。拖动只能在同一行里换位，换行请删掉再到另一行加。';

  @override
  String get layoutRestore => '恢复默认布局';

  @override
  String get cmdsTitle => '命令';

  @override
  String get cmdsNewTitle => '新增命令';

  @override
  String get cmdsEditTitle => '编辑命令';

  @override
  String get cmdsLabelHint => '键面（条上显示的字）';

  @override
  String get cmdsPickKey => '选一个键';

  @override
  String get cmdsTextHint => '写法，如 /clear；留空＝没有';

  @override
  String get cmdsModeText => '文字';

  @override
  String get cmdsModeKey => '按键';

  @override
  String get cmdsResetRow => '恢复这一项';

  @override
  String get cmdsAdd => '＋ 新增命令';

  @override
  String get cmdsReset => '恢复默认';

  @override
  String get cmdsNote => '命令只在文字终端里认出 Claude Code、Codex、OpenCode 等工具时出现。';

  @override
  String get phrasesTitle => '常用语';

  @override
  String get phrasesNewTitle => '新增常用语';

  @override
  String get phrasesEditTitle => '编辑常用语';

  @override
  String get phrasesTextHint => '要发的话';

  @override
  String get phrasesAfterTap => '点了之后';

  @override
  String get phrasesSend => '发送并回车';

  @override
  String get phrasesPut => '放进输入框';

  @override
  String get phrasesShowStrip => '显示常用语条';

  @override
  String get phrasesShowStripNote => '在按键区上方；点一下就发出并回车，不动正在写的草稿';

  @override
  String get phrasesAdd => '＋ 新增常用语';

  @override
  String get phrasesReset => '恢复默认';

  @override
  String get phrasesNote => '常用语发出后总会按一次回车。远端停在菜单或选择框上时，回车会选中当前高亮的那一项，点之前看一眼画面。';

  @override
  String get quickSyncLocal => '只存在本机（没有中心服务）';

  @override
  String get quickSyncSynced => '已和中心服务同步';

  @override
  String quickSyncSyncedOn(String device) {
    return '已和 $device 上的中心服务同步';
  }

  @override
  String get quickSyncWaiting => '连不上中心服务，改动会在连上后同步';

  @override
  String get renameNameRule => '名字要 1–64 个字，不能有换行';

  @override
  String get renameFailed => '没改成，稍后再试';

  @override
  String get renameUpgradeService => '先升级本机的 rApp 服务';

  @override
  String get renameNoCenter => '没连上中心服务';

  @override
  String get renameOldCenter => '中心服务版本太旧，升级后才能改名';

  @override
  String get renameReopen => '重新打开 app 后生效';

  @override
  String get renameAction => '改名';

  @override
  String get renameNewName => '新名字';

  @override
  String renameIdChanged(String id) {
    return '设备号和别的设备重复，已换成新的 $id。之前添加过这台的设备要重新添加。';
  }

  @override
  String get renameGotIt => '知道了';

  @override
  String get dataCantOpenFolder => '无法打开文件夹';

  @override
  String get dataNewLocation => '新位置';

  @override
  String get dataPathHint => '文件夹的完整路径';

  @override
  String get dataOk => '好';

  @override
  String dataAdoptBody(String to, String from) {
    return '$to 里已经有 rApp 的数据，会直接用它，$from 里的不复制过去。会重启服务，正在连着的会话会断一次。';
  }

  @override
  String dataCopyBody(String from, String to) {
    return '会把 $from 里的数据复制到 $to，原来的留着不动。会重启服务，正在连着的会话会断一次。';
  }

  @override
  String get dataMoveTitle => '改数据目录的位置？';

  @override
  String get dataMoveConfirm => '改';

  @override
  String get dataEnvSet => '位置由环境变量 RAPP_HOME 决定';

  @override
  String get dataChangeLocation => '更改位置…';

  @override
  String get dataBackToDefault => '改回默认';

  @override
  String get dataTitle => '数据目录';

  @override
  String get dataLocation => '位置';

  @override
  String get dataOpen => '打开数据目录';

  @override
  String get iosLocalName => '本机名';

  @override
  String get iosLocalDataUsage => '数据用量';

  @override
  String get iosLocalCounting => '计算中…';

  @override
  String get iosLocalVersion => '版本';

  @override
  String get iosLocalKeepAwake => '屏幕常亮';

  @override
  String get iosLocalKeepAwakeNote => '有会话时屏幕不自动熄灭';

  @override
  String get iosLocalChangeAccess => '修改接入';

  @override
  String get iosLocalSetUpAccess => '设置接入';

  @override
  String get localTitle => '本机';

  @override
  String get localShow => '显示';

  @override
  String get localHide => '隐藏';

  @override
  String get localNotSet => '未设置';

  @override
  String get localRelayAddress => '接入点';

  @override
  String get localSave => '保存';

  @override
  String get localMultiAccount => '这台 Mac 上有多个账户同时登录：切到后台的账户，知道 rApp 设备密码就能从远处操作，不需要它的登录密码。请给每个账户设不同的设备密码。';

  @override
  String get localBadInstallerUrl => '安装包地址无效';

  @override
  String get localCantOpenBrowser => '无法打开浏览器';

  @override
  String get localCheckFileVault => 'FileVault 开着：重启后要先在这台 Mac 上解锁磁盘，远程连不上';

  @override
  String get localCheckDaemon => '后台服务没在运行：到 系统设置 → 通用 → 登录项 里打开 rApp';

  @override
  String get localCheckData => '数据放的位置开机后读不到：没登录时连不上这台 Mac';

  @override
  String get localCheckAutoRestart => '停电后不会自动开机：可以在 系统设置 → 能源 里打开';

  @override
  String get localCopiedConnect => '已复制连接串。它等同于密码，只发给本人';

  @override
  String get localAwake => '有活在跑时不睡';

  @override
  String get localAwakeNote => '终端在跑或在等你时，这台电脑不会自己睡着。合上盖子、电量低时照常睡。';

  @override
  String localAwakeHeld(int count) {
    return '$count 个终端在干活，这台电脑先不睡';
  }

  @override
  String get localAwakeHeldIdle => '终端刚闲下来，约 2 分钟后就能睡了';

  @override
  String get localAwakeFailing => '没能让这台电脑保持唤醒，它可能照常睡着。';

  @override
  String get localAutoLock => '远程 app 都关闭后自动锁屏';

  @override
  String get localNoLockOn => '「不锁屏」开着，暂不自动锁屏';

  @override
  String get localAutoLockNoteMac => '锁屏后，B 打开 app 时需要输入这台 Mac 的登录密码。';

  @override
  String get localAutoLockNotePc => '锁屏后，B 打开 app 时需要输入这台电脑的登录密码。';

  @override
  String get localNoServiceBinary => '找不到 rapp-service';

  @override
  String localDone(String action) {
    return '已执行：$action';
  }

  @override
  String get localCopiedId => '已复制 ID';

  @override
  String get localCopiedPassword => '已复制密码';

  @override
  String get localCopiedKey => '已复制 key';

  @override
  String get localShowQr => '显示二维码';

  @override
  String get localCopyId => '复制 ID';

  @override
  String get localNoIdYet => '（还没有）';

  @override
  String localLanAddresses(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '局域网地址（$count 个）',
    );
    return '$_temp0';
  }

  @override
  String get localPassword => '密码';

  @override
  String get localHidePassword => '隐藏密码';

  @override
  String get localShowPassword => '显示密码';

  @override
  String get localCopyPassword => '复制密码';

  @override
  String get localChangePassword => '修改密码';

  @override
  String get localCopyConnect => '复制连接串';

  @override
  String get localName => '名称';

  @override
  String get localNewPassword => '新密码';

  @override
  String get localPasswordNote => '改了以后，连着这台电脑的设备都会断开，要输新密码才能再连。';

  @override
  String get localSaved => '已保存';

  @override
  String get localPasswordSavedAnyway => '新密码已生效，但已登录设备的记录没清掉';

  @override
  String get localRelayConnected => '已连接';

  @override
  String get localRelayConnecting => '连接中';

  @override
  String localRelayConnectingWhy(String reason) {
    return '连接中：$reason';
  }

  @override
  String localRelayError(String reason) {
    return '出错：$reason';
  }

  @override
  String get localRelay => '中继';

  @override
  String get localChangeRelay => '修改中继';

  @override
  String get localStatus => '状态';

  @override
  String get localKeyChanged => '安全变更：中继换了 key';

  @override
  String get localNewKeyBad => '出错：新 key 不对';

  @override
  String get localKeyChangedNote => '这台设备已经和中继断开。请向管理中继的人要新 key，再输入。';

  @override
  String get localEnterNewKey => '输入新 key';

  @override
  String get localPaste => '粘贴';

  @override
  String get localCopyKey => '复制 key';

  @override
  String get localStart => '启动';

  @override
  String get localStop => '停止';

  @override
  String get localRestart => '重启';

  @override
  String get localService => '服务';

  @override
  String localServiceDown(String reason) {
    return '未运行（$reason）';
  }

  @override
  String get localServiceUp => '运行中';

  @override
  String get localPairedUnreadable => '已登录设备的记录读不出来，暂时只凭密钥放行';

  @override
  String get localPermissions => '权限';

  @override
  String get localDesktop => '桌面';

  @override
  String get localDesktopReady => '可供其他设备连接';

  @override
  String get localNoDesktop => '未检测到可共享的桌面';

  @override
  String get localResident => '常驻';

  @override
  String get localResidentSystem => '带系统服务';

  @override
  String get localResidentUser => '只为我';

  @override
  String get localDisplay => '显示器';

  @override
  String get localDisplayOn => '已连接显示器';

  @override
  String get localNoDisplay => '未检测到显示器';

  @override
  String localPermissionMarks(String screen, String access) {
    return '屏幕录制 $screen   辅助功能 $access';
  }

  @override
  String get localSessions => '会话';

  @override
  String localSessionsOpen(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 个被访问中',
    );
    return '$_temp0';
  }

  @override
  String get localCapsUnknown => '启动或更新后台服务后，可查看本机提供的共享能力。';

  @override
  String get localCapsDesktopTerminal => '本机支持桌面共享、端口分享和文本终端；暂不支持单应用共享。';

  @override
  String get localCapsDesktop => '本机支持桌面共享、端口分享；暂不支持单应用共享。';

  @override
  String get localCapsTerminal => '本机支持端口分享和文本终端；当前服务未提供桌面共享。';

  @override
  String get localCapsPorts => '本机支持端口分享；当前服务未提供桌面共享。';

  @override
  String get trustNote => '放开的种类只对这台的 Host 生效，别的终端照样要问你。追不回的删改、花钱、以你的名义对外、改安全设置本身，这 4 类永远要问，放不开。';

  @override
  String trustAppLabel(String device, String app) {
    return '让 Host 用 $device 上的 $app';
  }

  @override
  String get trustThisDevice => '本机';

  @override
  String get trustTitle => '放行';

  @override
  String get trustNoDevices => '还没有设备';

  @override
  String trustFailed(String error) {
    return '没有成功：$error';
  }

  @override
  String get trustRegretNoClose => '这一次放过去的不会收回，只是把这类命令的次数清零。';

  @override
  String trustRegretReadOnly(String kind) {
    return '会关掉 $kind，里面的命令都回到要你点';
  }

  @override
  String trustRegretReadOnlyMore(String kind, String others) {
    return '会关掉 $kind，里面的命令都回到要你点；还收回 $others';
  }

  @override
  String trustRegretOthers(String others) {
    return '收回 $others，次数清零？';
  }

  @override
  String get trustConfirm => '确定';

  @override
  String trustOneCommand(String command) {
    return '这一条命令：$command';
  }

  @override
  String trustPageTitle(String device) {
    return '放行 · $device';
  }

  @override
  String get trustLoading => '正在读取…';

  @override
  String get trustTooOld => '这台设备的 rApp 版本太旧，没有放行';

  @override
  String trustCantRead(String error) {
    return '读不到：$error';
  }

  @override
  String get trustBuiltinHeading => '内置的 4 类';

  @override
  String get trustOpenHeading => '已放开的';

  @override
  String get trustNoOthers => '没有别的';

  @override
  String get trustDefaultOpen => 'rApp 默认放开';

  @override
  String get trustRevoke => '收回';

  @override
  String get trustRecentHeading => '最近的记录';

  @override
  String get trustNoRecent => '最近 7 天没有记录';

  @override
  String get trustProposalsHeading => '可以交给 Host 的';

  @override
  String trustProposalCount(int count) {
    return '你放行过 $count 次，没拒绝过';
  }

  @override
  String get trustNotNeeded => '不用';

  @override
  String get trustHandToHost => '交给 Host';

  @override
  String trustWhen(int month, int day, String time) {
    return '$month月$day日 $time';
  }

  @override
  String get trustDecisionOpen => '已放开，直接做了';

  @override
  String get trustDecisionAllowedOnce => '允许了这一次';

  @override
  String get trustDecisionDenied => '拒绝了';

  @override
  String get trustDecisionVoid => '作废';

  @override
  String get trustDecisionExpired => '过期';

  @override
  String get trustDecisionRefused => '没让终端答';

  @override
  String get trustDecisionAnswered => '人答了确认框';

  @override
  String get trustDecisionOpened => '放开';

  @override
  String get trustDecisionClosed => '收回';

  @override
  String get trustWhoYou => '你';

  @override
  String get trustWhoTerminal => '一个终端';

  @override
  String get trustAlwaysAsk => '永远要问';

  @override
  String get trustUnknownCommand => '认不出的命令';

  @override
  String get trustListSeparator => '、';

  @override
  String trustYouSaid(String said) {
    return '你说：$said';
  }

  @override
  String get trustRegretted => '已标不该放';

  @override
  String get trustRegret => '这次不该放';

  @override
  String get trustOpenThisKind => '放开这一类';

  @override
  String trustOpenKind(String kind) {
    return '放开 $kind';
  }

  @override
  String get trustOpenThisOne => '放开 这一条';

  @override
  String get syncBlockPrefs => '设置';

  @override
  String get syncBlockInputs => '输入历史';

  @override
  String get syncBlockPins => '钉住的文字';

  @override
  String get syncBlockRules => '状态规则';

  @override
  String get syncBlockState => '状态';

  @override
  String get syncBlockDevices => '设备名';

  @override
  String get syncBlockGather => '项目数据';

  @override
  String get syncBlockWho => '能力目录';

  @override
  String get syncSynced => '已同步';

  @override
  String get syncPending => '有改动还没交上去';

  @override
  String syncPendingFor(int minutes) {
    return '有改动还没交上去（$minutes 分钟）';
  }

  @override
  String get syncLocal => '只存在本机';

  @override
  String get syncOld => '只存在本机（中心服务太旧）';

  @override
  String get syncWaiting => '连不上中心服务，连上后同步';

  @override
  String get syncQuickItems => '常用语、命令、星标、键盘布局';

  @override
  String get syncTitle => '同步';

  @override
  String get syncViaCenter => '设备之间的数据经中心服务同步';

  @override
  String syncUsingCenter(String device) {
    return '正在用 $device 上的中心服务';
  }

  @override
  String syncOtherCenter(String device) {
    return '$device 上也开着中心服务，各设备可能连到不同的那个，设置会对不上';
  }

  @override
  String get syncTurnItOff => '关掉它';

  @override
  String syncCenterSize(String size) {
    return '中心服务的数据有 $size';
  }

  @override
  String syncCenterSizeOver(String size) {
    return '中心服务的数据有 $size，占得比较多，可以清理一下';
  }

  @override
  String get syncCleanup => '清理…';

  @override
  String get syncRulesHistory => '状态规则的历史版本…';

  @override
  String syncDropInputsConfirm(String month) {
    return '删掉 $month 以前的输入历史？所有设备上都会删掉，删了找不回来。';
  }

  @override
  String get syncDelete => '删掉';

  @override
  String get syncDropFailed => '没删成，稍后再试';

  @override
  String syncDroppedEntries(int count) {
    return '删掉了 $count 条';
  }

  @override
  String get syncCleanupTitle => '清理中心服务的数据';

  @override
  String syncBlockSize(String name, String size) {
    return '$name：$size';
  }

  @override
  String get syncInputsHint => '选一个月份，删掉它以前的全部输入历史。';

  @override
  String get syncLoading => '读取中…';

  @override
  String get syncNoInputs => '中心服务上没有输入历史';

  @override
  String syncMonthLine(String month, int count, String size) {
    return '$month：$count 条，$size';
  }

  @override
  String syncDropBeforeMonth(String month) {
    return '删掉 $month 以前的';
  }

  @override
  String get syncPinsHint => '在剪贴板里取消固定，所有设备上都会删掉。';

  @override
  String get syncOldRules => '状态规则的旧版本';

  @override
  String get syncOpenRulesHistory => '打开状态规则的历史版本…';

  @override
  String get syncVersionDeleted => '（这一版是删除）';

  @override
  String get syncVersionUnreadable => '读不到这一版';

  @override
  String get syncRestored => '已恢复这一版';

  @override
  String get syncRestoreFailed => '没恢复成';

  @override
  String get syncRestore => '恢复这一版';

  @override
  String syncDropVersionsConfirm(String when) {
    return '删掉 $when 以前的旧版本？当前在用的那一版不会删。';
  }

  @override
  String get syncDropVersionsFailed => '没删成';

  @override
  String syncDroppedVersions(int count) {
    return '删掉了 $count 个旧版本';
  }

  @override
  String get syncRulesHistoryTitle => '状态规则的历史版本';

  @override
  String get syncHistoryNeedsCenter => '连上支持历史版本的中心服务后才能看';

  @override
  String get syncNoRules => '还没有我的状态规则';

  @override
  String get syncAllRules => '全部规则';

  @override
  String get syncVersionInUse => '（在用）';

  @override
  String get syncVersionDeletedMark => '（删除）';

  @override
  String get syncDropBeforeTooltip => '删掉这一版以前的旧版本';

  @override
  String get permRestart => '重启';

  @override
  String get permOpenSettings => '打开系统设置';

  @override
  String get permResetRecords => '设置里已经打开了还是 ✗？重置授权记录';

  @override
  String get permAccessibilityManual => '辅助功能的旧记录要在系统设置里删：选中 rApp，点「−」，再重新添加。';

  @override
  String permAutoCheck(String button) {
    return '授权后这里会自动变成 ✓；如果一直不变，点「$button」。';
  }

  @override
  String get permGuideTitle => '让另一台电脑使用这台电脑上的 app';

  @override
  String get permServiceNotRunning => '服务未运行';

  @override
  String get permRestartService => '重启服务';

  @override
  String get permLater => '稍后';

  @override
  String get permDone => '完成';

  @override
  String stateConnected(String url) {
    return '已连上 $url';
  }

  @override
  String get stateUnreachable => '连不上';

  @override
  String get stateNone => '没找到中心服务';

  @override
  String get stateOff => '已关';

  @override
  String get stateConnecting => '连接中…';

  @override
  String get stateShareLink => '分享外链';

  @override
  String get stateShareForever => '默认永久';

  @override
  String stateShareDays(int days) {
    return '默认 $days 天';
  }

  @override
  String get stateShareNotSet => '还没填';

  @override
  String get stateTitle => '中心服务';

  @override
  String get stateAuto => '自动';

  @override
  String get stateModeOff => '关';

  @override
  String get stateManual => '手填地址';

  @override
  String get accessLogTitle => '访问记录';

  @override
  String get accessLogRefresh => '刷新';

  @override
  String accessLogReadFailed(String error) {
    return '读取失败：$error';
  }

  @override
  String get accessLogLoading => '读取中…';

  @override
  String get accessLogEmpty => '（还没有记录）';

  @override
  String get accessLogMore => '更多';

  @override
  String get accessLogOpenFolder => '打开日志文件夹';

  @override
  String get appLockTitle => '应用锁';

  @override
  String get appLockAskFirst => '打开 rApp 先输密码';

  @override
  String appLockWhose(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': '这是谁的设备',
        'other': '这是谁的电脑',
      },
    );
    return '$_temp0';
  }

  @override
  String get appLockMine => '我自己的';

  @override
  String appLockNotMine(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': '这不是我的设备',
        'other': '这不是我的电脑',
      },
    );
    return '$_temp0';
  }

  @override
  String appLockQuick(String method) {
    String _temp0 = intl.Intl.selectLogic(
      method,
      {
        'face': '用面容解锁',
        'other': '用指纹解锁',
      },
    );
    return '$_temp0';
  }

  @override
  String appLockPublicNote(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': '别人连不进来；离开超过 1 分钟就清除。',
        'other': '别人连不进来；关掉窗口就清除。',
      },
    );
    return '$_temp0';
  }

  @override
  String get appLockChangePin => '改密码';

  @override
  String get appLockWipeQuit => '清除并退出';

  @override
  String get appLockWipeAsk => '清除并退出？';

  @override
  String appLockWipeBody(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': '会删掉这台设备上的 rApp 数据，然后退出。',
        'other': '会删掉这台电脑上的 rApp 数据，然后退出。',
      },
    );
    return '$_temp0';
  }

  @override
  String appLockWipeFailed(String why) {
    return '没清掉：$why';
  }

  @override
  String get appLockNewPin => '新密码（4 到 20 个字符）';

  @override
  String get appLockWrong => '密码不对，再试一次';

  @override
  String appLockWait(int seconds) {
    return '输错太多次，$seconds 秒后再试';
  }

  @override
  String get appLockEnterPin => '输入密码';

  @override
  String get appLockAgain => '再输一遍';

  @override
  String get appLockMismatch => '两次不一样，再输一遍';

  @override
  String appLockNotSet(String error) {
    return '没设上：$error';
  }

  @override
  String get appLockEnterCurrent => '输入现在的密码';

  @override
  String get appLockChanged => '密码改好了';

  @override
  String get appLockCurrentWrong => '现在的密码不对，没改';

  @override
  String get lockFirstRunSetPin => '设一个密码（4 到 20 个字符）';

  @override
  String get lockFirstRunPreparing => '这台还在准备，稍等几秒再试';

  @override
  String get lockFirstRunMismatch => '两次不一样，重新设';

  @override
  String get lockFirstRunOk => '好';

  @override
  String lockFirstRunQuickAsk(String method) {
    String _temp0 = intl.Intl.selectLogic(
      method,
      {
        'face': '以后用面容解锁？',
        'other': '以后用指纹解锁？',
      },
    );
    return '$_temp0';
  }

  @override
  String get lockFirstRunNo => '不用';

  @override
  String lockFirstRunWhose(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': '这是谁的设备？',
        'other': '这是谁的电脑？',
      },
    );
    return '$_temp0';
  }

  @override
  String get lockFirstRunLater => '以后再说';

  @override
  String get lockScreenHubStuck => '连不上 rApp 的后台，退出再开试试';

  @override
  String get lockScreenUnlockReason => '解锁 rApp';

  @override
  String get lockScreenWiping => '正在清除…';

  @override
  String get lockScreenWipeData => '清除本机数据';

  @override
  String get lockScreenQuit => '退出';

  @override
  String get lockScreenBroken => '锁的记录读不出来了';

  @override
  String lockScreenWaitMinutes(int minutes) {
    return '输错太多次，不到 $minutes 分钟就能再试';
  }

  @override
  String get lockScreenForgot => '忘了密码';

  @override
  String get wipeForgotBody => '会删掉这台设备上的 rApp 数据：已加的设备、接入 key、记住的密码、收发的文件。你自己的其它文件不动。删不掉已经被拷走的东西，怀疑泄露就去改被控端密码。';

  @override
  String get wipeNoReason => '原因没有记下';

  @override
  String wipeLastLeft(String items) {
    return '上次没清完：$items';
  }

  @override
  String get wipeJoin => '；';

  @override
  String get wipeNoCli => '找不到 rapp 命令，没法清除';

  @override
  String get wipeYes => '清除';

  @override
  String get keypadDelete => '删一位';

  @override
  String get keypadDone => '确定';

  @override
  String idleNotice(int secs) {
    return '$secs 秒后锁上，动一下就不锁';
  }

  @override
  String get licensesTitle => '开源许可';

  @override
  String get licensesThanks => 'rApp 用到了这些开源项目，感谢它们的作者。';

  @override
  String licensesLine(String use, String license) {
    return '$use。$license 许可';
  }

  @override
  String get licensesFullTexts => '许可原文';

  @override
  String get licensesNameSherpaOnnx => 'sherpa-onnx（k2-fsa）';

  @override
  String get licensesNameOnnxRuntime => 'ONNX Runtime（Microsoft）';

  @override
  String get licensesNameOrt => 'ort（pyke）';

  @override
  String get licensesNameRimeIce => '雾凇拼音';

  @override
  String get licensesNameMarkdown => 'markdown（Dart）';

  @override
  String get licensesNameConpty => 'ConPTY（Microsoft）';

  @override
  String get licensesNameWebview2 => 'WebView2 SDK（Microsoft）';

  @override
  String get licensesNameNet => 'Tokio、Quinn、rustls';

  @override
  String get licensesNameP2l => 'PSD2Live 网页播放器';

  @override
  String get licensesNerdLicense => 'MIT（图标各有许可）';

  @override
  String get licensesUseXAsr => '离线语音识别的中英文模型。模型不在安装包里，你点「下载」后才从 GitHub 或 ModelScope 下载';

  @override
  String get licensesUseSherpaOnnx => '提供转换好的 X-ASR 模型下载；识别的解码方法参考了它';

  @override
  String get licensesUseOnnxRuntime => '在本机运行语音模型';

  @override
  String get licensesUseOrt => 'ONNX Runtime 的 Rust 接口和编译好的库';

  @override
  String get licensesUseVoicekey => '安卓的录音和识别接口，改自它';

  @override
  String get licensesUseLibrime => '内置输入法的引擎';

  @override
  String get licensesUseRimeIce => '内置输入法的词库和方案';

  @override
  String get licensesUseMarkdown => '解析取来的 Markdown 文档';

  @override
  String get licensesUseGascity => '终端程序状态的探测和扫描，移植自它';

  @override
  String get licensesUseZellij => '终端程序状态报告的解析，移植自它';

  @override
  String get licensesUseConpty => 'Windows 文本终端的运行时';

  @override
  String get licensesUseWebview2 => 'Windows 上显示项目画布';

  @override
  String get licensesUseWebkitgtk => 'Linux 上显示项目画布，用的是系统装的';

  @override
  String get licensesUseJetbrainsMono => '终端和等宽文字的字体';

  @override
  String get licensesUseNerdFonts => '终端里的图标和 Powerline 符号';

  @override
  String get licensesUseNet => '网络连接';

  @override
  String get licensesUseRoundtable => 'iPhone、iPad 上的「圆桌骑士」这一页';

  @override
  String get licensesUseP2l => '让「圆桌骑士」里的角色动起来';

  @override
  String get licensesUseFlutter => '界面';

  @override
  String firewallAllowTitle(String port) {
    return '允许访问 UDP $port';
  }

  @override
  String get firewallUfwHelp => '使用 UFW 时，在本机终端执行以下命令，仅允许指定设备访问。使用其他防火墙时，请添加对应的 UDP 入站规则。';

  @override
  String get firewallPeerLabel => '允许访问的设备 IP';

  @override
  String get firewallPeerEmpty => '输入对方设备的 IPv4 或 IPv6 地址后显示命令。';

  @override
  String get firewallAfter => '修改规则后请让对方重试连接。旧拦截记录会保留一段时间；没有拦截记录也不代表网络一定畅通。';

  @override
  String get firewallCopyCommand => '复制命令';

  @override
  String get firewallCopied => '已复制放行命令';

  @override
  String firewallBlocked(String peers, String port) {
    return '最近 10 分钟检测到 UFW 拦截了来自 $peers 的 UDP $port 请求。请确认已允许这些设备访问，再重试连接。';
  }

  @override
  String get firewallPeerJoin => '、';

  @override
  String firewallUfwOn(String port) {
    return '检测到 UFW 已启用。请确认允许其他设备访问本机 UDP $port；服务运行中不代表端口已放行。';
  }

  @override
  String firewallLan(String port) {
    return '局域网直连使用 UDP $port。其他设备连接超时时，请检查本机防火墙是否允许此端口。';
  }

  @override
  String get firewallNoRecord => '未找到最近的 UFW 拦截记录，这不代表端口已放行。';

  @override
  String get firewallUnchecked => '尚未确认拦截记录；可授权检查系统日志。';

  @override
  String get firewallChecking => '检查中…';

  @override
  String get firewallCheck => '授权检查拦截记录';

  @override
  String get firewallHowTo => '放行方法';

  @override
  String get firewallCheckNote => '检查只读取最近的 UFW 日志，可能要求管理员认证，不会修改防火墙规则。';

  @override
  String get linuxUpdateNoCheck => '暂时无法检查更新，可打开发布页面';

  @override
  String get linuxUpdateNoBrowser => '无法打开浏览器';

  @override
  String linuxUpdateCurrent(String version) {
    return '当前 $version · Omarchy / Linux';
  }

  @override
  String get linuxUpdateChecking => '正在检查';

  @override
  String linuxUpdateNoAsset(String version) {
    return '$version 尚未提供 Linux 安装包';
  }

  @override
  String linuxUpdateOlder(String version) {
    return 'Linux 已发布版本 $version 早于当前版本，无需降级';
  }

  @override
  String linuxUpdateLatest(String version) {
    return '当前已是 Linux 最新发布 $version';
  }

  @override
  String linuxUpdateBehind(String version, String newest) {
    return 'Linux 包停在 $version，最新版 $newest 还没出 Linux 包';
  }

  @override
  String linuxUpdateNewer(String version) {
    return 'Linux 最新发布 $version · 安装包使用系统软件包管理器安装';
  }

  @override
  String get linuxUpdatePage => '发布页面';

  @override
  String get linuxUpdatePackage => '下载 Linux 安装包';

  @override
  String get linuxUpdatePortable => '下载 Linux 便携包';

  @override
  String get updateTitle => '版本与升级';

  @override
  String get updateCheck => '检查更新';

  @override
  String get updateApply => '立即升级';

  @override
  String get updateApplyAnyway => '仍然安装';

  @override
  String get updateDismiss => '这一版先不装';

  @override
  String get updateOpenPage => '打开安装包';

  @override
  String get updateReinstall => '下载安装包';

  @override
  String get updateAuto => '自动升级';

  @override
  String get updateRollback => '回到上一版';

  @override
  String get androidUpdateUpdate => '更新';

  @override
  String get androidUpdateOpenSettings => '去设置';

  @override
  String get androidUpdateInstall => '安装';

  @override
  String get androidUpdateRetry => '重试';

  @override
  String get shareTitle => '分享外链';

  @override
  String get shareBadBase => '要写 https:// 开头的地址';

  @override
  String get shareNoKey => '要填密钥';

  @override
  String shareNotSaved(String error) {
    return '没存下来：$error';
  }

  @override
  String get shareBase => '服务地址';

  @override
  String get shareKey => '密钥';

  @override
  String get shareExpiry => '默认有效期';

  @override
  String get shareSave => '保存';

  @override
  String get rimeFolderHintAndroid => '把 Rime 目录放进 Android/data/com.rapphub.rapp/files/Rime 后可选';

  @override
  String get rimeFolderHintIos => '把 Rime 目录放进「文件」→ rApp → Rime 后可选';

  @override
  String get rimeDeploying => '部署中…';

  @override
  String get rimeReady => '就绪';

  @override
  String rimeError(String message) {
    return '出错：$message';
  }

  @override
  String get rimeBundled => '自带雾凇';

  @override
  String get rimeMine => '我的目录';

  @override
  String get rimeRedeploy => '重新部署';

  @override
  String get pushPage => '通知';

  @override
  String get pushSwitchIos => '推送通知';

  @override
  String get pushSwitchAndroid => '后台提醒';

  @override
  String get pushNoteIos => '有事等你时，就算 rApp 没开，手机上也弹一条「有 1 件事等你」。只带件数，不带命令、会话名、电脑名。';

  @override
  String get pushNoteAndroid => '有事等你时，就算 rApp 在后台，手机上也弹一条「有 1 件事等你」。为此 rApp 要一直在后台运行，会多耗电。';

  @override
  String get pushWorking => '正在打开…';

  @override
  String get pushDenied => 'rApp 的通知被关了，请到系统设置里打开。';

  @override
  String get pushNoEntitlement => '这个版本还收不到推送。';

  @override
  String get pushNotSetUp => '推送服务还没开通。';

  @override
  String get pushFailed => '没打开，稍后再试。';

  @override
  String get pushQuiet => '安静时段';

  @override
  String pushQuietNote(String from, String to) {
    return '$from–$to 不弹通知。';
  }

  @override
  String get pushQuietFrom => '开始';

  @override
  String get pushQuietTo => '结束';

  @override
  String get pushVendor => '允许后台运行';

  @override
  String get pushVendorNote => '有些手机会关掉后台的 app。请允许 rApp 自启动、后台运行，电池设为不限制。';

  @override
  String get pushVendorNone => '没打开设置页。请到系统设置的应用管理里找 rApp。';

  @override
  String get pushTitle => 'rApp';

  @override
  String pushNeeds(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '有 $n 件事等你',
    );
    return '$_temp0';
  }

  @override
  String pushWatching(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'rApp 在替你看着 $n 台电脑',
      zero: 'rApp 在替你看着有没有事等你',
    );
    return '$_temp0';
  }

  @override
  String get pushChannelNeeds => '等你的事';

  @override
  String get pushChannelWatch => '后台提醒';

  @override
  String get pushChannelSec => '安全巡检';

  @override
  String get trustApproveHeading => '审批放行';

  @override
  String get trustApproveNote => 'AI 工具的这几类请求会自动放行，不再问你。危险命令照样每次问。';

  @override
  String trustApproveSession(String term) {
    return '这个会话 · $term';
  }

  @override
  String trustApproveProject(String project) {
    return '这个项目 · $project';
  }

  @override
  String get trustDecisionAllowedSession => '这个会话都允许';

  @override
  String get trustDecisionAllowedProject => '这个项目都允许';

  @override
  String get trustDecisionAllowedByRule => '按审批放行自动允许';

  @override
  String get trustWhoRule => '审批放行';

  @override
  String get secTitle => '安全巡检';

  @override
  String get secScheduled => '定时巡检';

  @override
  String get secPhoneNote => '定时巡检在电脑上打开';

  @override
  String get secCheckNow => '现在查一次';

  @override
  String get secChecking => '正在查…';

  @override
  String secWhoChecks(String name) {
    return '现在是 $name 在查';
  }

  @override
  String get secNobody => '现在谁也没在查';

  @override
  String secBoth(String names) {
    return '$names 都在查，关掉一台';
  }

  @override
  String get secAnd => ' 和 ';

  @override
  String secTakeAsk(String name) {
    return '现在是 $name 在查，换到这台吗？';
  }

  @override
  String get secTake => '换到这台';

  @override
  String secNotHere(String name) {
    return '这台不在查。在 $name 上查';
  }

  @override
  String get secNotHereNobody => '现在谁也没在查。在一台电脑上打开「定时巡检」';

  @override
  String get secBusy => '正在查，等一会儿再试';

  @override
  String secFailed(String why) {
    return '没做成：$why';
  }

  @override
  String secCantRead(String why) {
    return '读不到：$why';
  }

  @override
  String get secLoading => '正在读…';

  @override
  String secDaily(int high, int medium, int low) {
    return '安全巡检：昨天 $high 件高、$medium 件中、$low 件低';
  }

  @override
  String secDailyLearning(int high, int medium, int low) {
    return '安全巡检：昨天 $high 件高、$medium 件中、$low 件低。还在熟悉你的设备';
  }

  @override
  String get secCoverage => '没查全';

  @override
  String get secNone => '没有发现';

  @override
  String get secHistory => '历史';

  @override
  String get secMarkedNormal => '我说过正常的';

  @override
  String secUntil(String date) {
    return '到 $date';
  }

  @override
  String get secForGood => '一直';

  @override
  String get secLevelHigh => '高';

  @override
  String get secLevelMedium => '中';

  @override
  String get secLevelLow => '低';

  @override
  String secHeading(String level) {
    return '安全巡检 · $level';
  }

  @override
  String secLine(String label, String value) {
    return '$label：$value';
  }

  @override
  String get secWho => '谁';

  @override
  String get secFrom => '从哪';

  @override
  String get secTarget => '连了谁';

  @override
  String get secCount => '几次';

  @override
  String get secEffect => '后果';

  @override
  String get secFix => '怎么办';

  @override
  String get secNote => '说明';

  @override
  String get secMine => '自家设备';

  @override
  String get secNotMine => '不认得的设备';

  @override
  String get secSeenBefore => '见过';

  @override
  String get secNeverSeen => '以前没见过';

  @override
  String secTargetId(String id) {
    return '编号 $id';
  }

  @override
  String secCountSpan(String span, int n) {
    return '$span 共 $n 次';
  }

  @override
  String secLocks(int waves, int max) {
    return '被锁 $waves 波，最长 $max 秒';
  }

  @override
  String secLocksIp(int waves, int max) {
    return '同一个公网 IP 被锁 $waves 波，最长 $max 秒';
  }

  @override
  String get secLocked => '有连接被锁';

  @override
  String secHit(String names) {
    return '$names 这段时间连不上';
  }

  @override
  String get secListSep => '、';

  @override
  String secQuietUntil(String date) {
    return '$date 前不提醒，照样记';
  }

  @override
  String get secActOk => '正常';

  @override
  String get secActQuiet => '30 天别报';

  @override
  String get secActMine => '是我加的';

  @override
  String get secActRevoke => '吊销这台';

  @override
  String get secActLater => '稍后再说';

  @override
  String get secRevokeBody => '这台要在中继那边吊销。把下面这条命令交给中继管理员：';

  @override
  String get secRevokeOnComputer => '也可以到电脑上的 rApp 里吊销：打开这条发现，点「吊销这台」';

  @override
  String secRevokeAsk(String name) {
    return '吊销 $name？';
  }

  @override
  String get secRevokeAskBody => '吊销以后，这台要重新添加才能再连进来。中继会马上断开它。';

  @override
  String get secRevokeYes => '吊销';

  @override
  String secRevokeDone(String name) {
    return '已吊销 $name。它要重新添加才能再连进来';
  }

  @override
  String secRevokeAlready(String name) {
    return '$name 已经吊销过了';
  }

  @override
  String get secStateNew => '新';

  @override
  String get secStateSeen => '已看';

  @override
  String get secStateNormal => '正常';

  @override
  String get secStateDone => '已处理';

  @override
  String get devicesIdGone => '这个 ID 已经不在了';

  @override
  String get devicesIdGoneRemove => '删掉';

  @override
  String get devicesIdGoneReadd => '重新添加';

  @override
  String secParen(String text, String note) {
    return '$text（$note）';
  }

  @override
  String secAlso(String a, String b) {
    return '$a，$b';
  }

  @override
  String get secHand => '交给 Host';

  @override
  String get secHandSent => '已经交给 Host';

  @override
  String get secNoHost => '这台没有 Host。换到有 Host 的那台';

  @override
  String secCrewOn(String name) {
    return '安全巡检小弟：$name 在当班';
  }

  @override
  String secCrewMissed(String name) {
    return '安全巡检小弟：$name 在当班，最近两次没回';
  }

  @override
  String pushSec(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '安全巡检：有 $n 件要你看',
    );
    return '$_temp0';
  }
}
