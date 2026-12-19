// Confirmation cards: the headline, body, asker, buttons and adopt refusals, in the app's language (i18n spec §2.3).
//
// What the service sends on a card (`card` of a row, beside its Chinese, which stays):
// - `head`: the question's text (`ps.msg`) as `{code, args}`, or a headline's parts (`code` `gate_head`): say it with
//   [gateHeadline].
// - `text_code` / `text_args`: `ps.ask.text`, where the service wrote it (taking off 外部风险, handing to Host).
// - `by_code`: `by`, where no terminal asks; `note_code`: `note`, where the service wrote it.
// - `allow_code`: `allow` (the allow button); `never_label_code`: `never_label`.
// A refused 交给 Host (`event` `error` of the hub) has `code` `adopt_<why>`.
import 'service_args.dart';
import 'service_l10n.dart';

/// [code] filled with [args] in [w]'s language; null for a code this area does not have. An act with objects takes them
/// as `a`, `b` (the first two) and `n` (how many).
String? gateWord(ServiceL10n w, String code, Map<String, Object?> args) {
  String a(String k) => argText(args, k);
  String objs() => _objects(w, args);
  return switch (code) {
    'gate_says' => w.svcGateSays(a('who'), a('act')),
    'gate_says_in' => w.svcGateSaysIn(a('who'), a('project'), a('act')),
    'gate_says_why' => w.svcGateSaysWhy(a('says'), a('why')),
    'gate_who_host' => w.svcGateWhoHost,
    'gate_half_join' => w.svcGateHalfJoin,
    'gate_objs_two' => w.svcGateObjsTwo(a('a'), a('b')),
    'gate_objs_many' => w.svcGateObjsMany(a('a'), a('b'), a('n')),
    'gate_act_delete' => w.svcGateActDelete(objs()),
    'gate_act_delete_files' => w.svcGateActDeleteFiles,
    'gate_act_delete_folders' => w.svcGateActDeleteFolders,
    'gate_act_push_to' => w.svcGateActPushTo(a('to')),
    'gate_act_push' => w.svcGateActPush,
    'gate_act_commit' => w.svcGateActCommit,
    'gate_act_clean' => w.svcGateActClean,
    'gate_act_reset' => w.svcGateActReset,
    'gate_act_install' => w.svcGateActInstall,
    'gate_act_publish' => w.svcGateActPublish,
    'gate_act_merge_pr' => w.svcGateActMergePr,
    'gate_act_release' => w.svcGateActRelease,
    'gate_act_move' => w.svcGateActMove(a('from'), a('to')),
    'gate_act_copy' => w.svcGateActCopy(a('from'), a('to')),
    'gate_act_make' => w.svcGateActMake(objs()),
    'gate_act_change' => w.svcGateActChange(objs()),
    'gate_act_change_files' => w.svcGateActChangeFiles,
    'gate_act_open' => w.svcGateActOpen(a('app')),
    'gate_act_send_to' => w.svcGateActSendTo(a('host')),
    'gate_act_send' => w.svcGateActSend,
    'gate_act_visit' => w.svcGateActVisit(a('host')),
    'gate_act_visit_any' => w.svcGateActVisitAny,
    'gate_act_look' => w.svcGateActLook,
    'gate_act_unknown' => w.svcGateActUnknown,
    'gate_act_several' => w.svcGateActSeveral,
    'gate_act_asked' => w.svcGateActAsked,
    'gate_act_run' => w.svcGateActRun(a('kind')),
    'gate_half_gone' => w.svcGateHalfGone,
    'gate_half_money' => w.svcGateHalfMoney,
    'gate_half_publish' => w.svcGateHalfPublish,
    'gate_half_security' => w.svcGateHalfSecurity,
    'gate_half_push' => w.svcGateHalfPush,
    'gate_half_publish_pkg' => w.svcGateHalfPublishPkg,
    'gate_half_merge' => w.svcGateHalfMerge,
    'gate_half_release' => w.svcGateHalfRelease,
    'gate_half_request' => w.svcGateHalfRequest,
    'gate_half_read_first' => w.svcGateHalfReadFirst,
    'gate_head_app_use' => w.svcGateHeadAppUse(a('who')),
    'gate_head_risk_off' => w.svcGateHeadRiskOff(a('name')),
    'gate_head_adopt' => w.svcGateHeadAdopt(a('name')),
    'gate_ask_send' => w.svcGateAskSend(a('who'), a('device'), a('app'), a('chat')),
    'gate_ask_send_host' => w.svcGateAskSendHost(a('device'), a('app'), a('chat')),
    'gate_ask_send_some' => w.svcGateAskSendSome(a('device'), a('app'), a('chat')),
    'gate_text_risk_off' => w.svcGateTextRiskOff(a('who'), a('name')),
    'gate_text_risk_off_some' => w.svcGateTextRiskOffSome(a('name')),
    'gate_text_adopt_host' => w.svcGateTextAdoptHost(a('name')),
    'gate_text_adopt' => w.svcGateTextAdopt(a('who'), a('name')),
    'gate_text_adopt_some' => w.svcGateTextAdoptSome(a('name')),
    'gate_by_no_term' => w.svcGateByNoTerm,
    'gate_by_restart' => w.svcGateByRestart,
    'gate_note_restart' => w.svcGateNoteRestart,
    'gate_note_restart_adopted' => w.svcGateNoteRestartAdopted,
    'gate_allow_use' => w.svcGateAllowUse,
    'gate_allow_send' => w.svcGateAllowSend,
    'gate_allow_off' => w.svcGateAllowOff,
    'gate_allow_on' => w.svcGateAllowOn,
    'gate_never_delete' => w.svcGateNeverDelete,
    'gate_never_money' => w.svcGateNeverMoney,
    'gate_never_publish' => w.svcGateNeverPublish,
    'gate_never_security' => w.svcGateNeverSecurity,
    'adopt_host' => w.svcAdoptHost,
    'adopt_crew' => w.svcAdoptCrew,
    'adopt_risk' => w.svcAdoptRisk,
    'adopt_far' => w.svcAdoptFar,
    'adopt_old' => w.svcAdoptOld,
    _ => null,
  };
}

