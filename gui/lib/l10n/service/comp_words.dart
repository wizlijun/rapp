// Component reasons and fixes (`reason_codes`, `fix_codes`), Host notices and `host_act` / `host_cron` failures, in the
// app's language (i18n spec §2.3).
import '../language.dart';
import 'service_args.dart';
import 'service_l10n.dart';
import 'service_words.dart';

/// [code] filled with [args] in [w]'s language; null for a code this area does not have.
String? compWord(ServiceL10n w, String code, Map<String, Object?> args) => switch (code) {
  'comp_bad_config' => w.svcCompBadConfig,
  // A component's name and sentence (`name_code` / `desc_code`: comp_name_<id>, comp_desc_<id>).
  'comp_name_load' => w.svcCompNameLoad,
  'comp_name_ai_usage' => w.svcCompNameAiUsage,
  'comp_name_host' => w.svcCompNameHost,
  'comp_desc_load' => w.svcCompDescLoad,
  'comp_desc_ai_usage' => w.svcCompDescAiUsage,
  'comp_desc_host' => w.svcCompDescHost,
  'comp_name_docs' => w.svcCompNameDocs,
  'comp_desc_docs' => w.svcCompDescDocs,
  'comp_docs_full' => w.svcCompDocsFull,
  'comp_docs_unwritable' => w.svcCompDocsUnwritable,
  'comp_docs_kept_full' => w.svcCompDocsKeptFull,
  'comp_host_bad_config' => w.svcCompHostBadConfig,
  'comp_no_rules' => w.svcCompNoRules,
  'comp_fix_no_rules' => w.svcCompFixNoRules,
  'comp_patrol_failed' => w.svcCompPatrolFailed,
  'comp_patrol_slow' => w.svcCompPatrolSlow,
  'comp_cron_failed' => w.svcCompCronFailed,
  'comp_unknown_perms' => w.svcCompUnknownPerms(argText(args, 'prog')),
  'comp_allow_all' => w.svcCompAllowAll,
  'comp_fix_drop_flag' => w.svcCompFixDropFlag(argText(args, 'flag')),
  'comp_fix_claude_bypass' => w.svcCompFixClaudeBypass(argText(args, 'file')),
  'comp_claude_no_sandbox' => w.svcCompClaudeNoSandbox,
  'comp_fix_claude_sandbox' => w.svcCompFixClaudeSandbox(argText(args, 'file')),
  'comp_fix_claude_sandbox_off' => w.svcCompFixClaudeSandboxOff(argText(args, 'file')),
  'comp_fix_claude_sandbox_inline' => w.svcCompFixClaudeSandboxInline,
  'comp_claude_no_sandbox_tools' => w.svcCompClaudeNoSandboxTools(argText(args, 'tools')),
  'comp_fix_install_sandbox_tools' => w.svcCompFixInstallSandboxTools(argText(args, 'cmd')),
  'comp_fix_codex_full' => w.svcCompFixCodexFull(argText(args, 'file')),
  'comp_fix_dsh_full' => w.svcCompFixDshFull(argText(args, 'file')),
  'comp_fix_agy_unreadable' => w.svcCompFixAgyUnreadable(argText(args, 'file')),
  'comp_fix_agy_always' => w.svcCompFixAgyAlways(argText(args, 'file')),
  'comp_fix_agy_inline' => w.svcCompFixAgyInline,
  'comp_osascript' => w.svcCompOsascript,
  'comp_fix_osascript' => w.svcCompFixOsascript,
  'comp_codex_default' => w.svcCompCodexDefault(argText(args, 'model')),
  'comp_fix_codex_default' => w.svcCompFixCodexDefault(argText(args, 'example')),
  'comp_login_again' => w.svcCompLoginAgain(argText(args, 'tool')),
  'comp_login_page' => w.svcCompLoginPage(argText(args, 'tool')),
  'comp_fix_login_page' => w.svcCompFixLoginPage,
  'comp_fix_login_run' => w.svcCompFixLoginRun(argText(args, 'cmd')),
  'comp_fix_login_run_or' => w.svcCompFixLoginRunOr(argText(args, 'cmd'), argText(args, 'or')),
  'comp_fix_login_inside' => w.svcCompFixLoginInside(argText(args, 'prog'), argText(args, 'cmd')),
  'comp_no_dir' => w.svcCompNoDir,
  'comp_no_desktop' => w.svcCompNoDesktop,
  'comp_asking' => w.svcCompAsking,
  'comp_not_on_screen' => w.svcCompNotOnScreen,
  'comp_dialog' => w.svcCompDialog,
  'comp_denied' => w.svcCompDenied,
  'comp_unclear' => w.svcCompUnclear,
  'comp_other_program' => w.svcCompOtherProgram,
  'comp_same_name' => w.svcCompSameName,
  'comp_other_host' => w.svcCompOtherHost,
  'comp_line_not_empty' => w.svcCompLineNotEmpty,
  'comp_old_terminal' => w.svcCompOldTerminal,
  'comp_starts_failed' => w.svcCompStartsFailed,
  'comp_no_status' => w.svcCompNoStatus,
  'comp_unsent_input' => w.svcCompUnsentInput,
  'comp_term_off' => w.svcCompTermOff,
  'comp_open_failed_min' => w.svcCompOpenFailedMin(argInt(args, 'n')),
  'comp_open_failed_sec' => w.svcCompOpenFailedSec(argInt(args, 'n')),
  'comp_cron_ignored' => w.svcCompCronIgnored(argInt(args, 'n')),
  'hact_no_answer' => w.svcHactNoAnswer,
  'hact_run_ended' => w.svcHactRunEnded,
  'hact_unknown_act' => w.svcHactUnknownAct,
  'hact_new_convo' => w.svcHactNewConvo,
  'hact_round_busy' => w.svcHactRoundBusy,
  'hact_no_term' => w.svcHactNoTerm,
  'hact_not_back' => w.svcHactNotBack,
  'hact_end_failed' => w.svcHactEndFailed,
  'cron_changed' => w.svcCronChanged,
  'cron_no_rev' => w.svcCronNoRev,
  'cron_no_id' => w.svcCronNoId,
  'cron_bad_id' => w.svcCronBadId(argText(args, 'id')),
  'cron_bad_list' => w.svcCronBadList(argText(args, 'err')),
  'cron_no_data_dir' => w.svcCronNoDataDir,
  'cron_no_job' => w.svcCronNoJob(argText(args, 'id')),
  'cron_job_stopped' => w.svcCronJobStopped,
  'cron_busy' => w.svcCronBusy,
  'cron_bad_act' => w.svcCronBadAct,
  'notice_relogin' => w.svcNoticeRelogin(argText(args, 'why'), argText(args, 'how')),
  'notice_relogin_on' => w.svcNoticeReloginOn(argText(args, 'device'), argText(args, 'why'), argText(args, 'how')),
  'notice_share_ask' => w.svcNoticeShareAsk(argText(args, 'name'), argText(args, 'rules')),
  'notice_cron_stopped' => w.svcNoticeCronStopped(argText(args, 'name')),
  'notice_not_started' => w.svcNoticeNotStarted(argText(args, 'name'), argText(args, 'why')),
  'host_stuck_turn' => argText(args, 'cause').isEmpty
      ? w.svcHostStuckTurnBare(argText(args, 'name'), argInt(args, 'mins'))
      : w.svcHostStuckTurn(argText(args, 'name'), argInt(args, 'mins'), argText(args, 'cause')),
  _ => null,
};

