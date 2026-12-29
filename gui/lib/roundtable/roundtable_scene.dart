// What the round table's canvas is drawn from (round-table spec §5, §13; S4 contract §1, §3, §6): the source file kept in
// the app, the records the app feeds the derivation (the hub's canvas_derive), and the rapp.seat the app puts on the seat,
// owner and summary nodes after it. Pure functions; the controller asks and the page draws.
import 'dart:convert';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart' show StringCharacters;

import '../chat/chat_model.dart';
import '../chat/chat_words.dart' show chatRoleWords;
import '../chat/metric_bar.dart';
import '../l10n/chat/chat_l10n.dart';
import 'rt_avatars.dart' show RtPicture;

/// The records' scope: the round table belongs to no project.
const rtScope = '~roundtable';

/// The round table's source among this computer's `~roundtable` files (rust/service/src/canvas.rs).
const rtLocalFile = 'canvas/roundtable.canvas';

/// The source's path in the package the derivation takes.
const rtSourcePath = 'roundtable.canvas';

/// The default source (contract §6), as docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/roundtable.canvas
/// has it (test/roundtable/roundtable_scene_test.dart compares the two).
const rtSourceText = '''{
  "rapp": { "v": 1, "kind": "source" },
  "nodes": [
    { "id": "rt", "type": "group", "x": 0, "y": 0, "width": 1480, "height": 1140, "label": "圆桌",
      "rapp": { "v": 1, "role": "frame", "template": "roundtable",
                "source": { "gather": { "layers": ["personal"], "kind": ["seat", "summary"] } } } }
  ],
  "edges": []
}
''';

/// The package canvas_derive takes: the source, no templates of its own (roundtable is built in), no diagrams.
Map<String, Object?> rtBundle([String text = rtSourceText]) => {
      'source': {'path': rtSourcePath, 'text': text},
      'templates': <String, Object?>{},
      'files': <String, Object?>{},
    };

/// How long a line one Host sent another keeps the faint line between their seats (spec §5.7, §17: 10 minutes).
const rtLineFor = Duration(minutes: 10);

String rtSeatKey(String device) => 'seat:$device';
const rtMeKey = 'me';
const rtSummaryKey = 'summary';

/// The seat's device of key [key] (`seat:<device>`); null for any other key.
String? rtSeatDevice(String? key) => key != null && key.startsWith('seat:') && key.length > 5 ? key.substring(5) : null;

/// The device [h]'s latest line came from, when it is another seated Host's and within [rtLineFor] of [now] (Unix
/// seconds): the faint line runs from that seat to [h]'s. A line from a terminal on [h]'s own device (a crew) is none.
String? rtLineFrom(ChatHost h, Set<String> seated, int now) {
  final f = h.fromHost;
  if (f == null) return null;
  final dev = f['device'], at = f['at'];
  if (dev is! String || dev.isEmpty || dev == h.device || !seated.contains(dev)) return null;
  if (at is! num || now - at.toInt() > rtLineFor.inSeconds || now - at.toInt() < -60) return null;
  return dev;
}

/// The Hosts with a seat, nearest first.
List<ChatHost> rtSeated(ChatBoard b) {
  final out = [for (final h in b.hosts) if (h.seat != null) h];
  out.sort((a, c) => a.seat!.compareTo(c.seat!));
  return out;
}

/// What the owner's seat says (spec §5.2): how the Host in the seat of honour calls the owner; it has none, the nearest
/// Host on the other side; none either, [you]. [callOf] is each device's Host's profile.call.
String rtCall(ChatBoard b, String? Function(String device) callOf, String you) {
  final seated = rtSeated(b);
  final honor = seated.where((h) => h.device == b.honor).firstOrNull ?? seated.firstOrNull;
  String? of(ChatHost? h) {
    final c = h == null ? null : callOf(h.device);
    return c != null && c.trim().isNotEmpty ? c.trim() : null;
  }

  final own = of(honor);
  if (own != null || honor == null) return own ?? you;
  // Seats alternate: 0 left, 1 right, 2 left… The other side is the other parity.
  final side = honor.seat! % 2;
  final other = seated.where((h) => h.seat! % 2 != side).firstOrNull;
  return of(other) ?? you;
}

