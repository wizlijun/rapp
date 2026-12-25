// Where the owner put each Host's seat at the round table by hand (rt-desk 12-25: 自由拖放, 记住每个人的位置, 排整齐).
//
// Kept as a synced document (`rt-spots`, the center service's prefs, like 常用语 and 它叫你): every device draws the same
// table. Without a center service it stays on this device, as the seat order does. Spots are in the round table's own
// units (the 1480 × 1140 container the derivation lays out), always as with the seat of honour on the owner's left: the
// right hand mirrors them with the rest (rtMirrored). A seat with no spot sits where the derivation puts it (by its seat
// number). `{"spots": {device: {"x", "y", "set"}}, "cleared"}`: `set` when that seat was put there, `cleared` when
// 排整齐 took them all away (ms); kept on this device in `devices/<id>/rt-spots.json` as `{"at", "doc"}`.
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

import '../l10n/root/root_now.dart';
import '../state/doc_sync.dart';
import 'roundtable_scene.dart' show rtSeatDevice, rtSeatKey;

const rtSpotsFile = 'rt-spots.json';

/// A seat's top left corner, in the round table's units.
typedef RtSpot = ({int x, int y});

/// What the round table reads and writes (the synced document, or a test's).
abstract class RtSpotStore {
  /// Each device's spot.
  Map<String, RtSpot> get spots;

  /// [device]'s seat put at [at].
  void put(String device, RtSpot at);

  /// All taken away (排整齐).
  void clear();

  /// These again, as they were (撤销 after 排整齐).
  void restore(Map<String, RtSpot> spots);
}

class RtSpotsDoc extends SyncedDoc implements RtSpotStore {
  RtSpotsDoc({required this.deviceDir, DateTime Function()? clock}) : _clock = clock ?? DateTime.now {
    _read();
  }

  String? Function() deviceDir;
  final DateTime Function() _clock;

  final _spots = <String, ({int x, int y, int set})>{};
  int _cleared = 0;
  int _at = 0;

  /// Why the file could not be written (last try), or null.
  Object? saveError;

  @override
  String get name => 'rt-spots';
  @override
  String get label => rootNow.rtSpotsDocLabel;
  @override
  int get at => _at;
  @override
  Object? get data => {
        'spots': {
          for (final MapEntry(:key, :value) in _spots.entries) key: {'x': value.x, 'y': value.y, 'set': value.set},
        },
        'cleared': _cleared,
      };

  @override
  Map<String, RtSpot> get spots => {for (final MapEntry(:key, :value) in _spots.entries) key: (x: value.x, y: value.y)};

  void _read() {
    _spots.clear();
    _cleared = _at = 0;
    final dir = deviceDir();
    if (dir == null) return;
    try {
      final j = jsonDecode(File('$dir/$rtSpotsFile').readAsStringSync());
      if (j is! Map || !readable(j['doc'])) return;
      _take(j['doc'] as Map);
      _at = j['at'] is int ? j['at'] as int : 0;
    } catch (_) {}
  }

  void _take(Map d) {
    _spots
      ..clear()
      ..addAll(_entries(d));
    _cleared = _clearedOf(d);
  }

  /// After a relocate: read again.
  void reload() => _read();

  int _now() => _clock().millisecondsSinceEpoch;

  @override
  void put(String device, RtSpot at) {
    final old = _spots[device];
    if (old != null && old.x == at.x && old.y == at.y) return;
    _spots[device] = (x: at.x, y: at.y, set: math.max(_now(), _cleared + 1));
    _changed();
  }

  @override
  void clear() {
    if (_spots.isEmpty) return;
    _spots.clear();
    _cleared = _now();
    _changed();
  }

  @override
  void restore(Map<String, RtSpot> spots) {
    final t = math.max(_now(), _cleared + 1);
    _spots
      ..clear()
      ..addAll({for (final MapEntry(:key, :value) in spots.entries) key: (x: value.x, y: value.y, set: t)});
    _changed();
  }

  void _changed() {
    _at = stamp?.call() ?? _now();
    _write();
    onChange?.call();
  }

