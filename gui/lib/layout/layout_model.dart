// Layout model: up to 4 numbered cells on one stage (design §6.1). Pure Dart, immutable edits.
import '../term/term_id.dart';
import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';

const maxCells = 4;

enum SplitDir { row, column } // row = left|right, column = top/bottom

enum LayoutPreset { one, leftRight, topBottom, quad, leftOneRightTwo }

/// The session in a cell. [key] equals `AppRef.key`.
class CellRef {
  const CellRef(this.device, this.bundle, this.name);
  final String device, bundle, name;
  String get key => '$device/$bundle';
}

sealed class LayoutNode {
  const LayoutNode();
}

class Split extends LayoutNode {
  const Split(this.dir, this.ratio, this.a, this.b, [this.extra = const {}]);
  final SplitDir dir;
  final double ratio;
  final LayoutNode a, b;
  final Map<String, Object?> extra;
}

class Cell extends LayoutNode {
  const Cell(this.n, {this.ref, this.at = 0, this.extra = const {}});
  final int n;
  final CellRef? ref;
  final int at;
  final Map<String, Object?> extra;
}

double _clamp(double r) => r.clamp(0.1, 0.9).toDouble();

/// All cells of [n], sorted by number.
List<Cell> cellsOf(LayoutNode n) {
  final out = <Cell>[];
  void walk(LayoutNode x) {
    switch (x) {
      case Cell():
        out.add(x);
      case Split():
        walk(x.a);
        walk(x.b);
    }
  }

  walk(n);
  out.sort((p, q) => p.n.compareTo(q.n));
  return out;
}

Cell? cellOf(Layout l, int n) {
  for (final c in cellsOf(l.root)) {
    if (c.n == n) return c;
  }
  return null;
}

int? cellOfKey(Layout l, String key) {
  for (final c in cellsOf(l.root)) {
    if (c.ref?.key == key) return c.n;
  }
  return null;
}

/// What sits beside cell [n] in its split: a cell or a split; null when [n] is the root or not there.
LayoutNode? siblingOf(LayoutNode root, int n) {
  LayoutNode? walk(LayoutNode x) {
    if (x is! Split) return null;
    if (x.a case Cell(n: final m) when m == n) return x.b;
    if (x.b case Cell(n: final m) when m == n) return x.a;
    return walk(x.a) ?? walk(x.b);
  }

  return walk(root);
}

class Layout {
  const Layout({
    required this.id,
    this.title = '',
    this.note = '',
    required this.root,
    this.projects = const [],
    this.shapeAt = 0,
    this.labelAt = 0,
    this.extra = const {},
  });

  final String id, title, note;
  final LayoutNode root;
  final List<String> projects;
  final int shapeAt, labelAt;
  final Map<String, Object?> extra;

  factory Layout.preset(LayoutPreset p, {required String id, required int now}) {
    Cell c(int n) => Cell(n, at: now);
    final LayoutNode root = switch (p) {
      LayoutPreset.one => c(1),
      LayoutPreset.leftRight => Split(SplitDir.row, 0.5, c(1), c(2)),
      LayoutPreset.topBottom => Split(SplitDir.column, 0.5, c(1), c(2)),
      LayoutPreset.quad => Split(
          SplitDir.column, 0.5, Split(SplitDir.row, 0.5, c(1), c(2)), Split(SplitDir.row, 0.5, c(3), c(4))),
      LayoutPreset.leftOneRightTwo => Split(SplitDir.row, 0.5, c(1), Split(SplitDir.column, 0.5, c(2), c(3))),
    };
    return Layout(id: id, root: root, shapeAt: now, labelAt: now);
  }

  Layout _with({LayoutNode? root, int? shapeAt}) => Layout(
        id: id,
        title: title,
        note: note,
        root: root ?? this.root,
        projects: projects,
        shapeAt: shapeAt ?? this.shapeAt,
        labelAt: labelAt,
        extra: extra,
      );