/// The summary's words (spec §5.5): 「N 件等你 · M 位有话说」, or 「都没事」 (and it cannot be tapped). No 「›」: what draws a
/// button that can be tapped adds it.
({String text, bool enabled}) rtSummary(ChatL10n w, ChatBoard b) {
  final n = b.hosts.where((h) => h.status == ChatStatus.needsYou).length;
  final m = b.hosts.where((h) => h.status == ChatStatus.news).length;
  if (n == 0 && m == 0) return (text: w.rtAllQuiet, enabled: false);
  if (n == 0) return (text: w.rtSummaryNews(m), enabled: true);
  if (m == 0) return (text: w.rtSummaryNeeds(n), enabled: true);
  return (text: w.rtSummaryJoin(w.rtSummaryNeeds(n), w.rtSummaryNews(m)), enabled: true);
}

/// The records fed to the derivation (contract §1), all of the owner's [me] device at [now]: one seat per seated Host,
/// the owner's seat titled [call], the summary titled [summary], and a link for each faint line.
List<Map<String, Object?>> rtRecords({
  required ChatBoard board,
  required String me,
  required String call,
  required String summary,
  required int now,
}) {
  var seq = 0;
  Map<String, Object?> rec(Map<String, Object?> r) => {
        ...r,
        'seq': ++seq,
        'at': now,
        'scope': rtScope,
        'layer': 'personal',
        'by': {'device': me, 'who': 'program'},
      };
  final seated = rtSeated(board);
  final ids = {for (final h in seated) h.device};
  return [
    for (final h in seated)
      rec({
        'id': rtSeatKey(h.device),
        'kind': 'seat',
        'key': rtSeatKey(h.device),
        'title': h.name,
        'text': h.last?.text ?? '',
        'fields': {'seat': h.seat},
      }),
    // The owner's record says how many the first ring holds (rt-ring; rust/canvas/src/derive/ring.rs).
    rec({'id': rtMeKey, 'kind': 'seat', 'key': rtMeKey, 'title': call, 'fields': {'seat': -1, 'first': board.first}}),
    rec({'id': rtSummaryKey, 'kind': 'summary', 'key': rtSummaryKey, 'title': summary}),
    for (final h in seated)
      if (rtLineFrom(h, ids, now) case final from?)
        rec({
          'type': 'link',
          'id': 'line:$from:${h.device}',
          'link': {'from': rtSeatKey(from), 'to': rtSeatKey(h.device), 'rel': 'says'},
        }),
  ];
}

/// The records as compared from one round to the next: their time left out, so the same seats derive once.
String rtRecordsSig(List<Map<String, Object?>> records) =>
    jsonEncode([for (final r in records) Map<String, Object?>.of(r)..remove('at')]);

/// The first character of [name] (an avatar's letter), upper case for a Latin one.
String rtInitial(String name) {
  final t = name.trim();
  if (t.isEmpty) return '?';
  return t.characters.first.toUpperCase();
}

String rtStatusJson(ChatStatus s) => switch (s) {
      ChatStatus.needsYou => 'needs_you',
      ChatStatus.news => 'news',
      ChatStatus.working => 'working',
      ChatStatus.idle => 'idle',
      ChatStatus.offline => 'offline',
    };

/// The two bars over [who]'s avatar, as rapp.seat has them (contract §3): value null while none is linked.
List<Map<String, Object?>> rtBars(ChatL10n w, MetricBoard m, String who, DateTime now) => [
      for (final s in m.slots(who))
        {
          'abbr': s.abbr,
          'value': s.metric?.value.round(),
          'level': (s.metric?.level ?? MetricLevel.ok).name,
          if (s.metric?.stale ?? false) 'stale': true,
          if (s.metric == null)
            'words': w.metricNotLinked
          else if (s.metric!.stale)
            'words': metricAge(w, s.metric!.at, now),
        },
    ];

/// The top bar's line once the Hosts came (sketch 03): 「5 位在 · 1 位离线」, the offline half only when there are any; null
/// with no Host seated.
String? rtPresence(ChatL10n w, ChatBoard b) {
  final seated = rtSeated(b);
  if (seated.isEmpty) return null;
  final away = seated.where((h) => h.status == ChatStatus.offline).length;
  final here = w.rtHere(seated.length - away);
  return away == 0 ? here : w.rtSummaryJoin(here, w.rtAway(away));
}

/// Where the card of what a Host asks is, in the canvas page's window (CSS pixels, the same as the app's logical ones):
/// the page draws a line from that Host's avatar to it (spec §5.4).
typedef RtCardAt = ({String device, int x, int y, int width, int height});

