// Where the chat's data comes from (round-table spec §11): the same `rapp chat` commands, by the hub on a phone or tablet
// (the device request `chat`) or by this computer's service (the IPC `chat_*`). Shared by the phone (S3) and the round
// table (S4).
import 'dart:async';

import '../hub_client.dart';
import '../service_client.dart';
import 'chat_model.dart';

/// A refusal of the chat commands that is not about a line (`no host`, `unknown device`, offline, an older device).
class ChatException implements Exception {
  ChatException(this.code);
  final String code;
  @override
  String toString() => 'ChatException($code)';
}

abstract class ChatSource {
  /// Every Host, as they sit.
  Future<ChatBoard> ls();

  /// The latest [limit] turns of [device]'s Host. [sent]: lines sent from here (`{text, sent_at}`), the turns they went in
  /// as come back marked `read`.
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []});

  /// The owner has seen [device]'s chat now: its 有话说 goes.
  Future<void> seen(String device);

  /// Says [text] to [device]'s Host (null: whoever takes up what is said to everyone). [queue]: behind its turn. Never
  /// throws: what did not go is a [ChatSend] that says why. [trace]: the line's number (a hold on the round table), noted
  /// by the service and the Host's device with its length and result, never its words (rt-voice-lost).
  Future<ChatSend> say(String? device, String text, {bool queue = false, String? trace});

  /// Stops [device]'s Host while it works (Esc for Claude Code). Throws [ChatException] (`not working`, `no stop`…).
  Future<void> stop(String device);

  /// Takes back the line held for the end of [device]'s Host's turn, number [heldId] ([ChatSend.heldId], [ChatHeld.id]):
  /// it is not sent. Throws [ChatException]: `not queued` (it went in, or went nowhere), `old version`, offline….
  Future<void> unsay(String device, int heldId);

  /// The seats, nearest first.
  Future<void> seat(List<String> order);

  /// Puts [device]'s Host in the seat of honour (`chat_seat` op honor, spec §5.1): the owner's seat's call follows it
  /// (§5.2).
  Future<void> honor(String device);

  /// How many seats the round table's first ring holds (`chat_seat` op ls, its `first`; an older service: 6).
  Future<int> first();

  /// The first ring holds [n] ([rtFirstMin]…[rtFirstMax], `chat_seat` op first): the rest sit behind it by when each
  /// started. Throws [ChatException] (`old version` from a service that does not know it).
  Future<void> setFirst(int n);
}

int _firstOf(Map<String, dynamic> m) {
  final f = m['first'];
  return f is int && f >= rtFirstMin && f <= rtFirstMax ? f : rtFirstDefault;
}

/// An older service answers `usage` to an op it does not know.
Future<void> _firstSet(Future<Object?> Function() ask) async {
  try {
    await ask();
  } on ChatException catch (e) {
    throw e.code == 'usage' ? ChatException('old version') : e;
  }
}

List<Map<String, Object>> _sent(List<ChatSend> sent) => [for (final s in sent) {'text': s.text, 'sent_at': s.at}];

/// How this phone or tablet reaches a Host's device by its own hub (rt-reach, 峻哥 12-26): [online] it is in the hub's list
/// and not offline (asked itself), [offline] the hub says it is offline, [none] it is not in the hub's list at all (本机没连上它:
/// grey, nothing said from here; the devices that reach it still pass words to it).
enum ChatReach { online, offline, none }

/// The client's own word for a seat this phone or tablet does not reach (`error` of a merged `chat_ls` line): never from a
/// service.
const chatNotReached = 'not reached';

/// A line of `chat_ls` that says how the Host is: not offline, or offline only as it has no Host (asking its device itself
/// says the same).
bool chatLineGood(Map<String, Object?> h) => h['status'] != 'offline' || h['error'] == 'no host';

/// One seat of the board as this phone or tablet shows it (rt-reach): [seat] is the line of the device that answers for all,
/// [reach] how this one reaches the Host's device, [own] that device's own line (`local` of its `chat_ls`; null: not asked,
/// or no answer in time), [before] the last good line shown for it within the time kept (null: none).
///
/// - Not reached: grey, `not reached`, what the seats keep (names, the last line) as it was.
/// - Its own line: taken, the place at the table (seat, 上位, who takes up what is said to everyone, seen) from [seat].
/// - The hub says offline: offline, unless a good line was shown a moment ago (a reconnect does not grey the table).
/// - Online with no own line: [seat] when it is good, else the line shown a moment ago, else offline (`no reply`), never
///   `unknown device` (this one does reach it).
Map<String, Object?> chatReachLine(Map<String, Object?> seat,
    {required ChatReach reach, Map<String, Object?>? own, Map<String, Object?>? before}) {
  Map<String, Object?> placed(Map<String, Object?> line) => {
        ...line,
        'seat': seat['seat'],
        'honor': seat['honor'],
        'lead': seat['lead'],
        'seen_at': seat['seen_at'],
        'local': false,
        if (seat['device_name'] != null) 'device_name': seat['device_name'],
        if (seat['joined'] != null) 'joined': seat['joined'],
      };
  Map<String, Object?> off(String why) => {...seat, 'status': 'offline', 'error': why, 'ask': null};
  switch (reach) {
    case ChatReach.none:
      return off(chatNotReached);
    case ChatReach.offline:
      if (before != null) return placed(before);
      return off(seat['error'] == 'unknown device' || seat['error'] == null ? 'offline' : seat['error'] as String);
    case ChatReach.online:
      if (own != null) return placed(own);
      if (chatLineGood(seat)) return seat;
      if (before != null) return placed(before);
      return seat['error'] == 'unknown device' ? off('no reply') : seat;
  }
}

