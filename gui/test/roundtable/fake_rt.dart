// Fakes for the round table's tests: a chat source with Hosts set by hand, a canvas link whose derive lays one node per
// record out as the template roundtable would (seat 0 left, 1 right…), and a recogniser that hears what it is told.
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/roundtable/roundtable_overlay.dart';

Map<String, Object?> hostJson(String device, int seat,
        {String status = 'idle',
        String? name,
        Map<String, Object?>? ask,
        int? since,
        Map<String, Object?>? last,
        Map<String, Object?>? fromHost,
        bool honor = false,
        bool lead = false,
        int? staleAt}) =>
    {
      'device': device,
      'device_name': 'dev-$device',
      'name': name ?? 'Host $device',
      'status': status,
      'seat': seat,
      'term': 'term:pty:$device',
      'honor': honor,
      'lead': lead,
      'since': ?since,
      'ask': ?ask,
      'last': ?last,
      'from_host': ?fromHost,
      'stale_at': ?staleAt,
    };

class FakeChat implements ChatSource {
  FakeChat(this.hosts);
  List<Map<String, Object?>> hosts;
  Object? fail;
  final said = <(String?, String)>[];
  final queued = <bool>[];
  Map<String, Object?> Function(String? device, String text) answer =
      (_, _) => {'ok': true, 'result': 'sent', 'when': 'now', 'sent_at': 100};

  @override
  Future<ChatBoard> ls() async {
    if (fail case final f?) throw f;
    return ChatBoard.fromJson({
      'hosts': hosts,
      'honor': (hosts.where((h) => h['honor'] == true).firstOrNull ?? hosts.firstOrNull)?['device'],
      'lead': hosts.where((h) => h['lead'] == true).firstOrNull?['device'],
    });
  }

  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async => ChatLog(device: device);
  @override
  Future<void> seen(String device) async {}
  @override
  Future<ChatSend> say(String? device, String text, {bool queue = false, String? trace}) async {
    said.add((device, text));
    queued.add(queue);
    return ChatSend.fromJson(text, answer(device, text));
  }

  @override
  Future<void> stop(String device) async {}
  @override
  Future<void> unsay(String device, int heldId) async {}
  @override
  Future<void> seat(List<String> order) async {
    if (seatFails case final f?) throw ChatException(f);
    orders.add(order);
    hosts = [for (final h in hosts) {...h, 'seat': order.contains(h['device']) ? order.indexOf(h['device'] as String) : h['seat']}];
  }

  /// Every seat order written, in order; [seatFails]: the next one is refused with this code.
  final orders = <List<String>>[];
  String? seatFails;

  /// The devices put in the seat of honour, in order; [honorFails]: the next one is refused with this code.
  final honored = <String>[];
  String? honorFails;
  /// What the first ring holds (chat_seat op first), and what was set.
  int firstIs = 6;
  final firstSet = <int>[];
  Object? firstFails;

  @override
  Future<int> first() async => firstIs;

  @override
  Future<void> setFirst(int n) async {
    if (firstFails != null) throw firstFails!;
    firstSet.add(n);
    firstIs = n;
  }

  @override
  Future<void> honor(String device) async {
    if (honorFails case final f?) throw ChatException(f);
    honored.add(device);
    hosts = [for (final h in hosts) {...h, 'honor': h['device'] == device}];
  }
}

/// A link whose derive puts the container and one node per record (`rt/k/<key>`), seats alternating left and right
/// (rapp.data.ring.side, as the template roundtable says); [titles] overrides what a node says, as a page that changed
/// its words would show.
class FakeRtLink implements CanvasLink {
  final derives = <List<Map<String, Object?>>>[];
  final titles = <String, String>{};
  bool failDerive = false;
  int diffs = 0;

  /// What files() answers; null: no ~roundtable on this computer.
  FilesReply? filesReply;
  final bundles = <Map<String, Object?>>[];
  final filesAsked = <String?>[];

