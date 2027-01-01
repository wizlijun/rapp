// Talks to the rapp-hub child process over stdin/stdout JSON lines (spec §4).
import 'dart:async';
import 'trust_model.dart' show TrustView;
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'ai_usage_model.dart';
import 'components_model.dart';
import 'l10n/language.dart';
import 'l10n/root/root_now.dart';
import 'l10n/service/gate_words.dart';
import 'l10n/service/service_args.dart';
import 'l10n/service/service_l10n.dart';
import 'l10n/service/service_words.dart';
import 'labels.dart';
import 'load_model.dart';
import 'log_view.dart';
import 'model_tier.dart' show AiRun, aiRunOfRow;
import 'pages/sec_model.dart' show SecFinding, SecList, SecScan, SecWho;
import 'state/service_switch.dart';
import 'term/files_api.dart';
import 'term/link_api.dart';
import 'term/lease.dart' show LeaseApi;
import 'term/term_id.dart';
import 'terminal_apps.dart';
import 'view/doc_switch.dart' show DocMover, DocTarget;
import 'view/live_doc.dart' show DeskSource, DocDesk, DocMore;

/// One JSON object per line, `\n`-terminated.
String encodeLine(Map<String, dynamic> m) => '${jsonEncode(m)}\n';

/// Parses a line into a JSON object; anything else (logs, garbage) → null.
Map<String, dynamic>? decodeLine(String line) {
  final s = line.trim();
  if (s.isEmpty) return null;
  try {
    final v = jsonDecode(s);
    return v is Map<String, dynamic> ? v : null;
  } on FormatException {
    return null;
  }
}

/// [HubClient.lastError] when [HubClient.restart] could not start the next hub; the reason is in the thrown error.
const hubRestartFailed = 'rapp-hub did not start again';

/// Line-oriented pipe to the hub; a fake replaces it in tests.
abstract class HubTransport {
  Stream<String> get lines;
  void send(String line);
  Future<void> close();
}

/// The real hub: a child process, stdout lines in, stdin lines out.
class ProcessHubTransport implements HubTransport {
  ProcessHubTransport._(this._p)
      : lines = _p.stdout.transform(utf8.decoder).transform(const LineSplitter()) {
    _p.stderr.listen(stderr.add);
  }

  final Process _p;
  @override
  final Stream<String> lines;

  static Future<ProcessHubTransport> start(String exe) async =>
      ProcessHubTransport._(await Process.start(exe, const []));

  @override
  void send(String line) => _p.stdin.write(line);

  /// Closing stdin tells the hub to close all clients and exit.
  @override
  Future<void> close() async {
    try {
      await _p.stdin.close();
    } catch (_) {}
  }
}

class HubException implements Exception {
  HubException(this.message, {this.state, this.name, this.code, this.args});

  /// The hub's words (Chinese, or an English code word such as `busy` some callers compare); [shown] is for people.
  final String message;

  /// The code and blanks [message] is said by in the app's language (i18n spec §2.3): an app lock's refusal, a
  /// refused 交给 Host; null from the other errors or an older hub.
  final String? code;
  final Object? args;

  /// [code] in the app's language; null when there is none or this app does not know it.
  String? get coded => serviceWordNow(code, argsOf(args));

  /// What to show: [coded], else [message].
  String get shown => coded ?? message;

  /// With `too big` from 分享外链: the file that is too big, when the device said.
  final String? name;

  /// With a `busy` 收起: the state its program is in (`working`, `blocked`…), when the device said; none when its
  /// terminal did not answer.
  final String? state;
  @override
  String toString() => message;
}

/// The hub went before it answered.
class HubGone extends HubException {
  HubGone(super.message);
}

/// A restore that stopped part way: [ids] opened before [message] stopped it.
class RestoreStopped extends HubException {
  RestoreStopped(super.message, this.ids, [this.latest = const []]);
  final List<String> ids;

  /// Those of [ids] that resumed the directory's latest conversation, not the saved one.
  final List<String> latest;
}

/// A finished restore: the new term [ids] in the order opened, and [latest] of them that resumed the directory's latest
/// conversation, not the saved one.
class RestoredTerms {
  const RestoredTerms(this.ids, this.latest);
  final List<String> ids, latest;
}

class HubHost {
  const HubHost(this.id, this.name, {this.lan = const [], this.route, this.os, this.fp, this.revoked = false});
  final String id;
  final String name;

  /// A's LAN addresses ("ip:port") as last heard, for 屏幕共享; empty when unknown.
  final List<String> lan;

  /// `relay` when this host is forced onto the relay; null is automatic.
  final String? route;

  bool get forcedRelay => route == 'relay';

  /// What system A last said it is (`macos`, `omarchy`, …), as the hub kept it; null when never heard.
  final String? os;

  /// The host's fingerprint, as the hub knows it; null when never heard.
  final String? fp;

  /// Its fingerprint is on the relay's list of revoked devices, as the hub last heard it.
  final bool revoked;
}

/// One of A's screens, as the `desktop:` entry of its app list names them (main first).
class RemoteDisplay {
  const RemoteDisplay(this.id, this.name, {required this.main, required this.width, required this.height});
  final String id;
  final String name;
  final bool main;
  final int width;
  final int height;

  static RemoteDisplay? fromJson(Object? v) {
    if (v is! Map) return null;
    final id = v['id'], w = v['width'], h = v['height'];
    if (id is! String || id.isEmpty || w is! int || h is! int) return null;
    final name = v['name'];
    return RemoteDisplay(id, name is String ? name : '', main: v['main'] == true, width: w, height: h);
  }
}

class HubApp {
  const HubApp(this.app, this.name, {this.displays = const []});
  final String app;
  final String name;

  /// A's screens; empty except on `desktop:`.
  final List<RemoteDisplay> displays;
}

/// An app installed on a Mac, running or not (plan 2026-12-04-rapp-installed-apps). [uses] and [last] (unix seconds)
/// are the system's record of its use; 0 when it has none.
class InstalledApp {
  const InstalledApp(this.app, this.name, {this.uses = 0, this.last = 0});
  final String app;
  final String name;
  final int uses;
  final int last;
}

/// What is on a device's screen (the `screen` event, follow-the-screen spec §4): [who] is `user`, `loginwindow` or
/// `unclear`; [name] the account's short name when it is a user; [own] the owner is on it; [installed] whether the
/// system component that can show another session is there.
class ScreenInfo {
  const ScreenInfo(this.who, {this.name, this.own = false, this.installed = true, this.owner});
  final String who;
  final String? name;

  /// The owner's short name, whoever is on the screen; null from a device older than it.
  final String? owner;
  final bool own;
  final bool installed;

  /// What the session shown follows: another account or the login window is told apart from the owner.
  String get key => '$who/${name ?? ''}/$own';

  /// 「登录窗口」 or the account's name; null while unclear.
  String? get label =>
      who == 'loginwindow' ? rootNow.hubClientLoginWindow : (who == 'user' ? (name ?? rootNow.hubClientOtherAccount) : null);

  static ScreenInfo? parse(Object? v) {
    if (v is! Map || v['who'] is! String) return null;
    return ScreenInfo(v['who'] as String, name: _word(v['name']), own: v['own'] == true, installed: v['installed'] != false, owner: _word(v['owner']));
  }
}

/// A `version` or `os` field: a non-empty string, else none.
String? _word(Object? v) => v is String && v.isNotEmpty ? v : null;

class AppList {
  const AppList(
    this.id,
    this.path,
    this.apps, {
    this.permissions,
    this.capabilities,
    this.version,
    this.os,
    this.resident,
    this.prelogin = false,
  });
  final Map<String, dynamic>? capabilities;

  /// The device's desktop follows what is on its screen (spec 2026-12-08 login window).
  bool get followsScreen => capabilities?['follows_screen'] == true;

  /// A's rApp version; null from a host older than version labels.
  final String? version;

  /// What system A is; null from a host older than system marks.
  final String? os;

  /// Host resident mode (`system` or `user`) from a Windows or macOS system-service host; null on
  /// Linux, the macOS user mode or older hosts. Gate Windows-only behaviour on `os` too: a macOS
  /// host may now send `resident` as well.
  final String? resident;

  /// True when a system-service host (Windows or macOS) is at the pre-login screen (desktop only).
  final bool prelogin;
  final String id;
  final String path;
  final List<HubApp> apps;

  /// A's `{"screen_recording","accessibility"}`; null when A does not report them.
  final Map<String, dynamic>? permissions;
}

/// The terminal whose program opened another with `rapp term open`: its device's id, its whole id there, and its name.
class TermBy {
  const TermBy(this.dev, this.term, this.name);
  final String dev, term, name;

  /// Its card's key, as a session's.
  String get key => '$dev/$term';

  /// A row's `by`; null unless all three are there.
  static TermBy? parse(Object? v) {
    if (v is! Map) return null;
    final dev = v['dev'], term = v['term'], name = v['name'];
    if (dev is! String || dev.isEmpty || term is! String || term.isEmpty || name is! String || name.isEmpty) return null;
    return TermBy(dev, term, name);
  }
}

/// What a card of rapp shows beside its question (exec-permission spec §4.7).
class TermCard {
  const TermCard(this.by,
      {this.cwd,
      this.kinds = const [],
      this.never,
      this.neverLabel,
      this.note,
      this.host = false,
      this.plain = false,
      this.unknown = false,
      this.allow,
      this.head,
      this.textCode,
      this.textArgs,
      this.byCode,
      this.noteCode,
      this.allowCode,
      this.neverLabelCode});

  /// The terminal that asks, by name.
  final String by;
  final String? cwd;
  final List<String> kinds;

  /// Which of the 4 always asked (`delete`…) and in words; null when it is not one of them.
  final String? never, neverLabel;

  /// Why, as the terminal that asks said it.
  final String? note;

  /// The asker is the Host Agent terminal (`by` is then its terminal name, not what to show).
  final bool host;

  /// The serve says it in plain words: `ps.msg` is the headline and the command is folded. False on an old serve.
  final bool plain;

  /// The serve could not see through the command: it is to be read, so its fold opens.
  final bool unknown;

  /// What the allow button says (「允许使用」, 「允许发送」: a card of `ask`); null for 「允许这一次」, as on an old serve.
  final String? allow;

  /// The service's words on this card as codes (i18n spec §2.3), for saying them in the app's language; null from a
  /// serve before them. [head]: `ps.msg` (`{code, args}` or the parts of a `gate_head`); [textCode] / [textArgs]:
  /// `ps.ask.text` where the service wrote it; the others: [by], [note], [allow], [neverLabel].
  final Object? head, textArgs;
  final String? textCode, byCode, noteCode, allowCode, neverLabelCode;

  static ServiceL10n get _words => lookupServiceL10n(currentLanguage.locale);

  /// [by] as shown: the service's own names in the app's language; a terminal's name as it is.
  String get byWord => gateCardWord(_words, byCode) ?? by;

  /// [note] as shown.
  String? get noteWord => note == null ? null : gateCardWord(_words, noteCode) ?? note;

  /// [allow] as shown on the button; [allow] itself is what goes back.
  String? get allowWord => allow == null ? null : gateCardWord(_words, allowCode) ?? allow;

  /// [neverLabel] as shown.
  String? get neverLabelWord => neverLabel == null ? null : gateCardWord(_words, neverLabelCode) ?? neverLabel;

  /// The question's headline as shown: [head] in the app's language, else [msg] (`ps.msg`, the service's Chinese).
  String? headline(String? msg) => gateHeadline(_words, head) ?? msg;

  /// `ps.ask.text` as shown: in the app's language where the service wrote it, else [text] as it is (a command).
  String? askText(String? text) => text == null ? null : gateCardWord(_words, textCode, textArgs) ?? text;

  static TermCard? parse(Object? v) {
    if (v is! Map || v['by'] is! String) return null;
    String? s(Object? x) => x is String && x.isNotEmpty ? x : null;
    return TermCard(v['by'] as String,
        cwd: s(v['cwd']),
        kinds: [for (final k in (v['kinds'] as List? ?? const [])) if (k is String) k],
        never: s(v['never']),
        neverLabel: s(v['never_label']),
        note: s(v['note']),
        host: v['host'] == true,
        plain: v['plain'] == true,
        unknown: v['unknown'] == true,
        allow: s(v['allow']),
        head: v['head'] is Map ? v['head'] : null,
        textCode: s(v['text_code']),
        textArgs: v['text_args'],
        byCode: s(v['by_code']),
        noteCode: s(v['note_code']),
        allowCode: s(v['allow_code']),
        neverLabelCode: s(v['never_label_code']));
  }
}

bool _plainCard(Object? c) => c is Map && c['plain'] == true;

/// An opinion a terminal put on a question.
class TermNote {
  const TermNote(this.by, this.text);
  final String by, text;

  static List<TermNote> parse(Object? v) => [
        for (final n in (v as List? ?? const []).whereType<Map>())
          if (n['by'] is String && n['text'] is String) TermNote(n['by'] as String, n['text'] as String),
      ];
}

/// One terminal session of a device (`terms` event, spec §6). [host] is null on the device itself.
class TermRow {
  const TermRow(this.id, this.name, this.command, this.host, this.panes, this.attached, this.activity, this.dead,
      this.unread,
      {this.ps,
      this.title,
      this.fg,
      this.shell,
      this.reply = false,
      this.by,
      this.files = 0,
      this.hostAgent = false,
      this.keep = false,
      this.adopted = false,
      this.card,
      this.notes = const [],
      this.first,
      this.started = 0,
      this.ai,
      this.need,
      this.projects = const [],
      this.risk = false,
      this.externalRound = false,
      this.restarted = 0,
      this.tier});
  final String id, name, command;
  final String? host;
  final int panes, attached;

  /// Unix seconds of the last output.
  final int activity;
  final bool dead, unread;

  /// The program status the session reports (OSC 7501); null when it reports none or something unrecognised.
  final TermPs? ps;

  /// The title the program set (OSC 0/2); null when it set none or the session was named by hand.
  final String? title;

  /// The name of the program in front (`vim`, `zsh`); null from an old device.
  final String? fg;

