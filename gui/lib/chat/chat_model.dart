// The chat with each Host (round-table spec 2026-12-22 §6–§9): the replies of `rapp chat ls / log / say` (`chat_ls`, `chat_log`,
// `chat_say`, the service's `rust/service/src/chat/`) as the app holds them. Shared by the phone's chat list and chat page
// (S3) and the round table (S4). Nothing here asks anyone: [ChatSource] does.
import 'package:flutter/foundation.dart';

import '../name_line.dart';

/// The five states of a Host, the most urgent only (spec §2, §5.3).
enum ChatStatus { needsYou, news, working, idle, offline }

ChatStatus chatStatusOf(Object? v) => switch (v) {
      'needs_you' => ChatStatus.needsYou,
      'news' => ChatStatus.news,
      'working' => ChatStatus.working,
      'idle' => ChatStatus.idle,
      _ => ChatStatus.offline,
    };

int? _int(Object? v) => v is num ? v.toInt() : null;
String? _str(Object? v) => v is String && v.isNotEmpty ? v : null;

/// A Host's or a device's name on one line ([oneLineName]); null when there is none.
String? _name(Object? v) => _str(v is String ? oneLineName(v) : null);

/// What a Host that waits for the owner asks (`ask` of `chat_ls`, of a `blocked` `chat_say`): the status number goes with
/// the answer, so an answer to a question gone by is not sent.
@immutable
class ChatAsk {
  const ChatAsk({required this.msg, this.kind, this.seq});
  final String msg;
  final String? kind;
  final int? seq;

  static ChatAsk? fromJson(Object? v) {
    if (v is! Map) return null;
    return ChatAsk(msg: _str(v['msg']) ?? '', kind: _str(v['kind']), seq: _int(v['seq']));
  }

  @override
  bool operator ==(Object other) => other is ChatAsk && other.msg == msg && other.kind == kind && other.seq == seq;
  @override
  int get hashCode => Object.hash(msg, kind, seq);
}

/// A role of a Host from the project context: project manager of [project], or the gardener.
@immutable
class ChatRole {
  const ChatRole(this.role, [this.project]);
  final String role;
  final String? project;
}

/// The latest line of a chat, for the list: the Host's answer ([fromHost]) or what was said to it.
@immutable
class ChatLast {
  const ChatLast({required this.at, required this.text, this.fromHost = false});
  final int at;
  final String text;
  final bool fromHost;

  static ChatLast? fromJson(Object? v) {
    if (v is! Map) return null;
    final text = v['text'];
    if (text is! String) return null;
    return ChatLast(at: _int(v['at']) ?? 0, text: text, fromHost: v['who'] == 'host');
  }
}

/// How many seats the round table's first ring holds when nothing says otherwise, and the fewest and most it can be set to
/// (rt-ring 12-25; rust/canvas/src/derive/ring.rs RING_FIRST, RING_FIRST_MIN, RING_FIRST_MAX). The rings behind it hold
/// 8, 10, 12…, the Hosts in them by when each started.
const rtFirstDefault = 6, rtFirstMin = 3, rtFirstMax = 8;

/// One Host as `chat_ls` lists it.
@immutable
class ChatHost {
  const ChatHost({
    required this.device,
    required this.deviceName,
    required this.name,
    this.status = ChatStatus.offline,
    this.seat,
    this.local = false,
    this.honor = false,
    this.lead = false,
    this.roles = const [],
    this.term,
    this.app,
    this.since,
    this.joined,
    this.ask,
    this.last,
    this.unseen = 0,
    this.asks = 0,
    this.fromHost,
    this.staleAt,
    this.error,
    this.oldDevice = false,
    this.seenAt,
  });

  /// When the owner last saw this chat (Unix seconds); null: never.
  final int? seenAt;

  /// The device's id, and its name as this side calls it.
  final String device, deviceName;

  /// The Host's name (its terminal's).
  final String name;
  final ChatStatus status;

  /// Its place, nearest the owner first; null: none (taken away by hand).
  final int? seat;

  /// It runs on the device that answered.
  final bool local;
  final bool honor, lead;
  final List<ChatRole> roles;

  /// Its terminal (`term:pty:…`); none while offline.
  final String? term;

  /// The program in it (`claude-code`…), and since when (Unix seconds) it is as it is.
  final String? app;
  final int? since;

  /// When it started (its profile's 入职日, `YYYY-MM-DD`); null: not known. The rows behind the first ring go by it.
  final String? joined;
  final ChatAsk? ask;
  final ChatLast? last;

  /// Answers to the owner's lines not seen yet: shown small, never news (东家 12-25).
  final int unseen;

