/// The phone home page's list of things, as a pure function of what the app already knows (V1b, N3, I1, C17).
///
/// Where each kind comes from:
/// - waiting / session dropped / device offline / resource warning: only from [needs]. `MainState.needs` already
///   merges the two sources (this machine computes what it can; the center service only fills devices this machine has
///   no terminal list for), so the phone does not merge them a second time.
/// - error / done-unseen: one rule for both sources. A device in [lists] uses its [TermRow]: `ps.state` is `error` or
///   `done`, and `unread`. A device not in [lists] counts only when [fromService]; then [serviceSessions] rows count:
///   `state` is `error` / `done` and `seen` is missing or older than `at`.
/// - message: only when [fromService]; `emit` rows of [serviceRows] with `level` ask / info / done, not `handled`,
///   and not followed by a `clear` with the same `key`.
/// - [lists] covers terminals only, so a device in [lists] still gets its app sessions from [needs] alone; service
///   app-session rows of such a device are dropped on purpose.
/// - One terminal, one item (C17): a terminal that is waiting never also shows its error / done.
///
/// Ids are stable while the state changes (C17): `term\n<device>\n<term>`, `app\n<record key>`,
/// `session\n<record key>`, `device\n<device>`, `resource\n<device>\n<item>`, `msg\n<eid>`.
///
/// "Got it" ([gotIt]) is remembered by the phone for this run only, because without a center service the
/// terminal's own unread can only be cleared by looking at it. An entry is `'<item id>\n<seq>'`, where seq is the
/// program status `seq` (a terminal's `ps.seq`, a service session row's `seq`) or, for device offline and resource,
/// the need's `seq`. Message, dropped session and app have none and use their id alone. A new seq brings the item back.
/// The UI stores `HomeItem.gotItKey`. `recentDone` holds only the unseen done items that are shown.
///
/// Who opened a terminal (rapp term spec §7) comes from its [TermRow] alone: what only the center service knows does
/// not say. [HomeModel.items] and [HomeModel.recentDone] keep their order and have the words; [HomeModel.working] goes
/// under the one that did.
library;

import 'dart:math' as math;

import '../hub_client.dart';
import '../l10n/phone/phone_l10n.dart';
import '../l10n/service/comp_words.dart';
import '../l10n/phone/phone_now.dart';
import '../model_tier.dart' show AiRun, aiRunOfRow;
import '../term/term_id.dart';
import '../ui/crew.dart';
import '../ui/lamp.dart';
import '../ui/main_state.dart';
import '../ui/term_tree.dart';
import 'plain_line.dart';

enum HomeKind { waiting, error, done, disconnected, device, resource, message }

/// Who wrote the review points: the agent itself (`plan:`) or a rule hook (`plan-rule:`).
enum PointsBy { agent, rule }

const planKeyPrefix = 'plan:';
const planRuleKeyPrefix = 'plan-rule:';

/// The first 3 non-empty lines of [text], without list markers (`- `, `* `, `1.`, `1)`).
List<String> pointLines(String text) {
  final out = <String>[];
  for (final raw in text.split('\n')) {
    final l = raw.trim().replaceFirst(RegExp(r'^(?:[-*]\s+|\d+[.)]\s+)'), '').trim();
    if (l.isEmpty) continue;
    out.add(l);
    if (out.length == 3) break;
  }
  return out;
}

enum HomeButton { goLook, reconnect, gotIt, enterPassword }

/// What a card says when the program gave no message, in Chinese: the model says [PhoneL10n.homeGoLook] in the
/// language shown. Kept for the tests that use it as a sample line (a const default); nothing on screen reads it.
const goLookLine = '它没说要做什么。点上面的字进去看。';

/// The device and the session of a terminal's card, row or done row by its id; null for the other things.
({String device, String term})? termAtOf(String id) {
  final p = id.split('\n');
  return p.length == 3 && p[0] == 'term' ? (device: p[1], term: p[2]) : null;
}

/// An agent's own words as a line: cleaned, with the original kept when it differs. A card of rapp (`app == 'rapp'`)
/// is not an agent's talk: its words stay as they are.
({String line, String? raw}) _said(String? app, String msg) {
  if (app == 'rapp') return (line: msg, raw: null);
  final line = cleanAgentLine(msg);
  return (line: line, raw: plainRaw(msg, line));
}