  /// Whether the program in front is the shell the session started; null from an old device, which cannot end the
  /// session either (the gate for 「结束终端」).
  final bool? shell;

  /// Whether the device can answer this session without a view (`reply_term`); false from an old device.
  final bool reply;

  /// The terminal that opened it with a command, under the name it had then; null when a person did.
  final TermBy? by;

  /// The projects whose context repo on its device holds the directory it works in, the closest only (SF-261217-04);
  /// empty when none does, or from an old device.
  final List<String> projects;

  /// How many files the session handed over (`rapp res add`); 0 when none, or from a device that does not tell.
  final int files;

  /// Whether it is the device's Host Agent terminal (its Host component looks after it); false from an old device.
  final bool hostAgent;

  /// Whether it was opened to stay (`rapp term open --keep`): not among the 8 its opener may have at work; false from an old
  /// device.
  final bool keep;

  /// Handed to its device's Host (adopt-term spec §2.1): its card goes under the Host's, marked 「接管」. Who opened it
  /// ([by]) is as it was. False from an old device.
  final bool adopted;

  /// A card of rapp waits on it: what a terminal asks to run there, for a person to allow or not (its question is [ps],
  /// `app` `rapp`); null when none does.
  final TermCard? card;

  /// What terminals said of its question (`--note`); the newest last.
  final List<TermNote> notes;

  /// What it is for: the first thing typed into it (already masked by the device); null when none, or from an old
  /// device.
  final String? first;

  /// Unix seconds it was opened; 0 from an old device.
  final int started;

  /// The AI CLI in front and the model it is on, as the device reads it (model-tier spec §4); null when no AI CLI is in
  /// front, or from an old device.
  final AiRun? ai;

  /// Why its shell waits for the person, in words for them (model-tier spec §3: an AI CLI not started); null when it does not,
  /// or from an old device.
  final String? need;

  /// Marked 外部风险 (external-risk spec §3): what runs in it may only pass words to a Host; false from an old device.
  final bool risk;

  /// A Host terminal handling words that came marked 外部风险, until it is idle again (external-risk spec §6); false from
  /// an old device.
  final bool externalRound;

  /// Unix seconds this kept terminal was opened again by its device after it was taken away (kept-restart spec §7); 0 when
  /// it was not, or a person opened it since, and from an old device.
  final int restarted;

  /// Its question may be let through beyond once (approve-tier spec §3.9): 「这个会话都允许」, and 「在 `project` 里都允许」
  /// where [TermTier.project] says one. Null when it may only be allowed once, and from an old device.
  final TermTier? tier;

  /// What to show for the session: the program's title (without a spinner in front), else its name.
  String get shown {
    final t = title == null ? null : stripTitleSpinner(title!);
    return t == null || t.isEmpty ? name : t;
  }
}

/// [title] without the spinner or status mark a program puts in front of it (Claude Code's `✳`, `✶`, braille
/// dots): they change many times a second and say nothing a reader needs.
String stripTitleSpinner(String title) {
  var i = 0;
  final runes = title.runes.toList();
  bool mark(int r) =>
      (r >= 0x2800 && r <= 0x28FF) || // braille spinners
      (r >= 0x2722 && r <= 0x273D) || // ✢ ✳ ✶ ✻ ✽ and their kin
      r == 0x00B7 || r == 0x2022 || r == 0x23FA || r == 0x25CF || r == 0x25CB || // · • ⏺ ● ○
      (r >= 0x25D0 && r <= 0x25D3) || // ◐ ◑ ◒ ◓
      r == 0x20 || r == 0x3000;
  while (i < runes.length && mark(runes[i])) {
    i++;
  }
  return String.fromCharCodes(runes.sublist(i)).trim();
}

/// What a program in a terminal session says it is doing (spec §5.5).
class TermPs {
  const TermPs(this.state,
      {this.kind, this.app, this.msg, this.progress, this.since = 0, this.stopped = 0, this.seq = 0, this.asked, this.ask});
  final String state;
  final String? kind, app, msg;

  /// 0-100, else null.
  final int? progress;
  final int since, stopped, seq;

  /// The [seq] the question began with, when only what is shown of it changed since; else null.
  final int? asked;

  /// What tells one question from the next. A reply still goes with [seq].
  int get question => asked ?? seq;

  /// What the device read off the program's screen; null when the program says it in [msg], or it could not be read.
  final TermAsk? ask;
}

/// What OpenCode asks ([kind] `command`, `edit` or `question`), in the rows its box has it in; or a `scope`: what
/// 「总是允许」 would allow from now on, a pattern a row.
class TermAsk {
  const TermAsk(this.kind, this.text, {this.options = const [], this.whole = false, this.buttons = const [], this.of});
  final String kind, text;

  /// Of a `scope`: the command it is about, when that was read.
  final String? of;
  final List<String> options;

  /// The buttons of a request, in the words and the order of its box; empty from an older device.
  final List<String> buttons;

  /// Whether [text] is sure to be all of it.
  final bool whole;

  static TermAsk? parse(Object? v) {
    if (v is! Map) return null;
    final kind = _str(v['kind']), text = _str(v['text']) ?? '';
    // A scope may have lost every pattern: there is still the way back from it.
    if (kind == null || (text.trim().isEmpty && kind != 'scope')) return null;
    List<String> list(Object? l) => l is List ? [...l.whereType<String>()] : const [];
    return TermAsk(kind, text, options: list(v['options']), whole: v['whole'] == true, buttons: list(v['buttons']), of: _str(v['of']));
  }

  /// What is asked, in one row, for where a program's message goes; null when that was not read.
  String? get line => (kind == 'scope' ? of : text)?.trim().replaceAll(RegExp(r'\s+'), ' ');
}

/// A program's message, without the fixed words OpenCode reports for every question, and dsh-tui for every question
/// and every turn.
String? saidMsg(String? app, String? msg) => switch (app) {
      'opencode' when msg == 'Permission needs input' || msg == 'Input needs response' => null,
      'dsh' when _dshFixed.contains(msg) => null,
      _ => msg,
    };

/// What dsh-tui (0.3.0-rc.3) reports while it works and while it waits, in English and in Chinese.
const _dshFixed = {'Working…', 'Waiting for your input…', '运行中…', '等待你的输入…'};

const _psStates = {'idle', 'working', 'done', 'error', 'blocked'};

/// A row's `ps`: null unless it is a map with one of the five known states.
/// [rawMsg]: keep the program's own `msg` even when it asks (a plain card of rapp: the headline, not the command).
TermPs? termPs(Object? v, {bool rawMsg = false}) {
  if (v is! Map) return null;
  final state = v['state'];
  if (state is! String || !_psStates.contains(state)) return null;
  final p = v['progress'];
  final ask = TermAsk.parse(v['ask']);
  return TermPs(state,
      kind: _str(v['kind']),
      app: _str(v['app']),
      msg: (rawMsg ? null : ask?.line) ?? saidMsg(_str(v['app']), _str(v['msg'])),
      ask: ask,
      progress: p is int && p >= 0 && p <= 100 ? p : null,
      since: _int(v['since']),
      stopped: _int(v['stopped']),
      seq: _int(v['seq']),
      asked: v['asked'] is int ? v['asked'] as int : null);
}

/// The place sessions are listed from: the device itself (`host` null). An old device may also list SSH hosts; those
/// rows are dropped.
class TermHost {
  const TermHost(this.host,
      {this.launchers = const [],
      this.ordered,
      this.shells,
      this.saved = const [],
      this.records,
      this.stopped = const [],
      this.adopt = false,
      this.clean = false});
  final String? host;

  /// The local host row only: the device takes `adopt_term` (adopt-term spec §2.2.4), so its terminals may be handed to its
  /// Host from here. An old device: false, and the app offers nothing of it but 「这台要先升级」.
  final bool adopt;

  /// The local host row only: the device takes `clean_terms` and `clean_undo` (term-clean spec §7.1), so 「清理」 is
  /// offered for it. An old device: false, and nothing of it shows.
  final bool clean;

  /// The local host row only: kept terminals the device no longer opens again by itself, taken away too often
  /// (kept-restart spec §5). An old device sends none.
  final List<TermStopped> stopped;

  /// The local host row only: how many of the device's ended text terminals were parked, and how many ended
  /// otherwise. Null from Windows or an old device, which also cannot park, resume or show records.
  final TermTally? records;

  /// The local host row only: text terminals saved from an earlier run that are not alive now, in the order the
  /// device sent them. An old device sends none. No directory or command ever comes with them.
  final List<TermSaved> saved;

  /// The local host row only: the terminal apps the device can open a text terminal in, the one to use first.
  final List<String> launchers;

  /// Whether a person put [launchers] in order on the device ([HubClient.setTermApps]); null: too old to keep one.
  final bool? ordered;

  /// The shells the device can open, the default marked; null when the row has no `shells` (an old device).
  final List<TermShell>? shells;
}

/// How many ended text terminals a device keeps: [parked] (收起) and [ended] (every other way).
class TermTally {
  const TermTally(this.parked, this.ended);
  final int parked, ended;

  static TermTally? parse(Object? v) => v is Map ? TermTally(_int(v['parked']), _int(v['ended'])) : null;
}

/// An ended text terminal as another device sees it (`ended_terms`, the `row` of `term_record`): no directory or
/// command. [how] (`parked`, `ended`, `exited`, `signal`) and [at] (Unix seconds) only when it is not live.
class TermEnded {
  const TermEnded(this.key, this.name, {this.first, this.how, this.state, this.at = 0, this.prog});
  final String key, name;
  final String? first, how, state, prog;
  final int at;

  /// Null unless [v] is a map with a string `key`.
  static TermEnded? parse(Object? v) {
    if (v is! Map || v['key'] is! String) return null;
    return TermEnded(v['key'] as String, _str(v['name']) ?? '',
        first: _str(v['first']), how: _str(v['how']), state: _str(v['state']), at: _int(v['at']), prog: _str(v['prog']));
  }
}

/// A page of ended text terminals, newest end first; [next] is where the next page begins, null after the last.
class TermEndedPage {
  const TermEndedPage(this.rows, this.next);
  final List<TermEnded> rows;
  final int? next;
}

/// A page of one text terminal's record: its [row], whether it is [live], and timeline [lines] as the device wrote
/// them; [next] is the byte the next page begins at, null after the last.
class TermRecord {
  const TermRecord(this.term, this.live, this.row, this.lines, this.next);
  final String term;
  final bool live;
  final TermEnded row;
  final List<Map<String, dynamic>> lines;
  final int? next;
}

/// A text terminal saved from an earlier run that can be restored; [saved] is Unix seconds, [boot] says it was saved
/// before the device last started.
class TermSaved {
  const TermSaved(this.key, this.name, {this.prog, this.saved = 0, this.boot = false});
  final String key, name;
  final String? prog;
  final int saved;
  final bool boot;
}

/// A text terminal a clean found or did something to (term-clean spec §7.2): its [key], its [id] (`term:pty:<key>`;
/// empty for a saved one that has none), its [name], and [why]: `idle`, `done` or `saved` when found, `changed` or
/// `busy` when it was left alone.
class CleanFound {
  const CleanFound(this.key, this.id, this.name, this.why);
  final String key, id, name, why;

  /// Null unless [v] is a map with a string `key`.
  static CleanFound? parse(Object? v) {
    if (v is! Map || v['key'] is! String) return null;
    return CleanFound(v['key'] as String, _str(v['id']) ?? '', _str(v['name']) ?? '', _str(v['why']) ?? '');
  }

  static List<CleanFound> list(Object? v) => [for (final x in v is List ? v : const []) ?CleanFound.parse(x)];
}

/// What `clean_terms` answered. Asked only to look ([HubClient.cleanTerms] with `dry`): the live [terms] that are empty
/// and the [saved] ones in the restore list. Asked to close: what it [closed], what it took out of the restore list
/// ([forgot]) and what it left because it was no longer empty ([skipped]).
class CleanResult {
  const CleanResult(
      {this.terms = const [], this.saved = const [], this.closed = const [], this.forgot = const [], this.skipped = const []});
  final List<CleanFound> terms, saved, closed, forgot, skipped;

  /// Nothing found.
  bool get none => terms.isEmpty && saved.isEmpty;

  /// The answer [m] of the hub (`terms_clean`) or of this machine's service (`term_clean_app`): the same lists.
  factory CleanResult.fromJson(Map<String, dynamic> m) => CleanResult(
        terms: CleanFound.list(m['terms']),
        saved: CleanFound.list(m['saved']),
        closed: CleanFound.list(m['closed']),
        forgot: CleanFound.list(m['forgot']),
        skipped: CleanFound.list(m['skipped']),
      );

  /// The keys of all it did, the way to undo it ([HubClient.cleanUndo]).
  List<String> get doneKeys => [for (final f in [...closed, ...forgot]) f.key];
}

/// What `clean_undo` answered: the keys of the terminals opened again ([reopened]), those put back in the restore list
/// ([restored]), and those it could not bring back, each with the device's words ([failed]).
class CleanUndone {
  const CleanUndone({this.reopened = const [], this.restored = const [], this.failed = const []});
  final List<String> reopened, restored;
  final List<({String key, String error})> failed;

  /// The answer [m] of the hub (`terms_unclean`) or of this machine's service (`term_clean_undo_app`).
  factory CleanUndone.fromJson(Map<String, dynamic> m) {
    List<String> keysOf(Object? v) => [
          for (final x in (v is List ? v : const []).whereType<Map>())
            if (x['key'] is String) x['key'] as String,
        ];
    return CleanUndone(
      reopened: keysOf(m['reopened']),
      restored: keysOf(m['restored']),
      failed: [
        for (final x in (m['failed'] is List ? m['failed'] as List : const []).whereType<Map>())
          if (x['key'] is String) (key: x['key'] as String, error: _str(x['error']) ?? ''),
      ],
    );
  }

  /// How many came back.
  int get back => reopened.length + restored.length;
}

/// A kept terminal its device stopped opening again ([TermHost.stopped]): its id, name, when that stopped (Unix seconds)
/// and how many times it had been opened again. No directory or command.
class TermStopped {
  const TermStopped(this.id, this.name, {this.at = 0, this.n = 0});
  final String id, name;
  final int at, n;

