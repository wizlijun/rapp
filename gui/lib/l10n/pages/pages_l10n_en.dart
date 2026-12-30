// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'pages_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class PagesL10nEn extends PagesL10n {
  PagesL10nEn([String locale = 'en']) : super(locale);

  @override
  String get appProfileModeDuogray => 'Two-tone · gray';

  @override
  String get appProfileModeDuocolor => 'Two-tone · color';

  @override
  String get appProfileModeColor16 => 'Full color';

  @override
  String get appProfileDensitySaver1x => 'Data saver 1x';

  @override
  String get appProfileDensityAdaptive => 'Adaptive';

  @override
  String get appProfileDensityOriginal => 'Original';

  @override
  String get appProfileKindAny => 'Any kind';

  @override
  String get appProfileKindNormal => 'Normal window';

  @override
  String get appProfileKindDialog => 'Dialog';

  @override
  String get appProfileKindFloating => 'Floating window';

  @override
  String get appProfileKindSheet => 'Sheet';

  @override
  String get appProfileKindPopover => 'Popover';

  @override
  String get appProfileKindMenu => 'Menu';

  @override
  String get appProfileKindTooltip => 'Tooltip';

  @override
  String get appProfileActionHide => 'Hide';

  @override
  String get appProfileActionNoComposer => 'No input area';

  @override
  String get appProfileNewTitle => 'New app profile';

  @override
  String appProfileTitle(String name) {
    return 'App profile · $name';
  }

  @override
  String get appProfileHealthOk => 'OK';

  @override
  String get appProfileHealthSwitched => 'Switched to another variant';

  @override
  String get appProfileHealthUnfit => 'Doesn\'t match';

  @override
  String get appProfileHealthInvalid => 'Can\'t read the rules';

  @override
  String get appProfileStateRules => 'State rules';

  @override
  String get appProfileRulesAuto => 'Auto';

  @override
  String get appProfileRulesOff => 'Off';

  @override
  String get appProfileRulesPack => 'Choose';

  @override
  String get appProfileRulesPackHint => 'Pack name';

  @override
  String get appProfileRulesNoSession => 'No session is open, so the pack in use isn\'t known';

  @override
  String get appProfileRulesNone => 'Pack in use: none';

  @override
  String appProfileRulesUsed(String pack, int rev, String source) {
    return 'Pack in use: $pack · rev $rev · $source';
  }

  @override
  String appProfileRulesUsedPatched(String pack, int rev, String source) {
    return 'Pack in use: $pack · rev $rev · $source (patched)';
  }

  @override
  String get appProfileLayerBuiltin => 'built-in';

  @override
  String get appProfileLayerMine => 'mine';

  @override
  String appProfileRulesTally(int tested, int seen, int reported, int untested) {
    return 'Checks: tested $tested · seen $seen · reported $reported · untested $untested';
  }

  @override
  String appProfileRulesHealth(String health) {
    return 'Status: $health';
  }

  @override
  String get appProfileRulesStale => 'The state rules may be out of date';

  @override
  String appProfileAppVersion(String version) {
    return 'App version: $version';
  }

  @override
  String appProfileRulesUnreadable(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count files in “mine” can\'t be read',
      one: '1 file in “mine” can\'t be read',
    );
    return '$_temp0';
  }

  @override
  String get appProfileRuleTitleHint => 'Title (* matches anything); leave empty to ignore the title';

  @override
  String get appProfileMoveUp => 'Move up';

  @override
  String get appProfileMoveDown => 'Move down';

  @override
  String get appProfileDelete => 'Delete';

  @override
  String get appProfileRuleAllWindows => 'This applies to every window of this app';

  @override
  String get appProfileRuleMayWait => 'It may be waiting for you to respond';

  @override
  String get appProfileUntested => 'Not tested';

  @override
  String get appProfileName => 'Name';

  @override
  String get appProfileIds => 'IDs (separated by commas)';

  @override
  String get appProfileIdsMissing => 'Enter at least one ID';

  @override
  String get appProfilePicture => 'Picture';

  @override
  String get appProfileMode => 'Mode';

  @override
  String get appProfileDensity => 'Density';

  @override
  String get appProfileFps => 'FPS';

  @override
  String get appProfileFocusPane => 'In Smart mode, split by focus';

  @override
  String get appProfileAfterSend => 'After sending';

  @override
  String get appProfilePasteOnly => 'Paste only, no Enter';

  @override
  String get appProfilePasteEnter => 'Paste, press Enter and close the input panel';

  @override
  String get appProfileComposer => 'Input area';

  @override
  String get appProfileShowComposer => 'Show “Input”';

  @override
  String get appProfileRecordInput => 'Keep what you send to this app';

  @override
  String get appProfileRecordInputNote => 'When off, drafts stay on this device only';

  @override
  String get appProfileTypeToCompose => 'Open the writing panel when you type a letter on the picture';

  @override
  String get appProfileTypeToComposeNote => 'When off, letters go straight to this app. Good for Figma, games and password managers';

  @override
  String get appProfileChinese => 'Typing Chinese on the picture';

  @override
  String get appProfileChineseLiveNote => 'Send on commit: each committed chunk goes out and skips the input history. Not ready in this version; works like the inline writing bar for now';

  @override
  String get appProfileChinesePanelNote => 'With this device on a Chinese input method, a letter opens the writing panel and goes into pinyin';

  @override
  String get appProfileChineseBarNote => 'With this device on a Chinese input method, a letter opens a writing bar at the cursor; Enter sends it';

  @override
  String get appProfileRemoteIme => 'Use the remote computer\'s input method';

  @override
  String get appProfileRemoteImeNote => 'Keys go over as they are and the remote computer\'s input method types; no writing bar';

  @override
  String get appProfilePhraseStrip => 'Phrases bar';

  @override
  String get appProfilePhraseStripNote => 'A row of your phrases above the key bar; tap one to send it and press Enter';

  @override
  String get appProfileRime => 'Use the built-in input method with a hardware keyboard';

  @override
  String get appProfileRimeNote => 'When off, this app\'s input panel uses the system input method';

  @override
  String get appProfileInputPointNone => 'Input box: not marked (use “Mark input area” in the session\'s “This device” menu)';

  @override
  String appProfileInputPointBottom(int x, int dy) {
    return 'Input box: $x% from the left, $dy pt from the bottom; tapped before sending';
  }

  @override
  String appProfileInputPointTop(int x, int dy) {
    return 'Input box: $x% from the left, $dy pt from the top; tapped before sending';
  }

  @override
  String get appProfileClear => 'Clear';

  @override
  String get appProfileComposerAtDefault => 'Writing panel: bottom center (default)';

  @override
  String appProfileComposerAtBottom(int x, int dy) {
    return 'Writing panel: $x% from the left, $dy from the bottom';
  }

  @override
  String appProfileComposerAtTop(int x, int dy) {
    return 'Writing panel: $x% from the left, $dy from the top';
  }

  @override
  String get appProfileBackToDefault => 'Back to default';

  @override
  String get appProfileWindowRules => 'Window rules';

  @override
  String get appProfileAddRule => 'Add a rule';

  @override
  String get appProfileSave => 'Save';

  @override
  String get appProfilesTitle => 'App profiles';

  @override
  String get appProfilesNew => 'New';

  @override
  String get appProfilesOpenFolder => 'Open profiles folder';

  @override
  String appProfilesDuplicate(String name) {
    return 'Same as $name';
  }

  @override
  String get appProfilesEdit => 'Edit';

  @override
  String get appProfilesRestoreBuiltin => 'Restore built-in';

  @override
  String get layoutTitle => 'Keyboard layout';

  @override
  String layoutRow(int n) {
    return 'Row $n';
  }

  @override
  String get layoutRow2Blocked => 'Row 2 can\'t take keys while row 1 has 10: ⋯ needs a place in row 1';

  @override
  String get layoutHintReplace => 'Tap a key below to replace this one';

  @override
  String layoutHintAdd(int n) {
    return 'Tap a key below to add it to the end of row $n';
  }

  @override
  String get layoutHintStart => 'Tap a key first, or the ＋ at the end of a row';

  @override
  String get layoutDeleteCell => 'Delete this key';

  @override
  String get layoutRules => 'Up to 10 keys a row. While row 2 has keys, row 1 holds 9 and ⋯ goes at its end. Dragging only moves a key within its row; to move it to the other row, delete it and add it there.';

  @override
  String get layoutRestore => 'Restore default layout';

  @override
  String get cmdsTitle => 'Commands';

  @override
  String get cmdsNewTitle => 'New command';

  @override
  String get cmdsEditTitle => 'Edit command';

  @override
  String get cmdsLabelHint => 'Key label (what the bar shows)';

  @override
  String get cmdsPickKey => 'Pick a key';

  @override
  String get cmdsTextHint => 'What to send, like /clear; empty = none';

  @override
  String get cmdsModeText => 'Text';

  @override
  String get cmdsModeKey => 'Key';

  @override
  String get cmdsResetRow => 'Restore this one';

  @override
  String get cmdsAdd => '＋ New command';

  @override
  String get cmdsReset => 'Restore defaults';

  @override
  String get cmdsNote => 'Commands show up only in text terminals where Claude Code, Codex, OpenCode or a similar tool is recognized.';

  @override
  String get phrasesTitle => 'Phrases';

  @override
  String get phrasesNewTitle => 'New phrase';

  @override
  String get phrasesEditTitle => 'Edit phrase';

  @override
  String get phrasesTextHint => 'What to send';

  @override
  String get phrasesAfterTap => 'When tapped';

  @override
  String get phrasesSend => 'Send and press Enter';

  @override
  String get phrasesPut => 'Put in the input box';

  @override
  String get phrasesShowStrip => 'Show the phrases bar';

  @override
  String get phrasesShowStripNote => 'Above the key bar. Tap one to send it and press Enter; your draft stays as it is';

  @override
  String get phrasesAdd => '＋ New phrase';

  @override
  String get phrasesReset => 'Restore defaults';

  @override
  String get phrasesNote => 'A phrase always ends with Enter. If the remote computer is on a menu or a list, Enter picks the highlighted item, so look at the screen before you tap.';

  @override
  String get quickSyncLocal => 'Only on this device (no center service)';

  @override
  String get quickSyncSynced => 'Synced with the center service';

  @override
  String quickSyncSyncedOn(String device) {
    return 'Synced with the center service on $device';
  }

  @override
  String get quickSyncWaiting => 'Can\'t reach the center service. Changes sync once it\'s back.';

  @override
  String get renameNameRule => 'Names are 1–64 characters, on one line';

  @override
  String get renameFailed => 'Didn\'t rename. Try again later.';

  @override
  String get renameUpgradeService => 'Update this device\'s rApp service first';

  @override
  String get renameNoCenter => 'Not connected to the center service';

  @override
  String get renameOldCenter => 'The center service is too old. Update it to rename.';

  @override
  String get renameReopen => 'Takes effect after you reopen the app';

  @override
  String get renameAction => 'Rename';

  @override
  String get renameNewName => 'New name';

  @override
  String renameIdChanged(String id) {
    return 'Another device had the same device ID, so this one now has a new ID: $id. Devices that added this one before need to add it again.';
  }

  @override
  String get renameGotIt => 'Got it';

  @override
  String get dataCantOpenFolder => 'Can\'t open the folder';

  @override
  String get dataNewLocation => 'New location';

  @override
  String get dataPathHint => 'Full path to the folder';

  @override
  String get dataOk => 'OK';

  @override
  String dataAdoptBody(String to, String from) {
    return '$to already has rApp data. It will be used as is, and nothing is copied from $from. The service restarts, so open sessions drop once.';
  }

  @override
  String dataCopyBody(String from, String to) {
    return 'Copies the data in $from to $to and leaves the original where it is. The service restarts, so open sessions drop once.';
  }

  @override
  String get dataMoveTitle => 'Move the data folder?';

  @override
  String get dataMoveConfirm => 'Move';

  @override
  String get dataEnvSet => 'Location set by the RAPP_HOME environment variable';

  @override
  String get dataChangeLocation => 'Change location…';

  @override
  String get dataBackToDefault => 'Back to default';

  @override
  String get dataTitle => 'Data folder';

  @override
  String get dataLocation => 'Location';

  @override
  String get dataOpen => 'Open data folder';

  @override
  String get iosLocalName => 'Name';

  @override
  String get iosLocalDataUsage => 'Data used';

  @override
  String get iosLocalCounting => 'Counting…';

  @override
  String get iosLocalVersion => 'Version';

  @override
  String get iosLocalKeepAwake => 'Keep screen on';

  @override
  String get iosLocalKeepAwakeNote => 'The screen stays on while a session is open';

  @override
  String get iosLocalChangeAccess => 'Change access';

  @override
  String get iosLocalSetUpAccess => 'Set up access';

  @override
  String get localTitle => 'This device';

  @override
  String get localShow => 'Show';

  @override
  String get localHide => 'Hide';

  @override
  String get localNotSet => 'Not set';

  @override
  String get localRelayAddress => 'Relay address';

  @override
  String get localSave => 'Save';

  @override
  String get localMultiAccount => 'Several accounts are logged in on this Mac at once. Anyone who knows the rApp device password can work a background account remotely, without its login password. Give each account its own device password.';

  @override
  String get localBadInstallerUrl => 'Invalid installer link';

  @override
  String get localCantOpenBrowser => 'Can\'t open the browser';

  @override
  String get localCheckFileVault => 'FileVault is on: after a restart, the disk must be unlocked on this Mac first, so remote connections won\'t work';

  @override
  String get localCheckDaemon => 'The background service isn\'t running: turn on rApp in System Settings → General → Login Items';

  @override
  String get localCheckData => 'The data location can\'t be read at startup: this Mac can\'t be reached until someone logs in';

  @override
  String get localCheckAutoRestart => 'Won\'t start up by itself after a power failure: turn it on in System Settings → Energy';

  @override
  String get localCopiedConnect => 'Connect string copied. It works like a password: send it only to yourself.';

  @override
  String get localAwake => 'Stay awake while a terminal is working';

  @override
  String get localAwakeNote => 'While a terminal is working or waiting for you, this computer won\'t go to sleep by itself. Closing the lid or a low battery still puts it to sleep.';

  @override
  String localAwakeHeld(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count terminals are working, so this computer stays awake',
      one: '1 terminal is working, so this computer stays awake',
    );
    return '$_temp0';
  }

  @override
  String get localAwakeHeldIdle => 'The terminals just went idle. This computer can sleep again in about 2 minutes';

  @override
  String get localAwakeFailing => 'Couldn\'t keep this computer awake. It may go to sleep as usual.';

  @override
  String get localAutoLock => 'Lock the screen when all remote apps close';

  @override
  String get localNoLockOn => '“Don\'t lock” is on, so the screen won\'t lock for now';

  @override
  String get localAutoLockNoteMac => 'Once locked, B needs this Mac\'s login password to open the app.';

  @override
  String get localAutoLockNotePc => 'Once locked, B needs this computer\'s login password to open the app.';

  @override
  String get localNoServiceBinary => 'Can\'t find rapp-service';

  @override
  String localDone(String action) {
    return 'Done: $action';
  }

  @override
  String get localCopiedId => 'ID copied';

  @override
  String get localCopiedPassword => 'Password copied';

  @override
  String get localCopiedKey => 'Key copied';

  @override
  String get localShowQr => 'Show QR code';

  @override
  String get localCopyId => 'Copy ID';

  @override
  String get localNoIdYet => '(none yet)';

  @override
  String localLanAddresses(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count LAN addresses',
      one: '1 LAN address',
    );
    return '$_temp0';
  }

  @override
  String get localPassword => 'Password';

  @override
  String get localHidePassword => 'Hide password';

  @override
  String get localShowPassword => 'Show password';

  @override
  String get localCopyPassword => 'Copy password';

  @override
  String get localChangePassword => 'Change password';

  @override
  String get localCopyConnect => 'Copy connect string';

  @override
  String get localName => 'Name';

  @override
  String get localNewPassword => 'New password';

  @override
  String get localPasswordNote => 'Once changed, every device connected to this computer is disconnected and needs the new password to connect again.';

  @override
  String get localSaved => 'Saved';

  @override
  String get localPasswordSavedAnyway => 'The new password is in effect, but the list of logged-in devices wasn\'t cleared';

  @override
  String get localRelayConnected => 'Connected';

  @override
  String get localRelayConnecting => 'Connecting';

  @override
  String localRelayConnectingWhy(String reason) {
    return 'Connecting: $reason';
  }

  @override
  String localRelayError(String reason) {
    return 'Error: $reason';
  }

  @override
  String get localRelay => 'Relay';

  @override
  String get localChangeRelay => 'Change relay';

  @override
  String get localStatus => 'Status';

  @override
  String get localKeyChanged => 'Security change: the relay\'s key changed';

  @override
  String get localNewKeyBad => 'Error: the new key is wrong';

  @override
  String get localKeyChangedNote => 'This device is disconnected from the relay. Ask whoever runs the relay for the new key, then enter it.';

  @override
  String get localEnterNewKey => 'Enter new key';

  @override
  String get localPaste => 'Paste';

  @override
  String get localCopyKey => 'Copy key';

  @override
  String get localStart => 'Start';

  @override
  String get localStop => 'Stop';

  @override
  String get localRestart => 'Restart';

  @override
  String get localService => 'Service';

  @override
  String localServiceDown(String reason) {
    return 'Not running ($reason)';
  }

  @override
  String get localServiceUp => 'Running';

  @override
  String get localPairedUnreadable => 'Can\'t read the list of logged-in devices. For now, the key alone lets devices in.';

  @override
  String get localPermissions => 'Permissions';

  @override
  String get localDesktop => 'Desktop';

  @override
  String get localDesktopReady => 'Other devices can connect';

  @override
  String get localNoDesktop => 'No desktop to share found';

  @override
  String get localResident => 'Runs as';

  @override
  String get localResidentSystem => 'With system service';

  @override
  String get localResidentUser => 'Just for me';

  @override
  String get localDisplay => 'Display';

  @override
  String get localDisplayOn => 'Display connected';

  @override
  String get localNoDisplay => 'No display found';

  @override
  String localPermissionMarks(String screen, String access) {
    return 'Screen Recording $screen   Accessibility $access';
  }

  @override
  String get localSessions => 'Sessions';

  @override
  String localSessionsOpen(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count in use',
      one: '1 in use',
    );
    return '$_temp0';
  }

  @override
  String get localCapsUnknown => 'Start or update the background service to see what this device can share.';

  @override
  String get localCapsDesktopTerminal => 'This device can share its desktop, ports and text terminals. Sharing a single app isn\'t supported yet.';

  @override
  String get localCapsDesktop => 'This device can share its desktop and ports. Sharing a single app isn\'t supported yet.';

  @override
  String get localCapsTerminal => 'This device can share ports and text terminals. This service doesn\'t offer desktop sharing.';

  @override
  String get localCapsPorts => 'This device can share ports. This service doesn\'t offer desktop sharing.';

  @override
  String get trustNote => 'Kinds you open only apply to this device\'s Host; other terminals still ask you. 4 kinds always ask and can\'t be opened: changes you can\'t undo, spending money, acting in your name, and changing security settings themselves.';

  @override
  String trustAppLabel(String device, String app) {
    return 'Let Host use $app on $device';
  }

  @override
  String get trustThisDevice => 'This device';

  @override
  String get trustTitle => 'Auto-approve';

  @override
  String get trustNoDevices => 'No devices yet';

  @override
  String trustFailed(String error) {
    return 'Didn\'t work: $error';
  }

  @override
  String get trustRegretNoClose => 'What already went through stays. This only resets the count for this kind of command.';

  @override
  String trustRegretReadOnly(String kind) {
    return 'This turns off $kind; those commands go back to asking you';
  }

  @override
  String trustRegretReadOnlyMore(String kind, String others) {
    return 'This turns off $kind; those commands go back to asking you. Also revokes $others';
  }

  @override
  String trustRegretOthers(String others) {
    return 'Revoke $others and reset the count?';
  }

  @override
  String get trustConfirm => 'OK';

  @override
  String trustOneCommand(String command) {
    return 'This command: $command';
  }

  @override
  String trustPageTitle(String device) {
    return 'Auto-approve · $device';
  }

  @override
  String get trustLoading => 'Loading…';

  @override
  String get trustTooOld => 'This device\'s rApp is too old for auto-approve';

  @override
  String trustCantRead(String error) {
    return 'Couldn\'t read: $error';
  }

  @override
  String get trustBuiltinHeading => 'The 4 built-in kinds';

  @override
  String get trustOpenHeading => 'Opened';

  @override
  String get trustNoOthers => 'Nothing else';

  @override
  String get trustDefaultOpen => 'Open by default in rApp';

  @override
  String get trustRevoke => 'Revoke';

  @override
  String get trustRecentHeading => 'Recent';

  @override
  String get trustNoRecent => 'Nothing in the last 7 days';

  @override
  String get trustProposalsHeading => 'You could hand these to Host';

  @override
  String trustProposalCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'You allowed this $count times and never denied it',
      one: 'You allowed this once and never denied it',
    );
    return '$_temp0';
  }

  @override
  String get trustNotNeeded => 'No thanks';

  @override
  String get trustHandToHost => 'Hand to Host';

  @override
  String trustWhen(int month, int day, String time) {
    return '$month/$day $time';
  }

  @override
  String get trustDecisionOpen => 'Open, done without asking';

  @override
  String get trustDecisionAllowedOnce => 'Allowed once';

  @override
  String get trustDecisionDenied => 'Denied';

  @override
  String get trustDecisionVoid => 'Void';

  @override
  String get trustDecisionExpired => 'Expired';

  @override
  String get trustDecisionRefused => 'Didn\'t let the terminal answer';

  @override
  String get trustDecisionAnswered => 'A person answered the prompt';

  @override
  String get trustDecisionOpened => 'Opened';

  @override
  String get trustDecisionClosed => 'Revoked';

  @override
  String get trustWhoYou => 'You';

  @override
  String get trustWhoTerminal => 'A terminal';

  @override
  String get trustAlwaysAsk => 'Always asks';

  @override
  String get trustUnknownCommand => 'Unrecognized command';

  @override
  String get trustListSeparator => ', ';

  @override
  String trustYouSaid(String said) {
    return 'You said: $said';
  }

  @override
  String get trustRegretted => 'Marked: shouldn\'t have allowed';

  @override
  String get trustRegret => 'Shouldn\'t have allowed this';

  @override
  String get trustOpenThisKind => 'Open this kind';

  @override
  String trustOpenKind(String kind) {
    return 'Open $kind';
  }

  @override
  String get trustOpenThisOne => 'Open this one';

  @override
  String get syncBlockPrefs => 'Settings';

  @override
  String get syncBlockInputs => 'Input history';

  @override
  String get syncBlockPins => 'Pinned text';

  @override
  String get syncBlockRules => 'Status rules';

  @override
  String get syncBlockState => 'State';

  @override
  String get syncBlockDevices => 'Device names';

  @override
  String get syncBlockGather => 'Project data';

  @override
  String get syncBlockWho => 'Directory';

  @override
  String get syncSynced => 'Synced';

  @override
  String get syncPending => 'Changes not sent yet';

  @override
  String syncPendingFor(int minutes) {
    return 'Changes not sent yet ($minutes min)';
  }

  @override
  String get syncLocal => 'Only on this device';

  @override
  String get syncOld => 'Only on this device (center service too old)';

  @override
  String get syncWaiting => 'Can\'t reach the center service; syncs once connected';

  @override
  String get syncQuickItems => 'Phrases, commands, stars, keyboard layouts';

  @override
  String get syncTitle => 'Sync';

  @override
  String get syncViaCenter => 'Devices sync their data through the center service';

  @override
  String syncUsingCenter(String device) {
    return 'Using the center service on $device';
  }

  @override
  String syncOtherCenter(String device) {
    return '$device also runs a center service. Devices may connect to different ones, and settings won\'t match';
  }

  @override
  String get syncTurnItOff => 'Turn it off';

  @override
  String syncCenterSize(String size) {
    return 'The center service holds $size';
  }

  @override
  String syncCenterSizeOver(String size) {
    return 'The center service holds $size. That\'s a lot; you could clean it up';
  }

  @override
  String get syncCleanup => 'Clean up…';

  @override
  String get syncRulesHistory => 'Status rule history…';

  @override
  String syncDropInputsConfirm(String month) {
    return 'Delete input history before $month? It\'s deleted on every device and can\'t be recovered.';
  }

  @override
  String get syncDelete => 'Delete';

  @override
  String get syncDropFailed => 'Didn\'t delete. Try again later';

  @override
  String syncDroppedEntries(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Deleted $count entries',
      one: 'Deleted 1 entry',
    );
    return '$_temp0';
  }

  @override
  String get syncCleanupTitle => 'Clean up center service data';

  @override
  String syncBlockSize(String name, String size) {
    return '$name: $size';
  }

  @override
  String get syncInputsHint => 'Pick a month to delete all input history before it.';

  @override
  String get syncLoading => 'Loading…';

  @override
  String get syncNoInputs => 'No input history on the center service';

  @override
  String syncMonthLine(String month, int count, String size) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count entries',
      one: '1 entry',
    );
    return '$month: $_temp0, $size';
  }

  @override
  String syncDropBeforeMonth(String month) {
    return 'Delete before $month';
  }

  @override
  String get syncPinsHint => 'Unpin it in the clipboard and it\'s deleted on every device.';

  @override
  String get syncOldRules => 'Old status rule versions';

  @override
  String get syncOpenRulesHistory => 'Open status rule history…';

  @override
  String get syncVersionDeleted => '(This version is a deletion)';

  @override
  String get syncVersionUnreadable => 'Can\'t read this version';

  @override
  String get syncRestored => 'Restored this version';

  @override
  String get syncRestoreFailed => 'Didn\'t restore';

  @override
  String get syncRestore => 'Restore this version';

  @override
  String syncDropVersionsConfirm(String when) {
    return 'Delete old versions before $when? The one in use stays.';
  }

  @override
  String get syncDropVersionsFailed => 'Didn\'t delete';

  @override
  String syncDroppedVersions(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: 'Deleted $count old versions',
      one: 'Deleted 1 old version',
    );
    return '$_temp0';
  }

  @override
  String get syncRulesHistoryTitle => 'Status rule history';

  @override
  String get syncHistoryNeedsCenter => 'Connect to a center service that keeps history to see this';

  @override
  String get syncNoRules => 'You have no status rules yet';

  @override
  String get syncAllRules => 'All rules';

  @override
  String get syncVersionInUse => ' (in use)';

  @override
  String get syncVersionDeletedMark => ' (deleted)';

  @override
  String get syncDropBeforeTooltip => 'Delete old versions before this one';

  @override
  String get permRestart => 'Restart';

  @override
  String get permOpenSettings => 'Open System Settings';

  @override
  String get permResetRecords => 'Still ✗ after turning it on in Settings? Reset the records';

  @override
  String get permAccessibilityManual => 'Remove the old Accessibility record in System Settings: select rApp, click “−”, then add it again.';

  @override
  String permAutoCheck(String button) {
    return 'This turns ✓ by itself once allowed. If it doesn\'t, click “$button”.';
  }

  @override
  String get permGuideTitle => 'Let another computer use the apps on this one';

  @override
  String get permServiceNotRunning => 'Service isn\'t running';

  @override
  String get permRestartService => 'Restart service';

  @override
  String get permLater => 'Later';

  @override
  String get permDone => 'Done';

  @override
  String stateConnected(String url) {
    return 'Connected to $url';
  }

  @override
  String get stateUnreachable => 'Can\'t connect';

  @override
  String get stateNone => 'No center service found';

  @override
  String get stateOff => 'Off';

  @override
  String get stateConnecting => 'Connecting…';

  @override
  String get stateShareLink => 'Share link';

  @override
  String get stateShareForever => 'Never expires by default';

  @override
  String stateShareDays(int days) {
    String _temp0 = intl.Intl.pluralLogic(
      days,
      locale: localeName,
      other: 'Expires in $days days by default',
      one: 'Expires in 1 day by default',
    );
    return '$_temp0';
  }

  @override
  String get stateShareNotSet => 'Not set up yet';

  @override
  String get stateTitle => 'Center service';

  @override
  String get stateAuto => 'Automatic';

  @override
  String get stateModeOff => 'Off';

  @override
  String get stateManual => 'Enter address';

  @override
  String get accessLogTitle => 'Access log';

  @override
  String get accessLogRefresh => 'Refresh';

  @override
  String accessLogReadFailed(String error) {
    return 'Couldn\'t read: $error';
  }

  @override
  String get accessLogLoading => 'Loading…';

  @override
  String get accessLogEmpty => '(Nothing yet)';

  @override
  String get accessLogMore => 'More';

  @override
  String get accessLogOpenFolder => 'Open log folder';

  @override
  String get appLockTitle => 'App lock';

  @override
  String get appLockAskFirst => 'Ask for the password when rApp opens';

  @override
  String appLockWhose(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': 'Whose device is this',
        'other': 'Whose computer is this',
      },
    );
    return '$_temp0';
  }

  @override
  String get appLockMine => 'Mine';

  @override
  String appLockNotMine(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': 'This isn\'t my device',
        'other': 'This isn\'t my computer',
      },
    );
    return '$_temp0';
  }

  @override
  String appLockQuick(String method) {
    String _temp0 = intl.Intl.selectLogic(
      method,
      {
        'face': 'Unlock with face',
        'other': 'Unlock with fingerprint',
      },
    );
    return '$_temp0';
  }

  @override
  String appLockPublicNote(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': 'Others can\'t connect in. Erased once you\'re away over 1 minute.',
        'other': 'Others can\'t connect in. Erased when you close the window.',
      },
    );
    return '$_temp0';
  }

  @override
  String get appLockChangePin => 'Change password';

  @override
  String get appLockWipeQuit => 'Erase and quit';

  @override
  String get appLockWipeAsk => 'Erase and quit?';

  @override
  String appLockWipeBody(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': 'This deletes rApp\'s data on this device, then quits.',
        'other': 'This deletes rApp\'s data on this computer, then quits.',
      },
    );
    return '$_temp0';
  }

  @override
  String appLockWipeFailed(String why) {
    return 'Couldn\'t erase: $why';
  }

  @override
  String get appLockNewPin => 'New password (4 to 20 characters)';

  @override
  String get appLockWrong => 'Wrong password. Try again.';

  @override
  String appLockWait(int seconds) {
    String _temp0 = intl.Intl.pluralLogic(
      seconds,
      locale: localeName,
      other: '$seconds seconds',
      one: '1 second',
    );
    return 'Too many wrong tries. Try again in $_temp0.';
  }

  @override
  String get appLockEnterPin => 'Enter password';

  @override
  String get appLockAgain => 'Enter it again';

  @override
  String get appLockMismatch => 'They don\'t match. Enter it again.';

  @override
  String appLockNotSet(String error) {
    return 'Couldn\'t turn it on: $error';
  }

  @override
  String get appLockEnterCurrent => 'Enter your current password';

  @override
  String get appLockChanged => 'Password changed';

  @override
  String get appLockCurrentWrong => 'Current password is wrong. Nothing changed.';

  @override
  String get lockFirstRunSetPin => 'Set a password (4 to 20 characters)';

  @override
  String get lockFirstRunPreparing => 'This device is still getting ready. Try again in a few seconds.';

  @override
  String get lockFirstRunMismatch => 'They don\'t match. Set it again.';

  @override
  String get lockFirstRunOk => 'OK';

  @override
  String lockFirstRunQuickAsk(String method) {
    String _temp0 = intl.Intl.selectLogic(
      method,
      {
        'face': 'Unlock with face from now on?',
        'other': 'Unlock with fingerprint from now on?',
      },
    );
    return '$_temp0';
  }

  @override
  String get lockFirstRunNo => 'No';

  @override
  String lockFirstRunWhose(String kind) {
    String _temp0 = intl.Intl.selectLogic(
      kind,
      {
        'device': 'Whose device is this?',
        'other': 'Whose computer is this?',
      },
    );
    return '$_temp0';
  }

  @override
  String get lockFirstRunLater => 'Later';

  @override
  String get lockScreenHubStuck => 'Can\'t reach rApp\'s background service. Quit and open it again.';

  @override
  String get lockScreenUnlockReason => 'Unlock rApp';

  @override
  String get lockScreenWiping => 'Erasing…';

  @override
  String get lockScreenWipeData => 'Erase this device\'s data';

  @override
  String get lockScreenQuit => 'Quit';

  @override
  String get lockScreenBroken => 'The lock\'s record can\'t be read';

  @override
  String lockScreenWaitMinutes(int minutes) {
    String _temp0 = intl.Intl.pluralLogic(
      minutes,
      locale: localeName,
      other: '$minutes minutes',
      one: '1 minute',
    );
    return 'Too many wrong tries. You can try again in under $_temp0.';
  }

  @override
  String get lockScreenForgot => 'Forgot password';

  @override
  String get wipeForgotBody => 'This deletes rApp\'s data on this device: the devices you added, access keys, saved passwords, and files sent and received. Your other files stay. It can\'t delete what\'s already been copied off. If you think something leaked, change the remote computer\'s password.';

  @override
  String get wipeNoReason => 'No reason was recorded';

  @override
  String wipeLastLeft(String items) {
    return 'The last erase didn\'t finish: $items';
  }

  @override
  String get wipeJoin => '; ';

  @override
  String get wipeNoCli => 'Can\'t find the rapp command, so can\'t erase';

  @override
  String get wipeYes => 'Erase';

  @override
  String get keypadDelete => 'Delete';

  @override
  String get keypadDone => 'Done';

  @override
  String idleNotice(int secs) {
    String _temp0 = intl.Intl.pluralLogic(
      secs,
      locale: localeName,
      other: '$secs seconds',
      one: '1 second',
    );
    return 'Locking in $_temp0. Move to keep it open.';
  }

  @override
  String get licensesTitle => 'Open source licenses';

  @override
  String get licensesThanks => 'rApp is built on these open source projects. Thanks to their authors.';

  @override
  String licensesLine(String use, String license) {
    return '$use. $license license';
  }

  @override
  String get licensesFullTexts => 'Full license texts';

  @override
  String get licensesNameSherpaOnnx => 'sherpa-onnx (k2-fsa)';

  @override
  String get licensesNameOnnxRuntime => 'ONNX Runtime (Microsoft)';

  @override
  String get licensesNameOrt => 'ort (pyke)';

  @override
  String get licensesNameRimeIce => 'rime-ice';

  @override
  String get licensesNameMarkdown => 'markdown (Dart)';

  @override
  String get licensesNameConpty => 'ConPTY (Microsoft)';

  @override
  String get licensesNameWebview2 => 'WebView2 SDK (Microsoft)';

  @override
  String get licensesNameNet => 'Tokio, Quinn, rustls';

  @override
  String get licensesNameP2l => 'PSD2Live web player';

  @override
  String get licensesNerdLicense => 'MIT (icons have their own licenses)';

  @override
  String get licensesUseXAsr => 'Offline speech recognition models for Chinese and English. They aren\'t in the installer: they download from GitHub or ModelScope only after you tap Download';

  @override
  String get licensesUseSherpaOnnx => 'Provides the converted X-ASR models for download; the recognition decoding follows it';

  @override
  String get licensesUseOnnxRuntime => 'Runs the speech models on this device';

  @override
  String get licensesUseOrt => 'Rust bindings and prebuilt libraries for ONNX Runtime';

  @override
  String get licensesUseVoicekey => 'Android\'s recording and recognition interface, adapted from it';

  @override
  String get licensesUseLibrime => 'Engine of the built-in input method';

  @override
  String get licensesUseRimeIce => 'Dictionary and schema of the built-in input method';

  @override
  String get licensesUseMarkdown => 'Parses fetched Markdown documents';

  @override
  String get licensesUseGascity => 'Detecting and scanning what terminal programs are doing, ported from it';

  @override
  String get licensesUseZellij => 'Parsing terminal programs\' status reports, ported from it';

  @override
  String get licensesUseConpty => 'Runtime for Windows text terminals';

  @override
  String get licensesUseWebview2 => 'Shows the project canvas on Windows';

  @override
  String get licensesUseWebkitgtk => 'Shows the project canvas on Linux, using the system\'s own copy';

  @override
  String get licensesUseJetbrainsMono => 'Font for terminals and monospaced text';

  @override
  String get licensesUseNerdFonts => 'Icons and Powerline symbols in terminals';

  @override
  String get licensesUseNet => 'Network connections';

  @override
  String get licensesUseRoundtable => 'The Round table knights page on iPhone and iPad';

  @override
  String get licensesUseP2l => 'Makes the characters at Round table knights move';

  @override
  String get licensesUseFlutter => 'User interface';

  @override
  String firewallAllowTitle(String port) {
    return 'Allow UDP $port';
  }

  @override
  String get firewallUfwHelp => 'With UFW, run this command in a terminal on this device to allow only that device. With another firewall, add a matching inbound UDP rule.';

  @override
  String get firewallPeerLabel => 'IP of the device to allow';

  @override
  String get firewallPeerEmpty => 'Enter the other device\'s IPv4 or IPv6 address to see the command.';

  @override
  String get firewallAfter => 'After changing the rule, have the other device try connecting again. Old block records stay for a while; no block record doesn\'t mean the network is clear.';

  @override
  String get firewallCopyCommand => 'Copy command';

  @override
  String get firewallCopied => 'Allow command copied';

  @override
  String firewallBlocked(String peers, String port) {
    return 'In the last 10 minutes UFW blocked UDP $port requests from $peers. Make sure these devices are allowed, then try connecting again.';
  }

  @override
  String get firewallPeerJoin => ', ';

  @override
  String firewallUfwOn(String port) {
    return 'UFW is on. Make sure other devices may reach UDP $port on this device; the service running doesn\'t mean the port is open.';
  }

  @override
  String firewallLan(String port) {
    return 'Direct LAN connections use UDP $port. If other devices time out, check that this device\'s firewall allows this port.';
  }

  @override
  String get firewallNoRecord => 'No recent UFW block records. That doesn\'t mean the port is open.';

  @override
  String get firewallUnchecked => 'Block records not checked yet. With your permission, the system log can be checked.';

  @override
  String get firewallChecking => 'Checking…';

  @override
  String get firewallCheck => 'Check block records (asks permission)';

  @override
  String get firewallHowTo => 'How to allow';

  @override
  String get firewallCheckNote => 'The check only reads recent UFW logs. It may ask for an admin password and never changes firewall rules.';

  @override
  String get linuxUpdateNoCheck => 'Can\'t check for updates right now. You can open the releases page.';

  @override
  String get linuxUpdateNoBrowser => 'Can\'t open the browser';

  @override
  String linuxUpdateCurrent(String version) {
    return 'Current $version · Omarchy / Linux';
  }

  @override
  String get linuxUpdateChecking => 'Checking';

  @override
  String linuxUpdateNoAsset(String version) {
    return '$version has no Linux package yet';
  }

  @override
  String linuxUpdateOlder(String version) {
    return 'The released Linux version $version is older than this one. No need to downgrade.';
  }

  @override
  String linuxUpdateLatest(String version) {
    return 'Already on the latest Linux release $version';
  }

  @override
  String linuxUpdateBehind(String version, String newest) {
    return 'The Linux package stops at $version. The latest release, $newest, has no Linux package yet';
  }

  @override
  String linuxUpdateNewer(String version) {
    return 'Latest Linux release $version · install the package with your system package manager';
  }

  @override
  String get linuxUpdatePage => 'Releases page';

  @override
  String get linuxUpdatePackage => 'Download Linux package';

  @override
  String get linuxUpdatePortable => 'Download portable Linux build';

  @override
  String get updateTitle => 'Updates';

  @override
  String get updateCheck => 'Check for updates';

  @override
  String get updateApply => 'Update now';

  @override
  String get updateApplyAnyway => 'Install anyway';

  @override
  String get updateDismiss => 'Skip this version';

  @override
  String get updateOpenPage => 'Open installer';

  @override
  String get updateReinstall => 'Download installer';

  @override
  String get updateAuto => 'Update automatically';

  @override
  String get updateRollback => 'Go back to the previous version';

  @override
  String get androidUpdateUpdate => 'Update';

  @override
  String get androidUpdateOpenSettings => 'Open settings';

  @override
  String get androidUpdateInstall => 'Install';

  @override
  String get androidUpdateRetry => 'Retry';

  @override
  String get shareTitle => 'Share link';

  @override
  String get shareBadBase => 'Use an address that starts with https://';

  @override
  String get shareNoKey => 'Enter the key';

  @override
  String shareNotSaved(String error) {
    return 'Couldn\'t save: $error';
  }

  @override
  String get shareBase => 'Service address';

  @override
  String get shareKey => 'Key';

  @override
  String get shareExpiry => 'Default expiry';

  @override
  String get shareSave => 'Save';

  @override
  String get rimeFolderHintAndroid => 'Put a Rime folder in Android/data/com.rapphub.rapp/files/Rime to choose it';

  @override
  String get rimeFolderHintIos => 'Put a Rime folder in Files → rApp → Rime to choose it';

  @override
  String get rimeDeploying => 'Deploying…';

  @override
  String get rimeReady => 'Ready';

  @override
  String rimeError(String message) {
    return 'Error: $message';
  }

  @override
  String get rimeBundled => 'Built-in rime-ice';

  @override
  String get rimeMine => 'My folder';

  @override
  String get rimeRedeploy => 'Redeploy';

  @override
  String get pushPage => 'Notifications';

  @override
  String get pushSwitchIos => 'Push notifications';

  @override
  String get pushSwitchAndroid => 'Background alerts';

  @override
  String get pushNoteIos => 'When something needs you, your phone shows “Something needs you”, even when rApp is closed. Only the count is sent: no commands, session names or computer names.';

  @override
  String get pushNoteAndroid => 'When something needs you, your phone shows “Something needs you”, even when rApp is in the background. rApp keeps running for this, so it uses more battery.';

  @override
  String get pushWorking => 'Turning on…';

  @override
  String get pushDenied => 'Notifications are off for rApp. Turn them on in Settings.';

  @override
  String get pushNoEntitlement => 'This version can\'t receive push yet.';

  @override
  String get pushNotSetUp => 'Push service isn\'t set up yet.';

  @override
  String get pushFailed => 'Couldn\'t turn it on. Try again later.';

  @override
  String get pushQuiet => 'Quiet hours';

  @override
  String pushQuietNote(String from, String to) {
    return 'No notifications from $from to $to.';
  }

  @override
  String get pushQuietFrom => 'Start';

  @override
  String get pushQuietTo => 'End';

  @override
  String get pushVendor => 'Allow background running';

  @override
  String get pushVendorNote => 'Some phones close apps in the background. Let rApp start on its own and run in the background, and don\'t limit its battery.';

  @override
  String get pushVendorNone => 'Couldn\'t open the settings. Find rApp under Apps in Settings.';

  @override
  String get pushTitle => 'rApp';

  @override
  String pushNeeds(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n things need you',
      one: 'Something needs you',
    );
    return '$_temp0';
  }

  @override
  String pushWatching(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'rApp is watching $n computers',
      one: 'rApp is watching 1 computer',
      zero: 'rApp is watching for things that need you',
    );
    return '$_temp0';
  }

  @override
  String get pushChannelNeeds => 'Something needs you';

  @override
  String get pushChannelWatch => 'Background alerts';

  @override
  String get pushChannelSec => 'Security check';

  @override
  String get trustApproveHeading => 'Approvals you allowed';

  @override
  String get trustApproveNote => 'AI tools get these kinds of requests allowed without asking you. Dangerous commands are still asked every time.';

  @override
  String trustApproveSession(String term) {
    return 'This session · $term';
  }

  @override
  String trustApproveProject(String project) {
    return 'This project · $project';
  }

  @override
  String get trustDecisionAllowedSession => 'allowed for the session';

  @override
  String get trustDecisionAllowedProject => 'allowed in the project';

  @override
  String get trustDecisionAllowedByRule => 'allowed by your approval';

  @override
  String get trustWhoRule => 'Approval';

  @override
  String get secTitle => 'Security check';

  @override
  String get secScheduled => 'Scheduled check';

  @override
  String get secPhoneNote => 'Scheduled check is turned on from a computer';

  @override
  String get secCheckNow => 'Check now';

  @override
  String get secChecking => 'Checking…';

  @override
  String secWhoChecks(String name) {
    return '$name is checking now';
  }

  @override
  String get secNobody => 'No device is checking';

  @override
  String secBoth(String names) {
    return '$names are all checking. Turn one off';
  }

  @override
  String get secAnd => ' and ';

  @override
  String secTakeAsk(String name) {
    return '$name is checking now. Switch to this device?';
  }

  @override
  String get secTake => 'Switch here';

  @override
  String secNotHere(String name) {
    return 'This device isn\'t checking. Check on $name';
  }

  @override
  String get secNotHereNobody => 'No device is checking. Turn on Scheduled check on a computer';

  @override
  String get secBusy => 'A check is already running. Try again in a moment';

  @override
  String secFailed(String why) {
    return 'Couldn\'t do it: $why';
  }

  @override
  String secCantRead(String why) {
    return 'Couldn\'t read it: $why';
  }

  @override
  String get secLoading => 'Loading…';

  @override
  String secDaily(int high, int medium, int low) {
    return 'Security check: yesterday $high high, $medium medium, $low low';
  }

  @override
  String secDailyLearning(int high, int medium, int low) {
    return 'Security check: yesterday $high high, $medium medium, $low low. Still getting to know your devices';
  }

  @override
  String get secCoverage => 'Not fully checked';

  @override
  String get secNone => 'Nothing found';

  @override
  String get secHistory => 'History';

  @override
  String get secMarkedNormal => 'Marked normal';

  @override
  String secUntil(String date) {
    return 'until $date';
  }

  @override
  String get secForGood => 'for good';

  @override
  String get secLevelHigh => 'High';

  @override
  String get secLevelMedium => 'Medium';

  @override
  String get secLevelLow => 'Low';

  @override
  String secHeading(String level) {
    return 'Security check · $level';
  }

  @override
  String secLine(String label, String value) {
    return '$label: $value';
  }

  @override
  String get secWho => 'Who';

  @override
  String get secFrom => 'From';

  @override
  String get secTarget => 'Went for';

  @override
  String get secCount => 'How many';

  @override
  String get secEffect => 'What it caused';

  @override
  String get secFix => 'What to do';

  @override
  String get secNote => 'Note';

  @override
  String get secMine => 'your device';

  @override
  String get secNotMine => 'a device you don\'t know';

  @override
  String get secSeenBefore => 'seen before';

  @override
  String get secNeverSeen => 'never seen before';

  @override
  String secTargetId(String id) {
    return 'ID $id';
  }

  @override
  String secCountSpan(String span, int n) {
    return '$span, $n times';
  }

  @override
  String secLocks(int waves, int max) {
    return 'locked $waves times, the longest $max s';
  }

  @override
  String secLocksIp(int waves, int max) {
    return 'the same public IP was locked $waves times, the longest $max s';
  }

  @override
  String get secLocked => 'some connections were locked';

  @override
  String secHit(String names) {
    return '$names couldn\'t connect then';
  }

  @override
  String get secListSep => ', ';

  @override
  String secQuietUntil(String date) {
    return 'Quiet until $date. Still recorded';
  }

  @override
  String get secActOk => 'Normal';

  @override
  String get secActQuiet => 'Quiet 30 days';

  @override
  String get secActMine => 'I added it';

  @override
  String get secActRevoke => 'Revoke';

  @override
  String get secActLater => 'Later';

  @override
  String get secRevokeBody => 'This device has to be revoked on the relay. Give this command to the relay\'s admin:';

  @override
  String get secRevokeOnComputer => 'You can also revoke it in rApp on a computer: open this finding and tap Revoke';

  @override
  String secRevokeAsk(String name) {
    return 'Revoke $name?';
  }

  @override
  String get secRevokeAskBody => 'Once revoked, it has to be added again before it can connect. The relay disconnects it right away.';

  @override
  String get secRevokeYes => 'Revoke';

  @override
  String secRevokeDone(String name) {
    return '$name is revoked. It has to be added again to connect';
  }

  @override
  String secRevokeAlready(String name) {
    return '$name was already revoked';
  }

  @override
  String get secStateNew => 'New';

  @override
  String get secStateSeen => 'Seen';

  @override
  String get secStateNormal => 'Normal';

  @override
  String get secStateDone => 'Dealt with';

  @override
  String get devicesIdGone => 'This ID is gone';

  @override
  String get devicesIdGoneRemove => 'Remove';

  @override
  String get devicesIdGoneReadd => 'Add again';

  @override
  String secParen(String text, String note) {
    return '$text ($note)';
  }

  @override
  String secAlso(String a, String b) {
    return '$a, $b';
  }

  @override
  String get secHand => 'Hand to Host';

  @override
  String get secHandSent => 'Sent to Host';

  @override
  String get secNoHost => 'This computer has no Host. Switch to one that has';

  @override
  String secCrewOn(String name) {
    return 'Security crew: $name is on duty';
  }

  @override
  String secCrewMissed(String name) {
    return 'Security crew: $name is on duty, but didn\'t answer the last two times';
  }

  @override
  String pushSec(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Security check: $n things need you',
      one: 'Security check: 1 thing needs you',
    );
    return '$_temp0';
  }
}
