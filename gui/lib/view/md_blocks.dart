// Markdown and plain text as a flat list of blocks, each small enough to be laid out at once (session-resources spec §16): the
// viewer builds only those on the screen. No widgets: it runs in an isolate too.
import 'dart:async';
import 'dart:isolate';
import 'dart:math' as math;

import 'package:markdown/markdown.dart' as md;

import '../term/term_select.dart' show UrlTarget, targetsIn;

/// No block has more than this in it: a longer one takes so long to lay out that the page stands still.
const _maxChars = 4000, _maxRuns = 300, _maxLines = 100, _maxRows = 40, _maxColumns = 60;

/// Words of one look, or a picture.
class MdRun {
  const MdRun(this.text, {this.bold = false, this.italic = false, this.strike = false, this.code = false, this.link, this.picture});

  /// Of a picture: its description.
  final String text;
  final bool bold, italic, strike, code;

  /// Where a tap leads, as the document writes it.
  final String? link;

  /// Where the document says the picture is.
  final String? picture;

  MdRun _with(String text) => MdRun(text, bold: bold, italic: italic, strike: strike, code: code, link: link, picture: picture);
}

/// What a block is in: a quote, or an item of a list.
class MdLead {
  const MdLead.quote()
      : quote = true,
        marker = null,
        done = null,
        chars = 0;
  const MdLead.item({this.marker, this.done, required this.chars}) : quote = false;

  final bool quote;

  /// Stands before the first block of an item; null before its other ones, and where [done] stands.
  final String? marker;

  /// The first block of a task: whether it is done.
  final bool? done;

  /// How many characters the widest marker of the list has.
  final int chars;
}

sealed class MdBlock {
  const MdBlock(this.leads, {this.joins = false});

  /// From the outside in.
  final List<MdLead> leads;

  /// The next block follows closely: another item of the list, or the rest of this one.
  final bool joins;
}

class MdHeading extends MdBlock {
  MdHeading(super.leads, this.level, this.runs)
      : title = [
          for (final r in runs)
            if (r.picture == null) r.text,
        ].join().trim();
  final int level;
  final String title;
  final List<MdRun> runs;
}

class MdPara extends MdBlock {
  const MdPara(super.leads, this.runs, {super.joins});
  final List<MdRun> runs;
}

class MdCode extends MdBlock {
  const MdCode(super.leads, this.text, {super.joins});
  final String text;
}

class MdTable extends MdBlock {
  const MdTable(super.leads, this.rows, this.aligns, {super.joins});

  /// The head first. Each has as many cells as there are [aligns].
  final List<List<List<MdRun>>> rows;

  /// Of each column: `left`, `center`, `right` or null.
  final List<String?> aligns;
}

class MdRule extends MdBlock {
  const MdRule(super.leads);
}

/// Some lines of a plain text.
class MdPlain extends MdBlock {
  const MdPlain(this.text) : super(const [], joins: true);
  final String text;
}

List<MdBlock> parsePlain(String text) => [for (final p in _pieces(text)) MdPlain(p)];

List<MdBlock> parseMarkdown(String text) => _parse(text, _Walk());

/// A card has one thing a line and no blank lines between: each line of the source is one here too.
List<MdBlock> parseCard(String text) => _parse(text, _Walk(keepLines: true));

List<MdBlock> _parse(String text, _Walk walk) {
  final doc = md.Document(
    encodeHtml: false,
    blockSyntaxes: const [_HtmlBlock()],
    // The parser looks at the rest of a word again at each letter of it: without the second, one of 100,000 letters (a key, a
    // picture as text) takes it minutes.
    inlineSyntaxes: [_HtmlTag(), md.TextSyntax('[A-Za-z0-9]{40,}')],
    // Without its web addresses (see [_Walk._linked]): it finds none right after a Chinese character, and takes the ones
    // that follow as part of it.
    extensionSet: md.ExtensionSet(
      md.ExtensionSet.gitHubFlavored.blockSyntaxes,
      [md.InlineHtmlSyntax(), md.StrikethroughSyntax()],
    ),
  );
  return (walk..blocks(doc.parse(text))).out;
}

/// [parseMarkdown] in an isolate of its own, which is stopped after [limit]. What is too much for the parser comes as it is
/// written.
Future<List<MdBlock>> parseApart(String text,
    {Duration limit = const Duration(seconds: 10), List<MdBlock> Function(String text) parse = parseMarkdown}) async {
  final port = ReceivePort();
  Isolate? isolate;
  try {
    isolate = await Isolate.spawn(_answer, (port.sendPort, text, parse), onError: port.sendPort, onExit: port.sendPort);
    final blocks = await port.first.timeout(limit);
    // Else an error, or nothing.
    if (blocks is List<MdBlock>) return blocks;
  } on TimeoutException {
    // Stopped below.
  } finally {
    isolate?.kill(priority: Isolate.immediate);
    port.close();
  }
  return parsePlain(text);
}