  /// The key its records are under (the id without `term:pty:`).
  String get key => id.startsWith('term:pty:') ? id.substring('term:pty:'.length) : id;
}

/// A shell the device can open a text terminal with.
class TermShell {
  const TermShell(this.name, this.path, this.isDefault);
  final String name, path;
  final bool isDefault;
}

/// A device's terminal sessions as the hub last said; [off] means the device has them turned off.
class TermList {
  const TermList(this.id, {this.path, this.error, this.off = false, this.terms = const [], this.hosts = const []});
  final String id;
  final String? path, error;
  final bool off;
  final List<TermRow> terms;
  final List<TermHost> hosts;

  /// The device's own row.
  TermHost? get own => hosts.where((h) => h.host == null).firstOrNull;

  /// This list once its device keeps its terminal apps as [apps].
  TermList withApps(List<String> apps) => TermList(id, path: path, error: error, off: off, terms: terms, hosts: [
        for (final h in hosts)
          h.host == null
              ? TermHost(null,
                  launchers: apps,
                  ordered: true,
                  shells: h.shells,
                  saved: h.saved,
                  records: h.records,
                  stopped: h.stopped,
                  adopt: h.adopt,
                  clean: h.clean)
              : h,
      ]);
}

int _int(Object? v) => v is num ? v.toInt() : 0;
int? _next(Object? v) => v is num ? v.toInt() : null;
String? _str(Object? v) => v is String ? v : null;

/// What a row says of a question that may be let through beyond once (approve-tier spec §3.9): its project's name, where
/// the project may be (none for the Host Agent terminal: the session only).
class TermTier {
  const TermTier({this.project});
  final String? project;

  static TermTier? parse(Object? v) =>
      v is Map ? TermTier(project: switch (v['project']) { String s when s.isNotEmpty => s, _ => null }) : null;
}

/// A `TermList` as a device (or this machine's service, `term_watch`) sends it; [fallbackId] when it carries no `id`.
TermList termListFromJson(Map<String, dynamic> m, String fallbackId) {
  final id = '${m['id'] ?? fallbackId}';
  if (m['off'] == true) return TermList(id, off: true);
  if (m['error'] != null) return TermList(id, error: '${m['error']}');
  return TermList(
    id,
    path: _str(m['path']),
    terms: [
      for (final r in (m['terms'] as List? ?? const []).whereType<Map>())
        if (parseTermId('${r['id']}')?.backend == 'pty')
          TermRow('${r['id']}', '${r['name'] ?? ''}', '${r['command'] ?? ''}', _str(r['host']), _int(r['panes']),
            _int(r['attached']), _int(r['activity']), r['dead'] == true, r['unread'] == true,
            ps: termPs(r['ps'], rawMsg: _plainCard(r['card'])), title: switch (r['title']) { String s when s.isNotEmpty => s, _ => null },
            fg: switch (r['fg']) { String s when s.isNotEmpty => s, _ => null }, shell: switch (r['shell']) { bool b => b, _ => null },
            reply: r['reply'] == true, by: TermBy.parse(r['by']), files: _int(r['files']), hostAgent: r['host_agent'] == true,
            keep: r['keep'] == true, adopted: r['adopted'] == true, card: TermCard.parse(r['card']), notes: TermNote.parse(r['notes']),
            first: switch (r['first']) { String s when s.isNotEmpty => s, _ => null }, started: _int(r['started']),
            ai: aiRunOfRow(r['ai'], r['fg']), need: switch (r['need']) { String s when s.isNotEmpty => s, _ => null },
            projects: [for (final p in (r['projects'] is List ? r['projects'] as List : const [])) if (p is String && p.isNotEmpty) p],
            risk: r['risk'] == true, externalRound: r['external_round'] == true, restarted: _int(r['restarted']),
            tier: TermTier.parse(r['tier'])),
    ],
    hosts: [
      for (final h in (m['hosts'] as List? ?? const []).whereType<Map>())
        if (h['host'] == null)
          TermHost(null,
              launchers: [for (final l in (h['launchers'] as List? ?? const [])) if (l is String) l],
              ordered: h['ordered'] is bool ? h['ordered'] as bool : null,
              shells: h['shells'] is List
                  ? [
                      for (final x in (h['shells'] as List).whereType<Map>())
                        if (x['name'] is String && x['path'] is String) TermShell(x['name'], x['path'], x['default'] == true),
                    ]
                  : null,
              saved: [
                for (final x in (h['saved'] as List? ?? const []).whereType<Map>())
                  if (x['key'] is String && x['name'] is String)
                    TermSaved(x['key'], x['name'], prog: _str(x['prog']), saved: _int(x['saved']), boot: x['boot'] == true),
              ],
              records: TermTally.parse(h['records']),
              stopped: [
                for (final x in (h['stopped'] as List? ?? const []).whereType<Map>())
                  if (x['id'] is String && x['name'] is String) TermStopped(x['id'], x['name'], at: _int(x['at']), n: _int(x['n'])),
              ],
              adopt: h['adopt'] == true,
              clean: h['clean'] == true),
    ],
  );
}

class HubSession {
  const HubSession(this.sid, this.id, this.app, this.path, {this.port, this.token});
  final Object sid;
  final String id;
  final String app;
  final String path;

  /// Embedded sessions only: the local port the GUI connects to, and the one-time token.
  final int? port;
  final String? token;
}

/// The hub's level of its link to the relay (spec 2026-11-14-rapp-network-status §3.4).
enum NetLevel { strong, ok, weak, down }

/// The hub's last `net` event: the link to the relay, measured.
class NetStatus {
  const NetStatus(this.level, this.rttMs, this.loss, {this.error, this.retryInMs});
  final NetLevel level;

  /// While [level] is down: why the relay cannot be reached (the hub's last dial or enroll failure, `no reply`), and
  /// how long until its next dial. Null from an older hub.
  final String? error;
  final int? retryInMs;

  /// The round trip to the relay; null when nothing answered lately.
  final int? rttMs;

  /// Lost share, 0 to 1.
  final double loss;

  @override
  bool operator ==(Object other) =>
      other is NetStatus &&
      other.level == level &&
      other.rttMs == rttMs &&
      other.loss == loss &&
      other.error == error &&
      other.retryInMs == retryInMs;

  @override
  int get hashCode => Object.hash(level, rttMs, loss, error, retryInMs);

  @override
  String toString() => 'NetStatus($level, $rttMs, $loss)';
}

/// The hub's `access` event (iOS, where the hub owns `service.json`): the relay, whether a key is set, and the
/// name this device introduces itself with. The key itself never comes back.
class HubAccess {
  const HubAccess(this.relay, this.hasKey, this.name);
  final String? relay;
  final bool hasKey;
  final String name;

  static HubAccess fromJson(Map<String, dynamic> m) =>
      HubAccess(m['relay'] is String ? m['relay'] as String : null, m['has_key'] == true, '${m['name'] ?? ''}');

  @override
  bool operator ==(Object other) =>
      other is HubAccess && other.relay == relay && other.hasKey == hasKey && other.name == name;

  @override
  int get hashCode => Object.hash(relay, hasKey, name);

  @override
  String toString() => 'HubAccess($relay, $hasKey, $name)';
}

/// The app lock as the hub says it (`lock`): [state] is none | skipped | locked | waiting | broken, [owner] is
/// mine | public | skipped (null: none set).
class LockStatus {
  const LockStatus({
    required this.state,
    this.owner,
    this.fails = 0,
    this.waitSecs = 0,
    this.lockAfterSecs = 0,
    this.idleAfterSecs = 0,
    this.quick = false,
    this.public = false,
    this.wipeNeeded = false,
    String? warn,
    this.warnCode,
    this.warnArgs,
  }) : // A named parameter cannot be private: [warn] is the getter that says it in the app's language.
       // ignore: prefer_initializing_formals
       _warn = warn;

  factory LockStatus.fromJson(Map<String, dynamic> m) => LockStatus(
        state: '${m['state'] ?? 'none'}',
        owner: m['owner'] is String ? m['owner'] as String : null,
        fails: m['fails'] is int ? m['fails'] as int : 0,
        waitSecs: m['wait_secs'] is int ? m['wait_secs'] as int : 0,
        lockAfterSecs: m['lock_after_secs'] is int ? m['lock_after_secs'] as int : 0,
        idleAfterSecs: m['idle_after_secs'] is int ? m['idle_after_secs'] as int : 0,
        quick: m['quick'] == true,
        public: m['public'] == true,
        wipeNeeded: m['wipe_needed'] == true,
        warn: m['warn'] is String ? m['warn'] as String : null,
        warnCode: m['warn_code'] is String ? m['warn_code'] as String : null,
        warnArgs: m['warn_args'],
      );

  final String state;
  final String? owner;
  final int fails;
  final int waitSecs;

  /// Seconds away before the app locks; 0 with no lock.
  final int lockAfterSecs;

  /// Seconds open with no input before the app locks; 0 with no lock (or a hub from before it).
  final int idleAfterSecs;

  /// Face or fingerprint may open it.
  final bool quick;

  /// The public-computer mark is set on this device.
  final bool public;

  /// A public device whose last run ended without its wipe (killed, crashed): wipe before anything else.
  final bool wipeNeeded;

  /// A reminder about the password just set (「这么短的密码容易被试出来」), in the app's language when it came with its
  /// code; null if none.
  String? get warn => _warn == null ? null : serviceWordNow(warnCode, argsOf(warnArgs)) ?? _warn;
  final String? _warn;

  /// [warn]'s `warn_code` and `warn_args` (i18n spec §2.3); null from an older hub.
  final String? warnCode;
  final Object? warnArgs;
}

/// The answer of a lock change (`lock_done`): [ok] false is a wrong password (counted, as on the lock screen) or a
/// wait; [wipe] the fifth wrong one on a public device. [status] is the lock after it.
class LockDone {
  const LockDone(this.ok, this.status, {String? warn, this.warnCode, this.warnArgs, this.wipe = false})
      : // As [LockStatus]: [warn] is the getter.
        // ignore: prefer_initializing_formals
        _warn = warn;

  factory LockDone.fromJson(Map<String, dynamic> m) => LockDone(
        m['ok'] == true,
        LockStatus.fromJson(m['status'] is Map ? Map<String, dynamic>.from(m['status'] as Map) : const {}),
        warn: m['warn'] is String ? m['warn'] as String : null,
        warnCode: m['warn_code'] is String ? m['warn_code'] as String : null,
        warnArgs: m['warn_args'],
        wipe: m['wipe'] == true,
      );

  final bool ok;

  /// The wipe is due (the wipe flow takes it from here).
  final bool wipe;
  final LockStatus status;

  /// As [LockStatus.warn].
  String? get warn => _warn == null ? null : serviceWordNow(warnCode, argsOf(warnArgs)) ?? _warn;
  final String? _warn;
  final String? warnCode;
  final Object? warnArgs;
}

/// What a password (or a face / fingerprint) came to (`lock_checked`): [result] is open | wrong | waiting | wipe | broken |
/// not_allowed. [left] is how many more wrong ones until the wait (or, on a public device, the wipe); [waitSecs] how long
/// to wait. [wiped]: the hub itself wiped (a phone); on a PC the GUI hands a `wipe` over to `rapp wipe --yes`.
class LockChecked {
  const LockChecked(this.result, {this.left, this.waitSecs, this.wiped = false, this.failed = const []});

  factory LockChecked.fromJson(Map<String, dynamic> m) => LockChecked(
        '${m['result']}',
        left: m['left'] is int ? m['left'] as int : null,
        waitSecs: m['wait_secs'] is int ? m['wait_secs'] as int : null,
        wiped: m['wiped'] == true,
        failed: [for (final f in (m['failed'] as List? ?? const [])) '$f'],
      );

  final String result;
  final int? left;
  final int? waitSecs;
  final bool wiped;

  /// What a wipe by the hub could not delete.
  final List<String> failed;

  bool get open => result == 'open';
}

class _Pending {
  _Pending(this.event);
  final String event; // the reply event that resolves this request
  final completer = Completer<Map<String, dynamic>>();
}

typedef PortMap = ({String id, int port, int local, String? kind});

/// Where this device reaches the center service (rapp-center) through a share: the one with the smallest device id (the ids are
/// fixed-width). Null when no share is of that kind.
String? stateUrlFromPorts(List<PortMap> maps) {
  final best = stateMapOf(maps);
  return best == null ? null : 'http://localhost:${best.local}';
}

/// The share of the center service (rapp-center) this device uses: the `state` one with the smallest device id; null if none.
PortMap? stateMapOf(List<PortMap> maps) {
  PortMap? best;
  for (final p in maps) {
    if (p.kind != 'state') continue;
    if (best == null || p.id.compareTo(best.id) < 0) best = p;
  }
  return best;
}

class HubClient extends ChangeNotifier implements ServiceSwitchApi {
  HubClient(this._t) {
    _sub = _t.lines.listen(_onLine, onDone: _onDone);
  }

  HubTransport _t;
  late StreamSubscription<String> _sub;

  /// Starts a hub again after this one exits by itself (awake spec §3.2 A): not after [shutdown], not for [restart].
  /// Null: a hub that exits stays down ([alive] false), as before.
  FutureOr<HubTransport> Function()? respawn;

  /// The wait before the [n]th start in a row (0 the first): 1, 2, 4, 8, 16, then 30 s.
  static Duration respawnDelay(int n) => Duration(seconds: n >= 5 ? 30 : 1 << n);

  /// A hub that stayed up this long starts the waits over.
  static const respawnSteady = Duration(seconds: 60);

  @visibleForTesting
  Duration Function(int n) respawnWait = respawnDelay;

  bool _closing = false;
  /// The lines of the hub now running ended.
  bool _ended = false;
  int _respawns = 0;
  Timer? _respawnTimer;
  DateTime _upSince = DateTime.now();

  /// The relay said this device's id is taken (once per hub run; mobile only, where the hub is in the app).
  void Function(String id)? onIdTaken;
  final _pending = <int, _Pending>{};
  final _sessions = <Object, HubSession>{};
  var _nextReq = 1;

