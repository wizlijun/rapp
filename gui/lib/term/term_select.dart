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

/// At most this many rows follow the row a broken word starts on (the device's paths.rs `MAX_ROWS`).
const _maxBroken = 6;

/// Blanks, and the lines a program draws around its text (paths.rs `is_edge`).
bool _isEdge(int unit) =>
    unit == 0x20 || unit == 0x09 || unit == 0xA0 || unit == 0x3000 || '│┃▎▌⎿╎┆'.codeUnits.contains(unit);

/// The [start, end) of the last word of [row], the edge after it left out.
(int, int)? _tailWord(String row) {
  var end = row.length;
  while (end > 0 && _isEdge(row.codeUnitAt(end - 1))) {
    end--;
  }
  var start = end;
  while (start > 0 && !_isEdge(row.codeUnitAt(start - 1))) {
    start--;
  }
  return start < end ? (start, end) : null;
}

/// The [start, end) of the first word of [row], the edge before it left out, and whether it is all the row holds.
(int, int, bool)? _headWord(String row) {
  var start = 0;
  while (start < row.length && _isEdge(row.codeUnitAt(start))) {
    start++;
  }
  var end = start;
  while (end < row.length && !_isEdge(row.codeUnitAt(end))) {
    end++;
  }
  if (start == end) return null;
  var rest = end;
  while (rest < row.length && _isEdge(row.codeUnitAt(rest))) {
    rest++;
  }
  return (start, end, rest == row.length);
}

/// A word a program that wraps its own text (Claude Code, Codex) broke: it breaks a word too long for a row anywhere
/// and indents the rest. The last word of `rows[0]` and the first word of each next row, as long as that word was the
/// whole row; each piece as (row index, start, end). Null when there is no such pair. The device tries the same joins
/// (paths.rs `broken`), so a file it found is written this way.
List<(int, int, int)>? brokenWord(List<String> rows) {
  if (rows.length < 2) return null;
  final tail = _tailWord(rows[0]);
  if (tail == null) return null;
  final out = [(0, tail.$1, tail.$2)];
  for (var k = 1; k < rows.length && k <= _maxBroken; k++) {
    final head = _headWord(rows[k]);
    if (head == null) break;
    out.add((k, head.$1, head.$2));
    if (!head.$3) break;
  }
  return out.length < 2 ? null : out;
}

/// The words [brokenWord] finds on [rows], joined over two rows, three, and so on (the device tries each), with where
/// the first piece ends.
Iterable<({String text, int first})> brokenWords(List<String> rows) sync* {
  for (var i = 0; i + 1 < rows.length; i++) {
    final w = brokenWord(rows.sublist(i, (i + 1 + _maxBroken).clamp(0, rows.length)));
    if (w == null) continue;
    final pieces = [for (final (k, a, b) in w) rows[i + k].substring(a, b)];
    for (var n = 2; n <= pieces.length; n++) {
      yield (text: pieces.take(n).join(), first: pieces.first.length);
    }
  }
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
  _brokenLinks(fromY, toY, line, wrapped, files, out);
  return out;
}

/// A row's text, and each UTF-16 unit's column and width.
typedef _Row = (String, List<int>, List<int>);

/// Adds to [out] the files and urls written across rows a program broke itself ([brokenWord]); a shorter link they
/// cover goes. A file is one the device found real. A url nobody checked, so it is joined only where a word was surely
/// broken: greedy wrapping breaks only a word too long for a row, so every row but the last reaches the edge the
/// program wraps at, and the join is wider than a row holds.
void _brokenLinks(int fromY, int toY, LineAt line, WrappedAt wrapped, List<TermFile> files, List<LinkSpan> out) {
  final rows = <int, _Row>{};
  _Row row(int y) => rows[y] ??= () {
    final buf = StringBuffer();
    final colOf = <int>[], widthOf = <int>[];
    var col = 0;
    for (final c in line(y)?.cells ?? const <TermCell>[]) {
      for (var k = 0; k < c.ch.length; k++) {
        colOf.add(col);
        widthOf.add(c.width);
      }
      buf.write(c.ch);
      col += c.width;
    }
    return (buf.toString(), colOf, widthOf);
  }();
  // Where the text of row [y] ends, the edge after it left out.
  int end(int y) {
    final (s, colOf, widthOf) = row(y);
    for (var i = s.length - 1; i >= 0; i--) {
      if (!_isEdge(s.codeUnitAt(i))) return colOf[i] + widthOf[i];
    }
    return 0;
  }

  // The edge: the widest row's text (programs keep a margin), or the screen's width when no row comes near it.
  var cols = 0, edge = 0;
  for (var y = fromY - _maxBroken; y <= toY + _maxBroken; y++) {
    final l = line(y);
    if (l == null) continue;
    if (l.columns > cols) cols = l.columns;
    if (end(y) > edge) edge = end(y);
  }
  if (edge < cols * 0.85) edge = cols;
  final added = <LinkSpan>[];
  for (var y = fromY - _maxBroken; y <= toY; y++) {
    // A row the terminal wrapped goes on in the next one: the first pass joined those.
    if (line(y) == null || wrapped(y)) continue;
    final ys = [for (var k = y; k <= y + _maxBroken && line(k) != null; k++) k];
    final w = brokenWord([for (final k in ys) row(k).$1]);
    if (w == null) continue;
    final buf = StringBuffer();
    final at = <(int, int)>[]; // each UTF-16 unit of the join: its row, its index in that row
    final first = w.first.$3 - w.first.$2;
    var width = 0, reaches = end(ys[0]) >= edge;
    // Over two rows, three, and so on: a longer join puts letters right after a shorter one's file.
    for (final (k, a, b) in w) {
      buf.write(row(ys[k]).$1.substring(a, b));
      for (var i = a; i < b; i++) {
        at.add((ys[k], i));
      }
      final (_, colOf, widthOf) = row(ys[k]);
      width += colOf[b - 1] + widthOf[b - 1] - colOf[a];
      if (k == 0) continue;
      final urls = reaches && width > edge - row(ys[1]).$2[w[1].$2];
      reaches = reaches && end(ys[k]) >= edge;
      for (final t in targetsIn(buf.toString(), files: files)) {
        if (t.start >= first || t.end <= first) continue;
        if (t.target is UrlTarget && !urls) continue;
        var i = t.start;
        while (i < t.end) {
          final r = at[i].$1;
          var j = i;
          while (j + 1 < t.end && at[j + 1].$1 == r) {
            j++;
          }
          if (r >= fromY && r <= toY) {
            final (_, colOf, widthOf) = row(r);
            final s = LinkSpan(r, colOf[at[i].$2], colOf[at[j].$2] + widthOf[at[j].$2], t.target);
            if (!added.any((o) => o.y == s.y && o.x0 == s.x0 && o.x1 == s.x1)) added.add(s);
          }
          i = j + 1;
        }
      }
    }
  }
  if (added.isEmpty) return;
  out
    ..removeWhere((o) => added.any((a) => a.y == o.y && a.x0 < o.x1 && o.x0 < a.x1))
    ..addAll(added)
    ..sort((a, b) => a.y != b.y ? a.y - b.y : a.x0 - b.x0);
}
