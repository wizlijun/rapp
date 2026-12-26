// The group chat (round-table spec §7.3, §5.7; plan Task 20): every Host on duty in one chat, by time. The data is
// `rapp chat log --all`'s reply (`chat_log {all: true}`); what is said goes by `chat_say` to one Host only, the one named
// with @ at the start or else whoever takes up unnamed lines (the lead). Shared by the phone's group page and the round
// table's owner seat (S3, S4 give the page its frame). No stop here: to stop one, open its own chat.
import 'package:flutter/foundation.dart';

import '../name_line.dart';

/// A Host's or a device's name on one line ([oneLineName]); null when there is none.
String? _name(Object? v) => switch (v is String ? oneLineName(v) : '') { '' => null, final n => n };

/// What a Host waits for the owner to answer: the question and its state number, for the answer to go the way answers go.
@immutable
class EveryoneAsk {
  const EveryoneAsk({required this.msg, this.kind, this.seq});
  final String msg;
  final String? kind;
  final int? seq;

  static EveryoneAsk? fromJson(Object? v) {
    if (v is! Map || v['msg'] is! String) return null;
    return EveryoneAsk(msg: v['msg'] as String, kind: v['kind'] as String?, seq: (v['seq'] as num?)?.toInt());
  }
}

/// A Host on duty, as the group chat lists it (nearest seat first).
@immutable
class EveryoneHost {
  const EveryoneHost({required this.device, required this.name, this.deviceName = '', this.status = 'idle', this.ask, this.lead = false});
  final String device, name, deviceName;

  /// `needs_you`, `news`, `working`, `idle` or `offline` (spec §2).
  final String status;
  final EveryoneAsk? ask;
  final bool lead;

  bool get needsYou => status == 'needs_you' && ask != null;

  static EveryoneHost? fromJson(Object? v) {
    if (v is! Map || v['device'] is! String) return null;
    return EveryoneHost(
      device: v['device'] as String,
      name: _name(v['name']) ?? _name(v['device_name']) ?? v['device'] as String,
      deviceName: _name(v['device_name']) ?? '',
      status: (v['status'] as String?) ?? 'idle',
      ask: EveryoneAsk.fromJson(v['ask']),
      lead: v['lead'] == true,
    );
  }
}

/// Who said a line: the owner (typed in the app, or in the terminal itself), another Host, another terminal, nobody.
enum EveryoneWho { owner, host, term, own, auto }

/// One line of the group chat.
@immutable
sealed class EveryoneLine {
  const EveryoneLine({required this.at, required this.device, required this.name});

  /// Unix seconds.
  final int at;

  /// Whose chat it is in (a turn), or who put it in (a note).
  final String device, name;
}

/// A turn of one Host's chat: the line sent in and its last answer.
final class EveryoneTurn extends EveryoneLine {
  const EveryoneTurn({
    required super.at,
    required super.device,
    required super.name,
    required this.who,
    this.text,
    this.fromName,
    this.answer,
    this.answerAt,
    this.read = false,
  });

  final EveryoneWho who;

  /// The words without their source; none when typed in the terminal.
  final String? text;

  /// [who] is [EveryoneWho.host]: that Host's name; [EveryoneWho.term]: what the source calls the terminal.
  final String? fromName;
  final String? answer;
  final int? answerAt;

  /// A line the owner sent from here went in as this turn (`sent`).
  final bool read;

  bool get byOwner => who == EveryoneWho.owner;

  /// The Host whose chat it is answered the owner: it is in charge of it (负责).
  bool get inCharge => byOwner && answer != null;
}

/// A suggestion another Host put in with `rapp chat note`: never sent into a terminal.
final class EveryoneNote extends EveryoneLine {
  const EveryoneNote({required super.at, required super.device, required super.name, required this.id, required this.text});
  final String id, text;
}

EveryoneLine? _line(Object? v) {
  if (v is! Map) return null;
  final at = (v['at'] as num?)?.toInt(), device = v['device'], name = v['name'];
  if (at == null || device is! String) return null;
  final n = name is String ? name : device;
  if (v['kind'] == 'note') {
    final text = v['text'];
    if (text is! String || v['id'] is! String) return null;
    return EveryoneNote(at: at, device: device, name: n, id: v['id'] as String, text: text);
  }
  if (v['kind'] != 'turn') return null;
  final w = v['who'] is Map ? v['who'] as Map : const {};
  final from = v['from_host'];
  final (who, fromName) = switch (w['kind']) {
    'me' || 'keys' => (EveryoneWho.owner, null),
    'term' when from is Map && from['name'] is String => (EveryoneWho.host, from['name'] as String),
    'term' => (EveryoneWho.term, w['label'] as String?),
    'own' => (EveryoneWho.own, null),
    _ => (EveryoneWho.auto, null),
  };
  final a = v['answer'] is Map ? v['answer'] as Map : null;
  return EveryoneTurn(
    at: at,
    device: device,
    name: n,
    who: who,
    text: v['text'] as String?,
    fromName: fromName,
    answer: a?['text'] as String?,
    answerAt: (a?['at'] as num?)?.toInt(),
    read: v['read'] == true,
  );
}