  List<HubHost> hosts = const [];

  /// A `hosts` list has come: an empty [hosts] means no devices, not one not asked yet.
  bool hostsKnown = false;

  /// This app's own fingerprint and device name, from the last `hosts` event that carried them.
  String? meFp;
  String? meName;

  /// The share maps of the last `ports` event (the whole list each time); `kind` is `state` for the center service (rapp-center).
  List<PortMap> portMaps = const [];
  bool alive = true;

  /// The hub's rApp version (the same install as this GUI), from its `hosts` events; null until
  /// one carries it.
  String? version;

  /// Last error not tied to a request (or the hub dying).
  String? lastError;

  /// The client's exit reason per closed session; the reader removes it.
  final closeReasons = <Object, String>{};

  List<HubSession> get sessions => List.unmodifiable(_sessions.values);

  /// The link to the relay as last pushed; null when no relay is set or nothing is known yet.
  NetStatus? net;

  /// The devices the user folded on 全景 (SF-261212-11), as the hub was last told: it dials none of them by itself, and
  /// what is pushed about them is not kept here.
  Set<String> get folded => _folded;
  Set<String> _folded = const {};

  /// Folds exactly [ids]. The hub hears it before any command sent after this one; what was kept of a device just
  /// folded goes, so nothing shows its old state. A hub started again ([restart]) is told first thing.
  void fold(Set<String> ids) {
    _folded = Set.unmodifiable(ids);
    bool gone(String id, Object? _) => _folded.contains(id);
    termLists.removeWhere(gone);
    loads.removeWhere(gone);
    components.removeWhere(gone);
    aiUsage.removeWhere(gone);
    labels.removeWhere(gone);
    screens.removeWhere(gone);
    hostPaths.removeWhere(gone);
    componentsOld.removeAll(_folded);
    aiUsageGone.removeAll(_folded);
    aiUsageOld.removeAll(_folded);
    labelsUnsupported.removeAll(_folded);
    _labelsAfresh.removeAll(_folded);
    _presence.removeWhere((p) => _folded.contains(p.id));
    _paths.removeWhere((p) => _folded.contains(p.id));
    _sendFolded();
    notifyListeners();
  }

  void _sendFolded() => _send({'cmd': 'folded', 'ids': [..._folded]..sort()});

  /// What a device pushes about itself, or the hub about it: not kept for a [folded] one. An answer to a request still
  /// answers it (below the switch in [_onLine]).
  static const _aboutDevice = {'presence', 'path', 'screen', 'terms', 'load', 'components', 'ai_usage', 'labels'};

  /// Asks the hub for the `net` event as it stands (sent once the GUI is attached, §7).
  void askNet() => _send({'cmd': 'net'});

  /// Starts or stops the hub asking the relay whether host [id] came online (§5.3 rule 3); no reply.
  void watch(String id, bool on) => _send({'cmd': 'watch', 'id': id, 'on': on});

  /// A session's path looks broken: the hub probes the relay now.
  void netSuspect() => _send({'cmd': 'net_suspect'});

  /// The app came back or the network changed (Wi-Fi, cellular): the hub takes a new UDP socket and asks
  /// every device and the relay again at once; no reply.
  void netChanged() => _send({'cmd': 'net_changed'});

  Future<List<HubHost>> refreshHosts() async {
    await _request({'cmd': 'hosts'}, 'hosts');
    return hosts;
  }

  Future<HubHost> addHost(String id, String password) async {
    final m = await _request({'cmd': 'add_host', 'id': id, 'password': password}, 'host_added');
    return HubHost('${m['id'] ?? id}', '${m['name'] ?? ''}');
  }

  /// The device a connect string names; nothing is dialed. Throws `no connect string`, `connect string incomplete` or
  /// `connect string too new`.
  Future<HubHost> readConnect(String text) async {
    final m = await _request({'cmd': 'read_connect', 'text': text}, 'connect_read');
    return HubHost('${m['id'] ?? ''}', '${m['name'] ?? ''}');
  }

  /// Adds the device a connect string names. Throws `connect unreachable`, `connect saved before`, or
  /// words ending in `bad password`.
  Future<HubHost> addConnect(String text) async {
    final m = await _request({'cmd': 'add_connect', 'text': text}, 'host_added');
    return HubHost('${m['id'] ?? ''}', '${m['name'] ?? ''}');
  }

  /// Logs this device in to the saved host [id] with the host's own password (device-password spec §5.5).
  /// The hub sends no fresh presence on success: re-read the host after it. A refusal throws its words
  /// (`bad password`, ...).
  Future<void> loginHost(String id, String password) async {
    await _request({'cmd': 'login_host', 'id': id, 'password': password}, 'logged_in');
  }

  Future<List<HubHost>> removeHost(String id) async {
    await _request({'cmd': 'remove_host', 'id': id}, 'hosts');
    return hosts;
  }

  /// Changes the name this device introduces itself with, in the running hub only (the app keeps it in
  /// `service.json` itself). A refusal (`bad name`) is thrown with its words.
  Future<void> setName(String name) => _request({'cmd': 'set_name', 'name': name}, 'name_set');

  /// Points the hub at a moved data dir's `local/` (re-reads hosts.json).
  Future<void> setHome(String localDir) => _request({'cmd': 'set_home', 'dir': localDir}, 'home_set');

  /// The last `access` event; null until one arrived.
  HubAccess? lastAccess;

  /// The last 4 characters of the key [setAccess] saved in this run, for 本机's 显示; never the whole key.
  String? keyTail;

  /// The app lock as it stands. The password commands below never log or keep the password.
  Future<LockStatus> lockStatus() async => LockStatus.fromJson(await _request({'cmd': 'lock_status'}, 'lock'));

  /// First setup, only where no lock is set (else a [HubException] `锁已经设过了`): [owner] is mine | public | skipped ([pin] null
  /// for skipped). Throws `too short` / `too long` when the password breaks the rules.
  Future<LockStatus> lockSetup(String owner, String? pin) async =>
      LockStatus.fromJson(await _request({'cmd': 'lock_setup', 'owner': owner, 'pin': ?pin}, 'lock'));

  /// Counts a wrong password; each call is one try.
  Future<LockChecked> lockCheck(String pin) async =>
      LockChecked.fromJson(await _request({'cmd': 'lock_check', 'pin': pin}, 'lock_checked'));

  /// Face or fingerprint passed: does not count as a try.
  Future<LockChecked> lockQuickPassed() async => LockChecked.fromJson(await _request({'cmd': 'lock_quick_passed'}, 'lock_checked'));

  /// The four below answer a [LockDone]: `ok` false is a wrong password or a wait; the new status is in it.
  Future<LockDone> lockChange(String oldPin, String newPin) async =>
      LockDone.fromJson(await _request({'cmd': 'lock_change', 'old': oldPin, 'new': newPin}, 'lock_done'));

  Future<LockDone> lockOff(String pin) async => LockDone.fromJson(await _request({'cmd': 'lock_off', 'pin': pin}, 'lock_done'));

  Future<LockDone> lockOwner(String owner, String pin) async =>
      LockDone.fromJson(await _request({'cmd': 'lock_owner', 'owner': owner, 'pin': pin}, 'lock_done'));

  Future<LockDone> lockQuick(bool on, String pin) async =>
      LockDone.fromJson(await _request({'cmd': 'lock_quick', 'on': on, 'pin': pin}, 'lock_done'));

  /// Wipes this device (the app on a phone; a PC refuses: it goes through `rapp wipe`). The list is what could not be
  /// deleted; empty is done.
  Future<List<String>> wipe() async {
    final m = await _request({'cmd': 'wipe'}, 'wiped');
    return [for (final f in (m['failed'] as List? ?? const [])) '$f'];
  }

  /// The relay and key state as the hub reads `service.json` (iOS only; elsewhere the service owns them).
  Future<HubAccess> access() async => HubAccess.fromJson(await _request({'cmd': 'access'}, 'access'));

  /// Saves [relay] and [key] in `service.json` and dials again; the hub's refusal (`missing relay`, `bad key`) is
  /// thrown with its words.
  Future<HubAccess> setAccess(String relay, String key) async {
    final a = HubAccess.fromJson(await _request({'cmd': 'set_access', 'relay': relay, 'key': key}, 'access'));
    final k = key.trim();
    keyTail = k.length <= 4 ? null : k.substring(k.length - 4);
    return a;
  }

  /// Pauses or resumes the hub's presence probe (iOS in the background); no reply.
  void pausePresence(bool paused) => _send({'cmd': 'presence', 'paused': paused});

  /// [fresh]: over a new connection to [id], not the one there is, with all that is watched there asked for again.
  Future<AppList> apps(String id, {bool fresh = false}) async {
    final m = await _request({'cmd': 'apps', 'id': id, if (fresh) 'fresh': true}, 'apps');
    final list = (m['apps'] as List? ?? const [])
        .whereType<Map>()
        .map((a) => HubApp('${a['app']}', guiAppName('${a['app']}', '${a['name'] ?? a['app']}'), displays: [
              if (a['displays'] is List)
                for (final d in a['displays'] as List) ?RemoteDisplay.fromJson(d),
            ]))
        .toList();
    final perms = m['permissions'];
    return AppList('${m['id'] ?? id}', '${m['path'] ?? ''}', list,
        permissions: perms is Map ? Map<String, dynamic>.from(perms) : null,
        capabilities: m['capabilities'] is Map ? Map<String, dynamic>.from(m['capabilities']) : null,
        version: _word(m['version']),
        os: _word(m['os']),
        resident: _word(m['resident']),
        prelogin: m['prelogin'] == true);
  }

  /// The apps installed on host [id], running or not; ask only a host whose capabilities carry `installed`.
  Future<List<InstalledApp>> installed(String id) async {
    final m = await _request({'cmd': 'installed', 'id': id}, 'installed');
    int n(Object? v) => v is int ? v : 0;
    return [
      for (final a in (m['apps'] as List? ?? const []).whereType<Map>())
        if (a['app'] case final String app when app.isNotEmpty)
          InstalledApp(app, guiAppName(app, '${a['name'] ?? app}'), uses: n(a['uses']), last: n(a['last'])),
    ];
  }

  /// The 日志 screen's query, on this machine or on host [id]. An old peer answers `unknown op`.
  Future<LogPage> logs({String? id, required LogQuery query}) async =>
      LogPage.fromJson(await _request({'cmd': 'logs', 'id': ?id, ...query.toJson()}, 'logs'));

  /// Each device's latest terminal list, from a `terms` answer or the watch stream.
  final termLists = <String, TermList>{};

  Future<TermList> terms(String id) async {
    final m = await _request({'cmd': 'terms', 'id': id}, 'terms');
    return termLists[id] ?? termListFromJson(m, id);
  }

  /// The project canvas (canvas spec §9, D27): the scene of [bundle] and [records] in project [scope] at [now] (Unix
  /// seconds), derived on this device; `{scene, problems}`.
  Future<Map<String, dynamic>> canvasDerive({
    required Map<String, Object?> bundle,
    required List<Map<String, Object?>> records,
    required String scope,
    required int now,
  }) =>
      _canvas({'cmd': 'canvas_derive', 'bundle': bundle, 'records': records, 'scope': scope, 'now': now});

  /// What changes from scene [prev] to scene [next]: `{patch}`.
  Future<Map<String, dynamic>> canvasDiff(Map<String, Object?> prev, Map<String, Object?> next) =>
      _canvas({'cmd': 'canvas_diff', 'prev': prev, 'next': next});

  /// Device [id]'s canvases of [project]: `{id, canvas_dir, canvases}`; `{id, unsupported: true}` from an older device.
  /// A refusal (`no_dir`, `offline`…) is thrown as a [HubException] in its words; so are the three below.
  Future<Map<String, dynamic>> canvasList(String id, String project) =>
      _canvas({'cmd': 'canvas_list', 'id': id, 'project': project});

  /// The files canvas [file] is drawn from, in one package: `{id, digest, bundle}`, or `{id, digest, unchanged: true}`
  /// when [digest] is still theirs.
  Future<Map<String, dynamic>> canvasFiles(String id, String project, String file, {String? digest}) =>
      _canvas({'cmd': 'canvas_files', 'id': id, 'project': project, 'file': file, 'digest': ?digest});

  /// One file of [project]'s repo on device [id]: `{id, path, size, data}` (`data` in base64).
  Future<Map<String, dynamic>> projectFile(String id, String project, String path) =>
      _canvas({'cmd': 'project_file', 'id': id, 'project': project, 'path': path});

  /// Moves or resizes container [node] of canvas [file]: `{id, digest}` after the write.
  Future<Map<String, dynamic>> canvasPlace(String id, String project, String file, String node, int x, int y, int width, int height) =>
      _canvas({
        'cmd': 'canvas_place', 'id': id, 'project': project, 'file': file, 'node': node,
        'x': x, 'y': y, 'width': width, 'height': height,
      });

  /// 项目经理 (ctx-project-pm): each project's manager in the center service's `context` document [data], project id →
  /// device id, read by the same code as `rapp ctx pm`.
  Future<Map<String, String>> ctxPmRead(Object? data) async {
    final m = await _request({'cmd': 'ctx_pm_read', 'data': data}, 'ctx_pm_read');
    final pms = m['pms'];
    return {
      if (pms is Map)
        for (final e in pms.entries)
          if (e.key is String && e.value is String) e.key as String: e.value as String,
    };
  }

  /// [data] with [project]'s manager set to [device] (null: removed), checked as `rapp ctx pm` checks it: a device id,
  /// and this computer ([own]) or one the center service lists for the key ([known]). The document to write back, or
  /// why not (`bad_id`, `not_same_key`).
  Future<({Object? data, String? refused})> ctxPmChange(Object? data,
      {required String project, required String? device, String? own, required Iterable<String> known}) async {
    final m = await _request({
      'cmd': 'ctx_pm_change',
      'data': data,
      'project': project,
      'device': device,
      'own': ?own,
      'known': [...known],
    }, 'ctx_pm_change');
    final refused = m['refused'];
    return (data: m['data'], refused: refused is String ? refused : null);
  }

