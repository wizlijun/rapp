// A document made of items under keys, each with its own `at` (sync spec §7.3): two devices that changed different
// items both keep their change, a delete (`gone`) beats an older edit, and the order goes with whoever moved it last.
// Used for 项目和常用 (workspace) and 我的 app 配置 (apps). Tombstones are kept for ever (§7.10).
import 'dart:convert';
import 'dart:math';

/// [v] as JSON with every object's keys sorted: the center service gives a document back with its fields in another
/// order, which is no change.
String canonJson(Object? v) => jsonEncode(_sorted(v));

Object? _sorted(Object? v) => switch (v) {
      Map m => {for (final k in m.keys.cast<String>().toList()..sort()) k: _sorted(m[k])},
      List l => [for (final e in l) _sorted(e)],
      _ => v,
    };

class KeyedItem {
  const KeyedItem(this.at, this.v);
  final int at;
  final Object? v;
}

class KeyedDoc {
  KeyedDoc({Map<String, KeyedItem>? items, List<String>? order, this.orderAt = 0, Map<String, int>? gone, Map<String, String>? alias})
      : items = items ?? {},
        order = order ?? [],
        gone = gone ?? {},
        alias = alias ?? {};

  final Map<String, KeyedItem> items;
  List<String> order;
  int orderAt;
  final Map<String, int> gone;

  /// An old key and the key it became (workspace: a project merged into a same-named one at a first join).
  final Map<String, String> alias;

  /// The time of the last change in it.
  int get at {
    var m = orderAt;
    for (final i in items.values) {
      m = max(m, i.at);
    }
    for (final g in gone.values) {
      m = max(m, g);
    }
    return m;
  }

  /// Items in [order], then any not in it by key.
  List<String> get keys => [
        for (final k in order.toSet())
          if (items.containsKey(k)) k,
        for (final k in (items.keys.toList()..sort()))
          if (!order.contains(k)) k,
      ];

  Map<String, Object?> toJson() => {
        'v': 1,
        'items': {for (final e in items.entries) e.key: {'at': e.value.at, 'v': e.value.v}},
        'order': order,
        'order_at': orderAt,
        'gone': gone,
        if (alias.isNotEmpty) 'alias': alias,
      };

  /// Null when [j] is not a keyed doc.
  static KeyedDoc? fromJson(Object? j) {
    if (j is! Map || j['items'] is! Map) return null;
    final d = KeyedDoc();
    (j['items'] as Map).forEach((k, v) {
      if (k is String && v is Map && v['at'] is int) d.items[k] = KeyedItem(v['at'] as int, v['v']);
    });
    final o = j['order'];
    if (o is List) d.order = o.whereType<String>().toList();
    final oa = j['order_at'];
    if (oa is int) d.orderAt = oa;
    final g = j['gone'];
    if (g is Map) {
      g.forEach((k, v) {
        if (k is String && v is int) d.gone[k] = v;
      });
    }
    final a = j['alias'];
    if (a is Map) {
      a.forEach((k, v) {
        if (k is String && v is String) d.alias[k] = v;
      });
    }
    return d;
  }

  KeyedDoc copy() => KeyedDoc.fromJson(jsonDecode(jsonEncode(toJson())))!;

  /// Records this device's current items ([now] for whatever changed): a new or changed item takes [now], a missing
  /// one goes to [gone], a new order takes [now] as [orderAt]. True when anything changed.
  bool stamp(List<MapEntry<String, Object?>> current, int now) {
    var changed = false;
    final seen = <String>{};
    for (final e in current) {
      seen.add(e.key);
      final old = items[e.key];
      if (old == null || canonJson(old.v) != canonJson(e.value)) {
        items[e.key] = KeyedItem(now, e.value);
        changed = true;
      }
    }
    for (final k in items.keys.toList()) {
      if (!seen.contains(k)) {
        items.remove(k);
        gone[k] = now;
        changed = true;
      }
    }
    final ord = [for (final e in current) e.key];
    if (jsonEncode(ord) != jsonEncode(keys)) {
      order = ord;
      orderAt = now;
      changed = true;
    } else {
      order = ord;
    }
    return changed;
  }
}

/// The later of two values; a tie goes to the larger JSON text, so both sides pick the same one.
bool _later(int at1, Object? v1, int at2, Object? v2) =>
    at1 != at2 ? at1 > at2 : canonJson(v1).compareTo(canonJson(v2)) >= 0;

/// The merge of two keyed docs; the same whichever side is [a].
KeyedDoc mergeKeyed(KeyedDoc a, KeyedDoc b) {
  final out = KeyedDoc();
  for (final g in [a.gone, b.gone]) {
    g.forEach((k, v) => out.gone[k] = max(out.gone[k] ?? 0, v));
  }
  for (final k in {...a.items.keys, ...b.items.keys}) {
    final x = a.items[k], y = b.items[k];
    final KeyedItem win = x == null ? y! : (y == null ? x : (_later(x.at, x.v, y.at, y.v) ? x : y));
    if ((out.gone[k] ?? -1) >= win.at) continue;
    out.items[k] = win;
  }
  final useA = _later(a.orderAt, a.order, b.orderAt, b.order);
  out.orderAt = max(a.orderAt, b.orderAt);
  out.order = [
    for (final k in (useA ? a.order : b.order).toSet())
      if (out.items.containsKey(k)) k,
  ];
  for (final k in (out.items.keys.toList()..sort())) {
    if (!out.order.contains(k)) out.order.add(k);
  }
  for (final m in [a.alias, b.alias]) {
    m.forEach((k, v) {
      final cur = out.alias[k];
      if (cur == null || v.compareTo(cur) > 0) out.alias[k] = v;
    });
  }
  return out;
}
