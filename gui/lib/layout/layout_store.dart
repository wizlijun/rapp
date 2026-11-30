// Layout storage (design §6.11): panes.json (synced document) and layout-view.json (this device only).
// Loading never throws; unknown keys are kept and written back.
import 'dart:convert';
import 'dart:io';

import '../data_dir.dart';
import 'layout_model.dart';

const panesFile = 'panes.json';
const layoutViewFile = 'layout-view.json';
const _panesVersion = 1;

Object? _readJson(String path) {
  try {
    return jsonDecode(File(path).readAsStringSync());
  } catch (_) {
    return null;
  }
}

Future<void> _write(String path, Object json) async => writePrivate(path, utf8.encode(jsonEncode(json)));

/// The `panes.json` document. [gone]: id of a deleted layout -> time of the delete.
class PanesDoc {
  PanesDoc({List<Layout>? layouts, List<String>? order, Map<String, int>? gone, Map<String, Object?>? extra})
      : layouts = layouts ?? [],
        order = order ?? [],
        gone = gone ?? {},
        extra = extra ?? {};

  List<Layout> layouts;
  List<String> order;
  Map<String, int> gone;
  Map<String, Object?> extra;

  static const _known = {'version', 'layouts', 'order', 'gone'};

  /// [dir] is the prefs dir; null or a bad file gives an empty document. A broken layout is skipped.
  static PanesDoc load(String? dir) {
    final out = PanesDoc();
    if (dir == null) return out;
    try {
      final j = _readJson('$dir/$panesFile');
      if (j is! Map) return out;
      final ls = j['layouts'];
      if (ls is List) {
        final seen = <String>{};
        for (final e in ls) {
          final l = Layout.fromJson(e);
          if (l != null && seen.add(l.id)) out.layouts.add(l);
        }
      }
      final o = j['order'];
      if (o is List) out.order.addAll(o.whereType<String>());
      final g = j['gone'];
      if (g is Map) {
        g.forEach((k, v) {
          if (k is String && v is int) out.gone[k] = v;
        });
      }
      out.extra = {for (final e in j.entries) if (e.key is String && !_known.contains(e.key)) e.key as String: e.value};
      return out;
    } catch (_) {
      return PanesDoc();
    }
  }

  /// Writes at once (the debounce is the caller's). Throws [FileSystemException].
  Future<void> save(String dir) => _write('$dir/$panesFile', {
        ...extra,
        'version': _panesVersion,
        'layouts': [for (final l in layouts) l.toJson()],
        'order': order,
        'gone': gone,
      });
}

/// Per-key merge (D20). Layouts on both sides: shape from the larger `shapeAt`, each cell's ref from the
/// side whose same-numbered cell has the larger `at`, title/note from the larger `labelAt`. Ties go to [mine].
PanesDoc mergePanes(PanesDoc mine, PanesDoc theirs) {
  final gone = {...mine.gone};
  theirs.gone.forEach((k, v) {
    final cur = gone[k];
    if (cur == null || v > cur) gone[k] = v;
  });

  final mineBy = {for (final l in mine.layouts) l.id: l};
  final theirsBy = {for (final l in theirs.layouts) l.id: l};
  final merged = <String, Layout>{};
  for (final id in {...mineBy.keys, ...theirsBy.keys}) {
    final a = mineBy[id], b = theirsBy[id];
    final l = a == null ? b! : (b == null ? a : _mergeLayout(a, b));
    final del = gone[id];
    if (del != null && del >= _latestAt(l)) continue;
    merged[id] = l;
  }

  final order = <String>[];
  for (final id in [...mine.order, ...theirs.order, ...mineBy.keys, ...theirsBy.keys]) {
    if (merged.containsKey(id) && !order.contains(id)) order.add(id);
  }
  return PanesDoc(
    layouts: [for (final id in order) merged[id]!],
    order: order,
    gone: gone,
    extra: {...mine.extra},
  );
}

int _latestAt(Layout l) {
  var m = l.shapeAt > l.labelAt ? l.shapeAt : l.labelAt;
  for (final c in cellsOf(l.root)) {
    if (c.at > m) m = c.at;
  }
  return m;
}

Layout _mergeLayout(Layout a, Layout b) {
  final shape = b.shapeAt > a.shapeAt ? b : a;
  final other = identical(shape, a) ? b : a;
  final label = b.labelAt > a.labelAt ? b : a;

  LayoutNode walk(LayoutNode x) => switch (x) {
        Cell() => _mergeCell(x, cellOf(other, x.n)),
        Split() => Split(x.dir, x.ratio, walk(x.a), walk(x.b), x.extra),
      };

  return Layout(
    id: a.id,
    title: label.title,
    note: label.note,
    root: walk(shape.root),
    projects: label.projects,
    shapeAt: a.shapeAt > b.shapeAt ? a.shapeAt : b.shapeAt,
    labelAt: a.labelAt > b.labelAt ? a.labelAt : b.labelAt,
    extra: a.extra,
  );
}

Cell _mergeCell(Cell win, Cell? o) {
  if (o == null || o.at <= win.at) return win;
  return Cell(win.n, ref: o.ref, at: o.at, extra: win.extra);
}

/// `local/layout-view.json`: this device only, never synced. [focusOf]: layout id -> its last focus cell.
class LayoutView {
  LayoutView({this.loaded, this.focus = 1, this.zoom = false, Map<String, int>? focusOf}) : focusOf = focusOf ?? {};

  String? loaded;
  int focus;
  bool zoom;
  Map<String, int> focusOf;

  /// [dir] is the local dir. Never throws.
  static LayoutView load(String dir) {
    try {
      final j = _readJson('$dir/$layoutViewFile');
      if (j is! Map) return LayoutView();
      final l = j['loaded'], f = j['focus'], z = j['zoom'], fo = j['focus_of'];
      return LayoutView(
        loaded: l is String ? l : null,
        focus: f is int && f >= 1 && f <= maxCells ? f : 1,
        zoom: z == true,
        focusOf: {
          if (fo is Map)
            for (final e in fo.entries)
              if (e.key is String && e.value is int) e.key as String: e.value as int,
        },
      );
    } catch (_) {
      return LayoutView();
    }
  }

  Future<void> save(String dir) => _write('$dir/$layoutViewFile', {
        if (loaded != null) 'loaded': loaded,
        'focus': focus,
        'zoom': zoom,
        'focus_of': focusOf,
      });
}
