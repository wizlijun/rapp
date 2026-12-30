// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'ui_a_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class UiAL10nEn extends UiAL10n {
  UiAL10nEn([String locale = 'en']) : super(locale);

  @override
  String get firstRunConnectable => 'Let other devices connect to this computer';

  @override
  String get firstRunAddDevice => 'Add your other device';

  @override
  String get firstRunFirstTerm => 'Open your first terminal';

  @override
  String firstRunDone(int devices, int terms) {
    String _temp0 = intl.Intl.pluralLogic(
      devices,
      locale: localeName,
      other: '$devices devices',
      one: '1 device',
    );
    String _temp1 = intl.Intl.pluralLogic(
      terms,
      locale: localeName,
      other: '$terms terminals',
      one: '1 terminal',
    );
    return 'All set: $_temp0 connected, $_temp1 opened';
  }

  @override
  String get firstRunAway => 'Want to connect away from this Wi-Fi?';

  @override
  String get firstRunTermHow => 'On your phone, tap this computer’s “Terminals”, then “New”';

  @override
  String get firstRunOpenSettings => 'Open System Settings';

  @override
  String get firstRunGrantNote => 'This turns into ✓ once you allow it';

  @override
  String get firstRunScan => 'Scan this with rApp on your phone';

  @override
  String get firstRunScanNote => 'It works like a password. Don’t let anyone photograph it.';

  @override
  String get firstRunShowQr => 'Show QR code';

  @override
  String get firstRunCopy => 'Copy connect string';

  @override
  String get firstRunPasteNote => 'Is the other one a computer? Paste it in its “Add device”.';

  @override
  String get hostSettingsOld => 'This device’s rApp is too old. Update it to change this here.';

  @override
  String get hostSettingsNone => 'This device has no Host yet';

  @override
  String get hostSettingsSoulNote => 'The Host follows these, but not every single time.';

  @override
  String get hostSettingsTabProfile => 'Profile';

  @override
  String get hostSettingsTabSoul => 'Soul matrix';

  @override
  String get hostSettingsTabModels => 'Models';

  @override
  String get hostSettingsTabPatrol => 'Patrol';

  @override
  String get hostSettingsTabPost => 'Post';

  @override
  String get hostSettingsScopeHint => 'What this computer looks after. For example: work computer, runs XX Inc.’s projects and services';

  @override
  String get hostSettingsCronOld => 'This device’s rApp is too old. Update it to add scheduled tasks.';

  @override
  String get hostSettingsPictureUnreadable => 'Can’t read this picture';

  @override
  String get hostSettingsThisDevice => 'This device';

  @override
  String hostSettingsFileUnreadable(String error) {
    return 'Can’t read this file: $error';
  }

  @override
  String get hostSettingsNotPicture => 'This isn’t a picture that can be opened';

  @override
  String get hostSettingsOpening => 'Opening Host settings…';

  @override
  String get hostSettingsDeviceNotRead => 'Nothing from this device yet';

  @override
  String hostSettingsHostFileUnreadable(String error) {
    return 'Can’t read rapp-host.json: $error';
  }

  @override
  String hostSettingsSoulUnreadable(String error) {
    return 'Can’t read SOUL: $error';
  }

  @override
  String get hostSettingsHostFileHealing => 'The Host’s settings file isn’t written yet. A Host that’s on fills it in within a minute.';

  @override
  String get hostSettingsHostFileMissing => 'The Host folder has no rapp-host.json yet';

  @override
  String hostSettingsComponentNotSaved(String error) {
    return 'Couldn’t save the component settings: $error';
  }

  @override
  String hostSettingsNewDirNotReady(String step, String why) {
    return 'The new folder isn’t ready: $step $why';
  }

  @override
  String hostSettingsNewDirProfileNotSaved(String error) {
    return 'Couldn’t write the profile to the new folder: $error';
  }

  @override
  String get hostSettingsUnknownError => 'unknown error';

  @override
  String get hostSettingsComponentBusy => 'Couldn’t save the component settings: something else keeps changing them. Tap Save again.';

  @override
  String get hostSettingsPatrolOff => 'Patrol is off';

  @override
  String get hostSettingsRoundsUnknown => 'Last patrol — · next —';

  @override
  String hostSettingsRounds(int ago, int next) {
    String _temp0 = intl.Intl.pluralLogic(
      ago,
      locale: localeName,
      other: '$ago minutes',
      one: '1 minute',
    );
    String _temp1 = intl.Intl.pluralLogic(
      next,
      locale: localeName,
      other: '$next minutes',
      one: '1 minute',
    );
    return 'Last patrol $_temp0 ago · next in $_temp1';
  }

  @override
  String hostSettingsRoundsNextNow(int ago) {
    String _temp0 = intl.Intl.pluralLogic(
      ago,
      locale: localeName,
      other: '$ago minutes',
      one: '1 minute',
    );
    return 'Last patrol $_temp0 ago · next any moment';
  }

  @override
  String hostSettingsLeaveAsk(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n changes aren’t saved. Discard them?',
      one: '1 change isn’t saved. Discard it?',
    );
    return '$_temp0';
  }

  @override
  String get hostSettingsKeep => 'Keep';

  @override
  String get hostSettingsDiscard => 'Discard';

  @override
  String get hostSettingsCantRead => 'Can’t read the Host settings';

  @override
  String get hostSettingsSoulAverage => 'Group averages';

  @override
  String hostSettingsModelsUnreadable(String error) {
    return 'Can’t read the models: $error';
  }

  @override
  String get hostSettingsModelsDropBad => 'Delete unreadable lines';

  @override
  String get hostSettingsModelsConfirm => 'Confirm';

  @override
  String hostSettingsModelsErrorLine(int line, String text) {
    return 'Line $line: $text';
  }

  @override
  String hostSettingsModelsErrorLineWhy(int line, String text, String why) {
    return 'Line $line: $text ($why)';
  }

  @override
  String get hostSettingsAddOne => '＋ Add';

  @override
  String get hostSettingsUses => 'Which tier for which work';

  @override
  String get hostSettingsUsesHint => 'For example: strong for writing code';

  @override
  String get hostSettingsPatrolLoop => 'Patrol loop';

  @override
  String get hostSettingsFrequency => 'Patrol frequency';

  @override
  String hostSettingsEveryMinutes(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n minutes',
      one: '1 minute',
    );
    return '$_temp0';
  }

  @override
  String get hostSettingsPromptness => 'Report when stuck';

  @override
  String hostSettingsWaitRounds(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n rounds',
      one: '1 round',
    );
    return 'Wait $_temp0';
  }

  @override
  String get hostSettingsReports => 'Wake-ups and reports';

  @override
  String get hostSettingsReportBad => 'Trouble';

  @override
  String get hostSettingsReportBadDesc => 'Broken or stuck: wake the Host right away';

  @override
  String get hostSettingsReportRecovered => 'Recovered';

  @override
  String get hostSettingsReportRecoveredDesc => 'Say so when it’s fixed, too';

  @override
  String get hostSettingsReportStatus => 'STATUS';

  @override
  String get hostSettingsReportStatusDesc => 'A line each patrol';

  @override
  String get hostSettingsReportDecide => 'ASK answered';

  @override
  String hostSettingsReportDecideDesc(String file) {
    return 'You answered something in $file';
  }

  @override
  String get hostSettingsReportDaily => 'Daily report';

  @override
  String get hostSettingsReportDailyDesc => 'One report every day';

  @override
  String get hostSettingsSchedule => 'Scheduled tasks';

  @override
  String get hostSettingsAddLine => '＋ Add';

  @override
  String hostSettingsSayEvery(String minutes) {
    return 'Every $minutes min';
  }

  @override
  String hostSettingsSayText(String text) {
    return 'Message: $text';
  }

  @override
  String hostSettingsCronUnreadable(String error) {
    return 'Can’t read the scheduled tasks: $error';
  }

  @override
  String get hostSettingsCronNone => 'No scheduled tasks yet';

  @override
  String get hostSettingsCronApproved => 'Approved. It starts running on schedule within 30 seconds.';

  @override
  String hostSettingsCronStopFailed(String error) {
    return 'Couldn’t stop it: $error';
  }

  @override
  String get hostSettingsCronStopped => 'This task is stopped. The Host can’t turn it back on.';

  @override
  String get hostSettingsScope => 'Scope';

  @override
  String get hostSettingsScopeUnreadable => 'Can’t read CORE.md. Open the file to have a look.';

  @override
  String get hostSettingsNotSet => 'Not set';

  @override
  String get hostSettingsDir => 'Host folder';

  @override
  String get hostSettingsDirHint => 'Full path';

  @override
  String get hostSettingsTool => 'AI tool';

  @override
  String hostSettingsToolUnguarded(String tool) {
    return 'With $tool, the Host can read rApp\'s data on this computer, so approving cannot hold it back. To hold it back, use Claude Code with its sandbox on.';
  }

  @override
  String get hostSettingsStart => 'Start command';

  @override
  String get hostSettingsTermName => 'Terminal name';

  @override
  String get hostSettingsTermNameFollows => 'Follows the Host’s name in 「Profile」';

  @override
  String get hostSettingsPostNote => 'Changing the folder or AI tool reopens the Host’s terminal once';

  @override
  String get hostSettingsWatch => 'Watched files';

  @override
  String get hostSettingsWatchHint => 'Path relative to the Host folder';

  @override
  String get hostSettingsIdentity => 'Identity';

  @override
  String get hostSettingsNameAvatar => 'Name and avatar';

  @override
  String get hostSettingsName => 'Name';

  @override
  String get hostSettingsCall => 'Calls you';

  @override
  String get hostSettingsCallUnset => 'Not set (calls you owner)';

  @override
  String get hostSettingsSince => 'Joined';

  @override
  String get hostSettingsSinceTitle => 'Join date';

  @override
  String hostSettingsDateFormat(String today) {
    return 'Write the date like $today';
  }

  @override
  String get hostSettingsVersion => 'Version';

  @override
  String hostSettingsVersionSince(int n, String since) {
    return 'Version $n · since $since';
  }

  @override
  String get hostSettingsVersionUp => '＋ New version';

  @override
  String get hostSettingsWorkload => 'Workload';

  @override
  String get hostSettingsPeriodWork => 'Hours this period';

  @override
  String get hostSettingsPeriodFee => 'Cost this period';

  @override
  String get hostSettingsTotalWork => 'Total hours';

  @override
  String get hostSettingsToolSelfWritten => 'You wrote the start command yourself, so it stays as it is';

  @override
  String get hostSettingsRename => 'Rename';

  @override
  String get hostSettingsChangeAvatar => 'Change avatar';

  @override
  String get hostSettingsAvatarTooBig => 'The picture is too big. 512 KB at most.';

  @override
  String hostSettingsAvatarFailed(String why) {
    return 'Couldn’t change the avatar: $why';
  }

  @override
  String get hostSettingsCallHint => 'Leave it empty and it calls you owner';

  @override
  String get hostSettingsCallAll => 'Every Host calls me this';

  @override
  String get hostSettingsVersionNote => 'What changed in this version';

  @override
  String get hostSettingsVersionNoteHint => 'One line, can be empty';

  @override
  String get hostSettingsNoTool => 'No usable AI tool found on this device. Pick “Other…” to enter one yourself.';

  @override
  String get hostSettingsProgramHint => 'Program name, like gemini, qwen, kimi';

  @override
  String get hostSettingsOk => 'OK';

  @override
  String get hostSettingsNoComponents => 'Can’t read this device’s components';

  @override
  String get hostSettingsBack => 'Back';

  @override
  String hostSettingsChanges(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n changes',
      one: '1 change',
    );
    return '$_temp0';
  }

  @override
  String get hostSettingsRevert => 'Revert';

  @override
  String get hostSettingsWriting => 'Saving';

  @override
  String get hostSettingsWrite => 'Save';

  @override
  String get hostSettingsOnboard => 'Start work';

  @override
  String get hostSettingsRetry => 'Retry';

  @override
  String get hostSettingsBackToLast => 'Restore last';

  @override
  String get hostSettingsHowToFix => 'How to fix';

  @override
  String get hostSettingsRestart => 'Restart work…';

  @override
  String get hostSettingsOnboardNow => 'Start work now';

  @override
  String get hostSettingsReadOnly => 'The Host can’t change this page';

  @override
  String hostSettingsCronWaits(String note) {
    return '$note · waiting for your approval';
  }

  @override
  String get hostSettingsCronReject => 'Reject';

  @override
  String get hostSettingsCronApprove => 'Approve';

  @override
  String get hostSettingsModelsDefault => 'Default';

  @override
  String hostSettingsModelsAddAt(String vendor, String tier) {
    return 'Add a $vendor model to the $tier tier';
  }

  @override
  String hostSettingsModelsPickTitle(String maker, String tier) {
    return '$maker · $tier tier';
  }

  @override
  String hostSettingsModelsAddTo(String tier) {
    return 'Add to the $tier tier';
  }

  @override
  String get hostSettingsModelsAdd => 'Add a model';

  @override
  String get hostSettingsMore => 'More ▾';

  @override
  String get hostSettingsModelsMove => 'Move to another tier';

  @override
  String hostSettingsTier(String tier) {
    return '$tier tier';
  }

  @override
  String hostSettingsModelsDelete(String model) {
    return 'Delete $model';
  }

  @override
  String get hostSettingsOnDuty => '● On duty';

  @override
  String get hostSettingsOffDuty => '● Off duty';

  @override
  String hostSettingsCallChip(String call) {
    return 'Calls you $call';
  }

  @override
  String get hostSettingsCallChipOwner => 'Calls you owner';

  @override
  String hostSettingsVersionN(int n) {
    return 'Version $n';
  }

  @override
  String get hostSettingsUnitDays => 'days';

  @override
  String get hostSettingsVitalToday => 'Hours today';

  @override
  String get hostSettingsVitalFill => 'Usage';

  @override
  String get hostSettingsUnitTimes => '×';

  @override
  String get hostSettingsVitalAsk => 'ASK';

  @override
  String get hostSettingsUnitItems => 'items';

  @override
  String hostSettingsDaysOnDuty(String avg) {
    return '14 days on duty · average $avg';
  }

  @override
  String get computeTodayHead => 'Work / Busy';

  @override
  String get computeTodayTip => 'Work is every task\'s time added up. Busy is the real time some task was running. Work longer than busy means tasks ran side by side.';

  @override
  String computeTodayPaidEquiv(String real, String equiv) {
    return 'Paid $real · at API prices $equiv';
  }

  @override
  String get computeTodayBackfilling => 'Still counting, left out';

  @override
  String get computeTodayOfflineNotToday => 'Offline · not today\'s numbers, left out';

  @override
  String get computeTodayStale => 'Not updated for over 30 minutes, left out';

  @override
  String computeTodayOfflineAt(String time) {
    return 'Offline · numbers from $time';
  }

  @override
  String get computeTodayOtherZone => 'Different time zone there, recounted for today here';

  @override
  String computeTodayCountedElsewhere(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n tasks already counted on another device',
      one: '1 task already counted on another device',
    );
    return '$_temp0';
  }

  @override
  String get computeTodayNotTodayThere => 'Not today there, left out';

  @override
  String computeTodayDateThere(String date) {
    return 'It\'s $date there, left out';
  }

  @override
  String get computeTodayTheirDay => 'Counted by its own today';

  @override
  String get computeTodayCounting => 'Counting…';

  @override
  String get computeTodayNothingNew => 'No new numbers today';

  @override
  String computeTodayTasks(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n tasks',
      one: '1 task',
    );
    return '$_temp0';
  }

  @override
  String computeMenuTasks(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n tasks',
      one: '1 task',
    );
    return '$_temp0';
  }

  @override
  String computeMenuUpdated(String when) {
    return 'Updated $when';
  }

  @override
  String get computeMenuRefreshing => 'Refreshing…';

  @override
  String get computeMenuRefresh => 'Refresh';

  @override
  String computeMenuRefreshAt(String when) {
    return 'Refresh · last updated $when';
  }

  @override
  String computeMenuFailed(String names) {
    return 'Couldn\'t read: $names';
  }

  @override
  String get computeMenuListSep => ', ';

  @override
  String computeMenuSummed(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Total of $n devices added up; each task counted once',
      one: 'Total of 1 device; each task counted once',
    );
    return '$_temp0';
  }

  @override
  String aiUsageCardStale(String when) {
    return 'Last refreshed $when, out of date';
  }

  @override
  String get aiUsageCardSep => ', ';

  @override
  String aiUsageCardSemantics(String label) {
    return 'AI usage, $label';
  }

  @override
  String get aiUsageCardQuota => 'Quota';

  @override
  String get aiUsageSourceThisDevice => 'This device';

  @override
  String aiUsageSettingsLinkText(String name) {
    return 'Once linked, rApp changes $name\'s status line settings so it hands its quota to rApp. Your status line still shows as before. To undo it, tap Restore and the settings go back as they were.';
  }

  @override
  String get aiUsageSettingsFeeNotNumber => 'Monthly fee must be a number';

  @override
  String get aiUsageSettingsStale => 'Another device just changed these. The latest settings are loaded; please make your change again.';

  @override
  String get aiUsageSettingsSaved => 'Saved';

  @override
  String aiUsageSettingsFailed(String error) {
    return 'Didn\'t work: $error';
  }

  @override
  String aiUsageSettingsLinkTitle(String name) {
    return 'Link $name quota';
  }

  @override
  String get aiUsageSettingsLink => 'Link';

  @override
  String aiUsageSettingsLinked(String name) {
    return '$name quota linked';
  }

  @override
  String get aiUsageSettingsLinkFailed => 'Couldn\'t link';

  @override
  String get aiUsageSettingsRestoreFailed => 'Couldn\'t restore';

  @override
  String aiUsageSettingsRestored(String name) {
    return '$name\'s status line settings restored';
  }

  @override
  String get aiUsageSettingsClearStats => 'Clear statistics';

  @override
  String get aiUsageSettingsClearText => 'This device\'s task details and daily totals will be deleted. This can\'t be undone. Quota and settings stay as they are.';

  @override
  String get aiUsageSettingsClear => 'Clear';

  @override
  String get aiUsageSettingsCleared => 'Statistics cleared';

  @override
  String aiUsageSettingsTitle(String device) {
    return '$device · AI usage';
  }

  @override
  String get aiUsageSettingsNoTools => 'No AI command-line tools found yet';

  @override
  String get aiUsageSettingsCurrency => 'Display currency';

  @override
  String get aiUsageSettingsSave => 'Save';

  @override
  String get aiUsageSettingsRefreshNow => 'Refresh now';

  @override
  String get aiUsageSettingsRefreshed => 'Refreshed';

  @override
  String get aiUsageSettingsUnsupported => 'Not supported yet';

  @override
  String get aiUsageSettingsNotFound => 'Not found';

  @override
  String get aiUsageSettingsFoundUnsupported => 'Found · not supported yet';

  @override
  String aiUsageSettingsFoundUsed(String ago) {
    return 'Found · last used $ago';
  }

  @override
  String get aiUsageSettingsFound => 'Found';

  @override
  String get aiUsageSettingsUnknown => 'Unknown';

  @override
  String aiUsageSettingsAuto(String plan) {
    return 'Auto: $plan';
  }

  @override
  String get aiUsageSettingsPlan => 'Plan';

  @override
  String get aiUsageSettingsFee => 'Fee';

  @override
  String get aiUsageSettingsOptional => '(optional)';

  @override
  String get aiUsageSettingsQuota => 'Quota';

  @override
  String get aiUsageSettingsLinkedState => 'Linked';

  @override
  String get aiUsageSettingsUnlinkedState => 'Not linked';

  @override
  String get aiUsageSettingsRestore => 'Restore';

  @override
  String get aiUsageSettingsAutoRead => 'Read automatically';

  @override
  String get aiUsageSettingsNoTokens => 'Tokens can\'t be read for now; only work time is counted';

  @override
  String get aiUsageDetailErrorKey => 'Task details are only shown to devices holding the same key';

  @override
  String get aiUsageDetailErrorOff => 'AI usage is off';

  @override
  String get aiUsageDetailErrorNoData => 'Still counting; check back later';

  @override
  String get aiUsageDetailErrorOld => 'The rApp on this device is too old';

  @override
  String aiUsageDetailErrorOther(String error) {
    return 'Couldn\'t read: $error';
  }

  @override
  String aiUsageDetailTitle(String device) {
    return '$device · AI usage';
  }

  @override
  String get aiUsageDetailRefreshing => 'Refreshing…';

  @override
  String get aiUsageDetailRefresh => 'Refresh';

  @override
  String get aiUsageDetailTabOverview => 'Summary';

  @override
  String get aiUsageDetailTabTasks => 'Tasks';

  @override
  String get aiUsageDetailTabDaily => 'Daily';

  @override
  String get aiUsageDetailEmpty => 'AI usage is off, or there\'s no data yet';

  @override
  String get aiUsageDetailUnknown => 'Unknown';

  @override
  String get aiUsageDetailPayg => 'Pay as you go, no quota';

  @override
  String get aiUsageDetailTokensOnly => 'Tokens only';

  @override
  String get aiUsageDetailQuotaUnlinked => 'Quota not linked';

  @override
  String get aiUsageDetailOfflineNoQuota => 'Device offline; quota not shown';

  @override
  String get aiUsageDetailNoQuotaYet => 'Quota not read yet';

  @override
  String aiUsageDetailRefreshedAgo(String when, String ago) {
    return 'Last refreshed $when ($ago)';
  }

  @override
  String get aiUsageDetailNotReadYet => 'Not read yet';

  @override
  String get aiUsageDetailRecovered => 'Recovered';

  @override
  String aiUsageDetailUsed(int pct) {
    return '$pct% used';
  }

  @override
  String aiUsageDetailUsedReset(int pct, String reset) {
    return '$pct% used · $reset';
  }

  @override
  String get aiUsageDetailNeverUsed => 'Not used';

  @override
  String aiUsageDetailWindowRecovered(String window) {
    return '$window recovered';
  }

  @override
  String aiUsageDetailWindowUsed(String window, int pct) {
    return '$window $pct% used';
  }

  @override
  String aiUsageDetailWindowUsedReset(String window, int pct, String reset) {
    return '$window $pct% used ($reset)';
  }

  @override
  String aiUsageDetailEta(String window, String min) {
    return '↑ At this pace, the $window window runs out in about $min min';
  }

  @override
  String aiUsageDetailRefreshedAgoNoNew(String when, String ago) {
    return 'Last refreshed $when ($ago), no new data since';
  }

  @override
  String aiUsageDetailRefreshedAt(String when) {
    return 'Last refreshed $when';
  }

  @override
  String get aiUsageDetailCounting => 'Counting…';

  @override
  String get aiUsageDetailNoSubs => 'No subscriptions being counted';

  @override
  String get aiUsageDetailToday => 'Today';

  @override
  String get aiUsageDetailThisWeek => 'This week';

  @override
  String get aiUsageDetailThisMonth => 'This month';

  @override
  String get aiUsageDetailTasks => 'Tasks';

  @override
  String get aiUsageDetailWork => 'Work';

  @override
  String get aiUsageDetailBusy => 'Busy';

  @override
  String get aiUsageDetailCacheRead => 'Cache read';

  @override
  String get aiUsageDetailCost => 'Cost';

  @override
  String get aiUsageDetailEquivNote => '≈ at API prices; your subscription isn\'t charged this';

  @override
  String get aiUsageDetailRateNote => 'Approx., at a fixed exchange rate';

  @override
  String get aiUsageDetailUnpriced => 'Some models have no price; their cost isn\'t included';

  @override
  String aiUsageDetailPricedAt(String date) {
    return 'Prices from the official sites as of $date';
  }

  @override
  String get aiUsageDetailAll90 => 'All (90 days)';

  @override
  String get aiUsageDetailSort => 'Sort';

  @override
  String get aiUsageDetailRecent => 'Recent';

  @override
  String get aiUsageDetailLoading => 'Loading…';

  @override
  String get aiUsageDetailNoTasks => 'No tasks in this period';

  @override
  String get aiUsageDetailOpenTerm => '● = terminal still open';

  @override
  String get aiUsageDetailOpenTermJump => '● = terminal still open; open a task to jump to it';

  @override
  String get aiUsageDetailUntitled => '(untitled)';

  @override
  String aiUsageDetailTokens(String input, String cacheWrite, String cacheRead, String output) {
    return 'In $input · cache write $cacheWrite · cache read $cacheRead · out $output';
  }

  @override
  String aiUsageDetailStartLast(String start, String last) {
    return 'Started $start · last active $last';
  }

  @override
  String get aiUsageDetailNoTokens => 'Tokens can\'t be read; only work time is counted';

  @override
  String aiUsageDetailModelLine(String model, String tokens, String cost) {
    return '$model: $tokens · $cost';
  }

  @override
  String aiUsageDetailSubtasks(String tokens, String cost) {
    return 'Subtasks: $tokens · $cost';
  }

  @override
  String get aiUsageDetailGoToTerm => 'Go to this terminal';

  @override
  String get aiUsageDetailLast30 => 'Last 30 days';

  @override
  String aiUsageDetailMonth(int year, int month) {
    return '$month/$year';
  }

  @override
  String get aiUsageDetailTotal30 => '30-day total';

  @override
  String aiUsageDetailMonthTotal(int month) {
    return 'Month $month total';
  }

  @override
  String get aiUsageDetailOlder => 'Previous month';

  @override
  String get aiUsageDetailNewer => 'Next month';

  @override
  String get aiUsageDetailPickBar => 'Tap a bar to see that day';

  @override
  String get aiUsageDetailNoRecords => 'No records in this period';

  @override
  String get aiUsageDetailDate => 'Date';

  @override
  String aiUsageDetailCacheReadApart(String tokens) {
    return 'Cache read, counted apart: $tokens';
  }

  @override
  String loadRowSemantics(String headroom, String word) {
    return 'Headroom $headroom, $word';
  }

  @override
  String get loadRowHeadroom => 'Headroom';

  @override
  String loadRowFullInHours(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Full in about $n hours',
      one: 'Full in about 1 hour',
    );
    return '$_temp0';
  }

  @override
  String loadRowFullInMinutes(int n) {
    return 'Full in about $n min';
  }

  @override
  String get loadRowMemory => 'Memory';

  @override
  String loadRowInTerm(String term) {
    return '(terminal $term)';
  }

  @override
  String loadRowCoresLoad(String cores, String load) {
    return '($cores cores, load $load)';
  }

  @override
  String loadRowCores(String cores) {
    return '($cores cores)';
  }

  @override
  String loadRowLoad(String load) {
    return '(load $load)';
  }

  @override
  String loadRowMemFree(String avail, String total) {
    return '$avail free of $total';
  }

  @override
  String get loadRowPluggedIn => 'Plugged in';

  @override
  String get loadRowDataFolder => 'data folder';

  @override
  String get loadRowUpdateCache => 'update cache';

  @override
  String get loadRowHomeFolder => 'home folder';

  @override
  String loadRowTermPath(String path, int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n terminals',
      one: '1 terminal',
    );
    return '$path ($_temp0)';
  }

  @override
  String get loadRowListSep => ', ';

  @override
  String get loadRowUnreadable => 'Can\'t read';

  @override
  String loadRowDiskFree(String avail) {
    return '$avail free';
  }

  @override
  String loadRowDiskFreeShare(String avail, String pct) {
    return '$avail free ($pct)';
  }

  @override
  String loadRowInodeFree(int pct) {
    return 'inodes $pct% free';
  }

  @override
  String get loadRowDisk => 'Disk';

  @override
  String loadRowCovers(String cover) {
    return 'Covers: $cover';
  }

  @override
  String get loadRowHeat => 'Heat';

  @override
  String get loadRowBattery => 'Battery';

  @override
  String get loadRowTopProcesses => 'Show top processes';

  @override
  String get loadRowFindCause => 'Find the cause';

  @override
  String get lifecycleHubExited => 'rapp-hub has quit';

  @override
  String get lifecycleHubRestartFailed => 'rapp-hub couldn\'t restart; try opening the app again';

  @override
  String get lifecycleSessionEnded => 'This session has ended';

  @override
  String get lifecycleTakeBack => 'Take back';

  @override
  String get lifecycleReconnect => 'Reconnect';

  @override
  String get lifecycleWindowElsewhere => 'This window is open on another device';

  @override
  String lifecycleWindowOn(String device) {
    return 'This window is open on $device';
  }

  @override
  String get lifecycleOpenElsewhere => 'Open on another device';

  @override
  String lifecycleOpenOn(String device) {
    return 'Open on $device';
  }

  @override
  String get lifecycleDropUser => 'You disconnected';

  @override
  String get lifecycleDropBackground => 'Went to the background';

  @override
  String get lifecycleDropFolded => 'Folded in Overview';

  @override
  String get lifecycleDropRemoteQuit => 'The app was closed on the remote computer';

  @override
  String get lifecycleDropPasswordChanged => 'The other device changed its password. Enter it again';

  @override
  String get lifecycleDropPasswordRequired => 'Password needed';

  @override
  String get lifecycleDropBadPassword => 'Wrong password';

  @override
  String get lifecycleDropRelayNotSet => 'No relay set. Add it with ID@IP';

  @override
  String get lifecycleDropRelayUnreachable => 'Can\'t reach the relay';

  @override
  String get lifecycleDropRelayIdentity => 'The relay\'s identity doesn\'t match. Check the access point and key';

  @override
  String get lifecycleDropKeyChanged => 'The relay changed its key. Go to This device → enter the new key';

  @override
  String get lifecycleDropBadKey => 'Wrong key';

  @override
  String get lifecycleDropHostKeyMismatch => 'The other device\'s device key changed';

  @override
  String get lifecycleDropNotTrusted => 'The other device doesn\'t know this one yet. Scan its QR code again, or add it again with its device password.';

  @override
  String get lifecycleDropUnknownId => 'Can\'t connect: the other device may be off, or this ID may be gone';

  @override
  String get addDeviceNoSuchId => 'No such ID. Check the number';

  @override
  String get lifecycleDropIdGone => 'This ID is gone. Remove it from the device list, or add that device again.';

  @override
  String get lifecycleDropBadAddress => 'The access point address is wrong';

  @override
  String get lifecycleDropLocked => 'Too many wrong tries. Try again later';

  @override
  String lifecycleDropLockedFor(int seconds) {
    String _temp0 = intl.Intl.pluralLogic(
      seconds,
      locale: localeName,
      other: '$seconds seconds',
      one: '1 second',
    );
    return 'Too many wrong tries. Try again in $_temp0';
  }

  @override
  String get lifecycleDropRelayLimit => 'Over the relay\'s limit. Try again later';

  @override
  String get lifecycleDropRelayClosed => 'The relay isn\'t taking new devices';

  @override
  String get lifecycleDropPeerOffline => 'The other device is offline';

  @override
  String get lifecycleDropNoAddress => 'No address. Add it again with ID@IP';

  @override
  String get lifecycleDropTimeout => 'Connection timed out';

  @override
  String get lifecycleDropNetworkDown => 'The network is down';

  @override
  String get lifecycleDropGuiNotConnected => 'This device didn\'t connect to the session';

  @override
  String get lifecyclePasswordHint => 'Enter the other computer\'s device password (on its This device page, not its login password)';

  @override
  String get lifecycleTimeoutRelayHint => 'Connection timed out, cause not known yet. Check that the other device is online and the ID is right, and check the relay access point, network isolation, and whether the firewall allows the relay\'s port.';

  @override
  String get lifecycleUdpListenPort => 'UDP listening port (as set on the other device)';

  @override
  String lifecycleTimeoutDirectHint(String udp) {
    return 'Connection timed out, cause not known yet. Check that the other device is online and the ID/IP is right, check network isolation, and allow rApp\'s $udp in the other device\'s firewall and the network firewall.';
  }

  @override
  String get lifecycleReconnecting => 'Reconnecting…';

  @override
  String lifecycleReasonThenReconnecting(String reason) {
    return '$reason. Reconnecting…';
  }

  @override
  String lifecycleSentenceThenReconnecting(String reason) {
    return '$reason Reconnecting…';
  }

  @override
  String get lifecycleWaitRelay => 'Can\'t reach the relay. Reconnects when it\'s back';

  @override
  String get lifecycleWaitPeer => 'The other device is offline. Connects when it\'s back online';

  @override
  String get lifecycleWaitPeerNetwork => 'Can\'t reach the other device\'s network. Retrying…';

  @override
  String get inventoryTierWaiting => 'Waiting for you';

  @override
  String get inventoryTierFault => 'Error';

  @override
  String get inventoryTierDone => 'Done';

  @override
  String get inventoryTierWorking => 'Working';

  @override
  String get inventoryTierIdle => 'Idle';

  @override
  String get inventoryUnderAMinute => 'less than a minute';

  @override
  String inventoryMinutes(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n minutes',
      one: '1 minute',
    );
    return '$_temp0';
  }

  @override
  String inventoryHours(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n hours',
      one: '1 hour',
    );
    return '$_temp0';
  }

  @override
  String inventoryDays(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n days',
      one: '1 day',
    );
    return '$_temp0';
  }

  @override
  String inventoryOpenFor(String span) {
    return 'Open for $span';
  }

  @override
  String get inventoryHowParked => 'Hidden';

  @override
  String get inventoryHowEnded => 'Ended';

  @override
  String get inventoryHowExited => 'Exited';

  @override
  String get inventoryHowDropped => 'Disconnected';

  @override
  String inventoryEndedAgo(String span, String how) {
    return '$how $span ago';
  }

  @override
  String get inventoryLineOpen => 'Opened';

  @override
  String get inventoryLineResumeLatest => 'Resumed (last conversation)';

  @override
  String get inventoryLineResume => 'Resumed';

  @override
  String inventoryLineSaid(String text) {
    return 'Said: $text';
  }

  @override
  String get inventoryLineCommandNotKept => 'A command (not recorded)';

  @override
  String inventoryLineCommand(String text) {
    return 'Command: $text';
  }

  @override
  String get inventoryLineKeys => 'Keyboard input';

  @override
  String inventoryLineProgram(String program) {
    return 'Program: $program';
  }

  @override
  String inventoryLineStop(String state) {
    return 'Stopped: $state';
  }

  @override
  String inventoryLineLost(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n lines lost',
      one: '1 line lost',
    );
    return '$_temp0';
  }

  @override
  String get inventoryLineFull => 'The record is full; from now on only resumes and ends are kept';

  @override
  String get inventoryListViewRecord => 'View record';

  @override
  String get inventoryListParked => 'Hidden';

  @override
  String get inventoryListHistory => 'History';

  @override
  String inventoryListErrorRetry(String device, String error) {
    return '$device: $error · Tap to try again';
  }

  @override
  String get inventoryListMore => 'Show more';

  @override
  String get inventoryListResume => 'Resume';

  @override
  String get inventoryListParkBusy => 'The program is still working or waiting for you. Hiding it will interrupt it. Hide it anyway?';

  @override
  String get logModelPeerTooOld => 'The other device\'s rApp is too old to show its logs';

  @override
  String get logScreenUnreachable => 'Couldn\'t connect';

  @override
  String get logScreenRefused => 'Refused';

  @override
  String get logScreenFault => 'Service errors';

  @override
  String logScreenYesterday(String time) {
    return 'Yesterday $time';
  }

  @override
  String get logScreenBack => '‹ Back';

  @override
  String get logScreenTitle => 'Logs';

  @override
  String get logScreenSearch => 'Search…';

  @override
  String get logScreenRefresh => 'Refresh';

  @override
  String get logScreenOpenFolder => 'Open folder';

  @override
  String get logScreenThisDevice => 'This device';

  @override
  String get logScreenNoneIn24h => 'None in the last 24 hours';

  @override
  String get logScreenProblemsOnly => 'Problems only';

  @override
  String get logScreenAll => 'All';

  @override
  String get logScreenSource => 'Source:';

  @override
  String logScreenStartupOutput(String arrow) {
    return 'Startup output $arrow';
  }

  @override
  String logScreenAround(String span) {
    return '1 minute either side$span';
  }

  @override
  String get logScreenAroundClose => '× Back';

  @override
  String logScreenPendingNew(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n new entries',
      one: '1 new entry',
    );
    return '$_temp0';
  }

  @override
  String get logScreenLoading => 'Loading…';

  @override
  String get logScreenLoadOlder => 'Load older';

  @override
  String get logScreenNoOlder => 'Nothing older';

  @override
  String get logScreenSeeAround => 'See ±1 minute around';

  @override
  String get debugPanelTitle => 'Debug';

  @override
  String debugPanelFps(int fps) {
    return 'Screen $fps fps';
  }

  @override
  String diagPauseOn(String jobs) {
    return 'This pauses Host\'s scheduled tasks: $jobs.';
  }

  @override
  String diagPauseOff(String jobs) {
    return 'Already stopped, left as they are: $jobs.';
  }

  @override
  String get diagPauseRestore => 'To turn them back on later, go to Host settings.';

  @override
  String get diagListSeparator => ', ';

  @override
  String get diagFailed => 'That didn\'t work';

  @override
  String get diagPromptSaved => 'Prompt saved. The next analysis will use it';

  @override
  String diagTitle(String device) {
    return 'Resource check · $device';
  }

  @override
  String get diagAgain => 'Analyze again';

  @override
  String get diagEditPrompt => 'Edit prompt';

  @override
  String get diagRunLog => 'Run history';

  @override
  String get diagStarting => 'Starting…';

  @override
  String get diagNoRun => 'No analysis yet';

  @override
  String diagWaiting(String device, String terminal, String tool) {
    return 'Opened the terminal “$terminal” on $device. $tool is analyzing. The plans will show up here once they are written.';
  }

  @override
  String diagLookFailed(String error) {
    return 'Couldn\'t check this time: $error';
  }

  @override
  String diagBadPlans(String why) {
    return 'rApp can\'t read the plans the AI wrote: $why';
  }

  @override
  String get diagNoReason => 'no reason given';

  @override
  String get diagBadRetry => 'Tap “Analyze again” to have it rewrite them.';

  @override
  String get diagNoPlans => 'The AI didn\'t write any plans';

  @override
  String diagDoneAt(String time) {
    return 'Done · $time';
  }

  @override
  String get diagApply => 'Run';

  @override
  String get diagAdvice => 'Advice · rApp won\'t do this for you';

  @override
  String diagEffect(String effect) {
    return 'Afterwards: $effect';
  }

  @override
  String diagPausesJobs(String jobs) {
    return 'Scheduled tasks it pauses: $jobs';
  }

  @override
  String diagApplyFailed(String error) {
    return 'Didn\'t run: $error';
  }

  @override
  String get diagPromptReset => 'Back to the default';

  @override
  String get diagPromptHelp => 'The AI tool follows this text when it analyzes. rApp adds the readings, the scheduled tasks and how to write the plans after it, so you don\'t need to write those.';

  @override
  String get diagPromptDefault => 'Restore default';

  @override
  String get diagSave => 'Save';

  @override
  String get diagRunLogEmpty => 'No plans run yet';

  @override
  String diagPlanNumber(String n) {
    return 'Plan $n';
  }

  @override
  String get diagSucceeded => 'Succeeded';

  @override
  String get diagFailedShort => 'Failed';

  @override
  String get hostCronDaily => 'Every day';

  @override
  String get hostCronWeekdays => 'Weekdays';

  @override
  String get hostCronWeekly => 'Every week';

  @override
  String get hostCronEvery => 'At an interval';

  @override
  String get hostCronOnce => 'Once';

  @override
  String get hostCronOwnExpr => 'Write a cron expression';

  @override
  String get hostCronSun => 'Sunday';

  @override
  String get hostCronMon => 'Monday';

  @override
  String get hostCronTue => 'Tuesday';

  @override
  String get hostCronWed => 'Wednesday';

  @override
  String get hostCronThu => 'Thursday';

  @override
  String get hostCronFri => 'Friday';

  @override
  String get hostCronSat => 'Saturday';

  @override
  String get hostCronMinutes => 'minutes';

  @override
  String get hostCronHours => 'hours';

  @override
  String get hostCronDays => 'days';

  @override
  String get hostCronBadTime => 'Write the time like 09:00';

  @override
  String get hostCronBadEvery => 'The interval must be a number above 0';

  @override
  String get hostCronBadAt => 'Write the date and time like 2026-12-12 15:00';

  @override
  String get hostCronNoSuchTime => 'That date and time doesn’t exist';

  @override
  String get hostCronBadExpr => 'A cron expression has 5 parts: minute hour day month weekday';

  @override
  String get hostCronNeedCommand => 'Write the command';

  @override
  String get hostCronNeedMessage => 'Write what to send';

  @override
  String get hostCronOneLine => 'One line only';

  @override
  String get hostCronNameTooLong => 'A name can have at most 40 characters';

  @override
  String get hostCronTime => 'Time';

  @override
  String get hostCronAddTitle => 'Add a scheduled task';

  @override
  String get hostCronEditTitle => 'Edit scheduled task';

  @override
  String get hostCronName => 'Name';

  @override
  String get hostCronNameHint => 'e.g. Check the logs';

  @override
  String get hostCronWhen => 'When';

  @override
  String get hostCronDay => 'Day';

  @override
  String get hostCronEveryLabel => 'Every';

  @override
  String get hostCronUnit => 'Unit';

  @override
  String get hostCronAt => 'Date and time';

  @override
  String get hostCronExpr => 'cron expression';

  @override
  String get hostCronWhat => 'What to do';

  @override
  String get hostCronSendLine => 'Send the Host a message';

  @override
  String get hostCronRunCommand => 'Run a command';

  @override
  String get hostCronCommand => 'Command';

  @override
  String get hostCronMessage => 'Message';

  @override
  String get hostCronCommandHint => 'Runs in the Host folder, e.g. ./backup.sh';

  @override
  String get hostCronMessageHint => 'e.g. Look at yesterday’s logs';

  @override
  String get hostCronCommandNote => 'Wakes the Host only when it fails, so it doesn’t use the Host’s quota';

  @override
  String get hostCronDelete => 'Delete';

  @override
  String get hostCronOk => 'OK';

  @override
  String get hostOnboardDoes => 'rApp will make the folder and 8 instruction files, install the Host’s skills, turn on the Host component and open its terminal';

  @override
  String get hostOnboardDone => 'The Host is at work and starting up';

  @override
  String get hostOnboardTitleWho => 'What’s it called';

  @override
  String get hostOnboardTitleWhere => 'Where it works';

  @override
  String get hostOnboardTitleStart => 'Start work';

  @override
  String get hostOnboardStepDir => 'Make the folder';

  @override
  String get hostOnboardStepConfig => 'Write rapp-host.json and the profile';

  @override
  String get hostOnboardStepDocs => 'Write the 8 instruction files';

  @override
  String get hostOnboardStepSkills => 'Install the Host’s skills';

  @override
  String get hostOnboardStepComponent => 'Turn on the Host component and open its terminal';

  @override
  String hostOnboardStepMore(String step, String more) {
    return '$step: $more';
  }

  @override
  String hostOnboardCantRead(String error) {
    return 'Can’t read this device: $error';
  }

  @override
  String hostOnboardFailed(String why) {
    return 'Didn’t start work: $why';
  }

  @override
  String get hostOnboardNoReason => 'the device didn’t say why';

  @override
  String get hostOnboardFrequencyStale => 'Patrol frequency wasn’t saved: rapp-host.json was just changed. Set it on the settings page.';

  @override
  String hostOnboardFrequencyFailed(String error) {
    return 'Patrol frequency wasn’t saved: $error. Set it on the settings page.';
  }

  @override
  String get hostOnboardHead => 'Put a Host to work';

  @override
  String get hostOnboardClose => 'Close';

  @override
  String get hostOnboardNext => 'Next';

  @override
  String get hostOnboardToSettings => 'Go to settings ›';

  @override
  String get hostOnboardRetry => 'Try again';

  @override
  String get hostOnboardStarting => 'Starting work';

  @override
  String get hostOnboardGo => 'Start work ›';

  @override
  String get hostOnboardBack => 'Back';

  @override
  String get hostOnboardAvatarPick => 'Tap the avatar to pick a picture, or keep this one';

  @override
  String get hostOnboardAvatarLater => 'You can change the avatar on the settings page once it’s at work';

  @override
  String get hostOnboardName => 'Name';

  @override
  String get hostOnboardCall => 'Calls you';

  @override
  String get hostOnboardCallHint => 'Leave blank and it calls you “owner”';

  @override
  String get hostOnboardDir => 'Host folder';

  @override
  String get hostOnboardTool => 'AI tool';

  @override
  String get hostOnboardReading => 'Reading this device…';

  @override
  String get hostOnboardFrequency => 'Patrol frequency';

  @override
  String get hostOnboardRestDefault => 'Everything else uses the defaults. Change them on the settings page once it’s at work.';

  @override
  String get hostOnboardSince => 'Start date';

  @override
  String get hostOnboardSinceHint => 'YYYY-MM-DD';

  @override
  String get hostOnboardVersion => 'Version';

  @override
  String get hostOnboardVersionOne => 'Version 1';

  @override
  String get hostOnboardNote => 'Note';

  @override
  String get hostOnboardNoteHint => 'Optional';

  @override
  String get hostCardMenuSettings => 'Settings…';

  @override
  String get hostCardMenuOnboard => 'Start work now';

  @override
  String get hostCardMenuRestart => 'Restart…';

  @override
  String get hostCardMenuWho => 'Directory';

  @override
  String get hostCardMenuRetire => 'Stand down…';

  @override
  String get hostCardMenuQuit => 'Quit';

  @override
  String hostCardMenuQuitQuestion(String name) {
    return 'Once Host “$name” quits, it stops patrolling and doesn’t come back until you restart it. Its terminal closes, what it’s doing stops, and it’s no longer in “Restore terminals”. Its folder and profile stay.';
  }

  @override
  String hostCardMenuRetireQuestion(String name) {
    return 'Have $name stand down? Its terminal closes and what it’s doing stops. Its folder, profile and the terminals it opened all stay. To bring it back, tap “Wake” in the device menu.';
  }

  @override
  String get hostCardMenuRetireUnreachable => 'Couldn’t stand down: can’t reach this device';

  @override
  String get hostCardMenuRetireStale => 'Couldn’t stand down: the components were just changed. Try again.';

  @override
  String hostCardMenuRetireFailed(String why) {
    return 'Couldn’t stand down: $why';
  }

  @override
  String get hostCardMenuNoHub => 'Not connected to the device';

  @override
  String hostCardMenuTermStayed(String why) {
    return 'The Host stood down, but its terminal didn’t close: $why';
  }

  @override
  String get hostCardMenuQuitOk => 'Quit';

  @override
  String get hostCardMenuRetireOk => 'Stand down';

  @override
  String get hostActOk => 'OK';

  @override
  String get hostActRetry => 'Retry';

  @override
  String get hostActNoEffect => 'It didn’t take effect';

  @override
  String get hostActRestartOk => 'Restart';

  @override
  String get hostBadgeSettings => 'Host settings';

  @override
  String hostBadgeSettingsOf(String name) {
    return '$name’s settings';
  }

  @override
  String get llmSettingsTitle => 'LLM endpoint';

  @override
  String get llmSettingsTest => 'Test';

  @override
  String get llmSettingsTesting => 'Testing…';

  @override
  String get componentsSourceUnnamedHere => 'This device';

  @override
  String get componentsTooOld => 'The rApp on this device is too old. Only System resources is available.';

  @override
  String get componentsOffline => 'Device offline. The switches don\'t work for now.';

  @override
  String componentsTitle(String name) {
    return 'Components on $name';
  }

  @override
  String get componentsTitleHere => 'Components on this device';

  @override
  String get componentsRefusalNotSupported => 'This device doesn\'t let you change components from here';

  @override
  String get componentsRefusalNoService => 'The local service isn\'t running';

  @override
  String componentsRefusalOther(String error) {
    return 'Couldn\'t change it: $error';
  }

  @override
  String get componentsLoadingOffline => 'Device offline. Can\'t read its components.';

  @override
  String get componentsLoading => 'Loading…';

  @override
  String get componentsStale => 'Another device just changed this. Now showing the latest.';

  @override
  String get componentsTurningOn => 'Turning on…';

  @override
  String get componentsTurningOff => 'Turning off…';

  @override
  String get componentsHowToFix => 'How to fix';

  @override
  String get componentsRetry => 'Retry';

  @override
  String get componentsSettings => 'Settings ›';

  @override
  String get componentsSummaryOld => 'Too old';

  @override
  String get componentsSummaryOffline => 'Offline';

  @override
  String get componentsSummaryAllOff => 'All off';

  @override
  String componentsSummaryOn(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n on',
      one: '1 on',
    );
    return '$_temp0';
  }

  @override
  String get componentsDevicesHere => 'This device';

  @override
  String get componentsDevicesTitle => 'Components';

  @override
  String get componentsNoDevices => 'No devices yet';

  @override
  String get componentsDevicesFooter => 'Components run on each device. Turn them on or off per device.';

  @override
  String devicesTabNameState(String name, String state) {
    return '$name, $state';
  }

  @override
  String get devicesTabNoOthers => 'No other devices yet';

  @override
  String get devicesTabOthers => 'Other devices';

  @override
  String devicesTabOthersSemantics(String label) {
    return 'Other devices: $label';
  }

  @override
  String devicesTabCount(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n devices',
      one: '1 device',
    );
    return '$_temp0';
  }

  @override
  String get devicesTabHereUpdate => 'This device, update available';

  @override
  String get devicesTabHere => 'This device';

  @override
  String get devicesTabHideAdd => 'Hide Add device';

  @override
  String get devicesTabAdd => 'Add device';

  @override
  String get devicesTabReconnect => 'Reconnect';

  @override
  String devicesTabPathWeak(String path) {
    return '$path · weak network';
  }

  @override
  String get devicesTabRouteAuto => 'Back to automatic';

  @override
  String get devicesTabForceRelay => 'Always use the relay';

  @override
  String get devicesTabRemove => 'Remove device';

  @override
  String get devicesTabEnterPassword => 'Enter password';

  @override
  String get devicesTabNoAppScreens => 'This device offers text terminals and port sharing. App screens are not available yet.';

  @override
  String get devicesTabNoWindows => 'That device has no windows to share';

  @override
  String devicesTabTermsError(String error) {
    return 'Terminals: $error';
  }

  @override
  String get devicesTabDefaultShell => 'Default shell';

  @override
  String get devicesTabNoTerms => 'No terminal sessions on this device right now.';

  @override
  String devicesTabSavedTerms(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n terminals left open last time',
      one: '1 terminal left open last time',
    );
    return '$_temp0';
  }

  @override
  String get devicesTabRestore => 'Restore…';

  @override
  String get devicesTabOpenNew => 'Open new';

  @override
  String get devicesTabOpenAs => 'Open as';

  @override
  String get devicesTabText => 'Text';

  @override
  String get devicesTabPixels => 'Screen';

  @override
  String get devicesTabOpening => 'Opening terminal…';

  @override
  String get devicesTabUnfavorite => 'Remove from favorites';

  @override
  String get devicesTabFavorite => 'Add to favorites';

  @override
  String get devicesTabAppProfile => 'App profile';

  @override
  String devicesTabOpenSemantics(String verb, String name, String state) {
    return '$verb $name, $state';
  }

  @override
  String devicesTabRenameSemantics(String name) {
    return 'Rename $name';
  }

  @override
  String get devicesTabPixelsOnly => 'Screen view only';

  @override
  String devicesTabPixelsSemantics(String name, String state) {
    return 'Screen $name, $state';
  }

  @override
  String get cardLinesKindCli => 'Command line';

  @override
  String get cardLinesKindGui => 'Graphical interface';

  @override
  String get cardLinesSpokenJoin => ', ';

  @override
  String get cardLinesFactProgram => 'Program';

  @override
  String get cardLinesFactStatus => 'Status';

  @override
  String get cardLinesFactTerminal => 'Terminal';

  @override
  String get cardLinesPermission => 'Waiting for approval';

  @override
  String get cardLinesQuestion => 'Asking you';

  @override
  String get cardLinesAuth => 'Needs sign-in';

  @override
  String get cardLinesWaiting => 'Waiting for you';

  @override
  String get cardLinesWorking => 'Working';

  @override
  String cardLinesWorkingProgress(int progress) {
    return 'Working $progress%';
  }

  @override
  String get cardLinesError => 'Error';

  @override
  String get cardLinesDone => 'Done';

  @override
  String get cardLinesIdle => 'Idle';

  @override
  String get cardDetailNote => 'Note';

  @override
  String get cardDetailSpokenJoin => ', ';

  @override
  String get cardMenuEditLabel => 'Edit title and note…';

  @override
  String get cardMenuReset => 'Reset';

  @override
  String cardMenuResetDone(String title) {
    return 'Reset. The title is back to $title';
  }

  @override
  String cardMenuResetFailed(String error) {
    return 'Couldn\'t reset: $error';
  }

  @override
  String get cardMenuDetail => 'Details…';

  @override
  String get cardMenuResetWindow => 'Reset window';

  @override
  String get cardMenuOfflineNote => 'Device offline. Change it once it\'s connected.';

  @override
  String get cardMenuMenu => 'Menu';

  @override
  String get cardQuitQuit => 'Quit';

  @override
  String get adoptMenuOld => 'This device needs an update first';

  @override
  String get adoptMenuNoHost => 'The Host on this device isn\'t at work';

  @override
  String get adoptMenuCrew => 'Already under the Host';

  @override
  String get adoptMenuRisk => 'Cards marked external risk can\'t go to the Host';

  @override
  String get adoptMenuFar => 'Opened from another computer';

  @override
  String get adoptMenuTakeBack => 'Take back from Host';

  @override
  String get adoptMenuHandOver => 'Hand to Host';

  @override
  String get adoptMenuTakeOver => 'Take over terminals…';

  @override
  String adoptMenuPickerTitle(String name) {
    return 'Terminals for $name';
  }

  @override
  String get adoptMenuNoTerms => 'No terminals open on this device';

  @override
  String get adoptMenuDone => 'Done';

  @override
  String get adoptDragToHost => 'Drop here to hand to Host';

  @override
  String get adoptDragBack => 'Drop here to take back';

  @override
  String get inboundDesktop => 'Desktop';

  @override
  String get inboundUnderMinute => 'Under a minute';

  @override
  String inboundSeconds(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n seconds',
      one: '1 second',
    );
    return '$_temp0';
  }

  @override
  String inboundMinutes(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n minutes',
      one: '1 minute',
    );
    return '$_temp0';
  }

  @override
  String inboundHours(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n hours',
      one: '1 hour',
    );
    return '$_temp0';
  }

  @override
  String get inboundFiles => 'Sending files';

  @override
  String inboundKickFailed(String error) {
    return 'Couldn\'t disconnect: $error';
  }

  @override
  String inboundHeading(int count) {
    return 'Connected from other devices · $count';
  }

  @override
  String inboundSpokenWithFiles(String who) {
    return '$who, sending files';
  }

  @override
  String inboundLabeledHeading(int count) {
    return 'Labeled sessions · $count';
  }

  @override
  String inboundSpokenLabeled(String spoken) {
    return 'Labeled, $spoken';
  }

  @override
  String inboundSpokenCard(String name, String kind, String rest) {
    return 'Connected from another device, $name, $kind, $rest';
  }

  @override
  String get inboundKick => 'Disconnect';

  @override
  String get localTermsTitle => 'Terminals';

  @override
  String get localTermsNew => 'New';

  @override
  String get localTermsEmpty => 'Terminals opened with rapp can be opened from your other devices too';

  @override
  String localTermsMore(int count) {
    return '$count more';
  }

  @override
  String localTermsOthers(int count) {
    return 'Others $count';
  }

  @override
  String get localTermsExited => 'Exited';

  @override
  String localTermsWatching(int count) {
    return '$count watching';
  }

  @override
  String get localTermsModel => 'Model';

  @override
  String get localServicesConnecting => 'Connecting…';

  @override
  String get localServicesNotFound => 'Not found';

  @override
  String get localServicesOff => 'Off';

  @override
  String get localServicesUnreachable => 'Can\'t reach';

  @override
  String get localServicesHere => 'This device';

  @override
  String get localServicesNotSet => 'Not set up';

  @override
  String get localServicesTitle => 'Connected services';

  @override
  String get localServicesCenter => 'Center service';

  @override
  String get localServicesDirectory => 'Directory ›';

  @override
  String get localServicesLlm => 'LLM gateway';

  @override
  String get lanStartNoConnectString => 'There\'s no connect string on the clipboard';

  @override
  String lanStartAdded(String name) {
    return 'Added $name';
  }

  @override
  String get lanStartNoDevices => 'No devices yet';

  @override
  String get lanStartScan => 'Scan to add';

  @override
  String get lanStartPaste => 'Paste connect string';

  @override
  String lanStartConnecting(String name) {
    return 'Connecting to $name…';
  }

  @override
  String get lanStartManual => 'Enter ID and password';

  @override
  String get lanStartDemo => 'See a demo';

  @override
  String get lanStartQrNote => 'The QR code is in rApp on your computer';

  @override
  String get lanStartAway => 'Want to connect away from Wi-Fi?';

  @override
  String get lanStartSettings => 'Open Settings';

  @override
  String get deviceNameRule => 'The name can\'t be empty or have control characters, and can be up to 64 characters';

  @override
  String get deviceNameOldService => 'The background service is too old. Update it, then rename';

  @override
  String deviceNameFailed(String error) {
    return 'Didn\'t rename: $error';
  }

  @override
  String get deviceNameTitle => 'Rename this device';

  @override
  String get deviceNameField => 'Name';

  @override
  String get deviceNameNote => 'Other devices see this name.';

  @override
  String get deviceNameSave => 'Save';

  @override
  String get deviceAppsTerminals => 'Terminals';

  @override
  String get deviceAppsDesktop => 'Desktop';

  @override
  String get deviceAppsFavorites => 'Favorites';

  @override
  String get deviceAppsFrequent => 'Opened often';

  @override
  String get deviceAppsRunning => 'Running';

  @override
  String get deviceAppsRecent => 'Opened recently';

  @override
  String get deviceAppsOthers => 'Other apps';

  @override
  String get deviceAppsNotRunning => 'Not running';

  @override
  String get addDeviceNoConnectString => 'There\'s no connect string on the clipboard';

  @override
  String addDeviceAdded(String name) {
    return 'Added $name';
  }

  @override
  String get addDevicePaste => 'Paste connect string';

  @override
  String get addDeviceScan => 'Scan';

  @override
  String addDeviceConnecting(String name) {
    return 'Connecting to $name…';
  }

  @override
  String get addDeviceTheirId => 'Their ID';

  @override
  String get addDeviceTheirIdIp => 'Their ID@IP';

  @override
  String get addDevicePassword => 'Password';

  @override
  String get addDeviceButton => 'Add device';

  @override
  String get addDeviceSettings => 'Open Settings';

  @override
  String get disconnectedReconnect => 'Reconnect';

  @override
  String get disconnectedRetrying => 'Reconnecting…';

  @override
  String get disconnectedConnecting => 'Connecting';

  @override
  String get disconnectedStop => 'Stop';

  @override
  String get disconnectedEnd => 'End session';

  @override
  String get disconnectedPassword => 'Enter password';

  @override
  String get lampActive => 'Active';

  @override
  String get lampIdle => 'Idle';

  @override
  String get lampConnecting => 'Connecting';

  @override
  String get lampDisconnected => 'Disconnected';

  @override
  String get lampWaiting => 'Waiting for you';

  @override
  String get lampOffline => 'Offline';

  @override
  String get lampNotOpened => 'Not open';

  @override
  String get appProfileLoadProblem => 'Couldn\'t read the per-app settings, so they start blank';

  @override
  String get appProfileSaveProblem => 'Couldn\'t save the per-app settings';

  @override
  String get appProfileBuiltin => 'Built-in';

  @override
  String get appProfileMine => 'Mine';

  @override
  String get appProfileChanged => 'Built-in + my changes';

  @override
  String get allowTitle => 'Who can use this port';

  @override
  String get allowAll => 'All devices';

  @override
  String get allowSome => 'Only the devices I check';

  @override
  String get allowNone => 'You can pick a device once it has connected to this one';

  @override
  String get allowSave => 'Save';

  @override
  String get accessSetupRelay => 'Relay address';

  @override
  String get accessSetupGo => 'Connect';

  @override
  String get accessSetupChange => 'Change access';

  @override
  String get accessSetupSet => 'Set up access';

  @override
  String get accessSetupNoNetwork => 'No network permission';

  @override
  String get hintHistoryLabel => 'Hints and status';

  @override
  String hintHistoryLabelWith(String text) {
    return '$text, hints and status';
  }

  @override
  String get hintHistoryInferred => 'Inferred';

  @override
  String hintHistoryRowInferred(String time, String text) {
    return '$time $text, inferred';
  }

  @override
  String hintHistoryRowFresh(String time, String text) {
    return '$time $text, new';
  }

  @override
  String hintHistoryRowInferredFresh(String time, String text) {
    return '$time $text, inferred, new';
  }

  @override
  String get askOverTitle => 'Ask before big downloads';

  @override
  String get askOverNote => 'Tap a file in a terminal: if it\'s bigger than this, you\'re asked before it downloads';

  @override
  String askOverSpoken(String mb) {
    return 'Ask before big downloads, $mb MB';
  }

  @override
  String keepMarkRestarted(String time) {
    return 'Reopened automatically $time';
  }

  @override
  String get keepMarkWord => 'Kept open';

  @override
  String get keepMarkAdopted => 'Taken over';

  @override
  String get deviceOsAndroidTablet => 'Android tablet';

  @override
  String get deviceOsAndroidPhone => 'Android phone';

  @override
  String get deviceOsUnknown => 'Unknown system';

  @override
  String get controlsConfirmAgain => 'Tap again to confirm';

  @override
  String get commandFoldShow => 'Show command';

  @override
  String get hostSettingsSetUp => 'Set up Host';

  @override
  String get hostRolesHead => 'Roles';

  @override
  String get hostRolePm => 'Project manager';

  @override
  String get hostRolePmNone => 'Manages no projects';

  @override
  String get hostRolePmPick => 'Projects';

  @override
  String get hostRoleGardener => 'Gardener';

  @override
  String hostRoleGardenerNow(String host, String device) {
    return 'Now $host · $device. Turn on to move it here';
  }

  @override
  String get hostRolesPlainNote => 'With neither role, it’s a plain Host and never enters the Maze';

  @override
  String hostRoleSwitchConfirm(String host, String device) {
    return 'Make this Host the gardener? $host · $device will stop being it.';
  }

  @override
  String hostRolePmOffConfirm(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Stop being project manager? Its $n projects will be cleared.',
      one: 'Stop being project manager? Its 1 project will be cleared.',
    );
    return '$_temp0';
  }

  @override
  String get hostMazeHead => 'The Maze';

  @override
  String get hostMazeQuota => 'Quota';

  @override
  String hostMazeQuotaStop(int pct) {
    return '$pct% of daily budget';
  }

  @override
  String get hostMazeQuotaOff => 'Off';

  @override
  String get hostMazeNap => 'Nap';

  @override
  String hostMazeNapDesc(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'After $n idle minutes',
      one: 'After 1 idle minute',
    );
    return '$_temp0';
  }

  @override
  String hostMazeDream(String start, String end) {
    return 'Dream window $start–$end';
  }

  @override
  String get hostMazeDreamAuto => 'Auto';

  @override
  String get hostMazeDreamTitle => 'Dream window';

  @override
  String get hostMazeDreamStart => 'Starts';

  @override
  String get hostMazeDreamEnd => 'Ends';

  @override
  String get hostMazeDreamAdapt => 'Follow your sleep times';

  @override
  String get hostMazeDreamHour => 'Hour';

  @override
  String get hostMazeDreamMinute => 'Minute';

  @override
  String hostMazeDreamLenH(int h) {
    String _temp0 = intl.Intl.pluralLogic(
      h,
      locale: localeName,
      other: '$h hours',
      one: '1 hour',
    );
    return '$_temp0';
  }

  @override
  String hostMazeDreamLenHM(int h, int m) {
    return '$h h $m min';
  }

  @override
  String hostMazeDreamLenM(int m) {
    return '$m min';
  }

  @override
  String hostMazeDreamSpan(String length) {
    return '$length in all';
  }

  @override
  String hostMazeDreamOvernight(String length) {
    return 'Overnight, $length in all';
  }

  @override
  String get hostMazeDreamSame => 'Start and end can\'t be the same';

  @override
  String hostMazeAwake(String why) {
    return 'Awake now: $why';
  }

  @override
  String get hostMazeCanEnter => 'Can enter the Maze now';

  @override
  String get hostMazeInNap => 'Napping now';

  @override
  String get hostMazeInDream => 'Dreaming now';

  @override
  String get hostMazeLocked => 'Take on project manager or gardener to use the Maze';

  @override
  String get hostMazeStayAwake => 'Stay awake';

  @override
  String hostMazeDetailsBudget(String maze, String daily, int pct) {
    return 'About $maze tokens tonight (last week’s daily average $daily × $pct%)';
  }

  @override
  String hostMazeDetailsSleep(String asleep, String wake) {
    return 'Last 14 days you slept around $asleep and woke around $wake';
  }

  @override
  String get hostMazeDetailsNoSleep => 'Not enough days yet to learn your sleep times';

  @override
  String hostMazeDetailsChecks(String headroom, String sub, int terms) {
    return 'Headroom $headroom · Plan left $sub · Busy terminals $terms';
  }

  @override
  String get hostTagPm => 'Project manager';

  @override
  String get hostTagGardener => 'Gardener';

  @override
  String get hostRolePmNoProjects => 'No projects yet';

  @override
  String hostRolePmMoveConfirm(String list) {
    return 'These projects will move to this Host: $list';
  }

  @override
  String hostRolePmMoveItem(String project, String host, String device) {
    return '$project ($host · $device)';
  }

  @override
  String hostMazeDetailsLeft(String left, String used) {
    return 'About $left tokens of today’s quota left ($used used)';
  }

  @override
  String get hostMazeDetailsLeftYes => 'Some of today’s quota is left';

  @override
  String get hostMazeDetailsLeftNo => 'Today’s quota is used up';

  @override
  String hostMazeDetailsBudgetShare(String maze, String daily, int pct) {
    return 'About $maze tokens in this quota (last week’s daily average $daily × $pct%)';
  }

  @override
  String get addDeviceMaybeOff => 'Can\'t connect: the other device may be off';
}