  void _write() {
    saveError = null;
    final dir = deviceDir();
    if (dir == null) return;
    try {
      Directory(dir).createSync(recursive: true);
      final tmp = File('$dir/$rtSpotsFile.tmp');
      tmp.writeAsStringSync(jsonEncode({'at': _at, 'doc': data}));
      tmp.renameSync('$dir/$rtSpotsFile');
    } catch (e) {
      saveError = e;
    }
  }

  @override
  void adopt(int at, Object? data) {
    if (!readable(data)) return;
    _take(data as Map);
    _at = at;
    _write();
  }

  /// Seat by seat, the one put later; 排整齐 on either side takes away what was put before it.
  @override
  Object? merge(Object? mine, Object? theirs, {required bool first}) => rtMergeSpots(mine, theirs);

  @override
  bool readable(Object? data) => data is Map && (data['spots'] == null || data['spots'] is Map);
}

int _clearedOf(Object? d) => d is Map && d['cleared'] is int ? d['cleared'] as int : 0;

Map<String, ({int x, int y, int set})> _entries(Object? d) {
  final out = <String, ({int x, int y, int set})>{};
  final m = d is Map ? d['spots'] : null;
  if (m is! Map) return out;
  final cleared = _clearedOf(d);
  for (final MapEntry(:key, :value) in m.entries) {
    if (key is! String || key.isEmpty || value is! Map) continue;
    final (x, y, set) = (value['x'], value['y'], value['set']);
    if (x is! int || y is! int) continue;
    final t = set is int ? set : 0;
    if (t <= cleared && cleared > 0) continue;
    out[key] = (x: x, y: y, set: t);
  }
  return out;
}

/// Two copies of the document as one (both sides changed): seat by seat the one put later; the later 排整齐 of the two
/// takes away every spot put before it.
Map<String, Object?> rtMergeSpots(Object? mine, Object? theirs) {
  final cleared = math.max(_clearedOf(mine), _clearedOf(theirs));
  final a = _entries(mine), b = _entries(theirs);
  final out = <String, Object?>{};
  for (final k in {...a.keys, ...b.keys}) {
    final x = a[k], y = b[k];
    final pick = x == null ? y! : (y == null ? x : (x.set > y.set ? x : y));
    if (cleared > 0 && pick.set <= cleared) continue;
    out[k] = {'x': pick.x, 'y': pick.y, 'set': pick.set};
  }
  return {'spots': out, 'cleared': cleared};
}

// ---- the scene ------------------------------------------------------------------------------------------------------

/// The round table's container in [scene] (its x, y, width, height), or null.
({num x, num y, num width, num height})? rtTableBox(Map<String, Object?> scene) {
  final nodes = scene['nodes'];
  if (nodes is! List) return null;
  for (final n in nodes) {
    final rapp = n is Map ? n['rapp'] : null;
    if (n is Map && n['type'] == 'group' && rapp is Map && rapp['template'] == 'roundtable') {
      final (x, y, w, h) = (n['x'], n['y'], n['width'], n['height']);
      if (x is num && y is num && w is num && h is num) return (x: x, y: y, width: w, height: h);
    }
  }
  return null;
}

String? _keyOf(Object? n) {
  final rapp = n is Map ? n['rapp'] : null;
  final k = rapp is Map ? rapp['key'] : null;
  return k is String ? k : null;
}

/// [scene] with each seat that has a spot in [spots] moved there, and its side (which way its chat opens) the side of
/// the table it is on now. [scene] is not changed.
Map<String, Object?> rtPlaced(Map<String, Object?> scene, Map<String, RtSpot> spots) {
  final nodes = scene['nodes'];
  final box = rtTableBox(scene);
  if (spots.isEmpty || nodes is! List || box == null) return scene;
  final mid = box.x + box.width / 2;
  return {
    ...scene,
    'nodes': [
      for (final n in nodes) _placedOne(n, spots, mid),
    ],
  };
}

Object? _placedOne(Object? n, Map<String, RtSpot> spots, num mid) {
  final s = n is Map ? spots[rtSeatDevice(_keyOf(n)) ?? ''] : null;
  return s == null ? n : _moved(n as Map, s, mid);
}

