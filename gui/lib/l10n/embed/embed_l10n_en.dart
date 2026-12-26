// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'embed_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class EmbedL10nEn extends EmbedL10n {
  EmbedL10nEn([String locale = 'en']) : super(locale);

  @override
  String get trafficLabelWeakBoth => 'Weak network';

  @override
  String get trafficLabelWeakHere => 'Weak network here';

  @override
  String get trafficLabelWeakPeer => 'Weak network on the other end';

  @override
  String trafficLabelSaving(int level) {
    return 'Saving data·$level';
  }

  @override
  String trafficLabelRate(String rate) {
    return 'Traffic $rate';
  }

  @override
  String get trafficLabelRoundTripUnknown => 'Round trip unknown';

  @override
  String trafficLabelRoundTrip(int whole) {
    return 'Round trip ${whole}ms';
  }

  @override
  String trafficLabelRoundTripSplit(int whole, int local, int peer) {
    return 'Round trip ${whole}ms (this device $local · other end about $peer)';
  }

  @override
  String trafficLabelOpenMenu(String row) {
    return '$row, open the traffic menu';
  }

  @override
  String get quickToggleHide => 'Hide the quick bar';

  @override
  String get quickToggleShow => 'Show the quick bar';

  @override
  String get directKeysHint => 'Your keyboard now types straight into the remote computer';

  @override
  String get sessionCopyTooBig => 'This item is over 256 MB';

  @override
  String get sessionCopyNotAFile => 'The file is missing or is a folder';

  @override
  String get sessionCopyUnsupported => 'This item isn\'t supported';

  @override
  String attachStripRemove(String name) {
    return 'Remove $name';
  }

  @override
  String get composerFloatGripTip => 'Drag to move. Double-click to put it back at the bottom center';

  @override
  String get composerFloatMove => 'Move the writing panel';

  @override
  String get picturePopupCloseTip => 'Close this pop-up (sends Esc to the remote computer)';

  @override
  String get picturePopupClose => 'Close pop-up';

  @override
  String get picturePopupHideLike => 'Hide windows like this';

  @override
  String get picturePopupHidden => 'Pop-ups like this are hidden now. You can change it in Per-app settings';

  @override
  String get sessionPortNoRunner => 'Not connected to the session';

  @override
  String get streamMenuReconnect => 'Reconnect';

  @override
  String get streamMenuRemoteIme => 'Remote input method';

  @override
  String get streamMenuRemoteLabel => 'Remote menu (the remote app\'s menus)';

  @override
  String get streamMenuLocalLabel => 'This device\'s menu (session, clipboard, input method)';

  @override
  String get streamMenuRemoteTip => 'Remote menu: the remote app\'s own menus';

  @override
  String get streamMenuLocalTip => 'This device\'s menu: session, clipboard, input method';

  @override
  String get streamMenuDuoGrayShort => 'two-tone gray';

  @override
  String get streamMenuSavingData => '(Weak network: saving data for now)';

  @override
  String streamMenuSavingDown(String what) {
    return '(Weak network: down to $what for now)';
  }

  @override
  String streamMenuPath(String path) {
    return 'Path $path';
  }

  @override
  String get streamMenuThisDevice => 'This device';

  @override
  String get streamMenuFollowWindow => 'Follow my window';

  @override
  String get streamMenuCantWhileDown => 'Can\'t change this while disconnected';

  @override
  String get streamMenuRemote => 'Remote menu';

  @override
  String get streamMenuRemoteDown => 'Disconnected. The remote menu isn\'t available';

  @override
  String get streamMenuRemoteNone => 'The remote app has no menu yet';

  @override
  String streamMenuAppMenu(String app) {
    return '$app menus';
  }

  @override
  String get streamMenuLayout => 'Layout';

  @override
  String get streamMenuPlaceInCell => 'Put in a cell';

  @override
  String get streamMenuBackToLayout => 'Back to layout';

  @override
  String get streamMenuSession => 'Session';

  @override
  String get streamMenuAutoRoute => 'Pick the route automatically again';

  @override
  String get streamMenuViaRelay => 'Go through the relay';

  @override
  String get streamMenuDisconnect => 'Disconnect';

  @override
  String get streamMenuAttach => 'Put back in the main window';

  @override
  String get streamMenuDetach => 'Open in its own window';

  @override
  String get streamMenuTopLeft => 'Move to the top left';

  @override
  String get streamMenuLoginWindow => 'Login window';

  @override
  String streamMenuLoginConfirm(String owner) {
    return 'The Mac\'s screen goes back to the login window. $owner stays logged in and apps keep running.';
  }

  @override
  String get streamMenuLoginGo => 'Go';

  @override
  String get streamMenuEndSession => 'End session';

  @override
  String get streamMenuEndTerm => 'End terminal';

  @override
  String get streamMenuClipboard => 'Remote clipboard';

  @override
  String get streamMenuEmpty => '(Empty)';

  @override
  String get streamMenuAllClips => 'All clipboard items';

  @override
  String get streamMenuUseRemoteIme => 'Use the remote input method (keys go as they are)';

  @override
  String streamMenuInputNow(String name) {
    return 'Now: $name';
  }

  @override
  String streamMenuInputEnglish(String name) {
    return 'English ($name)';
  }

  @override
  String get streamMenuToEnglish => 'Switch to English';

  @override
  String streamMenuBackTo(String name) {
    return 'Switch back to $name';
  }

  @override
  String get streamMenuRemember => 'Make this the app\'s default';

  @override
  String get streamMenuInputArea => 'Input area';

  @override
  String get streamMenuRemarkInput => 'Mark the input area again (then tap the screen)';

  @override
  String get streamMenuMarkInput => 'Mark the input area (then tap the screen)';

  @override
  String get streamMenuClearInput => 'Clear the input area mark';

  @override
  String get streamMenuRulesSwitched => 'Status rules switched to another variant';

  @override
  String get streamMenuRulesStale => 'Status rules may be out of date';

  @override
  String get streamMenuAppProfile => 'Per-app settings…';

  @override
  String get streamMenuPresets => 'Presets';

  @override
  String get streamMenuPresetLeast => 'Least data (two-tone gray + adaptive + 1 fps)';

  @override
  String get streamMenuPresetSmart => 'Smart (adjusts to the network and focus)';

  @override
  String get streamMenuPresetSharpest => 'Sharpest (full color + original + 15 fps)';

  @override
  String get streamMenuMode => 'Colors';

  @override
  String get streamMenuModeDuoGray => 'Two-tone gray (best for text)';

  @override
  String get streamMenuModeDuoColor => 'Two-tone color';

  @override
  String get streamMenuModeColor => 'Full color (best for images)';

  @override
  String get streamMenuDensity => 'Density';

  @override
  String get streamMenuDensitySaver => 'Data saver 1x';

  @override
  String get streamMenuDensityAdaptive => 'Adaptive';

  @override
  String get streamMenuDensityOriginal => 'Original';

  @override
  String get streamMenuFrameRate => 'Frame rate';

  @override
  String get streamMenuFps30 => '30 fps (for video)';

  @override
  String get streamMenuInsert => 'Insert';

  @override
  String streamMenuItemNote(String label, String note) {
    return '$label, $note';
  }

  @override
  String workerSessionPortDisconnected(String reason) {
    return 'Disconnected: $reason';
  }

  @override
  String get workerSessionPortCopyDisconnected => 'Disconnected from the remote computer, so nothing was copied';

  @override
  String get workerSessionPortSessionEnded => 'The session has ended';

  @override
  String get workerSessionPortConnectionLost => 'The connection dropped';

  @override
  String get workerSessionPortAttachReopened => 'Couldn\'t add it: the connection reopened. Please add it again';

  @override
  String workerSessionPortAttachFailed(String error) {
    return 'Couldn\'t add it: $error';
  }

  @override
  String workerSessionPortTakeFailed(String reason) {
    return 'Couldn\'t get it: $reason';
  }

  @override
  String get workerSessionPortClipTooOld => 'it is too old, and the remote computer no longer keeps it';

  @override
  String workerSessionPortDownloading(String name, String percent) {
    return 'Downloading $name $percent%';
  }

  @override
  String workerSessionPortUploading(String name, String percent) {
    return 'Uploading $name $percent%';
  }

  @override
  String workerSessionPortTransferFailed(String error) {
    return 'Transfer failed: $error';
  }

  @override
  String workerSessionPortDecodeFailed(String error) {
    return 'Couldn\'t decode the picture: $error';
  }

  @override
  String get workerSessionPortBadInput => 'This input is invalid';

  @override
  String get workerSessionPortAttachmentRemoved => 'The attachment was removed';

  @override
  String get workerSessionPortHostGoneNotSent => 'Disconnected from the remote computer. Not sent';

  @override
  String get workerSessionPortReconnectToSend => 'Reconnect, then send';

  @override
  String get workerSessionPortNotSent => 'Disconnected from the remote computer. Not sent';

  @override
  String get workerSessionPortNoConfirm => 'The remote computer didn\'t confirm. Check what\'s there before you try again';

  @override
  String workerSessionPortSendFailed(String error) {
    return 'Couldn\'t send: $error';
  }

  @override
  String get workerSessionPortImageName => 'image';

  @override
  String get workerSessionPortDataName => 'data';

  @override
  String get workerSessionPortFolderOrGone => 'Folders aren\'t supported, or the file no longer exists';

  @override
  String workerSessionPortPastedTextChip(String n, int lines) {
    String _temp0 = intl.Intl.pluralLogic(
      lines,
      locale: localeName,
      other: '$lines lines',
      one: '1 line',
    );
    return '[Pasted text #$n +$_temp0]';
  }

  @override
  String workerSessionPortFileChip(String name) {
    return '[File $name]';
  }

  @override
  String workerSessionPortImageChip(String n) {
    return '[Image #$n]';
  }

  @override
  String workerSessionPortDataChip(String n, String uti) {
    return '[Data #$n $uti]';
  }

  @override
  String get workerSessionPortRemoteDisconnected => 'Disconnected from the remote computer';

  @override
  String get workerSessionPortNoAnswer => 'The remote computer didn\'t answer';

  @override
  String workerSessionPortConnectFailed(String error) {
    return 'Couldn\'t connect: $error';
  }

  @override
  String get workerSessionPortSendUnconfirmed => 'Disconnected before the remote computer confirmed. Check what\'s there before you try again';

  @override
  String workerSessionPortClipImage(String width, String height, String bytes) {
    return 'Image $width×$height · $bytes B';
  }

  @override
  String workerSessionPortClipFiles(int count, String name) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count files',
      one: '1 file',
    );
    return '$_temp0 · $name';
  }

  @override
  String workerSessionPortClipData(String uti, String bytes) {
    return 'Data $uti · $bytes B';
  }

  @override
  String get workerSessionPortClipUnsupported => 'Unsupported content';

  @override
  String get clipSyncPasteSecret => 'You copied a password on this device. It wasn\'t pasted on the remote computer';

  @override
  String get clipSyncPasteTooLong => 'The text you copied on this device is over 1 MB. It wasn\'t pasted on the remote computer';

  @override
  String get clipSyncPasteNotText => 'You copied something that isn\'t text on this device. For now, only text can be pasted on the remote computer';

  @override
  String get clipSyncCopyTooLong => 'The text copied on the remote computer is over 1 MB. It wasn\'t brought to this device';

  @override
  String clipSyncPasteFailed(String reason) {
    return 'Couldn\'t paste: $reason';
  }

  @override
  String get clipSyncTargetNotFrontmost => 'the target window on the remote computer isn\'t in front';

  @override
  String get clipSyncScreenLocked => 'the remote computer is locked. Unlock it there';

  @override
  String get clipSyncNotUploaded => 'the remote computer hasn\'t received all of this item yet';

  @override
  String get clipSyncNotSupported => 'the remote computer doesn\'t support pasting';

  @override
  String get linuxTransferCancelled => 'Cancelled';

  @override
  String get linuxTransferTooBig => 'This item is over 256 MB';

  @override
  String get linuxTransferUnsupported => 'This item isn\'t supported';

  @override
  String get linuxTransferNoUploadStart => 'The remote computer didn\'t start the upload';

  @override
  String get linuxTransferBadUploadOffset => 'The upload\'s resume point is invalid';

  @override
  String get linuxTransferFileChanged => 'The file changed, so the upload can\'t continue';

  @override
  String get linuxTransferNoUploadAck => 'The remote computer didn\'t confirm the upload finished';

  @override
  String get linuxTransferNoDownloadStart => 'The remote computer didn\'t start the download';

  @override
  String get linuxTransferRemoteKeepsChanging => 'The file on the remote computer keeps changing';

  @override
  String get linuxTransferRemoteChanged => 'The file on the remote computer changed. Downloading it again';

  @override
  String get linuxTransferBadDownloadData => 'The downloaded data is invalid';

  @override
  String get linuxTransferStringTooLong => 'The text is too long';

  @override
  String get linuxTransferConnectionLost => 'The transfer connection dropped';

  @override
  String get linuxTransferBadReply => 'The remote computer\'s transfer reply is invalid';

  @override
  String get linuxTransferBadErrorReply => 'The remote computer\'s error reply is invalid';

  @override
  String get linuxCandidatesNextPage => 'Next candidates';

  @override
  String get linuxCandidatesPreviousPage => 'Previous candidates';

  @override
  String get phrasesDefaultContinue => 'Continue';

  @override
  String get phrasesDefaultYourCall => 'Go with your recommendation';

  @override
  String get phrasesDefaultProgress => 'Progress?';

  @override
  String get phrasesDefaultFinishAll => 'Finish it all, don\'t ask me';

  @override
  String get phrasesDefaultPlanFirst => 'Write a plan first, don\'t change code';

  @override
  String get phrasesDefaultRunTests => 'Run the tests';

  @override
  String get phrasesDefaultCommitPush => 'Commit and push';

  @override
  String get stripCmdsNew => 'New conversation';

  @override
  String get stripCmdsMode => 'Switch mode';

  @override
  String get stripCmdsModel => 'Change model';

  @override
  String get stripCmdsCompact => 'Compact';

  @override
  String get stripCmdsResume => 'Resume';

  @override
  String get stripCmdsUsage => 'Usage';

  @override
  String get stripCmdsSearch => 'Search history';

  @override
  String get phraseSendOffline => 'Disconnected';

  @override
  String get phraseSendBusy => 'Still sending the last one';

  @override
  String phraseSendMissing(String tool) {
    return '$tool doesn\'t have this command';
  }

  @override
  String get phraseStripNoTool => 'No AI tool here that rApp knows, so commands can\'t be sent';

  @override
  String get phraseStripCommands => 'Commands';

  @override
  String get phraseStripPhrases => 'Phrases';

  @override
  String get phraseStripSettings => 'Settings…';

  @override
  String get phraseStripStar => 'Star';

  @override
  String get phraseStripUnstar => 'Unstar';

  @override
  String get phraseStripPut => 'Put in the box to edit';

  @override
  String get phraseStripEdit => 'Edit';

  @override
  String get phraseStripMoveFirst => 'Move to front';

  @override
  String get phraseStripDelete => 'Delete';

  @override
  String phraseStripCommandSpoken(String label) {
    return 'Command: $label';
  }

  @override
  String get phraseStripCommandsMenu => 'Commands▾';

  @override
  String get phraseStripPhrasesMenu => 'Phrases▾';

  @override
  String get keyBarKeysLeft => 'Left';

  @override
  String get keyBarKeysUp => 'Up';

  @override
  String get keyBarKeysDown => 'Down';

  @override
  String get keyBarKeysRight => 'Right';

  @override
  String get keyBarKeysReturn => 'Return';

  @override
  String get keyBarKeysDelete => 'Delete';

  @override
  String get keyBarKeysPaste => 'Paste';

  @override
  String get keyBarKeysMore => 'More keys';

  @override
  String get inlineBarLocalTag => 'This device';

  @override
  String get inlineBarKeysHint => '⏎ Send　⌃⏎ Expand　Esc Hide';

  @override
  String get inlineBarOfflineNote => 'Disconnected. Your text stays; press ⏎ to send once reconnected';

  @override
  String get inlineBarImeDoubao => 'Doubao';

  @override
  String get inlineBarImeIflytek => 'iFlytek';

  @override
  String get inlineBarImeSogou => 'Sogou';

  @override
  String get inlineBarImeWechat => 'WeChat Keyboard';

  @override
  String get inlineBarImeBaidu => 'Baidu';

  @override
  String get inlineBarImeSquirrel => 'Squirrel';

  @override
  String get inlineBarChoiceBar => 'Inline writing bar';

  @override
  String get inlineBarChoicePanel => 'Open the writing panel';

  @override
  String get inlineBarChoiceLive => 'Send as you commit (LAN only)';

  @override
  String get composerModelAttachComing => 'Getting attachments ready…';

  @override
  String get composerModelAttachNone => 'Couldn\'t add the attachments';

  @override
  String composerModelNotSentWhy(String why) {
    return '$why. Not sent yet';
  }

  @override
  String get composerModelWaitCutOff => 'The connection dropped and nothing was sent. Press Send again';

  @override
  String composerModelTooManyBlocks(String label) {
    return 'Too many pasted blocks: $label wasn\'t added';
  }

  @override
  String get composerModelNotSent => 'Didn\'t send';

  @override
  String get composerModelRemoteCopiedNothing => 'Nothing was copied on the remote computer';

  @override
  String get composerPanelCutOff => 'Disconnected or moving. Nothing was sent';

  @override
  String composerPanelRemoteIme(String name) {
    return 'The remote computer is using $name. It switches to English before sending · Tap to switch now';
  }

  @override
  String get composerPanelSending => 'Sending…';

  @override
  String get composerPanelRetry => 'Retry';

  @override
  String get composerPanelPutBack => 'Put back in the box';

  @override
  String get composerPanelPutBackShort => 'Put back';

  @override
  String composerPanelWriteTo(String to) {
    return 'Write to $to';
  }

  @override
  String composerPanelWriteToRecall(String to) {
    return 'Write to $to · ↑ last one';
  }

  @override
  String get composerPanelSend => 'Send';

  @override
  String get composerPanelRestore => 'Reset zoom';

  @override
  String get composerPanelType => 'Type';

  @override
  String get composerPanelHideKeyboard => 'Hide keyboard';

  @override
  String get composerPlusPhotos => 'Photos';

  @override
  String get composerPlusCamera => 'Take photo';

  @override
  String get composerPlusFiles => 'Files';

  @override
  String get composerPlusTooOld => 'Their rApp is too old';

  @override
  String get composerPlusAttach => 'Attach…';

  @override
  String get composerPlusOrPaste => 'Or just paste';

  @override
  String get composerPlusReturnHide => 'Press Return and hide';

  @override
  String get composerPlusReturnHideNote => 'After pasting, press Return, then hide';

  @override
  String get composerPlusSize => 'Size';

  @override
  String get composerPlusQuick => 'Quick bar';

  @override
  String get composerPlusAutoHide => 'Hide after typing';

  @override
  String get composerPlusShowStrip => 'Show the phrases row';

  @override
  String get composerPlusEditPhrases => 'Edit phrases…';

  @override
  String get composerPlusCopyRemote => 'Copy on the remote computer';

  @override
  String get composerPlusHistory => 'Input history';

  @override
  String get composerPlusMore => 'More';

  @override
  String get voiceButtonNoResponse => 'Speech recognition on this device isn\'t responding. Use the mic key on your keyboard instead.';

  @override
  String get voiceButtonLinuxPreparing => 'Downloading the on-device speech model for first use (about 142MB). Try again in a moment.';

  @override
  String get voiceButtonLinuxUnavailable => 'On-device speech isn\'t available. Check your network, microphone and libpulse, then try again.';

  @override
  String get voiceButtonLinuxLanguageHint => 'Speech is recognized on this computer, in your system language. Recordings aren\'t saved or uploaded.';

  @override
  String get voiceButtonWindowsLanguageHint => 'Speech is recognized on this computer. Windows speech recognition is used until the WeChat model has downloaded, then it switches over.';

  @override
  String get voiceButtonBlank => 'Didn\'t catch that';

  @override
  String get voiceButtonNoMic => 'Can\'t turn on the microphone. Try again in a moment.';

  @override
  String get voiceButtonTooEarly => 'Start talking once you see “Listening…”';

  @override
  String get voiceButtonListening => 'Listening…';

  @override
  String get voiceButtonGettingReady => 'Getting ready…';

  @override
  String get voiceButtonBlocked => 'The connection is down or the session is moving. Nothing was sent yet.';

  @override
  String get voiceButtonBusy => 'The last one is still sending, so this went into the writing panel.';

  @override
  String get voiceButtonKept => 'Recording stopped. What was heard is in the writing panel.';

  @override
  String get voiceButtonOfflineMissed => 'Offline, so this wasn\'t taken down.';

  @override
  String get voiceButtonWithAttachments => 'Put in the writing panel to send with your attachments.';

  @override
  String get voiceButtonDenied => 'Needs microphone and speech recognition access.';

  @override
  String get voiceButtonPreparing => 'Speech recognition is getting ready. Try again in a moment.';

  @override
  String get voiceButtonUnavailable => 'Speech recognition doesn\'t support this system language yet. You can pick another one in System Settings.';

  @override
  String get voiceButtonLanguageHint => 'Speech recognition follows your system language. To change it: System Settings → General → Language & Region.';

  @override
  String get voiceButtonVoice => 'Voice';

  @override
  String get voiceButtonOpenSettings => 'Open Settings';

  @override
  String get voiceDesktopHoldToTalk => 'Hold to talk';

  @override
  String get voiceOverlayEdit => 'Edit';

  @override
  String get voiceOverlayReleaseSend => 'Release to send';

  @override
  String get voiceOverlayReleaseCancel => 'Release to cancel';

  @override
  String get voiceOverlayReleaseEdit => 'Release to edit first';

  @override
  String get voiceOverlayReleaseSendBelow => 'Release to send, or drag down to cancel or edit';

  @override
  String get voiceInputMicAsked => 'Allow the microphone, then tap again.';

  @override
  String get voiceInputMicDenied => 'Needs microphone access. Turn it on in System Settings.';

  @override
  String get voiceInputMicUnavailable => 'Can\'t open the microphone right now. Try again in a moment.';

  @override
  String get voiceTidyVocabularyHint => 'This word is in your vocabulary list. To change it, edit note.md.';

  @override
  String get voiceTidyCardRemembered => 'Remembered';

  @override
  String get voiceTidyCardRememberAsk => 'Remember this fix?';

  @override
  String get voiceTidyCardIgnore => 'Ignore';

  @override
  String get voiceTidyCardRemember => 'Remember';

  @override
  String voiceTidyCardRememberKeep(String observed, String avoid) {
    return 'Remember: don’t change “$observed” to “$avoid”?';
  }

  @override
  String get voiceTidyCardSend => 'Send';

  @override
  String get voiceTidyCardSendAsIs => 'Send as is';

  @override
  String get voiceTidyCardRestore => 'Revert';

  @override
  String get voiceTidyCardTidying => 'AI is tidying up…';

  @override
  String get voiceTidyCardTidied => 'Tidied up';

  @override
  String get voiceTidyCardTidiedSending => 'Tidied up, sending now';

  @override
  String get voiceTidyCardOriginal => 'Heard · ';

  @override
  String get tidyModeChat => 'For people';

  @override
  String get tidyModePrompt => 'Prompt';

  @override
  String tidyDiffKeep(String word) {
    return 'Keep: $word';
  }

  @override
  String voiceHotkeyRight(String key) {
    return 'Right $key';
  }

  @override
  String voiceHotkeyLeft(String key) {
    return 'Left $key';
  }

  @override
  String voiceHotkeyKeyCode(int code) {
    return 'Key $code';
  }

  @override
  String get voiceHotkeyOff => 'Off';

  @override
  String voiceHotkeyLongPress(String name) {
    return 'Hold $name';
  }

  @override
  String voiceHotkeyHold(String combo) {
    return 'Hold $combo';
  }

  @override
  String get endTermDialogTitle => 'End terminal?';

  @override
  String get endTermDialogRunning => 'A program is still running in it. Ending the terminal closes it too.';

  @override
  String endTermDialogRunningNamed(String program) {
    return '$program is still running in it. Ending the terminal closes it too.';
  }

  @override
  String get endTermDialogEnd => 'End';

  @override
  String get termSessionPortOffline => 'Can\'t reach the other device';

  @override
  String get termSessionPortOldService => 'The rApp service on this device is too old. Restart rApp and try again.';

  @override
  String get termSessionPortTermOver => 'That terminal has ended';

  @override
  String get folderPageOldVersion => 'The other device\'s rApp is too old';

  @override
  String get folderPageNotHanded => 'That folder is no longer in the terminal, so it can\'t be opened';

  @override
  String get folderPageNotListed => 'This folder is no longer on the list';

  @override
  String get folderPageGone => 'The folder is gone';

  @override
  String get folderPageDenied => 'Folders in this location can\'t be viewed';

  @override
  String get folderPageCannotRead => 'This folder can\'t be read';

  @override
  String get folderPageFailed => 'Couldn\'t list the folder';

  @override
  String get folderPageNeverShown => 'This folder hasn\'t appeared on the screen';

  @override
  String get folderPageTryAgain => 'Try again';

  @override
  String get folderPageEmpty => 'This folder is empty';

  @override
  String folderPageMore(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count more items not listed',
      one: '1 more item not listed',
    );
    return '$_temp0';
  }

  @override
  String get folderPageBack => 'Back';

  @override
  String get leaseNotAllowed => 'The other device hasn\'t allowed sharing its ports with this device';

  @override
  String leaseNotAllowedNamed(String device) {
    return '$device hasn\'t allowed sharing its ports with this device';
  }

  @override
  String get leaseNotForThis => 'This port is shared, but not with this device';

  @override
  String get leaseLimit => 'The other device has shared as many ports as it can';

  @override
  String get leaseNoAnswer => 'No answer from the other device';

  @override
  String get leaseFailed => 'Couldn\'t borrow the port';

  @override
  String leaseSharedTemp(String port, String local) {
    return 'Shared for now: $port → $local';
  }

  @override
  String leaseShared(String port, String local) {
    return 'Shared: $port → $local';
  }

  @override
  String getProgressLeft(String far, String rate, String left) {
    return '$far · $rate/s · $left left';
  }

  @override
  String getProgressSeconds(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count seconds',
      one: '1 second',
    );
    return '$_temp0';
  }

  @override
  String getProgressMinutes(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count minutes',
      one: '1 minute',
    );
    return '$_temp0';
  }

  @override
  String getProgressHours(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count hours',
      one: '1 hour',
    );
    return '$_temp0';
  }

  @override
  String getProgressQueued(String name, int ahead) {
    String _temp0 = intl.Intl.pluralLogic(
      ahead,
      locale: localeName,
      other: 'Waiting to compress $name ($ahead ahead)',
      one: 'Waiting to compress $name (1 ahead)',
    );
    return '$_temp0';
  }

  @override
  String getProgressMaking(String name, int pct) {
    return 'Compressing $name $pct%';
  }

  @override
  String get attachStoreTooBig => 'Too big: 256 MB at most';

  @override
  String get attachStoreDenied => 'Files in this location can\'t be sent';

  @override
  String attachStoreNotAdded(String name) {
    return 'Couldn\'t add $name';
  }

  @override
  String attachStoreGone(String name) {
    return '$name is gone';
  }

  @override
  String attachStoreFolder(String name) {
    return 'Folders can\'t be added: $name';
  }

  @override
  String get attachStoreSep => '; ';

  @override
  String get attachChannelNoCamera => 'rApp doesn\'t have access to the camera. Turn it on in system settings.';

  @override
  String attachChannelSomeFailed(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count couldn\'t be added',
      one: '1 couldn\'t be added',
    );
    return '$_temp0';
  }

  @override
  String get termSessionPortTooLong => 'Too long: a terminal takes at most 1 MiB per paste';

  @override
  String get termSessionPortNoAttach => 'Terminal sessions don\'t support this';

  @override
  String get termSessionPortNoText => 'No text on the clipboard: terminal sessions can\'t paste images or files';

  @override
  String get termSessionPortPasteFailed => 'Couldn\'t paste';

  @override
  String get termSessionPortLinkGone => 'Connection lost';

  @override
  String get termSessionPortNothingToPaste => 'Nothing on the clipboard to paste';

  @override
  String get termSessionPortAttachFailed => 'Couldn\'t add the attachment';

  @override
  String get termSessionPortPickFailed => 'Couldn\'t add it. Try again.';

  @override
  String get termSessionPortResetTooOld => 'rApp on this device is too old to reset the window. Update it first.';

  @override
  String get termSessionPortTabOver => 'That tab has ended. Nothing was pasted.';

  @override
  String get termSessionPortCancelled => 'Cancelled';

  @override
  String get termSessionPortPutTooOld => 'The other device\'s rApp is too old to take attachments. Update it first.';

  @override
  String get termSessionPortNoSpace => 'The other device is out of space';

  @override
  String get termSessionPortBrokenOff => 'The transfer broke off. Retry to pick up where it stopped.';

  @override
  String get termSessionPortNoAnswer => 'No answer from the other device. The attachment may have arrived; retrying won\'t send it twice.';

  @override
  String get termSessionPortPutFailed => 'The attachment didn\'t get there';

  @override
  String termSessionPortTextBlock(int n, int lines) {
    String _temp0 = intl.Intl.pluralLogic(
      lines,
      locale: localeName,
      other: '$lines lines',
      one: '1 line',
    );
    return '[Pasted text #$n +$_temp0]';
  }

  @override
  String termSessionPortImageBlock(int n) {
    return '[Image #$n]';
  }

  @override
  String termSessionPortSending(int index, int total, String name) {
    return 'Sending $index/$total $name';
  }

  @override
  String termWireExited(String command) {
    return '$command · exited';
  }

  @override
  String termStageSelected(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count characters selected · Copy to this device',
      one: '1 character selected · Copy to this device',
    );
    return '$_temp0';
  }

  @override
  String get termStageKeptWhileDown => 'The connection dropped. What you type goes into the input box: send it once you\'re back';

  @override
  String get termStageAtEarliest => 'At the start · Back to latest';

  @override
  String get termStageNewOutput => 'New output · Back to latest';

  @override
  String get termStageHistory => 'Viewing history · Back to latest';

  @override
  String get termStageDrop => 'Drop to attach';

  @override
  String get openFileNotHanded => 'That path is no longer in the terminal, so it can\'t be fetched';

  @override
  String get openFileNotListed => 'This file is no longer on the list. Wait a moment and tap again.';

  @override
  String get openFileGone => 'The file is gone';

  @override
  String get openFileDenied => 'Files in this location can\'t be fetched';

  @override
  String get openFileNoSpace => 'This device is out of space';

  @override
  String get openFileChanged => 'The file is being written. Wait a moment and tap again.';

  @override
  String get openFileBrokenOff => 'The transfer broke off. Tap again to pick up where it stopped.';

  @override
  String get openFileFailed => 'Couldn\'t fetch it';

  @override
  String get openFileRunnable => 'This file can run, so it wasn\'t opened on the other device';

  @override
  String get openFileNoApp => 'No app on that device can open it';

  @override
  String get openFileNotSupported => 'That device can\'t open files';

  @override
  String get openFileThereDenied => 'Files in this location can\'t be opened';

  @override
  String get openFileThereFailed => 'The app on that device didn\'t open it. Try again.';

  @override
  String get openFileThereNot => 'Couldn\'t open it on the other device';

  @override
  String openFileStale(String why, String when) {
    return '$why. $when';
  }

  @override
  String get openFileGotEarlier => 'This copy was fetched earlier';

  @override
  String openFileGotTapAgain(String name) {
    return 'Got $name. Tap it again to open.';
  }

  @override
  String get openFileOpeningThereWait => 'Opening on that device… (tap here to stop waiting)';

  @override
  String get openFileOpeningThere => 'Opening on that device…';

  @override
  String openFileTapToCancel(String words) {
    return '$words (tap here to cancel)';
  }

  @override
  String openFileGettingCancel(String name) {
    return 'Getting $name… (tap here to cancel)';
  }

  @override
  String openFileGettingFarCancel(String far) {
    return 'Getting $far (tap here to cancel)';
  }

  @override
  String openFileGetting(String name) {
    return 'Getting $name…';
  }

  @override
  String openFileBigTitle(String name, String size) {
    return '$name is $size';
  }

  @override
  String get openFileDownloadAnyway => 'Download anyway';

  @override
  String get openFileOpenThere => 'Open on the other device';
}