class HomeItem {
  const HomeItem({
    required this.kind,
    required this.id,
    required this.lamp,
    required this.what,
    required this.program,
    required this.device,
    required this.line,
    required this.since,
    required this.button,
    this.term = '',
    this.by,
    this.sessionKey,
    this.need,
    this.eid,
    this.seq,
    this.points,
    this.pointsBy,
    this.pointsEid,
    this.files = 0,
    this.hostAgent = false,
    this.raw,
    this.ai,
  });

  final HomeKind kind;

  /// One per thing; does not change when its state changes.
  final String id;
  final Lamp lamp;

  /// Which kind of thing: 在等确认 / 在问你 / 出错了 / 做完了 / 断开了 / 离线 / 资源 / 消息.
  final String what;
  final String program, device, line;

  /// What the program said, when [line] is a cleaned-up version of it; null when they are the same ([cleanAgentLine]).
  final String? raw;

  /// Which terminal: its name; empty for other things, or when the name only says the program ([termWord]).
  final String term;

  /// Who opened the terminal, in words ([byWord]); null when a person did, or it is not known.
  final String? by;

  /// Unix seconds, for ordering: smaller first, but the newest message first. A message shows it as its time.
  final int since;

  /// The MainState entry key to open; null when it cannot be opened.
  final String? sessionKey;
  final NeedItem? need;
  final HomeButton button;

  /// The queue row of a message, for 「知道了」.
  final String? eid;

  /// The status seq in the [HomeModel] `gotIt` key; null when the item has none.
  final int? seq;

  /// Up to 3 plan review points on a waiting card (CC's approve plan); null when there are none.
  final List<String>? points;
  final PointsBy? pointsBy;

  /// The emit row the points came from.
  final String? pointsEid;

  /// How many files the session handed over; 0 for none, and for what is no terminal.
  final int files;

  /// Whether it is the device's Host Agent terminal ([TermRow.hostAgent]).
  final bool hostAgent;

  /// The AI CLI in front of a terminal and the model it is on ([TermRow.ai]); null for anything else.
  final AiRun? ai;

  /// The device and the session of a terminal's card; null for the other things.
  ({String device, String term})? get termAt => termAtOf(id);

  /// What 「知道了」 stores.
  String get gotItKey => seq == null ? id : '$id\n$seq';
}

class WorkRow {
  const WorkRow(this.id, this.program, this.device, this.since,
      {this.term = '', this.progress, this.sessionKey, this.by, this.depth = 0, this.hostAgent = false, this.ai});
  final String id, program, device, term;
  final int since;
  final double? progress;
  final String? sessionKey;

  /// How many levels in the row is, right under the terminal that opened its own; and who did, in words, where it is
  /// not under that one.
  final int depth;
  final String? by;

  /// [HomeItem.hostAgent].
  final bool hostAgent;

  /// [HomeItem.ai].
  final AiRun? ai;
}

class DoneRow {
  const DoneRow(this.id, this.program, this.device, this.line, this.at,
      {this.term = '', this.by, this.sessionKey, this.hostAgent = false, this.ai});
  final String id, program, device, line, term;
  final int at;
  final String? sessionKey;

  /// [HomeItem.by].
  final String? by;

  /// [HomeItem.hostAgent].
  final bool hostAgent;

  /// [HomeItem.ai].
  final AiRun? ai;
}

class HomeModel {
  const HomeModel(this.items, this.waiting, this.working, this.doneUnseen, this.recentDone, {this.crew = const {}});
  final List<HomeItem> items;
  final int waiting;
  final List<WorkRow> working;

  /// By device: the working terminals its Host opened (straight or through others), right under its card at the top
  /// of the page, one level in (card-groups spec); they are not in [working]. Only for a Host with its card.
  final Map<String, List<WorkRow>> crew;
  final int doneUnseen;
  final List<DoneRow> recentDone;
}

typedef _Row = Map<String, Object?>;

/// A [WorkRow] before its place in the list is known. `key` is as [TermBy.key].
typedef _Working = ({String dev, String key, TermBy? by, int since, WorkRow Function(int depth, String? by) row});

int _int(Object? v) => v is num ? v.toInt() : 0;
String? _s(Object? v) => v is String && v.isNotEmpty ? v : null;

/// Which terminal, by [name]: empty when that is what [program] or the program in front ([fg]) says already.
String termWord(String? name, {required String program, String? fg, String? host}) =>
    name == null || name.isEmpty || (host == null && (name == program || name == fg)) ? '' : termDisplayName(name, host);