/// The page's view when it fits the scene (gui/pages/src/canvas/view.ts fitView, FIT_MARGIN): the whole of every node in a
/// [size] window with 24 round it, never above 100 %, in the middle. Screen = x + world × scale.
({double x, double y, double scale})? rtFitView(Map<String, Object?>? scene, ui.Size size) {
  final nodes = scene?['nodes'];
  if (nodes is! List || size.width <= 0 || size.height <= 0) return null;
  double x0 = double.infinity, y0 = double.infinity, x1 = double.negativeInfinity, y1 = double.negativeInfinity;
  for (final n in nodes) {
    if (n is! Map) continue;
    final x = n['x'], y = n['y'], w = n['width'], h = n['height'];
    if (x is! num || y is! num || w is! num || h is! num) continue;
    x0 = math.min(x0, x.toDouble());
    y0 = math.min(y0, y.toDouble());
    x1 = math.max(x1, (x + w).toDouble());
    y1 = math.max(y1, (y + h).toDouble());
  }
  if (x0 == double.infinity || !(x1 > x0) || !(y1 > y0)) return null;
  const margin = 24.0 * 2;
  final scale = math.min(math.min((size.width - margin) / (x1 - x0), (size.height - margin) / (y1 - y0)), 1.0).clamp(0.05, 4.0);
  return (x: (size.width - (x1 - x0) * scale) / 2 - x0 * scale, y: (size.height - (y1 - y0) * scale) / 2 - y0 * scale, scale: scale);
}

/// Where the node with rapp.key [key] is in a [size] window that fits [scene], as a rect; null when it is not drawn.
ui.Rect? rtOnScreen(Map<String, Object?>? scene, String key, ui.Size size) {
  final v = rtFitView(scene, size);
  final nodes = scene?['nodes'];
  if (v == null || nodes is! List) return null;
  for (final n in nodes) {
    if (n is! Map) continue;
    final rapp = n['rapp'];
    if (rapp is! Map || rapp['key'] != key) continue;
    final x = n['x'], y = n['y'], w = n['width'], h = n['height'];
    if (x is! num || y is! num || w is! num || h is! num) return null;
    return ui.Rect.fromLTWH(v.x + x * v.scale, v.y + y * v.scale, w * v.scale, h * v.scale);
  }
  return null;
}

/// How far the card stands off its seat, and off the window's edge.
const rtCardGap = 8.0, rtCardEdge = 12.0;

/// Where the card of [device]'s question goes (spec §5.4, sketch 04): out of its seat towards the middle of the table, its
/// top level with the seat's, in a [size] window that fits [scene]; kept inside the window. Null when the seat is not drawn
/// or the window is too small for the card: the card then stays where it was before (bottom left).
ui.Offset? rtCardSpot(Map<String, Object?>? scene, String device, ui.Size size, ui.Size card) {
  final key = rtSeatKey(device);
  final seat = rtOnScreen(scene, key, size);
  if (seat == null) return null;
  final maxX = size.width - rtCardEdge - card.width, maxY = size.height - rtCardEdge - card.height;
  if (maxX < rtCardEdge || maxY < rtCardEdge) return null;
  final right = rtOnRight(scene, key) ?? false;
  final x = right ? seat.left - rtCardGap - card.width : seat.right + rtCardGap;
  return ui.Offset(x.clamp(rtCardEdge, maxX), seat.top.clamp(rtCardEdge, maxY));
}

/// The rapp.seat of the Host [h] (contract §3). [dim]: another seat is held. [talk]: its avatar is held and listened to.
/// [card]: where the card of what it asks is, in the page's window. [avatar]: its picture as the page was given it
/// (rt_avatars.dart), by its key; without one yet the page draws the ring and the mark only. [behind]: it sits behind the
/// first ring (rt-ring): the page shows its avatar, name, roles and mark only, the rest when pointed at or opened.
Map<String, Object?> rtHostSeat(ChatL10n w, ChatHost h, MetricBoard m, DateTime now,
    {bool dim = false, bool talk = false, RtCardAt? card, RtPicture? avatar, List<String> roles = const [], bool behind = false}) {
  final offline = h.status == ChatStatus.offline;
  final seen = h.staleAt ?? h.last?.at;
  final line = h.last?.text;
  return {
    'kind': 'host',
    'status': rtStatusJson(h.status),
    'initial': rtInitial(h.name),
    if (avatar != null) 'avatar': avatar.key,
    if (avatar != null && avatar.photo) 'photo': true,
    'name': h.name,
    // What it is for (PM · rApp, 畅想家): a tag under its name, plainer to see than the marks (东家 12-25).
    if (roles.isNotEmpty) 'roles': roles,
    // The device by the name it is shown with everywhere.
    'device': h.deviceName,
    if (line != null && line.isNotEmpty) 'line': line,
    if (h.status == ChatStatus.news) 'strong': true,
    // A device the one that answered never connected to: nothing to be said or read from here (rt-ring).
    if (h.unknownDevice)
      'note': w.chatWhyNotLinked(h.deviceName)
    // This phone or tablet does not reach its device: said so, never 「离线」 (rt-reach).
    else if (h.notReached)
      'note': w.chatNotReached
    else if (offline)
      'note': seen == null ? w.chatStatusOffline : w.rtOfflineSince(metricAge(w, seen, now)),
    'marks': [if (h.honor) w.rtHonor, if (h.lead) w.rtLead],
    'bars': rtBars(w, m, h.device, now),
    if (dim) 'dim': true,
    if (talk) 'talk': true,
    if (card != null) 'card': {'x': card.x, 'y': card.y, 'width': card.width, 'height': card.height},
    if (behind) 'fold': true,
  };
}