void _answer((SendPort, String, List<MdBlock> Function(String)) ask) => Isolate.exit(ask.$1, ask.$3(ask.$2));

final _notInName = RegExp(r'[^\p{L}\p{M}\p{N}\p{Pc}\- ]', unicode: true);

/// The number of each heading's block, by what a link calls it (`#name`), as on GitHub: small letters, `-` for a blank, no
/// other signs, and `-1`, `-2` after a name that was there before.
Map<String, int> headingNames(List<MdBlock> blocks) {
  final out = <String, int>{}, again = <String, int>{};
  for (final (i, b) in blocks.indexed) {
    if (b is! MdHeading || b.title.isEmpty) continue;
    final name = b.title.toLowerCase().replaceAll(_notInName, '').replaceAll(' ', '-');
    var free = name;
    while (out.containsKey(free)) {
      free = '$name-${again[name] = (again[name] ?? 0) + 1}';
    }
    out[free] = i;
  }
  return out;
}

/// [text] in pieces of whole lines; only a line that is too long is cut.
List<String> _pieces(String text) {
  final out = <String>[], lines = <String>[];
  var chars = 0;
  void flush() {
    out.add(lines.join('\n'));
    lines.clear();
    chars = 0;
  }

  for (final line in text.split('\n')) {
    for (final part in _cut(line)) {
      if (lines.length == _maxLines || (lines.isNotEmpty && chars + part.length > _maxChars)) flush();
      lines.add(part);
      chars += part.length;
    }
  }
  flush();
  return out;
}

/// [s] in parts of at most [_maxChars], with no character torn.
Iterable<String> _cut(String s) sync* {
  var at = 0;
  while (s.length - at > _maxChars) {
    var end = at + _maxChars;
    if (s.codeUnitAt(end - 1) & 0xFC00 == 0xD800) end--;
    yield s.substring(at, end);
    at = end;
  }
  yield s.substring(at);
}

// ---- raw HTML: shown as it is written, but for pictures, line breaks and comments ----

const _tag = r'''<!--[^]*?-->|<br\s*/?>|<img\s(?:"[^"]*"|'[^']*'|[^'">])*>''';
final _tagPattern = RegExp(_tag, caseSensitive: false);

String? _attribute(String tag, String name) {
  final m = RegExp('''\\s$name\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s"'>]+))''', caseSensitive: false).firstMatch(tag);
  return (m?[1] ?? m?[2] ?? m?[3])?.replaceAll('&amp;', '&');
}

/// What a [tag] that [_tag] takes stands for; null: nothing.
md.Node? _nodeOf(String tag) {
  if (tag.startsWith('<!')) return null;
  if (tag.substring(1, 3).toLowerCase() == 'br') return md.Element.empty('br');
  final src = _attribute(tag, 'src');
  if (src == null) return md.Text(tag);
  return md.Element.empty('img')
    ..attributes['src'] = src
    ..attributes['alt'] = _attribute(tag, 'alt') ?? '';
}

class _HtmlTag extends md.InlineSyntax {
  _HtmlTag() : super(_tag, startCharacter: 0x3C, caseSensitive: false);

  @override
  bool onMatch(md.InlineParser parser, Match match) {
    final node = _nodeOf(match[0]!);
    if (node != null) parser.addNode(node);
    return true;
  }
}

class _HtmlBlock extends md.HtmlBlockSyntax {
  const _HtmlBlock();

  @override
  md.Node parse(md.BlockParser parser) {
    final html = [for (final l in parseChildLines(parser)) l.content].join('\n');
    final nodes = <md.Node>[];
    void text(String s) {
      for (final (i, line) in s.split('\n').indexed) {
        if (i > 0) nodes.add(md.Element.empty('br'));
        if (line.trim().isNotEmpty) nodes.add(md.Text(line));
      }
    }

    var at = 0;
    for (final m in _tagPattern.allMatches(html)) {
      text(html.substring(at, m.start));
      final node = _nodeOf(m[0]!);
      if (node != null) nodes.add(node);
      at = m.end;
    }
    text(html.substring(at));
    return md.Element('p', nodes);
  }
}

// ---- from the parser's tree to blocks ----

