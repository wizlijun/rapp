import 'files_api.dart';
import 'sgr.dart';

class TermPoint {
  const TermPoint(this.y, this.x); // x is a column
  final int y, x;
}

class TermSelection {
  TermSelection(
    this.anchor,
    this.head, {
    this.block = false,
    required this.snapshot,
  });
  final TermPoint anchor;
  TermPoint head;
  final bool block; // rectangle dragged with option
  final Map<int, String> snapshot; // plain text of each selected row when made
}

typedef LineAt = TermLine? Function(int y);
typedef WrappedAt = bool Function(int y);

String _text(TermLine? l) => l == null ? '' : l.cells.map((c) => c.ch).join();

bool _before(TermPoint a, TermPoint b) => a.y != b.y ? a.y < b.y : a.x <= b.x;

/// Endpoints are inclusive columns; the earlier point becomes the anchor.
TermSelection select(
  TermPoint a,
  TermPoint b,
  LineAt line, {
  bool block = false,
}) {
  final first = _before(a, b) ? a : b;
  final last = identical(first, a) ? b : a;
  return TermSelection(
    first,
    last,
    block: block,
    snapshot: {for (var y = first.y; y <= last.y; y++) y: _text(line(y))},
  );
}

/// Moves the selection up by [d] rows; null if any row's text changed (C4).
TermSelection? shifted(TermSelection s, int d, LineAt line) {
  final snap = <int, String>{};
  for (final e in s.snapshot.entries) {
    if (_text(line(e.key - d)) != e.value) return null;
    snap[e.key - d] = e.value;
  }
  return TermSelection(
    TermPoint(s.anchor.y - d, s.anchor.x),
    TermPoint(s.head.y - d, s.head.x),
    block: s.block,
    snapshot: snap,
  );
}

/// Text of the cells touching columns [c0, c1]; a wide cell counts if either
/// of its columns is inside.
String _slice(TermLine? l, int c0, int c1) {
  if (l == null) return '';
  final b = StringBuffer();
  var col = 0;
  for (final c in l.cells) {
    if (col > c1) break;
    if (col + c.width - 1 >= c0) b.write(c.ch);
    col += c.width;
  }
  return b.toString();
}

String _trimRight(String s) => s.replaceFirst(RegExp(r' +$'), '');

String selectionText(TermSelection s, LineAt line, WrappedAt wrapped) {
  final a = s.anchor, h = s.head;
  final out = StringBuffer();
  const big = 1 << 30;
  final bc0 = a.x < h.x ? a.x : h.x, bc1 = a.x < h.x ? h.x : a.x;
  for (var y = a.y; y <= h.y; y++) {
    final int c0, c1;
    if (s.block) {
      c0 = bc0;
      c1 = bc1;
    } else {
      c0 = y == a.y ? a.x : 0;
      c1 = y == h.y ? h.x : big;
    }
    final t = _slice(line(y), c0, c1);
    if (!s.block && wrapped(y) && y != h.y) {
      out.write(t);
    } else {
      out.write(_trimRight(t));
      if (y != h.y) out.write('\n');
    }
  }
  return out.toString();
}

int selectedChars(String text) => text.replaceAll('\n', '').runes.length;

const _nonWord = '"\'`()[]{}<>|│┃';

bool _isWordCell(TermCell c) =>
    c.ch.trim().isNotEmpty && !_nonWord.contains(c.ch);

/// [start, end) columns of the word at column [x].
(int, int) wordAt(TermLine line, int x) {
  var col = 0;
  var i = 0;
  final cells = line.cells;
  while (i < cells.length && col + cells[i].width <= x) {
    col += cells[i].width;
    i++;
  }
  if (i >= cells.length) return (x, x + 1);
  if (!_isWordCell(cells[i])) return (col, col + cells[i].width);
  var j = i, start = col, end = col + cells[i].width;
  while (j > 0 && _isWordCell(cells[j - 1])) {
    j--;
    start -= cells[j].width;
  }
  for (var k = i + 1; k < cells.length && _isWordCell(cells[k]); k++) {
    end += cells[k].width;
  }
  return (start, end);
}

(int, int) _wrapRange(int y, WrappedAt wrapped) {
  var top = y, bottom = y;
  while (wrapped(top - 1)) {
    top--;
  }
  while (wrapped(bottom)) {
    bottom++;
  }
  return (top, bottom);
}

/// Triple click: the whole line including its wrapped continuation rows.
(TermPoint, TermPoint) lineAtPoint(int y, WrappedAt wrapped, LineAt line) {
  final (top, bottom) = _wrapRange(y, wrapped);
  final cols = line(bottom)?.columns ?? 0;
  return (TermPoint(top, 0), TermPoint(bottom, cols > 0 ? cols - 1 : 0));
}

/// What a click on the text opens.
sealed class TermTarget {
  const TermTarget();
}

class UrlTarget extends TermTarget {
  const UrlTarget(this.url);
  final String url;
}

class FileTarget extends TermTarget {
  const FileTarget(this.file, this.written, {this.inFolder = false});
  final TermFile file;