  /// Puts [ref] in cell [n] (null empties it). A ref already in another cell is taken out of it.
  Layout place(int n, CellRef? ref, int now) {
    if (cellOf(this, n) == null) return this;
    LayoutNode walk(LayoutNode x) => switch (x) {
          Cell() when x.n == n => Cell(x.n, ref: ref, at: now, extra: x.extra),
          Cell() when ref != null && x.ref?.key == ref.key => Cell(x.n, at: now, extra: x.extra),
          Cell() => x,
          Split() => Split(x.dir, x.ratio, walk(x.a), walk(x.b), x.extra),
        };
    return _with(root: walk(root));
  }

  /// Cuts cell [n] in two; the new cell takes the lowest free number and is empty.
  Layout split(int n, SplitDir dir, int now) {
    final cells = cellsOf(root);
    if (cells.length >= maxCells || cellOf(this, n) == null) return this;
    final used = {for (final c in cells) c.n};
    final free = [for (var i = 1; i <= maxCells; i++) i].firstWhere((i) => !used.contains(i));
    LayoutNode walk(LayoutNode x) => switch (x) {
          Cell() when x.n == n => Split(dir, 0.5, x, Cell(free, at: now)),
          Cell() => x,
          Split() => Split(x.dir, x.ratio, walk(x.a), walk(x.b), x.extra),
        };
    return _with(root: walk(root), shapeAt: now);
  }

  /// Merges cell [n] with its sibling. Two cells keep the lower number (and its ref);
  /// against a bigger sibling the sibling takes the room and [n] goes away.
  Layout merge(int n, int now) {
    bool done = false;
    LayoutNode walk(LayoutNode x) {
      if (x is! Split) return x;
      final a = x.a, b = x.b;
      if (a is Cell && a.n == n) {
        done = true;
        return _pick(a, b);
      }
      if (b is Cell && b.n == n) {
        done = true;
        return _pick(b, a);
      }
      return Split(x.dir, x.ratio, walk(a), walk(b), x.extra);
    }

    final r = walk(root);
    return done ? _with(root: r, shapeAt: now) : this;
  }

  /// Takes cell [n] out: what sat beside it (a cell or a split, its ratios as they were) takes its room. The other
  /// cells keep their numbers and [n] is free. Unchanged when [n] is the only cell or not there.
  Layout remove(int n, int now) {
    bool done = false;
    LayoutNode walk(LayoutNode x) {
      if (x is! Split) return x;
      final a = x.a, b = x.b;
      if (a is Cell && a.n == n) {
        done = true;
        return b;
      }
      if (b is Cell && b.n == n) {
        done = true;
        return a;
      }
      return Split(x.dir, x.ratio, walk(a), walk(b), x.extra);
    }

    final r = walk(root);
    return done ? _with(root: r, shapeAt: now) : this;
  }

  /// [root] put back as the shape (an undo), as a change made at [now].
  Layout withRoot(LayoutNode root, int now) => _with(root: root, shapeAt: now);

  static LayoutNode _pick(Cell me, LayoutNode sib) {
    if (sib is Cell) return me.n < sib.n ? me : sib;
    return sib;
  }

  /// [path]: 0 = a, 1 = b, from the root down to the split to change.
  Layout setRatio(List<int> path, double r, int now) {
    if (!r.isFinite) return this; // a drag over a zero-sized split: no ratio to keep
    LayoutNode? walk(LayoutNode x, int i) {
      if (x is! Split) return null;
      if (i == path.length) return Split(x.dir, _clamp(r), x.a, x.b, x.extra);
      final p = path[i];
      if (p != 0 && p != 1) return null;
      final child = walk(p == 0 ? x.a : x.b, i + 1);
      if (child == null) return null;
      return p == 0 ? Split(x.dir, x.ratio, child, x.b, x.extra) : Split(x.dir, x.ratio, x.a, child, x.extra);
    }

    final n = walk(root, 0);
    return n == null ? this : _with(root: n, shapeAt: now);
  }

  static const _known = {'id', 'title', 'note', 'root', 'projects', 'shape_at', 'label_at'};

  Map<String, Object?> toJson() => {
        ...extra,
        'id': id,
        'title': title,
        'note': note,
        'projects': projects,
        'shape_at': shapeAt,
        'label_at': labelAt,
        'root': _nodeJson(root),
      };