  /// 畅想家 (host roles and maze spec §4): the device id `ctx_pm_read` says is in `free.gardener`; null when there is
  /// none, or the hub is older than the gardener.
  Future<String?> ctxGardenerRead(Object? data) async {
    final m = await _request({'cmd': 'ctx_pm_read', 'data': data}, 'ctx_pm_read');
    final g = m['gardener'];
    return g is String ? g : null;
  }

  /// [data] with 畅想家 set to [device] (null: removed), checked as `rapp ctx pm free` checks it. The document to write
  /// back, or why not (`bad_id`, `not_same_key`).
  Future<({Object? data, String? refused})> ctxGardenerChange(Object? data,
      {required String? device, String? own, required Iterable<String> known}) async {
    final m = await _request({
      'cmd': 'ctx_gardener_change',
      'data': data,
      'device': device,
      'own': ?own,
      'known': [...known],
    }, 'ctx_gardener_change');
    final refused = m['refused'];
    return (data: m['data'], refused: refused is String ? refused : null);
  }

  /// 圆桌的电视 (rt-ios-tv-speak): what the center service's `tv` document [data] has on, as `rapp tv now --json`
  /// says it without `play` and `why` (`answer`), and the source on now (`src`, null for the meeting), by the same code
  /// as `rapp tv` (rust/hub/src/tv.rs). [names]: a device's Host's name, for `by`.
  /// What of [text] a Host's voice reads out (speak-clean, rust/hub/src/speak.rs): `rapp speak`'s own rules; empty when
  /// nothing is left to read.
  Future<String> speakClean(String text) async {
    final r = await _request({'cmd': 'speak_clean', 'text': text}, 'speak_clean');
    final t = r['text'];
    if (t is! String) throw HubException('speak_clean: no text');
    return t;
  }

  Future<Map<String, dynamic>> tvNow(Object? data, Map<String, String> names) =>
      _request({'cmd': 'tv_now', 'data': data, 'names': names}, 'tv_now');

  /// [data] switched by the owner on this phone (rust/hub/src/tv.rs): [action] `show` the channel [name] (by [device],
  /// this phone's id when known), or `meeting` (only while what is on is switch [ifSeq], when given). The answer has
  /// `data` to write back when `changed`, and `tv`, the listing; or `refused` (`no channel`).
  Future<Map<String, dynamic>> tvChange(Object? data,
          {required String action, String? name, int? ifSeq, String? device, Map<String, String> names = const {}}) =>
      _request({
        'cmd': 'tv_change',
        'data': data,
        'action': action,
        'name': ?name,
        'if_seq': ?ifSeq,
        'device': ?device,
        'names': names,
      }, 'tv_change');

  /// A canvas command, answered by the event of its own name; the reply without `event` and `req`.
  Future<Map<String, dynamic>> _canvas(Map<String, dynamic> cmd) async {
    final m = await _request(cmd, cmd['cmd'] as String);
    return {...m}
      ..remove('event')
      ..remove('req');
  }

  /// Each online device's load from its watch (device-load spec §10); a device that went offline, is too old, has
  /// 系统资源 switched off or is removed has none. Never a stale number: `gone`, `unsupported`, `off` and a stream
  /// `error` drop it (a watch that just stops sending is [MainState.columnLoad]'s to leave out).
  final loads = <String, DeviceLoad>{};

  /// Each online device's components as its `watch_components` last listed them (components spec §8.2): the raw
  /// items (`id`, `name`, `on`, `status`, …). A device older than components has none here.
  final components = <String, List<Map<String, dynamic>>>{};

  /// Devices whose hub said `unsupported` to components: too old (版本太旧), with only 系统资源 as before.
  final componentsOld = <String>{};

  /// Asks device [id] for its components once; answers the list (also kept in [components]), or null when the
  /// device is too old ([componentsOld]). A failure is thrown.
  Future<List<Map<String, dynamic>>?> askComponents(String id) async {
    final m = await _request({'cmd': 'components', 'id': id}, 'components');
    _onComponents(id, m);
    notifyListeners();
    return components[id];
  }

  /// Switches component [component] of device [id] on or off, or sets its [config] (with the [rev] it was read at).
  /// The item as it now is replaces the kept one; a stale [config] comes back with `stale` and the newest item. The
  /// device's refusal (`not supported`: this device may not change it) is thrown with its words.
  /// The 「放行」 page of device [id] (exec-permission spec §4.3): what is open, and its recent audit lines.
  Future<TrustView> trust(String id) async => _trustOf(await _request({'cmd': 'trust', 'id': id}, 'trust'));

  /// Opens or closes [kind] on device [id], or marks it ([mark] `decline` or `regret`, then [open] is ignored; [of]:
  /// the regretted line's ts); the page as it is then.
  Future<TrustView> setTrust(String id, String kind, {required bool open, String? text, String? mark, int? of}) async =>
      _trustOf(await _request(
          {'cmd': 'set_trust', 'id': id, 'kind': kind, 'open': open, 'text': ?text, 'mark': ?mark, 'of': ?of}, 'trust'));

  /// Takes the rule [rule] of approve-tier away on device [id] (approve-tier spec §3.8); the page as it is then.
  Future<TrustView> setApprove(String id, String rule) async =>
      _trustOf(await _request({'cmd': 'set_approve', 'id': id, 'rule': rule}, 'trust'));

  TrustView _trustOf(Map<String, dynamic> m) {
    if (m['unsupported'] == true) return const TrustView(unsupported: true);
    final page = m['page'];
    if (page is! Map) return TrustView(failed: rootNow.hubClientNoAnswer);
    if (page['ok'] != true) return TrustView(failed: '${page['error'] ?? rootNow.hubClientNotDone}');
    return TrustView.parse(page.cast<String, Object?>());
  }

  Future<ComponentSet> setComponent(String id, String component,
      {bool? on, Map<String, dynamic>? config, int? rev}) async {
    final m = await _request(
        {'cmd': 'set_component', 'id': id, 'component': component, 'on': ?on, 'config': ?config, 'rev': ?rev},
        'set_component');
    final raw = m['component'];
    final item = ComponentItem.fromJson(raw);
    if (item == null || raw is! Map) throw HubException('bad reply');
    final list = components[id];
    if (list != null) {
      final i = list.indexWhere((c) => c['id'] == item.id);
      if (i >= 0) list[i] = raw.cast<String, dynamic>();
    }
    notifyListeners();
    return ComponentSet(item, stale: m['stale'] == true);
  }

  /// Each device's AI 用量 snapshot from its watch (device-tokens spec §11.1). A device that went offline (`gone`) keeps
  /// its last one, listed in [aiUsageGone], for 「离线 · 截至」 until this app restarts; switched off (`off`) or too old
  /// (`unsupported`, listed in [aiUsageOld]): none. A stream `error` keeps the last one (the hub retries).
  final aiUsage = <String, AiUsage>{};
  final aiUsageGone = <String>{};
  final aiUsageOld = <String>{};

  void _onAiUsage(String id, Map<String, dynamic> m) {
    if (m['off'] == true) {
      aiUsage.remove(id);
      aiUsageGone.remove(id);
    } else if (m['unsupported'] == true) {
      aiUsage.remove(id);
      aiUsageGone.remove(id);
      aiUsageOld.add(id);
    } else if (m['gone'] == true) {
      if (aiUsage.containsKey(id)) aiUsageGone.add(id);
    } else if (m['error'] == null) {
      aiUsage[id] = AiUsage.fromJson(m);
      aiUsageGone.remove(id);
      aiUsageOld.remove(id);
    }
  }

  /// Device [id]'s tasks active between [since] and [until] (Unix seconds), newest first. A device that does not
  /// trust this one with them refuses (`not supported`): thrown, like any failure.
  Future<List<AiTask>> aiUsageTasks(String id, {required int since, int? until}) async =>
      AiTask.listFrom((await _request({'cmd': 'ai_usage_tasks', 'id': id, 'since': since, 'until': ?until}, 'ai_usage_tasks'))['tasks']);

  /// Device [id]'s last [days] daily rows, newest first.
  Future<AiDaily> aiUsageDaily(String id, int days) async =>
      AiDaily.fromJson(await _request({'cmd': 'ai_usage_daily', 'id': id, 'days': days}, 'ai_usage_daily'));

  /// Has device [id] read its files again now; answers the snapshot after it (also kept in [aiUsage]).
  Future<AiUsage> aiUsageRefresh(String id) async =>
      AiUsage.fromJson(await _request({'cmd': 'ai_usage_refresh', 'id': id}, 'ai_usage'));

  /// Links ([on]) or unlinks [provider]'s quota on device [id] (Claude, agy); answers whether it is linked now.
  Future<bool> aiUsageLink(String id, String provider, bool on) async =>
      (await _request({'cmd': 'ai_usage_link', 'id': id, 'provider': provider, 'on': on}, 'ai_usage_link'))['quota_link'] ==
      true;

  /// Clears device [id]'s AI usage history; answers the snapshot after it.
  Future<AiUsage> aiUsageClear(String id) async =>
      AiUsage.fromJson(await _request({'cmd': 'ai_usage_clear', 'id': id}, 'ai_usage'));

  /// Device [id]'s Host profile (`host_profile`, as `rapp host profile --json` prints it there); [avatar] is the tag of
  /// the picture already held, whose data then does not come again. Refusals (`component_off`, `old version`) are thrown.
  Future<Map<String, dynamic>> hostProfile(String id, {String? avatar}) =>
      _request({'cmd': 'host_profile', 'id': id, 'avatar': ?avatar}, 'host_profile');

  /// Device [id]'s Host settings (`host_get`, `host_set`, `host_init`). A stale `host_set` (`error: stale`, the newest file) and
  /// a `host_init` that stopped at a step (`steps`) are answers; other refusals (`old version`, …) are thrown.
  Future<Map<String, dynamic>> hostGet(String id) => _request({'cmd': 'host_get', 'id': id}, 'host_get');

  /// 安全巡检 on device [id] (security patrol plan 2026-12-30 「数据约定」): `sec_ls` — its findings of the last [days],
  /// the allow list and the status. Only the device that sums up has findings; another says who does in its status.
  Future<SecList> secLs(String id, {int? days}) async =>
      SecList.fromJson(await _request({'cmd': 'sec_ls', 'id': id, 'days': ?days}, 'sec_ls'));

  /// `sec_scan`: 现在查一次 on device [id], the one that sums up. One that does not (`not_summarizer`) or that is running
  /// already (`busy`) is an answer, whether the hub hands it on as the event or as its error.
  Future<SecScan> secScan(String id) async {
    try {
      return SecScan.fromJson(await _request({'cmd': 'sec_scan', 'id': id}, 'sec_scan'));
    } on HubException catch (e) {
      if (e.message == 'busy') return const SecScan(busy: true, error: 'busy');
      if (e.message != 'not_summarizer') rethrow;
      return SecScan(elsewhere: SecWho('', e.name ?? ''), error: e.message);
    }
  }

  /// `sec_act`: a button of finding [fid] on device [id] ([act]: `ok`, `quiet`, `mine`, `seen`; [days] for `ok`); the
  /// finding as it is then, when the reply has it.
  Future<SecFinding?> secAct(String id, String fid, String act, {int? days}) async =>
      SecFinding.fromJson((await _request({'cmd': 'sec_act', 'id': id, 'fid': fid, 'act': act, 'days': ?days}, 'sec_act'))['finding']);

  /// `push_reg` to device [id] (push spec §6): [body] is `{on, ticket?, key?, quiet?, tz?, muted?}`; `{on: false}` drops it.
  Future<void> pushReg(String id, Map<String, Object?> body) => _request({...body, 'cmd': 'push_reg', 'id': id}, 'push_reg');

  /// `push_open`: a tapped push's [r] opened with this phone's [key]: `{ok, device, term, seq}`, or `{ok: false}`.
  Future<Map<String, dynamic>> pushOpen(String key, String r) => _request({'cmd': 'push_open', 'key': key, 'r': r}, 'push_open');

  /// Android's background alerts (push spec §5): `{on, fg, quiet, tz, muted}`. While on and not in front the hub says
  /// [pushDue].
  Future<void> alerts(Map<String, Object?> body) => _request({...body, 'cmd': 'alerts'}, 'alerts');

  /// `push_due {id, n, term, seq}` as the hub says them, and `sec_due {n}` (the security check's 高 count, plan 「安卓」).
  Stream<Map<String, dynamic>> get pushDue => _pushDue.stream;
  final _pushDue = StreamController<Map<String, dynamic>>.broadcast();
  Future<Map<String, dynamic>> hostSet(String id, Map<String, dynamic> body) =>
      _request({...body, 'cmd': 'host_set', 'id': id}, 'host_set');
  Future<Map<String, dynamic>> hostInit(String id, Map<String, dynamic> body) =>
      _request({...body, 'cmd': 'host_init', 'id': id}, 'host_init');

  /// Device [id]'s Host `host_act` (apply-now spec §6.1): its answer keeps `ok` (false: did not take effect, with
  /// `error`); a refusal (`old version`, `component_off`, `offline`) is thrown.
  Future<Map<String, dynamic>> hostAct(String id, Map<String, dynamic> body) =>
      _request({...body, 'cmd': 'host_act', 'id': id}, 'host_act');

  /// Device [id]'s Host's scheduled jobs (`host_cron`, cron spec §7): the job is `job`, as `id` is the device's.
  Future<Map<String, dynamic>> hostCron(String id, Map<String, dynamic> body) =>
      _request({...body, 'cmd': 'host_cron', 'id': id}, 'host_cron');

  /// `rapp chat` on device [id] (`chat`, round-table spec §7): [act] is `ls`, `log`, `seen`, `seat`, `say` or `stop`, [args] the
  /// command's fields. An answer that did not go through (`blocked` with its `ask`, `working`, `no host`) keeps its `ok`;
  /// a refusal (`old version`, `offline`, `password required`) is thrown.
  Future<Map<String, dynamic>> chat(String id, String act, Map<String, Object?> args) =>
      _request({...args, 'cmd': 'chat', 'id': id, 'act': act}, 'chat');

