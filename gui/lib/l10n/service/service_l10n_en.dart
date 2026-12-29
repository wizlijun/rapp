// ignore: unused_import
import 'package:intl/intl.dart' as intl;
import 'service_l10n.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class ServiceL10nEn extends ServiceL10n {
  ServiceL10nEn([String locale = 'en']) : super(locale);

  @override
  String get serviceBusy => 'Busy right now. Try again in a moment.';

  @override
  String get serviceJoin => '; ';

  @override
  String get svcCompBadConfig => 'The settings have an error. Running on the defaults for now.';

  @override
  String get svcCompHostBadConfig => 'The settings have an error. The Host does nothing until they are fixed.';

  @override
  String get svcCompNoRules => 'The Host’s settings file is missing and could not be put back.';

  @override
  String get svcCompFixNoRules => 'Check that the Host folder is there and can be written to. Or run rapp host init in the Host folder.';

  @override
  String get svcCompPatrolFailed => 'The patrol ran into an error. The Host has been told.';

  @override
  String get svcCompPatrolSlow => 'This patrol did not finish. The Host’s files are too slow to read.';

  @override
  String get svcCompCronFailed => 'The scheduled tasks file cron.json cannot be read or is wrong. Scheduled tasks are paused.';

  @override
  String svcCompUnknownPerms(String prog) {
    return 'rApp cannot read the permission settings of $prog, so it did not check whether it acts without asking you.';
  }

  @override
  String get svcCompAllowAll => 'The program is set to do everything without asking you. Change that back, then start it.';

  @override
  String get svcCompClaudeNoSandbox => 'Claude Code for the Host has its sandbox off, so it could approve its own jobs. Turn the sandbox on, then start it.';

  @override
  String svcCompFixClaudeSandbox(String file) {
    return 'In $file, set sandbox.enabled to true (add it if it is not there).';
  }

  @override
  String svcCompFixClaudeSandboxOff(String file) {
    return 'In $file, set sandbox.enabled to true.';
  }

  @override
  String get svcCompFixClaudeSandboxInline => 'In the start command\'s --settings, set sandbox.enabled to true.';

  @override
  String svcCompClaudeNoSandboxTools(String tools) {
    return 'This Linux machine does not have $tools, so Claude Code for the Host cannot use its sandbox and could approve its own jobs. Install them, then start it.';
  }

  @override
  String svcCompFixInstallSandboxTools(String cmd) {
    return 'On this machine, run $cmd';
  }

  @override
  String svcCompFixDropFlag(String flag) {
    return 'Remove $flag from the start command.';
  }

  @override
  String svcCompFixClaudeBypass(String file) {
    return 'In $file, do not set permissions.defaultMode to bypassPermissions.';
  }

  @override
  String svcCompFixCodexFull(String file) {
    return 'In $file, do not set sandbox_mode to danger-full-access.';
  }

  @override
  String svcCompFixDshFull(String file) {
    return 'In $file, do not set defaultPreset to danger-full-access. Typing /permission workspace-write in dsh-tui also works.';
  }

  @override
  String svcCompFixAgyUnreadable(String file) {
    return 'The file that --settings points to in the start command ($file) cannot be read. Point it to one that can.';
  }

  @override
  String svcCompFixAgyAlways(String file) {
    return 'In $file, do not set toolPermission to always-proceed.';
  }

  @override
  String get svcCompFixAgyInline => 'In the --settings of the start command, do not set toolPermission to always-proceed.';

  @override
  String get svcCompOsascript => 'The Host can press keys to click “Allow” for you. Better turn this off.';

  @override
  String get svcCompFixOsascript => 'Add Bash(osascript *) to permissions.deny in the Host’s .claude/settings.json.';

  @override
  String svcCompCodexDefault(String model) {
    return 'The Host’s codex cannot use the default model $model.';
  }

  @override
  String svcCompFixCodexDefault(String example) {
    return 'Name a model in the start command in Host settings, for example: codex -m $example';
  }

  @override
  String svcCompLoginAgain(String tool) {
    return 'The Host’s $tool needs to sign in again.';
  }

  @override
  String svcCompLoginPage(String tool) {
    return 'The Host’s $tool is stuck at its sign-in page.';
  }

  @override
  String get svcCompFixLoginPage => 'Sign in from the Host’s terminal.';

  @override
  String svcCompFixLoginRun(String cmd) {
    return 'Run $cmd.';
  }

  @override
  String svcCompFixLoginRunOr(String cmd, String or) {
    return 'Run $cmd, or type $or in the Host’s terminal.';
  }

  @override
  String svcCompFixLoginInside(String prog, String cmd) {
    return 'Run $prog and type $cmd in it.';
  }

  @override
  String get svcCompNoDir => 'The Host’s folder is missing.';

  @override
  String get svcCompNoDesktop => 'No one is signed in to the desktop, so no terminal window can open.';

  @override
  String get svcCompAsking => 'The system is asking whether the terminal may be controlled. Click “Allow” on this computer.';

  @override
  String get svcCompNotOnScreen => 'Another account is on this computer’s screen, so the system cannot ask for permission. Sign in to this account on this computer first.';

  @override
  String get svcCompDialog => 'A system prompt popped up on this computer. Take a look.';

  @override
  String get svcCompDenied => 'The system does not let rApp control the terminal. Turn it on in System Settings › Privacy & Security › Automation.';

  @override
  String get svcCompUnclear => 'A terminal is not answering, so it is unclear whether the Host is there. No new one is opened for now.';

  @override
  String get svcCompOtherProgram => 'Another program is running in the terminal with this name.';

  @override
  String get svcCompSameName => 'More than one terminal has this name.';

  @override
  String get svcCompOtherHost => 'More than one terminal has this name. The Host uses only the one marked Host and leaves the others alone.';

  @override
  String get svcCompLineNotEmpty => 'The command line has text that was not run, or it is unclear whether it is empty. The Host was not started.';

  @override
  String get svcCompOldTerminal => 'This terminal was opened by an older version. Close it and a new one opens.';

  @override
  String get svcCompStartsFailed => 'The start command failed to run 3 times in a row. Trying again in 10 minutes.';

  @override
  String get svcCompNoStatus => 'The Host’s status cannot be seen. Scheduled tasks hold their messages for now.';

  @override
  String get svcCompUnsentInput => 'The Host’s input box has text that was not sent. Messages from scheduled tasks are paused.';

  @override
  String get svcCompTermOff => 'Text terminals are not turned on.';

  @override
  String svcCompOpenFailedMin(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n minutes',
      one: '1 minute',
    );
    return 'The terminal window did not open. Trying again in $_temp0.';
  }

  @override
  String svcCompOpenFailedSec(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n seconds',
      one: '1 second',
    );
    return 'The terminal window did not open. Trying again in $_temp0.';
  }

  @override
  String svcCompCronIgnored(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n tasks in cron.json are written wrong and were skipped',
      one: '1 task in cron.json is written wrong and was skipped',
    );
    return '$_temp0. Add them again with rapp host cron or in Host settings.';
  }

  @override
  String get svcHactNoAnswer => 'The Host component did not answer.';

  @override
  String get svcHactRunEnded => 'The Host component just restarted, so restarting work did not finish. Try again.';

  @override
  String get svcHactUnknownAct => 'Unknown action.';

  @override
  String get svcHactNewConvo => 'Could not pick up the old conversation, so a new one was started.';

  @override
  String get svcHactRoundBusy => 'Another patrol is running. Try again in a moment.';

  @override
  String get svcHactNoTerm => 'The terminal did not come up.';

  @override
  String get svcHactNotBack => 'The terminal did not come back.';

  @override
  String get svcHactEndFailed => 'Could not close the Host’s terminal. Try again.';

  @override
  String get svcCronChanged => 'The command of this task just changed. Take another look.';

  @override
  String get svcCronNoRev => 'An approval must include the command you saw (rev).';

  @override
  String get svcCronNoId => 'The task id is missing.';

  @override
  String svcCronBadId(String id) {
    return 'An id must start with a lowercase letter and use only lowercase letters, digits, - and _, up to 40 characters: $id';
  }

  @override
  String svcCronBadList(String err) {
    return 'The task list is not right: $err';
  }

  @override
  String get svcCronNoDataDir => 'This device has no data folder, so the approval cannot be saved.';

  @override
  String svcCronNoJob(String id) {
    return 'There is no task with id $id.';
  }

  @override
  String get svcCronJobStopped => 'This task is stopped. Turn it on before approving it.';

  @override
  String get svcCronBusy => 'cron.json just changed. Tap again.';

  @override
  String get svcCronBadAct => 'act must be list, put, approve, reject or run.';

  @override
  String svcNoticeRelogin(String why, String how) {
    return '$why The Host cannot sign in by itself. Do this on the Host’s computer: $how';
  }

  @override
  String svcNoticeReloginOn(String device, String why, String how) {
    return '$device: $why The Host cannot sign in by itself. Do this on $device: $how';
  }

  @override
  String svcNoticeShareAsk(String name, String rules) {
    return '$name must ask you before sharing notes. This setting was missing and has been put back ($rules).';
  }

  @override
  String svcNoticeCronStopped(String name) {
    return 'Scheduled tasks of $name stopped. Its input box may have text that was not sent. Take a look.';
  }

  @override
  String svcHostStuckTurn(String name, int mins, String cause) {
    String _temp0 = intl.Intl.pluralLogic(
      mins,
      locale: localeName,
      other: '$mins minutes',
      one: '1 minute',
    );
    return '$name has spent $_temp0 on this turn: $cause';
  }

  @override
  String svcHostStuckTurnBare(String name, int mins) {
    String _temp0 = intl.Intl.pluralLogic(
      mins,
      locale: localeName,
      other: '$mins minutes',
      one: '1 minute',
    );
    return '$name has spent $_temp0 on this turn';
  }

  @override
  String svcNoticeNotStarted(String name, String why) {
    return '$name did not start: $why';
  }

  @override
  String svcCompWhyFix(String say, String fix) {
    return '$say ($fix)';
  }

  @override
  String get svcCompNameLoad => 'System resources';

  @override
  String get svcCompDescLoad => 'CPU, memory, disk and temperature, with a warning when one nears its limit';

  @override
  String get svcCompNameAiUsage => 'AI usage';

  @override
  String get svcCompDescAiUsage => 'What is left of the AI subscriptions on this machine, with tokens, work hours and cost';

  @override
  String get svcCompNameHost => 'Host';

  @override
  String get svcCompDescHost => 'Puts the Host of this computer back to work after startup and runs its scheduled tasks on time';

  @override
  String get svcCompNameDocs => 'Live documents';

  @override
  String get svcCompDescDocs => 'Documents open on your phone update as soon as they change on this computer';

  @override
  String get svcCompDocsFull => 'The disk is full. Updates still arrive, but old versions are not kept.';

  @override
  String get svcCompDocsUnwritable => 'Old versions cannot be saved. Updates still arrive.';

  @override
  String get svcHsetSlow => 'Reading the Host folder took too long. Try again in a moment.';

  @override
  String get svcHsetWriteSlow => 'Saving took too long to confirm. It may already be saved. Refresh to check.';

  @override
  String get svcHsetKept => 'A profile was already there. It was left as it is.';

  @override
  String svcHsetFileBadJson(String file, String error) {
    return '$file is not valid JSON: $error';
  }

  @override
  String svcHsetFileUnreadable(String file, String error) {
    return 'Cannot read $file: $error';
  }

  @override
  String get svcHsetAvatarNotBase64 => 'The avatar is not base64.';

  @override
  String get svcHsetSetNotObject => 'The changes must be a JSON object.';

  @override
  String get svcHsetSoulAlone => 'Save the soul matrix on its own.';

  @override
  String get svcHsetLevelsNotObject => 'levels must be an object.';

  @override
  String svcHsetLevelRange(String key) {
    return '$key must be a whole number from 1 to 5.';
  }

  @override
  String get svcHsetNoDir => 'The Host folder does not exist yet.';

  @override
  String get svcHsetModelsAlone => 'Save the model policy on its own.';

  @override
  String get svcHsetRowsNotList => 'rows must be a list.';

  @override
  String get svcHsetUsesNotText => 'uses must be text.';

  @override
  String svcHsetFlagNotBool(String key) {
    return '$key must be true or false.';
  }

  @override
  String get svcHsetScopeAlone => 'Save the scope on its own.';

  @override
  String get svcHsetScopeNotText => 'The scope must be text.';

  @override
  String get svcHsetProgramRule => 'A program name can use only letters, digits, ., _ and -, for example gemini.';

  @override
  String get svcHsetToolProgramRule => 'The program name of the AI tool can use only letters, digits, ., _ and -, for example gemini.';

  @override
  String get svcHsetDirNotFull => 'Enter the full path of the folder.';

  @override
  String svcHsetNameRule(String max) {
    return 'Enter a name of up to $max characters.';
  }

  @override
  String get svcHsetSinceRequired => 'Enter the join date.';

  @override
  String svcHsetMkdirFailed(String error) {
    return 'Cannot create the folder: $error';
  }

  @override
  String svcHsetFileChanged(String file) {
    return '$file was just changed. Start work again.';
  }

  @override
  String get svcHsetNoComponent => 'This device has no Host component.';

  @override
  String get svcDiagNoData => 'This device has no data folder.';

  @override
  String get svcDiagBadAct => 'act must be start, show, apply, log, prompt_get or prompt_set.';

  @override
  String svcDiagPromptTooLong(String kb) {
    return 'The prompt is too long (at most $kb KB).';
  }

  @override
  String svcDiagPromptNotWritten(String error) {
    return 'The prompt was not saved: $error';
  }

  @override
  String get svcDiagNoFirstLine => 'dsh-tui cannot start with a first message. Use another tool for the check (claude, codex, opencode, agy).';

  @override
  String svcDiagBadTool(String tool) {
    return 'Wrong tool name: $tool. A program name can use only letters, digits, ., _ and -, for example gemini.';
  }

  @override
  String get svcDiagTooMany => 'Could not create the folder for the check: too many checks this second.';

  @override
  String svcDiagDirFailed(String error) {
    return 'Could not create the folder for the check: $error';
  }

  @override
  String get svcDiagTermFailed => 'The terminal did not open.';

  @override
  String get svcDiagChanged => 'The plans just changed. Take another look.';

  @override
  String get svcDiagDone => 'This plan was already carried out.';

  @override
  String get svcDiagNoHost => 'This computer has no Host, so there are no scheduled tasks to pause.';

  @override
  String get svcDiagAdviceOnly => 'This is advice. rApp will not do it for you.';

  @override
  String get svcDiagNotOurs => 'rApp does not carry out this kind of plan.';

  @override
  String get svcDiagAllStopped => 'These are all paused already.';

  @override
  String get svcDiagBadRun => 'Wrong check number.';

  @override
  String svcDiagNoJobs(String jobs) {
    return 'The Host has no such scheduled task: $jobs';
  }

  @override
  String svcDiagNoRun(String run) {
    return 'No such check: $run';
  }

  @override
  String svcDiagPlansBadJson(String error) {
    return 'plans.json is not valid JSON: $error';
  }

  @override
  String get svcDiagPlansNoList => 'plans.json has no plans list.';

  @override
  String svcDiagJobsCount(String max) {
    return 'List 1 to $max task ids to pause.';
  }

  @override
  String svcDiagBadJobId(String id) {
    return 'Wrong task id: $id';
  }

  @override
  String svcDiagJobsUnreadable(String error) {
    return 'Cannot read the scheduled tasks of the Host: $error';
  }

  @override
  String svcDiagSkipStopped(String jobs) {
    return 'Already paused, so skipped: $jobs';
  }

  @override
  String svcDiagFileUnreadable(String file, String error) {
    return 'Cannot read $file: $error';
  }

  @override
  String svcDiagNotPlain(String file) {
    return '$file is not a regular file.';
  }

  @override
  String svcDiagFileTooBig(String file, String kb) {
    return '$file is too large (over $kb KB).';
  }

  @override
  String get svcDiagPlansNotWritten => 'The plans are not written yet.';

  @override
  String svcDiagNoPlan(String n) {
    return 'There is no plan $n.';
  }

  @override
  String get svcDiagCannotRun => 'This plan cannot be carried out.';

  @override
  String get svcDiagCronChanged => 'cron.json was just changed. Try again.';

  @override
  String get svcLabelTitleOneLine => 'The title must be one line.';

  @override
  String svcLabelTitleTooLong(String max) {
    return 'The title can be up to $max characters.';
  }

  @override
  String get svcLabelNoteControl => 'The note has characters that cannot be shown.';

  @override
  String svcLabelNoteTooLong(String max) {
    return 'The note can be up to $max characters.';
  }

  @override
  String svcLabelFull(String max) {
    return 'There are already $max labels. Revert some first.';
  }

  @override
  String svcLabelSaveFailed(String error) {
    return 'Could not save: $error';
  }

  @override
  String get svcShareSensitive => 'Sharing this port also hands over the network this machine can reach.';

  @override
  String get svcAiNoLinkNeeded => 'This CLI does not need linking.';

  @override
  String svcAiSettingsUnwritable(String error) {
    return 'Cannot write the settings file: $error';
  }

  @override
  String get svcAiSettingsNotObject => 'The settings file is not a JSON object.';

  @override
  String get svcAiSettingsBad => 'The settings file has comments or a format error, so it cannot be linked automatically.';

  @override
  String svcAiSettingsUnreadable(String error) {
    return 'Cannot read the settings file: $error';
  }

  @override
  String svcAiMkdirFailed(String error) {
    return 'Cannot create the folder: $error';
  }

  @override
  String get svcAiSettingsReadOnly => 'The settings file is read-only.';

  @override
  String svcAiSettingsUndeletable(String error) {
    return 'Cannot delete the settings file: $error';
  }

  @override
  String get svcAiWaitLogin => 'Waiting for someone to log in.';

  @override
  String get svcAiNoHome => 'Cannot find the home folder.';

  @override
  String get svcAiNoLoginHome => 'Cannot find the home folder of the user who is logged in.';

  @override
  String get svcAiSystemNoUsage => 'While the service runs as the system, this device cannot read the AI usage of the user yet.';

  @override
  String get svcAiClaudeNoQuota => 'Claude quota not linked';

  @override
  String get svcAiAgyNoQuota => 'agy quota not linked';

  @override
  String svcCenterNotFound(String program) {
    return 'Cannot find $program.';
  }

  @override
  String get svcCenterNotStarted => 'It did not start.';

  @override
  String svcCenterPortTaken(String port) {
    return 'Port $port is in use.';
  }

  @override
  String svcCenterPortsTaken(String from, String to) {
    return 'Ports $from–$to are all in use.';
  }

  @override
  String get svcLoadCpuBusy => 'CPU above 90% for a while';

  @override
  String get svcLoadGpuBusy => 'GPU above 90% for a while';

  @override
  String svcLoadMemLow(String pct) {
    return 'Only $pct% of memory left';
  }

  @override
  String get svcLoadMemPressure => 'Memory pressure is high';

  @override
  String svcLoadMemEta(int min) {
    String _temp0 = intl.Intl.pluralLogic(
      min,
      locale: localeName,
      other: '$min minutes',
      one: '1 minute',
    );
    return 'Memory runs out in about $_temp0';
  }

  @override
  String get svcLoadOverheat => 'Overheating. The system is slowing down';

  @override
  String svcLoadHotFor(int min) {
    String _temp0 = intl.Intl.pluralLogic(
      min,
      locale: localeName,
      other: '$min minutes',
      one: '1 minute',
    );
    return 'Running hot for $_temp0';
  }

  @override
  String svcLoadBatteryLow(String pct) {
    return 'Battery at $pct%, not plugged in';
  }

  @override
  String svcLoadDiskEta(int min, String mount, String pct) {
    String _temp0 = intl.Intl.pluralLogic(
      min,
      locale: localeName,
      other: '$min minutes',
      one: '1 minute',
    );
    return 'Disk full in about $_temp0 ($mount, $pct% left)';
  }

  @override
  String svcLoadDiskEtaIn(int min, String mount, String pct, String path) {
    String _temp0 = intl.Intl.pluralLogic(
      min,
      locale: localeName,
      other: '$min minutes',
      one: '1 minute',
    );
    return 'Disk full in about $_temp0 ($mount, $pct% left, holds $path)';
  }

  @override
  String svcLoadDiskLow(String gb, String mount, String pct) {
    return 'Only $gb GB of disk left ($mount, $pct% left)';
  }

  @override
  String svcLoadDiskLowIn(String gb, String mount, String pct, String path) {
    return 'Only $gb GB of disk left ($mount, $pct% left, holds $path)';
  }

  @override
  String svcLoadInodeLow(String pct, String mount) {
    return 'Only $pct% of inodes left ($mount)';
  }

  @override
  String get svcUpdManifestNotJson => 'The update list is not valid JSON.';

  @override
  String get svcUpdManifestNoVersion => 'The update list has no version number.';

  @override
  String get svcUpdManifestBadVersion => 'The version number in the update list cannot be read.';

  @override
  String get svcUpdManifestBadAsset => 'A package entry in the update list is malformed.';

  @override
  String get svcUpdManifestNoUrl => 'The update list has no download address.';

  @override
  String get svcUpdManifestNoSha => 'The update list has no checksum.';

  @override
  String get svcUpdManifestNoSize => 'The update list has no file size.';

  @override
  String get svcUpdManifestNotHttps => 'The download address is not https.';

  @override
  String get svcUpdManifestBadSha => 'The checksum in the update list is malformed.';

  @override
  String get svcUpdManifestZeroSize => 'The file size in the update list is 0.';

  @override
  String svcUpdHttp(String status) {
    return 'The update server answered HTTP $status.';
  }

  @override
  String svcUpdCurlExit(String exit) {
    return 'The download stopped (curl exit code $exit).';
  }

  @override
  String get svcUpdBadProxy => 'The proxy address is not valid.';

  @override
  String get svcUpdNoCacheDir => 'Cannot create the download folder.';

  @override
  String get svcUpdNoCurl => 'Cannot run curl.';

  @override
  String get svcUpdManifestUnreadable => 'Cannot read the downloaded update list.';

  @override
  String get svcUpdNoLatestJson => 'The latest release has no latest.json (404).';

  @override
  String get svcUpdBadVersion => 'The version number cannot be read.';

  @override
  String get svcUpdNoFreeSpaceInfo => 'Cannot tell how much disk space is free.';

  @override
  String get svcUpdNoSpace => 'Not enough free disk space.';

  @override
  String get svcUpdOldPart => 'Cannot delete the old download.';

  @override
  String get svcUpdWrongSize => 'The download has the wrong size.';

  @override
  String get svcUpdDownloadUnreadable => 'Cannot read the downloaded file.';

  @override
  String get svcUpdWrongSha => 'The download did not pass its checksum.';

  @override
  String get svcUpdRenameFailed => 'The download finished, but the file could not be renamed.';

  @override
  String get svcUpdOldUnzipDir => 'Cannot remove the old unpacked copy.';

  @override
  String get svcUpdNoDitto => 'Cannot run ditto.';

  @override
  String svcUpdUnzipFailed(String exit) {
    return 'Unpacking failed (ditto exit code $exit).';
  }

  @override
  String get svcUpdNoAppInZip => 'The package has no rapp.app.';

  @override
  String get svcUpdNewVersionUnreadable => 'Cannot read the version number of the new version.';

  @override
  String svcUpdZipVersion(String got, String want) {
    return 'The package holds version $got, not $want.';
  }

  @override
  String get svcUpdNoCodesign => 'Cannot run codesign.';

  @override
  String get svcUpdBadSignature => 'The signature check failed.';

  @override
  String get svcUpdBadLocation => 'rApp is not in a place it can be updated.';

  @override
  String get svcUpdStagingStuck => 'Cannot remove the .rapp-new.app left from last time.';

  @override
  String get svcUpdCannotMoveNew => 'Cannot move the new version into place.';

  @override
  String get svcUpdLeftOldPrevious => 'The older previous version is still in previous/.rapp-old.backup.';

  @override
  String get svcUpdLeftNew => 'The version to install is still in .rapp-new.app.';

  @override
  String get svcUpdPreviousStuck => 'Cannot remove the old version in previous.';

  @override
  String get svcUpdCurrentPartial => 'The current version was not moved completely. A whole copy is in previous.';

  @override
  String get svcUpdCannotMoveCurrent => 'Cannot move the current version aside.';

  @override
  String get svcUpdSwapRestored => 'Could not switch to the new version. The current one is back in place.';

  @override
  String get svcUpdSwapLeftPrevious => 'Could not switch to the new version. The current one is in previous.';

  @override
  String get svcUpdSwapCopiedBack => 'Could not switch to the new version. The current one was copied back from previous.';

  @override
  String get svcUpdVersionInvalid => 'The version number is not valid.';

  @override
  String get svcUpdSameVersion => 'This version is already running.';

  @override
  String svcUpdNoUnpackDir(String error) {
    return 'Cannot create the unpack folder: $error';
  }

  @override
  String get svcUpdCannotUnpack => 'Cannot unpack the download.';

  @override
  String get svcUpdUnpackDirUnreadable => 'Cannot read the unpack folder.';

  @override
  String get svcUpdPackageWrongDir => 'The package has the wrong folder inside.';

  @override
  String svcUpdPackageMissing(String name) {
    return 'The package is missing $name.';
  }

  @override
  String get svcUpdNewServiceFails => 'The service of the new version does not start.';

  @override
  String get svcUpdNewServiceVersion => 'The service of the new version reports the wrong version.';

  @override
  String svcUpdCannotPlace(String path, String error) {
    return 'Cannot put it into $path: $error';
  }

  @override
  String svcUpdNotUnpacked(String version) {
    return 'Version $version has not been unpacked.';
  }

  @override
  String svcUpdCannotPoint(String link, String error) {
    return 'Cannot change $link: $error';
  }

  @override
  String get svcNoPrevious => 'There is no previous version.';

  @override
  String get svcUpdPreviousGone => 'The files of the previous version are gone.';

  @override
  String get svcUpdNoTempDir => 'Cannot create a temporary folder.';

  @override
  String get svcUpdNoTar => 'Cannot run tar.';

  @override
  String svcUpdUntarFailed(String exit) {
    return 'Unpacking failed (exit code $exit).';
  }

  @override
  String svcUpdPkgMissing(String name) {
    return 'The update package is missing $name.';
  }

  @override
  String get svcUpdPkgVersionMismatch => 'The version number in the package does not match.';

  @override
  String get svcUpdSumsBadLine => 'FILES.sha256 is malformed.';

  @override
  String get svcUpdSumsBadHash => 'A checksum in FILES.sha256 is malformed.';

  @override
  String get svcUpdSumsBadPath => 'FILES.sha256 lists a path that is not allowed.';

  @override
  String get svcUpdSumsUnreadableFile => 'Cannot read a file listed in FILES.sha256.';

  @override
  String get svcUpdPkgCheckFailed => 'A file in the update package did not pass its checksum.';

  @override
  String get svcUpdSumsEmpty => 'FILES.sha256 is empty.';

  @override
  String svcUpdSumsMissing(String name) {
    return 'FILES.sha256 does not cover $name.';
  }

  @override
  String get svcUpdMarkFailed => 'Cannot mark the unpacked version as complete.';

  @override
  String get svcUpdMoveVersionDir => 'Cannot move the version folder.';

  @override
  String get svcUpdNoPlatformPkg => 'latest.json has no package for this platform.';

  @override
  String get svcUpdManifestChanged => 'latest.json now lists another version. It will try again next time.';

  @override
  String get svcManualInstall => 'The new version is signed differently. Install it by hand from the release page.';

  @override
  String svcUpdCmdFailed(String what) {
    return '$what failed.';
  }

  @override
  String get svcUpdNoPipe => 'Cannot find the rapp-svc pipe.';

  @override
  String get svcUpdLeftover => 'The last update left files behind. Delete .rapp-new.app next to rapp.app, or .rapp-old.backup / .rapp-old.app in previous.';

  @override
  String get svcStillOpen => 'rApp is still open.';

  @override
  String get svcNotLaunchd => 'The service was not started by the system. Install the pkg by hand from the release page.';

  @override
  String get svcNeedsAdmin => 'This update needs an administrator password.';

  @override
  String get svcUpdBadUrl => 'The update address is not valid.';

  @override
  String get svcNothingToInstall => 'There is no new version to install.';

  @override
  String get svcUpdTakeOverFailed => 'The new version did not start, so rApp went back to the previous version.';

  @override
  String get svcNotOwner => 'The account that installed rApp does the updates.';

  @override
  String get svcUpdUpgrading => 'The remote computer is updating. Connect again in a moment.';

  @override
  String svcUpdRestartVersion(String now, String want) {
    return 'After the restart it is $now, not $want.';
  }

  @override
  String svcUpdRestartUnknown(String want) {
    return 'After the restart the version is unknown, not $want.';
  }

  @override
  String svcUpdTaskCrashed(String what) {
    return 'The $what task stopped unexpectedly.';
  }

  @override
  String svcUpdNotAnswering(String name) {
    return '$name is not answering.';
  }

  @override
  String get svcUpdDownloadFailed => 'The download failed.';

  @override
  String get svcUpdDownloadTimeout => 'The download timed out.';

  @override
  String get svcUpdNoPs => 'Cannot read the list of running programs.';

  @override
  String get svcUpdPreviousVersionUnreadable => 'Cannot read the version number of the previous version.';

  @override
  String get svcNeedsConfirm => 'This needs your confirmation.';

  @override
  String get svcUpdDaemonUnreachable => 'Cannot reach rapp-daemon.';

  @override
  String get svcUpdDaemonSend => 'Cannot send the request to rapp-daemon.';

  @override
  String get svcUpdDaemonSilent => 'rapp-daemon did not answer.';

  @override
  String get svcUpdDaemonPartial => 'The answer from rapp-daemon was cut off.';

  @override
  String get svcUpdDaemonGarbled => 'The answer from rapp-daemon cannot be read.';

  @override
  String get svcUpdNotDownloaded => 'The new version has not finished downloading.';

  @override
  String svcUpdCannotMakeDir(String path, String error) {
    return 'Cannot create $path: $error';
  }

  @override
  String get svcUpdNoMacPkg => 'The update server has no package for this Mac.';

  @override
  String svcUpdFeedVersion(String got, String want) {
    return 'The update server now offers $got, not $want.';
  }

  @override
  String get svcUpdNewVersionMismatch => 'The version number of the new version does not match.';

  @override
  String get svcUpdNoPermissionApps => 'No permission to replace rapp.app in /Applications.';

  @override
  String svcUpdDirNotDir(String path) {
    return '$path is not a folder (it may be a symbolic link), so it is not used.';
  }

  @override
  String svcUpdDirOwner(String path, String uid) {
    return '$path belongs to uid $uid, so it is not used.';
  }

  @override
  String svcUpdDirWritable(String path) {
    return 'Other users can write to $path, so it is not used.';
  }

  @override
  String get svcUpdSignatureMismatch => 'The signature does not match.';

  @override
  String get svcUpdNoWindowsPkg => 'The update list has no Windows version.';

  @override
  String svcUpdHostFailed(String version, String why) {
    return 'This device could not upgrade to $version: $why';
  }

  @override
  String get svcUpdHostNotYet => 'It is still not installed a day after it came out';

  @override
  String get svcUpdHostNewSignature => 'The new version is signed differently from the one before, so it was not installed. To install it, tap 「Install anyway」 in 「Updates」 in rApp, or run rapp update --yes';

  @override
  String svcUpdHostAutoOff(String version) {
    return 'Version $version is out. 「Update automatically」 is off; to update, run rapp update';
  }

  @override
  String svcUpdClockWrong(String dir, String amount, String os) {
    String _temp0 = intl.Intl.selectLogic(
      dir,
      {
        'slow': 'This computer\'s clock is about $amount behind, so the new version\'s signature looks like it is from the future',
        'fast': 'This computer\'s clock is about $amount ahead, so the time of the new version\'s signature does not match',
        'other': 'This computer\'s clock is wrong, so the new version\'s signature looks like it is from the future',
      },
    );
    String _temp1 = intl.Intl.selectLogic(
      os,
      {
        'win': 'Settings › Time & language › Date & time',
        'linux': 'on this machine, run sudo timedatectl set-ntp true',
        'other': 'System Settings › General › Date & Time',
      },
    );
    return '$_temp0, and it was not installed. Set the time to be set automatically ($_temp1). Once the time is right, rApp installs it by itself.';
  }

  @override
  String svcUpdClockHours(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n hours',
      one: '1 hour',
    );
    return '$_temp0';
  }

  @override
  String svcUpdClockMinutes(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n minutes',
      one: '1 minute',
    );
    return '$_temp0';
  }

  @override
  String svcGateSays(String who, String act) {
    return '$who wants to $act';
  }

  @override
  String svcGateSaysIn(String who, String project, String act) {
    return '$who wants to $act in $project';
  }

  @override
  String svcGateSaysWhy(String says, String why) {
    return '$says. $why';
  }

  @override
  String get svcGateWhoHost => 'Host';

  @override
  String get svcGateHalfJoin => '. ';

  @override
  String svcGateObjsTwo(String a, String b) {
    return '$a and $b';
  }

  @override
  String svcGateObjsMany(String a, String b, String n) {
    return '$a, $b and others, $n in all';
  }

  @override
  String svcGateActDelete(String objs) {
    return 'delete $objs';
  }

  @override
  String get svcGateActDeleteFiles => 'delete files';

  @override
  String get svcGateActDeleteFolders => 'delete folders';

  @override
  String svcGateActPushTo(String to) {
    return 'push changes to $to';
  }

  @override
  String get svcGateActPush => 'push changes';

  @override
  String get svcGateActCommit => 'commit changes';

  @override
  String get svcGateActClean => 'remove untracked files';

  @override
  String get svcGateActReset => 'reset changes';

  @override
  String get svcGateActInstall => 'install dependencies';

  @override
  String get svcGateActPublish => 'publish a package';

  @override
  String get svcGateActMergePr => 'merge a PR';

  @override
  String get svcGateActRelease => 'publish a release';

  @override
  String svcGateActMove(String from, String to) {
    return 'move $from to $to';
  }

  @override
  String svcGateActCopy(String from, String to) {
    return 'copy $from to $to';
  }

  @override
  String svcGateActMake(String objs) {
    return 'create $objs';
  }

  @override
  String svcGateActChange(String objs) {
    return 'change $objs';
  }

  @override
  String get svcGateActChangeFiles => 'change files';

  @override
  String svcGateActOpen(String app) {
    return 'open $app';
  }

  @override
  String svcGateActSendTo(String host) {
    return 'send a request to $host';
  }

  @override
  String get svcGateActSend => 'send a request';

  @override
  String svcGateActVisit(String host) {
    return 'visit $host';
  }

  @override
  String get svcGateActVisitAny => 'visit a website';

  @override
  String get svcGateActLook => 'look at files and status';

  @override
  String get svcGateActUnknown => 'run a command rApp cannot read';

  @override
  String get svcGateActSeveral => 'do several things';

  @override
  String get svcGateActAsked => 'do something that always needs your answer';

  @override
  String svcGateActRun(String kind) {
    return 'run $kind';
  }

  @override
  String get svcGateHalfGone => 'What is deleted cannot be recovered';

  @override
  String get svcGateHalfMoney => 'It costs money';

  @override
  String get svcGateHalfPublish => 'It goes out in your name';

  @override
  String get svcGateHalfSecurity => 'It changes security settings';

  @override
  String get svcGateHalfPush => 'A push cannot be taken back';

  @override
  String get svcGateHalfPublishPkg => 'Once published, it cannot be taken back';

  @override
  String get svcGateHalfMerge => 'Undoing a merge takes another change';

  @override
  String get svcGateHalfRelease => 'Others can see a release right away';

  @override
  String get svcGateHalfRequest => 'A sent request cannot be taken back';

  @override
  String get svcGateHalfReadFirst => 'Read the command before you answer';

  @override
  String svcGateHeadAppUse(String who) {
    return '$who wants to use an app elsewhere';
  }

  @override
  String svcGateHeadRiskOff(String name) {
    return 'Remove external risk: $name';
  }

  @override
  String svcGateHeadAdopt(String name) {
    return 'Hand to Host: $name';
  }

  @override
  String svcGateAskSend(String who, String device, String app, String chat) {
    return '$who wants to send a message to $app on $device (conversation “$chat”)';
  }

  @override
  String svcGateAskSendHost(String device, String app, String chat) {
    return 'Host wants to send a message to $app on $device (conversation “$chat”)';
  }

  @override
  String svcGateAskSendSome(String device, String app, String chat) {
    return 'A terminal wants to send a message to $app on $device (conversation “$chat”)';
  }

  @override
  String svcGateTextRiskOff(String who, String name) {
    return '$who wants to remove the external risk mark from “$name”';
  }

  @override
  String svcGateTextRiskOffSome(String name) {
    return 'A program outside rApp terminals wants to remove the external risk mark from “$name”';
  }

  @override
  String svcGateTextAdoptHost(String name) {
    return 'Host wants to take over “$name”';
  }

  @override
  String svcGateTextAdopt(String who, String name) {
    return '$who wants to hand “$name” to Host';
  }

  @override
  String svcGateTextAdoptSome(String name) {
    return 'A program outside rApp terminals wants to hand “$name” to Host';
  }

  @override
  String get svcGateByNoTerm => 'A program outside rApp terminals';

  @override
  String get svcGateByRestart => 'Automatic reopen';

  @override
  String get svcGateNoteRestart => 'A terminal kept open was reopened and wants to run its command again';

  @override
  String get svcGateNoteRestartAdopted => 'A terminal handed to Host was reopened and wants to run its command again';

  @override
  String get svcGateAllowUse => 'Allow use';

  @override
  String get svcGateAllowSend => 'Allow sending';

  @override
  String get svcGateAllowOff => 'Allow removal';

  @override
  String get svcGateAllowOn => 'Allow handing over';

  @override
  String get svcGateNeverDelete => 'Changes that cannot be undone';

  @override
  String get svcGateNeverMoney => 'Spending money';

  @override
  String get svcGateNeverPublish => 'Acting in your name';

  @override
  String get svcGateNeverSecurity => 'Changing security settings';

  @override
  String get svcAdoptHost => 'This is Host itself';

  @override
  String get svcAdoptCrew => 'Host already looks after it';

  @override
  String get svcAdoptRisk => 'A terminal marked external risk cannot be handed to Host';

  @override
  String get svcAdoptFar => 'It was opened from another computer';

  @override
  String get svcAdoptOld => 'This terminal is too old to come back after a restart';

  @override
  String get svcLockNoId => 'This device has no device ID yet.';

  @override
  String get svcLockStaysPublic => 'This computer is set as not yours. Set a password first, then change that in Settings.';

  @override
  String get svcLockAlreadySet => 'The app lock is already set up.';

  @override
  String get svcLockPinLength => 'The password must be 4 to 20 characters.';

  @override
  String get svcLockNeedsPin => 'A password is needed.';

  @override
  String get svcLockShortPin => 'A password this short is easy to guess.';

  @override
  String svcWipeNoMarker(String error) {
    return 'Could not note that the erase started. If it is interrupted, it cannot pick up again: $error';
  }

  @override
  String svcWipeNotDeleted(String path, String error) {
    return 'Could not delete $path: $error';
  }

  @override
  String svcWipeMarkerUnreadable(String path, String error) {
    return 'Cannot read the erase record $path: $error';
  }

  @override
  String svcWipeMarkerBroken(String path) {
    return 'The erase record $path is damaged, so the erase cannot go on.';
  }

  @override
  String get svcAiBothNoQuota => 'Claude and agy quota not linked';

  @override
  String svcMazeAwakeLoad(int n) {
    return 'Headroom is only $n';
  }

  @override
  String svcMazeAwakeSub(int pct) {
    return 'Only $pct% of the plan is left';
  }

  @override
  String get svcMazeAwakeQuota => 'Today’s quota is used up';

  @override
  String svcMazeAwakeTerms(int n) {
    String _temp0 = intl.Intl.pluralLogic(
      n,
      locale: localeName,
      other: '$n terminals are working',
      one: '1 terminal is working',
    );
    return '$_temp0';
  }

  @override
  String get svcMazeAwakeCenter => 'Can’t reach the center service';

  @override
  String get svcCompDocsKeptFull => 'Old versions fill 500 MB. New edits wait.';
}
