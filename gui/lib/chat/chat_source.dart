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
  /// throws: what did not go is a [ChatSend] that says why.
  Future<ChatSend> say(String? device, String text, {bool queue = false});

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

/// By the hub: [via] is the device asked for the list, the seats and the chats (it asks the others); a line and a stop go to
/// the Host's own device, as the owner's (no source at its end).
class HubChatSource implements ChatSource {
  HubChatSource(this.hub, {required this.via});
  final HubClient hub;

  /// The device that answers for all: null while none is online.
  final String? Function() via;

  String _via() => via() ?? (throw ChatException('offline'));

  Future<Map<String, dynamic>> _ask(String id, String act, [Map<String, Object?> args = const {}]) async {
    final m = await hub.chat(id, act, args);
    if (m['ok'] == false) throw ChatException('${m['error'] ?? 'unknown'}');
    return m;
  }

  @override
  Future<ChatBoard> ls() async => ChatBoard.fromJson(await _ask(_via(), 'ls'));

  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async =>
      ChatLog.fromJson(device, await _ask(_via(), 'log', {'device': device, 'limit': limit, if (sent.isNotEmpty) 'sent': _sent(sent)}));

  @override
  Future<void> seen(String device) => _ask(_via(), 'seen', {'device': device});

  @override
  Future<ChatSend> say(String? device, String text, {bool queue = false}) async {
    if (device == null) return ChatSend.notSent(text, 'no lead', queue: queue);
    try {
      final m = await hub.chat(device, 'say', {'device': device, 'text': text, if (queue) 'queue': true});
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
  Future<ChatSend> say(String? device, String text, {bool queue = false}) async {
    try {
      final m = await _raw({'cmd': 'chat_say', 'device': ?device, 'text': text, if (queue) 'queue': true});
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