  /// Device [id]'s 资源诊断 (`diag`, SF-261211-01 design §8): its answer keeps `ok` and `error` (`no_tool`,
  /// `not_supported`…); a refusal (`old version`, `unknown op`, `offline`, `not trusted`) is thrown.
  Future<Map<String, dynamic>> diag(String id, Map<String, dynamic> body) =>
      _request({...body, 'cmd': 'diag', 'id': id}, 'diag');

  /// Device [id]'s load once, as the hub answers `load` (`ok` stripped); [top] asks for the process list too. The
  /// device's refusal (`unknown op`, `no data`) is thrown.
  Future<Map<String, dynamic>> loadNow(String id, {bool top = false}) =>
      _request({'cmd': 'load', 'id': id, if (top) 'top': true}, 'load');

  /// Opens a text terminal window on device [id] running [shell] (the device's default when null, and an old device
  /// is sent none) in terminal app [app]; answers the new term id. [from]: the terminal it is opened beside (its
  /// directory and shell, its window); an old device ignores it. [labelFrom]: a terminal that is gone, whose label
  /// the new one takes over. [onInstead] is told [app] when the terminal came up in Terminal, as macOS there refuses
  /// rApp control of [app].
  Future<String> openTerm(String id,
      {String? shell, required String app, String? from, String? labelFrom, void Function(String app)? onInstead}) async {
    final m = await _request(
        {'cmd': 'open_term', 'id': id, 'shell': ?shell, 'app': app, 'from': ?from, 'label_from': ?labelFrom},
        'term_created');
    if (m['instead_of'] case final String refused) onInstead?.call(refused);
    return '${m['term']}';
  }

  /// Each device's session labels, as its watch last pushed them; none yet for a device whose table has not come.
  final labels = <String, LabelTable>{};

  /// Devices that predate labels: no label can be shown or changed there.
  final labelsUnsupported = <String>{};

  /// Devices whose next table is taken whatever its rev (their watch ended: the device may have started over).
  final _labelsAfresh = <String>{};

  /// Labels session [app] of device [id]; both empty clears it. The device's refusal is thrown with its words.
  Future<void> setLabel(String id, String app, {required String title, required String note}) =>
      _request({'cmd': 'set_label', 'id': id, 'app': app, 'title': title, 'note': note}, 'label_set');

  /// Clears session [app]'s label on device [id].
  Future<void> resetLabel(String id, String app) => _request({'cmd': 'reset_label', 'id': id, 'app': app}, 'label_reset');

  /// 看一眼 (peek spec): what [app] on device [id] is doing, for a card of it not open here. [rules]: the state-rules
  /// pack this app would send it (JSON), '' for none. The `peek` event: `in_use` `{name, id}`, `state` (the host's
  /// report, JSON text), neither when nothing was learned, or `unsupported` from an older device.
  Future<Map<String, dynamic>> peek(String id, String app, String rules) =>
      _request({'cmd': 'peek', 'id': id, 'app': app, if (rules.isNotEmpty) 'rules': rules}, 'peek');

  void _onLabels(Map<String, dynamic> m) {
    final id = m['id'];
    if (id is! String) return;
    if (m['unsupported'] == true) {
      labelsUnsupported.add(id);
      labels.remove(id);
      return;
    }
    if (m['labels'] == null) {
      // The watch ended (it is retried): what was shown stays until the next table.
      _labelsAfresh.add(id);
      return;
    }
    final t = LabelTable.fromJson(m);
    final had = labels[id];
    // An older table is a late one, unless the watch started over (`first`: the device may have a fresh file).
    if (had != null && t.rev < had.rev && m['first'] != true && !_labelsAfresh.contains(id)) return;
    _labelsAfresh.remove(id);
    labelsUnsupported.remove(id);
    labels[id] = t;
  }

  /// Answers session [term] of device [id] without opening a view: [seq] is the question's number, [text] and [keys]
  /// are typed, [enter] presses Enter. The refusal is thrown with its word (`changed`, `typed`, `empty`...).
  Future<void> replyTerm(String id, String term,
      {int? seq, String? text, bool enter = false, List<String> keys = const []}) async {
    await _request({
      'cmd': 'reply_term',
      'id': id,
      'term': term,
      'seq': ?seq,
      'text': ?text,
      if (enter) 'enter': true,
      if (keys.isNotEmpty) 'keys': keys,
    }, 'term_replied');
  }

  /// Ends text terminal [term] of device [id] for good (its program too); the refusal is thrown with its words.
  /// Refreshes the device's list afterwards.
  Future<void> endTerm(String id, String term) async {
    await _request({'cmd': 'end_term', 'id': id, 'term': term}, 'term_ended');
    try {
      await terms(id);
    } catch (_) {}
  }

  /// Marks text terminal [term] of device [id] 外部风险, or with [off] takes the mark off (external-risk spec §3.2: from
  /// here it is a person's own tap, so the device does it at once); answers whether it is marked now. The refusal is
  /// thrown with its words (an old device: `unknown op`). Refreshes the device's list afterwards.
  Future<bool> riskTerm(String id, String term, {bool off = false}) async {
    final m = await _request({'cmd': 'risk_term', 'id': id, 'term': term, 'off': off}, 'term_risk');
    try {
      await terms(id);
    } catch (_) {}
    return m['risk'] is bool ? m['risk'] as bool : !off;
  }

  /// Hands text terminal [term] of device [id] to its Host, or with [off] takes it back (adopt-term spec §2.2: from here it
  /// is a person's own tap, so the device does it at once); answers whether it is handed over now. The refusal is thrown
  /// with its words (why that one may not go, in words for a person; `no host`, `adopt full`; an old device: `unknown op`).
  /// Refreshes the device's list afterwards.
  Future<bool> adoptTerm(String id, String term, {bool off = false}) async {
    final m = await _request({'cmd': 'adopt_term', 'id': id, 'term': term, 'off': off}, 'term_adopt');
    try {
      await terms(id);
    } catch (_) {}
    return m['adopted'] is bool ? m['adopted'] as bool : !off;
  }

  /// Reopens the saved text terminals [keys] of device [id] in terminal app [app]; answers the new term ids, in the
  /// order opened, with those that resumed the latest conversation. [keys] must be explicit (an empty list would make the hub wait for one terminal only). The device's
  /// refusal is thrown with its words. Refreshes the device's list afterwards.
  Future<RestoredTerms> restoreTerms(String id, List<String> keys, {required String app}) async {
    try {
      final m = await _request({'cmd': 'restore_terms', 'id': id, 'keys': keys, 'app': app}, 'terms_restored');
      final ids = [for (final x in (m['terms'] as List? ?? const [])) '$x'];
      final latest = [for (final x in (m['latest'] as List? ?? const [])) '$x'];
      if (m['error'] case final String e) throw RestoreStopped(e, ids, latest);
      return RestoredTerms(ids, latest);
    } finally {
      try {
        await terms(id);
      } catch (_) {}
    }
  }

  /// Forgets the saved text terminals [keys] of device [id] for good. Refreshes the device's list afterwards.
  Future<void> forgetTerms(String id, List<String> keys) async {
    await _request({'cmd': 'forget_terms', 'id': id, 'keys': keys}, 'terms_forgotten');
    try {
      await terms(id);
    } catch (_) {}
  }

  /// `clean_terms` on device [id] (term-clean spec §7.2). With [dry] it only looks and answers what it would close
  /// ([CleanResult.terms], [CleanResult.saved]). Without, it closes exactly the live ones [terms] (their ids) and takes
  /// exactly [keys] out of the restore list, those that are still empty; empty lists close nothing. The refusal is thrown
  /// with its words (an old device: `unknown op`). Refreshes the device's list after a close.
  Future<CleanResult> cleanTerms(String id, {bool dry = false, List<String> terms = const [], List<String> keys = const []}) async {
    final m = await _request(
        {'cmd': 'clean_terms', 'id': id, if (dry) 'dry': true else ...{'terms': terms, 'keys': keys}}, 'terms_clean');
    if (!dry) {
      try {
        await this.terms(id);
      } catch (_) {}
    }
    return CleanResult.fromJson(m);
  }

  /// `clean_undo` on device [id]: what a clean did to [keys] (those it closed and took away), undone. The refusal is
  /// thrown with its words. Refreshes the device's list afterwards.
  Future<CleanUndone> cleanUndo(String id, List<String> keys) async {
    try {
      return CleanUndone.fromJson(await _request({'cmd': 'clean_undo', 'id': id, 'keys': keys}, 'terms_unclean'));
    } finally {
      try {
        await terms(id);
      } catch (_) {}
    }
  }

  /// Parks text terminal [term] of device [id] (收起): its program ends, its record stays to resume. [force]: also when
  /// its program works or asks (else the device refuses with `busy` and its program's state, [HubException.state]; a
  /// `busy` with no state is a terminal that did not answer). The refusal is thrown with its words.
  /// Refreshes the device's list afterwards.
  Future<void> parkTerm(String id, String term, {bool force = false}) async {
    await _request({'cmd': 'park_term', 'id': id, 'term': term, if (force) 'force': true}, 'term_parked');
    try {
      await terms(id);
    } catch (_) {}
  }

  /// Resumes ended text terminal [term] (its key, or `term:pty:<key>`) of device [id] in terminal app [app]; answers
  /// its id and how its conversation was taken up (`id`, `latest`, `none`). The refusal (`live`, `busy`…) is
  /// thrown with its words. Refreshes the device's list afterwards.
  Future<({String term, String? convo})> resumeTerm(String id, String term, {required String app}) async {
    try {
      final m = await _request({'cmd': 'resume_term', 'id': id, 'term': term, 'app': app}, 'term_resumed');
      return (term: _str(m['term']) ?? term, convo: _str(m['convo']));
    } finally {
      try {
        await terms(id);
      } catch (_) {}
    }
  }

  /// A page of device [id]'s ended text terminals from row [from]: the [parked] ones, or all the others.
  Future<TermEndedPage> endedTerms(String id, {required bool parked, int from = 0}) async {
    final m = await _request(
        {'cmd': 'ended_terms', 'id': id, if (parked) 'parked': true, if (from > 0) 'from': from}, 'ended_terms');
    return TermEndedPage([
      for (final r in m['rows'] as List? ?? const [])
        ?TermEnded.parse(r),
    ], _next(m['next']));
  }

  /// A page of text terminal [term]'s record on device [id], from byte [from] of its timeline.
  Future<TermRecord> termRecord(String id, String term, {int from = 0}) async {
    final m = await _request({'cmd': 'term_record', 'id': id, 'term': term, if (from > 0) 'from': from}, 'term_record');
    final at = _str(m['term']) ?? term;
    return TermRecord(
      at,
      m['live'] == true,
      TermEnded.parse(m['row']) ?? TermEnded(at.startsWith('term:pty:') ? at.substring('term:pty:'.length) : at, ''),
      [for (final l in (m['lines'] as List? ?? const []).whereType<Map>()) l.cast<String, dynamic>()],
      _next(m['next']),
    );
  }

  /// Renames text terminal [term] of device [id] to [name] (already cleaned); the device's refusal is thrown with
  /// its words. Refreshes the device's list afterwards so the new name shows.
  Future<void> renameTerm(String id, String term, String name) async {
    await _request({'cmd': 'rename_term', 'id': id, 'term': term, 'name': name}, 'term_renamed');
    try {
      await terms(id);
    } catch (_) {}
  }

  /// Keeps the terminal apps of device [id] in the order [apps]: every new text terminal there opens in the first. The
  /// device's refusal is thrown with its words. Refreshes the device's list afterwards.
  Future<void> setTermApps(String id, List<String> apps) async {
    await _request({'cmd': 'set_term_apps', 'id': id, 'apps': apps}, 'term_apps_set');
    if (termLists[id] case final l?) {
      termLists[id] = l.withApps(apps);
      notifyListeners();
    }
    try {
      await terms(id);
    } catch (_) {}
  }

  /// Turns the state service of device [to] on or off (without [on]: asks its status); answers the device's reply.
  /// iOS has no service of its own, so [to] is required. The device's refusal is thrown with its words.
  @override
  Future<Map<String, Object?>> stateService({String? to, bool? on}) async {
    if (to == null) throw ArgumentError.notNull('to');
    final m = await _request({'cmd': 'set_service', 'id': to, 'name': 'state', 'on': ?on}, 'service');
    final r = m['reply'];
    return r is Map ? Map<String, Object?>.from(r) : <String, Object?>{};
  }

  /// Turns 「不锁屏」 on or off on device [id] (without [on]: asks). Answers the reply; a refusal is thrown with its words.
  Future<Map<String, Object?>> noLock(String id, {bool? on}) async {
    final m = await _request({'cmd': 'no_lock', 'id': id, 'on': ?on}, 'no_lock');
    final r = m['reply'];
    final reply = r is Map ? Map<String, Object?>.from(r) : <String, Object?>{};
    if (reply['ok'] != true) throw HubException('${reply['error']}');
    return reply;
  }

  @override
  Future<String?> stateHost() async => stateMapOf(portMaps)?.id;

  /// What is on the screen of each device that follows it, as its `screen` events last said.
  final screens = <String, ScreenInfo>{};

  /// Hands the screen of [id] to the login window; its refusal (`not installed`) is thrown with its words. The new
  /// screen comes as the next `screen` event, not with this answer.
  Future<void> handOver(String id) => _request({'cmd': 'hand_over', 'id': id}, 'handed_over');

  /// [follow]: whatever is on the screen of a device that follows it (opt-in); without it the owner's own desktop.
  Future<HubSession> open(String id, String app, {bool embed = false, bool reconnect = false, bool follow = false}) async {
    final m = await _request({
      'cmd': 'open',
      'id': id,
      'app': app,
      if (embed) 'embed': true,
      if (reconnect) 'reconnect': true,
      if (follow) 'follow': true,
    }, 'opened');
    return _sessions[m['sid']] ?? _session(m);
  }

  /// [reason] is `user` when the person closed it (the hub only accepts that value).
  void close(Object sid, {String? reason}) => _send({'cmd': 'close', 'sid': sid, 'reason': ?reason});

