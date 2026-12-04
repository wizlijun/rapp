// Which cards of an overview column show and which fold into 「还有 N 个」 (plan 2026-12-04-rapp-overview-fold-attention):
// by what a person keeps in mind (unfinished, seen in the last 24 hours, used often), and a card that shows keeps its
// place. Kept per console in `card-memory.json` beside gui.json; not synced.
import 'dart:convert';
import 'dart:io';

/// How long a card counts as 最近看过 after it was last looked at.
const recentlyViewed = Duration(hours: 24);

/// A card gone this long is forgotten.
const cardForgetAfter = Duration(days: 7);

/// At least this many cards show in a column when it has them (the rest fold).
const columnFloor = 6;

/// What is remembered of one card. Times are milliseconds since the epoch; [shown] is when it entered its column's
/// shown part (null: folded), [viewed] when it was last looked at.
class CardRecord {
  CardRecord({required this.first, required this.alive, this.shown, this.viewed});
  int first;
  int alive;
  int? shown;
  int? viewed;

  Map<String, Object> toJson() => {'first': first, 'alive': alive, 'shown': ?shown, 'viewed': ?viewed};
}

/// One column's cards split: [shown] in their kept order, then [folded] (under 「还有 N 个」).
typedef ColumnPlan<T> = ({List<T> shown, List<T> folded});

/// Splits a column's [keys] (each once). Every key that [matters] shows; when fewer than [floor] do, the others fill
/// up to it. [wasShown]: the keys that showed last time, in their order; they keep it. With [mayShrink] (the overview
/// has just come back) a key that no longer matters leaves unless it is still needed to fill; without it nothing that
/// showed leaves. A key that comes in goes at the end, the ones that matter first; the folded ones, and the ones that
/// come in together, by [first] (when the card first appeared), ties in [keys]' order.
ColumnPlan<String> planColumn({
  required List<String> keys,
  required bool Function(String key) matters,
  required List<String> wasShown,
  required bool mayShrink,
  required int Function(String key) first,
  int floor = columnFloor,
}) {
  final present = keys.toSet();
  final at = {for (final (i, k) in keys.indexed) k: i};
  int byFirst(String a, String b) {
    final c = first(a).compareTo(first(b));
    return c != 0 ? c : at[a]!.compareTo(at[b]!);
  }

  final mattering = keys.where(matters).length;
  var fillers = floor - mattering;
  final shown = <String>[];
  for (final k in wasShown) {
    if (!present.contains(k) || shown.contains(k)) continue;
    if (!mayShrink || matters(k)) {
      shown.add(k);
    } else if (fillers > 0) {
      shown.add(k);
      fillers--;
    }
  }
  final rest = [for (final k in keys) if (!shown.contains(k)) k]..sort(byFirst);
  for (final k in rest) {
    if (matters(k)) shown.add(k);
  }
  for (final k in rest) {
    if (shown.length >= floor) break;
    if (!shown.contains(k)) shown.add(k);
  }
  return (shown: shown, folded: [for (final k in rest) if (!shown.contains(k)) k]);
}

class CardMemory {
  /// [dir] is asked on every read and write: null (no data folder yet) keeps the records in memory only.
  CardMemory({required this.dir});

  final String? Function() dir;
  String? _readFrom;
  var _loaded = false;
  Map<String, CardRecord> _by = {};

  static const file = 'card-memory.json';

  CardRecord? operator [](String key) {
    _load();
    return _by[key];
  }

  /// [key] was looked at (it became the current session, or its window was brought to the front).
  void noteViewed(String key, int now) {
    _load();
    final r = _by.putIfAbsent(key, () => CardRecord(first: now, alive: now));
    r.viewed = now;
    r.alive = now;
    _trySave();
  }

  /// Looked at within [recentlyViewed] of [now].
  bool viewedRecently(String key, int now) {
    final v = this[key]?.viewed;
    return v != null && now - v < recentlyViewed.inMilliseconds;
  }

  /// Plans a column (see [planColumn]) and remembers it: when each card first appeared, which show and in what order.
  ColumnPlan<String> plan(List<String> keys, {required bool Function(String key) matters, required bool mayShrink, required int now}) {
    _load();
    var changed = false;
    for (final k in keys) {
      final r = _by[k];
      if (r == null) {
        _by[k] = CardRecord(first: now, alive: now);
        changed = true;
      } else if (now - r.alive > const Duration(hours: 1).inMilliseconds) {
        // Only now and then: a column plans on every build.
        r.alive = now;
        changed = true;
      }
    }
    final was = [for (final k in keys) if (_by[k]!.shown != null) k]..sort((a, b) => _by[a]!.shown!.compareTo(_by[b]!.shown!));
    final p = planColumn(keys: keys, matters: matters, wasShown: was, mayShrink: mayShrink, first: (k) => _by[k]!.first);
    // The shown keep their times; one that comes in gets one after the last, so the order holds across restarts.
    var last = was.isEmpty ? 0 : _by[was.last]!.shown!;
    for (final k in p.shown) {
      final r = _by[k]!;
      if (r.shown == null || !was.contains(k)) {
        r.shown = last = (now > last ? now : last + 1);
        changed = true;
      }
    }
    for (final k in p.folded) {
      if (_by[k]!.shown != null) {
        _by[k]!.shown = null;
        changed = true;
      }
    }
    if (_prune(now)) changed = true;
    if (changed) _trySave();
    return p;
  }

  bool _prune(int now) {
    final n = _by.length;
    _by.removeWhere((_, r) => now - r.alive > cardForgetAfter.inMilliseconds);
    return _by.length != n;
  }

  void _load() {
    final d = dir();
    if (_loaded && d == _readFrom) return;
    _loaded = true;
    _readFrom = d;
    if (d == null) return;
    final f = File('$d/$file');
    if (!f.existsSync()) return;
    _by = _parse(f);
  }

  static Map<String, CardRecord> _parse(File f) {
    try {
      final j = jsonDecode(f.readAsStringSync());
      if (j is! Map) return {};
      final out = <String, CardRecord>{};
      for (final e in j.entries) {
        final v = e.value;
        if (e.key is! String || v is! Map) continue;
        final first = v['first'], alive = v['alive'], shown = v['shown'], viewed = v['viewed'];
        if (first is! int || alive is! int) continue;
        out[e.key as String] = CardRecord(
            first: first, alive: alive, shown: shown is int ? shown : null, viewed: viewed is int ? viewed : null);
      }
      return out;
    } catch (_) {
      return {};
    }
  }

  /// A failed write keeps the records in memory: they are a convenience.
  void _trySave() {
    final d = dir();
    if (d == null) return;
    try {
      Directory(d).createSync(recursive: true);
      File('$d/$file').writeAsStringSync(jsonEncode({for (final e in _by.entries) e.key: e.value.toJson()}));
    } on FileSystemException {
      // Nothing to do: next time.
    }
  }
}