/// Whether node [n] sits behind the first ring: its `rapp.data.ring.ring` is 1 or more (rust/canvas/src/derive/ring.rs).
bool rtBehind(Object? n) {
  final rapp = n is Map ? n['rapp'] : null;
  final data = rapp is Map ? rapp['data'] : null;
  final ring = data is Map ? data['ring'] : null;
  final k = ring is Map ? ring['ring'] : null;
  return k is num && k >= 1;
}

/// [scene] with rapp.seat on the seat, owner and summary nodes (found by their rapp.key): what the page draws them with.
/// [holding]: the device whose avatar is held; every other seat, and the owner's, is dimmed; [holdingMe]: it was the
/// owner's own seat that was held (said to the group, [holding] taking it up): only that seat is lit. [card]: where the
/// card of what a Host asks is (the page joins it to that seat). [avatarOf]: each Host's avatar (rt_avatars.dart).
/// [owner]: the owner's picture (你的头像, owner-face spec): the owner's seat draws it; none, its initial. [scene] is not
/// changed.
Map<String, Object?> rtWithSeats(
  Map<String, Object?> scene, {
  required ChatL10n w,
  required ChatBoard board,
  required MetricBoard metrics,
  required String call,
  required DateTime now,
  String? holding,
  bool holdingMe = false,
  RtCardAt? card,
  RtPicture? Function(ChatHost h)? avatarOf,
  RtPicture? owner,
  String? Function(String project)? projectName,
}) {
  final nodes = scene['nodes'];
  if (nodes is! List) return Map<String, Object?>.of(scene);
  final hosts = {for (final h in board.hosts) h.device: h};
  final sum = rtSummary(w, board);
  final rings = rtRings(scene);
  final out = <Object?>[];
  for (final n in nodes) {
    final rapp = n is Map ? n['rapp'] : null;
    final key = rapp is Map ? rapp['key'] : null;
    final dev = rtSeatDevice(key is String ? key : null);
    Map<String, Object?>? seat;
    if (key == rtMeKey) {
      seat = {
        'kind': 'me',
        'initial': rtInitial(call),
        if (owner != null) 'avatar': owner.key,
        'name': call,
        'bars': rtBars(w, metrics, 'me', now),
        if (holding != null && !holdingMe) 'dim': true,
        if (holding != null && holdingMe) 'talk': true,
      };
    } else if (key == rtSummaryKey) {
      seat = {'kind': 'summary', 'initial': '', 'name': '', 'text': sum.text, 'enabled': sum.enabled, 'rings': rings};
    } else if (dev != null && hosts[dev] != null) {
      final held = holding != null && holding == dev && !holdingMe;
      seat = rtHostSeat(w, hosts[dev]!, metrics, now,
          dim: holding != null && !held,
          talk: held,
          card: card != null && card.device == dev ? card : null,
          avatar: avatarOf?.call(hosts[dev]!),
          roles: chatRoleWords(w, hosts[dev]!.roles, projectName: projectName),
          behind: rtBehind(n));
    }
    if (seat == null || n is! Map || rapp is! Map) {
      out.add(n);
      continue;
    }
    out.add({
      ...Map<String, Object?>.from(n),
      'rapp': {...Map<String, Object?>.from(rapp), 'seat': seat},
    });
  }
  return {...scene, 'nodes': out};
}