/// By the hub: [via] is the device asked for the list, the seats and the chats (it asks the others); a line and a stop go to
/// the Host's own device, as the owner's (no source at its end).
///
/// With [reach] (rt-reach, 峻哥 12-26), how each Host is goes by whether this phone or tablet reaches its device: one it
/// reaches that [via] could not say is asked itself (all at once, [direct] each at most), one it does not is grey
/// ([chatReachLine]); its chat is read from its own device when this one reaches it, else by [via].
class HubChatSource implements ChatSource {
  HubChatSource(this.hub,
      {required this.via, this.reach, this.direct = const Duration(seconds: 3), this.keep = const Duration(seconds: 30), DateTime Function()? now})
      : _now = now ?? DateTime.now;
  final HubClient hub;

  /// The device that answers for all: null while none is online.
  final String? Function() via;

  /// How this one reaches a device; null: by [via] alone, as before rt-reach.
  final ChatReach Function(String device)? reach;

  /// How long one device asked itself may take before the table is shown without it (as [via] said, or as it was).
  final Duration direct;

  /// How long a good line is kept for a device that could not be asked this time.
  final Duration keep;
  final DateTime Function() _now;

  /// The last good line shown for each device, and when.
  final _shown = <String, (Map<String, Object?>, DateTime)>{};

  String _via() => via() ?? (throw ChatException('offline'));

  Future<Map<String, dynamic>> _ask(String id, String act, [Map<String, Object?> args = const {}]) async {
    final m = await hub.chat(id, act, args);
    if (m['ok'] == false) throw ChatException('${m['error'] ?? 'unknown'}');
    return m;
  }

  /// [device]'s own line of its own `chat_ls`; null: no answer within [direct].
  Future<Map<String, Object?>?> _own(String device) async {
    try {
      final m = await _ask(device, 'ls').timeout(direct);
      for (final h in (m['hosts'] as List?) ?? const []) {
        if (h is Map && h['local'] == true && h['device'] == device) return h.cast<String, Object?>();
      }
    } catch (_) {
      // As if not asked: the next refresh asks again.
    }
    return null;
  }

  bool _reached(String device) => reach?.call(device) == ChatReach.online;

  @override
  Future<ChatBoard> ls() async {
    final at = _via();
    final m = await _ask(at, 'ls');
    final r = reach;
    if (r == null) return ChatBoard.fromJson(m);
    final seats = [for (final h in (m['hosts'] as List?) ?? const []) if (h is Map) h.cast<String, Object?>()];
    final how = {for (final h in seats) if (h['device'] case final String d) d: d == at ? ChatReach.online : r(d)};
    // Every device to ask itself at once: one slow one does not hold up the table.
    final asks = {
      for (final h in seats)
        if (h['device'] case final String d when d != at && how[d] == ChatReach.online && !chatLineGood(h)) d: _own(d),
    };
    final own = {for (final e in asks.entries) e.key: await e.value};
    final now = _now();
    final hosts = <Map<String, Object?>>[];
    for (final h in seats) {
      final d = h['device'];
      if (d is! String) continue;
      final kept = _shown[d];
      final before = kept != null && now.difference(kept.$2) <= keep ? kept.$1 : null;
      final line = chatReachLine(h, reach: how[d]!, own: own[d], before: before);
      // Kept only as it was asked now: a line shown again from before does not keep itself.
      if (how[d] == ChatReach.online && (own[d] != null || chatLineGood(h))) _shown[d] = (line, now);
      hosts.add(line);
    }
    return ChatBoard.fromJson({...m, 'hosts': hosts});
  }