  /// What it waits for the owner to decide (open `emit ask`s): it has something to say (有话说) only while this is above 0.
  final int asks;

  /// The latest line another terminal sent it: `{device, label, num, at}`.
  final Map<String, Object?>? fromHost;

  /// Offline: when what is shown was seen last (Unix seconds); null: it is now.
  final int? staleAt;

  /// Why it could not be asked (`no host`, a link's words).
  final String? error;

  /// An older device: what came back may be the first turns, not the latest.
  final bool oldDevice;

  /// Its seat is one another device gave it, on a device the one that answered has never connected to: nothing can be
  /// said to it or read from it from here (rt-ring).
  bool get unknownDevice => error == 'unknown device';

  /// This phone or tablet does not reach its device (rt-reach, 峻哥 12-26): grey, nothing said to it from here; the devices
  /// that reach it still pass words to it. Only [HubChatSource] says so (`not reached`, never a service).
  bool get notReached => error == 'not reached';

  static ChatHost? fromJson(Object? v) {
    if (v is! Map) return null;
    final device = v['device'];
    if (device is! String || device.isEmpty) return null;
    final roles = [
      for (final r in (v['roles'] as List?) ?? const [])
        if (r is Map && r['role'] is String) ChatRole(r['role'] as String, _str(r['project'])),
    ];
    final fh = v['from_host'];
    final dn = _name(v['device_name']) ?? device;
    return ChatHost(
      device: device,
      deviceName: dn,
      name: _name(v['name']) ?? dn,
      status: chatStatusOf(v['status']),
      seat: _int(v['seat']),
      local: v['local'] == true,
      honor: v['honor'] == true,
      lead: v['lead'] == true,
      roles: roles,
      term: _str(v['term']),
      app: _str(v['app']),
      since: _int(v['since']),
      joined: _str(v['joined']),
      ask: ChatAsk.fromJson(v['ask']),
      last: ChatLast.fromJson(v['last']),
      unseen: _int(v['unseen']) ?? 0,
      asks: _int(v['asks']) ?? 0,
      fromHost: fh is Map ? fh.cast<String, Object?>() : null,
      staleAt: _int(v['stale_at']),
      error: _str(v['error']),
      oldDevice: v['old_device'] == true,
      seenAt: _int(v['seen_at']),
    );
  }
}

/// `chat_ls`'s reply: the Hosts in the order they sit, and who has the seat of honour and takes up what is said to everyone.
@immutable
class ChatBoard {
  const ChatBoard(
      {this.hosts = const [], this.honor, this.lead, this.local = false, this.first = rtFirstDefault, this.raw = const {}});
  final List<ChatHost> hosts;
  final String? honor, lead;

  /// How many seats the round table's first ring holds ([rtFirstMin]…[rtFirstMax]); an older service says none: 6.
  final int first;

  /// The seats are this device's own (no center service): another device may have another order.
  final bool local;

  /// The map [fromJson] got, as it came (on a phone, with each seat as this one reaches it): what the character round
  /// table is fed. A board made in code: none.
  final Map<String, Object?> raw;

  static ChatBoard fromJson(Object? v) {
    if (v is! Map) return const ChatBoard();
    return ChatBoard(
      hosts: [for (final h in (v['hosts'] as List?) ?? const []) ?ChatHost.fromJson(h)],
      honor: _str(v['honor']),
      lead: _str(v['lead']),
      local: v['where'] == 'local',
      first: (_int(v['first']) ?? rtFirstDefault).clamp(rtFirstMin, rtFirstMax),
      raw: v.cast<String, Object?>(),
    );
  }
}

/// The list's order (spec §7.1): those that wait for the owner first, the longest waiting first; the others as they sit,
/// whatever their state; one with no seat last. Stable: two alike keep the order they came in.
List<ChatHost> chatOrder(List<ChatHost> hosts) {
  final i = {for (final (n, h) in hosts.indexed) h.device: n};
  int seat(ChatHost h) => h.seat ?? 1 << 30;
  final out = [...hosts];
  out.sort((a, b) {
    final wa = a.status == ChatStatus.needsYou, wb = b.status == ChatStatus.needsYou;
    if (wa != wb) return wa ? -1 : 1;
    if (wa) {
      final c = (a.since ?? 1 << 40).compareTo(b.since ?? 1 << 40);
      if (c != 0) return c;
    }
    final c = seat(a).compareTo(seat(b));
    return c != 0 ? c : i[a.device]!.compareTo(i[b.device]!);
  });
  return out;
}