/// [scene] mirrored left to right about the round table's middle (上位在右手, spec §5.1): every node's x, each seat's
/// `rapp.data.ring.side`, and the sides a line leaves and meets its seats by. The derivation always lays the ring out
/// with the seat of honour on the owner's left; this is the app's own turn of it. [scene] is not changed.
Map<String, Object?> rtMirrored(Map<String, Object?> scene) {
  final nodes = scene['nodes'];
  if (nodes is! List) return scene;
  num? mid;
  for (final n in nodes) {
    final rapp = n is Map ? n['rapp'] : null;
    if (n is Map && n['type'] == 'group' && rapp is Map && rapp['template'] == 'roundtable' && n['x'] is num && n['width'] is num) {
      mid = (n['x'] as num) + (n['width'] as num) / 2;
      break;
    }
  }
  if (mid == null) return scene;
  String? other(Object? side) => switch (side) { 'left' => 'right', 'right' => 'left', _ => null };
  Object? turn(Object? n) {
    if (n is! Map) return n;
    final out = Map<String, Object?>.from(n);
    final x = n['x'], w = n['width'];
    if (x is num && w is num) {
      final v = 2 * mid! - x - w;
      out['x'] = v == v.roundToDouble() ? v.round() : v;
    }
    final rapp = n['rapp'];
    final data = rapp is Map ? rapp['data'] : null;
    final ring = data is Map ? data['ring'] : null;
    final s = ring is Map ? other(ring['side']) : null;
    if (s != null) {
      out['rapp'] = {
        ...Map<String, Object?>.from(rapp as Map),
        'data': {...Map<String, Object?>.from(data as Map), 'ring': {...Map<String, Object?>.from(ring), 'side': s}},
      };
    }
    return out;
  }

  Object? turnEdge(Object? e) {
    if (e is! Map) return e;
    final out = Map<String, Object?>.from(e);
    for (final k in ['fromSide', 'toSide']) {
      if (other(e[k]) case final s?) out[k] = s;
    }
    return out;
  }

  final edges = scene['edges'];
  return {
    ...scene,
    'nodes': [for (final n in nodes) turn(n)],
    if (edges is List) 'edges': [for (final e in edges) turnEdge(e)],
  };
}

/// How many rings the table is laid out in: the round-table container's `rapp.data.rings` (1, 2, 3…); 1 when it says none.
int rtRings(Map<String, Object?>? scene) {
  final nodes = scene?['nodes'];
  if (nodes is! List) return 1;
  for (final n in nodes) {
    if (n is! Map || n['type'] != 'group') continue;
    final rapp = n['rapp'];
    if (rapp is! Map || rapp['template'] != 'roundtable') continue;
    final data = rapp['data'];
    final r = data is Map ? data['rings'] : null;
    return r is num && r >= 1 ? r.toInt() : 1;
  }
  return 1;
}

/// What a tap on [id] is about: the rapp.key of that node of [scene], else what the id says after the container's
/// `rt/k/` (a node) or `rt/l/` (a line), else the id itself.
String rtKeyOf(Map<String, Object?>? scene, String id) {
  final nodes = scene?['nodes'];
  if (nodes is List) {
    for (final n in nodes) {
      if (n is Map && n['id'] == id) {
        final rapp = n['rapp'];
        final key = rapp is Map ? rapp['key'] : null;
        if (key is String && key.isNotEmpty) return key;
      }
    }
  }
  for (final p in const ['/k/', '/l/']) {
    final at = id.indexOf(p);
    if (at > 0) return id.substring(at + 3);
  }
  return id;
}

/// Whether the node with rapp.key [key] sits right of the table's middle: its chat comes in from the left then (spec
/// §5.6). The template says so (`rapp.data.ring.side`); without it, the node's middle against the container's. Null when
/// it is not in [scene].
bool? rtOnRight(Map<String, Object?>? scene, String key) {
  final nodes = scene?['nodes'];
  if (nodes is! List) return null;
  num? mid;
  num? centre;
  for (final n in nodes) {
    if (n is! Map) continue;
    final rapp = n['rapp'];
    if (rapp is Map && rapp['key'] == key) {
      final data = rapp['data'];
      final ring = data is Map ? data['ring'] : null;
      final side = ring is Map ? ring['side'] : null;
      if (side == 'right' || side == 'left') return side == 'right';
    }
    final x = n['x'], wd = n['width'];
    if (x is! num || wd is! num) continue;
    if (n['type'] == 'group' && rapp is Map && rapp['template'] == 'roundtable') mid ??= x + wd / 2;
    if (rapp is Map && rapp['key'] == key) centre = x + wd / 2;
  }
  if (centre == null) return null;
  return centre > (mid ?? 740);
}