  @override
  String? localId = 'me';
  @override
  bool online(String device) => true;
  @override
  Future<ListReply> list(String device, String project) async => const ListReply(null, []);
  @override
  Future<FilesReply> files(String device, String project, String file, {String? digest}) async {
    filesAsked.add(digest);
    final r = filesReply;
    if (r == null) throw const CanvasFail('no_dir');
    return r;
  }
  @override
  Future<Uint8List> projectFile(String device, String project, String path) async => Uint8List(0);
  @override
  Future<String> place(String device, String project, String file, String node, CanvasRect r) async => 'd';

  @override
  Future<({Map<String, Object?> scene, List<Map<String, Object?>> problems})> derive({
    required Map<String, Object?> bundle,
    required List<Map<String, Object?>> records,
    required String scope,
    required int now,
  }) async {
    if (failDerive) throw const CanvasFail('offline');
    derives.add(records);
    bundles.add(bundle);
    final nodes = <Object?>[
      {'id': 'rt', 'type': 'group', 'x': 0, 'y': 0, 'width': 1480, 'height': 1140, 'rapp': {'v': 1, 'role': 'frame', 'template': 'roundtable'}},
    ];
    final edges = <Object?>[];
    for (final r in records) {
      if (r['type'] == 'link') {
        final l = r['link'] as Map;
        edges.add({
          'id': 'rt/l/${r['id']}',
          'fromNode': 'rt/k/${l['from']}',
          'toNode': 'rt/k/${l['to']}',
          'rapp': {'v': 1, 'role': 'link', 'record': r['id'], 'rel': l['rel']},
        });
        continue;
      }
      final key = r['key'] as String;
      final seat = ((r['fields'] as Map?)?['seat'] as int?) ?? -1;
      final host = key.startsWith('seat:');
      final x = !host ? 640 : (seat.isEven ? 300 - 100 * (seat ~/ 2) : 1000 + 100 * (seat ~/ 2));
      nodes.add({
        'id': 'rt/k/$key',
        'type': 'text',
        'text': titles[key] ?? r['title'],
        'x': x,
        'y': host ? 300 : 900,
        'width': 220,
        'height': 216,
        'rapp': {
          'v': 1,
          'role': 'card',
          'frame': 'rt',
          'record': r['id'],
          'key': key,
          // Six to the first ring, as ring.rs has it; the rest behind.
          if (host) 'data': {'ring': {'spot': 'seat', 'slot': seat, 'ring': seat >= 6 ? 1 : 0, 'side': seat.isEven ? 'left' : 'right'}},
        },
      });
    }
    return (scene: <String, Object?>{'nodes': nodes, 'edges': edges, 'rapp': {'v': 1, 'kind': 'scene'}}, problems: const <Map<String, Object?>>[]);
  }

  @override
  Future<Map<String, Object?>> diff(Map<String, Object?> prev, Map<String, Object?> next) async {
    diffs++;
    Map<String, String> byId(Map<String, Object?> s) => {for (final n in s['nodes'] as List) (n as Map)['id'] as String: jsonEncode(n)};
    final a = byId(prev), b = byId(next);
    return {
      'v': 1,
      'upsert': {'nodes': [for (final n in next['nodes'] as List) if (a[(n as Map)['id']] != b[n['id']]) n], 'edges': <Object?>[]},
      'remove': {'nodes': [for (final id in a.keys) if (!b.containsKey(id)) id], 'edges': <Object?>[]},
    };
  }
}

class FakeVoice extends ChangeNotifier implements RtVoice {
  String heard = '';
  bool canStart = true;
  int starts = 0, stops = 0, cancels = 0;

  /// What [stop] ends with instead of [heard] (a recogniser interrupted, or one whose final came empty).
  String? stopsWith;

  /// [stop] clears what is shown too (an empty final), as VoiceInput does.
  bool clearOnStop = false;

  /// Words shown while listening, as a partial: the listeners hear of them.
  void show(String words) {
    heard = words;
    notifyListeners();
  }

  @override
  String get text => heard;
  @override
  Future<bool> start() async {
    starts++;
    return canStart;
  }

  @override
  Future<String> stop() async {
    stops++;
    final out = stopsWith ?? heard;
    if (clearOnStop) show('');
    return out;
  }

  @override
  Future<void> cancel() async => cancels++;
}