/// Who said a turn's line (spec §6): the owner ([me]; [keys]: typed in the terminal, no words kept), another terminal
/// ([term]), the Host itself ([own]), a timer ([auto]).
enum ChatWhoKind { me, keys, own, auto, term }

@immutable
class ChatWho {
  const ChatWho(this.kind, {this.device, this.label, this.num});
  final ChatWhoKind kind;

  /// A terminal's: the device it is on (null: the Host's own), its name and number.
  final String? device, label, num;

  /// The owner's, on the right.
  bool get owner => kind == ChatWhoKind.me || kind == ChatWhoKind.keys;

  static ChatWho fromJson(Object? v) {
    final m = v is Map ? v : const {};
    final kind = switch (m['kind']) {
      'keys' => ChatWhoKind.keys,
      'own' => ChatWhoKind.own,
      'auto' => ChatWhoKind.auto,
      'term' => ChatWhoKind.term,
      _ => ChatWhoKind.me,
    };
    return ChatWho(kind, device: _str(m['device']), label: _str(m['label']), num: _str(m['num']));
  }
}

/// The Host's answer in a turn: what its last stop showed. [cut]: not all of it.
@immutable
class ChatAnswer {
  const ChatAnswer({required this.at, required this.text, this.state = 'idle', this.cut = false, this.seq});
  final int at;
  final String text, state;
  final bool cut;
  final int? seq;

  static ChatAnswer? fromJson(Object? v) {
    if (v is! Map || v['text'] is! String) return null;
    return ChatAnswer(
        at: _int(v['at']) ?? 0, text: v['text'] as String, state: _str(v['state']) ?? 'idle', cut: v['cut'] == true, seq: _int(v['seq']));
  }
}

/// A line of the chat (`chat_log`'s `rows`): a turn, or where a new conversation began.
@immutable
sealed class ChatRow {
  const ChatRow(this.at);
  final int at;

  static ChatRow? fromJson(Object? v) {
    if (v is! Map) return null;
    final at = _int(v['at']) ?? 0;
    return switch (v['kind']) {
      'turn' => ChatTurn(
          at: at,
          who: ChatWho.fromJson(v['who']),
          text: _str(v['text']),
          answer: ChatAnswer.fromJson(v['answer']),
          asked: (v['asked'] as List?)?.length ?? 0,
          key: _str(v['key']) ?? '',
          read: v['read'] == true,
        ),
      'new' => ChatNew(at, why: _str(v['why']) ?? 'terminal'),
      _ => null,
    };
  }
}

/// A line sent in and the Host's last answer to it.
final class ChatTurn extends ChatRow {
  const ChatTurn({required int at, required this.who, this.text, this.answer, this.asked = 0, this.key = '', this.read = false})
      : super(at);
  final ChatWho who;

  /// Its words, the source taken off; null: typed in the terminal.
  final String? text;
  final ChatAnswer? answer;

  /// How often it stopped to ask in this turn.
  final int asked;

  /// The terminal's session it is in.
  final String key;

  /// A line sent from here that it read (`sent` of `chat_log`).
  final bool read;
}

/// Where a new conversation began: a new terminal, `/clear`, `/compact`, another program ([why]).
final class ChatNew extends ChatRow {
  const ChatNew(super.at, {required this.why});
  final String why;
}

/// `chat_log`'s reply.
@immutable
class ChatLog {
  const ChatLog({
    required this.device,
    this.deviceName,
    this.name,
    this.term,
    this.rows = const [],
    this.more = false,
    this.staleAt,
    this.oldDevice = false,
    this.error,
    this.held = const [],
  });
  final String device;
  final String? deviceName, name, term;
  final List<ChatRow> rows;

  /// Lines held for the end of the Host's turn (排到后面 for Claude Code): those that wait, and for a day those that went
  /// nowhere. Empty from a device that does not tell.
  final List<ChatHeld> held;

  /// Earlier turns are kept than these.
  final bool more;

  /// Offline: what this device saw last, then (Unix seconds).
  final int? staleAt;
  final bool oldDevice;
  final String? error;

  static ChatLog fromJson(String device, Object? v) {
    final m = v is Map ? v : const {};
    return ChatLog(
      device: _str(m['device']) ?? device,
      deviceName: _name(m['device_name']),
      name: _name(m['name']),
      term: _str(m['term']),
      rows: [for (final r in (m['rows'] as List?) ?? const []) ?ChatRow.fromJson(r)],
      more: m['more'] == true,
      staleAt: _int(m['stale_at']),
      oldDevice: m['old_device'] == true,
      error: _str(m['error']),
      held: [for (final h in (m['held'] as List?) ?? const []) ?ChatHeld.fromJson(h)],
    );
  }
}

