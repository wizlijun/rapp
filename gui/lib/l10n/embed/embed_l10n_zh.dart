// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'embed_l10n.dart';

// ignore_for_file: type=lint

/// The translations for Chinese (`zh`).
class EmbedL10nZh extends EmbedL10n {
  EmbedL10nZh([String locale = 'zh']) : super(locale);

  @override
  String get trafficLabelWeakBoth => '弱网';

  @override
  String get trafficLabelWeakHere => '本机网络弱';

  @override
  String get trafficLabelWeakPeer => '对方网络弱';

  @override
  String trafficLabelSaving(int level) {
    return '省流·$level';
  }

  @override
  String trafficLabelRate(String rate) {
    return '流量 $rate';
  }

  @override
  String get trafficLabelRoundTripUnknown => '整条路 未知';

  @override
  String trafficLabelRoundTrip(int whole) {
    return '整条路 ${whole}ms';
  }

  @override
  String trafficLabelRoundTripSplit(int whole, int local, int peer) {
    return '整条路 ${whole}ms（本机 $local · 对方约 $peer）';
  }

  @override
  String trafficLabelOpenMenu(String row) {
    return '$row，打开流量优化菜单';
  }

  @override
  String get quickToggleHide => '收起快捷区';

  @override
  String get quickToggleShow => '显示快捷区';

  @override
  String get directKeysHint => '键盘直接打到远端';

  @override
  String get sessionCopyTooBig => '这一项超过 256 MB';

  @override
  String get sessionCopyNotAFile => '文件不存在或是文件夹';

  @override
  String get sessionCopyUnsupported => '不支持这一项';

  @override
  String attachStripRemove(String name) {
    return '去掉 $name';
  }

  @override
  String get composerFloatGripTip => '拖动；双击回到底部居中';

  @override
  String get composerFloatMove => '移动写作面板';

  @override
  String get picturePopupCloseTip => '关闭这个弹出窗口（给远端发 Esc）';

  @override
  String get picturePopupClose => '关闭弹出窗口';

  @override
  String get picturePopupHideLike => '隐藏这类窗口';

  @override
  String get picturePopupHidden => '已隐藏这类弹出窗口，可在 app 配置里改';

  @override
  String get sessionPortNoRunner => '没有连上 runner';

  @override
  String get streamMenuReconnect => '重连';

  @override
  String get streamMenuRemoteIme => '远端输入法';

  @override
  String get streamMenuRemoteLabel => '远程菜单（远端 app 的菜单）';

  @override
  String get streamMenuLocalLabel => '本机菜单（会话、剪贴板、输入法）';

  @override
  String get streamMenuRemoteTip => '远程菜单：远端 app 自己的菜单';

  @override
  String get streamMenuLocalTip => '本机菜单：会话、剪贴板、输入法';

  @override
  String get streamMenuDuoGrayShort => '双色·灰度';

  @override
  String get streamMenuSavingData => '（网络差，暂时省流量）';

  @override
  String streamMenuSavingDown(String what) {
    return '（网络差，暂时降到 $what）';
  }

  @override
  String streamMenuPath(String path) {
    return '路径 $path';
  }

  @override
  String get streamMenuThisDevice => '本机';

  @override
  String get streamMenuFollowWindow => '跟着我的窗口';

  @override
  String get streamMenuCantWhileDown => '连接断开时不能调';

  @override
  String get streamMenuRemote => '远程菜单';

  @override
  String get streamMenuRemoteDown => '连接断开，远程菜单不可用';

  @override
  String get streamMenuRemoteNone => '远端 app 还没有菜单';

  @override
  String streamMenuAppMenu(String app) {
    return '$app 的菜单';
  }

  @override
  String get streamMenuLayout => '布局';

  @override
  String get streamMenuPlaceInCell => '放进格子';

  @override
  String get streamMenuBackToLayout => '回到布局';

  @override
  String get streamMenuSession => '会话';

