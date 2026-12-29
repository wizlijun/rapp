import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'service_l10n_en.dart';
import 'service_l10n_ja.dart';
import 'service_l10n_zh.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of ServiceL10n
/// returned by `ServiceL10n.of(context)`.
///
/// Applications need to include `ServiceL10n.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'service/service_l10n.dart';
///
/// return MaterialApp(
///   localizationsDelegates: ServiceL10n.localizationsDelegates,
///   supportedLocales: ServiceL10n.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the ServiceL10n.supportedLocales
/// property.
abstract class ServiceL10n {
  ServiceL10n(String locale) : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static ServiceL10n? of(BuildContext context) {
    return Localizations.of<ServiceL10n>(context, ServiceL10n);
  }

  static const LocalizationsDelegate<ServiceL10n> delegate = _ServiceL10nDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates = <LocalizationsDelegate<dynamic>>[
    delegate,
    GlobalMaterialLocalizations.delegate,
    GlobalCupertinoLocalizations.delegate,
    GlobalWidgetsLocalizations.delegate,
  ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[
    Locale('en'),
    Locale('ja'),
    Locale('zh')
  ];

  /// rapp-service 回 code=busy（rust/service/src/update.rs 的 code_err("busy", BUSY)）
  ///
  /// In en, this message translates to:
  /// **'Busy right now. Try again in a moment.'**
  String get serviceBusy;

  /// Joins the parts of one reason the service sent as several codes (reason_codes): 「；」 in Chinese.
  ///
  /// In en, this message translates to:
  /// **'; '**
  String get serviceJoin;

  /// code comp_bad_config (rust/service/src/components/mod.rs BAD_CONFIG)
  ///
  /// In en, this message translates to:
  /// **'The settings have an error. Running on the defaults for now.'**
  String get svcCompBadConfig;

  /// code comp_host_bad_config (rust/service/src/host/component.rs BAD_CONFIG)
  ///
  /// In en, this message translates to:
  /// **'The settings have an error. The Host does nothing until they are fixed.'**
  String get svcCompHostBadConfig;

  /// code comp_no_rules (host/component.rs NO_RULES_SAY)
  ///
  /// In en, this message translates to:
  /// **'The Host’s settings file is missing and could not be put back.'**
  String get svcCompNoRules;

  /// code comp_fix_no_rules (host/component.rs NO_RULES_FIX)
  ///
  /// In en, this message translates to:
  /// **'Check that the Host folder is there and can be written to. Or run rapp host init in the Host folder.'**
  String get svcCompFixNoRules;

  /// code comp_patrol_failed (host/component.rs PATROL_FAILED)
  ///
  /// In en, this message translates to:
  /// **'The patrol ran into an error. The Host has been told.'**
  String get svcCompPatrolFailed;

  /// code comp_patrol_slow (host/component.rs PATROL_SLOW)
  ///
  /// In en, this message translates to:
  /// **'This patrol did not finish. The Host’s files are too slow to read.'**
  String get svcCompPatrolSlow;

  /// code comp_cron_failed (host/component.rs CRON_FAILED)
  ///
  /// In en, this message translates to:
  /// **'The scheduled tasks file cron.json cannot be read or is wrong. Scheduled tasks are paused.'**
  String get svcCompCronFailed;

  /// code comp_unknown_perms (host/component.rs reason() for a program not in the table)
  ///
  /// In en, this message translates to:
  /// **'rApp cannot read the permission settings of {prog}, so it did not check whether it acts without asking you.'**
  String svcCompUnknownPerms(String prog);

  /// code comp_allow_all (host/check.rs ALLOW_ALL_SAY)
  ///
  /// In en, this message translates to:
  /// **'The program is set to do everything without asking you. Change that back, then start it.'**
  String get svcCompAllowAll;

  /// code comp_claude_no_sandbox (host/check.rs NO_SANDBOX_SAY)
  ///
  /// In en, this message translates to:
  /// **'Claude Code for the Host has its sandbox off, so it could approve its own jobs. Turn the sandbox on, then start it.'**
  String get svcCompClaudeNoSandbox;

  /// code comp_fix_claude_sandbox (host/check.rs: no file turns the sandbox on)
  ///
  /// In en, this message translates to:
  /// **'In {file}, set sandbox.enabled to true (add it if it is not there).'**
  String svcCompFixClaudeSandbox(String file);

  /// code comp_fix_claude_sandbox_off (host/check.rs: a file turns it off)
  ///
  /// In en, this message translates to:
  /// **'In {file}, set sandbox.enabled to true.'**
  String svcCompFixClaudeSandboxOff(String file);

  /// code comp_fix_claude_sandbox_inline (host/check.rs)
  ///
  /// In en, this message translates to:
  /// **'In the start command\'s --settings, set sandbox.enabled to true.'**
  String get svcCompFixClaudeSandboxInline;

  /// code comp_claude_no_sandbox_tools (host/check.rs linux_sandbox_tools: Claude Code's sandbox on Linux needs these packages). tools: package names, like 'bubblewrap socat'
  ///
  /// In en, this message translates to:
  /// **'This Linux machine does not have {tools}, so Claude Code for the Host cannot use its sandbox and could approve its own jobs. Install them, then start it.'**
  String svcCompClaudeNoSandboxTools(String tools);

  /// code comp_fix_install_sandbox_tools (host/check.rs). cmd: the command, like 'sudo apt-get install -y bubblewrap socat'
  ///
  /// In en, this message translates to:
  /// **'On this machine, run {cmd}'**
  String svcCompFixInstallSandboxTools(String cmd);

  /// code comp_fix_drop_flag (host/check.rs: a flag in the start command)
  ///
  /// In en, this message translates to:
  /// **'Remove {flag} from the start command.'**
  String svcCompFixDropFlag(String flag);

  /// code comp_fix_claude_bypass (host/check.rs: Claude Code settings file)
  ///
  /// In en, this message translates to:
  /// **'In {file}, do not set permissions.defaultMode to bypassPermissions.'**
  String svcCompFixClaudeBypass(String file);

  /// code comp_fix_codex_full (host/check.rs: Codex config.toml)
  ///
  /// In en, this message translates to:
  /// **'In {file}, do not set sandbox_mode to danger-full-access.'**
  String svcCompFixCodexFull(String file);

  /// code comp_fix_dsh_full (host/check.rs: dsh-tui settings)
  ///
  /// In en, this message translates to:
  /// **'In {file}, do not set defaultPreset to danger-full-access. Typing /permission workspace-write in dsh-tui also works.'**
  String svcCompFixDshFull(String file);

  /// code comp_fix_agy_unreadable (host/check.rs: Antigravity --settings file that cannot be read)
  ///
  /// In en, this message translates to:
  /// **'The file that --settings points to in the start command ({file}) cannot be read. Point it to one that can.'**
  String svcCompFixAgyUnreadable(String file);

  /// code comp_fix_agy_always (host/check.rs: Antigravity settings file)
  ///
  /// In en, this message translates to:
  /// **'In {file}, do not set toolPermission to always-proceed.'**
  String svcCompFixAgyAlways(String file);

  /// code comp_fix_agy_inline (host/check.rs: Antigravity --settings given inline)
  ///
  /// In en, this message translates to:
  /// **'In the --settings of the start command, do not set toolPermission to always-proceed.'**
  String get svcCompFixAgyInline;

  /// code comp_osascript (host/check.rs OSASCRIPT_SAY)
  ///
  /// In en, this message translates to:
  /// **'The Host can press keys to click “Allow” for you. Better turn this off.'**
  String get svcCompOsascript;

  /// code comp_fix_osascript (host/check.rs OSASCRIPT_FIX)
  ///
  /// In en, this message translates to:
  /// **'Add Bash(osascript *) to permissions.deny in the Host’s .claude/settings.json.'**
  String get svcCompFixOsascript;

  /// code comp_codex_default (host/check.rs (rapp_term::ai_start::host_stop_words): codex cannot use its default model)
  ///
  /// In en, this message translates to:
  /// **'The Host’s codex cannot use the default model {model}.'**
  String svcCompCodexDefault(String model);

  /// code comp_fix_codex_default (host/check.rs (rapp_term::ai_start::host_stop_words): name a model)
  ///
  /// In en, this message translates to:
  /// **'Name a model in the start command in Host settings, for example: codex -m {example}'**
  String svcCompFixCodexDefault(String example);

  /// code comp_login_again (host/login.rs why(): the AI tool must sign in again)
  ///
  /// In en, this message translates to:
  /// **'The Host’s {tool} needs to sign in again.'**
  String svcCompLoginAgain(String tool);

  /// code comp_login_page (host/login.rs why(): the AI tool waits at its sign-in page)
  ///
  /// In en, this message translates to:
  /// **'The Host’s {tool} is stuck at its sign-in page.'**
  String svcCompLoginPage(String tool);

  /// code comp_fix_login_page (host/login.rs how(): sign in at the page)
  ///
  /// In en, this message translates to:
  /// **'Sign in from the Host’s terminal.'**
  String get svcCompFixLoginPage;

  /// code comp_fix_login_run (host/login.rs how(): run the command)
  ///
  /// In en, this message translates to:
  /// **'Run {cmd}.'**
  String svcCompFixLoginRun(String cmd);

  /// code comp_fix_login_run_or (host/login.rs how(): run the command or type the other way)
  ///
  /// In en, this message translates to:
  /// **'Run {cmd}, or type {or} in the Host’s terminal.'**
  String svcCompFixLoginRunOr(String cmd, String or);

  /// code comp_fix_login_inside (host/login.rs how(): a tool signed in inside only)
  ///
  /// In en, this message translates to:
  /// **'Run {prog} and type {cmd} in it.'**
  String svcCompFixLoginInside(String prog, String cmd);

  /// code comp_no_dir (host/plan.rs NO_DIR)
  ///
  /// In en, this message translates to:
  /// **'The Host’s folder is missing.'**
  String get svcCompNoDir;

  /// code comp_no_desktop (host/plan.rs NO_DESKTOP)
  ///
  /// In en, this message translates to:
  /// **'No one is signed in to the desktop, so no terminal window can open.'**
  String get svcCompNoDesktop;

  /// code comp_asking (host/plan.rs ASKING)
  ///
  /// In en, this message translates to:
  /// **'The system is asking whether the terminal may be controlled. Click “Allow” on this computer.'**
  String get svcCompAsking;

  /// code comp_not_on_screen (host/plan.rs NOT_ON_SCREEN)
  ///
  /// In en, this message translates to:
  /// **'Another account is on this computer’s screen, so the system cannot ask for permission. Sign in to this account on this computer first.'**
  String get svcCompNotOnScreen;

  /// code comp_dialog (host/plan.rs DIALOG)
  ///
  /// In en, this message translates to:
  /// **'A system prompt popped up on this computer. Take a look.'**
  String get svcCompDialog;

  /// code comp_denied (host/plan.rs DENIED)
  ///
  /// In en, this message translates to:
  /// **'The system does not let rApp control the terminal. Turn it on in System Settings › Privacy & Security › Automation.'**
  String get svcCompDenied;

  /// code comp_unclear (host/plan.rs UNCLEAR)
  ///
  /// In en, this message translates to:
  /// **'A terminal is not answering, so it is unclear whether the Host is there. No new one is opened for now.'**
  String get svcCompUnclear;

  /// code comp_other_program (host/plan.rs OTHER_PROGRAM)
  ///
  /// In en, this message translates to:
  /// **'Another program is running in the terminal with this name.'**
  String get svcCompOtherProgram;

  /// code comp_same_name (host/plan.rs SAME_NAME (also a host_act failure))
  ///
  /// In en, this message translates to:
  /// **'More than one terminal has this name.'**
  String get svcCompSameName;

  /// code comp_other_host (host/plan.rs OTHER_HOST)
  ///
  /// In en, this message translates to:
  /// **'More than one terminal has this name. The Host uses only the one marked Host and leaves the others alone.'**
  String get svcCompOtherHost;

  /// code comp_line_not_empty (host/plan.rs LINE_NOT_EMPTY)
  ///
  /// In en, this message translates to:
  /// **'The command line has text that was not run, or it is unclear whether it is empty. The Host was not started.'**
  String get svcCompLineNotEmpty;

  /// code comp_old_terminal (host/plan.rs OLD_TERMINAL)
  ///
  /// In en, this message translates to:
  /// **'This terminal was opened by an older version. Close it and a new one opens.'**
  String get svcCompOldTerminal;

  /// code comp_starts_failed (host/plan.rs STARTS_FAILED)
  ///
  /// In en, this message translates to:
  /// **'The start command failed to run 3 times in a row. Trying again in 10 minutes.'**
  String get svcCompStartsFailed;

  /// code comp_no_status (host/plan.rs NO_STATUS)
  ///
  /// In en, this message translates to:
  /// **'The Host’s status cannot be seen. Scheduled tasks hold their messages for now.'**
  String get svcCompNoStatus;

  /// code comp_unsent_input (host/plan.rs UNSENT_INPUT)
  ///
  /// In en, this message translates to:
  /// **'The Host’s input box has text that was not sent. Messages from scheduled tasks are paused.'**
  String get svcCompUnsentInput;

  /// code comp_term_off (host/plan.rs TERM_OFF)
  ///
  /// In en, this message translates to:
  /// **'Text terminals are not turned on.'**
  String get svcCompTermOff;

  /// code comp_open_failed_min (host/plan.rs open_failed(): wait in minutes)
  ///
  /// In en, this message translates to:
  /// **'The terminal window did not open. Trying again in {n, plural, =1{1 minute} other{{n} minutes}}.'**
  String svcCompOpenFailedMin(int n);

  /// code comp_open_failed_sec (host/plan.rs open_failed(): wait in seconds)
  ///
  /// In en, this message translates to:
  /// **'The terminal window did not open. Trying again in {n, plural, =1{1 second} other{{n} seconds}}.'**
  String svcCompOpenFailedSec(int n);

  /// code comp_cron_ignored (host/cron.rs look(): jobs left out of cron.json)
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 task in cron.json is written wrong and was skipped} other{{n} tasks in cron.json are written wrong and were skipped}}. Add them again with rapp host cron or in Host settings.'**
  String svcCompCronIgnored(int n);

  /// code hact_no_answer (host/act.rs NO_ANSWER)
  ///
  /// In en, this message translates to:
  /// **'The Host component did not answer.'**
  String get svcHactNoAnswer;

  /// code hact_run_ended (host/act.rs RUN_ENDED)
  ///
  /// In en, this message translates to:
  /// **'The Host component just restarted, so restarting work did not finish. Try again.'**
  String get svcHactRunEnded;

  /// code hact_unknown_act (host/act.rs UNKNOWN_ACT)
  ///
  /// In en, this message translates to:
  /// **'Unknown action.'**
  String get svcHactUnknownAct;

  /// code hact_new_convo (host/act.rs NEW_CONVO (note of a restart))
  ///
  /// In en, this message translates to:
  /// **'Could not pick up the old conversation, so a new one was started.'**
  String get svcHactNewConvo;

  /// code hact_round_busy (host/component.rs ROUND_BUSY)
  ///
  /// In en, this message translates to:
  /// **'Another patrol is running. Try again in a moment.'**
  String get svcHactRoundBusy;

  /// code hact_no_term (host/component.rs NO_TERM)
  ///
  /// In en, this message translates to:
  /// **'The terminal did not come up.'**
  String get svcHactNoTerm;

  /// code hact_not_back (host/component.rs NOT_BACK)
  ///
  /// In en, this message translates to:
  /// **'The terminal did not come back.'**
  String get svcHactNotBack;

  /// code hact_end_failed (host/component.rs END_FAILED)
  ///
  /// In en, this message translates to:
  /// **'Could not close the Host’s terminal. Try again.'**
  String get svcHactEndFailed;

  /// code cron_changed (host/cron.rs CHANGED)
  ///
  /// In en, this message translates to:
  /// **'The command of this task just changed. Take another look.'**
  String get svcCronChanged;

  /// code cron_no_rev (host/cron.rs NO_REV)
  ///
  /// In en, this message translates to:
  /// **'An approval must include the command you saw (rev).'**
  String get svcCronNoRev;

  /// code cron_no_id (host/cron.rs act_at_from(): no job id)
  ///
  /// In en, this message translates to:
  /// **'The task id is missing.'**
  String get svcCronNoId;

  /// code cron_bad_id (host/cron.rs act_at_from(): a job id against rapp_patrol::cron::ID_RULE)
  ///
  /// In en, this message translates to:
  /// **'An id must start with a lowercase letter and use only lowercase letters, digits, - and _, up to 40 characters: {id}'**
  String svcCronBadId(String id);

  /// code cron_bad_list (host/cron.rs act_at_from(): a task list that cannot be read)
  ///
  /// In en, this message translates to:
  /// **'The task list is not right: {err}'**
  String svcCronBadList(String err);

  /// code cron_no_data_dir (host/cron.rs act_at_from(): no data folder)
  ///
  /// In en, this message translates to:
  /// **'This device has no data folder, so the approval cannot be saved.'**
  String get svcCronNoDataDir;

  /// code cron_no_job (host/cron.rs act_at_from(): no job with that id)
  ///
  /// In en, this message translates to:
  /// **'There is no task with id {id}.'**
  String svcCronNoJob(String id);

  /// code cron_job_stopped (host/cron.rs act_at_from(): approving a stopped job)
  ///
  /// In en, this message translates to:
  /// **'This task is stopped. Turn it on before approving it.'**
  String get svcCronJobStopped;

  /// code cron_busy (host/cron.rs act_at_from(): cron.json changed meanwhile)
  ///
  /// In en, this message translates to:
  /// **'cron.json just changed. Tap again.'**
  String get svcCronBusy;

  /// code cron_bad_act (host/cron.rs act_at_from(): unknown act)
  ///
  /// In en, this message translates to:
  /// **'act must be list, put, approve, reject or run.'**
  String get svcCronBadAct;

  /// code notice_relogin (host/login.rs ask_text() without a device name; why/how are filled in by the app from text_why_codes/text_fix_codes)
  ///
  /// In en, this message translates to:
  /// **'{why} The Host cannot sign in by itself. Do this on the Host’s computer: {how}'**
  String svcNoticeRelogin(String why, String how);

  /// code notice_relogin_on (host/login.rs ask_text() with the device name; why/how are filled in by the app from text_why_codes/text_fix_codes)
  ///
  /// In en, this message translates to:
  /// **'{device}: {why} The Host cannot sign in by itself. Do this on {device}: {how}'**
  String svcNoticeReloginOn(String device, String why, String how);

  /// code notice_share_ask (host/component.rs share_ask_text(): rules put back (rules: joined with 「、」))
  ///
  /// In en, this message translates to:
  /// **'{name} must ask you before sharing notes. This setting was missing and has been put back ({rules}).'**
  String svcNoticeShareAsk(String name, String rules);

  /// code notice_cron_stopped (host/component.rs remind_text())
  ///
  /// In en, this message translates to:
  /// **'Scheduled tasks of {name} stopped. Its input box may have text that was not sent. Take a look.'**
  String svcNoticeCronStopped(String name);

  /// code host_stuck_turn (host/component.rs stuck_notice(): the Host's turn at work too long, and the line it began with)
  ///
  /// In en, this message translates to:
  /// **'{name} has spent {mins, plural, =1{1 minute} other{{mins} minutes}} on this turn: {cause}'**
  String svcHostStuckTurn(String name, int mins, String cause);

  /// code host_stuck_turn with no cause (host/component.rs stuck_notice(): the line the turn began with could not be read)
  ///
  /// In en, this message translates to:
  /// **'{name} has spent {mins, plural, =1{1 minute} other{{mins} minutes}} on this turn'**
  String svcHostStuckTurnBare(String name, int mins);

  /// code notice_not_started (host/component.rs told_allow_all(); why is filled in by the app from text_why_codes/text_fix_codes (svcCompWhyFix))
  ///
  /// In en, this message translates to:
  /// **'{name} did not start: {why}'**
  String svcNoticeNotStarted(String name, String why);

  /// app only (comp_words.dart compWhyOf): a reason and its way out, as act::say_why joins them
  ///
  /// In en, this message translates to:
  /// **'{say} ({fix})'**
  String svcCompWhyFix(String say, String fix);

  /// code comp_name_load: the component's name (rust/service/src/components/mod.rs item() name_code/desc_code)
  ///
  /// In en, this message translates to:
  /// **'System resources'**
  String get svcCompNameLoad;

  /// code comp_desc_load: the component's one sentence (rust/service/src/components/mod.rs item() name_code/desc_code)
  ///
  /// In en, this message translates to:
  /// **'CPU, memory, disk and temperature, with a warning when one nears its limit'**
  String get svcCompDescLoad;

  /// code comp_name_ai_usage: the component's name (rust/service/src/components/mod.rs item() name_code/desc_code)
  ///
  /// In en, this message translates to:
  /// **'AI usage'**
  String get svcCompNameAiUsage;

  /// code comp_desc_ai_usage: the component's one sentence (rust/service/src/components/mod.rs item() name_code/desc_code)
  ///
  /// In en, this message translates to:
  /// **'What is left of the AI subscriptions on this machine, with tokens, work hours and cost'**
  String get svcCompDescAiUsage;

  /// code comp_name_host: the component's name (rust/service/src/components/mod.rs item() name_code/desc_code)
  ///
  /// In en, this message translates to:
  /// **'Host'**
  String get svcCompNameHost;

  /// code comp_desc_host: the component's one sentence (rust/service/src/components/mod.rs item() name_code/desc_code)
  ///
  /// In en, this message translates to:
  /// **'Puts the Host of this computer back to work after startup and runs its scheduled tasks on time'**
  String get svcCompDescHost;

  /// code comp_name_docs: the component's name (rust/service/src/components/mod.rs item() name_code/desc_code)
  ///
  /// In en, this message translates to:
  /// **'Live documents'**
  String get svcCompNameDocs;

  /// code comp_desc_docs: the component's one sentence (rust/service/src/components/mod.rs item() name_code/desc_code)
  ///
  /// In en, this message translates to:
  /// **'Documents open on your phone update as soon as they change on this computer'**
  String get svcCompDescDocs;

  /// code comp_docs_full (rust/service/src/docs/component.rs)
  ///
  /// In en, this message translates to:
  /// **'The disk is full. Updates still arrive, but old versions are not kept.'**
  String get svcCompDocsFull;

  /// code comp_docs_unwritable (rust/service/src/docs/component.rs)
  ///
  /// In en, this message translates to:
  /// **'Old versions cannot be saved. Updates still arrive.'**
  String get svcCompDocsUnwritable;

  /// code hset_slow (rust/service/src/host/serve.rs SLOW)
  ///
  /// In en, this message translates to:
  /// **'Reading the Host folder took too long. Try again in a moment.'**
  String get svcHsetSlow;

  /// code hset_write_slow (rust/service/src/host/settings.rs WRITE_SLOW)
  ///
  /// In en, this message translates to:
  /// **'Saving took too long to confirm. It may already be saved. Refresh to check.'**
  String get svcHsetWriteSlow;

  /// code hset_kept (rust/service/src/host/settings.rs KEPT (host_init step note))
  ///
  /// In en, this message translates to:
  /// **'A profile was already there. It was left as it is.'**
  String get svcHsetKept;

  /// code hset_file_bad_json (rust/service/src/host/settings.rs bad_json)
  ///
  /// In en, this message translates to:
  /// **'{file} is not valid JSON: {error}'**
  String svcHsetFileBadJson(String file, String error);

  /// code hset_file_unreadable (rust/service/src/host/settings.rs unreadable)
  ///
  /// In en, this message translates to:
  /// **'Cannot read {file}: {error}'**
  String svcHsetFileUnreadable(String file, String error);

  /// code hset_avatar_not_base64 (rust/service/src/host/settings.rs decode)
  ///
  /// In en, this message translates to:
  /// **'The avatar is not base64.'**
  String get svcHsetAvatarNotBase64;

  /// code hset_set_not_object (rust/service/src/host/settings.rs set_at)
  ///
  /// In en, this message translates to:
  /// **'The changes must be a JSON object.'**
  String get svcHsetSetNotObject;

  /// code hset_soul_alone (rust/service/src/host/settings.rs soul_at)
  ///
  /// In en, this message translates to:
  /// **'Save the soul matrix on its own.'**
  String get svcHsetSoulAlone;

  /// code hset_levels_not_object (rust/service/src/host/settings.rs soul_at)
  ///
  /// In en, this message translates to:
  /// **'levels must be an object.'**
  String get svcHsetLevelsNotObject;

  /// code hset_level_range (rust/service/src/host/settings.rs soul_at)
  ///
  /// In en, this message translates to:
  /// **'{key} must be a whole number from 1 to 5.'**
  String svcHsetLevelRange(String key);

  /// code hset_no_dir (rust/service/src/host/settings.rs no_host_dir)
  ///
  /// In en, this message translates to:
  /// **'The Host folder does not exist yet.'**
  String get svcHsetNoDir;

  /// code hset_models_alone (rust/service/src/host/settings.rs models_at)
  ///
  /// In en, this message translates to:
  /// **'Save the model policy on its own.'**
  String get svcHsetModelsAlone;

  /// code hset_rows_not_list (rust/service/src/host/settings.rs models_at)
  ///
  /// In en, this message translates to:
  /// **'rows must be a list.'**
  String get svcHsetRowsNotList;

  /// code hset_uses_not_text (rust/service/src/host/settings.rs models_at)
  ///
  /// In en, this message translates to:
  /// **'uses must be text.'**
  String get svcHsetUsesNotText;

  /// code hset_flag_not_bool (rust/service/src/host/settings.rs models_at)
  ///
  /// In en, this message translates to:
  /// **'{key} must be true or false.'**
  String svcHsetFlagNotBool(String key);

  /// code hset_scope_alone (rust/service/src/host/settings.rs scope_at)
  ///
  /// In en, this message translates to:
  /// **'Save the scope on its own.'**
  String get svcHsetScopeAlone;

  /// code hset_scope_not_text (rust/service/src/host/settings.rs scope_at)
  ///
  /// In en, this message translates to:
  /// **'The scope must be text.'**
  String get svcHsetScopeNotText;

  /// code hset_program_rule (rust/service/src/host/settings.rs set_at (rapp_patrol PROGRAM_RULE))
  ///
  /// In en, this message translates to:
  /// **'A program name can use only letters, digits, ., _ and -, for example gemini.'**
  String get svcHsetProgramRule;

  /// code hset_tool_program_rule (rust/service/src/host/settings.rs check_init)
  ///
  /// In en, this message translates to:
  /// **'The program name of the AI tool can use only letters, digits, ., _ and -, for example gemini.'**
  String get svcHsetToolProgramRule;

  /// code hset_dir_not_full (rust/service/src/host/settings.rs check_init)
  ///
  /// In en, this message translates to:
  /// **'Enter the full path of the folder.'**
  String get svcHsetDirNotFull;

  /// code hset_name_rule (rust/service/src/host/settings.rs check_init)
  ///
  /// In en, this message translates to:
  /// **'Enter a name of up to {max} characters.'**
  String svcHsetNameRule(String max);

  /// code hset_since_required (rust/service/src/host/settings.rs check_init)
  ///
  /// In en, this message translates to:
  /// **'Enter the join date.'**
  String get svcHsetSinceRequired;

  /// code hset_mkdir_failed (rust/service/src/host/settings.rs file_step)
  ///
  /// In en, this message translates to:
  /// **'Cannot create the folder: {error}'**
  String svcHsetMkdirFailed(String error);

  /// code hset_file_changed (rust/service/src/host/settings.rs write_profile)
  ///
  /// In en, this message translates to:
  /// **'{file} was just changed. Start work again.'**
  String svcHsetFileChanged(String file);

  /// code hset_no_component (rust/service/src/host/settings.rs component_step)
  ///
  /// In en, this message translates to:
  /// **'This device has no Host component.'**
  String get svcHsetNoComponent;

  /// code diag_no_data (rust/service/src/diag/mod.rs NO_DATA)
  ///
  /// In en, this message translates to:
  /// **'This device has no data folder.'**
  String get svcDiagNoData;

  /// code diag_bad_act (rust/service/src/diag/mod.rs ACTS)
  ///
  /// In en, this message translates to:
  /// **'act must be start, show, apply, log, prompt_get or prompt_set.'**
  String get svcDiagBadAct;

  /// code diag_prompt_too_long (rust/service/src/diag/mod.rs prompt_set)
  ///
  /// In en, this message translates to:
  /// **'The prompt is too long (at most {kb} KB).'**
  String svcDiagPromptTooLong(String kb);

  /// code diag_prompt_not_written (rust/service/src/diag/mod.rs prompt_set)
  ///
  /// In en, this message translates to:
  /// **'The prompt was not saved: {error}'**
  String svcDiagPromptNotWritten(String error);

  /// code diag_no_first_line (rust/service/src/diag/mod.rs NO_FIRST_LINE)
  ///
  /// In en, this message translates to:
  /// **'dsh-tui cannot start with a first message. Use another tool for the check (claude, codex, opencode, agy).'**
  String get svcDiagNoFirstLine;

  /// code diag_bad_tool (rust/service/src/diag/mod.rs choose_tool)
  ///
  /// In en, this message translates to:
  /// **'Wrong tool name: {tool}. A program name can use only letters, digits, ., _ and -, for example gemini.'**
  String svcDiagBadTool(String tool);

  /// code diag_too_many (rust/service/src/diag/mod.rs dir_failed (TOO_MANY))
  ///
  /// In en, this message translates to:
  /// **'Could not create the folder for the check: too many checks this second.'**
  String get svcDiagTooMany;

  /// code diag_dir_failed (rust/service/src/diag/mod.rs dir_failed)
  ///
  /// In en, this message translates to:
  /// **'Could not create the folder for the check: {error}'**
  String svcDiagDirFailed(String error);

  /// code diag_term_failed (rust/service/src/diag/mod.rs start)
  ///
  /// In en, this message translates to:
  /// **'The terminal did not open.'**
  String get svcDiagTermFailed;

  /// code diag_changed (rust/service/src/diag/plans.rs CHANGED)
  ///
  /// In en, this message translates to:
  /// **'The plans just changed. Take another look.'**
  String get svcDiagChanged;

  /// code diag_done (rust/service/src/diag/plans.rs DONE)
  ///
  /// In en, this message translates to:
  /// **'This plan was already carried out.'**
  String get svcDiagDone;

  /// code diag_no_host (rust/service/src/diag/plans.rs NO_HOST)
  ///
  /// In en, this message translates to:
  /// **'This computer has no Host, so there are no scheduled tasks to pause.'**
  String get svcDiagNoHost;

  /// code diag_advice_only (rust/service/src/diag/plans.rs ADVICE_ONLY)
  ///
  /// In en, this message translates to:
  /// **'This is advice. rApp will not do it for you.'**
  String get svcDiagAdviceOnly;

  /// code diag_not_ours (rust/service/src/diag/plans.rs NOT_OURS)
  ///
  /// In en, this message translates to:
  /// **'rApp does not carry out this kind of plan.'**
  String get svcDiagNotOurs;

  /// code diag_all_stopped (rust/service/src/diag/plans.rs ALL_STOPPED)
  ///
  /// In en, this message translates to:
  /// **'These are all paused already.'**
  String get svcDiagAllStopped;

  /// code diag_bad_run (rust/service/src/diag/plans.rs BAD_RUN)
  ///
  /// In en, this message translates to:
  /// **'Wrong check number.'**
  String get svcDiagBadRun;

  /// code diag_no_jobs (rust/service/src/diag/plans.rs no_jobs (ids joined with 、))
  ///
  /// In en, this message translates to:
  /// **'The Host has no such scheduled task: {jobs}'**
  String svcDiagNoJobs(String jobs);

  /// code diag_no_run (rust/service/src/diag/plans.rs no_run)
  ///
  /// In en, this message translates to:
  /// **'No such check: {run}'**
  String svcDiagNoRun(String run);

  /// code diag_plans_bad_json (rust/service/src/diag/plans.rs parse)
  ///
  /// In en, this message translates to:
  /// **'plans.json is not valid JSON: {error}'**
  String svcDiagPlansBadJson(String error);

  /// code diag_plans_no_list (rust/service/src/diag/plans.rs parse)
  ///
  /// In en, this message translates to:
  /// **'plans.json has no plans list.'**
  String get svcDiagPlansNoList;

  /// code diag_jobs_count (rust/service/src/diag/plans.rs pause_plan)
  ///
  /// In en, this message translates to:
  /// **'List 1 to {max} task ids to pause.'**
  String svcDiagJobsCount(String max);

  /// code diag_bad_job_id (rust/service/src/diag/plans.rs pause_plan (id quoted))
  ///
  /// In en, this message translates to:
  /// **'Wrong task id: {id}'**
  String svcDiagBadJobId(String id);

  /// code diag_jobs_unreadable (rust/service/src/diag/plans.rs pause_plan)
  ///
  /// In en, this message translates to:
  /// **'Cannot read the scheduled tasks of the Host: {error}'**
  String svcDiagJobsUnreadable(String error);

  /// code diag_skip_stopped (rust/service/src/diag/plans.rs pause_plan (ids joined with 、))
  ///
  /// In en, this message translates to:
  /// **'Already paused, so skipped: {jobs}'**
  String svcDiagSkipStopped(String jobs);

  /// code diag_file_unreadable (rust/service/src/diag/plans.rs read_plain)
  ///
  /// In en, this message translates to:
  /// **'Cannot read {file}: {error}'**
  String svcDiagFileUnreadable(String file, String error);

  /// code diag_not_plain (rust/service/src/diag/plans.rs read_plain)
  ///
  /// In en, this message translates to:
  /// **'{file} is not a regular file.'**
  String svcDiagNotPlain(String file);

  /// code diag_file_too_big (rust/service/src/diag/plans.rs too_big)
  ///
  /// In en, this message translates to:
  /// **'{file} is too large (over {kb} KB).'**
  String svcDiagFileTooBig(String file, String kb);

  /// code diag_plans_not_written (rust/service/src/diag/plans.rs carry_out)
  ///
  /// In en, this message translates to:
  /// **'The plans are not written yet.'**
  String get svcDiagPlansNotWritten;

  /// code diag_no_plan (rust/service/src/diag/plans.rs carry_out)
  ///
  /// In en, this message translates to:
  /// **'There is no plan {n}.'**
  String svcDiagNoPlan(String n);

  /// code diag_cannot_run (rust/service/src/diag/plans.rs carry_out)
  ///
  /// In en, this message translates to:
  /// **'This plan cannot be carried out.'**
  String get svcDiagCannotRun;

  /// code diag_cron_changed (rust/service/src/diag/plans.rs pause)
  ///
  /// In en, this message translates to:
  /// **'cron.json was just changed. Try again.'**
  String get svcDiagCronChanged;

  /// code label_title_one_line (rust/service/src/labels.rs clean_title)
  ///
  /// In en, this message translates to:
  /// **'The title must be one line.'**
  String get svcLabelTitleOneLine;

  /// code label_title_too_long (rust/service/src/labels.rs clean_title)
  ///
  /// In en, this message translates to:
  /// **'The title can be up to {max} characters.'**
  String svcLabelTitleTooLong(String max);

  /// code label_note_control (rust/service/src/labels.rs clean_note)
  ///
  /// In en, this message translates to:
  /// **'The note has characters that cannot be shown.'**
  String get svcLabelNoteControl;

  /// code label_note_too_long (rust/service/src/labels.rs clean_note)
  ///
  /// In en, this message translates to:
  /// **'The note can be up to {max} characters.'**
  String svcLabelNoteTooLong(String max);

  /// code label_full (rust/service/src/labels.rs set)
  ///
  /// In en, this message translates to:
  /// **'There are already {max} labels. Revert some first.'**
  String svcLabelFull(String max);

  /// code label_save_failed (rust/service/src/labels.rs change)
  ///
  /// In en, this message translates to:
  /// **'Could not save: {error}'**
  String svcLabelSaveFailed(String error);

  /// code share_sensitive (rust/service/src/sharing.rs SENSITIVE_WARN (warn_code))
  ///
  /// In en, this message translates to:
  /// **'Sharing this port also hands over the network this machine can reach.'**
  String get svcShareSensitive;

  /// code ai_no_link_needed (rust/service/src/ai_usage/link.rs nothing_to_link)
  ///
  /// In en, this message translates to:
  /// **'This CLI does not need linking.'**
  String get svcAiNoLinkNeeded;

  /// code ai_settings_unwritable (rust/service/src/ai_usage/link.rs unwritable)
  ///
  /// In en, this message translates to:
  /// **'Cannot write the settings file: {error}'**
  String svcAiSettingsUnwritable(String error);

  /// code ai_settings_not_object (rust/service/src/ai_usage/link.rs read_json)
  ///
  /// In en, this message translates to:
  /// **'The settings file is not a JSON object.'**
  String get svcAiSettingsNotObject;

  /// code ai_settings_bad (rust/service/src/ai_usage/link.rs read_json)
  ///
  /// In en, this message translates to:
  /// **'The settings file has comments or a format error, so it cannot be linked automatically.'**
  String get svcAiSettingsBad;

  /// code ai_settings_unreadable (rust/service/src/ai_usage/link.rs read_json)
  ///
  /// In en, this message translates to:
  /// **'Cannot read the settings file: {error}'**
  String svcAiSettingsUnreadable(String error);

  /// code ai_mkdir_failed (rust/service/src/ai_usage/link.rs write)
  ///
  /// In en, this message translates to:
  /// **'Cannot create the folder: {error}'**
  String svcAiMkdirFailed(String error);

  /// code ai_settings_read_only (rust/service/src/ai_usage/link.rs check_writable)
  ///
  /// In en, this message translates to:
  /// **'The settings file is read-only.'**
  String get svcAiSettingsReadOnly;

  /// code ai_settings_undeletable (rust/service/src/ai_usage/link.rs unlink)
  ///
  /// In en, this message translates to:
  /// **'Cannot delete the settings file: {error}'**
  String svcAiSettingsUndeletable(String error);

  /// code ai_wait_login (rust/service/src/ai_usage/mod.rs WAIT_LOGIN)
  ///
  /// In en, this message translates to:
  /// **'Waiting for someone to log in.'**
  String get svcAiWaitLogin;

  /// code ai_no_home (rust/service/src/ai_usage/mod.rs NO_HOME)
  ///
  /// In en, this message translates to:
  /// **'Cannot find the home folder.'**
  String get svcAiNoHome;

  /// code ai_no_login_home (rust/service/src/ai_usage/mod.rs NO_LOGIN_HOME)
  ///
  /// In en, this message translates to:
  /// **'Cannot find the home folder of the user who is logged in.'**
  String get svcAiNoLoginHome;

  /// code ai_system_no_usage (rust/service/src/ai_usage/mod.rs SYSTEM_NO_USAGE)
  ///
  /// In en, this message translates to:
  /// **'While the service runs as the system, this device cannot read the AI usage of the user yet.'**
  String get svcAiSystemNoUsage;

  /// code ai_claude_no_quota (rust/service/src/ai_usage/mod.rs missing_why)
  ///
  /// In en, this message translates to:
  /// **'Claude quota not linked'**
  String get svcAiClaudeNoQuota;

  /// code ai_agy_no_quota (rust/service/src/ai_usage/mod.rs missing_why)
  ///
  /// In en, this message translates to:
  /// **'agy quota not linked'**
  String get svcAiAgyNoQuota;

  /// code center_not_found (rust/service/src/companion.rs run_once)
  ///
  /// In en, this message translates to:
  /// **'Cannot find {program}.'**
  String svcCenterNotFound(String program);

  /// code center_not_started (rust/service/src/companion.rs not_started)
  ///
  /// In en, this message translates to:
  /// **'It did not start.'**
  String get svcCenterNotStarted;

  /// code center_port_taken (rust/service/src/companion.rs run_once)
  ///
  /// In en, this message translates to:
  /// **'Port {port} is in use.'**
  String svcCenterPortTaken(String port);

  /// code center_ports_taken (rust/service/src/companion.rs after_taken (macOS))
  ///
  /// In en, this message translates to:
  /// **'Ports {from}–{to} are all in use.'**
  String svcCenterPortsTaken(String from, String to);

  /// code load_cpu_busy (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'CPU above 90% for a while'**
  String get svcLoadCpuBusy;

  /// code load_gpu_busy (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'GPU above 90% for a while'**
  String get svcLoadGpuBusy;

  /// code load_mem_low (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'Only {pct}% of memory left'**
  String svcLoadMemLow(String pct);

  /// code load_mem_pressure (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'Memory pressure is high'**
  String get svcLoadMemPressure;

  /// code load_mem_eta (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'Memory runs out in about {min, plural, =1{1 minute} other{{min} minutes}}'**
  String svcLoadMemEta(int min);

  /// code load_overheat (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'Overheating. The system is slowing down'**
  String get svcLoadOverheat;

  /// code load_hot_for (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'Running hot for {min, plural, =1{1 minute} other{{min} minutes}}'**
  String svcLoadHotFor(int min);

  /// code load_battery_low (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'Battery at {pct}%, not plugged in'**
  String svcLoadBatteryLow(String pct);

  /// code load_disk_eta (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'Disk full in about {min, plural, =1{1 minute} other{{min} minutes}} ({mount}, {pct}% left)'**
  String svcLoadDiskEta(int min, String mount, String pct);

  /// code load_disk_eta_in (rust/service/src/load/rules.rs evaluate (names a folder))
  ///
  /// In en, this message translates to:
  /// **'Disk full in about {min, plural, =1{1 minute} other{{min} minutes}} ({mount}, {pct}% left, holds {path})'**
  String svcLoadDiskEtaIn(int min, String mount, String pct, String path);

  /// code load_disk_low (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'Only {gb} GB of disk left ({mount}, {pct}% left)'**
  String svcLoadDiskLow(String gb, String mount, String pct);

  /// code load_disk_low_in (rust/service/src/load/rules.rs evaluate (names a folder))
  ///
  /// In en, this message translates to:
  /// **'Only {gb} GB of disk left ({mount}, {pct}% left, holds {path})'**
  String svcLoadDiskLowIn(String gb, String mount, String pct, String path);

  /// code load_inode_low (rust/service/src/load/rules.rs evaluate)
  ///
  /// In en, this message translates to:
  /// **'Only {pct}% of inodes left ({mount})'**
  String svcLoadInodeLow(String pct, String mount);

  /// code upd_manifest_not_json (rust/update/src/lib.rs parse_manifest_for)
  ///
  /// In en, this message translates to:
  /// **'The update list is not valid JSON.'**
  String get svcUpdManifestNotJson;

  /// code upd_manifest_no_version (rust/update/src/lib.rs parse_manifest_for)
  ///
  /// In en, this message translates to:
  /// **'The update list has no version number.'**
  String get svcUpdManifestNoVersion;

  /// code upd_manifest_bad_version (rust/update/src/lib.rs parse_manifest_for)
  ///
  /// In en, this message translates to:
  /// **'The version number in the update list cannot be read.'**
  String get svcUpdManifestBadVersion;

  /// code upd_manifest_bad_asset (rust/update/src/lib.rs parse_manifest_for)
  ///
  /// In en, this message translates to:
  /// **'A package entry in the update list is malformed.'**
  String get svcUpdManifestBadAsset;

  /// code upd_manifest_no_url (rust/update/src/lib.rs parse_manifest_for)
  ///
  /// In en, this message translates to:
  /// **'The update list has no download address.'**
  String get svcUpdManifestNoUrl;

  /// code upd_manifest_no_sha (rust/update/src/lib.rs parse_manifest_for)
  ///
  /// In en, this message translates to:
  /// **'The update list has no checksum.'**
  String get svcUpdManifestNoSha;

  /// code upd_manifest_no_size (rust/update/src/lib.rs parse_manifest_for)
  ///
  /// In en, this message translates to:
  /// **'The update list has no file size.'**
  String get svcUpdManifestNoSize;

  /// code upd_manifest_not_https (rust/update/src/lib.rs parse_manifest_for)
  ///
  /// In en, this message translates to:
  /// **'The download address is not https.'**
  String get svcUpdManifestNotHttps;

  /// code upd_manifest_bad_sha (rust/update/src/lib.rs parse_manifest_for)
  ///
  /// In en, this message translates to:
  /// **'The checksum in the update list is malformed.'**
  String get svcUpdManifestBadSha;

  /// code upd_manifest_zero_size (rust/update/src/lib.rs parse_manifest_for)
  ///
  /// In en, this message translates to:
  /// **'The file size in the update list is 0.'**
  String get svcUpdManifestZeroSize;

  /// code upd_http (rust/update/src/fetch.rs curl_reason)
  ///
  /// In en, this message translates to:
  /// **'The update server answered HTTP {status}.'**
  String svcUpdHttp(String status);

  /// code upd_curl_exit (rust/update/src/fetch.rs curl_reason)
  ///
  /// In en, this message translates to:
  /// **'The download stopped (curl exit code {exit}).'**
  String svcUpdCurlExit(String exit);

  /// code upd_bad_proxy (rust/update/src/fetch.rs validate_proxy)
  ///
  /// In en, this message translates to:
  /// **'The proxy address is not valid.'**
  String get svcUpdBadProxy;

  /// code upd_no_cache_dir (rust/update/src/fetch.rs)
  ///
  /// In en, this message translates to:
  /// **'Cannot create the download folder.'**
  String get svcUpdNoCacheDir;

  /// code upd_no_curl (rust/update/src/fetch.rs)
  ///
  /// In en, this message translates to:
  /// **'Cannot run curl.'**
  String get svcUpdNoCurl;

  /// code upd_manifest_unreadable (rust/update/src/fetch.rs fetch_manifest_for_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'Cannot read the downloaded update list.'**
  String get svcUpdManifestUnreadable;

  /// code upd_no_latest_json (rust/update/src/fetch.rs fetch_manifest_for_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'The latest release has no latest.json (404).'**
  String get svcUpdNoLatestJson;

  /// code upd_bad_version (rust/update/src/fetch.rs download_with_proxy, apply.rs verify, svc-macos/src/update.rs check_once)
  ///
  /// In en, this message translates to:
  /// **'The version number cannot be read.'**
  String get svcUpdBadVersion;

  /// code upd_no_free_space_info (rust/update/src/fetch.rs download_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'Cannot tell how much disk space is free.'**
  String get svcUpdNoFreeSpaceInfo;

  /// code upd_no_space (rust/update/src/fetch.rs download_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'Not enough free disk space.'**
  String get svcUpdNoSpace;

  /// code upd_old_part (rust/update/src/fetch.rs download_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'Cannot delete the old download.'**
  String get svcUpdOldPart;

  /// code upd_wrong_size (rust/update/src/fetch.rs download_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'The download has the wrong size.'**
  String get svcUpdWrongSize;

  /// code upd_download_unreadable (rust/update/src/fetch.rs download_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'Cannot read the downloaded file.'**
  String get svcUpdDownloadUnreadable;

  /// code upd_wrong_sha (rust/update/src/fetch.rs download_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'The download did not pass its checksum.'**
  String get svcUpdWrongSha;

  /// code upd_rename_failed (rust/update/src/fetch.rs download_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'The download finished, but the file could not be renamed.'**
  String get svcUpdRenameFailed;

  /// code upd_old_unzip_dir (rust/update/src/apply.rs verify)
  ///
  /// In en, this message translates to:
  /// **'Cannot remove the old unpacked copy.'**
  String get svcUpdOldUnzipDir;

  /// code upd_no_ditto (rust/update/src/apply.rs verify)
  ///
  /// In en, this message translates to:
  /// **'Cannot run ditto.'**
  String get svcUpdNoDitto;

  /// code upd_unzip_failed (rust/update/src/apply.rs verify)
  ///
  /// In en, this message translates to:
  /// **'Unpacking failed (ditto exit code {exit}).'**
  String svcUpdUnzipFailed(String exit);

  /// code upd_no_app_in_zip (rust/update/src/apply.rs verify)
  ///
  /// In en, this message translates to:
  /// **'The package has no rapp.app.'**
  String get svcUpdNoAppInZip;

  /// code upd_new_version_unreadable (rust/update/src/apply.rs verify)
  ///
  /// In en, this message translates to:
  /// **'Cannot read the version number of the new version.'**
  String get svcUpdNewVersionUnreadable;

  /// code upd_zip_version (rust/update/src/apply.rs verify)
  ///
  /// In en, this message translates to:
  /// **'The package holds version {got}, not {want}.'**
  String svcUpdZipVersion(String got, String want);

  /// code upd_no_codesign (rust/update/src/apply.rs verify_local)
  ///
  /// In en, this message translates to:
  /// **'Cannot run codesign.'**
  String get svcUpdNoCodesign;

  /// code upd_bad_signature (rust/update/src/apply.rs verify_local)
  ///
  /// In en, this message translates to:
  /// **'The signature check failed.'**
  String get svcUpdBadSignature;

  /// code upd_bad_location (rust/update/src/apply.rs install)
  ///
  /// In en, this message translates to:
  /// **'rApp is not in a place it can be updated.'**
  String get svcUpdBadLocation;

  /// code upd_staging_stuck (rust/update/src/apply.rs install)
  ///
  /// In en, this message translates to:
  /// **'Cannot remove the .rapp-new.app left from last time.'**
  String get svcUpdStagingStuck;

  /// code upd_cannot_move_new (rust/update/src/apply.rs install)
  ///
  /// In en, this message translates to:
  /// **'Cannot move the new version into place.'**
  String get svcUpdCannotMoveNew;

  /// code upd_left_old_previous (rust/update/src/apply.rs install (joined part))
  ///
  /// In en, this message translates to:
  /// **'The older previous version is still in previous/.rapp-old.backup.'**
  String get svcUpdLeftOldPrevious;

  /// code upd_left_new (rust/update/src/apply.rs install (joined part))
  ///
  /// In en, this message translates to:
  /// **'The version to install is still in .rapp-new.app.'**
  String get svcUpdLeftNew;

  /// code upd_previous_stuck (rust/update/src/apply.rs install)
  ///
  /// In en, this message translates to:
  /// **'Cannot remove the old version in previous.'**
  String get svcUpdPreviousStuck;

  /// code upd_current_partial (rust/update/src/apply.rs install)
  ///
  /// In en, this message translates to:
  /// **'The current version was not moved completely. A whole copy is in previous.'**
  String get svcUpdCurrentPartial;

  /// code upd_cannot_move_current (rust/update/src/apply.rs install)
  ///
  /// In en, this message translates to:
  /// **'Cannot move the current version aside.'**
  String get svcUpdCannotMoveCurrent;

  /// code upd_swap_restored (rust/update/src/apply.rs install)
  ///
  /// In en, this message translates to:
  /// **'Could not switch to the new version. The current one is back in place.'**
  String get svcUpdSwapRestored;

  /// code upd_swap_left_previous (rust/update/src/apply.rs install)
  ///
  /// In en, this message translates to:
  /// **'Could not switch to the new version. The current one is in previous.'**
  String get svcUpdSwapLeftPrevious;

  /// code upd_swap_copied_back (rust/update/src/apply.rs install)
  ///
  /// In en, this message translates to:
  /// **'Could not switch to the new version. The current one was copied back from previous.'**
  String get svcUpdSwapCopiedBack;

  /// code upd_version_invalid (rust/update/src/headless.rs, winpkg.rs unpack; service update_dismiss)
  ///
  /// In en, this message translates to:
  /// **'The version number is not valid.'**
  String get svcUpdVersionInvalid;

  /// code upd_same_version (rust/update/src/headless.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'This version is already running.'**
  String get svcUpdSameVersion;

  /// code upd_no_unpack_dir (rust/update/src/headless.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'Cannot create the unpack folder: {error}'**
  String svcUpdNoUnpackDir(String error);

  /// code upd_cannot_unpack (rust/update/src/headless.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'Cannot unpack the download.'**
  String get svcUpdCannotUnpack;

  /// code upd_unpack_dir_unreadable (rust/update/src/headless.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'Cannot read the unpack folder.'**
  String get svcUpdUnpackDirUnreadable;

  /// code upd_package_wrong_dir (rust/update/src/headless.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'The package has the wrong folder inside.'**
  String get svcUpdPackageWrongDir;

  /// code upd_package_missing (rust/update/src/headless.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'The package is missing {name}.'**
  String svcUpdPackageMissing(String name);

  /// code upd_new_service_fails (rust/update/src/headless.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'The service of the new version does not start.'**
  String get svcUpdNewServiceFails;

  /// code upd_new_service_version (rust/update/src/headless.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'The service of the new version reports the wrong version.'**
  String get svcUpdNewServiceVersion;

  /// code upd_cannot_place (rust/update/src/headless.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'Cannot put it into {path}: {error}'**
  String svcUpdCannotPlace(String path, String error);

  /// code upd_not_unpacked (rust/update/src/headless.rs switch_to)
  ///
  /// In en, this message translates to:
  /// **'Version {version} has not been unpacked.'**
  String svcUpdNotUnpacked(String version);

  /// code upd_cannot_point (rust/update/src/headless.rs switch_to, roll_back)
  ///
  /// In en, this message translates to:
  /// **'Cannot change {link}: {error}'**
  String svcUpdCannotPoint(String link, String error);

  /// code no_previous (rust/service/src/update.rs NO_PREVIOUS (update_rollback reply), headless.rs roll_back, svc-macos/src/update.rs NO_PREVIOUS)
  ///
  /// In en, this message translates to:
  /// **'There is no previous version.'**
  String get svcNoPrevious;

  /// code upd_previous_gone (rust/update/src/headless.rs roll_back)
  ///
  /// In en, this message translates to:
  /// **'The files of the previous version are gone.'**
  String get svcUpdPreviousGone;

  /// code upd_no_temp_dir (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'Cannot create a temporary folder.'**
  String get svcUpdNoTempDir;

  /// code upd_no_tar (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'Cannot run tar.'**
  String get svcUpdNoTar;

  /// code upd_untar_failed (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'Unpacking failed (exit code {exit}).'**
  String svcUpdUntarFailed(String exit);

  /// code upd_pkg_missing (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'The update package is missing {name}.'**
  String svcUpdPkgMissing(String name);

  /// code upd_pkg_version_mismatch (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'The version number in the package does not match.'**
  String get svcUpdPkgVersionMismatch;

  /// code upd_sums_bad_line (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'FILES.sha256 is malformed.'**
  String get svcUpdSumsBadLine;

  /// code upd_sums_bad_hash (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'A checksum in FILES.sha256 is malformed.'**
  String get svcUpdSumsBadHash;

  /// code upd_sums_bad_path (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'FILES.sha256 lists a path that is not allowed.'**
  String get svcUpdSumsBadPath;

  /// code upd_sums_unreadable_file (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'Cannot read a file listed in FILES.sha256.'**
  String get svcUpdSumsUnreadableFile;

  /// code upd_pkg_check_failed (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'A file in the update package did not pass its checksum.'**
  String get svcUpdPkgCheckFailed;

  /// code upd_sums_empty (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'FILES.sha256 is empty.'**
  String get svcUpdSumsEmpty;

  /// code upd_sums_missing (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'FILES.sha256 does not cover {name}.'**
  String svcUpdSumsMissing(String name);

  /// code upd_mark_failed (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'Cannot mark the unpacked version as complete.'**
  String get svcUpdMarkFailed;

  /// code upd_move_version_dir (rust/update/src/winpkg.rs unpack)
  ///
  /// In en, this message translates to:
  /// **'Cannot move the version folder.'**
  String get svcUpdMoveVersionDir;

  /// code upd_no_platform_pkg (rust/service/src/update_linux.rs fetch_and_unpack)
  ///
  /// In en, this message translates to:
  /// **'latest.json has no package for this platform.'**
  String get svcUpdNoPlatformPkg;

  /// code upd_manifest_changed (rust/service/src/update_linux.rs fetch_and_unpack)
  ///
  /// In en, this message translates to:
  /// **'latest.json now lists another version. It will try again next time.'**
  String get svcUpdManifestChanged;

  /// code manual_install (rust/service/src/update_mac.rs MANUAL_INSTALL_TEXT (daemon code manual_install))
  ///
  /// In en, this message translates to:
  /// **'The new version is signed differently. Install it by hand from the release page.'**
  String get svcManualInstall;

  /// code upd_cmd_failed (rust/service/src/update_mac.rs SocketSwitcher::call, update_win.rs PipeSwitcher)
  ///
  /// In en, this message translates to:
  /// **'{what} failed.'**
  String svcUpdCmdFailed(String what);

  /// code upd_no_pipe (rust/service/src/update_win.rs PipeSwitcher)
  ///
  /// In en, this message translates to:
  /// **'Cannot find the rapp-svc pipe.'**
  String get svcUpdNoPipe;

  /// code upd_leftover (rust/service/src/update.rs LEFTOVER (status error; update_apply/update_rollback reply error_code))
  ///
  /// In en, this message translates to:
  /// **'The last update left files behind. Delete .rapp-new.app next to rapp.app, or .rapp-old.backup / .rapp-old.app in previous.'**
  String get svcUpdLeftover;

  /// code still_open (rust/service/src/update.rs STILL_OPEN (status error_code too))
  ///
  /// In en, this message translates to:
  /// **'rApp is still open.'**
  String get svcStillOpen;

  /// code not_launchd (rust/service/src/update.rs NOT_LAUNCHD)
  ///
  /// In en, this message translates to:
  /// **'The service was not started by the system. Install the pkg by hand from the release page.'**
  String get svcNotLaunchd;

  /// code needs_admin (rust/service/src/update.rs NEEDS_ADMIN)
  ///
  /// In en, this message translates to:
  /// **'This update needs an administrator password.'**
  String get svcNeedsAdmin;

  /// code upd_bad_url (rust/service/src/update.rs BAD_URL)
  ///
  /// In en, this message translates to:
  /// **'The update address is not valid.'**
  String get svcUpdBadUrl;

  /// code nothing_to_install (rust/service/src/update.rs NOTHING_TO_INSTALL)
  ///
  /// In en, this message translates to:
  /// **'There is no new version to install.'**
  String get svcNothingToInstall;

  /// code upd_take_over_failed (rust/service/src/update.rs TAKE_OVER_FAILED, svc-windows/src/update.rs TAKE_OVER_FAILED)
  ///
  /// In en, this message translates to:
  /// **'The new version did not start, so rApp went back to the previous version.'**
  String get svcUpdTakeOverFailed;

  /// code not_owner (rust/service/src/update.rs BY_INSTALLER)
  ///
  /// In en, this message translates to:
  /// **'The account that installed rApp does the updates.'**
  String get svcNotOwner;

  /// code upd_upgrading (rust/service/src/update.rs UPGRADING (sent by peer.rs, peek.rs, term.rs: not coded yet))
  ///
  /// In en, this message translates to:
  /// **'The remote computer is updating. Connect again in a moment.'**
  String get svcUpdUpgrading;

  /// code upd_restart_version (rust/service/src/update.rs on_start)
  ///
  /// In en, this message translates to:
  /// **'After the restart it is {now}, not {want}.'**
  String svcUpdRestartVersion(String now, String want);

  /// code upd_restart_unknown (rust/service/src/update.rs on_start)
  ///
  /// In en, this message translates to:
  /// **'After the restart the version is unknown, not {want}.'**
  String svcUpdRestartUnknown(String want);

  /// code upd_task_crashed (rust/service/src/update.rs task_crashed)
  ///
  /// In en, this message translates to:
  /// **'The {what} task stopped unexpectedly.'**
  String svcUpdTaskCrashed(String what);

  /// code upd_not_answering (rust/service/src/update.rs pipeline)
  ///
  /// In en, this message translates to:
  /// **'{name} is not answering.'**
  String svcUpdNotAnswering(String name);

  /// code upd_download_failed (rust/service/src/update.rs pipeline)
  ///
  /// In en, this message translates to:
  /// **'The download failed.'**
  String get svcUpdDownloadFailed;

  /// code upd_download_timeout (rust/service/src/update.rs pipeline)
  ///
  /// In en, this message translates to:
  /// **'The download timed out.'**
  String get svcUpdDownloadTimeout;

  /// code upd_no_ps (rust/service/src/update.rs procs_in_use)
  ///
  /// In en, this message translates to:
  /// **'Cannot read the list of running programs.'**
  String get svcUpdNoPs;

  /// code upd_previous_version_unreadable (rust/service/src/update.rs put_in_place)
  ///
  /// In en, this message translates to:
  /// **'Cannot read the version number of the previous version.'**
  String get svcUpdPreviousVersionUnreadable;

  /// code needs_confirm (rust/service/src/update.rs apply)
  ///
  /// In en, this message translates to:
  /// **'This needs your confirmation.'**
  String get svcNeedsConfirm;

  /// code upd_daemon_unreachable (rust/svc-macos/src/client.rs request)
  ///
  /// In en, this message translates to:
  /// **'Cannot reach rapp-daemon.'**
  String get svcUpdDaemonUnreachable;

  /// code upd_daemon_send (rust/svc-macos/src/client.rs request)
  ///
  /// In en, this message translates to:
  /// **'Cannot send the request to rapp-daemon.'**
  String get svcUpdDaemonSend;

  /// code upd_daemon_silent (rust/svc-macos/src/client.rs request)
  ///
  /// In en, this message translates to:
  /// **'rapp-daemon did not answer.'**
  String get svcUpdDaemonSilent;

  /// code upd_daemon_partial (rust/svc-macos/src/client.rs request)
  ///
  /// In en, this message translates to:
  /// **'The answer from rapp-daemon was cut off.'**
  String get svcUpdDaemonPartial;

  /// code upd_daemon_garbled (rust/svc-macos/src/client.rs request)
  ///
  /// In en, this message translates to:
  /// **'The answer from rapp-daemon cannot be read.'**
  String get svcUpdDaemonGarbled;

  /// code upd_not_downloaded (rust/svc-macos/src/update.rs NOT_READY)
  ///
  /// In en, this message translates to:
  /// **'The new version has not finished downloading.'**
  String get svcUpdNotDownloaded;

  /// code upd_cannot_make_dir (rust/svc-macos/src/update.rs secure_cache)
  ///
  /// In en, this message translates to:
  /// **'Cannot create {path}: {error}'**
  String svcUpdCannotMakeDir(String path, String error);

  /// code upd_no_mac_pkg (rust/svc-macos/src/update.rs run_fetch_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'The update server has no package for this Mac.'**
  String get svcUpdNoMacPkg;

  /// code upd_feed_version (rust/svc-macos/src/update.rs fetch_verify_inner)
  ///
  /// In en, this message translates to:
  /// **'The update server now offers {got}, not {want}.'**
  String svcUpdFeedVersion(String got, String want);

  /// code upd_new_version_mismatch (rust/svc-macos/src/update.rs apply_inner)
  ///
  /// In en, this message translates to:
  /// **'The version number of the new version does not match.'**
  String get svcUpdNewVersionMismatch;

  /// code upd_no_permission_apps (rust/svc-macos/src/update.rs install)
  ///
  /// In en, this message translates to:
  /// **'No permission to replace rapp.app in /Applications.'**
  String get svcUpdNoPermissionApps;

  /// code upd_dir_not_dir (rust/svc-macos/src/secure.rs trusted_dir)
  ///
  /// In en, this message translates to:
  /// **'{path} is not a folder (it may be a symbolic link), so it is not used.'**
  String svcUpdDirNotDir(String path);

  /// code upd_dir_owner (rust/svc-macos/src/secure.rs trusted_dir)
  ///
  /// In en, this message translates to:
  /// **'{path} belongs to uid {uid}, so it is not used.'**
  String svcUpdDirOwner(String path, String uid);

  /// code upd_dir_writable (rust/svc-macos/src/secure.rs trusted_dir)
  ///
  /// In en, this message translates to:
  /// **'Other users can write to {path}, so it is not used.'**
  String svcUpdDirWritable(String path);

  /// code upd_signature_mismatch (rust/svc-windows/src/update.rs SIGNATURE_MISMATCH)
  ///
  /// In en, this message translates to:
  /// **'The signature does not match.'**
  String get svcUpdSignatureMismatch;

  /// code upd_no_windows_pkg (rust/svc-windows/src/update.rs run_fetch_with_proxy)
  ///
  /// In en, this message translates to:
  /// **'The update list has no Windows version.'**
  String get svcUpdNoWindowsPkg;

  /// code upd_host_failed (rust/service/src/update.rs failed_body(), a Host device's notice; why is filled in by the app from text_why_codes)
  ///
  /// In en, this message translates to:
  /// **'This device could not upgrade to {version}: {why}'**
  String svcUpdHostFailed(String version, String why);

  /// code upd_host_not_yet (rust/service/src/update.rs not_installed_why(): why a Host device has not upgraded, when nothing failed)
  ///
  /// In en, this message translates to:
  /// **'It is still not installed a day after it came out'**
  String get svcUpdHostNotYet;

  /// code upd_host_new_signature (rust/service/src/update.rs NEW_SIGNATURE: why a Host device did not upgrade, said at once; the button and section names are pages_en updateApplyAnyway / updateTitle)
  ///
  /// In en, this message translates to:
  /// **'The new version is signed differently from the one before, so it was not installed. To install it, tap 「Install anyway」 in 「Updates」 in rApp, or run rapp update --yes'**
  String get svcUpdHostNewSignature;

  /// code upd_host_auto_off (rust/service/src/update.rs auto_off_body(): a plain notice, once a version)
  ///
  /// In en, this message translates to:
  /// **'Version {version} is out. 「Update automatically」 is off; to update, run rapp update'**
  String svcUpdHostAutoOff(String version);

  /// code upd_clock_wrong (rust/update/src/clock.rs clock_reason(), sf-clock: why a new version did not go in; also a Host device's notice reason). dir: slow, fast or wrong (how far not known); amount: svcUpdClockHours or svcUpdClockMinutes; os: mac, win or linux. The settings path is the one on that system's screen; on Linux the command
  ///
  /// In en, this message translates to:
  /// **'{dir, select, slow{This computer\'s clock is about {amount} behind, so the new version\'s signature looks like it is from the future} fast{This computer\'s clock is about {amount} ahead, so the time of the new version\'s signature does not match} other{This computer\'s clock is wrong, so the new version\'s signature looks like it is from the future}}, and it was not installed. Set the time to be set automatically ({os, select, win{Settings › Time & language › Date & time} linux{on this machine, run sudo timedatectl set-ntp true} other{System Settings › General › Date & Time}}). Once the time is right, rApp installs it by itself.'**
  String svcUpdClockWrong(String dir, String amount, String os);

  /// how far the clock is off in svcUpdClockWrong, in whole hours (code upd_clock_wrong, unit h)
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 hour} other{{n} hours}}'**
  String svcUpdClockHours(int n);

  /// how far the clock is off in svcUpdClockWrong, in whole minutes (code upd_clock_wrong, unit min)
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 minute} other{{n} minutes}}'**
  String svcUpdClockMinutes(int n);

  /// code gate_says (rust/term/src/gate/words.rs headline(): who and act)
  ///
  /// In en, this message translates to:
  /// **'{who} wants to {act}'**
  String svcGateSays(String who, String act);

  /// code gate_says_in (rust/term/src/gate/words.rs headline(): who, project and act)
  ///
  /// In en, this message translates to:
  /// **'{who} wants to {act} in {project}'**
  String svcGateSaysIn(String who, String project, String act);

  /// code gate_says_why (rust/term/src/gate/words.rs headline(): the line and why it cannot be taken back)
  ///
  /// In en, this message translates to:
  /// **'{says}. {why}'**
  String svcGateSaysWhy(String says, String why);

  /// code gate_who_host (rust/term/src/gate/words.rs headline(): the Host asks)
  ///
  /// In en, this message translates to:
  /// **'Host'**
  String get svcGateWhoHost;

  /// code gate_half_join (rust/term/src/gate/words.rs headline(): how the halves are joined)
  ///
  /// In en, this message translates to:
  /// **'. '**
  String get svcGateHalfJoin;

  /// code gate_objs_two (rust/term/src/gate/words.rs objects(): two objects)
  ///
  /// In en, this message translates to:
  /// **'{a} and {b}'**
  String svcGateObjsTwo(String a, String b);

  /// code gate_objs_many (rust/term/src/gate/words.rs objects(): more than two)
  ///
  /// In en, this message translates to:
  /// **'{a}, {b} and others, {n} in all'**
  String svcGateObjsMany(String a, String b, String n);

  /// code gate_act_delete (rust/term/src/gate/words.rs WHAT rm/rmdir/unlink (objs: the objects, from args a, b, n))
  ///
  /// In en, this message translates to:
  /// **'delete {objs}'**
  String svcGateActDelete(String objs);

  /// code gate_act_delete_files (rust/term/src/gate/words.rs WHAT rm)
  ///
  /// In en, this message translates to:
  /// **'delete files'**
  String get svcGateActDeleteFiles;

  /// code gate_act_delete_folders (rust/term/src/gate/words.rs WHAT rmdir)
  ///
  /// In en, this message translates to:
  /// **'delete folders'**
  String get svcGateActDeleteFolders;

  /// code gate_act_push_to (rust/term/src/gate/words.rs WHAT git push)
  ///
  /// In en, this message translates to:
  /// **'push changes to {to}'**
  String svcGateActPushTo(String to);

  /// code gate_act_push (rust/term/src/gate/words.rs WHAT git push)
  ///
  /// In en, this message translates to:
  /// **'push changes'**
  String get svcGateActPush;

  /// code gate_act_commit (rust/term/src/gate/words.rs WHAT git commit)
  ///
  /// In en, this message translates to:
  /// **'commit changes'**
  String get svcGateActCommit;

  /// code gate_act_clean (rust/term/src/gate/words.rs WHAT git clean)
  ///
  /// In en, this message translates to:
  /// **'remove untracked files'**
  String get svcGateActClean;

  /// code gate_act_reset (rust/term/src/gate/words.rs WHAT git reset)
  ///
  /// In en, this message translates to:
  /// **'reset changes'**
  String get svcGateActReset;

  /// code gate_act_install (rust/term/src/gate/words.rs WHAT npm/pip/cargo install)
  ///
  /// In en, this message translates to:
  /// **'install dependencies'**
  String get svcGateActInstall;

  /// code gate_act_publish (rust/term/src/gate/words.rs WHAT npm/cargo publish)
  ///
  /// In en, this message translates to:
  /// **'publish a package'**
  String get svcGateActPublish;

  /// code gate_act_merge_pr (rust/term/src/gate/words.rs WHAT gh pr merge)
  ///
  /// In en, this message translates to:
  /// **'merge a PR'**
  String get svcGateActMergePr;

  /// code gate_act_release (rust/term/src/gate/words.rs WHAT gh release)
  ///
  /// In en, this message translates to:
  /// **'publish a release'**
  String get svcGateActRelease;

  /// code gate_act_move (rust/term/src/gate/words.rs WHAT mv)
  ///
  /// In en, this message translates to:
  /// **'move {from} to {to}'**
  String svcGateActMove(String from, String to);

  /// code gate_act_copy (rust/term/src/gate/words.rs WHAT cp)
  ///
  /// In en, this message translates to:
  /// **'copy {from} to {to}'**
  String svcGateActCopy(String from, String to);

  /// code gate_act_make (rust/term/src/gate/words.rs WHAT mkdir (objs from args a, b, n))
  ///
  /// In en, this message translates to:
  /// **'create {objs}'**
  String svcGateActMake(String objs);

  /// code gate_act_change (rust/term/src/gate/words.rs WHAT touch/tee/sed -i/mv/cp (objs from args a, b, n))
  ///
  /// In en, this message translates to:
  /// **'change {objs}'**
  String svcGateActChange(String objs);

  /// code gate_act_change_files (rust/term/src/gate/words.rs WHAT mv/cp/mkdir/touch/tee/sed -i)
  ///
  /// In en, this message translates to:
  /// **'change files'**
  String get svcGateActChangeFiles;

  /// code gate_act_open (rust/term/src/gate/words.rs WHAT claude/codex/opencode/agy/dsh-tui)
  ///
  /// In en, this message translates to:
  /// **'open {app}'**
  String svcGateActOpen(String app);

  /// code gate_act_send_to (rust/term/src/gate/words.rs what() curl)
  ///
  /// In en, this message translates to:
  /// **'send a request to {host}'**
  String svcGateActSendTo(String host);

  /// code gate_act_send (rust/term/src/gate/words.rs what() curl)
  ///
  /// In en, this message translates to:
  /// **'send a request'**
  String get svcGateActSend;

  /// code gate_act_visit (rust/term/src/gate/words.rs what() curl)
  ///
  /// In en, this message translates to:
  /// **'visit {host}'**
  String svcGateActVisit(String host);

  /// code gate_act_visit_any (rust/term/src/gate/words.rs what() curl)
  ///
  /// In en, this message translates to:
  /// **'visit a website'**
  String get svcGateActVisitAny;

  /// code gate_act_look (rust/term/src/gate/words.rs LOOK)
  ///
  /// In en, this message translates to:
  /// **'look at files and status'**
  String get svcGateActLook;

  /// code gate_act_unknown (rust/term/src/gate/words.rs UNKNOWN)
  ///
  /// In en, this message translates to:
  /// **'run a command rApp cannot read'**
  String get svcGateActUnknown;

  /// code gate_act_several (rust/term/src/gate/words.rs SEVERAL)
  ///
  /// In en, this message translates to:
  /// **'do several things'**
  String get svcGateActSeveral;

  /// code gate_act_asked (rust/term/src/gate/words.rs ASKED)
  ///
  /// In en, this message translates to:
  /// **'do something that always needs your answer'**
  String get svcGateActAsked;

  /// code gate_act_run (rust/term/src/gate/words.rs act_of(): a kind with no row)
  ///
  /// In en, this message translates to:
  /// **'run {kind}'**
  String svcGateActRun(String kind);

  /// code gate_half_gone (rust/term/src/gate/words.rs GONE)
  ///
  /// In en, this message translates to:
  /// **'What is deleted cannot be recovered'**
  String get svcGateHalfGone;

  /// code gate_half_money (rust/term/src/gate/words.rs never_half Money)
  ///
  /// In en, this message translates to:
  /// **'It costs money'**
  String get svcGateHalfMoney;

  /// code gate_half_publish (rust/term/src/gate/words.rs never_half Publish)
  ///
  /// In en, this message translates to:
  /// **'It goes out in your name'**
  String get svcGateHalfPublish;

  /// code gate_half_security (rust/term/src/gate/words.rs never_half Security)
  ///
  /// In en, this message translates to:
  /// **'It changes security settings'**
  String get svcGateHalfSecurity;

  /// code gate_half_push (rust/term/src/gate/words.rs danger() git push)
  ///
  /// In en, this message translates to:
  /// **'A push cannot be taken back'**
  String get svcGateHalfPush;

  /// code gate_half_publish_pkg (rust/term/src/gate/words.rs danger() npm/cargo publish)
  ///
  /// In en, this message translates to:
  /// **'Once published, it cannot be taken back'**
  String get svcGateHalfPublishPkg;

  /// code gate_half_merge (rust/term/src/gate/words.rs danger() gh pr merge)
  ///
  /// In en, this message translates to:
  /// **'Undoing a merge takes another change'**
  String get svcGateHalfMerge;

  /// code gate_half_release (rust/term/src/gate/words.rs danger() gh release)
  ///
  /// In en, this message translates to:
  /// **'Others can see a release right away'**
  String get svcGateHalfRelease;

  /// code gate_half_request (rust/term/src/gate/words.rs danger() curl)
  ///
  /// In en, this message translates to:
  /// **'A sent request cannot be taken back'**
  String get svcGateHalfRequest;

  /// code gate_half_read_first (rust/term/src/gate/words.rs READ_FIRST)
  ///
  /// In en, this message translates to:
  /// **'Read the command before you answer'**
  String get svcGateHalfReadFirst;

  /// code gate_head_app_use (rust/term/src/serve/commands/gated.rs ask(): a card with no title)
  ///
  /// In en, this message translates to:
  /// **'{who} wants to use an app elsewhere'**
  String svcGateHeadAppUse(String who);

  /// code gate_head_risk_off (rust/term/src/serve/commands/gated.rs risk_off_card())
  ///
  /// In en, this message translates to:
  /// **'Remove external risk: {name}'**
  String svcGateHeadRiskOff(String name);

  /// code gate_head_adopt (rust/term/src/serve/commands/gated.rs adopt_card())
  ///
  /// In en, this message translates to:
  /// **'Hand to Host: {name}'**
  String svcGateHeadAdopt(String name);

  /// code gate_ask_send (rust/service/src/app_cmd.rs nod(): the ask card title)
  ///
  /// In en, this message translates to:
  /// **'{who} wants to send a message to {app} on {device} (conversation “{chat}”)'**
  String svcGateAskSend(String who, String device, String app, String chat);

  /// code gate_ask_send_host (rust/service/src/app_cmd.rs nod(): the ask card title, the Host asks)
  ///
  /// In en, this message translates to:
  /// **'Host wants to send a message to {app} on {device} (conversation “{chat}”)'**
  String svcGateAskSendHost(String device, String app, String chat);

  /// code gate_ask_send_some (rust/service/src/app_cmd.rs nod() SOME_TERM: a terminal whose name could not be had)
  ///
  /// In en, this message translates to:
  /// **'A terminal wants to send a message to {app} on {device} (conversation “{chat}”)'**
  String svcGateAskSendSome(String device, String app, String chat);

  /// code gate_text_risk_off (rust/term/src/serve/commands/gated.rs risk_off_card() ask.text)
  ///
  /// In en, this message translates to:
  /// **'{who} wants to remove the external risk mark from “{name}”'**
  String svcGateTextRiskOff(String who, String name);

  /// code gate_text_risk_off_some (rust/term/src/serve/commands/gated.rs risk_off_card() ask.text, no rApp terminal asks)
  ///
  /// In en, this message translates to:
  /// **'A program outside rApp terminals wants to remove the external risk mark from “{name}”'**
  String svcGateTextRiskOffSome(String name);

  /// code gate_text_adopt_host (rust/term/src/serve/commands/gated.rs adopt_card() ask.text, the Host asks)
  ///
  /// In en, this message translates to:
  /// **'Host wants to take over “{name}”'**
  String svcGateTextAdoptHost(String name);

  /// code gate_text_adopt (rust/term/src/serve/commands/gated.rs adopt_card() ask.text)
  ///
  /// In en, this message translates to:
  /// **'{who} wants to hand “{name}” to Host'**
  String svcGateTextAdopt(String who, String name);

  /// code gate_text_adopt_some (rust/term/src/serve/commands/gated.rs adopt_card() ask.text, no rApp terminal asks)
  ///
  /// In en, this message translates to:
  /// **'A program outside rApp terminals wants to hand “{name}” to Host'**
  String svcGateTextAdoptSome(String name);

  /// code gate_by_no_term (rust/term/src/serve/gate.rs NO_TERM (card.by))
  ///
  /// In en, this message translates to:
  /// **'A program outside rApp terminals'**
  String get svcGateByNoTerm;

  /// code gate_by_restart (rust/term/src/serve/gate.rs RESTARTER (card.by))
  ///
  /// In en, this message translates to:
  /// **'Automatic reopen'**
  String get svcGateByRestart;

  /// code gate_note_restart (rust/term/src/serve/gate.rs RESTART_NOTE (card.note))
  ///
  /// In en, this message translates to:
  /// **'A terminal kept open was reopened and wants to run its command again'**
  String get svcGateNoteRestart;

  /// code gate_note_restart_adopted (rust/term/src/serve/gate.rs RESTART_NOTE_ADOPTED (card.note))
  ///
  /// In en, this message translates to:
  /// **'A terminal handed to Host was reopened and wants to run its command again'**
  String get svcGateNoteRestartAdopted;

  /// code gate_allow_use (rust/term/src/serve/gate.rs ALLOW_USE (card.allow))
  ///
  /// In en, this message translates to:
  /// **'Allow use'**
  String get svcGateAllowUse;

  /// code gate_allow_send (rust/term/src/serve/gate.rs ALLOW_SEND (card.allow))
  ///
  /// In en, this message translates to:
  /// **'Allow sending'**
  String get svcGateAllowSend;

  /// code gate_allow_off (rust/term/src/serve/risk.rs ALLOW_OFF (card.allow))
  ///
  /// In en, this message translates to:
  /// **'Allow removal'**
  String get svcGateAllowOff;

  /// code gate_allow_on (rust/term/src/serve/adopt.rs ALLOW_ON (card.allow))
  ///
  /// In en, this message translates to:
  /// **'Allow handing over'**
  String get svcGateAllowOn;

  /// code gate_never_delete (rust/term/src/gate/never.rs Never::label Delete (card.never_label))
  ///
  /// In en, this message translates to:
  /// **'Changes that cannot be undone'**
  String get svcGateNeverDelete;

  /// code gate_never_money (rust/term/src/gate/never.rs Never::label Money)
  ///
  /// In en, this message translates to:
  /// **'Spending money'**
  String get svcGateNeverMoney;

  /// code gate_never_publish (rust/term/src/gate/never.rs Never::label Publish)
  ///
  /// In en, this message translates to:
  /// **'Acting in your name'**
  String get svcGateNeverPublish;

  /// code gate_never_security (rust/term/src/gate/never.rs Never::label Security)
  ///
  /// In en, this message translates to:
  /// **'Changing security settings'**
  String get svcGateNeverSecurity;

  /// code adopt_host (rust/term/src/serve/commands/adopt.rs not_to_adopt() why host (msg))
  ///
  /// In en, this message translates to:
  /// **'This is Host itself'**
  String get svcAdoptHost;

  /// code adopt_crew (rust/term/src/serve/commands/adopt.rs not_to_adopt() why crew)
  ///
  /// In en, this message translates to:
  /// **'Host already looks after it'**
  String get svcAdoptCrew;

  /// code adopt_risk (rust/term/src/serve/commands/adopt.rs not_to_adopt() why risk)
  ///
  /// In en, this message translates to:
  /// **'A terminal marked external risk cannot be handed to Host'**
  String get svcAdoptRisk;

  /// code adopt_far (rust/term/src/serve/commands/adopt.rs not_to_adopt() why far)
  ///
  /// In en, this message translates to:
  /// **'It was opened from another computer'**
  String get svcAdoptFar;

  /// code adopt_old (rust/term/src/serve/commands/adopt.rs not_to_adopt() why old)
  ///
  /// In en, this message translates to:
  /// **'This terminal is too old to come back after a restart'**
  String get svcAdoptOld;

  /// code lock_no_id (rust/hub/src/lock.rs NO_ID)
  ///
  /// In en, this message translates to:
  /// **'This device has no device ID yet.'**
  String get svcLockNoId;

  /// code lock_stays_public (rust/hub/src/lock.rs STAYS_PUBLIC)
  ///
  /// In en, this message translates to:
  /// **'This computer is set as not yours. Set a password first, then change that in Settings.'**
  String get svcLockStaysPublic;

  /// code lock_already_set (rust/hub/src/lock.rs ALREADY_SET)
  ///
  /// In en, this message translates to:
  /// **'The app lock is already set up.'**
  String get svcLockAlreadySet;

  /// code lock_pin_length (rust/applock/src/rules.rs PIN_LENGTH)
  ///
  /// In en, this message translates to:
  /// **'The password must be 4 to 20 characters.'**
  String get svcLockPinLength;

  /// code lock_needs_pin (rust/applock/src/rules.rs NEEDS_PIN)
  ///
  /// In en, this message translates to:
  /// **'A password is needed.'**
  String get svcLockNeedsPin;

  /// code lock_short_pin (rust/applock/src/pin.rs SHORT_PIN (warn))
  ///
  /// In en, this message translates to:
  /// **'A password this short is easy to guess.'**
  String get svcLockShortPin;

  /// code wipe_no_marker (rust/applock/src/wipe.rs no_marker)
  ///
  /// In en, this message translates to:
  /// **'Could not note that the erase started. If it is interrupted, it cannot pick up again: {error}'**
  String svcWipeNoMarker(String error);

  /// code wipe_not_deleted (rust/applock/src/wipe.rs not_deleted)
  ///
  /// In en, this message translates to:
  /// **'Could not delete {path}: {error}'**
  String svcWipeNotDeleted(String path, String error);

  /// code wipe_marker_unreadable (rust/applock/src/wipe.rs resume_said)
  ///
  /// In en, this message translates to:
  /// **'Cannot read the erase record {path}: {error}'**
  String svcWipeMarkerUnreadable(String path, String error);

  /// code wipe_marker_broken (rust/applock/src/wipe.rs resume_said)
  ///
  /// In en, this message translates to:
  /// **'The erase record {path} is damaged, so the erase cannot go on.'**
  String svcWipeMarkerBroken(String path);

  /// code ai_both_no_quota (rust/service/src/ai_usage/mod.rs missing_why): both at once
  ///
  /// In en, this message translates to:
  /// **'Claude and agy quota not linked'**
  String get svcAiBothNoQuota;

  /// code maze_awake_load (rust/service/src/host/maze/decide.rs awake_why)：接在「现在醒着：」后面
  ///
  /// In en, this message translates to:
  /// **'Headroom is only {n}'**
  String svcMazeAwakeLoad(int n);

  /// code maze_awake_sub (awake_why)
  ///
  /// In en, this message translates to:
  /// **'Only {pct}% of the plan is left'**
  String svcMazeAwakeSub(int pct);

  /// code maze_awake_quota (awake_why)
  ///
  /// In en, this message translates to:
  /// **'Today’s quota is used up'**
  String get svcMazeAwakeQuota;

  /// code maze_awake_terms (awake_why)
  ///
  /// In en, this message translates to:
  /// **'{n, plural, =1{1 terminal is working} other{{n} terminals are working}}'**
  String svcMazeAwakeTerms(int n);

  /// code maze_awake_center (rust/service/src/host/settings.rs host_get maze)
  ///
  /// In en, this message translates to:
  /// **'Can’t reach the center service'**
  String get svcMazeAwakeCenter;

  /// code comp_docs_kept_full (rust/service/src/docs/component.rs)
  ///
  /// In en, this message translates to:
  /// **'Old versions fill 500 MB. New edits wait.'**
  String get svcCompDocsKeptFull;
}

class _ServiceL10nDelegate extends LocalizationsDelegate<ServiceL10n> {
  const _ServiceL10nDelegate();

  @override
  Future<ServiceL10n> load(Locale locale) {
    return SynchronousFuture<ServiceL10n>(lookupServiceL10n(locale));
  }

  @override
  bool isSupported(Locale locale) => <String>['en', 'ja', 'zh'].contains(locale.languageCode);

  @override
  bool shouldReload(_ServiceL10nDelegate old) => false;
}

ServiceL10n lookupServiceL10n(Locale locale) {


  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en': return ServiceL10nEn();
    case 'ja': return ServiceL10nJa();
    case 'zh': return ServiceL10nZh();
  }

  throw FlutterError(
    'ServiceL10n.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.'
  );
}