Map<String, Object?> _moved(Map n, RtSpot s, num mid) {
  final out = Map<String, Object?>.from(n);
  out['x'] = s.x;
  out['y'] = s.y;
  final w = n['width'];
  final rapp = n['rapp'];
  final data = rapp is Map ? rapp['data'] : null;
  final ring = data is Map ? data['ring'] : null;
  if (w is num && ring is Map) {
    final side = s.x + w / 2 < mid ? 'left' : 'right';
    out['rapp'] = {
      ...Map<String, Object?>.from(rapp as Map),
      'data': {...Map<String, Object?>.from(data as Map), 'ring': {...Map<String, Object?>.from(ring), 'side': side}},
    };
  }
  return out;
}

/// The least room between two seats (or a seat and the owner's seat, or the summary) when one is let go there.
const rtSpotGap = 8;

/// Where [key]'s seat goes when let go at ([x], [y]) in [scene] (the others where they are): there, when it is inside
/// the table and on no one else; else the nearest such spot (in steps of 8). Nowhere free: inside the table at least.
RtSpot rtFreeSpot(Map<String, Object?> scene, String key, int x, int y) {
  final box = rtTableBox(scene);
  final nodes = scene['nodes'];
  if (box == null || nodes is! List) return (x: x, y: y);
  num? w, h;
  final others = <({num x, num y, num width, num height})>[];
  for (final n in nodes) {
    if (n is! Map) continue;
    final k = _keyOf(n);
    final (nx, ny, nw, nh) = (n['x'], n['y'], n['width'], n['height']);
    if (k == null || nx is! num || ny is! num || nw is! num || nh is! num) continue;
    if (k == key) {
      (w, h) = (nw, nh);
    } else if (k == 'me' || k == 'summary' || k.startsWith('seat:')) {
      others.add((x: nx, y: ny, width: nw, height: nh));
    }
  }
  if (w == null || h == null) return (x: x, y: y);
  final num sw = w, sh = h;
  final minX = box.x.ceil(), minY = box.y.ceil();
  final maxX = (box.x + box.width - sw).floor(), maxY = (box.y + box.height - sh).floor();
  if (maxX < minX || maxY < minY) return (x: x, y: y);
  int cx(num v) => v.round().clamp(minX, maxX);
  int cy(num v) => v.round().clamp(minY, maxY);
  bool free(int px, int py) => others.every((o) =>
      px + sw + rtSpotGap <= o.x || o.x + o.width + rtSpotGap <= px || py + sh + rtSpotGap <= o.y || o.y + o.height + rtSpotGap <= py);
  final (x0, y0) = (cx(x), cy(y));
  if (free(x0, y0)) return (x: x0, y: y0);
  const step = 8;
  final far = (box.width + box.height).ceil();
  for (var r = step; r <= far; r += step) {
    // The ring of points r away (as the crow flies, in steps): the nearest free one of them.
    RtSpot? best;
    num bestD = double.infinity;
    final n = math.max(8, (2 * math.pi * r / step).ceil());
    for (var i = 0; i < n; i++) {
      final a = 2 * math.pi * i / n;
      final px = cx(x + r * math.cos(a)), py = cy(y + r * math.sin(a));
      if (!free(px, py)) continue;
      final d = math.pow(px - x, 2) + math.pow(py - y, 2);
      if (d < bestD) (best, bestD) = ((x: px, y: py), d);
    }
    if (best != null) return best;
  }
  return (x: x0, y: y0);
}