  @override
  String get streamMenuAutoRoute => '恢复自动选路';

  @override
  String get streamMenuViaRelay => '改走中继';

  @override
  String get streamMenuDisconnect => '断开';

  @override
  String get streamMenuAttach => '放回主窗口';

  @override
  String get streamMenuDetach => '分离成独立窗口';

  @override
  String get streamMenuTopLeft => '放左上角';

  @override
  String get streamMenuLoginWindow => '登录窗口';

  @override
  String streamMenuLoginConfirm(String owner) {
    return 'Mac 的屏幕会退到登录窗口。$owner 不会注销，程序继续运行。';
  }

  @override
  String get streamMenuLoginGo => '进入';

  @override
  String get streamMenuEndSession => '结束会话';

  @override
  String get streamMenuEndTerm => '结束终端';

  @override
  String get streamMenuClipboard => '远程剪贴板';

  @override
  String get streamMenuEmpty => '（空）';

  @override
  String get streamMenuAllClips => '全部剪贴板';

  @override
  String get streamMenuUseRemoteIme => '用远端输入法（按键原样发过去）';

  @override
  String streamMenuInputNow(String name) {
    return '现在：$name';
  }

  @override
  String streamMenuInputEnglish(String name) {
    return '英文（$name）';
  }

  @override
  String get streamMenuToEnglish => '切到英文';

  @override
  String streamMenuBackTo(String name) {
    return '切回 $name';
  }

  @override
  String get streamMenuRemember => '记为这个 app 的默认';

  @override
  String get streamMenuInputArea => '输入区';

  @override
  String get streamMenuRemarkInput => '重新标记输入区（再点一下画面）';

  @override
  String get streamMenuMarkInput => '标记输入区（再点一下画面）';

  @override
  String get streamMenuClearInput => '清除输入区标记';

  @override
  String get streamMenuRulesSwitched => '状态规则自动换了变体';

  @override
  String get streamMenuRulesStale => '状态规则可能过期';

  @override
  String get streamMenuAppProfile => 'app 配置…';

  @override
  String get streamMenuPresets => '预设';

  @override
  String get streamMenuPresetLeast => '最省流（双色·灰度 + 自适应 + 1 fps）';

  @override
  String get streamMenuPresetSmart => '智能（按网络和焦点自动调）';

  @override
  String get streamMenuPresetSharpest => '最清晰（高彩 + 原画 + 15 fps）';

  @override
  String get streamMenuMode => '档位';

  @override
  String get streamMenuModeDuoGray => '双色·灰度（文本优化）';

  @override
  String get streamMenuModeDuoColor => '双色·彩色';

  @override
  String get streamMenuModeColor => '高彩（图像优化）';

  @override
  String get streamMenuDensity => '密度';

  @override
  String get streamMenuDensitySaver => '省流 1x';

  @override
  String get streamMenuDensityAdaptive => '自适应';

  @override
  String get streamMenuDensityOriginal => '原画';

  @override
  String get streamMenuFrameRate => '帧率';

  @override
  String get streamMenuFps30 => '30 fps（看视频）';

  @override
  String get streamMenuInsert => '插入';

  @override
  String streamMenuItemNote(String label, String note) {
    return '$label，$note';
  }

  @override
  String workerSessionPortDisconnected(String reason) {
    return '已断开：$reason';
  }

  @override
  String get workerSessionPortCopyDisconnected => '远端已断开，复制不到';

  @override
  String get workerSessionPortSessionEnded => '会话已结束';

  @override
  String get workerSessionPortConnectionLost => '连接已断开';

  @override
  String get workerSessionPortAttachReopened => '添加没成功：连接已重开，请再添加一次';

  @override
  String workerSessionPortAttachFailed(String error) {
    return '添加没成功：$error';
  }

  @override
  String workerSessionPortTakeFailed(String reason) {
    return '取用没成功：$reason';
  }

  @override
  String get workerSessionPortClipTooOld => '太旧了，远端已不保留';