  /// The way it is written there, one of the file's `seen`.
  final String written;

  /// Tapped on a folder page: it is on no screen, so nothing newer is looked for there.
  final bool inFolder;
}

class LinkSpan {
  const LinkSpan(this.y, this.x0, this.x1, this.target);
  final int y, x0, x1; // [x0, x1) columns
  final TermTarget target;
}

/// A web address: printable ASCII but for blanks, quotes and angle brackets. It ends at the first other character, so text
/// written right after it without a blank (Chinese, full-width punctuation, a dash, an emoji) is no part of it; such a
/// letter of an address itself is written with %.
final _url = RegExp(r'https?://[!#-&(-;=?-_a-~]+');

int _count(String s, String ch) => ch.allMatches(s).length;

/// Every writing of a file has one: the device takes no bare names.
bool hasSeparator(String s) => s.contains('/') || s.contains(r'\');

// What may not stand right before or after a file's writing: it would be a
// part of a longer name.
final _joinsBefore = RegExp(r'[A-Za-z0-9_.~/\\-]');
final _joinsAfter = RegExp(r'[A-Za-z0-9_/\\-]|\.[A-Za-z0-9]');

final _afterSeparator = RegExp(r'[/\\]([A-Za-z0-9_]*)');

// The writings of a list of files, by the word after their last separator: a
// writing that stands alone in a text has the same word there. So a line is
// not searched for each of hundreds of them.
final _byWord = Expando<Map<String, List<(String, TermFile)>>>();

Map<String, List<(String, TermFile)>> _index(List<TermFile> files) {
  final out = <String, List<(String, TermFile)>>{};
  for (final f in files) {
    for (final s in f.seen) {
      final word = _afterSeparator.allMatches(s).lastOrNull?[1];
      if (word != null) (out[word] ??= []).add((s, f));
    }
  }
  return out;
}

/// What can be opened in [text] (one whole line), from left to right: its urls,
/// and [files] where they are written the way their device saw them. The list
/// must not change afterwards.
List<({int start, int end, TermTarget target})> targetsIn(
  String text, {
  List<TermFile> files = const [],
}) {
  final out = <({int start, int end, TermTarget target})>[];
  for (final m in _url.allMatches(text)) {
    var end = m.end;
    while (end > m.start) {
      final u = text.substring(m.start, end);
      final last = u[u.length - 1];
      if ('.,;:!?'.contains(last) ||
          (last == ')' && _count(u, ')') > _count(u, '(')) ||
          (last == ']' && _count(u, ']') > _count(u, '['))) {
        end--;
      } else {
        break;
      }
    }
    final target = UrlTarget(text.substring(m.start, end));
    out.add((start: m.start, end: end, target: target));
  }
  if (files.isEmpty || !hasSeparator(text)) return out;
  final index = _byWord[files] ??= _index(files);
  final found = [
    for (final w in {for (final m in _afterSeparator.allMatches(text)) m[1]!})
      ...?index[w],
  ]..sort((a, b) => b.$1.length - a.$1.length);
  for (final (s, f) in found) {
    for (var i = text.indexOf(s); i >= 0; i = text.indexOf(s, i + 1)) {
      final end = i + s.length;
      if (i > 0 && _joinsBefore.hasMatch(text[i - 1])) continue;
      if (_joinsAfter.matchAsPrefix(text, end) != null) continue;
      if (out.any((t) => t.start < end && t.end > i)) continue;
      out.add((start: i, end: end, target: FileTarget(f, s)));
    }
  }
  return out..sort((a, b) => a.start - b.start);
}

List<LinkSpan> linksIn(
  int fromY,
  int toY,
  LineAt line,
  WrappedAt wrapped, {
  List<TermFile> files = const [],
}) {
  final out = <LinkSpan>[];
  var y = _wrapRange(fromY, wrapped).$1;
  while (y <= toY) {
    final (_, bottom) = _wrapRange(y, wrapped);
    // Join the logical line, remembering each UTF-16 unit's row and columns.
    final buf = StringBuffer();
    final rowOf = <int>[], colOf = <int>[], widthOf = <int>[];
    for (var r = y; r <= bottom; r++) {
      var col = 0;
      for (final c in line(r)?.cells ?? const <TermCell>[]) {
        for (var k = 0; k < c.ch.length; k++) {
          rowOf.add(r);
          colOf.add(col);
          widthOf.add(c.width);
        }
        buf.write(c.ch);
        col += c.width;
      }
    }
    for (final t in targetsIn(buf.toString(), files: files)) {
      var i = t.start;
      while (i < t.end) {
        final r = rowOf[i];
        var j = i;
        while (j + 1 < t.end && rowOf[j + 1] == r) {
          j++;
        }
        if (r >= fromY && r <= toY) {
          out.add(LinkSpan(r, colOf[i], colOf[j] + widthOf[j], t.target));
        }
        i = j + 1;
      }
    }
    y = bottom + 1;
  }
  return out;
}