/// 排整齐: who sits where in the seat order ([seated], nearest first) once each seat goes to the place in the ring
/// nearest to where it is now. [laidOut] is the scene as derived (no spots): the place of the seat numbered i is where
/// the i-th of [seated] sits in it; [spots] are where they are now (none: its place). Pairs nearest first.
List<String> rtTidyOrder(Map<String, Object?> laidOut, List<String> seated, Map<String, RtSpot> spots) {
  final nodes = laidOut['nodes'];
  if (nodes is! List) return seated;
  final at = <String, ({num x, num y})>{};
  for (final n in nodes) {
    final dev = n is Map ? rtSeatDevice(_keyOf(n)) : null;
    if (dev == null) continue;
    final (x, y, w, h) = ((n as Map)['x'], n['y'], n['width'], n['height']);
    if (x is num && y is num && w is num && h is num) at[dev] = (x: x + w / 2, y: y + h / 2);
  }
  final places = [for (final d in seated) at[d]];
  if (places.any((p) => p == null)) return seated;
  ({num x, num y}) now(String d) {
    final s = spots[d];
    if (s == null) return at[d]!;
    final p = at[d]!;
    // The seat's size from its place: centre to centre.
    return (x: s.x + (p.x - _left(nodes, d)), y: s.y + (p.y - _top(nodes, d)));
  }

  final pairs = <(num, int, int)>[];
  for (final (i, d) in seated.indexed) {
    final p = now(d);
    for (final (j, q) in places.indexed) {
      pairs.add((math.pow(p.x - q!.x, 2) + math.pow(p.y - q.y, 2), i, j));
    }
  }
  pairs.sort((a, b) {
    final c = a.$1.compareTo(b.$1);
    if (c != 0) return c;
    final s = a.$3.compareTo(b.$3);
    return s != 0 ? s : a.$2.compareTo(b.$2);
  });
  final placeOf = <int, String>{};
  final done = <int>{};
  for (final (_, i, j) in pairs) {
    if (done.contains(i) || placeOf.containsKey(j)) continue;
    done.add(i);
    placeOf[j] = seated[i];
  }
  return [for (var j = 0; j < seated.length; j++) placeOf[j]!];
}

/// [device]'s seat sits behind (an outer ring, so the first is full) and is let go at ([x], [y]) (its top left) inside
/// the first ring — nearer one of the first ring's places than any place behind: the Host of the first ring nearest to
/// where it was let go (where it sits now, its spot or its place), to swap seats with (东家 12-25). Else null.
String? rtSwapInto(Map<String, Object?> laidOut, Map<String, RtSpot> spots, String device, int x, int y) {
  final nodes = laidOut['nodes'];
  if (nodes is! List) return null;
  final first = <String, ({num x, num y, num w, num h})>{}, behind = <({num x, num y})>[];
  int? mine;
  num? w0, h0;
  for (final n in nodes) {
    final dev = n is Map ? rtSeatDevice(_keyOf(n)) : null;
    if (dev == null) continue;
    final m = n as Map;
    final data = (m['rapp'] as Map?)?['data'];
    final spot = data is Map ? data['ring'] : null;
    final ring = spot is Map ? spot['ring'] : null;
    final (nx, ny, nw, nh) = (m['x'], m['y'], m['width'], m['height']);
    if (ring is! int || nx is! num || ny is! num || nw is! num || nh is! num) continue;
    if (dev == device) (mine, w0, h0) = (ring, nw, nh);
    if (ring == 0) {
      first[dev] = (x: nx, y: ny, w: nw, h: nh);
    } else {
      behind.add((x: nx + nw / 2, y: ny + nh / 2));
    }
  }
  if (mine == null || mine == 0 || first.isEmpty) return null;
  final cx = x + w0! / 2, cy = y + h0! / 2;
  num d2(num ax, num ay) => math.pow(ax - cx, 2) + math.pow(ay - cy, 2);
  final toFirst = first.values.map((p) => d2(p.x + p.w / 2, p.y + p.h / 2)).reduce(math.min);
  final toBehind = behind.map((p) => d2(p.x, p.y)).fold<num>(double.infinity, math.min);
  if (toFirst >= toBehind) return null;
  String? best;
  num bestD = double.infinity;
  for (final MapEntry(key: who, value: p) in first.entries) {
    final s = spots[who];
    final dist = s == null ? d2(p.x + p.w / 2, p.y + p.h / 2) : d2(s.x + p.w / 2, s.y + p.h / 2);
    if (dist < bestD) (best, bestD) = (who, dist);
  }
  return best;
}

num _left(List nodes, String d) => (nodes.firstWhere((n) => n is Map && _keyOf(n) == rtSeatKey(d)) as Map)['x'] as num;
num _top(List nodes, String d) => (nodes.firstWhere((n) => n is Map && _keyOf(n) == rtSeatKey(d)) as Map)['y'] as num;