String _whatWaiting(String? kind, PhoneL10n say) => switch (kind) {
      'permission' => say.homeWhatPermission,
      'question' => say.homeWhatQuestion,
      'auth' => say.homeWhatAuth,
      _ => say.homeWhatWaiting,
    };

/// [termByOf] and [parentLives] are [MainState]'s: the terminal that opened one, under the name it has now, and whether
/// that still runs. [hostCards]: the devices whose Host has its own card at the top of the page; their Host's working
/// row is left out. [words]: the language to say things in; the one shown last ([phoneWordsNow]) when not given.
HomeModel buildHome({
  required List<NeedItem> needs,
  required Map<String, TermList> lists,
  required Iterable<(String id, Map<String, Object?> row)> serviceSessions,
  required Iterable<Map<String, Object?>> serviceRows,
  required bool fromService,
  required Set<String> offline,
  required Set<String> gotIt,
  required String Function(String id) deviceName,
  required String? Function(String device, String term) sessionKeyOf,
  required TermBy? Function(String device, String term) termByOf,
  required bool? Function(TermBy) parentLives,
  Set<String> hostCards = const {},
  PhoneL10n? words,
}) {
  final say = words ?? phoneWordsNow;
  final svc = fromService ? serviceSessions.toList() : const <(String, _Row)>[];
  // The center's or a saved device's name for [dev], else the name the outbox reported, else the id.
  String namedFor(String dev, String? reported) {
    final n = deviceName(dev);
    return n == dev && reported != null ? reported : n;
  }

  bool? lives(TermBy? by) => by == null ? null : parentLives(by);
  String? openedBy(String dev, TermBy? by, {bool nested = false}) =>
      byWord(by, device: dev, nested: nested, parentLives: lives(by), deviceName: deviceName);

  _Row? svcRow(String device, String session) {
    for (final (id, r) in svc) {
      if (id == device && r['session'] == session) return r;
    }
    return null;
  }

  // (item, group order) so the final sort is by group, then since, then arrival.
  final out = <(HomeItem, int)>[];
  final taken = <String>{};
  void add(HomeItem it, int group) {
    if (gotIt.contains(it.gotItKey)) return;
    out.add((it, group));
  }

  // 0. Review points: emit rows keyed `plan:<session>` / `plan-rule:<session>`.
  final rows0 = fromService ? serviceRows.where((r) => r['t'] == 'emit').toList() : const <_Row>[];
  // Current (msg, since) of a terminal, from its own list or else the center service's row.
  (String, int)? termNow(String dev, String term) {
    for (final r in lists[dev]?.terms ?? const <TermRow>[]) {
      if (r.id == term && r.ps != null) return (r.ps!.msg ?? '', r.ps!.since > 0 ? r.ps!.since : r.activity);
    }
    final sr = svcRow(dev, term);
    if (sr == null) return null;
    return (_s(sr['msg']) ?? '', _int(sr['since']) > 0 ? _int(sr['since']) : _int(sr['at']));
  }

  final waitingPlan = <String, int>{}; // `dev\nterm` -> since, for terminals waiting on approve plan
  for (final n in needs) {
    if (n.kind != NeedKind.terminal) continue;
    final dev = n.device ?? '';
    final now = termNow(dev, n.target);
    if (now != null && now.$1 == 'approve plan') waitingPlan['$dev\n${n.target}'] = now.$2;
  }
  final usedPoints = <_Row>{}; // emit rows taken by a card, or stale: not shown as messages
  final pointsOf = <String, (List<String>, PointsBy, String)>{};
  {
    final best = <String, _Row>{};
    final bestRule = <String, _Row>{};
    for (final r in rows0) {
      final key = _s(r['key']);
      final session = _s(r['session']);
      final eid = _s(r['eid']);
      if (key == null || session == null || eid == null || r['handled'] == true || r['level'] == 'clear') continue;
      final by = key.startsWith(planKeyPrefix) && key.length > planKeyPrefix.length
          ? PointsBy.agent
          : key.startsWith(planRuleKeyPrefix) && key.length > planRuleKeyPrefix.length
              ? PointsBy.rule
              : null;
      if (by == null || pointLines(_s(r['text']) ?? '').isEmpty) continue;
      final dev = _s(r['id']) ?? '';
      final slot = '$dev\n$session';
      final since = waitingPlan[slot];
      if (since != null) {
        if (_int(r['at']) < since - 120) continue;
        final m = by == PointsBy.agent ? best : bestRule;
        final old = m[slot];
        if (old == null || _int(r['at']) >= _int(old['at'])) m[slot] = r;
        usedPoints.add(r);
      } else {
        final now = termNow(dev, session);
        if (now != null && _int(r['at']) < now.$2) usedPoints.add(r); // stale
      }
    }
    for (final slot in {...best.keys, ...bestRule.keys}) {
      final agent = best[slot];
      final r = agent ?? bestRule[slot]!;
      pointsOf[slot] = (pointLines(_s(r['text']) ?? ''), agent != null ? PointsBy.agent : PointsBy.rule, _s(r['eid'])!);
    }
  }

  // 1. Needs.
  for (final n in needs) {
    switch (n.kind) {
      case NeedKind.terminal:
      case NeedKind.app:
        final isTerm = n.kind == NeedKind.terminal;
        final dev = n.device ?? '';
        final id = isTerm ? 'term\n$dev\n${n.target}' : 'app\n${n.target}';
        TermRow? local;
        if (isTerm) {
          for (final r in lists[dev]?.terms ?? const <TermRow>[]) {
            if (r.id == n.target) local = r;
          }
        }
        final sr = isTerm && local == null ? svcRow(dev, n.target) : null;
        final psKind = local?.ps?.kind ?? _s(sr?['kind']) ?? n.askKind;
        final msg = local?.ps?.msg ?? saidMsg(_s(sr?['app']), _s(sr?['msg'])) ?? '';
        final program = isTerm
            ? (local?.ps?.app ?? local?.fg ?? _s(sr?['app']) ?? _s(sr?['fg']) ?? n.title ?? '')
            : (n.title ?? '');
        final term = !isTerm
            ? ''
            : local != null
                ? termWord(local.name, program: program, fg: local.fg, host: local.host)
                : termWord(_s(sr?['name']), program: program, fg: _s(sr?['fg']), host: _s(sr?['host']));
        final seq = isTerm ? (local?.ps?.question ?? (sr != null ? _int(sr['seq']) : null)) : null;
        // The program's own since first: `n.at` is when this app first saw the need, equal for all after a cold start.
        final psSince = local?.ps?.since ?? _int(sr?['since']);
        final since = psSince > 0 ? psSince : n.at;
        taken.add(id);
        final pts = isTerm ? pointsOf['$dev\n${n.target}'] : null;
        final planWait = isTerm && msg == 'approve plan';
        final asking = local != null ? local.ps?.ask != null : sr?['ask'] != null;
        final said = planWait || asking || msg.isEmpty ? (line: msg, raw: null) : _said(local?.ps?.app ?? _s(sr?['app']), msg);
        add(
          HomeItem(
            kind: HomeKind.waiting,
            id: id,
            lamp: Lamp.waiting,
            what: _whatWaiting(psKind, say),
            program: program,
            term: term,
            by: local == null ? null : openedBy(dev, termByOf(dev, n.target)),
            device: deviceName(dev),
            line: planWait ? say.homePlanWaiting : (msg.isEmpty ? say.homeGoLook : said.line),
            raw: said.raw,
            since: since,
            sessionKey: isTerm ? sessionKeyOf(dev, n.target) : n.target,
            need: n,
            button: HomeButton.goLook,
            seq: seq,
            points: pts?.$1,
            pointsBy: pts?.$2,
            pointsEid: pts?.$3,
            files: local?.files ?? 0,
            hostAgent: local?.hostAgent ?? false,
            ai: isTerm ? local?.ai ?? aiRunOfRow(sr?['ai'], sr?['fg']) : null,
          ),
          0,
        );
      case NeedKind.session:
        // The need carries the parts (i18n spec §1.4 D2): its app and why it dropped, not cut out of its text.
        final dev = n.device ?? (n.target.contains('/') ? n.target.substring(0, n.target.indexOf('/')) : '');
        add(
          HomeItem(
            kind: HomeKind.disconnected,
            id: 'session\n${n.target}',
            lamp: Lamp.disconnected,
            what: say.homeWhatDisconnected,
            program: n.sessionApp ?? '',
            by: openedBy(dev, termByOf(dev, n.target.substring(n.target.indexOf('/') + 1))),
            device: deviceName(dev),
            line: n.sessionWhy ?? n.text,
            since: n.at,
            sessionKey: n.target,
            need: n,
            // Reconnecting would only be turned away again: the password first.
            button: n.password ? HomeButton.enterPassword : HomeButton.reconnect,
          ),
          3,
        );
      case NeedKind.device:
        add(
          HomeItem(
            kind: HomeKind.device,
            id: 'device\n${n.target}',
            lamp: Lamp.offline,
            what: n.password ? say.homeWhatPassword : say.homeWhatOffline,
            program: '',
            device: deviceName(n.target),
            line: n.text,
            since: n.at,
            need: n,
            button: n.password ? HomeButton.enterPassword : HomeButton.gotIt,
            seq: n.seq,
          ),
          5,
        );
      case NeedKind.resource:
        add(
          HomeItem(
            kind: HomeKind.resource,
            id: 'resource\n${n.target}',
            lamp: Lamp.idle,
            what: say.homeWhatResource,
            program: n.title ?? '',
            device: deviceName(n.device ?? ''),
            line: n.text,
            since: n.at,
            need: n,
            button: HomeButton.gotIt,
            seq: n.seq,
          ),
          5,
        );
      case NeedKind.aiUsage:
        // An AI quota window over the line (device-tokens §13): 「知道了」 ignores it, as a load row (needs-ignore spec §4).
        add(
          HomeItem(
            kind: HomeKind.resource,
            id: n.target,
            lamp: Lamp.idle,
            what: say.homeWhatAiQuota,
            program: '',
            device: '',
            line: n.text,
            since: n.at,
            need: n,
            button: HomeButton.gotIt,
            seq: n.seq,
          ),
          5,
        );
      case NeedKind.hostSuggest:
        // 「知道了」 is 「不用」 (Host settings spec §4); a tap on the card sets the Host up.
        add(
          HomeItem(
            kind: HomeKind.resource,
            id: n.target,
            lamp: Lamp.idle,
            what: 'Host',
            program: '',
            device: deviceName(n.device ?? ''),
            line: n.text,
            since: n.at,
            need: n,
            button: HomeButton.gotIt,
            seq: n.seq,
          ),
          5,
        );
      case NeedKind.hostCron:
        // 「批准」「不要」 on the card (cron spec §10); a tap opens the Host's settings.
        add(
          HomeItem(
            kind: HomeKind.resource,
            id: n.target,
            lamp: Lamp.waiting,
            what: 'Host',
            program: '',
            device: deviceName(n.device ?? ''),
            line: n.text,
            since: n.at,
            need: n,
            button: HomeButton.gotIt,
            seq: n.seq,
          ),
          5,
        );
      case NeedKind.modelTier:
        // 项目最低档提醒 (model tier spec §6): 「知道了」 ignores it; a tap on the card goes to the terminal.
        final dev = n.device ?? '';
        add(
          HomeItem(
            kind: HomeKind.resource,
            id: n.sit,
            lamp: Lamp.idle,
            what: say.homeWhatModel,
            program: n.title ?? '',
            device: deviceName(dev),
            line: n.text,
            since: n.at,
            sessionKey: sessionKeyOf(dev, n.target),
            need: n,
            button: HomeButton.gotIt,
            seq: n.seq,
          ),
          5,
        );
      case NeedKind.modelStop:
        // An AI CLI not started for want of a model (model tier spec §3): a tap on the card goes to the terminal, where
        // the person names one; 「知道了」 ignores this time.
        final dev = n.device ?? '';
        add(
          HomeItem(
            kind: HomeKind.resource,
            id: n.sit,
            lamp: Lamp.waiting,
            what: say.homeWhatPickModel,
            program: n.title ?? '',
            device: deviceName(dev),
            line: n.text,
            since: n.at,
            sessionKey: sessionKeyOf(dev, n.target),
            need: n,
            button: HomeButton.gotIt,
            seq: n.seq,
          ),
          1,
        );
      case NeedKind.keptStop:
        // A kept terminal its device stopped opening again (kept-restart spec §5): it says so; the computer's 「需要你」
        // restores it.
        final dev = n.device ?? '';
        add(
          HomeItem(
            kind: HomeKind.resource,
            id: n.sit,
            lamp: Lamp.waiting,
            what: say.homeWhatNotReopened,
            program: n.title ?? '',
            device: deviceName(dev),
            line: n.text,
            since: n.at,
            need: n,
            button: HomeButton.gotIt,
            seq: n.seq,
          ),
          5,
        );
      case NeedKind.component || NeedKind.pairedNew:
        // Only this machine's service reports them; the phone has none.
        break;
    }
  }

  // 2. Error / done / working, from one list of candidates per terminal.
  final working = <_Working>[];
  final crewWorking = <_Working>[];
  // The Host terminal of each device whose Host has its card.
  final hostTerms = <String, String>{
    for (final dev in hostCards)
      if (lists[dev]?.terms.where((r) => r.hostAgent && !r.dead).firstOrNull case final h?) dev: h.id,
  };

  void candidate({
    required String id,
    required String session,
    required String state,
    required bool unseen,
    required String program,
    required String term,
    required String dev,
    required String msg,
    required int since,
    required int seq,
    required String? key,
    int? progress,
    TermBy? by,
    int files = 0,
    bool hostAgent = false,
    bool crew = false,
    bool underHost = false,
    AiRun? ai,
  }) {
    final device = deviceName(dev);
    // A Host with its own card at the top of the page has no row here.
    if (state == 'working' && hostAgent && hostCards.contains(dev)) return;
    if (state == 'working') {
      // What that Host opened goes under its card (card-groups spec).
      (underHost ? crewWorking : working).add((
        dev: dev,
        key: '$dev/$session',
        by: by,
        since: since,
        row: (depth, words) => WorkRow(id, program, device, since,
            term: term,
            progress: progress?.toDouble(),
            sessionKey: key,
            by: words,
            depth: depth,
            hostAgent: hostAgent,
            ai: ai),
      ));
      return;
    }
    // A 小弟's finishing and failing go to the Host, not here.
    if (crew) return;
    if (!unseen || taken.contains(id)) return;
    final isErr = state == 'error';
    final said = _said(program, msg);
    add(
      HomeItem(
        kind: isErr ? HomeKind.error : HomeKind.done,
        id: id,
        lamp: isErr ? Lamp.disconnected : Lamp.idle,
        what: isErr ? say.homeWhatError : say.homeWhatDone,
        program: program,
        term: term,
        by: openedBy(dev, by),
        device: device,
        line: msg.isEmpty ? (isErr ? say.homeErrorLine : say.homeDoneLine) : said.line,
        raw: said.raw,
        since: since,
        sessionKey: key,
        button: isErr ? HomeButton.goLook : HomeButton.gotIt,
        seq: seq,
        files: files,
        hostAgent: hostAgent,
        ai: ai,
      ),
      isErr ? 1 : 2,
    );
  }

  for (final e in lists.entries) {
    if (offline.contains(e.key)) continue;
    for (final r in e.value.terms) {
      final ps = r.ps;
      if (r.dead || ps == null) continue;
      final since = ps.since > 0 ? ps.since : r.activity;
      final program = ps.app ?? r.fg ?? '';
      candidate(
        id: 'term\n${e.key}\n${r.id}',
        session: r.id,
        state: ps.state,
        unseen: (ps.state == 'error' || ps.state == 'done') && r.unread,
        program: program,
        term: termWord(r.name, program: program, fg: r.fg, host: r.host),
        dev: e.key,
        msg: ps.msg ?? '',
        since: since,
        seq: ps.seq,
        key: sessionKeyOf(e.key, r.id),
        progress: ps.progress,
        by: termByOf(e.key, r.id),
        files: r.files,
        hostAgent: r.hostAgent,
        ai: r.ai,
        crew: isCrew(r, e.value.terms, e.key),
        underHost: switch (hostTerms[e.key]) {
          _? => openedByHost(r.id, device: e.key, rows: e.value.terms),
          _ => false,
        },
      );
    }
  }
  for (final (dev, r) in svc) {
    if (lists.containsKey(dev) || offline.contains(dev)) continue;
    final session = _s(r['session']);
    final state = r['state'];
    if (session == null || state is! String) continue;
    final at = _int(r['at']);
    final seen = r['seen'];
    final isApp = r['src'] == 'app';
    final program = _s(r['app']) ?? _s(r['fg']) ?? _s(r['name']) ?? '';
    candidate(
      id: isApp ? 'app\n$dev/$session' : 'term\n$dev\n$session',
      session: session,
      state: state,
      unseen: (state == 'error' || state == 'done') && (seen == null || _int(seen) < at),
      program: program,
      term: isApp ? '' : termWord(_s(r['name']), program: program, fg: _s(r['fg']), host: _s(r['host'])),
      dev: dev,
      msg: _s(r['msg']) ?? '',
      since: _int(r['since']) > 0 ? _int(r['since']) : at,
      seq: _int(r['seq']),
      key: isApp ? '$dev/$session' : sessionKeyOf(dev, session),
      hostAgent: r['host_agent'] == true,
      ai: isApp ? null : aiRunOfRow(r['ai'], r['fg']),
    );
  }

  // 3. Messages from the center service.
  if (fromService) {
    final rows = rows0;
    for (final r in rows) {
      if (usedPoints.contains(r)) continue;
      final level = r['level'];
      final eid = _s(r['eid']);
      if (eid == null || (level != 'ask' && level != 'info' && level != 'done')) continue;
      if (r['handled'] == true) continue;
      final key = _s(r['key']);
      if (key != null &&
          rows.any((c) => c['level'] == 'clear' && c['key'] == key && _int(c['at']) >= _int(r['at']) && c != r)) {
        continue;
      }
      final dev = _s(r['id']) ?? '';
      final session = _s(r['session']);
      final text = compNoticeNow(r) ?? _s(r['text']) ?? '';
      final said = text.isEmpty ? (line: text, raw: null) : _said(_s(r['app']), text);
      add(
        HomeItem(
          kind: HomeKind.message,
          id: 'msg\n$eid',
          lamp: level == 'ask' ? Lamp.waiting : Lamp.idle,
          what: say.homeWhatMessage,
          program: '',
          device: dev.isEmpty ? _s(r['device']) ?? '' : namedFor(dev, _s(r['device'])),
          line: text.isEmpty ? (level == 'done' ? say.homeDoneLine : say.homeGoLook) : said.line,
          raw: said.raw,
          since: _int(r['at']),
          sessionKey: session == null || dev.isEmpty ? null : sessionKeyOf(dev, session),
          button: level == 'ask' ? HomeButton.goLook : HomeButton.gotIt,
          eid: eid,
        ),
        4,
      );
    }
  }

  // Sort by group, then since (smaller first; messages newest first), then arrival.
  final indexed = [for (var i = 0; i < out.length; i++) (out[i].$1, out[i].$2, i)];
  indexed.sort((a, b) {
    final g = a.$2.compareTo(b.$2);
    if (g != 0) return g;
    final s = a.$1.since.compareTo(b.$1.since);
    if (s != 0) return a.$1.kind == HomeKind.message ? -s : s;
    return a.$3.compareTo(b.$3);
  });
  final items = [for (final x in indexed) x.$1];
  working.sort((a, b) => a.since.compareTo(b.since));
  // The page may show only the first few: one that is further in always comes after the one it is under.
  final placed = nestTerms(working,
      keyOf: (w) => w.key, byOf: (w) => nestBy(w.by, device: w.dev, parentLives: lives(w.by)));
  // 做完没看的 (H7): the unseen done items that show, newest first.
  final doneAll = [
    for (final i in items)
      if (i.kind == HomeKind.done)
        DoneRow(i.id, i.program, i.device, i.line, i.since,
            term: i.term, by: i.by, sessionKey: i.sessionKey, hostAgent: i.hostAgent, ai: i.ai),
  ]..sort((a, b) => b.at.compareTo(a.at));
  // Each Host's working crew, one level in under its card; one opened by the Host itself says nothing (the card does).
  crewWorking.sort((a, b) => a.since.compareTo(b.since));
  final crew = <String, List<WorkRow>>{};
  for (final (item: w, :depth) in nestTerms(crewWorking,
      keyOf: (w) => w.key, byOf: (w) => nestBy(w.by, device: w.dev, parentLives: lives(w.by)))) {
    final byHost = w.by?.dev == w.dev && w.by?.term == hostTerms[w.dev];
    (crew[w.dev] ??= []).add(w.row(math.min(depth + 1, 2), byHost ? null : openedBy(w.dev, w.by, nested: depth > 0)));
  }
  return HomeModel(
    items,
    items.where((i) => i.kind == HomeKind.waiting).length,
    [for (final (item: w, :depth) in placed) w.row(depth, openedBy(w.dev, w.by, nested: depth > 0))],
    doneAll.length,
    doneAll.take(3).toList(),
    crew: crew,
  );
}