/// `chat_log {all}`'s reply.
@immutable
class Everyone {
  const Everyone({
    this.lines = const [],
    this.hosts = const [],
    this.offline = const [],
    this.lead,
    this.notes = 'ok',
    this.more = false,
    this.pair,
  });

  final List<EveryoneLine> lines;
  final List<EveryoneHost> hosts;

  /// Hosts seen before whose device is offline: not in the chat now. (name, device name)
  final List<(String, String)> offline;

  /// The device that takes up unnamed lines.
  final String? lead;

  /// `ok`; `no_center`: no center service, so no suggestions (the chat works all the same); `error`: none this time.
  final String notes;
  final bool more;

  /// Only what these two said to each other (a faint line on the round table, §5.7).
  final (String, String)? pair;

  static Everyone fromJson(Object? v) {
    if (v is! Map) return const Everyone();
    final p = v['pair'];
    return Everyone(
      lines: [for (final r in (v['rows'] as List?) ?? const []) ?_line(r)],
      hosts: [for (final h in (v['hosts'] as List?) ?? const []) ?EveryoneHost.fromJson(h)],
      offline: [
        for (final o in (v['offline'] as List?) ?? const [])
          if (o is Map) (_name(o['name']) ?? '', _name(o['device_name']) ?? ''),
      ],
      lead: v['lead'] as String?,
      notes: (v['notes'] as String?) ?? 'ok',
      more: v['more'] == true,
      pair: p is List && p.length == 2 && p[0] is String && p[1] is String ? (p[0] as String, p[1] as String) : null,
    );
  }

  EveryoneHost? host(String? device) => device == null ? null : hosts.where((h) => h.device == device).firstOrNull;

  EveryoneHost? get leadHost => host(lead);

  /// What waits for the owner, pinned over the input, each marked with who waits.
  List<EveryoneHost> get waiting => [for (final h in hosts) if (h.needsYou) h];
}

/// Where a line typed in the group chat goes.
@immutable
class EveryoneRoute {
  const EveryoneRoute({this.host, required this.text, this.named = false, this.unknown, String? said}) : said = said ?? text;

  /// None: nobody to take it (no lead, or a name that is no Host's).
  final EveryoneHost? host;

  /// The words, without the name: what answers a question.
  final String text;

  /// The line as typed (the @name kept), what is said to the Host: it sees it was named in the group.
  final String said;

  /// It named [host] with @.
  final bool named;

  /// It began with @ and a name that is no Host's: not sent to anyone else instead.
  final String? unknown;

  /// The Host waits for the owner: the line answers what it asks (spec §9 rule 4), never sent as a new line.
  EveryoneAsk? get answers => host != null && host!.needsYou ? host!.ask : null;

  /// `chat_say` for it; none when it has nobody to go to or no words. Never `queue`: the group has only 说.
  Map<String, Object?>? get sayCmd {
    final h = host;
    if (h == null || text.trim().isEmpty || answers != null) return null;
    return {'cmd': 'chat_say', 'device': h.device, 'text': said};
  }
}

/// Where a name may end: a space (also the wide one), a comma or a colon, or the end.
final _nameEnd = RegExp(r'^($|[\s,，:：])');
final _lead = RegExp(r'^[\s,，:：]+');

/// Where [typed] goes: `@名字` at the start (the longest name of [hosts] that fits, in any case, a space or punctuation
/// after it) to that Host; else to the lead. One line goes to one Host only. A name runs on into the words without a space
/// (`@小布帮我看`) is no name: 森 must not be taken out of `@森林`; picking a name from the list puts the space in.
EveryoneRoute routeOf(String typed, Everyone g) {
  final t = typed.trimLeft();
  if (t.startsWith('@') || t.startsWith('＠')) {
    final rest = t.substring(1);
    final low = rest.toLowerCase();
    final byLength = [...g.hosts]..sort((a, b) => b.name.length.compareTo(a.name.length));
    for (final h in byLength) {
      if (h.name.isNotEmpty && low.startsWith(h.name.toLowerCase()) && _nameEnd.hasMatch(rest.substring(h.name.length))) {
        final words = rest.substring(h.name.length).replaceFirst(_lead, '').trimRight();
        return EveryoneRoute(host: h, text: words, named: true, said: t.trimRight());
      }
    }
    final word = RegExp(r'^[^\s,，:：]*').stringMatch(rest) ?? '';
    return EveryoneRoute(text: t, unknown: word);
  }
  return EveryoneRoute(host: g.leadHost, text: typed.trim());
}

/// `chat_log {all}` for the page: [pair] for a faint line; [sent], the lines sent from here (`{device, text, sent_at}`), to
/// be marked read once they went in.
Map<String, Object?> everyoneLogCmd({int? limit, (String, String)? pair, List<Map<String, Object?>> sent = const []}) => {
      'cmd': 'chat_log',
      'all': true,
      'limit': ?limit,
      if (pair != null) 'pair': [pair.$1, pair.$2],
      if (sent.isNotEmpty) 'sent': sent,
    };
