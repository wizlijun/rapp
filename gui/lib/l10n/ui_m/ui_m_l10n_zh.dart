// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'ui_m_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class UiML10nZh extends UiML10n {
  UiML10nZh([String locale = 'zh']) : super(locale);

  @override
  String msKeptStop(String name, String device, int count) {
    return '「$name」@ $device：10 分钟里断了 $count 次，先不自动重开了。查一下原因，再点「恢复」';
  }

  @override
  String msModelTier(String title, String mark, String tier, String project, String least) {
    return '「$title」在用 $mark（$tier档），项目「$project」要求至少$least档';
  }

  @override
  String msHostCronPending(String name, String when) {
    return 'Host 加了一条定时命令「$name」（$when），等你看过再批准';
  }

  @override
  String msPairedNew(String name, String when) {
    return '「$name」用设备密码连上了这台电脑（$when）。不是你加的，就改设备密码';
  }

  @override
  String get msComponentsUnreadable => '组件设置读不出来，已按默认运行';

  @override
  String get msEnded => '已结束';

  @override
  String get msDeviceOffline => '设备离线';

  @override
  String get msReconnect => '重连';

  @override
  String get msNoTermPort => '这台主控台还不能看终端会话';

  @override
  String msCovered(String name) {
    return 'A 上「$name」的弹窗挡住了点击';
  }

  @override
  String msCoveredDesktop(String name) {
    return 'A 上「$name」的弹窗挡住了点击，请打开桌面会话处理';
  }

  @override
  String msOpenedOnA(String name) {
    return 'A 上打开了「$name」';
  }

  @override
  String get msDesktopLock => '远程电脑已锁屏；输入系统密码解锁';

  @override
  String get msChildLock => '远程电脑已锁屏；请在主窗口输入系统密码解锁';

  @override
  String get msUserModeLock => '这台电脑没装系统服务，要在本机解锁';

  @override
  String get msPreloginCard => '未登录，只能打开桌面';

  @override
  String get msElevatedBlocked => '这个窗口以管理员身份运行，这台电脑没装系统服务，不能远程操作';

  @override
  String get msSasBlocked => '这台电脑现在收不到 Ctrl+Alt+Del';

  @override
  String get msOtherUserViewOnly => '别的用户正在用这台电脑的屏幕，现在只能看';

  @override
  String get msOtherUserCard => '别的用户在用屏幕，只能看';

  @override
  String get msScreenAdded => 'A 多了一块屏，在顶栏的屏幕菜单里切过去';

  @override
  String msQuickNotSaved(String why) {
    return '快捷区设置没有保存：$why';
  }

  @override
  String msOpenedWith(String device, String app) {
    return '已在 $device 上用 $app 打开';
  }

  @override
  String msAppSays(String app, String what) {
    return '$app：$what';
  }

  @override
  String msAtSays(String title, String device, String what) {
    return '$title @ $device：$what';
  }

  @override
  String msAtSaysGuessed(String title, String device, String what) {
    return '$title @ $device：$what（推断）';
  }

  @override
  String get msTidiedSent => '已用 AI 整理并发出';

  @override
  String get msTidiedKept => 'AI 整理好了，放在写作面板里';

  @override
  String msSaidKept(String app) {
    return '刚才说的话放进了 $app 的输入框';
  }

  @override
  String get msSaidKeptEnded => '会话已经结束，刚才说的话下次打开它时在输入框里';

  @override
  String get msHintSep => '；';

  @override
  String get msCenterUnreachable => '中心服务连不上，先用本机的';

  @override
  String msCenterBig(String size) {
    return '中心服务的数据有 $size，占得比较多，可以在「同步」里清理一下';
  }

  @override
  String msStateGap(String name) {
    return '$name 有一段状态没收到';
  }

  @override
  String get msDisconnected => '已断开';

  @override
  String get msHostNoTerm => '组件开了，但终端没出来';

  @override
  String msHostNotUp(String name, String why) {
    return '$name没起来：$why';
  }

  @override
  String get msCantReachDevice => '连不上这台设备';

  @override
  String get msComponentChanged => '组件刚被改过，请再试一次';

  @override
  String msHostStarting(String name) {
    return '$name正在起来';
  }

  @override
  String msHostRestarting(String name) {
    return '$name正在重新上岗';
  }

  @override
  String get msNoAnswerLong => '等了很久没有回音';

  @override
  String get msThisDevice => '本机';

  @override
  String msIgnoreNotSaved(String why) {
    return '忽略的提醒没有保存：$why';
  }

  @override
  String msTermHistoryNotChanged(String why) {
    return '「记录终端历史」没改成：$why';
  }

  @override
  String get msTermSettingsDiskFull => '设置文件写不进去，看看磁盘是不是满了';

  @override
  String get msTermSettingsBroken => '终端的设置文件 term.json 坏了，改好再试';

  @override
  String get msCronNoApproval => '这条任务不用批准';

  @override
  String msCronApproveFailed(String error) {
    return '没批准成：$error';
  }

  @override
  String get msCronNotConnected => '没连上，等连上再批准';

  @override
  String get msUnknownError => '未知错误';

  @override
  String msCronStopFailed(String error) {
    return '没停成：$error';
  }

  @override
  String msHostSuggest(String device, int count) {
    return '这台 $device 上有 $count 个终端在干活 · 让 Host 帮你盯着？';
  }

  @override
  String get msFolded => '在总览里折叠了，没有连接';

  @override
  String msDetachFailed(String error) {
    return '分离没成功：$error';
  }

  @override
  String get msHubUnavailable => 'rapp-hub 不可用';

  @override
  String get msHubExited => 'rapp-hub 已退出 — 重启 rApp 以恢复';

  @override
  String get msHubRestarting => 'rapp-hub 已退出，正在自动重启…';

  @override
  String get msAnotherDevice => '另一台设备';

  @override
  String msNeedRappRun(String by, String title, String what) {
    return '$by 想在 $title 运行 $what · 要你允许';
  }

  @override
  String msNeedSessionDropped(String app, String device, String why) {
    return '$app @ $device 已断开：$why';
  }

  @override
  String msNeedDevicePassword(String device) {
    return '$device 需要密码';
  }

  @override
  String msNeedDeviceOffline(String device) {
    return '$device 离线';
  }

  @override
  String get msOnline => '在线';

  @override
  String get msOffline => '离线';

  @override
  String get msHubNotRunning => 'rapp-hub 没有在运行';

  @override
  String msInUseOn(String device) {
    return '在 $device 上用着';
  }

  @override
  String msOpenOn(String devices) {
    return '在 $devices 上开着';
  }

  @override
  String get msListSep => '、';

  @override
  String msClearedEnded(int count) {
    return '已清掉 $count 个已结束的终端';
  }

  @override
  String get msNewingTerm => '正在新建终端…';

  @override
  String get msReopeningTerm => '正在重开终端…';

  @override
  String get msNoDirHome => '原来的目录没有记下，已在家目录新开';

  @override
  String get msSendLinkLost => '连接已断开，内容尚未发送';

  @override
  String get msNoticeCloseIt => '关掉它';

  @override
  String get msNoticeInDesktop => '在桌面会话里处理';

  @override
  String get msOpen => '打开';

  @override
  String get msNoticeDismiss => '关闭提示';

  @override
  String get msDesktop => '桌面';

  @override
  String msUnlockFailed(String why) {
    return '无法解锁：$why';
  }

  @override
  String msSessionDropped(String app, String why) {
    return '$app 已断开：$why';
  }

  @override
  String msEndedApp(String app) {
    return '已结束 $app';
  }

  @override
  String msEndingApp(String app) {
    return '正在结束 $app';
  }

  @override
  String get msHubNoPort => 'rapp-hub 没有给出嵌入端口';

  @override
  String msOpenedAppOn(String app, String device) {
    return '已打开 $app @ $device';
  }

  @override
  String msPrefsNotSaved(String why) {
    return '偏好没有保存：$why';
  }

  @override
  String get msNew => '新建';

  @override
  String get msRestore => '恢复';

  @override
  String get msNoTermWindow => '这台设备没有可用的终端窗口';

  @override
  String get msRestoringTerm => '正在恢复终端…';

  @override
  String msRestored(int count) {
    return '已恢复 $count 个终端';
  }

  @override
  String get msLatestWhy => '接的是这个目录最近一次对话，可能不是原来那次';

  @override
  String msSomeLatestWhy(int count) {
    return '其中 $count 个接的是这个目录最近一次对话，可能不是原来那次';
  }

  @override
  String get msTooOldPark => '这台设备的 rApp 太旧，不能收起终端';

  @override
  String msParked(String name) {
    return '已收起 $name';
  }

  @override
  String get msResumingTerm => '正在接回终端…';

  @override
  String msResumed(String name) {
    return '已接回 $name';
  }

  @override
  String get msTermStillOpen => '这个终端还开着';

  @override
  String get msTooOldResume => '这台设备的 rApp 太旧，不能接回终端';

  @override
  String get msNoTermWindowInstall => '这台设备没有可用的终端窗口，请在设备上安装终端并登录桌面后重试';

  @override
  String get msNewingTermWait => '正在新建终端，请稍候';

  @override
  String get msTerminalApp => '终端';

  @override
  String msDialogNamed(String text) {
    return '系统框「$text」';
  }

  @override
  String get msDialogAccessibility => '辅助功能授权框';

  @override
  String get msDialogOpenCheck => '打开前的安全确认框';

  @override
  String get msDialogPassword => '要输入密码的框';

  @override
  String get msDialogSystem => '一个系统提示框';

  @override
  String get msRetry => '重试';

  @override
  String get msTryOtherTermApp => '换一个终端 app';

  @override
  String get msSeeDiag => '看诊断';

  @override
  String msSwitchedTermApp(String app) {
    return '换成「$app」再试';
  }

  @override
  String get msOtherScreenTip => '不在这块屏上就换一块屏看看';

  @override
  String get msSwitchedDesktopTip => '已切到它的桌面，不在这块屏上就换一块屏看看';

  @override
  String get msSwitchedDesktop => '已切到它的桌面';

  @override
  String msInsteadLocal(String app) {
    return '不能控制「$app」，这次开在「终端」里。要用 $app，到「系统设置 › 隐私与安全性 › 自动化」里，打开 rApp 下面的「$app」';
  }

  @override
  String msInsteadRemote(String app) {
    return '不能控制「$app」，这次开在「终端」里。要用 $app，到那台 Mac 的「系统设置 › 隐私与安全性 › 自动化」里，打开 rApp 下面的「$app」';
  }

  @override
  String msWaitedSecs(int secs) {
    return '，等了 $secs 秒';
  }

  @override
  String get msNewTermStuck => '新建终端还没开出来，不知道卡在哪';

  @override
  String msNewTermStuckSecs(int secs) {
    return '新建终端等了 $secs 秒还没开出来，不知道卡在哪';
  }

  @override
  String get msThisMac => '这台 Mac';

  @override
  String get msThatMac => '那台 Mac';

  @override
  String msAutomationIn(String mac) {
    return '到$mac 的「系统设置 › 隐私与安全性 › 自动化」里';
  }

  @override
  String msDialogLocalAllow(String what) {
    return '屏幕上弹出了$what，挡住了新建终端：点「允许」后再试一次';
  }

  @override
  String msDialogLocalHandle(String what) {
    return '屏幕上弹出了$what，挡住了新建终端：处理完再试一次';
  }

  @override
  String msDialogRemoteAllow(String what) {
    return '被控 Mac 上弹出了$what，挡住了新建终端：请到那台 Mac 的桌面上点「允许」，点完再新建';
  }

  @override
  String msDialogRemoteHandle(String what) {
    return '被控 Mac 上弹出了$what，挡住了新建终端：请到那台 Mac 的桌面上处理，处理完再新建';
  }

  @override
  String get msOffScreenLocal => '这台 Mac 的屏幕上现在不是这个账户，系统的授权框弹不出来：先登录这个账户，再新建';

  @override
  String get msOffScreenRemote => '被控 Mac 的屏幕上现在不是这个账户，系统的授权框弹不出来：先在那台 Mac 上登录这个账户，再新建';

  @override
  String msConsentRemote(String app, String two) {
    return '被控 Mac 上弹出了授权框「“rApp”想要控制“$app”」：请在那台 Mac 上点「允许」$two，点完再新建';
  }

  @override
  String get msTwoPrompts => '（可能连着两个）';

  @override
  String msNotAsked(String app, String mac, String settings) {
    return 'rApp 还没有控制「$app」的权限，$mac 屏幕上也没有弹出询问：$settings，打开 rApp 下面的「$app」';
  }

  @override
  String msSlowApp(String app, String waited, String mac) {
    return '「$app」没有及时回应，窗口没开出来$waited；$mac 正忙：等一会再试';
  }

  @override
  String msNoAnswerPerm(String app, String waited, String mac, String settings, String also) {
    return '「$app」没有回应，窗口没开出来$waited；rApp 在$mac 上还缺控制它的权限：$settings，打开 rApp 下面的「$app」$also';
  }

  @override
  String get msAlsoSystemEvents => '和「System Events」';

  @override
  String msMayNotControl(String mac, String app, String settings) {
    return '$mac 不允许 rApp 控制「$app」：$settings，打开 rApp 下面的「$app」';
  }

  @override
  String get msTermNoStart => '终端 app 收到了，但新终端 10 秒没启动起来';

  @override
  String get msLauncherNoAnswer => '打开终端的程序 5 秒没有回应，窗口没开出来';

  @override
  String get msTermNoWindow => '终端 app 没开出窗口';

  @override
  String get msNoDesktopLocal => '这台设备没有登录的桌面，开不了终端窗口：先登录桌面再新建';

  @override
  String get msNoDesktopRemote => '那台设备没有登录的桌面，开不了终端窗口：先登录桌面再新建';

  @override
  String get msTermBusy => '这台设备上有终端没有回应：等一会再试';

  @override
  String get msClearPartly => '没有成功，可能只清掉了一部分：再试一次';

  @override
  String msServiceUnreachableLocal(String waited) {
    return '连不上这台 Mac 上的 rApp 服务$waited，没开终端';
  }

  @override
  String msDeviceUnreachable(String waited) {
    return '连不上那台设备$waited，没开终端';
  }

  @override
  String msConsentLocal(String app, String two) {
    return 'macOS 弹出了授权框「“rApp”想要控制“$app”」：点「允许」$two，点完再试一次';
  }

  @override
  String msConsentLocalEither(String two) {
    return 'macOS 弹出了授权框「“rApp”想要控制“终端”或“Ghostty”」：点「允许」$two，点完再试一次';
  }

  @override
  String get msTermWindowNotFound => '没找到这个终端的窗口';

  @override
  String get msNoTermControl => '没有控制终端 app 的权限：到「系统设置 › 隐私与安全性 › 自动化」里，打开 rApp 下面的「终端」或「Ghostty」';

  @override
  String msBeside(String name) {
    return '在「$name」旁边';
  }

  @override
  String get msTooOldEnd => '这台设备的 rApp 太旧，不能结束终端';

  @override
  String msQuitRunning(String name, String doing) {
    return '$name 还在运行（$doing），退出会停掉它。';
  }

  @override
  String msDoingSaid(String doing, String msg) {
    return '$doing：$msg';
  }

  @override
  String msQuitStream(String device, String name) {
    return '退出只停掉这里的串流、关掉这张卡。$device 上的 $name 不会退出，没存的东西还在那边。';
  }

  @override
  String msQuitDone(String name) {
    return '已退出 $name';
  }

  @override
  String get msLocalServiceDown => '本机服务没有在运行';

  @override
  String msQuitFailed(String why) {
    return '没能退出：$why';
  }

  @override
  String get msNotConnectedRetry => '没连上设备，连上后再试';

  @override
  String get msRiskOn => '已标为外部风险';

  @override
  String get msRiskOff => '已取消外部风险';

  @override
  String get msRiskTooOld => '这台设备的 rApp 版本太旧，先升级再用外部风险';

  @override
  String msRiskOnFailed(String why) {
    return '没标上外部风险：$why';
  }

  @override
  String msRiskOffFailed(String why) {
    return '没取消外部风险：$why';
  }

  @override
  String get msAdoptClose => '直接关窗会自己回来，要结束点退出';

  @override
  String msCellRemoved(String n) {
    return '已删掉第 $n 格';
  }

  @override
  String msHandedTo(String name) {
    return '已交给 $name';
  }

  @override
  String get msTakenBack => '已从 Host 收回';

  @override
  String get msAdoptTooOld => '这台要先升级';

  @override
  String get msAdoptNoHost => '这台的 Host 没在岗';

  @override
  String get msAdoptFull => '那台的 rApp 是旧版：Host 最多管 8 个交过来的终端。先升级那台，或者收回一个';

  @override
  String get msAdoptCrew => '这个终端归 Host 管，从它自己里收不回';

  @override
  String get msAdoptGone => '这个终端已经没了';

  @override
  String msAdoptFailed(String why) {
    return '没交给 Host：$why';
  }

  @override
  String msTakeBackFailed(String why) {
    return '没收回：$why';
  }

  @override
  String get msBadTermName => '名字不能为空，不能有控制字符，最长 64 个字符';

  @override
  String msSwitchedTo(String app) {
    return '已切到 $app';
  }

  @override
  String msMarkInputTap(String app) {
    return '点一下 $app 主窗口里的输入框（点画面外取消）';
  }

  @override
  String get msInputMarked => '已标记输入区：发送前会先点它';

  @override
  String get msInputMarkCleared => '已清除输入区标记';

  @override
  String get msUnhideWindows => '不再隐藏这类窗口';

  @override
  String msSavedDefaultFor(String app) {
    return '已记为 $app 的默认';
  }

  @override
  String msSecretUnreadable(String store) {
    return '无法读取$store；请手动输入系统密码';
  }

  @override
  String get msOpenAppFirst => '请先打开这台电脑上的 app 或桌面';

  @override
  String get msNotLocked => 'A 没有锁屏，没有输入密码';

  @override
  String get msCheckingLock => '正在确认远程电脑的锁屏状态';

  @override
  String get msPasswordTooLong => '密码过长（最多 1024 字节）';

  @override
  String msPasswordSentNotSaved(String store) {
    return '密码已发送，但未能保存到$store';
  }

  @override
  String msPasswordSentNotRemoved(String store) {
    return '密码已发送，但未能从$store删除原密码';
  }

  @override
  String get msUnlockUnconfirmed => '尚未确认解锁，请检查远端锁屏状态或系统密码';

  @override
  String msDesktopScreens(int count) {
    return '桌面（$count 块屏）';
  }

  @override
  String msDesktopScreenN(int n) {
    return '桌面 · 屏幕 $n';
  }

  @override
  String get msEnterSystemPassword => '输入系统密码';

  @override
  String get msDeviceOwner => '机主';

  @override
  String get msSeeScreen => '看屏幕';

  @override
  String msSeeDesktopOf(String owner) {
    return '看 $owner 的桌面';
  }

  @override
  String msScreenNeedsComponent(String label) {
    return '屏幕上是$label，要装系统组件才能看到';
  }

  @override
  String msScreenIs(String label) {
    return '屏幕：$label';
  }

  @override
  String get msNeedScreenInstall => '要先装系统组件：sudo rapp screen install';

  @override
  String msLoginWindowFailed(String why) {
    return '进不了登录窗口：$why';
  }

  @override
  String msNoPicture(String owner) {
    return '屏幕上的画面没拿到。$owner 还在运行';
  }

  @override
  String get msLoginWindowNoRecord => '登录窗口那边还没允许 rApp 录屏';

  @override
  String msAccountNoRecord(String account) {
    return '$account 那边还没允许 rApp 录屏，要在那个账户里允许一次';
  }

  @override
  String get msAnotherAccount => '另一个账户';

  @override
  String msReconnecting(String name) {
    return '正在重连 $name…';
  }

  @override
  String msReconnectFailed(String name, String why) {
    return '没连上 $name：$why';
  }

  @override
  String msReconnected(String name) {
    return '已重连 $name';
  }

  @override
  String msReconnectedVia(String name, String path) {
    return '已重连 $name · $path';
  }

  @override
  String get msOpenAtHome => '开在这台电脑的主目录';

  @override
  String get msOpenTermHere => '在这台电脑上开一个终端';

  @override
  String get msDoubaoPasteDenied => '豆包的话没发出去：请在系统设置「隐私与安全性 → 从其他App粘贴」里允许 rApp';

  @override
  String get msPasteAskTip => '不想每次都被问：在系统设置「隐私与安全性 → 从其他App粘贴」里允许 rApp';

  @override
  String msLlmNotSaved(String why) {
    return 'LLM 接入点没有保存：$why';
  }

  @override
  String get msOpening => '正在打开…';

  @override
  String msLayoutCopy(String name) {
    return '$name 副本';
  }

  @override
  String get msFreeZone => '自由区';

  @override
  String get msAll => '全部';

  @override
  String get msNotOpenedOffline => '未打开，设备离线';

  @override
  String msNotOpenedHere(String why) {
    return '没在本机打开，$why';
  }

  @override
  String msDisconnectedWhy(String why) {
    return '已断开：$why';
  }

  @override
  String msWorkspaceNotSaved(String why) {
    return '项目和常用没有保存：$why';
  }

  @override
  String get msUnsupported => '不支持';

  @override
  String get msRemoteGoneNoCopy => '远端已断开，复制不到';

  @override
  String get msBeforeReconnectNoCopy => '重连前的，复制不到';

  @override
  String get msLocalCopyGone => '本机副本不在了';

  @override
  String get msClipTooOld => '这条太旧了，远端已不保留';

  @override
  String msPinFailed(String why) {
    return '固定没成功：$why';
  }

  @override
  String msFileGone(String name) {
    return '文件不在了：$name';
  }

  @override
  String get msNoAppToOpen => '没有能打开它的应用';

  @override
  String get msNotOpened => '没有打开';

  @override
  String get msRemoteInUse => '远端正在被另一台设备操作';

  @override
  String msRemoteInUseBy(String by) {
    return '远端正在被 $by 操作';
  }

  @override
  String msEndedRemoteQuit(String app) {
    return '$app 已结束：远端关闭了 app';
  }

  @override
  String msEndedLinkLost(String app) {
    return '$app 意外结束：连接断了';
  }

  @override
  String msEndedNoGui(String app) {
    return '$app 意外结束：本机没有接上会话';
  }

  @override
  String msEndedWhy(String app, String why) {
    return '$app 意外结束：$why';
  }

  @override
  String get msTermResetDone => '窗口已复位';

  @override
  String get msParkNoAnswer => '终端没有回应，稍后再试';

  @override
  String get wsLoadProblem => '项目和常用没有读到，已从空白开始';

  @override
  String get wsLoadOldProblem => '项目和常用没有读到，先用升级前存的';

  @override
  String get sidePanelTabSessions => '会话';

  @override
  String get sidePanelTabDevices => '设备';

  @override
  String get sidePanelTabProjects => '项目';

  @override
  String get sidePanelTabResources => '资源';

  @override
  String get sidePanelClosePanel => '收起面板';

  @override
  String get sidePanelDevicesFirst => '设备在前';

  @override
  String get sidePanelProjectsFirst => '项目在前';

  @override
  String get sidePanelStartFullscreen => '启动时全屏';

  @override
  String get sidePanelAutoSaveTraffic => '网络差时自动省流量';

  @override
  String get sidePanelInputHistory => '记下写作面板发出去的话';

  @override
  String get sidePanelInputHistoryNote => '存在数据目录的 inputs/ 里，会同步到你所有的设备';

  @override
  String get sidePanelNeedsLog => '记下提醒和我的处理';

  @override
  String get sidePanelNeedsLogNote => '「需要你」里出现了什么、你怎么处理的，存在数据目录的 needs-log/ 里，只在这台设备上';

  @override
  String get sidePanelTermHistory => '记录终端历史';

  @override
  String get sidePanelTermHistoryNote => '这台电脑上的终端：你说过的话和程序每次停下的那一屏。只存在这台电脑上';

  @override
  String get sidePanelImeIntent => '打开写作版时切到中文，回到画面时切回英文';

  @override
  String get sidePanelRime => '实体键盘用内置输入法';

  @override
  String get sidePanelRimeNote => 'Rime 雾凇拼音，候选在文字下一行';

  @override
  String get sidePanelPhrases => '常用语';

  @override
  String sidePanelPhraseCount(int count) {
    return '$count 条';
  }

  @override
  String get sidePanelOff => '已关';

  @override
  String get sidePanelCommands => '命令';

  @override
  String sidePanelCmdCount(int count) {
    return '$count 个';
  }

  @override
  String get sidePanelKeyboardLayout => '键盘布局';

  @override
  String get sidePanelComponents => '组件';

  @override
  String get sidePanelDictationDirect => '豆包说完直接发到远端';

  @override
  String get sidePanelDictationDirectNote => '看着远程画面用豆包输入法说话，文字直接发过去；回车按「直接回车且隐藏」';

  @override
  String get sidePanelBuiltinVoice => '内置语音输入';

  @override
  String get sidePanelBuiltinVoiceNoteIme => '这台电脑装了语音输入法，所以默认关；打开后有「按住说话」和语音快捷键';

  @override
  String get sidePanelBuiltinVoiceNote => '「按住说话」和语音快捷键';

  @override
  String get sidePanelVoiceAiTidy => '长语音先让 AI 整理';

  @override
  String get sidePanelVoiceAiTidyNote => '超过 10 个字时，先用 LLM 接入点整理再发';

  @override
  String get sidePanelVoiceTidyModeNote => '发给聊天软件的话按『对人』整理（保留口气，不分点），其余按『提示词』；在整理气泡上点用途可改';

  @override
  String get sidePanelResetDefault => '恢复默认';

  @override
  String get sidePanelVoiceAiThink => 'AI 整理时先思考';

  @override
  String get sidePanelVoiceAiThinkNote => '新名词更准，出字慢 1～2 秒';

  @override
  String get sidePanelTrust => '放行';

  @override
  String get sidePanelLicenses => '开源许可';

  @override
  String get sidePanelVoiceHotkey => '语音快捷键';

  @override
  String get sidePanelPressHotkey => '请按下快捷键…（Esc 取消）';

  @override
  String get sidePanelChange => '改';

  @override
  String get sidePanelTurnOff => '关';

  @override
  String get sidePanelLinuxVoiceNote => '本机识别 · 首次使用下载约 142MB 模型';

  @override
  String get sidePanelKeyNotAllowed => '这个键不能用';

  @override
  String get sidePanelSameAsVoiceHotkey => '和语音快捷键重了';

  @override
  String get sidePanelComposerHotkey => '写作面板快捷键';

  @override
  String get sidePanelComposerHotkeyNote => '打开写作面板，光标在面板和画面之间来回切';

  @override
  String get voiceLearnedTitle => '语音学到的词';

  @override
  String get voiceLearnedNone => '还没有';

  @override
  String get voiceEngineXasr => 'X-ASR 离线识别';

  @override
  String get voiceEngineWx => '微信离线识别';

  @override
  String get voiceEngineSystem => '系统识别';

  @override
  String get voiceEngineWhisper => 'Whisper 本地识别';

  @override
  String get voiceEngineUnavailable => '暂不可用';

  @override
  String get voiceEngineModelWhisper => 'Whisper 模型';

  @override
  String get voiceEngineModelXasr => 'X-ASR 模型';

  @override
  String get voiceEngineModelWx => '微信模型';

  @override
  String voiceEngineSize(String mb) {
    return '（约 $mb MB）';
  }

  @override
  String voiceEngineReady(String model) {
    return '$model已就绪';
  }

  @override
  String voiceEngineXasrMissing(String size) {
    return '可以下载 X-ASR 离线模型$size，在本机识别，录音不上传';
  }

  @override
  String voiceEngineWhisperMissing(String model, String size) {
    return '$model未下载$size，第一次按住说话也会自动下载';
  }

  @override
  String voiceEngineWxMissing(String model, String size) {
    return '$model未下载$size，下好后自动换成微信离线识别';
  }

  @override
  String voiceEngineProgressOf(String received, String total) {
    return '（$received / $total MB）';
  }

  @override
  String voiceEngineDownloading(String model, int pct, String of) {
    return '$model下载中 $pct%$of';
  }

  @override
  String voiceEngineUnpacking(String model) {
    return '$model下载好了，正在解压';
  }

  @override
  String voiceEngineLoading(String model) {
    return '正在加载$model';
  }

  @override
  String voiceEngineUnsupported(String model) {
    return '这台设备跑不了$model';
  }

  @override
  String voiceEngineDiskShortSize(String model, String mb) {
    return '空间不够，下载$model要约 $mb MB 空间';
  }

  @override
  String voiceEngineDiskShort(String model) {
    return '空间不够，下不了$model';
  }

  @override
  String voiceEngineFailedLoad(String model) {
    return '$model加载失败，点重试重新下载';
  }

  @override
  String voiceEngineFailedWifi(String model) {
    return '$model只在 Wi-Fi 下下载，连上 Wi-Fi 再点重试';
  }

  @override
  String voiceEngineFailedNetwork(String model) {
    return '$model下载失败：网络不通';
  }

  @override
  String voiceEngineFailedStopped(String model) {
    return '$model没下完，点重试接着下';
  }

  @override
  String voiceEngineFailedCheck(String model) {
    return '$model下载失败：文件不完整';
  }

  @override
  String voiceEngineFailedUnpack(String model) {
    return '$model下载失败：解压不了';
  }

  @override
  String voiceEngineFailedDisk(String model) {
    return '$model下载失败：存不下';
  }

  @override
  String voiceEngineFailed(String model) {
    return '$model下载失败';
  }

  @override
  String get voiceEngineIsolationOn => '已开「语音突显」，会压低旁边的声音';

  @override
  String get voiceEngineIsolationHint => '旁边有人说话？在麦克风模式里选「语音突显」';

  @override
  String get voiceEngineDownloadTitle => '下载离线语音模型？';

  @override
  String voiceEngineDownloadBody(String mb) {
    return 'X-ASR 中英文语音模型，约 $mb MB。下好后在这台设备上识别，录音不上传。\n\n模型由 X-ASR 项目制作、sherpa-onnx 项目转换，按 Apache-2.0 许可使用。rApp 的安装包里不带它。\n\nrapphub.com 会按你的地区转到 GitHub 或 ModelScope 下载，下完核对是不是原文件。';
  }

  @override
  String get voiceEngineDownloadIos => '可以锁屏或切到别的 app，会接着下。下好后回到 rApp 解压。';

  @override
  String get voiceEngineDownload => '下载';

  @override
  String get voiceEngineRetry => '重试';

  @override
  String get voiceEngineDelete => '删除';

  @override
  String get voiceEngineDeleteTitle => '删除离线语音模型？';

  @override
  String get voiceEngineDeleteBody => '删除后用系统识别。想再用，要重新下载。';

  @override
  String get voiceEngineMicMode => '麦克风模式';

  @override
  String get voiceEngineTitle => '语音识别';

  @override
  String get voiceEngineNone => '本机没有可用的中文语音识别';

  @override
  String get noLockLabel => '不锁屏';

  @override
  String get noLockOffHint => '没人连着时，会按系统设置熄屏、锁屏';

  @override
  String get noLockHeld => '一直亮着，不会自动锁屏';

  @override
  String get noLockLid => '合上笔记本盖子仍会睡眠';

  @override
  String get noLockRetrying => '没能保持唤醒，正在重试';

  @override
  String get noLockNotSupported => '这台设备不能改它的设置';

  @override
  String get serviceBarRetry => '重试';

  @override
  String serviceBarMarkTip(String service) {
    return '$service连不上，点开看';
  }

  @override
  String serviceBarTrayLine(String services) {
    return '⚠ $services连不上';
  }

  @override
  String get serviceBarListSeparator => '、';

  @override
  String get serviceFeedRelayOutEffect => '端口映射和读别的设备的端口暂时用不了；远程桌面和终端照常';

  @override
  String get netMarkerStrong => '强';

  @override
  String get netMarkerOk => '一般';

  @override
  String get netMarkerWeak => '弱';

  @override
  String get netMarkerDown => '断开';

  @override
  String get netMarkerThisNetwork => '本机网络';

  @override
  String netMarkerRelay(int ms) {
    return '中继 ${ms}ms';
  }

  @override
  String netMarkerLoss(int percent) {
    return '丢包 $percent%';
  }

  @override
  String netMarkerNotRelayed(String route) {
    return '当前会话走$route，不经过中继';
  }

  @override
  String get offlineBarStop => '停止';

  @override
  String get offlineBarReconnect => '重连';

  @override
  String get topBarPanel => '面板';

  @override
  String get topBarBack => '后退';

  @override
  String get topBarForward => '前进';

  @override
  String get topBarPhoneLayout => '手机界面';

  @override
  String get topBarExitFullscreen => '退出全屏';

  @override
  String get topBarEnterFullscreen => '进入全屏';

  @override
  String get topBarDetachInLayout => '在布局里，不能分离';

  @override
  String get topBarNoSession => '没有选中的会话';

  @override
  String get topBarOverview => '全景';

  @override
  String topBarSessionLabel(String title, String status, String sub) {
    return '$title，$status，$sub';
  }

  @override
  String get unlockTitle => '输入系统密码';

  @override
  String unlockPrompt(String name) {
    return '输入远程电脑 $name 的系统密码';
  }

  @override
  String get unlockPasswordOrPin => '密码或 PIN';

  @override
  String get unlockSystemPassword => '系统密码';

  @override
  String get unlockRememberThisRun => '本次运行期间记住密码';

  @override
  String get unlockRemember => '记住密码';

  @override
  String get unlockAutoEnter => '连上时自动输入';

  @override
  String get unlockForget => '忘记密码';

  @override
  String unlockReadFailed(String store) {
    return '无法读取$store；可以手动输入密码';
  }

  @override
  String unlockForgetFailed(String store) {
    return '未能从$store删除密码，请重试';
  }

  @override
  String get unlockTooLong => '密码过长（最多 1024 字节）';

  @override
  String passwordTitle(String device) {
    return '输入 $device 的密码';
  }

  @override
  String get passwordLabel => '密码';

  @override
  String get passwordOk => '确定';

  @override
  String get stateServiceLabel => '中心服务';

  @override
  String get stateServiceThisDevice => '本机';

  @override
  String get stateServiceSecondTitle => '已经有中心服务了';

  @override
  String stateServiceSecondBody(String where) {
    return '$where 上已经开着中心服务。再开一个，各设备可能连到不同的那个，设置和同步会对不上。\n\n一般只开一个就够了。';
  }

  @override
  String get stateServiceTurnOnAnyway => '仍然打开';

  @override
  String stateServiceOnFailed(String error) {
    return '没开成：$error';
  }

  @override
  String stateServiceOffFailed(String error) {
    return '没关成：$error';
  }

  @override
  String stateServiceRunning(String port) {
    return '运行中，端口 $port';
  }

  @override
  String get stateServiceStarting => '启动中';

  @override
  String stateServiceElsewhere(String where) {
    return '已经有一个在 $where 上';
  }

  @override
  String get qrScanHint => '对准电脑上 rApp 的二维码';

  @override
  String get qrScanCameraDenied => '相机没有开放给 rApp，去系统设置里打开。也可以粘贴连接串，或者手填 ID 和密码';

  @override
  String get qrScanNoCamera => '相机打不开。可以粘贴连接串，或者手填 ID 和密码';

  @override
  String otherFoldCount(int count) {
    return '其他 $count';
  }

  @override
  String waitCardSeconds(int seconds) {
    return '$seconds 秒';
  }

  @override
  String get waitCardUnderMinute => '不到 1 分钟';

  @override
  String waitCardMinutes(int minutes) {
    return '$minutes 分钟';
  }

  @override
  String waitCardCancelCount(int count) {
    return '取消 $count 个';
  }

  @override
  String get waitsCancelled => '已取消';

  @override
  String waitsQueued(int count) {
    return '还有 $count 个排队';
  }

  @override
  String waitsOthers(int count) {
    return '另有 $count 件在等';
  }

  @override
  String cardFolder(String path) {
    return '目录：$path';
  }

  @override
  String cardAlwaysAsk(String rule) {
    return '永远要问：$rule';
  }

  @override
  String cardKinds(String kinds) {
    return '种类：$kinds';
  }

  @override
  String get cardKindSeparator => '、';

  @override
  String get cardUnknownCommand => '认不出的命令';

  @override
  String cardSays(String who, String note) {
    return '$who 说：$note';
  }

  @override
  String cardSaysQuoted(String who, String note) {
    return '$who 说：「$note」';
  }

  @override
  String cardNoReason(String who) {
    return '$who 没说为什么';
  }

  @override
  String cardOpinion(String who, String text) {
    return '$who 的意见：$text';
  }

  @override
  String cardRappAsks(String question) {
    return 'rapp 在问：$question';
  }

  @override
  String get riskWord => '外部风险';

  @override
  String get riskRoundWord => '在处理外部的话';

  @override
  String get riskCardLine => '这里的程序只能给 Host 传话，别的 rapp 命令都不让用';

  @override
  String get riskRoundLine => '这一轮开终端、往终端里送话，都要你点头';

  @override
  String riskBarLabel(String mark, String line) {
    return '$mark，$line';
  }

  @override
  String get riskOffQuestion => '取消外部风险？\n取消后，这个终端里的程序又能用 rapp 命令了。';

  @override
  String get riskOff => '取消外部风险';

  @override
  String get riskOn => '标为外部风险';

  @override
  String get riskKeep => '保留';

  @override
  String get ruleSnackUndo => '撤销';

  @override
  String get starRemove => '取消星标';

  @override
  String get starAdd => '打星';

  @override
  String tabChipClose(String label) {
    return '关闭 $label';
  }

  @override
  String get modelMarkPricey => '贵';

  @override
  String get stageCopyCommand => '复制命令';

  @override
  String get stageHandleOnDesktop => '在桌面会话里处理';

  @override
  String get stageDismissIt => '关掉它';

  @override
  String get stageOpen => '打开';

  @override
  String get stageCloseNotice => '关闭提示';

  @override
  String get needsYouCountNone => '需要你：没有';

  @override
  String needsYouCount(int count) {
    return '需要你：$count 件';
  }

  @override
  String needsYouIgnoredCount(int count) {
    return '已忽略 $count';
  }

  @override
  String get needsYouNothing => '没有需要你处理的事';

  @override
  String get needsYouShowDevice => '查看这台设备';

  @override
  String get needsYouOpenComponents => '打开本机的组件';

  @override
  String get needsYouSeeOverview => '到全景看看';

  @override
  String get needsYouOpenHostSettings => '打开 Host 设置';

  @override
  String get needsYouChangePassword => '改密码';

  @override
  String get needsYouGoToSession => '切到这个会话';

  @override
  String needsYouRowLabel(String text, String where) {
    return '$text，$where';
  }

  @override
  String get needsYouShowOriginal => '看原文';

  @override
  String get needsYouNoThanks => '不用';

  @override
  String get needsYouReject => '不要';

  @override
  String get needsYouTakeLook => '去看看';

  @override
  String get needsYouOpen => '打开';

  @override
  String get needsYouLook => '看看';

  @override
  String get needsYouReopen => '恢复';

  @override
  String get needsYouView => '查看';

  @override
  String get needsYouFindCause => '找原因';

  @override
  String get needsYouAllowed => '已允许';

  @override
  String get needsYouAllow => '允许';

  @override
  String get needsYouDenied => '已拒绝';

  @override
  String get needsYouIgnore => '忽略';

  @override
  String get needsYouMuted => '这类不提醒';

  @override
  String get needsYouMute => '这类以后不提醒';

  @override
  String get needsYouRestore => '恢复';

  @override
  String needsYouRiskLine(String word, String why) {
    return '$word：$why';
  }

  @override
  String get ovModelFilterWaiting => '等你和已断开';

  @override
  String get ovModelFilterBusy => '在忙';

  @override
  String get ovModelFilterStreaming => '在传画面';

  @override
  String get ovModelRelayCut => '中继连不上';

  @override
  String get ovModelRevoked => '已吊销';

  @override
  String get ovModelFolded => '没连接';

  @override
  String get ovModelThisDevice => '本机';

  @override
  String get ovModelOnline => '在线';

  @override
  String get ovModelThisDeviceOnline => '本机 · 在线';

  @override
  String get ovModelConnecting => '连接中';

  @override
  String get ovModelOffline => '离线';

  @override
  String ovModelWindows(int count) {
    return '$count 个窗口';
  }

  @override
  String get overviewFreeZone => '自由区';

  @override
  String overviewOtherProjects(int count) {
    return '其他 $count 个项目';
  }

  @override
  String get overviewCanvas => '画布';

  @override
  String overviewSessions(int count) {
    return '$count 个会话';
  }

  @override
  String get overviewWaiting => '等你';

  @override
  String overviewDisconnected(int count) {
    return '已断开 $count';
  }

  @override
  String get overviewBusyIdle => '在忙/空闲';

  @override
  String overviewConnecting(int count) {
    return '连接中 $count';
  }

  @override
  String get overviewDevicesBusyOnline => '设备 忙/在线';

  @override
  String overviewDeviceTotal(int count) {
    return '共 $count 台';
  }

  @override
  String overviewHeadroom(String headroom) {
    return '余力 $headroom';
  }

  @override
  String get overviewAlertSeparator => '；';

  @override
  String get overviewComputeToday => '今日算力';

  @override
  String get overviewTraffic => '流量';

  @override
  String overviewFilterLine(String filter, int count) {
    return '只看$filter · $count 个会话';
  }

  @override
  String overviewFilterEmpty(String filter) {
    return '现在没有$filter的会话';
  }

  @override
  String get overviewClearFilter => '✕ 清除';

  @override
  String overviewMoreCount(int count) {
    return '还有 $count 个';
  }

  @override
  String get overviewThisDeviceBadge => '本机';

  @override
  String overviewExpandLabel(String name, String state) {
    return '展开 $name，$state';
  }

  @override
  String overviewFoldName(String name) {
    return '折叠 $name';
  }

  @override
  String get overviewNoApps => '没有打开的 app';

  @override
  String get overviewReconnect => '重连';

  @override
  String get overviewRename => '改名…';

  @override
  String get overviewComponents => '组件…';

  @override
  String get overviewTermApps => '终端 app…';

  @override
  String get overviewFold => '折叠';

  @override
  String get overviewExpand => '展开';

  @override
  String overviewWakeHost(String name) {
    return '唤醒 $name';
  }

  @override
  String overviewHostStarting(String name) {
    return '$name正在起来 · 立即上岗';
  }

  @override
  String overviewHostFailed(String name) {
    return '$name没起来 · 打开设置';
  }

  @override
  String overviewColumnMenu(String name) {
    return '$name 的菜单';
  }

  @override
  String overviewOpenAppsLabel(String name) {
    return '打开应用，$name';
  }

  @override
  String get overviewOpenApps => '打开应用';

  @override
  String get whoTitle => '能力目录';

  @override
  String whoRunsInTerm(String name) {
    return '终端「$name」';
  }

  @override
  String whoRunsInApp(String name) {
    return 'app「$name」';
  }

  @override
  String get whoCenterTooOld => '中心服务的版本还没有能力目录，要先升级中心服务那台';

  @override
  String get whoNoCenter => '没有在用中心服务';

  @override
  String get whoCenterUnreachable => '中心服务连不上';

  @override
  String get whoLoading => '正在读目录…';

  @override
  String whoAsOf(String time) {
    return '目录 $time 的样子';
  }

  @override
  String get whoEmpty => '目录是空的，还没有 Host 写过';

  @override
  String whoDeviceTitle(String device) {
    return '设备 $device';
  }

  @override
  String get whoNoHost => '这台没有 Host';

  @override
  String whoScope(String scope) {
    return '范围：$scope';
  }

  @override
  String whoNote(String note) {
    return '备注：$note';
  }

  @override
  String get whoDutiesNone => '职责：还没有';

  @override
  String get whoDuties => '职责：';

  @override
  String get whoServicesNone => '服务：还没有';

  @override
  String get whoServices => '服务：';

  @override
  String get whoUp => '在跑';

  @override
  String get whoDown => '停了';

  @override
  String get whoNeverChecked => '没核对过';

  @override
  String whoUncheckedHours(String state, int hours) {
    return '$state · $hours 小时没核对了';
  }

  @override
  String whoUncheckedDays(String state, int days) {
    return '$state · $days 天没核对了';
  }

  @override
  String whoCheckedAt(String state, String time) {
    return '$state · $time 核对';
  }

  @override
  String whoDoes(String text) {
    return '能做：$text';
  }

  @override
  String whoInput(String text) {
    return '要给它：$text';
  }

  @override
  String whoOutput(String text) {
    return '交回：$text';
  }

  @override
  String get whoAsksOwner => '每次都先问你';

  @override
  String projectsNoMembers(String name) {
    return '$name：没有成员';
  }

  @override
  String projectsOpening(int count) {
    return '打开 $count 个';
  }

  @override
  String projectsSkippedOffline(String device, int count) {
    return '$device 离线，跳过 $count 个';
  }

  @override
  String projectsSkippedFolded(String device, int count) {
    return '$device 折叠着，跳过 $count 个';
  }

  @override
  String get projectsAllOpen => '已经全部打开';

  @override
  String projectsHint(String name, String parts) {
    return '$name：$parts';
  }

  @override
  String get projectsHintSep => '；';

  @override
  String projectsEndNone(String name) {
    return '$name：没有要结束的会话';
  }

  @override
  String projectsEnding(String name, int count) {
    return '$name：结束 $count 个会话';
  }

  @override
  String projectsEndingShared(String name, int count, int shared) {
    return '$name：结束 $count 个会话，其中 $shared 个也属于别的项目';
  }

  @override
  String projectsAndOthers(String name) {
    return '$name等';
  }

  @override
  String projectsLeftMinutes(int minutes) {
    return '$minutes 分钟前离开';
  }

  @override
  String projectsLeftHours(int hours) {
    return '$hours 小时前离开';
  }

  @override
  String projectsLeftDays(int days) {
    return '$days 天前离开';
  }

  @override
  String projectsCueNeeds(int count) {
    return '$count 个等你';
  }

  @override
  String projectsCueDisconnected(int count) {
    return '$count 个已断开';
  }

  @override
  String projectsCueSince(String time, String changes) {
    return '$time · 这期间 $changes';
  }

  @override
  String get projectsListSep => '、';

  @override
  String projectsTabDeleted(String name) {
    return '已删除「$name」';
  }

  @override
  String get projectsTabUndo => '撤销';

  @override
  String get projectsTabSaveAsProject => '存成项目';

  @override
  String get projectsTabNewProject => '新建项目';

  @override
  String get projectsTabMinTierTitle => '至少用哪一档';

  @override
  String get projectsTabAnyTier => '不限';

  @override
  String projectsTabTier(String tier) {
    return '$tier档';
  }

  @override
  String projectsTabNameLabel(String name) {
    return '项目名 $name';
  }

  @override
  String get projectsTabSwitch => '切到';

  @override
  String projectsTabSwitchTo(String name) {
    return '切到 $name';
  }

  @override
  String get projectsTabPin => '固定';

  @override
  String get projectsTabUnpin => '取消固定';

  @override
  String projectsTabPinName(String name) {
    return '固定 $name';
  }

  @override
  String projectsTabUnpinName(String name) {
    return '取消固定 $name';
  }

  @override
  String get projectsTabOpenAll => '全部打开';

  @override
  String get projectsTabEndAll => '全部结束';

  @override
  String projectsTabMinTierIs(String tier) {
    return '至少用$tier档…';
  }

  @override
  String get projectsTabMinTierPick => '至少用哪一档…';

  @override
  String get projectsTabDeleteProject => '删除项目';

  @override
  String get projectsTabAddApp => '添加 app';

  @override
  String get projectsTabNote => '备注';

  @override
  String projectsTabNoteFor(String name) {
    return '备注 $name';
  }

  @override
  String get projectsTabRemove => '移出';

  @override
  String projectsTabRemoveName(String name) {
    return '移出 $name';
  }

  @override
  String projectsTabMemberLabel(String title, String status) {
    return '$title，$status';
  }

  @override
  String get projectsTabNothingToAdd => '没有可加的 app：先在「设备」里连上一台设备，或设一个常用';

  @override
  String get projectPmNone => '还没有项目经理';

  @override
  String get projectPmNoCenter => '没用中心服务';

  @override
  String get projectPmUnreachable => '连不上中心服务';

  @override
  String projectPmLine(String who) {
    return '项目经理：$who';
  }

  @override
  String projectPmNameHere(String name) {
    return '$name（本机）';
  }

  @override
  String get projectPmNoHost => '没有在岗的 Host';

  @override
  String get projectPmOnline => '在线';

  @override
  String get projectPmOffline => '不在线';

  @override
  String get projectPmSep => '，';

  @override
  String get projectPmSet => '设项目经理';

  @override
  String get projectPmTitle => '项目经理';

  @override
  String projectPmDialogTitle(String project) {
    return '$project 的项目经理';
  }

  @override
  String get projectPmPickHint => '选一台设备，它上面的 Host 管这个项目。';

  @override
  String get projectPmNoDevices => '这把钥匙下还没有别的设备。';

  @override
  String get projectPmRemove => '去掉';

  @override
  String get gardenerTitle => '畅想家';

  @override
  String get gardenerSet => '设畅想家';

  @override
  String get gardenerDialogTitle => '自由区的畅想家';

  @override
  String get gardenerPickHint => '选一台设备，它上面的 Host 照看自由区。同一时间只有一位。';

  @override
  String gardenerLine(String who) {
    return '畅想家：$who';
  }

  @override
  String get gardenerNone => '还没有畅想家';

  @override
  String gardenerSwitchConfirm(String next, String now) {
    return '换成 $next 当畅想家？$now 就不再是了。';
  }

  @override
  String projectTagsMovedOut(String name, String where) {
    return '$name 已移出 $where';
  }

  @override
  String get projectTagsAll => '所有项目';

  @override
  String get projectTagsNone => '没选项目';

  @override
  String projectTagsCount(int count) {
    return '$count 个项目';
  }

  @override
  String get projectTagsNewName => '新项目的名字';

  @override
  String get projectTagsCreate => '建立';

  @override
  String get projectTagsShowInMore => '显示在 ▸';

  @override
  String get projectTagsShowIn => '显示在';

  @override
  String get projectTagsChosen => '选中的项目';

  @override
  String get projectTagsNew => '新项目…';

  @override
  String get projectTagsUndo => '撤销';

  @override
  String projectEndedCount(int count) {
    return '已结束 $count 个';
  }

  @override
  String projectEndedTitle(String scope, String device) {
    return '恢复终端 · $scope · $device';
  }

  @override
  String get projectEndedClearAll => '全部清掉';

  @override
  String get projectEndedClear => '清掉';

  @override
  String get projectEndedResume => '接回';

  @override
  String projectMenuTip(String scope) {
    return '全景：$scope';
  }

  @override
  String projectMenuTipOutside(String scope) {
    return '全景：$scope，其他有等你';
  }

  @override
  String get projectMenuSwitch => '切换范围';

  @override
  String get pinFilesHint => '固定的条目会同步到你所有的设备；取消固定后各台都会删掉';

  @override
  String get pinFilesRestored => '之前固定的';

  @override
  String get sharesBadPort => '端口号是 1 到 65535 的数字';

  @override
  String get sharesTitle => '端口';

  @override
  String get sharesRefresh => '刷新';

  @override
  String get sharesLoading => '正在读取…';

  @override
  String get sharesNone => '没有分享端口';

  @override
  String get sharesPortHint => '端口号';

  @override
  String get sharesNoteHint => '备注，可不填';

  @override
  String get sharesShare => '分享';

  @override
  String sharesHereIs(String local, String wanted) {
    return '这台上是 $local（$wanted 被占）';
  }

  @override
  String sharesTakenHere(String local, String port) {
    return '本机上 $local 被别的程序占着，本机请用 localhost:$port';
  }

  @override
  String get sharesProtocol => '协议';

  @override
  String get sharesAllDevices => '所有设备';

  @override
  String sharesOnly(String names) {
    return '只给 $names';
  }

  @override
  String sharesOnlyNotHere(String names) {
    return '只给 $names（不含本机）';
  }

  @override
  String get sharesNamesSep => '、';

  @override
  String get sharesNoFreeNumber => '没有空的号';

  @override
  String get sharesNoLocalPort => '没有本机端口可用';

  @override
  String get sharesTemp => '临时';

  @override
  String get sharesNote => '备注';

  @override
  String get sharesAuto => '自动';

  @override
  String get sharesOpen => '打开';

  @override
  String get sharesUnshare => '取消分享';

  @override
  String sharesRenumbered(String from, String clash, String to) {
    return '$from 和 $clash 撞了，换成 $to';
  }

  @override
  String get sharesGotIt => '知道了';

  @override
  String projectsTabNoteIs(String note) {
    return '备注 $note';
  }

  @override
  String get termStatusExited => '已退出';

  @override
  String get termStatusUnread => '未读';

  @override
  String get termStatusJustNow => '刚刚有输出';

  @override
  String get termStatusQuietUnderMinute => '不到 1 分钟没动静';

  @override
  String termStatusQuietMinutes(int count) {
    return '$count 分钟没动静';
  }

  @override
  String termStatusQuietHours(int count) {
    return '$count 小时没动静';
  }

  @override
  String get termStatusWorking => '在干活';

  @override
  String termStatusWorkingProgress(int progress) {
    return '在干活 · $progress%';
  }

  @override
  String get termStatusError => '出错';

  @override
  String termStatusErrorMsg(String message) {
    return '出错 · $message';
  }

  @override
  String get termStatusDone => '完成';

  @override
  String termStatusDoneMsg(String message) {
    return '完成 · $message';
  }

  @override
  String get termStatusIdle => '空闲';

  @override
  String get termStatusAskPermission => '等确认';

  @override
  String get termStatusAskQuestion => '在提问';

  @override
  String get termStatusAskAuth => '要登录';

  @override
  String get termStatusAskWaiting => '在等你';

  @override
  String get sessionModelLan => '局域网';

  @override
  String get sessionModelDirect => '直连';

  @override
  String get sessionModelRelay => '中继';

  @override
  String get sessionModelRelayForced => '中继（强制）';

  @override
  String get sessionModelTakeBack => '拿回来';

  @override
  String get sessionModelOpen => '打开';

  @override
  String get sessionModelReconnect => '重连';

  @override
  String get sessionModelSwitchTo => '切到';

  @override
  String get sessionModelNoSessions => '没有打开的会话。到「设备」里打开一个 app。';

  @override
  String get sessionModelByDevice => '按设备';

  @override
  String get sessionModelByApp => '按 App';

  @override
  String get sessionModelByProject => '按项目';

  @override
  String get sessionModelNoProject => '未归项目的';

  @override
  String stepSliderCustom(String word) {
    return '$word（自定）';
  }

  @override
  String get stepSliderUnset => '未设';

  @override
  String get termsEntryName => '终端';

  @override
  String termTreeWhoOnDevice(String device, String name) {
    return '$device 的 $name';
  }

  @override
  String termTreeOpenedBy(String who) {
    return '由 $who 开的';
  }

  @override
  String termTreeOpenedByGone(String who) {
    return '原来由 $who 开的';
  }

  @override
  String get termRestoreJustNow => '刚才';

  @override
  String termRestoreMinutesAgo(int count) {
    return '$count 分钟前';
  }

  @override
  String termRestoreHoursAgo(int count) {
    return '$count 小时前';
  }

  @override
  String termRestoreDaysAgo(int count) {
    return '$count 天前';
  }

  @override
  String termRestoreTitle(String device) {
    return '恢复上次的终端 · $device';
  }

  @override
  String get termRestoreForgetAll => '全部清掉';

  @override
  String get termRestoreNew => '新建';

  @override
  String get termRestorePicked => '恢复所选';

  @override
  String get termRecordLive => '开着';

  @override
  String get termRecordTitle => '看记录';

  @override
  String get termRecordMore => '接着看';

  @override
  String get tokensLoading => '加载中';

  @override
  String get sessionBlockEditLabel => '改标题和备注';

  @override
  String get sessionBlockTitle => '标题';

  @override
  String get sessionBlockNote => '备注';

  @override
  String sessionBlockDefaultHint(String title) {
    return '留空用默认：$title';
  }

  @override
  String get sessionBlockSave => '保存';

  @override
  String get sessionBlockStopped => '已停止';

  @override
  String get sessionBlockNotOpen => '没有打开';

  @override
  String get sessionBlockNotOpenHere => '没在本机打开';

  @override
  String get sessionBlockDisconnected => '已断开';

  @override
  String sessionBlockDisconnectedWhy(String reason) {
    return '已断开：$reason';
  }

  @override
  String get sessionBlockInferred => '推断';

  @override
  String get sessionBlockProgramTitle => '程序标题';

  @override
  String get sessionBlockWindowTitle => '窗口标题';

  @override
  String get sessionBlockName => '名称';

  @override
  String get sessionBlockDevice => '设备';

  @override
  String get sessionBlockModel => '模型';

  @override
  String get sessionBlockSpeed => '网速';

  @override
  String get sessionBlockStart => '启动';

  @override
  String sessionBlockTapTo(String verb) {
    return '点按$verb';
  }

  @override
  String get sessionBlockCantOpenNow => '现在打不开';

  @override
  String get sessionBlockFavorite => '常用';

  @override
  String get sessionBlockListSep => '，';

  @override
  String get sessionsTabInventory => '盘点';

  @override
  String get sessionsTabElsewhere => '别处开着';

  @override
  String get sessionsTabTermFavorites => '终端 · 常用';

  @override
  String get sessionsTabDeskFavorites => '桌面 · 常用';

  @override
  String get sessionSwitcherRecent => '最近';

  @override
  String get resourcesNotFinished => '没传完';

  @override
  String get resourcesKindText => '文字';

  @override
  String get resourcesKindImage => '图片';

  @override
  String get resourcesKindFiles => '文件';

  @override
  String get resourcesKindData => '数据';

  @override
  String get resourcesKindOther => '其他';

  @override
  String get resourcesTabClipboard => '剪贴板';

  @override
  String get resourcesTabNoClips => '还没有剪贴板条目';

  @override
  String get resourcesTabFiles => '文件';

  @override
  String get resourcesTabRunning => '进行中';

  @override
  String get resourcesTabNoRunning => '没有进行中的传输';

  @override
  String get resourcesTabEnded => '传过的';

  @override
  String get resourcesTabNoEnded => '这次启动还没有传过文件';

  @override
  String get resourcesTabInputHistory => '输入历史';

  @override
  String get resourcesTabUnpin => '取消固定';

  @override
  String get resourcesTabPin => '固定';

  @override
  String get resourcesTabCopyHere => '复制到本机';

  @override
  String get resourcesTabFromRemote => '↓ 从远端';

  @override
  String get resourcesTabToRemote => '↑ 到远端';

  @override
  String get resourcesTabCancelled => '已取消';

  @override
  String get resourcesTabShare => '分享';

  @override
  String get resourcesTabShareFile => '分享文件';

  @override
  String get resourcesTabShowLocation => '显示位置';

  @override
  String termAppsNeedsVersion(String version) {
    return '要 $version 以上';
  }

  @override
  String termAppsOrderFailed(String error) {
    return '没改成：$error';
  }

  @override
  String get termAppsTitle => '终端 app';

  @override
  String get termAppsDragHint => '拖动排序，新建时用最前面的';

  @override
  String get termAppsMore => '还可以装';

  @override
  String termAppsMoreOn(String device) {
    return '还可以装（装在「$device」上）';
  }

  @override
  String get termAppsUsedForNew => '新建时用';

  @override
  String get termAppsWebsite => '去官网 ↗';

  @override
  String termAppsInstallFrom(String name) {
    return '去官网装 $name';
  }

  @override
  String get termAppsShowsUp => '装好后约 30 秒出现在列表最后，拖到最前就用它。';

  @override
  String get termAppsLocalTitle => '本机的终端 app';

  @override
  String get termAppsNoneHere => '本机现在没有可用的文本终端';

  @override
  String get openAppsLoading => '正在读取…';

  @override
  String get openAppsNoScreens => '这台设备支持文本终端和端口分享，暂不提供应用画面';

  @override
  String get openAppsNoWindows => '对方没有可共享的窗口';

  @override
  String openAppsTermError(String error) {
    return '终端：$error';
  }

  @override
  String get openAppsNoMatch => '没有匹配的应用';

  @override
  String get openAppsEnterPassword => '输入密码';

  @override
  String get openAppsFilterHint => '输入筛选…';

  @override
  String get openAppsDeviceDetails => '设备详情 ›';

  @override
  String get openAppsConnecting => '连接中';

  @override
  String get openAppsAlreadyOpen => '已打开';

  @override
  String get openAppsUnfavorite => '取消常用';

  @override
  String get openAppsFavorite => '设为常用';

  @override
  String get openAppsNotOpen => '没打开';

  @override
  String windowMenuHiddenCount(int count) {
    return '已隐藏 $count 个';
  }

  @override
  String windowMenuTip(String label, int windows) {
    return '$label（$windows 个窗口）';
  }

  @override
  String windowMenuTipHidden(String label, int windows, int hidden) {
    return '$label（$windows 个窗口，隐藏 $hidden 个）';
  }

  @override
  String windowMenuClose(String title) {
    return '关闭 $title';
  }

  @override
  String get windowMenuShowOnce => '这次显示';

  @override
  String get windowMenuUnhide => '不再隐藏';

  @override
  String get windowMenuDesktop => '桌面';

  @override
  String get windowMenuDesktopShort => '桌';

  @override
  String get windowMenuScreen => '屏幕';

  @override
  String windowMenuScreenN(int n) {
    return '屏幕 $n';
  }

  @override
  String windowMenuScreenMain(int n) {
    return '屏幕 $n（主屏）';
  }

  @override
  String windowMenuScreensTip(String label, int count) {
    return '$label（$count 块屏）';
  }

  @override
  String get windowMenuSendCad => '发送 Ctrl+Alt+Del';

  @override
  String get windowMenuHideLike => '隐藏这类窗口';

  @override
  String get windowMenuNoComposer => '这个窗口不要输入区';

  @override
  String get windowMenuHiddenSnack => '已隐藏，可在 app 配置里改';

  @override
  String get windowMenuNoComposerSnack => '已关掉这个窗口的输入区，可在 app 配置里改';

  @override
  String get mainWindowCantOpenFolder => '打不开这个文件夹';

  @override
  String get overviewDocuments => '文档';

  @override
  String docsSettingsTitle(String device) {
    return '$device 的实时文档';
  }

  @override
  String get docsSettingsWrite => '允许在我的设备上批注和修改';

  @override
  String get docsSettingsWriteNote => '批注和修改会写进这台电脑上的文件，写之前总会先留一版。';

  @override
  String get cleanButton => '清理';

  @override
  String get cleanMenu => '清理空终端';

  @override
  String get cleanNone => '没有空终端';

  @override
  String cleanAsk(int n) {
    return '关掉 $n 个空终端？';
  }

  @override
  String get cleanOk => '关掉';

  @override
  String cleanDone(int n) {
    return '关掉了 $n 个空终端';
  }

  @override
  String cleanSkipped(int n) {
    return '$n 个刚有动静，留着';
  }

  @override
  String get cleanUndo => '撤销';

  @override
  String cleanUndone(int n) {
    return '找回了 $n 个';
  }

  @override
  String get cleanWhyIdle => '只开着 shell，没跑过程序';

  @override
  String get cleanWhyDone => '程序已经退出，只剩 shell';

  @override
  String get cleanWhySaved => '断开过，在恢复框里';

  @override
  String get cleanOld => '这台设备的 rApp 版本旧，不能清理';
}