/// A reason ([sayCodes], `reason_codes` …) and its way out ([fixCodes], none: there is none) as one text, as the
/// service joins them (「say（fix）」); null when the app cannot say all of it.
String? compWhyOf(ServiceL10n w, Object? sayCodes, Object? fixCodes) {
  final say = serviceWordsOf(w, sayCodes);
  if (say == null) return null;
  if (fixCodes == null) return say;
  final fix = serviceWordsOf(w, fixCodes);
  return fix == null ? null : w.svcCompWhyFix(say, fix);
}

/// [compWhyOf] in the language the app shows now.
String? compWhyNow(Object? sayCodes, Object? fixCodes) =>
    compWhyOf(lookupServiceL10n(currentLanguage.locale), sayCodes, fixCodes);

/// A notice's `text` (a center service row, or a `host_act` reply's `error`) from its codes in [w]'s language: `text_code`
/// and `text_args`, with `why` and `how` filled in from `text_why_codes` / `text_fix_codes` when it has them; null
/// when it has no code, or one this app cannot say all of (show `text` then).
String? compNoticeOf(ServiceL10n w, Map row) {
  final code = row['text_code'];
  if (code is! String || code.isEmpty) return null;
  final args = {...argsOf(row['text_args'])};
  final whyCodes = row['text_why_codes'];
  if (whyCodes != null) {
    final say = serviceWordsOf(w, whyCodes);
    if (say == null) return null;
    final fixCodes = row['text_fix_codes'];
    final fix = fixCodes == null ? null : serviceWordsOf(w, fixCodes);
    if (fixCodes != null && fix == null) return null;
    // The sign-in notice says the way out apart (`how`); the others say it after the reason.
    if (code == 'notice_relogin' || code == 'notice_relogin_on') {
      args['why'] = say;
      args['how'] = fix ?? '';
    } else {
      args['why'] = fix == null ? say : w.svcCompWhyFix(say, fix);
    }
  }
  return serviceWord(w, code, args);
}

/// [compNoticeOf] in the language the app shows now.
String? compNoticeNow(Map row) => compNoticeOf(lookupServiceL10n(currentLanguage.locale), row);

/// A failure reply's words (`host_act`: `error_codes` and `fix_codes`; else `code` and `args`) in [w]'s language; null
/// when it has no code, or one this app cannot say all of (show `error` then).
String? compFailureOf(ServiceL10n w, Map reply) {
  final codes = reply['error_codes'];
  if (codes != null) return compWhyOf(w, codes, reply['fix_codes']);
  final code = reply['code'];
  return serviceWord(w, code is String ? code : null, argsOf(reply['args']));
}

/// [compFailureOf] in the language the app shows now.
String? compFailureNow(Map reply) => compFailureOf(lookupServiceL10n(currentLanguage.locale), reply);