  /// Sets [route] (`relay` or `auto`) for host [id]; resolves once the hub answers with the hosts list.
  Future<void> setRoute(String id, String route) => _request({'cmd': 'set_route', 'id': id, 'route': route}, 'hosts');

  /// Tells the hub moving a session of [id] onto its new link failed; no reply.
  void routeFailed(String id) => _send({'cmd': 'route_failed', 'id': id});

  final _presence = <({String id, bool online, String? error})>[];

  /// The latest presence event of each device since the last call, oldest first; takes them and clears the queue.
  /// [error] is the hub's reason, only on an offline event.
  List<({String id, bool online, String? error})> takePresence() {
    final out = List<({String id, bool online, String? error})>.of(_presence);
    _presence.clear();
    return out;
  }

  /// The path (`lan`, `direct`, `relay`) of the link the hub last cached per host.
  final hostPaths = <String, String>{};
  final _paths = <({String id, String path})>[];

  /// The latest path event of each host since the last call, oldest first; takes them and clears the queue.
  List<({String id, String path})> takePaths() {
    final out = List<({String id, String path})>.of(_paths);
    _paths.clear();
    return out;
  }

  void focus(Object sid) => _send({'cmd': 'focus', 'sid': sid});

  /// Tells the hub the GUI detached or re-attached a window ([what] is `detach` or `attach`); no reply.
  void note(Object sid, String what, int windows) =>
      _send({'cmd': 'note', 'sid': sid, 'what': what, 'windows': windows});

  Future<void> shutdown() async {
    _closing = true;
    _respawnTimer?.cancel();
    await _t.close();
  }

  /// Ends the running hub, then goes on with the one [start] starts (a new run, e.g. under a new device id). The
  /// in-app hub has one slot, so [start] is called only once the old hub has ended. Whatever the old hub held
  /// (sessions, links, open requests) is gone; the lists wait for the new hub's events. When [start] throws, the
  /// hub is down ([alive] false, [lastError] is [hubRestartFailed]) and the error, with the reason, is thrown on.
  Future<void> restart(FutureOr<HubTransport> Function() start) async {
    final old = _t;
    // A hub whose lines already ended has nothing left to cancel: its cancel need not be waited for.
    final cancelled = _sub.cancel();
    if (!_ended) await cancelled;
    alive = false; // nothing more goes to the old hub while it ends
    _forget('rapp-hub restarted');
    _docsNow('catching');
    hostsKnown = false;
    unsentDocs = const {};
    hosts = const [];
    portMaps = const [];
    lastAccess = null;
    notifyListeners();
    try {
      await old.close();
    } catch (_) {}
    final HubTransport next;
    try {
      next = await start();
    } catch (e) {
      lastError = hubRestartFailed;
      _docsNow('late');
      notifyListeners();
      rethrow;
    }
    _t = next;
    _sub = _t.lines.listen(_onLine, onDone: _onDone);
    _ended = false;
    alive = true;
    lastError = null;
    // The new hub waits for the list before it dials anything by itself.
    _sendFolded();
    for (final d in _docs.values) {
      _send(d.cmd);
    }
    notifyListeners();
  }

  @override
  void dispose() {
    _sub.cancel();
    super.dispose();
  }

  Future<Map<String, dynamic>> _request(Map<String, dynamic> cmd, String event) {
    if (!alive) return Future.error(HubException('rapp-hub is not running'));
    final req = _nextReq++;
    final p = _Pending(event);
    _pending[req] = p;
    _send({...cmd, 'req': req});
    return p.completer.future;
  }

  /// Who is told how far each put is, by its tag.
  final _puts = <String, void Function(int sent, int size)>{};
  int _nextPut = 1;

  /// Who is told how far each get and preview comes, and how far each preview is made, by the address.
  final _gets = <String, void Function(int got, int size)>{};
  final _previews = <String, void Function(int pct, int ahead)>{};

  /// The documents that are followed, by their tag: what asked for each, and who hears of it.
  final _docs = <String, ({Map<String, dynamic> cmd, StreamController<Map<String, dynamic>> to})>{};

  int _nextDoc = 1;

  Map<String, dynamic> _docCmd(String tag, String device, String addr, int? v) =>
      {'cmd': 'doc_watch', 'tag': tag, 'on': true, 'id': device, 'addr': addr, 'v': ?v};

  /// What the hub tells of the document [addr] of [device] (`doc` events: `rust/hub/src/docs.rs`), from when it is listened to
  /// until that ends. A hub started again is asked again. [v]: the step of live documents this app knows (3: live documents
  /// step 3 spec §12.2); none, as in step 1.
  Stream<Map<String, dynamic>> watchDoc(String tag, {required String device, required String addr, int? v}) {
    final to = StreamController<Map<String, dynamic>>();
    to.onListen = () {
      final cmd = _docCmd(tag, device, addr, v);
      _docs[tag] = (cmd: cmd, to: to);
      _send(cmd);
    };
    to.onCancel = () {
      if (!identical(_docs[tag]?.to, to)) return;
      _docs.remove(tag);
      _send({'cmd': 'doc_watch', 'tag': tag, 'on': false});
    };
    return to.stream;
  }

  /// Has the document that is followed as [tag] got now: the person asked for it. The same tag without an end before it: by
  /// it the hub knows which version the page shows.
  void refreshDoc(String tag, {required String device, required String addr, int? v}) =>
      _send({..._docCmd(tag, device, addr, v), 'fetch': true});

  /// Who hears what a document can do besides being read (`doc_more` events, live documents step 2 spec §11), by the tag it is
  /// followed as.
  final _mores = <Object?, StreamController<DocMore>>{};

  Stream<DocMore> _moreOf(String tag) {
    final to = StreamController<DocMore>();
    to.onListen = () => _mores[tag] = to;
    to.onCancel = () {
      if (identical(_mores[tag], to)) _mores.remove(tag);
    };
    return to.stream;
  }

  /// [_request], for the answers that say `ok`: one that is not throws its word.
  Future<Map<String, dynamic>> _docAsk(Map<String, dynamic> cmd) async {
    final m = await _request(cmd, '${cmd['cmd']}');
    if (m['ok'] == false) throw HubException('${m['error'] ?? 'unknown error'}');
    return m;
  }

  /// Keeps the change [act] of the document [addr] of [device] here, then sends it when it can. Its number, once it is kept:
  /// `queue_full` and other words are thrown. [base]: the version it was made on, '' when that is not known.
  Future<String> docDo(String device, String addr, {required String base, required Map<String, dynamic> act}) async =>
      '${(await _docAsk({'cmd': 'doc_do', 'id': device, 'addr': addr, 'base': base, 'do': act}))['mid'] ?? ''}';

  /// Asks [device] for `notes`, `log`, `asks` or `version` (of [rev], as the path of a copy here) of the document [addr], or
  /// for the `list` of those that are open there.
  Future<Map<String, dynamic>> docRead(String device, String what, {String? addr, String? rev, String? a, String? b}) =>
      _docAsk({'cmd': 'doc_read', 'id': device, 'addr': ?addr, 'what': what, 'rev': ?rev, 'a': ?a, 'b': ?b});

  /// Tells [device] that [part] of the document [addr] is being written here, or no more ([off]): no answer comes (live
  /// documents step 3 spec §6.3).
  /// Which other computers have the document [addr] of [device] (`doc_where`, live documents step 3 spec §11.3).
  Future<Map<String, dynamic>> docWhere(String device, String addr) => _docAsk({'cmd': 'doc_where', 'id': device, 'addr': addr});

  /// Has [toId] keep the document [addr] of [device] from now on, as its [toPath] ('': where it came from); §11.4.
  Future<Map<String, dynamic>> docSwitch(String device, String addr, String toId, String toPath) =>
      _docAsk({'cmd': 'doc_switch', 'from': {'id': device, 'addr': addr}, 'to': {'id': toId, 'path': toPath}});

  /// What the first computer changed since the document [addr] of [device] came here from it (§11.5).
  Future<Map<String, dynamic>> docBehind(String device, String addr) => _docAsk({'cmd': 'doc_behind', 'id': device, 'addr': addr});

  /// `doc_moved` events: a document is kept on another computer now.
  final _moved = StreamController<Map<String, dynamic>>.broadcast();

  void docHold(String device, String addr, Map<String, String> part, {bool off = false}) =>
      _send({'cmd': 'doc_hold', 'id': device, 'addr': addr, 'part': part, 'off': off});

  /// The changes of all documents that have not got to their devices.
  Future<List<Map<String, dynamic>>> docOut() async => [
        for (final i in (await _docAsk({'cmd': 'doc_out'}))['items'] as List? ?? const [])
          if (i is Map) i.cast<String, dynamic>(),
      ];

  /// How many changes of documents have not got to each device; none are not in it.
  Map<String, int> unsentDocs = const {};

  /// The way to what has not got to [device], whatever document it is about.
  DocDesk deskOf(String device) => _HubDesk(this, device, '', 'doc-of-$device');

  /// Forgets the change [mid], which has not got to its device.
  Future<void> docDrop(String mid) => _docAsk({'cmd': 'doc_drop', 'mid': mid});

  /// The hub that told of the documents is gone: none is known to be up to date.
  void _docsNow(String state) {
    for (final d in _docs.values) {
      d.to.add({'event': 'doc', 'state': state});
    }
  }

  void _send(Map<String, dynamic> cmd) {
    if (!alive) return;
    try {
      _t.send(encodeLine(cmd));
    } catch (e) {
      lastError = 'write to rapp-hub failed: $e';
      notifyListeners();
    }
  }

  HubSession _session(Map<String, dynamic> m) =>
      HubSession(m['sid'] as Object, '${m['id'] ?? ''}', '${m['app'] ?? ''}', '${m['path'] ?? ''}',
          port: m['port'] is int ? m['port'] as int : null, token: m['token'] is String ? m['token'] as String : null);

  void _onLine(String line) {
    final m = decodeLine(line);
    if (m == null) return;
    final event = m['event'];
    // Several times a second, and only for the one who puts or gets it: no listener is told.
    switch (m) {
      case {'event': 'res_put_progress'}:
        if (m case {'tag': final String tag, 'sent': final int sent, 'size': final int size}) _puts[tag]?.call(sent, size);
        return;
      case {'event': 'res_get_progress'}:
        if (m case {'addr': final String addr, 'got': final int got, 'size': final int size}) _gets[addr]?.call(got, size);
        return;
      case {'event': 'doc'}:
        _docs[m['tag']]?.to.add(m);
        return;
      case {'event': 'doc_moved'}:
        _moved.add(m);
        return;
      case {'event': 'push_due'} || {'event': 'sec_due'}:
        _pushDue.add(m);
        return;
      case {'event': 'doc_more'}:
        _mores[m['tag']]?.add(DocMore.fromJson(m));
        return;
      case {'event': 'docs_out'}:
        final now = m['devices'];
        unsentDocs = {
          if (now is Map)
            for (final MapEntry(:key, :value) in now.entries)
              if (value is int && value > 0) '$key': value,
        };
        notifyListeners();
        return;
      case {'event': 'res_preview_progress'}:
        if (m case {'addr': final String addr, 'pct': final int pct, 'ahead': final int ahead}) _previews[addr]?.call(pct, ahead);
        return;
    }
    // About a folded device: not kept.
    switch (_aboutDevice.contains(event) && _folded.contains('${m['id']}') ? null : event) {
      case 'hosts':
        hostsKnown = true;
        version = _word(m['version']);
        meFp = _word(m['me']) ?? meFp;
        meName = _word(m['name']) ?? meName;
        hosts = (m['hosts'] as List? ?? const [])
            .whereType<Map>()
            .map((h) => HubHost('${h['id']}', '${h['name'] ?? ''}',
                lan: [for (final a in (h['lan'] as List? ?? const [])) '$a'],
                route: h['route'] is String ? h['route'] as String : null,
                os: _word(h['os']),
                fp: _word(h['fp']),
                revoked: h['revoked'] == true))
            .toList();
        // A removed host's link is gone with it.
        final ids = {for (final h in hosts) h.id};
        hostPaths.removeWhere((id, _) => !ids.contains(id));
        screens.removeWhere((id, _) => !ids.contains(id));
        _paths.removeWhere((p) => !ids.contains(p.id));
      case 'ports':
        portMaps = [
          for (final i in (m['maps'] as List? ?? const []))
            if (i is Map && i['id'] != null && i['port'] is int && i['local'] is int)
              (id: '${i['id']}', port: i['port'] as int, local: i['local'] as int, kind: i['kind'] is String ? i['kind'] as String : null),
        ];
      case 'host_added':
        final id = '${m['id']}';
        // Added again: its route, LAN addresses and system stay until the next hosts list says otherwise.
        final was = hosts.where((h) => h.id == id).firstOrNull;
        hosts = [
          ...hosts.where((h) => h.id != id),
          HubHost(id, '${m['name'] ?? ''}',
              lan: was?.lan ?? const [], route: was?.route, os: was?.os, fp: was?.fp, revoked: was?.revoked ?? false),
        ];
      case 'opened':
        if (m['sid'] != null) _sessions[m['sid'] as Object] = _session(m);
      case 'presence':
        if (m['id'] != null) {
          // Only the latest word per device matters, and with no reader the queue must not grow.
          final id = '${m['id']}';
          _presence.removeWhere((p) => p.id == id);
          final online = m['online'] == true;
          if (!online) screens.remove(id); // a stale line must not stay over an offline device
          _presence.add((id: id, online: online, error: online || m['error'] == null ? null : '${m['error']}'));
        }
      case 'path':
        if (m['id'] != null && m['path'] is String) {
          final id = '${m['id']}';
          final path = m['path'] as String;
          hostPaths[id] = path;
          _paths.removeWhere((p) => p.id == id);
          _paths.add((id: id, path: path));
        }
      case 'net':
        final level = NetLevel.values.where((l) => l.name == m['level']).firstOrNull;
        final rtt = m['rtt_ms'];
        final loss = m['loss'];
        final err = m['error'], retry = m['retry_in_ms'];
        net = level == null
            ? null
            : NetStatus(level, rtt is num ? rtt.round() : null, loss is num ? loss.toDouble() : 0,
                error: err is String && err.isNotEmpty ? err : null, retryInMs: retry is num ? retry.round() : null);      case 'access':
        lastAccess = HubAccess.fromJson(m);
      case 'id_taken':
        if (m['id'] is String) onIdTaken?.call(m['id'] as String);
      case 'home_set':
        // A new data dir: the hub dropped every link it had.
        hostPaths.clear();
        _paths.clear();
        loads.clear();
        components.clear();
        componentsOld.clear();
        aiUsage.clear();
        aiUsageGone.clear();
        aiUsageOld.clear();
        screens.clear();
      case 'screen' when m['id'] != null:
        final s = ScreenInfo.parse(m['screen']);
        if (s != null) screens['${m['id']}'] = s;
      case 'terms':
        if (m['id'] != null) termLists['${m['id']}'] = termListFromJson(m, '${m['id']}');
      case 'load' when m['req'] is! int && m['id'] != null:
        _onLoad('${m['id']}', m);
      case 'components' when m['req'] is! int && m['id'] != null:
        _onComponents('${m['id']}', m);
      case 'ai_usage' when m['id'] != null:
        // A pushed line, or the answer to a refresh or a clear: either is the device's snapshot now.
        _onAiUsage('${m['id']}', m);
      case 'labels':
        _onLabels(m);
      case 'closed':
        _sessions.remove(m['sid']);
        if (m['sid'] != null && m['reason'] != null) closeReasons[m['sid'] as Object] = '${m['reason']}';
    }

    // A watch event has no `req`: it answers no one (`_take` would give it to another device's `terms`, `labels` or `load`).
    final p = (event == 'terms' || event == 'labels' || event == 'load' || event == 'components' || event == 'ai_usage') &&
            m['req'] is! int
        ? null
        : _take(m, event);
    if (p != null) {
      if (event == 'error') {
        p.completer.completeError(
            HubException('${m['error'] ?? 'unknown error'}',
                state: m['state'] is String ? m['state'] as String : null,
                name: m['name'] is String ? m['name'] as String : null,
                code: m['code'] is String ? m['code'] as String : null,
                args: m['args']));
      } else {
        p.completer.complete(m);
      }
    } else if (event == 'error') {
      lastError = '${m['error'] ?? 'unknown error'}';
    }
    notifyListeners();
  }