/// `a`, `a and b`, or `a, b and others, n in all` of [args], as the service's `gate::words::objects` says them.
String _objects(ServiceL10n w, Map<String, Object?> args) {
  final n = argInt(args, 'n');
  if (n > 2) return w.svcGateObjsMany(argText(args, 'a'), argText(args, 'b'), '$n');
  if (n == 2) return w.svcGateObjsTwo(argText(args, 'a'), argText(args, 'b'));
  return argText(args, 'a');
}

/// A card's words [code] with [args] (`card.by_code`, `card.text_code` + `card.text_args` …) in [w]'s language; null when
/// there is none or this app does not know it: then show the service's Chinese.
String? gateCardWord(ServiceL10n w, Object? code, [Object? args]) =>
    code is String && code.isNotEmpty ? gateWord(w, code, argsOf(args)) : null;

/// The most characters a headline has in [w]'s language: the service's 48 for Chinese and Japanese; English words are
/// longer.
int gateHeadlineMax(ServiceL10n w) => w.localeName.startsWith('en') ? 96 : 48;

/// `card.head` in [w]'s language: a `{code, args}` as [gateWord] says it, or the parts of a headline (`gate_head`) put
/// together and fitted to [max] characters ([gateHeadlineMax] when not given) the way the service fits its Chinese: the
/// objects go first, then the project, then the act; the halves (why it cannot be taken back) always stay; a long name is
/// cut last. Null when it is not there or has a part this app does not know: then show `ps.msg`.
String? gateHeadline(ServiceL10n w, Object? head, {int? max}) {
  if (head is! Map) return null;
  final code = head['code'];
  if (code is! String) return null;
  if (code != 'gate_head') return gateWord(w, code, argsOf(head['args']));
  final act = _part(w, head['act']), bare = _part(w, head['bare']);
  final halves = head['halves'];
  if (act == null || bare == null || halves is! List) return null;
  final said = <String>[];
  for (final h in halves) {
    final s = _part(w, h);
    if (s == null) return null;
    said.add(s);
  }
  final half = said.join(w.svcGateHalfJoin);
  final who = head['host'] == true ? w.svcGateWhoHost : '${head['who'] ?? ''}';
  final p = head['project'];
  final project = p is String && p.isNotEmpty ? p : null;
  String build(String who, String? proj, String act) {
    final s = proj == null ? w.svcGateSays(who, act) : w.svcGateSaysIn(who, proj, act);
    return half.isEmpty ? s : w.svcGateSaysWhy(s, half);
  }

  int len(String s) => s.runes.length;
  final limit = max ?? gateHeadlineMax(w);
  final many = head['many'] == true;
  final several = w.svcGateActSeveral;
  final tries = <(String?, String)>[(project, act), (project, bare), (null, act), (null, bare), if (many) (null, several)];
  for (final (proj, a) in tries) {
    final s = build(who, proj, a);
    if (len(s) <= limit) return s;
  }
  final short = many && len(several) < len(bare) ? several : bare;
  final rest = len(build('', null, short));
  // The halves alone are past the limit: the name is cut for nothing then, and stays.
  if (rest + 1 >= limit) return build(who, null, short);
  return build('${String.fromCharCodes(who.runes.take(limit - rest - 1))}…', null, short);
}

/// A part `{code, args}` of a headline in [w]'s language.
String? _part(ServiceL10n w, Object? p) {
  if (p is! Map) return null;
  final code = p['code'];
  return code is String ? gateWord(w, code, argsOf(p['args'])) : null;
}