  static Map<String, Object?> _nodeJson(LayoutNode x) => switch (x) {
        Cell() => {
            ...x.extra,
            'type': 'cell',
            'n': x.n,
            'at': x.at,
            if (x.ref != null) 'ref': {'device': x.ref!.device, 'bundle': x.ref!.bundle, 'name': x.ref!.name},
          },
        Split() => {
            ...x.extra,
            'type': 'split',
            'dir': x.dir == SplitDir.row ? 'row' : 'col',
            'ratio': x.ratio,
            'a': _nodeJson(x.a),
            'b': _nodeJson(x.b),
          },
      };

  /// Never throws; broken structure gives null.
  static Layout? fromJson(Object? m) {
    try {
      if (m is! Map) return null;
      final id = m['id'];
      if (id is! String || id.isEmpty) return null;
      final title = m['title'] ?? '', note = m['note'] ?? '';
      if (title is! String || note is! String) return null;
      final projects = m['projects'] ?? const [];
      if (projects is! List || projects.any((e) => e is! String)) return null;
      final shapeAt = m['shape_at'] ?? 0, labelAt = m['label_at'] ?? 0;
      if (shapeAt is! int || labelAt is! int) return null;
      final root = _parse(m['root'], 0);
      if (root == null) return null;
      final cells = cellsOf(root);
      if (cells.length > maxCells || cells.map((c) => c.n).toSet().length != cells.length) return null;
      final keys = [for (final c in cells) if (c.ref != null) c.ref!.key];
      if (keys.toSet().length != keys.length) return null;
      return Layout(
        id: id,
        title: title,
        note: note,
        root: root,
        projects: List<String>.from(projects),
        shapeAt: shapeAt,
        labelAt: labelAt,
        extra: {for (final e in m.entries) if (e.key is String && !_known.contains(e.key)) e.key as String: e.value},
      );
    } catch (_) {
      return null;
    }
  }

  static LayoutNode? _parse(Object? j, int depth) {
    if (j is! Map || depth > 4) return null;
    final type = j['type'];
    if (type == 'cell') {
      final n = j['n'], at = j['at'] ?? 0;
      if (n is! int || n < 1 || n > maxCells || at is! int) return null;
      CellRef? ref;
      final rj = j['ref'];
      if (rj != null) {
        if (rj is! Map) return null;
        final d = rj['device'], b = rj['bundle'], nm = rj['name'] ?? '';
        if (d is! String || b is! String || nm is! String) return null;
        ref = CellRef(d, b, nm);
      }
      return Cell(n, ref: ref, at: at, extra: _rest(j, const {'type', 'n', 'at', 'ref'}));
    }
    if (type == 'split') {
      final dir = j['dir'], ratio = j['ratio'];
      if (dir != 'row' && dir != 'col') return null;
      if (ratio is! num) return null;
      final a = _parse(j['a'], depth + 1), b = _parse(j['b'], depth + 1);
      if (a == null || b == null) return null;
      return Split(dir == 'row' ? SplitDir.row : SplitDir.column, _clamp(ratio.toDouble()), a, b,
          _rest(j, const {'type', 'dir', 'ratio', 'a', 'b'}));
    }
    return null;
  }

  static Map<String, Object?> _rest(Map j, Set<String> known) =>
      {for (final e in j.entries) if (e.key is String && !known.contains(e.key)) e.key as String: e.value};
}

/// The suggested title when the user set none (D22): rule-based only.
String autoName(Layout l, {required String Function(CellRef) dirOf, required int index, PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  final refs = [for (final c in cellsOf(l.root)) if (c.ref != null) c.ref!];
  if (refs.isNotEmpty) {
    final dirs = {for (final r in refs) dirOf(r)};
    if (dirs.length == 1 && dirs.first.isNotEmpty) {
      final allTerm = refs.every((r) => isTermApp(r.bundle));
      return allTerm ? w.layoutModelAutoTerminals(dirs.first, refs.length) : w.layoutModelAutoSessions(dirs.first, refs.length);
    }
  }
  return w.layoutModelAutoNumbered('${index + 1}');
}
