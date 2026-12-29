// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'root_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class RootL10nEn extends RootL10n {
  RootL10nEn([String locale = 'en']) : super(locale);

  @override
  String hostSettingsFrequencyStop(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Every $n minutes',
      one: 'Every minute',
    );
    return '$_temp0';
  }

  @override
  String hostSettingsPromptStop(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Wait $n rounds',
      one: 'Wait 1 round',
    );
    return '$_temp0';
  }

  @override
  String get hostSettingsPromptNow => 'Right away';

  @override
  String get hostSettingsProgramRule => 'A program name can only use letters, digits, ., _ and -, like gemini';

  @override
  String get hostSettingsAgentsMd => 'Skills go into AGENTS.md. This tool needs to be able to read it.';

  @override
  String hostSettingsCronRunsIn(String dir) {
    return 'Runs in $dir';
  }

  @override
  String hostSettingsCronEnv(String name, String value) {
    return 'Environment variable $name=$value';
  }

  @override
  String hostSettingsCronRun(String command) {
    return 'Run $command';
  }

  @override
  String hostSettingsCronSend(String message) {
    return 'Message: $message';
  }

  @override
  String get hostSettingsCronByHost => 'Added by Host';

  @override
  String get hostSettingsCronByYou => 'Added by you';

  @override
  String get hostSettingsCronLastOk => 'Ran last time';

  @override
  String get hostSettingsCronLastError => 'Failed last time';

  @override
  String get hostSettingsCronLastSkipped => 'Missed last time';

  @override
  String get hostSettingsCronNeverRan => 'Hasn’t run yet';

  @override
  String get hostSettingsCronWriteFirst => 'Changed. Save it first, then approve.';

  @override
  String get hostSettingsCronScriptNote => 'Once approved, Host can still change the scripts this command uses, and won’t need approval again.';

  @override
  String get hostSettingsWeek0 => 'Sun';

  @override
  String get hostSettingsWeek1 => 'Mon';

  @override
  String get hostSettingsWeek2 => 'Tue';

  @override
  String get hostSettingsWeek3 => 'Wed';

  @override
  String get hostSettingsWeek4 => 'Thu';

  @override
  String get hostSettingsWeek5 => 'Fri';

  @override
  String get hostSettingsWeek6 => 'Sat';

  @override
  String get hostSettingsMonth1 => 'Jan';

  @override
  String get hostSettingsMonth2 => 'Feb';

  @override
  String get hostSettingsMonth3 => 'Mar';

  @override
  String get hostSettingsMonth4 => 'Apr';

  @override
  String get hostSettingsMonth5 => 'May';

  @override
  String get hostSettingsMonth6 => 'Jun';

  @override
  String get hostSettingsMonth7 => 'Jul';

  @override
  String get hostSettingsMonth8 => 'Aug';

  @override
  String get hostSettingsMonth9 => 'Sep';

  @override
  String get hostSettingsMonth10 => 'Oct';

  @override
  String get hostSettingsMonth11 => 'Nov';

  @override
  String get hostSettingsMonth12 => 'Dec';

  @override
  String get hostSettingsListComma => ', ';

  @override
  String get hostSettingsListSemicolon => '; ';

  @override
  String hostSettingsCronEveryRaw(String every) {
    return 'Every $every';
  }

  @override
  String get hostSettingsCronOnceADay => 'Once a day';

  @override
  String hostSettingsCronEveryDays(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Every $n days',
      one: 'Every day',
    );
    return '$_temp0';
  }

  @override
  String hostSettingsCronEveryHours(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Every $n hours',
      one: 'Every hour',
    );
    return '$_temp0';
  }

  @override
  String hostSettingsCronEveryMinutes(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Every $n minutes',
      one: 'Every minute',
    );
    return '$_temp0';
  }

  @override
  String hostSettingsCronOnceAtRaw(String at) {
    return 'Once at $at';
  }

  @override
  String hostSettingsCronOnceAt(String month, int day, String time) {
    return 'Once on $month $day at $time';
  }

  @override
  String hostSettingsCronDaily(String times) {
    return 'Every day at $times';
  }

  @override
  String hostSettingsCronWeekdays(String times) {
    return 'Weekdays at $times';
  }

  @override
  String hostSettingsCronWeekends(String times) {
    return 'Weekends at $times';
  }

  @override
  String hostSettingsCronWeekly(String days, String times) {
    return 'Every $days at $times';
  }

  @override
  String hostSettingsCronZone(String when, String zone) {
    return '$when ($zone)';
  }

  @override
  String hostSettingsSoulOld(String who) {
    return 'Soul matrix not saved: rApp on $who is too old. Update it, then save again.';
  }

  @override
  String hostSettingsScopeOld(String who) {
    return 'Scope not saved: rApp on $who is too old. Update it, then save again.';
  }

  @override
  String get hostSettingsWhoThisComputer => 'this computer';

  @override
  String hostSettingsWhoThisOr(String name) {
    return 'this computer or “$name”';
  }

  @override
  String hostSettingsWhoNamed(String name) {
    return '“$name”';
  }

  @override
  String get hostSettingsWhoThisDevice => 'this device';

  @override
  String get hostSettingsStale => 'Changed somewhere else. The page now shows the newest, with your changes still on it. Save again.';

  @override
  String hostSettingsPartSlow(String part) {
    return '$part: saving took too long. It may have been saved; refresh in a while.';
  }

  @override
  String hostSettingsPartSlowNotSeen(String part) {
    return '$part: saving took too long, and it isn’t there yet. It may still be saving; refresh in a while.';
  }

  @override
  String hostSettingsPartFailed(String part, String why) {
    return '$part not saved: $why';
  }

  @override
  String get hostSettingsPartSoul => 'Soul matrix';

  @override
  String get hostSettingsPartScope => 'Scope';

  @override
  String get hostSettingsPartConfig => 'rapp-host.json';

  @override
  String get hostSettingsPartComponent => 'Component settings';

  @override
  String get hostSettingsPartCron => 'Scheduled tasks';

  @override
  String get hostSettingsPartModels => 'Models';

  @override
  String get hostSettingsUnknownError => 'Unknown error';

  @override
  String get hostSettingsModelsUnconfirmed => 'Host’s version isn’t confirmed yet. It takes effect once you confirm.';

  @override
  String get hostSettingsModelsConfirmed => 'Confirmed. Cards and crew follow this version.';

  @override
  String get hostSettingsModelsErrors => 'Some lines in the table can’t be read. Fix them, then confirm.';

  @override
  String get hostSettingsModelsEmpty => 'No models in the table yet. Add one, then confirm.';

  @override
  String get hostSettingsModelsStale => 'Host just changed it. Refreshed.';

  @override
  String get hostSettingsModelsNoUses => 'Not written yet';

  @override
  String hostSettingsModelsOld(String who) {
    return 'Models not saved: rApp on $who is too old. Update it, then try again.';
  }

  @override
  String hostSettingsModelProvider(String name, String provider) {
    return '$name ($provider)';
  }

  @override
  String get hostSettingsNotApplied => 'Didn’t take effect';

  @override
  String get hostSettingsApplyOld => 'This device’s rApp is old. It takes effect at the next patrol.';

  @override
  String get hostSettingsApplyOff => 'Host is off duty. It takes effect when Host is next on duty.';

  @override
  String get hostSettingsActOld => 'This device’s rApp is too old. Update it to use this.';

  @override
  String get hostSettingsActNoAnswer => 'No answer after a long wait';

  @override
  String get hostSettingsBack => 'Went back to the previous settings. They’re in effect.';

  @override
  String get hostSettingsActNoReply => 'That device didn’t answer in time. It may have done it already; check the Host card in a while.';

  @override
  String get hostSettingsActOffline => 'This device is offline';

  @override
  String get hostSettingsActNoService => 'rApp’s service isn’t running on this computer';

  @override
  String get hostSettingsActNotTrusted => 'This device doesn’t let you change its Host';

  @override
  String get hostSettingsActOffDuty => 'Host is already off duty';

  @override
  String get hostSettingsActUnknownDevice => 'Can’t find this device';

  @override
  String get hostSettingsActBadRequest => 'This device doesn’t understand the request. It may need a newer rApp.';

  @override
  String get hostSettingsActNotSupported => 'This device doesn’t support Host';

  @override
  String hostSettingsActFailedCode(String code) {
    return 'This device couldn’t do it ($code)';
  }

  @override
  String hostSettingsWroteInstead(String instead) {
    return 'Saved. $instead';
  }

  @override
  String get hostSettingsApplied => 'In effect';

  @override
  String get hostSettingsAppliedTold => 'Host was told to reread';

  @override
  String get hostSettingsAppliedLater => 'The new start command takes effect after a restart';

  @override
  String hostSettingsAppliedNotes(String head, String notes) {
    return '$head. Note: $notes';
  }

  @override
  String get hostSettingsBusyWorking => 'working';

  @override
  String get hostSettingsBusyBlocked => 'waiting for you to confirm';

  @override
  String hostSettingsRestartQuestion(String name) {
    return 'Restart $name? Its terminal will close and open again, pick up the conversation where it left off, and use the current settings.';
  }

  @override
  String hostSettingsRestartQuestionBusy(String name, String busy) {
    return 'Restart $name? Its terminal will close and open again, pick up the conversation where it left off, and use the current settings. It’s $busy now and will be interrupted.';
  }

  @override
  String hostSettingsRestartedNew(String name, String note) {
    return '$name restarted. $note';
  }

  @override
  String get hostSettingsRestartNoResume => 'Couldn’t pick up the old conversation, so it started a new one';

  @override
  String hostSettingsRestartedResumed(String name) {
    return '$name restarted and picked up the conversation';
  }

  @override
  String hostSettingsOnboarded(String name) {
    return '$name is on duty';
  }

  @override
  String hostSettingsNotAppliedWhy(String why) {
    return 'Didn’t take effect: $why';
  }

  @override
  String hostSettingsNotSaved(String why) {
    return 'Not saved: $why';
  }

  @override
  String hostSettingsBackFailed(String why) {
    return 'Couldn’t go back: $why';
  }

  @override
  String hostProfileOnDutyPct(String pct) {
    return 'On duty $pct';
  }

  @override
  String hostProfileDaysPct(num days, String pct) {
    String _temp0 = intl.Intl.pluralLogic(
      days,
      locale: localeName,
      other: '$days days',
      one: '1 day',
    );
    return '$_temp0 $pct';
  }

  @override
  String hostProfileNoDaysPct(String pct) {
    return '— days $pct';
  }

  @override
  String hostProfileDrops(num n, num back) {
    return '$n (back on its own: $back)';
  }

  @override
  String hostProfileTimes(String x) {
    return '$x×';
  }

  @override
  String get hostProfileOff => 'This device’s Host isn’t turned on';

  @override
  String get hostProfileOld => 'That device’s rApp is too old. Update it to see the profile.';

  @override
  String get hostProfileOffline => 'That device is offline';

  @override
  String get hostProfileNoData => 'Host just started. There’s no profile yet; check back in a while.';

  @override
  String hostProfileFailed(String why) {
    return 'Couldn’t get the profile: $why';
  }

  @override
  String get modelTierTop => 'Top';

  @override
  String get modelTierStrong => 'Strong';

  @override
  String get modelTierMid => 'Mid';

  @override
  String get modelTierLight => 'Light';

  @override
  String get modelTierEffortNone => 'None';

  @override
  String get modelTierEffortLow => 'Low';

  @override
  String get modelTierEffortMedium => 'Medium';

  @override
  String get modelTierEffortHigh => 'High';

  @override
  String get modelTierEffortXhigh => 'Extra high';

  @override
  String get modelTierEffortMax => 'Max';

  @override
  String get modelTierUnread => 'Can’t read the model';

  @override
  String modelTierNotInTable(String model) {
    return '$model, not in the model table';
  }

  @override
  String modelTierSpokenTier(String tier) {
    return '$tier tier';
  }

  @override
  String get modelTierPricey => 'Pricey';

  @override
  String get modelTierSpokenSep => ', ';

  @override
  String get projectPmNoCenter => 'This device doesn’t use a center service, so it can’t set a project manager.\nProject managers are kept on the center service. Only devices with the same key that use the same center service can set one, or be one.';

  @override
  String get projectPmUnreachable => 'Can’t reach the center service now, so project managers can’t be seen or set.\nTry again once it’s connected.';

  @override
  String get projectPmNoHub => 'rApp isn’t ready yet. Try again in a moment.';

  @override
  String get projectPmNotSameKey => 'This device isn’t under this key, so it wasn’t set.\nA project manager has to be a device under the same key.';

  @override
  String projectPmNotSameKeyNamed(String name) {
    return '$name isn’t under this key, so it wasn’t set.\nA project manager has to be a device under the same key.';
  }

  @override
  String get projectPmBadId => 'The device ID is wrong, so nothing was set.';

  @override
  String get projectPmNotSet => 'Couldn’t set it.';

  @override
  String get projectPmKeepsChanging => 'The settings on the center service kept changing, so it wasn’t saved.\nTry again.';

  @override
  String get trustReadOnly => 'Read-only commands';

  @override
  String get trustReadFile => 'Read files';

  @override
  String get trustWriteInDir => 'Write in the task folder';

  @override
  String get trustTrustDir => 'Trust the task folder';

  @override
  String get trustBadFormat => 'The auto-approve record isn’t in the right format, so nothing is treated as open.';

  @override
  String get trustUnreadable => 'Can’t read the auto-approve record, so nothing is treated as open.';

  @override
  String get trustNotSeen => 'This kind hasn’t shown up in the record yet, so it can’t be opened.';

  @override
  String get hostSettingsOtherTool => 'Other…';

  @override
  String get hostSoulGroupResponsibility => 'Responsibility';

  @override
  String get hostSoulGroupResources => 'Resources';

  @override
  String get hostSoulGroupMethod => 'Method';

  @override
  String get hostSoulGroupExpression => 'Expression';

  @override
  String get hostSoulAutonomy => 'Autonomy';

  @override
  String get hostSoulAutonomy1 => 'Ask first, always';

  @override
  String get hostSoulAutonomy2 => 'Ask me often';

  @override
  String get hostSoulAutonomy3 => 'Decide small things';

  @override
  String get hostSoulAutonomy4 => 'Decide most things';

  @override
  String get hostSoulAutonomy5 => 'Decide everything';

  @override
  String get hostSoulJudgment => 'Judgment';

  @override
  String get hostSoulJudgment1 => 'Only what’s asked';

  @override
  String get hostSoulJudgment2 => 'Ask, then fix';

  @override
  String get hostSoulJudgment3 => 'Fix small slips';

  @override
  String get hostSoulJudgment4 => 'Do what’s needed';

  @override
  String get hostSoulJudgment5 => 'Own the goal';

  @override
  String get hostSoulOwnership => 'Ownership';

  @override
  String get hostSoulOwnership1 => 'Hand back if stuck';

  @override
  String get hostSoulOwnership2 => 'Try once more';

  @override
  String get hostSoulOwnership3 => 'Try two ways';

  @override
  String get hostSoulOwnership4 => 'Find a way around';

  @override
  String get hostSoulOwnership5 => 'See it through';

  @override
  String get hostSoulDelegation => 'Delegation';

  @override
  String get hostSoulDelegation1 => 'Do it all myself';

  @override
  String get hostSoulDelegation2 => 'Delegate long jobs';

  @override
  String get hostSoulDelegation3 => 'Delegate 30+ min jobs';

  @override
  String get hostSoulDelegation4 => 'Delegate jobs over a few min';

  @override
  String get hostSoulDelegation5 => 'Delegate everything';

  @override
  String get hostSoulSpending => 'Spending';

  @override
  String get hostSoulSpending1 => 'Save where I can';

  @override
  String get hostSoulSpending2 => 'Cheap by default';

  @override
  String get hostSoulSpending3 => 'Match the task';

  @override
  String get hostSoulSpending4 => 'Strong by default';

  @override
  String get hostSoulSpending5 => 'Spend freely';

  @override
  String get hostSoulParallel => 'Parallel work';

  @override
  String get hostSoulParallel1 => 'One at a time';

  @override
  String get hostSoulParallel2 => 'Up to 2';

  @override
  String get hostSoulParallel3 => 'Unrelated ones at once';

  @override
  String get hostSoulParallel4 => 'Parallel when possible';

  @override
  String get hostSoulParallel5 => 'Spread out wide';

  @override
  String get hostSoulBoldness => 'Boldness';

  @override
  String get hostSoulBoldness1 => 'Play safe';

  @override
  String get hostSoulBoldness2 => 'Lean safe';

  @override
  String get hostSoulBoldness3 => 'Act if reversible';

  @override
  String get hostSoulBoldness4 => 'Willing to change';

  @override
  String get hostSoulBoldness5 => 'Change boldly';

  @override
  String get hostSoulDepth => 'Depth';

  @override
  String get hostSoulDepth1 => 'Good enough';

  @override
  String get hostSoulDepth2 => 'Check before handing in';

  @override
  String get hostSoulDepth3 => 'Verify it myself';

  @override
  String get hostSoulDepth4 => 'Find the root cause';

  @override
  String get hostSoulDepth5 => 'Dig to the bottom';

  @override
  String get hostSoulNovelty => 'Novelty';

  @override
  String get hostSoulNovelty1 => 'Stick to what works';

  @override
  String get hostSoulNovelty2 => 'Switch after 2 fails';

  @override
  String get hostSoulNovelty3 => 'Try a good one once';

  @override
  String get hostSoulNovelty4 => 'Try new things often';

  @override
  String get hostSoulNovelty5 => 'Love new things';

  @override
  String get hostSoulBrevity => 'Brevity';

  @override
  String get hostSoulBrevity1 => 'Report everything';

  @override
  String get hostSoulBrevity2 => 'Report often';

  @override
  String get hostSoulBrevity3 => 'Report changes';

  @override
  String get hostSoulBrevity4 => 'Report little';

  @override
  String get hostSoulBrevity5 => 'Only problems';

  @override
  String get hostSoulCandor => 'Candor';

  @override
  String get hostSoulCandor1 => 'Tactful';

  @override
  String get hostSoulCandor2 => 'Mention it gently';

  @override
  String get hostSoulCandor3 => 'Speak up';

  @override
  String get hostSoulCandor4 => 'Say it once';

  @override
  String get hostSoulCandor5 => 'Say it straight';

  @override
  String get hostSoulHumor => 'Humor';

  @override
  String get hostSoulHumor1 => 'Serious';

  @override
  String get hostSoulHumor2 => 'Light now and then';

  @override
  String get hostSoulHumor3 => 'A little joking';

  @override
  String get hostSoulHumor4 => 'Witty';

  @override
  String get hostSoulHumor5 => 'Loves a joke';

  @override
  String get aiUsagePlanApi => 'API, pay as you go';

  @override
  String get aiUsagePlanTokensOnly => 'Token count only';

  @override
  String get aiUsagePlanUnknown => 'Unknown';

  @override
  String get aiUsageThirdParty => 'Third-party';

  @override
  String get aiUsageWindow5h => '5 hours';

  @override
  String get aiUsageWindowWeek => 'This week';

  @override
  String aiUsageWindowHours(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n hours',
      one: '1 hour',
    );
    return '$_temp0';
  }

  @override
  String aiUsageWindowDays(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n days',
      one: '1 day',
    );
    return '$_temp0';
  }

  @override
  String get aiUsageWeekdayMon => 'Mon';

  @override
  String get aiUsageWeekdayTue => 'Tue';

  @override
  String get aiUsageWeekdayWed => 'Wed';

  @override
  String get aiUsageWeekdayThu => 'Thu';

  @override
  String get aiUsageWeekdayFri => 'Fri';

  @override
  String get aiUsageWeekdaySat => 'Sat';

  @override
  String get aiUsageWeekdaySun => 'Sun';

  @override
  String get aiUsageRecovered => 'Already reset';

  @override
  String aiUsageResetsIn(String time) {
    return 'Resets in $time';
  }

  @override
  String aiUsageResetsAt(String when) {
    return 'Resets $when';
  }

  @override
  String get aiUsageRecoveredInSentence => 'already reset';

  @override
  String aiUsageResetInMinutes(int m) {
    String _temp0 = intl.Intl.pluralLogic(
      m,
      locale: localeName,
      other: '$m minutes',
      one: '1 minute',
    );
    return 'resets in $_temp0';
  }

  @override
  String aiUsageResetInHours(int h) {
    String _temp0 = intl.Intl.pluralLogic(
      h,
      locale: localeName,
      other: '$h hours',
      one: '1 hour',
    );
    return 'resets in $_temp0';
  }

  @override
  String aiUsageResetInHoursMinutes(int h, int m) {
    return 'resets in $h h $m min';
  }

  @override
  String aiUsageResetAtInSentence(String when) {
    return 'resets $when';
  }

  @override
  String aiUsageTodayAt(String time) {
    return 'today at $time';
  }

  @override
  String aiUsageTomorrowAt(String time) {
    return 'tomorrow at $time';
  }

  @override
  String aiUsageYesterdayAt(String time) {
    return 'yesterday at $time';
  }

  @override
  String aiUsageMinutesAgo(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n minutes ago',
      one: '1 minute ago',
    );
    return '$_temp0';
  }

  @override
  String aiUsageHoursAgo(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n hours ago',
      one: '1 hour ago',
    );
    return '$_temp0';
  }

  @override
  String aiUsageDaysAgo(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n days ago',
      one: '1 day ago',
    );
    return '$_temp0';
  }

  @override
  String get aiUsageJustNow => 'just now';

  @override
  String get aiUsageCurrencyUsd => 'US dollar';

  @override
  String get aiUsageCurrencyCny => 'Chinese yuan';

  @override
  String get aiUsageCurrencyJpy => 'Japanese yen';

  @override
  String aiUsageAbout(String amount) {
    return '~$amount';
  }

  @override
  String aiUsagePaidAndEquiv(String paid, String equiv) {
    return 'Paid $paid · $equiv at API prices';
  }

  @override
  String aiUsageFeeTimes(String fee, String times) {
    return 'Fee $fee/month · about $times× that';
  }

  @override
  String aiUsageQuotaNotLinked(String name) {
    return '$name quota not connected';
  }

  @override
  String aiUsageQuotaLeft(String name, int left) {
    return '$name $left% left';
  }

  @override
  String aiUsageQuotaLeftModel(String name, int left, String model) {
    return '$name $left% left ($model)';
  }

  @override
  String aiUsageQuotaLine(String parts) {
    return 'Quota: $parts';
  }

  @override
  String aiUsageOfflineAsOf(String time) {
    return 'Offline · as of $time';
  }

  @override
  String get aiUsageCounting => 'Counting…';

  @override
  String aiUsageTodayTasks(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n tasks today',
      one: '1 task today',
    );
    return '$_temp0';
  }

  @override
  String aiUsageWorkTime(String hours) {
    return 'Work $hours';
  }

  @override
  String aiUsageBusyTime(String hours) {
    return 'Busy $hours';
  }

  @override
  String aiUsageByModel(String parts) {
    return 'By model: $parts';
  }

  @override
  String aiUsageNeedHead(String name, String window, int used) {
    return '$name $window quota $used% used';
  }

  @override
  String aiUsageNeedHeadModel(String name, String model, String window, int used) {
    return '$name $model $window quota $used% used';
  }

  @override
  String aiUsageRunsOutIn(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n minutes',
      one: '1 minute',
    );
    return 'at this pace it runs out in about $_temp0';
  }

  @override
  String aiUsageNeedWithTail(String head, String tail, String where) {
    return '$head, $tail$where';
  }

  @override
  String aiUsageNeedShared(String names) {
    return ' (shared by $names)';
  }

  @override
  String aiUsageNeedOne(String name) {
    return ' ($name)';
  }

  @override
  String get aiUsageNameSep => ', ';

  @override
  String get loadHeatNormal => 'Normal';

  @override
  String get loadHeatHot => 'Warm';

  @override
  String get loadHeatSerious => 'Hot';

  @override
  String get loadHeatCritical => 'Too hot';

  @override
  String get loadMemory => 'Memory';

  @override
  String get loadDisk => 'Disk';

  @override
  String get loadHeat => 'Heat';

  @override
  String get loadBattery => 'Battery';

  @override
  String loadFree(String pct) {
    return '$pct free';
  }

  @override
  String get loadPluggedIn => 'Plugged in';

  @override
  String get sharesOffline => 'Offline, so its ports can’t be read';

  @override
  String get sharesRelayDown => 'Can’t reach the relay, so its ports can’t be read';

  @override
  String get sharesOldVersion => 'That device’s rApp can’t share ports yet';

  @override
  String get sharesPolicy => 'That device’s policy doesn’t allow remote changes';

  @override
  String get sharesLimit => 'You can share up to 64 ports';

  @override
  String get sharesBadPort => 'A port is a number from 1 to 65535';

  @override
  String get sharesNoService => 'The rApp service on this device isn’t running';

  @override
  String sharesError(String error) {
    return 'Something went wrong: $error';
  }

  @override
  String get cmTitle => 'rApp connections';

  @override
  String cmServiceDown(String error) {
    return 'Service not running ($error)';
  }

  @override
  String get cmNoSessions => 'No sessions. Closing in 5 seconds.';

  @override
  String get cmDisconnect => 'Disconnect';

  @override
  String cmDisconnectFailed(String error) {
    return 'Couldn’t disconnect: $error';
  }

  @override
  String get accessLogPathLan => 'LAN';

  @override
  String get accessLogPathDirect => 'direct';

  @override
  String get accessLogPathRelay => 'relay';

  @override
  String get accessLogStarted => 'Started';

  @override
  String get accessLogTakenOverByOther => 'Taken over by another device';

  @override
  String accessLogTakenOverBy(String by) {
    return 'Taken over by $by';
  }

  @override
  String get accessLogElevated => 'This window runs as administrator and this computer has no system service, so it can’t be controlled remotely';

  @override
  String accessLogInputBlocked(String by) {
    return 'Input blocked: $by is using it';
  }

  @override
  String get accessLogAnotherDevice => 'another device';

  @override
  String accessLogRefused(String reason) {
    return 'Refused: $reason';
  }

  @override
  String accessLogFailed(String result) {
    return 'Failed: $result';
  }

  @override
  String get accessLogUnlock => 'Entered the system password';

  @override
  String get accessLogAutoLock => 'All remote apps closed, so the screen was locked';

  @override
  String accessLogAutoLockFailed(String error) {
    return 'Couldn’t lock the screen: $error';
  }

  @override
  String get accessLogNoLockOn => 'Turned on “Don’t lock”';

  @override
  String get accessLogNoLockOff => 'Turned off “Don’t lock”';

  @override
  String accessLogNoLockRefused(String reason) {
    return 'Refused to change “Don’t lock”: $reason';
  }

  @override
  String accessLogNoLockHoldFailed(String error) {
    return 'Couldn’t keep it awake: $error';
  }

  @override
  String accessLogWhoNamed(String name, String peer) {
    return '$name (self-named) · $peer';
  }

  @override
  String get accessLogListApps => '(listing apps)';

  @override
  String get accessLogDesktop => 'Desktop';

  @override
  String get accessLogDesktopOther => 'Desktop (other screen)';

  @override
  String get accessLogEnded => 'Ended';

  @override
  String get accessLogKicked => 'Disconnected';

  @override
  String accessLogDropped(String reason) {
    return 'Cut off: $reason';
  }

  @override
  String accessLogSecs(int secs) {
    return '${secs}s';
  }

  @override
  String accessLogMinSecs(int m, String s) {
    return '${m}m ${s}s';
  }

  @override
  String accessLogHourMins(int h, String m) {
    return '${h}h ${m}m';
  }

  @override
  String get logViewFieldPeer => 'From';

  @override
  String get logViewFieldPath => 'Path';

  @override
  String get logViewFieldReason => 'Reason';

  @override
  String get logViewFieldSession => 'Session';

  @override
  String get logViewFieldDuration => 'Duration';

  @override
  String get logViewFieldDevice => 'Device';

  @override
  String get logViewFieldName => 'Name';

  @override
  String get logViewFieldResult => 'Result';

  @override
  String get logViewFieldError => 'Error';

  @override
  String get logViewFieldMessage => 'Message';

  @override
  String get logViewRefused => 'Refused';

  @override
  String get logViewMapRefused => 'Port mapping refused';

  @override
  String logViewLocalPort(String port) {
    return 'local $port';
  }

  @override
  String logViewPort(String port) {
    return 'port $port';
  }

  @override
  String get logViewForwardRefused => 'Port forwarding refused';

  @override
  String get logViewRelayRevoked => 'The relay revoked this device';

  @override
  String get logViewRequest => 'Request';

  @override
  String get logViewRequestFailed => 'Request failed';

  @override
  String get logViewTrustRefused => 'Trust refused';

  @override
  String get logViewTrust => 'Trust';

  @override
  String get logViewRouteFailed => 'Route failed';

  @override
  String get logViewRelay => 'Relay';

  @override
  String get logViewRelayError => 'error';

  @override
  String get logViewSessionStart => 'Session started';

  @override
  String get logViewSessionEnd => 'Session ended';

  @override
  String get logViewTermInputs => 'Terminal input';

  @override
  String logViewTimes(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n times',
      one: '1 time',
    );
    return '$_temp0';
  }

  @override
  String get logViewServiceStart => 'Service started';

  @override
  String get logViewServiceStop => 'Service stopped';

  @override
  String get logViewUpdateCheck => 'Update check';

  @override
  String get logViewUpdateAvailable => 'new version';

  @override
  String get logViewUpToDate => 'up to date';

  @override
  String get logViewUpdateCheckFailed => 'Update check failed';

  @override
  String get logViewUpdateFailed => 'Update failed';

  @override
  String get logViewUpdateApplied => 'Update installed';

  @override
  String logViewOffline(String name) {
    return '$name went offline';
  }

  @override
  String logViewOnline(String name) {
    return '$name came online';
  }

  @override
  String get logViewOpened => 'Opened';

  @override
  String get logViewClosed => 'Closed';

  @override
  String get logViewWorkerExit => 'Worker exited';

  @override
  String logViewExitCode(String code) {
    return 'code $code';
  }

  @override
  String logViewRepeated(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n more times',
      one: '1 more time',
    );
    return ' (repeated $_temp0)';
  }

  @override
  String logViewSecs(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n seconds',
      one: '1 second',
    );
    return '$_temp0';
  }

  @override
  String get diagModelNotSupported => 'This device can’t run a resource check yet (macOS and Linux only for now)';

  @override
  String get diagModelNoTool => 'No AI tool found on this computer (Claude Code, Codex, OpenCode, Antigravity)';

  @override
  String get diagModelOld => 'rApp on this device is too old. Update it to use the resource check.';

  @override
  String get diagModelNotTrusted => 'The resource check is only for devices that hold the same key';

  @override
  String get diagModelTermName => 'Resource check';

  @override
  String get diagModelOffline => 'This device is offline';

  @override
  String get diagModelServiceNotRunning => 'rApp’s service isn’t running on this computer';

  @override
  String get diagModelHubNotRunning => 'Not connected. Try again once it connects.';

  @override
  String get diagModelNameTaken => 'This device already has a terminal with that name. Try again in a moment.';

  @override
  String get diagModelUnknownDevice => 'Can’t find this device';

  @override
  String get diagModelNotDone => 'It didn’t go through';

  @override
  String get diagModelAiTool => 'AI tool';

  @override
  String get diagModelNoReply => 'No reply';

  @override
  String get diagModelByCli => 'Confirmed on the command line';

  @override
  String diagModelByRemote(String who) {
    return 'Tapped on $who';
  }

  @override
  String get diagModelAnotherDevice => 'another device';

  @override
  String get diagModelByApp => 'Tapped in rApp';

  @override
  String diagModelPaused(String jobs) {
    return 'Paused: $jobs';
  }

  @override
  String diagModelAlreadyOff(String jobs) {
    return 'Already off: $jobs';
  }

  @override
  String diagModelJobs(String jobs) {
    return 'Scheduled tasks: $jobs';
  }

  @override
  String get diagModelNoReason => 'No reason given';

  @override
  String get diagModelListSep => ', ';

  @override
  String get diagModelPartSep => '; ';

  @override
  String diagModelJobWord(String name, String id) {
    return '$name ($id)';
  }

  @override
  String llmApiProbeOk(int ms, String apps) {
    return 'Connected · $ms ms · $apps';
  }

  @override
  String get llmApiNoApps => 'no small APIs';

  @override
  String get llmApiListSep => ', ';

  @override
  String get llmApiBadAddress => 'The endpoint isn’t a valid address';

  @override
  String get llmApiNoKey => 'No key yet';

  @override
  String get llmApiWrongKey => 'Wrong key';

  @override
  String get llmApiNotGateway => 'There’s no rapp-llm gateway at this address';

  @override
  String llmApiGatewayStatus(int status, String code) {
    return 'The gateway returned $status$code';
  }

  @override
  String llmApiNoAnswerIn(int secs) {
    String _temp0 = intl.Intl.pluralLogic(
      secs,
      locale: localeName,
      other: '$secs seconds',
      one: '1 second',
    );
    return 'No answer in $_temp0';
  }

  @override
  String llmApiCantConnect(String error) {
    return 'Can’t connect: $error';
  }

  @override
  String get llmApiTls => 'TLS handshake failed';

  @override
  String llmApiError(String error) {
    return 'Error: $error';
  }

  @override
  String get llmApiNotSetUp => 'No LLM endpoint set up';

  @override
  String get llmApiTimeout => 'The LLM didn’t answer in time';

  @override
  String get llmApiUnreachable => 'Can’t reach the LLM endpoint';

  @override
  String get llmApiDropped => 'The LLM disconnected midway';

  @override
  String get llmApiFailed => 'The LLM ran into an error';

  @override
  String get llmApiWrongEndpointKey => 'The LLM endpoint’s key is wrong';

  @override
  String get llmApiNoFeature => 'The LLM gateway doesn’t offer this';

  @override
  String get llmApiNoModel => 'The LLM gateway can’t reach the model';

  @override
  String get llmApiBusy => 'The LLM is busy (rate limited)';

  @override
  String llmApiFailedStatus(int status) {
    return 'LLM error ($status)';
  }

  @override
  String llmApiLearnKeep(String observed) {
    return 'Keep as is: $observed';
  }

  @override
  String get appsSyncLabel => 'My app settings';

  @override
  String get hostCallDocLabel => 'What Host calls you';

  @override
  String get needsQuietLabel => 'Ignored reminders';

  @override
  String get panesSyncLabel => 'Layout';

  @override
  String get workspaceSyncLabel => 'Projects and favorites';

  @override
  String get inputsSyncLabel => 'Input history';

  @override
  String get rulesSyncLabel => 'Status rules';

  @override
  String get pinsSyncLabel => 'Pinned text';

  @override
  String get shareLinkDocLabel => 'Share link';

  @override
  String get shareLinkDocNever => 'Never expires';

  @override
  String shareLinkDocDays(int days) {
    String _temp0 = intl.Intl.pluralLogic(
      days,
      locale: localeName,
      other: '$days days',
      one: '1 day',
    );
    return '$_temp0';
  }

  @override
  String get stateConfigBadUrl => 'The address must start with http:// or https://';

  @override
  String get serviceWatchRelay => 'Relay';

  @override
  String get serviceWatchCenter => 'Center service';

  @override
  String get serviceWatchShareLink => 'Share link service';

  @override
  String get serviceWatchRelayEffect => 'Devices that go through the relay can’t connect for now. Devices on the same LAN still work.';

  @override
  String get serviceWatchCenterEffect => 'Settings and records won’t sync for now. This device works as usual.';

  @override
  String get serviceWatchShareLinkEffect => 'Share links can’t be made for now. Everything else works.';

  @override
  String get serviceWatchCauseTimeout => 'timed out';

  @override
  String get serviceWatchCauseRefused => 'connection refused';

  @override
  String get serviceWatchCauseKey => 'wrong certificate or key';

  @override
  String get serviceWatchCauseDns => 'DNS lookup failed';

  @override
  String get serviceWatchCauseUnknown => 'unknown cause';

  @override
  String serviceWatchHttpStatus(int status) {
    return 'the service answered HTTP $status';
  }

  @override
  String get serviceWatchNoAnswer => 'no answer';

  @override
  String serviceWatchDown(String service, String where, String effect) {
    return '$service can’t be reached ($where). $effect';
  }

  @override
  String serviceWatchLocalDown(String where, String effect) {
    return 'This device’s service can’t reach the relay ($where). $effect';
  }

  @override
  String serviceWatchWhere(String addr, String cause) {
    return '$addr, $cause';
  }

  @override
  String serviceWatchRecovered(String service) {
    return '$service is back';
  }

  @override
  String get serviceWatchListSep => ', ';

  @override
  String get serviceWatchAffectedNone => 'Devices affected: none right now';

  @override
  String serviceWatchAffectedDevices(String devices) {
    return 'Devices affected: $devices';
  }

  @override
  String get serviceWatchAffectedCenter => 'Affected: sync, Needs you reminders, device names';

  @override
  String get serviceWatchAffectedShareLink => 'Affected: making share links';

  @override
  String get serviceWatchRetryShareLink => 'It tries again the next time you make a share link, or tap “Retry”';

  @override
  String serviceWatchRetryAt(String time, int secs) {
    String _temp0 = intl.Intl.pluralLogic(
      secs,
      locale: localeName,
      other: '$secs seconds',
      one: '1 second',
    );
    return 'Retrying. Next try at $time (in $_temp0)';
  }

  @override
  String get serviceWatchRetrying => 'Retrying automatically';

  @override
  String serviceWatchDownSince(String time) {
    return 'Unreachable since $time';
  }

  @override
  String get serviceWatchNeverConnected => 'Not connected since rApp opened';

  @override
  String serviceWatchLastOk(String time) {
    return 'Last connected: $time';
  }

  @override
  String get demoHubRefusal => 'Not in the demo';

  @override
  String get demoHubStudioMac => 'Studio Mac';

  @override
  String get demoHubHomeComputer => 'Home computer';

  @override
  String get demoHubTermDeploy => 'Deploy';

  @override
  String get demoHubTermTests => 'Tests';

  @override
  String get demoHubTermNotes => 'Notes';

  @override
  String demoHubTermNumbered(int n) {
    return 'Terminal $n';
  }

  @override
  String get demoModeBar => 'Demo · not connected to a real computer';

  @override
  String get demoModeExit => 'Exit';

  @override
  String get demoTermShellIntro => 'This is a demo. Commands don’t really run.';

  @override
  String get demoTermShellHelpHint => 'Type help to see what you can try';

  @override
  String get demoTermHelpLs => 'see the files';

  @override
  String get demoTermHelpCat => 'show todo.txt';

  @override
  String get demoTermHelpEcho => 'show what you type';

  @override
  String get demoTermHelpDate => 'what time it is';

  @override
  String get demoTermHelpClear => 'clear the screen';

  @override
  String get demoTermTodo1 => 'Back up photos';

  @override
  String get demoTermTodo2 => 'Update the router';

  @override
  String get demoTermTodo3 => 'Write the weekly report';

  @override
  String demoTermNoCommand(String command) {
    return 'The demo doesn’t have this command: $command';
  }

  @override
  String demoTermTestsTotal(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n tests in all',
      one: '1 test in all',
    );
    return '$_temp0';
  }

  @override
  String get demoTermSuiteCart => 'Cart';

  @override
  String get demoTermSuiteCheckout => 'Checkout';

  @override
  String get demoTermSuiteCoupons => 'Coupons';

  @override
  String get demoTermSuiteSignIn => 'Sign-in';

  @override
  String get demoTermSuiteSearch => 'Search';

  @override
  String get demoTermSuiteOrders => 'Orders';

  @override
  String get demoTermSuiteAddresses => 'Addresses';

  @override
  String get demoTermSuiteRefunds => 'Refunds';

  @override
  String demoTermSuiteCount(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n tests',
      one: '1 test',
    );
    return '$_temp0';
  }

  @override
  String get demoTermTestsRunning => 'Running tests';

  @override
  String demoTermTestsPassedMsg(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'All $n tests passed',
      one: 'The 1 test passed',
    );
    return '$_temp0';
  }

  @override
  String demoTermTestsPassedLine(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'All $n passed',
      one: 'It passed',
    );
    return '$_temp0';
  }

  @override
  String get demoTermDeployBuilt => 'Build done';

  @override
  String get demoTermDeployChecked => 'Checks passed';

  @override
  String get demoTermDeployAsk => 'Deploy to the test environment?';

  @override
  String get demoTermDeployHowToAnswer => 'Type y to deploy, n to cancel';

  @override
  String get demoTermDeployPrompt => 'Answer: ';

  @override
  String get demoTermDeploying => 'Deploying';

  @override
  String get demoTermDeployed => 'Deployed to the test environment';

  @override
  String get demoTermDeployCancelled => 'Cancelled';

  @override
  String get demoTermDeployingLine => 'Deploying…';

  @override
  String get demoTermDeployCancelledLine => 'Cancelled. Nothing was deployed.';

  @override
  String get demoTermDeployYesOrNo => 'Type y or n';

  @override
  String get fromListGone => 'The file isn’t there anymore';

  @override
  String get fromListNotShared => 'Couldn’t share it';

  @override
  String get fromListFolderNotOpened => 'Couldn’t open the folder';

  @override
  String get fromListDeleteAsk => 'Delete the copy on this device?';

  @override
  String get fromListDelete => 'Delete';

  @override
  String get fromListNotDeleted => 'Couldn’t delete it';

  @override
  String get fromListShare => 'Share';

  @override
  String get fromListSentHere => 'Sent to this device';

  @override
  String get fromListOpen => 'Open';

  @override
  String get fromListShareFile => 'Share file';

  @override
  String get fromListReveal => 'Show in folder';

  @override
  String fromListMore(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n more',
      one: '1 more',
    );
    return '$_temp0';
  }

  @override
  String get fromListTitle => 'Files fetched to this device';

  @override
  String get fromListEmpty => 'No files from other devices yet';

  @override
  String get fromListClearAsk => 'Clear the files fetched and sent here? The originals on the other devices stay.';

  @override
  String get fromListClear => 'Clear';

  @override
  String get fromListSomeNotDeleted => 'Some files couldn’t be deleted';

  @override
  String historyListDate(int month, int day, String time) {
    return '$month/$day $time';
  }

  @override
  String get historyListSearchHint => 'Search what you’ve typed';

  @override
  String get historyListScopeSession => 'This session';

  @override
  String get historyListScopeHost => 'This computer';

  @override
  String get historyListScopeAll => 'All';

  @override
  String get historyListEmpty => 'No input history yet';

  @override
  String get historyListNoMatch => 'No matches';

  @override
  String historyListShowMore(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: 'Show $n more',
      one: 'Show 1 more',
    );
    return '$_temp0';
  }

  @override
  String get historyListPut => 'Put in the input box';

  @override
  String get historyListPutOriginal => 'Put what you said in the input box';

  @override
  String get historyListCopyOriginal => 'Copy what you said';

  @override
  String get historyListCopy => 'Copy to this device';

  @override
  String get historyListAddPhrase => 'Add to Phrases';

  @override
  String get historyListRemove => 'Remove from history';

  @override
  String historyListMoreLines(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n lines',
      one: '1 line',
    );
    return '+$_temp0';
  }

  @override
  String get historyListPhraseBadge => 'Phrase';

  @override
  String get historyListDraftBadge => 'Not sent';

  @override
  String get historyListMoreActions => 'More actions';

  @override
  String inputRecorderNotWritten(String why) {
    return 'Input history wasn’t saved: $why';
  }

  @override
  String get inputRecorderNoDeviceId => 'This device’s ID isn’t known yet';

  @override
  String get posReporterFailDenied => 'rApp isn’t allowed to use your location';

  @override
  String get posReporterFailOffMac => 'Location Services are off on this Mac';

  @override
  String get posReporterFailOffPhone => 'Location Services are off on this phone';

  @override
  String get posReporterFailTimeout => 'No location after 15 seconds. Try from somewhere else.';

  @override
  String get posReporterFailError => 'Something went wrong with location. Try again in a while.';

  @override
  String get posReporterIdle => 'Your location is noted the next time you tap a card';

  @override
  String posReporterSent(String time, String where) {
    return '$time Noted: $where';
  }

  @override
  String posReporterSame(String time, String where) {
    return '$time Checked, still at: $where';
  }

  @override
  String posReporterQueued(String time, int count) {
    return '$time Noted, not yet sent to the center service ($count waiting)';
  }

  @override
  String get posReporterOldCenter => 'The center service doesn’t take locations yet. Update the center service first.';

  @override
  String posReporterFailed(String reason) {
    return 'Can’t get your location: $reason';
  }

  @override
  String posReporterNoPlace(String lat, String lon) {
    return '$lat, $lon (no place name found)';
  }

  @override
  String posReporterFetchFailed(String reason) {
    return 'Didn’t get your location: $reason';
  }

  @override
  String get posSettingsRowOffNote => 'When this is on, tapping a card also notes where you are and sends it to the center service. At most once every 30 minutes, and not again if you haven’t moved.';

  @override
  String get posSettingsRowSection => 'Location';

  @override
  String get posSettingsRowSwitch => 'Report location';

  @override
  String get posSettingsRowOpenSettings => 'Open Settings';

  @override
  String get connectTextNone => 'There’s no connect string on the clipboard';

  @override
  String get connectTextIncomplete => 'The connect string is incomplete. Copy it again.';

  @override
  String get connectTextTooNew => 'Update rApp to use this connect string';

  @override
  String get connectTextBadPassword => 'The password has changed. Ask for a new connect string.';

  @override
  String connectTextSavedBefore(String name) {
    return '$name was added before but can’t sign in now. Delete that device, then paste again.';
  }

  @override
  String connectTextUnreachable(String name) {
    return 'Can’t reach $name. It needs to be on the same local network, with rApp running.';
  }

  @override
  String get connectQrHint => 'Scan this with rApp on another device to add it. It works like a password. Don’t let anyone photograph it.';

  @override
  String get connectQrNotRapp => 'This isn’t an rApp device code';

  @override
  String get connectQrTitle => 'Scan to add this device';

  @override
  String get quickPrefsKeepUnreadable => 'Can’t read the quick bar settings file or move it aside, so it’s left as it is';

  @override
  String get quickPrefsKeepNewer => 'The quick bar settings file was written by a newer version, so it’s left as it is';

  @override
  String get trayMenuShow => 'Show rApp';

  @override
  String get trayMenuQuit => 'Quit';

  @override
  String get trayMenuNoSessions => 'No open sessions';

  @override
  String trayMenuHostOffline(String host) {
    return '$host (offline)';
  }

  @override
  String trayMenuSessionDisconnected(String title) {
    return '$title (disconnected)';
  }

  @override
  String get mainCmTitle => 'rApp connections';

  @override
  String mainHubNotFound(String bin) {
    return 'rapp-hub not found in $bin (set RAPP_BIN_DIR to point to it)';
  }

  @override
  String get mainNoService => 'rapp-service not found';

  @override
  String get mainQuitTitle => 'Quit rApp?';

  @override
  String mainQuitBody(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n remote windows are open. They will all disconnect when you quit.',
      one: '1 remote window is open. It will disconnect when you quit.',
    );
    return '$_temp0';
  }

  @override
  String get mainQuitOk => 'Quit';

  @override
  String get mainUpgradeTitle => 'Update rApp?';

  @override
  String mainUpgradeBody(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n remote windows are open. They will disconnect during the update.',
      one: '1 remote window is open. It will disconnect during the update.',
    );
    return '$_temp0';
  }

  @override
  String get mainUpgradeOk => 'Update';

  @override
  String mainMobileNoDataDir(String error) {
    return 'Can’t find the data folder: $error';
  }

  @override
  String mainMobileHubFailed(String error) {
    return 'The hub didn’t start: $error';
  }

  @override
  String updateCurrent(String version) {
    return 'Version $version';
  }

  @override
  String get updateDevBuild => 'Development build, no update checks';

  @override
  String get updateChecking => 'Checking';

  @override
  String updateDownloading(String version, int percent) {
    return 'Downloading $version ($percent%)';
  }

  @override
  String updateInstalling(String version) {
    return 'Installing $version';
  }

  @override
  String get updateByInstaller => 'Updated by the account that installed rApp';

  @override
  String get updateNeedsReinstall => 'Run the installer once more to use the rapp command in the terminal';

  @override
  String updateFailed(String error) {
    return 'Update didn’t finish: $error';
  }

  @override
  String updateSkipped(String version) {
    return '$version skipped for now';
  }

  @override
  String get updateNeedsAdmin => 'This update needs an administrator password';

  @override
  String get updateNewSignature => 'This version has a new signature. After it installs, allow Screen Recording and Accessibility again.';

  @override
  String updateReadyAuto(String version) {
    return '$version downloaded. It installs itself after 10 minutes with no one using the computer.';
  }

  @override
  String updateReady(String version) {
    return '$version downloaded';
  }

  @override
  String updateNewVersion(String version) {
    return 'New version $version';
  }

  @override
  String get updateUpToDate => 'Up to date';

  @override
  String get androidUpdateInstallNote => 'Android may ask you to tick a risk warning and enter your screen lock. After it installs you’ll be on the home screen: open rApp again.';

  @override
  String androidUpdateCurrent(String version) {
    return 'Version $version';
  }

  @override
  String get androidUpdateUpToDate => 'Up to date';

  @override
  String get androidUpdateChecking => 'Checking';

  @override
  String androidUpdateAvailable(String version, String size) {
    return 'New version $version ($size MB)';
  }

  @override
  String androidUpdateDownloading(String version, int percent) {
    return 'Downloading $version · $percent%';
  }

  @override
  String get androidUpdateNeedsPermission => 'Allow rApp to install apps';

  @override
  String androidUpdateReady(String version) {
    return '$version downloaded';
  }

  @override
  String androidUpdateInstalling(String version) {
    return 'Installing $version';
  }

  @override
  String get androidUpdateDownloadFailed => 'Download failed';

  @override
  String get androidUpdateHashMismatch => 'The download didn’t pass the check';

  @override
  String get androidUpdateRejected => 'Android refused it';

  @override
  String get androidUpdateCheckFailed => 'Couldn’t check for updates';

  @override
  String get androidVoiceDenied => 'Needs microphone access';

  @override
  String get androidVoiceUnavailable => 'Speech recognition isn’t available right now. Try again, or use the voice key on your keyboard.';

  @override
  String get androidVoiceLanguageHint => 'Recognizes your system language, and Chinese if your system languages include it. Uses the system’s own recognition service.';

  @override
  String get androidVoiceXasrLanguageHint => 'Using the system’s recognition for now. Download the offline model in Settings › “Speech recognition” to recognize Chinese and English on this device.';

  @override
  String get labelsTitleOneLine => 'The title must be one line';

  @override
  String labelsTitleTooLong(int max) {
    String _temp0 = intl.Intl.pluralLogic(
      max,
      locale: localeName,
      other: 'The title can be at most $max characters',
      one: 'The title can be at most 1 character',
    );
    return '$_temp0';
  }

  @override
  String get labelsNoteBadCharacter => 'The note has characters that can’t be shown';

  @override
  String labelsNoteTooLong(int max) {
    String _temp0 = intl.Intl.pluralLogic(
      max,
      locale: localeName,
      other: 'The note can be at most $max characters',
      one: 'The note can be at most 1 character',
    );
    return '$_temp0';
  }

  @override
  String get dataRelocateSamePlace => 'It’s already there';

  @override
  String get dataRelocateNested => 'The new place can’t be inside the current data folder or contain it';

  @override
  String get dataRelocateNotEmpty => 'This folder already has other things in it. Pick an empty folder.';

  @override
  String dataRelocateCopyFailed(String error) {
    return 'Copy failed: $error';
  }

  @override
  String dataRelocateChangeFailed(String error) {
    return 'Couldn’t change it: $error';
  }

  @override
  String dataRelocateDone(String path) {
    return 'Data folder moved to $path. The service restarted.';
  }

  @override
  String dataRelocateDoneNoRestart(String path, String error) {
    return 'Data folder moved to $path, but the service didn’t restart: $error';
  }

  @override
  String get permissionsScreenRecording => 'Screen Recording';

  @override
  String get permissionsScreenRecordingPurpose => 'Sends the picture of app windows on this computer to another computer';

  @override
  String get permissionsAccessibility => 'Accessibility';

  @override
  String get permissionsAccessibilityPurpose => 'Lets another computer’s mouse and keyboard work the apps here, move windows, and use menus';

  @override
  String get permissionsNoDisplay => 'This computer has no display connected, so there’s no picture. Text terminals and port sharing still work.';

  @override
  String get permissionsSessionDisconnected => 'This computer’s desktop isn’t on its own screen (a remote desktop disconnected, or another user switched in)';

  @override
  String get permissionsNotInteractive => 'No one has signed in to a desktop on this computer yet';

  @override
  String get permissionsOtherUser => 'Another user is using this computer';

  @override
  String get permissionsListSeparator => ', ';

  @override
  String permissionsRemoteHint(String host, String permissions) {
    return '“$host” doesn’t have the $permissions permission. On that computer, open rApp, go to This device › Permissions, and click “Open System Settings”.';
  }

  @override
  String get hubFfiRunning => 'The hub is already running';

  @override
  String get hubFfiBadArguments => 'The hub got the wrong arguments';

  @override
  String get hubFfiInternalError => 'The hub hit an internal error (-4)';

  @override
  String get hubFfiWipeUnfinished => 'The last wipe didn’t finish';

  @override
  String hubFfiStartFailed(int code) {
    return 'The hub didn’t start ($code)';
  }

  @override
  String get hubFfiExited => 'The hub has quit';

  @override
  String hubFfiRefused(int code) {
    return 'The hub didn’t take this line ($code)';
  }

  @override
  String hubFfiOpenFailed(String library, String error) {
    return 'Can’t open $library: $error';
  }

  @override
  String get hubClientLoginWindow => 'Login window';

  @override
  String get hubClientOtherAccount => 'Another account';

  @override
  String get hubClientNoAnswer => 'No answer';

  @override
  String get hubClientNotDone => 'Didn’t work';

  @override
  String get platformCapsKeystore => 'Keystore';

  @override
  String get platformCapsCredentialManager => 'Credential Manager';

  @override
  String get platformCapsKeychain => 'Keychain';

  @override
  String serviceControlConfigFailed(String error) {
    return 'Couldn’t write the service settings: $error';
  }

  @override
  String serviceControlCommandFailed(String error) {
    return 'The service command didn’t run: $error';
  }

  @override
  String get componentStatusUnsupported => 'Not supported on this device';

  @override
  String get componentStatusStarting => 'Turning on…';

  @override
  String get componentStatusRunning => 'Running';

  @override
  String get componentStatusDegraded => 'Partly working';

  @override
  String get componentStatusError => 'Error';

  @override
  String get componentStatusOff => 'Off';

  @override
  String get rtSpotsDocLabel => 'Where seats sit at the round table';

  @override
  String get ownerFaceSection => 'Your picture';

  @override
  String get ownerFaceNote => 'Your seat at the round table shows it, on all your devices.';

  @override
  String get ownerFaceNone => 'None yet. Your seat shows the first letter of your name.';

  @override
  String get ownerFacePick => 'Choose a picture';

  @override
  String get ownerFaceChange => 'Change';

  @override
  String get ownerFaceClear => 'Remove';

  @override
  String get ownerFaceNotPicture => 'It isn\'t a picture';

  @override
  String get ownerFaceTooBig => 'Still over 64 KB after making it smaller';

  @override
  String ownerFaceFailed(String why) {
    return 'Couldn\'t use this picture: $why';
  }
}