const _blockTags = {'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'p', 'ul', 'ol', 'li', 'pre', 'blockquote', 'table', 'hr', 'section'};

const _chinese = r'[\u{2E80}-\u{9FFF}\u{F900}-\u{FAFF}\u{FF00}-\u{FF60}]';

/// The end of a line in the source. Between two Chinese characters it is no blank.
final _lineEnd = RegExp('($_chinese)?[ \t]*\n[ \t]*(?=($_chinese)?)', unicode: true);

/// A web address ends here even when no blank follows.
final _urlEnd = RegExp('[，。；：！？、（）《》「」【】“”]');

final _scheme = RegExp(r'^([A-Za-z0-9+.-]+):');

class _Walk {
  _Walk({this.keepLines = false});

  /// The end of a line in the source is one on the page.
  final bool keepLines;

  final out = <MdBlock>[];
  final _leads = <MdLead>[];

  /// In a list without blank lines between its items.
  var _tight = false;

  /// What the next block is in. A marker stands before one block only.
  List<MdLead> _take() {
    final now = List.of(_leads);
    for (final (i, l) in now.indexed) {
      if (!l.quote) _leads[i] = MdLead.item(chars: l.chars);
    }
    return now;
  }

  void _within(MdLead lead, void Function() f) {
    _leads.add(lead);
    f();
    _leads.removeLast();
  }

  void blocks(List<md.Node> nodes) {
    final inline = <md.Node>[];
    void flush() {
      _para(inline);
      inline.clear();
    }

    for (final n in nodes) {
      if (n is md.Element && _blockTags.contains(n.tag)) {
        flush();
        _block(n);
      } else {
        inline.add(n);
      }
    }
    flush();
  }

  void _block(md.Element e) {
    final children = e.children ?? const <md.Node>[];
    switch (e.tag) {
      case 'p':
        _para(children);
      case 'ul' || 'ol':
        _list(e, children);
      case 'pre':
        _code(e.textContent.replaceFirst(RegExp(r'\n$'), ''));
      case 'blockquote':
        _within(const MdLead.quote(), () => blocks(children));
      case 'table':
        _table(children);
      case 'hr':
        out.add(MdRule(_take()));
      case 'section' || 'li':
        blocks(children);
      default:
        for (final (i, p) in _parts(_runs(children)).indexed) {
          out.add(i == 0 ? MdHeading(_take(), int.parse(e.tag.substring(1)), p) : MdPara(_take(), p));
        }
    }
  }

  void _para(List<md.Node> nodes) {
    final parts = _parts(_runs(nodes));
    for (final (i, p) in parts.indexed) {
      out.add(MdPara(_take(), p, joins: _tight || i < parts.length - 1));
    }
  }

  void _code(String text) {
    final pieces = _pieces(text);
    for (final (i, p) in pieces.indexed) {
      out.add(MdCode(_take(), p, joins: i < pieces.length - 1));
    }
  }

  void _list(md.Element list, List<md.Node> items) {
    final first = list.tag == 'ol' ? int.tryParse(list.attributes['start'] ?? '') ?? 1 : null;
    // A task's box is as wide as two.
    final chars = math.max(2, first == null ? 0 : '${first + items.length - 1}.'.length);
    List<md.Node> inside(md.Node item) => item is md.Element ? item.children ?? const [] : const [];
    final outer = _tight;
    _tight = !items.any((item) => inside(item).any((n) => n is md.Element && n.tag == 'p'));
    for (final (i, item) in items.indexed) {
      final done = _task(inside(item));
      final marker = done != null ? null : (first == null ? '•' : '${first + i}.');
      _within(MdLead.item(marker: marker, done: done, chars: chars), () {
        final before = out.length;
        blocks(inside(item));
        if (out.length == before) out.add(MdPara(_take(), const [], joins: _tight));
      });
    }
    _tight = outer;
    // What comes after the whole list does not belong to it.
    if (out.lastOrNull case MdPara(joins: true, :final leads, :final runs) when !outer) out.last = MdPara(leads, runs);
  }

  /// Whether the task of an item with [nodes] in it is done; null: it is no task.
  static bool? _task(List<md.Node> nodes) {
    var n = nodes.firstOrNull;
    if (n is md.Element && n.tag == 'p') n = n.children?.firstOrNull;
    return n is md.Element && n.tag == 'input' ? n.attributes['checked'] == 'true' : null;
  }

  void _table(List<md.Node> parts) {
    final lines = [for (final p in parts) ...(p as md.Element).children!.cast<md.Element>()];
    final aligns = [for (final c in lines.first.children!) (c as md.Element).attributes['align']];
    final cells = [
      for (final l in lines) [for (final c in l.children!) _parts(_runs((c as md.Element).children!))],
    ];
    // Too much for a table: its words, a row in a line.
    if (aligns.length > _maxColumns || cells.any((row) => row.any((c) => c.length > 1))) {
      String words(List<List<MdRun>> cell) => [for (final p in cell) for (final r in p) r.text].join().replaceAll('\n', ' ');
      return _code([for (final row in cells) row.map(words).join(' | ')].join('\n'));
    }
    final rows = [
      for (final row in cells) [for (final c in row) c.firstOrNull ?? const <MdRun>[]],
    ];
    // Each part has the head: they do not scroll sideways together.
    var at = 1;
    do {
      final end = math.min(at + _maxRows, rows.length);
      out.add(MdTable(_take(), [rows.first, ...rows.sublist(at, end)], aligns, joins: end < rows.length));
      at = end;
    } while (at < rows.length);
  }

  List<MdRun> _runs(List<md.Node> nodes) {
    final out = <MdRun>[];
    void walk(List<md.Node> nodes, MdRun look) {
      for (final n in nodes) {
        if (n is! md.Element) {
          if (look.code) {
            out.add(look._with(n.textContent));
          } else {
            _linked(_joined(n.textContent), look, out);
          }
          continue;
        }
        void inside({bool bold = false, bool italic = false, bool strike = false, bool code = false, String? link}) => walk(
            n.children ?? const [],
            MdRun('',
                bold: bold || look.bold,
                italic: italic || look.italic,
                strike: strike || look.strike,
                code: code || look.code,
                link: link ?? look.link));
        switch (n.tag) {
          case 'br':
            out.add(look._with('\n'));
          case 'img':
            out.add(MdRun(n.attributes['alt'] ?? '', link: look.link, picture: n.attributes['src'] ?? ''));
          case 'strong':
            inside(bold: true);
          case 'em':
            inside(italic: true);
          case 'del':
            inside(strike: true);
          case 'code':
            inside(code: true);
          // Back from a footnote to where it is named: not a place the viewer knows.
          case 'a' when n.attributes['class'] == 'footnote-backref':
            break;
          case 'a':
            inside(link: _reachable(n.attributes['href']));
          case 'sup':
            out.add(look._with('[${n.textContent}]'));
          default:
            inside();
        }
      }
    }

    walk(nodes, const MdRun(''));
    return _trimmed(out);
  }

  /// [href] when the viewer can go there: to the web, to a file beside the document, or to a heading.
  static String? _reachable(String? href) {
    if (href == null || href.isEmpty) return null;
    return switch (_scheme.firstMatch(href)?[1]?.toLowerCase()) { null || 'http' || 'https' => href, _ => null };
  }

  String _joined(String text) => text.replaceAllMapped(
      _lineEnd, (m) => '${m[1] ?? ''}${keepLines ? '\n' : m[1] != null && m[2] != null ? '' : ' '}');

  /// Adds [text], with the web addresses in it as links.
  static void _linked(String text, MdRun look, List<MdRun> out) {
    var at = 0;
    for (final t in look.link == null ? targetsIn(text) : const <Never>[]) {
      if (t.target is! UrlTarget) continue;
      final end = text.indexOf(_urlEnd, t.start);
      final url = text.substring(t.start, end < 0 ? t.end : math.min(end, t.end));
      if (t.start > at) out.add(look._with(text.substring(at, t.start)));
      out.add(MdRun(url, bold: look.bold, italic: look.italic, strike: look.strike, link: url));
      at = t.start + url.length;
    }
    if (at < text.length) out.add(look._with(text.substring(at)));
  }

  /// [runs] without the blanks and line breaks at both ends.
  static List<MdRun> _trimmed(List<MdRun> runs) {
    bool blank(MdRun r) => r.picture == null && !r.code && r.text.trim().isEmpty;
    var from = 0, to = runs.length;
    while (from < to && blank(runs[from])) {
      from++;
    }
    while (to > from && blank(runs[to - 1])) {
      to--;
    }
    return runs.sublist(from, to);
  }

  /// [runs] in parts that are small enough for one block each.
  static List<List<MdRun>> _parts(List<MdRun> runs) {
    final parts = <List<MdRun>>[];
    var chars = 0;
    for (final r in runs) {
      for (final s in r.picture == null ? _cut(r.text) : [r.text]) {
        if (parts.isEmpty || parts.last.length == _maxRuns || chars + s.length > _maxChars) {
          parts.add([]);
          chars = 0;
        }
        parts.last.add(r._with(s));
        chars += s.length;
      }
    }
    return parts;
  }
}