/// What came of a line (spec §9 rule 3): it went in, it read it, it did not go, nobody can tell; or it is not in yet: the
/// Host's device keeps it for the end of the turn ([held]: 排到后面 for a program with no key for it, Claude Code).
enum ChatResult { sent, read, failed, unsure, held }

/// Where a line held for the end of the turn is: it waits, it went in, it went nowhere ([ChatHeld.why]).
enum ChatHeldState { waiting, sent, gone }

/// A line held for the end of the Host's turn (`chat_log`'s `held`): kept on the Host's device, sent once the turn is over,
/// given up (never sent unasked) when that device restarted or the Host moved to another terminal.
@immutable
class ChatHeld {
  const ChatHeld({required this.id, required this.text, required this.at, this.state = ChatHeldState.waiting, this.why, this.ended});

  /// Its number there: [ChatSource.unsay] takes it back.
  final int id;
  final String text;

  /// When it was held, and when it left (Unix seconds).
  final int at;
  final int? ended;
  final ChatHeldState state;

  /// Why it left: `sent`, `restarted`, `host changed`, `expired`, `cancelled`, `unsure`.
  final String? why;

  bool get waiting => state == ChatHeldState.waiting;

  static ChatHeld? fromJson(Object? v) {
    if (v is! Map) return null;
    final id = _int(v['id']);
    final text = v['text'];
    if (id == null || text is! String) return null;
    final state = switch (v['state']) {
      'waiting' => ChatHeldState.waiting,
      'sent' => ChatHeldState.sent,
      _ => ChatHeldState.gone,
    };
    return ChatHeld(id: id, text: text, at: _int(v['at']) ?? 0, state: state, why: _str(v['why']), ended: _int(v['ended']));
  }
}

/// When a line that went in is read: now (it was free), when this step is done, when this turn is done, when nobody types.
enum ChatWhen { now, step, round, typing }

/// One line said from here and what came of it.
@immutable
class ChatSend {
  const ChatSend(
      {required this.text,
      required this.at,
      required this.result,
      this.when,
      this.reason,
      this.ask,
      this.noQueue = false,
      this.queue = false,
      this.heldId});
  final String text;

  /// When it was sent, Unix seconds (`sent_at`): with [text] it is found among the turns.
  final int at;
  final ChatResult result;
  final ChatWhen? when;

  /// Why it did not go: `rapp host send`'s code (`blocked`, `working`, `typed`, `busy`, …) or a link's words.
  final String? reason;

  /// `blocked`: what it asks, for the answer to go the way answers go.
  final ChatAsk? ask;

  /// `working` as there is no way to put it behind the turn: 「等它空了再送」.
  final bool noQueue;

  /// Asked to go behind the turn (排到后面).
  final bool queue;

  /// [ChatResult.held]: its number on the Host's device ([ChatHeld.id]).
  final int? heldId;

  ChatSend read() => ChatSend(text: text, at: at, result: ChatResult.read, when: when, queue: queue);

  static ChatSend fromJson(String text, Object? v, {bool queue = false, int? now}) {
    final m = v is Map ? v : const {};
    final at = _int(m['sent_at']) ?? now ?? DateTime.now().millisecondsSinceEpoch ~/ 1000;
    final result = switch (m['result']) {
      'sent' => ChatResult.sent,
      'unsure' => ChatResult.unsure,
      'held' => ChatResult.held,
      _ when m['ok'] == true => ChatResult.sent,
      _ => ChatResult.failed,
    };
    final when = switch (m['when']) {
      'now' => ChatWhen.now,
      'typing' => ChatWhen.typing,
      // `turn`: put behind the turn (S7's tools); an older service said `step` for it.
      'turn' => ChatWhen.round,
      'step' => queue ? ChatWhen.round : ChatWhen.step,
      _ => null,
    };
    return ChatSend(
      text: text,
      at: at,
      result: result,
      when: result == ChatResult.sent ? when : null,
      reason: result == ChatResult.failed ? (_str(m['error']) ?? 'unknown') : null,
      ask: ChatAsk.fromJson(m['ask']),
      noQueue: m['no_queue'] == true,
      queue: queue,
      heldId: result == ChatResult.held ? _int(m['held_id']) : null,
    );
  }

  /// A line that could not even be asked (offline, an older device…): [reason] is the hub's or the service's word.
  static ChatSend notSent(String text, String reason, {int? now, bool queue = false}) => ChatSend(
      text: text, at: now ?? DateTime.now().millisecondsSinceEpoch ~/ 1000, result: ChatResult.failed, reason: reason, queue: queue);
}