  /// One line of device [id]'s load watch: the first (with `history`) starts it, the next ones move it on; `gone`,
  /// `unsupported` and a stream `error` drop it. The hub retries an error after 30 s, up to 10 min apart: its first
  /// line then starts the load again.
  void _onLoad(String id, Map<String, dynamic> m) {
    if (m['gone'] == true || m['unsupported'] == true || m['off'] == true || m['error'] != null) {
      loads.remove(id);
    } else {
      final was = loads[id];
      loads[id] = was == null || m.containsKey('history') ? DeviceLoad.fromJson(m) : was.next(m);
    }
  }

  /// One line of device [id]'s components watch: the whole list. `unsupported` (an older device) drops it; a stream
  /// `error` keeps the last list until the watch is back.
  void _onComponents(String id, Map<String, dynamic> m) {
    final list = m['components'];
    if (m['unsupported'] == true) {
      components.remove(id);
      componentsOld.add(id);
    } else if (list is List) {
      componentsOld.remove(id);
      components[id] = [for (final c in list) if (c is Map) c.cast<String, dynamic>()];
    }
  }

  /// Finds the request this event answers: by `req`, else the oldest pending
  /// request waiting for this event kind.
  _Pending? _take(Map<String, dynamic> m, Object? event) {
    final req = m['req'];
    if (req is int && _pending.containsKey(req)) return _pending.remove(req);
    if (event == 'error') return null;
    for (final e in _pending.entries) {
      if (e.value.event == event) return _pending.remove(e.key);
    }
    return null;
  }

  void _onDone() {
    _ended = true;
    alive = false;
    lastError = 'rapp-hub exited';
    _forget('rapp-hub exited');
    _docsNow('late');
    notifyListeners();
    // A hub that ran a good while went for its own reason: the waits start over.
    if (DateTime.now().difference(_upSince) >= respawnSteady) _respawns = 0;
    _respawnLater();
  }

  /// The hub went by itself: a new one after [respawnWait], and again after a longer wait while starts fail.
  void _respawnLater() {
    final again = respawn;
    if (again == null || _closing) return;
    _respawnTimer?.cancel();
    _respawnTimer = Timer(respawnWait(_respawns++), () async {
      _respawnTimer = null;
      if (_closing || alive) return;
      try {
        await restart(again);
        _upSince = DateTime.now();
      } catch (_) {
        _respawnLater();
      }
    });
  }

  void _forget(String why) {
    for (final p in _pending.values) {
      p.completer.completeError(HubGone(why));
    }
    _pending.clear();
    _sessions.clear();
    hostPaths.clear();
    _paths.clear();
    loads.clear();
    components.clear();
    componentsOld.clear();
    // Every device is out of reach now: what they last said stays, marked offline.
    aiUsageGone.addAll(aiUsage.keys);
    net = null;
  }
}

/// Leases on a phone or tablet: the hub asks the other device and maps the port. Its `lease` answer is the reply (the
/// ports table follows on its own); errors are the hub's, as [HubException].
class HubLeases implements LeaseApi {
  HubLeases(this.hub);
  final HubClient hub;

  /// How long a lease is waited for: the hub asks the other device, which may never answer. Then `no answer`. A little
  /// over the hub's own bound (`LEASE_WAIT`, 12 s), so that the hub's `offline` is what is said when it can be.
  static const wait = Duration(seconds: 14);

  @override
  Future<({int local, bool temp})> lease(String device, int port, String proto, {String? term}) async {
    final m = await hub
        ._request({'cmd': 'lease', 'id': device, 'port': port, 'proto': proto, 'term': ?term}, 'lease')
        .timeout(wait, onTimeout: () => throw HubException('no answer'));
    if (m['local'] case final int local) return (local: local, temp: m['temp'] == true);
    throw HubException('bad reply');
  }
}

/// The files of sessions on a phone or tablet, which has no service: the hub asks the other device itself.
class HubFiles implements FilesApi, LinkApi, SaidFiles {
  HubFiles(this.hub);
  final HubClient hub;

  @override
  Future<FileList?> list(String device, String term) async {
    final m = await hub._request({'cmd': 'res_ls', 'id': device, 'term': term, 'dirs': true}, 'res_ls');
    return m['unsupported'] == true ? null : FileList.from(m);
  }

  @override
  FileGet get(String device, String addr, {int? askOver, bool refs = false, void Function(int got, int size)? onProgress}) =>
      _HubGet(hub, device, addr, askOver, refs, onProgress);

  @override
  FilePreviewGet preview(String device, String addr,
          {void Function(int pct, int ahead)? onMaking, void Function(int got, int size)? onProgress}) =>
      _HubPreview(hub, device, addr, onMaking, onProgress);

  @override
  Future<DirListing> listDir(String device, String addr) async {
    try {
      return DirListing.from(await hub._request({'cmd': 'res_dir', 'id': device, 'addr': addr}, 'res_dir'));
    } on HubException catch (e) {
      throw FileError(e.message);
    }
  }

  @override
  Future<TermFile> find(String device, String term, String written) async {
    try {
      return foundIn(await hub._request({'cmd': 'res_find', 'id': device, 'term': term, 'path': written}, 'res_find'), written);
    } on HubException catch (e) {
      throw FileError(e.message);
    }
  }

  @override
  Future<({String app, String name})> openThere(String device, String addr) async {
    try {
      return openedIn(await hub._request({'cmd': 'res_open', 'id': device, 'addr': addr}, 'res_open'));
    } on HubException catch (e) {
      throw FileError(e.message);
    }
  }

  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    try {
      return linkedIn(await hub._request({'cmd': 'res_link', 'id': device, 'term': ?term, 'path': path, ...settings}, 'res_link'));
    } on HubException catch (e) {
      throw LinkError(e.message, name: e.name);
    }
  }

  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) =>
      _HubPut(hub, {'cmd': 'res_put', 'id': device, 'term': term, 'file': file, if (again) 'again': true}, onProgress);
}

/// A document that a page on a phone or tablet shows, followed by the hub.
class HubLive implements DeskSource, DocMover {
  HubLive(this._hub, this._device, this._addr);

  final HubClient _hub;
  final String _device, _addr;
  late final _tag = 'doc-${_hub._nextDoc++}';

  @override
  bool get on => _hub.components[_device]?.any((c) => c['id'] == 'docs' && c['on'] == true) ?? false;

  @override
  Stream<Map<String, dynamic>> open() => _hub.watchDoc(_tag, device: _device, addr: _addr, v: docStep);

  @override
  void refresh() => _hub.refreshDoc(_tag, device: _device, addr: _addr, v: docStep);

  @override
  Future<Map<String, dynamic>> where() => _hub.docWhere(_device, _addr);

  @override
  Future<DocTarget> switchTo(String id, String path) async {
    final m = await _hub.docSwitch(_device, _addr, id, path);
    final addr = m['addr'] is String ? m['addr'] as String : '';
    if (addr.isEmpty) throw HubException('bad reply');
    return (id: m['id'] is String ? m['id'] as String : id, name: '', addr: addr);
  }

  @override
  Future<Map<String, dynamic>> behind() => _hub.docBehind(_device, _addr);

  /// Only those about the page itself: one that was switched from it already knows where it went.
  @override
  Stream<DocTarget> get moves => _hub._moved.stream.where((m) => m['tag'] == _tag).expand((m) => [
        if (m['to'] case {'id': final String id, 'addr': final String addr}) (id: id, name: '${(m['to'] as Map)['name'] ?? ''}', addr: addr),
      ]);

  /// The step of live documents that this app knows (step 3 spec §12.2).
  static const docStep = 3;

  @override
  late final DocDesk desk = _HubDesk(_hub, _device, _addr, _tag);
}

class _HubDesk implements DocDesk {
  _HubDesk(this._hub, this._device, this._addr, this._tag);
  final HubClient _hub;
  final String _device, _addr, _tag;

  @override
  Stream<DocMore> get more => _hub._moreOf(_tag);

  @override
  String? get me => _hub.meName;

  @override
  Future<String> send(Map<String, dynamic> act, {required String base}) => _hub.docDo(_device, _addr, base: base, act: act);

  @override
  Future<Map<String, dynamic>> read(String what, {String? rev}) => _hub.docRead(_device, what, addr: _addr, rev: rev);

  @override
  Future<Map<String, dynamic>> compare(String a, String b) => _hub.docRead(_device, 'compare', addr: _addr, a: a, b: b);

  @override
  void hold(Map<String, String> part, {bool off = false}) => _hub.docHold(_device, _addr, part, off: off);

  @override
  Future<List<Map<String, dynamic>>> out() async => [...(await _hub.docOut()).where((i) => i['id'] == _device)];

  @override
  Future<void> drop(String mid) => _hub.docDrop(mid);
}

class _HubPut implements FilePut {
  _HubPut(this._hub, Map<String, dynamic> cmd, void Function(int, int)? onProgress) : _tag = 'put-${_hub._nextPut++}' {
    done = _run(cmd, onProgress);
  }

  final HubClient _hub;
  final String _tag;

  @override
  late final Future<String> done;

  Future<String> _run(Map<String, dynamic> cmd, void Function(int, int)? onProgress) async {
    (int, int)? far;
    _hub._puts[_tag] = (sent, size) {
      far = (sent, size);
      onProgress?.call(sent, size);
    };
    try {
      final m = await _hub._request({...cmd, 'tag': _tag}, 'res_put');
      if (m['path'] case final String path) return path;
      throw const FileError('bad reply');
    } on HubGone {
      throw FileError(unanswered(far));
    } on HubException catch (e) {
      throw FileError(e.message);
    } finally {
      _hub._puts.remove(_tag);
    }
  }

  @override
  void stop() {
    if (_hub._puts.containsKey(_tag)) _hub._send({'cmd': 'res_stop', 'tag': _tag});
  }
}

/// Tells [told] of what comes for [addr] in [map] while [work] runs; another of the same address that comes after takes it
/// over.
Future<T> _telling<T, F extends Function>(Map<String, F> map, String addr, F? told, Future<T> Function() work) async {
  if (told != null) map[addr] = told;
  try {
    return await work();
  } finally {
    if (told != null && identical(map[addr], told)) map.remove(addr);
  }
}

class _HubGet implements FileGet {
  _HubGet(this._hub, String device, this._addr, int? askOver, bool refs, void Function(int, int)? onProgress) {
    done = _telling(_hub._gets, _addr, onProgress, () => _run(device, askOver, refs));
  }

  final HubClient _hub;
  final String _addr;

  @override
  late final Future<GotFile> done;

  Future<GotFile> _run(String device, int? askOver, bool refs) async {
    try {
      final m = await _hub._request({'cmd': 'res_get', 'id': device, 'addr': _addr, 'ask_over': ?askOver, if (refs) 'refs': true}, 'res_get');
      if (m['big'] == true) throw FileTooBig(m['size'] as int);
      return GotFile.fromJson(m);
    } on HubException catch (e) {
      throw FileError(e.message);
    }
  }

  @override
  void stop() => _hub._send({'cmd': 'res_stop', 'addr': _addr});
}

class _HubPreview implements FilePreviewGet {
  _HubPreview(this._hub, String device, this._addr, void Function(int, int)? onMaking, void Function(int, int)? onProgress) {
    done = _telling(_hub._previews, _addr, onMaking, () => _telling(_hub._gets, _addr, onProgress, () => _run(device)));
  }

  final HubClient _hub;
  final String _addr;

  @override
  late final Future<GotPreview?> done;

  Future<GotPreview?> _run(String device) async {
    try {
      final m = await _hub._request({'cmd': 'res_preview', 'id': device, 'addr': _addr}, 'res_preview');
      return m['original'] == true ? null : GotPreview.fromJson(m);
    } on HubException catch (e) {
      throw FileError(e.message);
    }
  }

  @override
  void stop() => _hub._send({'cmd': 'res_stop', 'addr': _addr});
}