  @override
  String workerSessionPortDownloading(String name, String percent) {
    return '下载 $name $percent%';
  }

  @override
  String workerSessionPortUploading(String name, String percent) {
    return '上传 $name $percent%';
  }

  @override
  String workerSessionPortTransferFailed(String error) {
    return '传输没成功：$error';
  }

  @override
  String workerSessionPortDecodeFailed(String error) {
    return '画面解码失败：$error';
  }

  @override
  String get workerSessionPortBadInput => '无效的输入内容';

  @override
  String get workerSessionPortAttachmentRemoved => '附件已移除';

  @override
  String get workerSessionPortHostGoneNotSent => 'A 已断开，未发送';

  @override
  String get workerSessionPortReconnectToSend => '请重新连接后发送';

  @override
  String get workerSessionPortNotSent => '远端已断开，未发送';

  @override
  String get workerSessionPortNoConfirm => '未收到远端的确认，请检查远端内容后再重试';

  @override
  String workerSessionPortSendFailed(String error) {
    return '发送没成功：$error';
  }

  @override
  String get workerSessionPortImageName => '图片';

  @override
  String get workerSessionPortDataName => '数据';

  @override
  String get workerSessionPortFolderOrGone => '文件夹不支持，或文件已不存在';

  @override
  String workerSessionPortPastedTextChip(String n, int lines) {
    String _temp0 = intl.Intl.pluralLogic(
      lines,
      locale: localeName,
      other: '$lines 行',
    );
    return '[贴入文字 #$n +$_temp0]';
  }

  @override
  String workerSessionPortFileChip(String name) {
    return '[文件 $name]';
  }

  @override
  String workerSessionPortImageChip(String n) {
    return '[图片 #$n]';
  }

  @override
  String workerSessionPortDataChip(String n, String uti) {
    return '[数据 #$n $uti]';
  }

  @override
  String get workerSessionPortRemoteDisconnected => '远程已断开';

  @override
  String get workerSessionPortNoAnswer => '远程没有回应';

  @override
  String workerSessionPortConnectFailed(String error) {
    return '连接失败：$error';
  }

  @override
  String get workerSessionPortSendUnconfirmed => '远端已断开，发送未确认；请检查远端内容后再重试';

  @override
  String workerSessionPortClipImage(String width, String height, String bytes) {
    return '图片 $width×$height · $bytes B';
  }