  /// Asked of [device] itself when this one reaches it, else (or when that did not answer) of [via]; neither: why, as this
  /// one sees it (`not reached` rather than the other's `unknown device`).
  Future<Map<String, dynamic>> _either(String device, String act, Map<String, Object?> args) async {
    ChatException? own;
    if (_reached(device) && device != via()) {
      try {
        return await _ask(device, act, args).timeout(direct * 2);
      } on ChatException catch (e) {
        own = e;
      } on HubException catch (e) {
        own = ChatException(e.message);
      } on TimeoutException {
        own = ChatException('no reply');
      }
    }
    try {
      return await _ask(_via(), act, args);
    } on HubException catch (e) {
      throw own ?? ChatException(e.message);
    } on ChatException catch (e) {
      if (e.code != 'unknown device' || reach == null) throw own ?? e;
      throw own ?? ChatException(reach!(device) == ChatReach.none ? chatNotReached : 'offline');
    }
  }

  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async => ChatLog.fromJson(
      device, await _either(device, 'log', {'device': device, 'limit': limit, if (sent.isNotEmpty) 'sent': _sent(sent)}));

  /// [log]'s answer as it came, asked the same way (the character table's `rt` bridge hands it to the page as
  /// `rapp chat log --json` prints it). Throws [ChatException] as [log] does.
  Future<Map<String, dynamic>> logAnswer(String device, {int limit = 20}) =>
      _either(device, 'log', {'device': device, 'limit': limit});

  @override
  Future<void> seen(String device) => _either(device, 'seen', {'device': device});

  @override
  Future<ChatSend> say(String? device, String text, {bool queue = false, String? trace}) async {
    if (device == null) return ChatSend.notSent(text, 'no lead', queue: queue);
    try {
      final m = await hub.chat(device, 'say', {'device': device, 'text': text, if (queue) 'queue': true, 'trace': ?trace});
      return ChatSend.fromJson(text, m, queue: queue);
    } on HubException catch (e) {
      return ChatSend.notSent(text, e.message, queue: queue);
    }
  }

  @override
  Future<void> stop(String device) => _ask(device, 'stop', {'device': device});

  /// To the Host's own device, as a line goes. Not `id`: that is the hub's word for the device asked.
  @override
  Future<void> unsay(String device, int heldId) async {
    try {
      await _ask(device, 'unsay', {'device': device, 'held_id': heldId});
    } on HubException catch (e) {
      throw ChatException(e.message);
    }
  }

  @override
  Future<void> seat(List<String> order) => _ask(_via(), 'seat', {'op': 'set', 'order': order});

  @override
  Future<void> honor(String device) => _ask(_via(), 'seat', {'op': 'honor', 'device': device});

  @override
  Future<int> first() async => _firstOf(await _ask(_via(), 'seat', {'op': 'ls'}));

  @override
  Future<void> setFirst(int n) => _firstSet(() => _ask(_via(), 'seat', {'op': 'first', 'first': n}));
}

/// By this computer's service (`rapp chat`'s IPC).
class ServiceChatSource implements ChatSource {
  ServiceChatSource(this.connect);

  /// A connection for one command; closed after it.
  final Future<ServiceConnection> Function() connect;

  Future<Map<String, dynamic>> _raw(Map<String, dynamic> cmd) async {
    final c = await connect();
    try {
      return await c.requestRaw(cmd);
    } finally {
      unawaited(c.close());
    }
  }

  Future<Map<String, dynamic>> _ask(Map<String, dynamic> cmd) async {
    final m = await _raw(cmd);
    if (m['ok'] == false) throw ChatException('${m['error'] ?? 'unknown'}');
    return m;
  }

  @override
  Future<ChatBoard> ls() async => ChatBoard.fromJson(await _ask({'cmd': 'chat_ls'}));

  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async => ChatLog.fromJson(
      device, await _ask({'cmd': 'chat_log', 'device': device, 'limit': limit, if (sent.isNotEmpty) 'sent': _sent(sent)}));

  @override
  Future<void> seen(String device) => _ask({'cmd': 'chat_seen', 'device': device});

  @override
  Future<ChatSend> say(String? device, String text, {bool queue = false, String? trace}) async {
    try {
      final m = await _raw({'cmd': 'chat_say', 'device': ?device, 'text': text, if (queue) 'queue': true, 'trace': ?trace});
      return ChatSend.fromJson(text, m, queue: queue);
    } on ServiceException catch (e) {
      return ChatSend.notSent(text, e.code ?? e.said, queue: queue);
    }
  }

  @override
  Future<void> stop(String device) => _ask({'cmd': 'chat_stop', 'device': device});

  @override
  Future<void> unsay(String device, int heldId) => _ask({'cmd': 'chat_unsay', 'device': device, 'held_id': heldId});

  @override
  Future<void> seat(List<String> order) => _ask({'cmd': 'chat_seat', 'op': 'set', 'order': order});

  @override
  Future<void> honor(String device) => _ask({'cmd': 'chat_seat', 'op': 'honor', 'device': device});

  @override
  Future<int> first() async => _firstOf(await _ask({'cmd': 'chat_seat', 'op': 'ls'}));

  @override
  Future<void> setFirst(int n) => _firstSet(() => _ask({'cmd': 'chat_seat', 'op': 'first', 'first': n}));
}
