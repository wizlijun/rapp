// A document without the signs of its notes (gui/pages/src/pick.ts `plain`): what the page and the service take for its text
// when a part of it is written anew (live documents step 2 spec §7.1; step 3 spec §6.1). Highlights stay.
import 'doc_work.dart' show bytesOf, mostEdit;

/// The same marks as pick.ts `MARKS`: a highlight with a note, a note, a highlight, a highlight of ==, a link to a note.
final _marks = RegExp(
    r'\{==([^=\n]+?)==\}\{>>(.*?)<<\}|\{>>(.*?)<<\}|\^\^([^^\n]+?)\^\^|(?<![\w=])==([^\s=][^=\n]*?)==(?![\w=])|\[\[([^\]\n]+?)\]\]');

/// [md] without the signs of notes and what the notes say; not in front matter, nor in fenced code.
String plainOf(String md) {
  final lines = md.split('\n');
  String bare(String s) => s.endsWith('\r') ? s.substring(0, s.length - 1) : s;
  final first = bare(lines.first);
  var close = -1;
  if ((first.startsWith('\u{FEFF}') ? first.substring(1) : first) == '---') {
    for (var i = 1; i < lines.length; i++) {
      if (bare(lines[i]) == '---') {
        close = i;
        break;
      }
    }
  }
  final out = StringBuffer();
  var fence = false;
  for (final (i, line) in lines.indexed) {
    final mark = i > close && RegExp(r'^(?:```|~~~)').hasMatch(line.trim());
    final code = i <= close || fence || mark;
    if (mark) fence = !fence;
    var from = 0;
    if (!code) {
      for (final m in _marks.allMatches(line)) {
        final words = m.group(1);
        if (words == null ? m.group(3) == null : words.trim().isEmpty) continue;
        out.write(line.substring(from, m.start));
        if (words != null) out.write(words);
        from = m.end;
      }
    }
    out.write(line.substring(from));
    if (i < lines.length - 1) out.write('\n');
  }
  return out.toString();
}

/// The whole of [md], without its marks, can be written anew in one edit (spec §6.1: 「改整篇」 only then): an edit holds the old
/// and the new together, so it is as with a paragraph (reader.dart), no more than half of what one holds.
bool wholeFits(String md) => 2 * bytesOf(plainOf(md).trim()) <= mostEdit;