  @override
  String workerSessionPortClipFiles(int count, String name) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 个文件',
    );
    return '$_temp0 · $name';
  }

  @override
  String workerSessionPortClipData(String uti, String bytes) {
    return '数据 $uti · $bytes B';
  }

  @override
  String get workerSessionPortClipUnsupported => '不支持的内容';

  @override
  String get clipSyncPasteSecret => '本机复制的是密码，没有粘到远程';

  @override
  String get clipSyncPasteTooLong => '本机复制的文字超过 1 MB，没有粘到远程';

  @override
  String get clipSyncPasteNotText => '本机复制的不是文字，现在只能把文字粘到远程';

  @override
  String get clipSyncCopyTooLong => '远程复制的文字超过 1 MB，没有拿到本机';

  @override
  String clipSyncPasteFailed(String reason) {
    return '粘贴没成功：$reason';
  }

  @override
  String get clipSyncTargetNotFrontmost => '远端的目标窗口不在最前';

  @override
  String get clipSyncScreenLocked => '远端已锁屏，需要在远端解锁';

  @override
  String get clipSyncNotUploaded => 'A 还没收齐这一项';

  @override
  String get clipSyncNotSupported => 'A 不支持粘贴';

  @override
  String get linuxTransferCancelled => '已取消';

  @override
  String get linuxTransferTooBig => '这一项超过 256 MB';

  @override
  String get linuxTransferUnsupported => '不支持这一项';

  @override
  String get linuxTransferNoUploadStart => '缺少上传起始响应';

  @override
  String get linuxTransferBadUploadOffset => '无效的上传偏移';

  @override
  String get linuxTransferFileChanged => '文件已改变，无法继续上传';

  @override
  String get linuxTransferNoUploadAck => '缺少上传完成确认';

  @override
  String get linuxTransferNoDownloadStart => '缺少下载起始响应';

  @override
  String get linuxTransferRemoteKeepsChanging => '远端文件一直在改变';

  @override
  String get linuxTransferRemoteChanged => '远端文件已改变，重新下载';

  @override
  String get linuxTransferBadDownloadData => '无效的下载数据';

  @override
  String get linuxTransferStringTooLong => '字符串过长';

  @override
  String get linuxTransferConnectionLost => '传输连接断开';

  @override
  String get linuxTransferBadReply => '无效的传输响应';

  @override
  String get linuxTransferBadErrorReply => '无效的错误响应';

  @override
  String get linuxCandidatesNextPage => '下一页候选';

  @override
  String get linuxCandidatesPreviousPage => '上一页候选';

  @override
  String get phrasesDefaultContinue => '继续';

  @override
  String get phrasesDefaultYourCall => '按你推荐来';

  @override
  String get phrasesDefaultProgress => '进度';

  @override
  String get phrasesDefaultFinishAll => '全做完别问我';

  @override
  String get phrasesDefaultPlanFirst => '先写方案别改代码';

  @override
  String get phrasesDefaultRunTests => '跑下测试';

  @override
  String get phrasesDefaultCommitPush => '提交并推送';

  @override
  String get stripCmdsNew => '新对话';

  @override
  String get stripCmdsMode => '切模式';

  @override
  String get stripCmdsModel => '换模型';

  @override
  String get stripCmdsCompact => '压缩';

  @override
  String get stripCmdsResume => '恢复';

  @override
  String get stripCmdsUsage => '用量';

  @override
  String get stripCmdsSearch => '搜历史';

  @override
  String get phraseSendOffline => '连接已断开';

  @override
  String get phraseSendBusy => '上一条还在发';

  @override
  String phraseSendMissing(String tool) {
    return '$tool 没有这个命令';
  }

  @override
  String get phraseStripNoTool => '这里没有认得的 AI 工具，发不了命令';

  @override
  String get phraseStripCommands => '命令';

  @override
  String get phraseStripPhrases => '常用语';

  @override
  String get phraseStripSettings => '设置…';

  @override
  String get phraseStripStar => '打星';

  @override
  String get phraseStripUnstar => '取消星标';

  @override
  String get phraseStripPut => '放进输入框再改';

  @override
  String get phraseStripEdit => '编辑';

  @override
  String get phraseStripMoveFirst => '移到最前';

  @override
  String get phraseStripDelete => '删除';

  @override
  String phraseStripCommandSpoken(String label) {
    return '命令：$label';
  }

  @override
  String get phraseStripCommandsMenu => '命令▾';

  @override
  String get phraseStripPhrasesMenu => '常用语▾';

  @override
  String get keyBarKeysLeft => '左';

  @override
  String get keyBarKeysUp => '上';

  @override
  String get keyBarKeysDown => '下';

  @override
  String get keyBarKeysRight => '右';

  @override
  String get keyBarKeysReturn => '回车';

  @override
  String get keyBarKeysDelete => '删除';

  @override
  String get keyBarKeysPaste => '粘贴';

  @override
  String get keyBarKeysMore => '更多按键';

  @override
  String get inlineBarLocalTag => '本机';

  @override
  String get inlineBarKeysHint => '⏎ 发送　⌃⏎ 展开　Esc 收起';

  @override
  String get inlineBarOfflineNote => '断线了：字留着，重连后按 ⏎ 再发';

  @override
  String get inlineBarImeDoubao => '豆包';

  @override
  String get inlineBarImeIflytek => '讯飞';

  @override
  String get inlineBarImeSogou => '搜狗';

  @override
  String get inlineBarImeWechat => '微信输入法';

  @override
  String get inlineBarImeBaidu => '百度';

  @override
  String get inlineBarImeSquirrel => '鼠须管';

  @override
  String get inlineBarChoiceBar => '就地写作条';

  @override
  String get inlineBarChoicePanel => '打开写作版';

  @override
  String get inlineBarChoiceLive => '上屏就发（仅局域网）';

  @override
  String get composerModelAttachComing => '正在准备附件…';

  @override
  String get composerModelAttachNone => '附件没能加上';

  @override
  String composerModelNotSentWhy(String why) {
    return '$why；还没有发';
  }

  @override
  String get composerModelWaitCutOff => '连接断过，还没有发，再按一次「发送」';

  @override
  String composerModelTooManyBlocks(String label) {
    return '块太多，$label 没有放进去';
  }

  @override
  String get composerModelNotSent => '没有发出去';

  @override
  String get composerModelRemoteCopiedNothing => '远端没有复制到东西';

  @override
  String get composerPanelCutOff => '连接已断开或正在移动，内容尚未发送';

  @override
  String composerPanelRemoteIme(String name) {
    return '远端在用输入法 $name，发送前会切到英文 · 点按现在就切';
  }

  @override
  String get composerPanelSending => '发送中';

  @override
  String get composerPanelRetry => '重试';

  @override
  String get composerPanelPutBack => '放回输入框';

  @override
  String get composerPanelPutBackShort => '放回';

  @override
  String composerPanelWriteTo(String to) {
    return '写给 $to';
  }

  @override
  String composerPanelWriteToRecall(String to) {
    return '写给 $to · ↑ 上一条';
  }

  @override
  String get composerPanelSend => '发送';

  @override
  String get composerPanelRestore => '还原';

  @override
  String get composerPanelType => '输入';

  @override
  String get composerPanelHideKeyboard => '收键盘';

  @override
  String get composerPlusPhotos => '照片';

  @override
  String get composerPlusCamera => '拍照';

  @override
  String get composerPlusFiles => '文件';

  @override
  String get composerPlusTooOld => '对方版本太旧';

  @override
  String get composerPlusAttach => '附件…';

  @override
  String get composerPlusOrPaste => '也可以直接粘贴';

  @override
  String get composerPlusReturnHide => '直接回车且隐藏';

  @override
  String get composerPlusReturnHideNote => '贴完按回车再收起';

  @override
  String get composerPlusSize => '大小';

  @override
  String get composerPlusQuick => '快捷区';

  @override
  String get composerPlusAutoHide => '打字后自动收起';

  @override
  String get composerPlusShowStrip => '显示常用语条';

  @override
  String get composerPlusEditPhrases => '编辑常用语…';

  @override
  String get composerPlusCopyRemote => '在远端复制';

  @override
  String get composerPlusHistory => '输入历史';

  @override
  String get composerPlusMore => '更多';

  @override
  String get voiceButtonNoResponse => '这台设备的语音识别没有回应，请用输入法上的语音键';

  @override
  String get voiceButtonLinuxPreparing => '首次使用正在下载本地语音模型（约 142MB），请稍后再试';

  @override
  String get voiceButtonLinuxUnavailable => '本地语音不可用，请检查网络、麦克风和 libpulse，再重试';

  @override
  String get voiceButtonLinuxLanguageHint => '语音在本机识别，语言跟随系统；录音不保存、不上传';

  @override
  String get voiceButtonWindowsLanguageHint => '语音在本机识别；微信模型下好后自动切换，未就绪前用 Windows 系统识别';

  @override
  String get voiceButtonBlank => '没听清';

  @override
  String get voiceButtonNoMic => '打不开麦克风，稍后再试';

  @override
  String get voiceButtonTooEarly => '等出现「正在听…」再说';

  @override
  String get voiceButtonListening => '正在听…';

  @override
  String get voiceButtonGettingReady => '准备中…';

  @override
  String get voiceButtonBlocked => '连接已断开或正在移动，内容尚未发送';

  @override
  String get voiceButtonBusy => '上一段还在发送，已放进输入板';

  @override
  String get voiceButtonKept => '录音停了，听到的话放进输入框了';

  @override
  String get voiceButtonOfflineMissed => '断线中，这段没记下';

  @override
  String get voiceButtonWithAttachments => '已放进输入框，和附件一起发';

  @override
  String get voiceButtonDenied => '需要麦克风和语音识别权限';

  @override
  String get voiceButtonPreparing => '正在准备语音识别，请稍后再试';

  @override
  String get voiceButtonUnavailable => '这种系统语言暂不支持语音识别，可以在系统设置里换一种';

  @override
  String get voiceButtonLanguageHint => '识别语言跟随系统。要换语言：系统设置 → 通用 → 语言与地区';

  @override
  String get voiceButtonVoice => '语音';

  @override
  String get voiceButtonOpenSettings => '去设置';

  @override
  String get voiceDesktopHoldToTalk => '按住说话';

  @override
  String get voiceOverlayEdit => '编辑';

  @override
  String get voiceOverlayReleaseSend => '松手 发送';

  @override
  String get voiceOverlayReleaseCancel => '松手 取消';

  @override
  String get voiceOverlayReleaseEdit => '松手 改一改再发';

  @override
  String get voiceOverlayReleaseSendBelow => '松手 发送，往下拖到取消或编辑';

  @override
  String get voiceInputMicAsked => '允许使用麦克风后再点一次';

  @override
  String get voiceInputMicDenied => '需要麦克风权限，在系统设置里打开';

  @override
  String get voiceInputMicUnavailable => '现在打不开麦克风，稍后再试';

  @override
  String get voiceTidyVocabularyHint => '这条在正式词表里，要改请去 note.md';

  @override
  String get voiceTidyCardRemembered => '已记住';

  @override
  String get voiceTidyCardRememberAsk => '记住这个改法？';

  @override
  String get voiceTidyCardIgnore => '忽略';

  @override
  String get voiceTidyCardRemember => '记住';

  @override
  String voiceTidyCardRememberKeep(String observed, String avoid) {
    return '记住：别把「$observed」改成「$avoid」？';
  }

  @override
  String get voiceTidyCardSend => '发送';

  @override
  String get voiceTidyCardSendAsIs => '直接发送';

  @override
  String get voiceTidyCardRestore => '还原';

  @override
  String get voiceTidyCardTidying => 'AI 整理中…';

  @override
  String get voiceTidyCardTidied => '整理好了';

  @override
  String get voiceTidyCardTidiedSending => '整理好了，马上发送';

  @override
  String get voiceTidyCardOriginal => '原话 · ';

  @override
  String get tidyModeChat => '对人';

  @override
  String get tidyModePrompt => '提示词';

  @override
  String tidyDiffKeep(String word) {
    return '不改：$word';
  }

  @override
  String voiceHotkeyRight(String key) {
    return '右 $key';
  }

  @override
  String voiceHotkeyLeft(String key) {
    return '左 $key';
  }

  @override
  String voiceHotkeyKeyCode(int code) {
    return '键 $code';
  }

  @override
  String get voiceHotkeyOff => '关';

  @override
  String voiceHotkeyLongPress(String name) {
    return '长按 $name';
  }

  @override
  String voiceHotkeyHold(String combo) {
    return '按住 $combo';
  }

  @override
  String get endTermDialogTitle => '结束终端？';

  @override
  String get endTermDialogRunning => '里面还在跑程序，结束后它也会被关掉。';

  @override
  String endTermDialogRunningNamed(String program) {
    return '里面还在跑 $program，结束后它也会被关掉。';
  }

  @override
  String get endTermDialogEnd => '结束';

  @override
  String get termSessionPortOffline => '连不上对方';

  @override
  String get termSessionPortOldService => '本机的 rApp 服务太旧，重启 rApp 再试';

  @override
  String get termSessionPortTermOver => '那个终端已经结束';

  @override
  String get folderPageOldVersion => '对方版本太旧';

  @override
  String get folderPageNotHanded => '终端里已经找不到这个文件夹了，看不了';

  @override
  String get folderPageNotListed => '这个文件夹不在清单里了';

  @override
  String get folderPageGone => '文件夹已经不在了';

  @override
  String get folderPageDenied => '这个位置的文件夹不能看';

  @override
  String get folderPageCannotRead => '这个文件夹读不了';

  @override
  String get folderPageFailed => '没有列出来';

  @override
  String get folderPageNeverShown => '这个文件夹没在屏幕上出现过';

  @override
  String get folderPageTryAgain => '再试一次';

  @override
  String get folderPageEmpty => '这个文件夹是空的';

  @override
  String folderPageMore(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '还有 $count 项没列出',
    );
    return '$_temp0';
  }

  @override
  String get folderPageBack => '返回';

  @override
  String get leaseNotAllowed => '对方没允许这台设备分享端口';

  @override
  String leaseNotAllowedNamed(String device) {
    return '$device 没允许这台设备分享端口';
  }

  @override
  String get leaseNotForThis => '这个端口已经分享了，但没给这台设备';

  @override
  String get leaseLimit => '对方分享的端口已经满了';

  @override
  String get leaseNoAnswer => '对方没有回应';

  @override
  String get leaseFailed => '没有借到端口';

  @override
  String leaseSharedTemp(String port, String local) {
    return '已临时分享 $port → $local';
  }

  @override
  String leaseShared(String port, String local) {
    return '已分享 $port → $local';
  }

  @override
  String getProgressLeft(String far, String rate, String left) {
    return '$far · $rate/s · 还要 $left';
  }

  @override
  String getProgressSeconds(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 秒',
    );
    return '$_temp0';
  }

  @override
  String getProgressMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 分钟',
    );
    return '$_temp0';
  }

  @override
  String getProgressHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count 小时',
    );
    return '$_temp0';
  }

  @override
  String getProgressQueued(String name, int ahead) {
    String _temp0 = intl.Intl.pluralLogic(
      ahead,
      locale: localeName,
      other: '排队压缩 $name（前面还有 $ahead 个）',
    );
    return '$_temp0';
  }

  @override
  String getProgressMaking(String name, int pct) {
    return '正在压缩 $name $pct%';
  }

  @override
  String get attachStoreTooBig => '太大了，最多 256 MB';

  @override
  String get attachStoreDenied => '这个位置的文件不能送';

  @override
  String attachStoreNotAdded(String name) {
    return '没能加上：$name';
  }

  @override
  String attachStoreGone(String name) {
    return '文件已经不在了：$name';
  }

  @override
  String attachStoreFolder(String name) {
    return '不支持文件夹：$name';
  }

  @override
  String get attachStoreSep => '；';

  @override
  String get attachChannelNoCamera => '相机没有开放给 rApp，去系统设置里打开';

  @override
  String attachChannelSomeFailed(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '有 $count 个没能加上',
    );
    return '$_temp0';
  }

  @override
  String get termSessionPortTooLong => '太长了：终端一次最多贴 1 MiB';

  @override
  String get termSessionPortNoAttach => '终端会话不支持';

  @override
  String get termSessionPortNoText => '剪贴板里没有文字：终端会话不能贴图片或文件';

  @override
  String get termSessionPortPasteFailed => '没有贴进去';

  @override
  String get termSessionPortLinkGone => '连接断了';

  @override
  String get termSessionPortNothingToPaste => '剪贴板里没有能贴的东西';

  @override
  String get termSessionPortAttachFailed => '附件没能加上';

  @override
  String get termSessionPortPickFailed => '没有加上，再试一次';

  @override
  String get termSessionPortResetTooOld => '这台设备的 rApp 太旧，不能复位窗口：先升级它';

  @override
  String get termSessionPortTabOver => '那个标签已经结束，没有贴进去';

  @override
  String get termSessionPortCancelled => '已取消';

  @override
  String get termSessionPortPutTooOld => '对方的 rApp 太旧，收不了附件，先升级';

  @override
  String get termSessionPortNoSpace => '对方空间不够';

  @override
  String get termSessionPortBrokenOff => '传到一半断了，重试会接着传';

  @override
  String get termSessionPortNoAnswer => '对方没有回话，附件可能已经送到；重试不会重复送';

  @override
  String get termSessionPortPutFailed => '附件没有送到';

  @override
  String termSessionPortTextBlock(int n, int lines) {
    String _temp0 = intl.Intl.pluralLogic(
      lines,
      locale: localeName,
      other: '$lines 行',
    );
    return '[贴入文字 #$n +$_temp0]';
  }

  @override
  String termSessionPortImageBlock(int n) {
    return '[图片 #$n]';
  }

  @override
  String termSessionPortSending(int index, int total, String name) {
    return '正在送 $index/$total $name';
  }

  @override
  String termWireExited(String command) {
    return '$command · 已退出';
  }

  @override
  String termStageSelected(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '选中了 $count 个字 · 复制到本机',
    );
    return '$_temp0';
  }

  @override
  String get termStageKeptWhileDown => '连接断了，打的字先放在输入框里，连上后按发送';

  @override
  String get termStageAtEarliest => '已到最早 · 回到最新';

  @override
  String get termStageNewOutput => '有新输出 · 回到最新';

  @override
  String get termStageHistory => '正在看历史 · 回到最新';

  @override
  String get termStageDrop => '松手加为附件';

  @override
  String get openFileNotHanded => '终端里已经找不到这个路径了，取不了';

  @override
  String get openFileNotListed => '这个文件不在清单里了，等一下再点';

  @override
  String get openFileGone => '文件已经不在了';

  @override
  String get openFileDenied => '这个位置的文件不能取';

  @override
  String get openFileNoSpace => '本机空间不够';

  @override
  String get openFileChanged => '文件正在被改写，等一下再点';

  @override
  String get openFileBrokenOff => '传到一半断了，再点一次会接着传';

  @override
  String get openFileFailed => '没有取到';

  @override
  String get openFileRunnable => '这个文件能运行，没有在远端打开';

  @override
  String get openFileNoApp => '那台设备上没有能打开它的应用';

  @override
  String get openFileNotSupported => '那台设备不能打开文件';

  @override
  String get openFileThereDenied => '这个位置的文件不能打开';

  @override
  String get openFileThereFailed => '那台设备上的应用没有打开，再试一次';

  @override
  String get openFileThereNot => '没有在远端打开';

  @override
  String openFileStale(String why, String when) {
    return '$why，$when';
  }

  @override
  String get openFileGotEarlier => '这是以前取的';

  @override
  String openFileGotTapAgain(String name) {
    return '$name 取到了，再点一次就打开';
  }

  @override
  String get openFileOpeningThereWait => '正在那台设备上打开…（点这里不等了）';

  @override
  String get openFileOpeningThere => '正在那台设备上打开…';

  @override
  String openFileTapToCancel(String words) {
    return '$words（点这里取消）';
  }

  @override
  String openFileGettingCancel(String name) {
    return '正在取 $name…（点这里取消）';
  }

  @override
  String openFileGettingFarCancel(String far) {
    return '正在取 $far（点这里取消）';
  }

  @override
  String openFileGetting(String name) {
    return '正在取 $name…';
  }

  @override
  String openFileBigTitle(String name, String size) {
    return '$name 有 $size';
  }

  @override
  String get openFileDownloadAnyway => '仍然下载';

  @override
  String get openFileOpenThere => '在远端打开';
}
