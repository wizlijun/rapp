// What an agent says about itself, as one plain line: no Markdown, long paths and links cut to the part a person
// recognises, at most 80 characters. Used wherever a program's own words (ps.msg, emit text) are shown; the original
// stays one tap away (「看原文 ▾」). Nothing here asks a model or the network.

const agentLineMax = 80;

String cleanAgentLine(String raw) {
  var s = raw;
  // [text](link) -> text, then bare links -> their host.
  s = s.replaceAllMapped(RegExp(r'\[([^\]]*)\]\([^)\s]*\)'), (m) => m[1]!);
  s = s.replaceAllMapped(RegExp(r'https?://([^/\s?#)\]>，。]+)[^\s)\]>，。]*'), (m) => m[1]!);
  s = s.replaceAll('`', '');
  // Bold only as a balanced pair around text: __init__.py and src/**/*.dart keep their characters.
  s = s.replaceAllMapped(RegExp(r'\*\*(?=\S)(.+?)(?<=\S)\*\*'), (m) => m[1]!);
  s = s.replaceAllMapped(RegExp(r'(?<![A-Za-z0-9_])__(?=\S)(.+?)(?<=\S)__(?![A-Za-z0-9_.])'), (m) => m[1]!);
  // Line starts: # heading, - / * bullet, 1. numbering, > quote.
  s = s.split('\n').map((l) => l.replaceFirst(RegExp(r'^\s*(?:#+\s+|[-*]\s+|\d+\.\s+|> )'), '')).join(' ');
  final tokens = s.trim().split(RegExp(r'\s+')).where((t) => t.isNotEmpty).map(_plainToken);
  s = tokens.join(' ');
  final runes = s.runes.toList();
  if (runes.length > agentLineMax) s = '${String.fromCharCodes(runes.take(agentLineMax))}…';
  return s;
}

/// The original to keep one tap away: null unless it says more than [line] once spaces and line breaks are ignored.
String? plainRaw(String raw, String line) => raw.trim().split(RegExp(r'\s+')).join(' ') == line ? null : raw;

final _edge = RegExp(r'^([「『“"\x27(（\[]*)(.*?)([，。,.;:；：!?！？)）\]」』”"\x27]*)$');

final _ascii = RegExp(r'^[\x00-\x7f]+$');

String _plainToken(String tok) {
  final m = _edge.firstMatch(tok);
  if (m == null) return tok;
  final core = m[2]!;
  final parts = core.split('/').where((p) => p.isNotEmpty).toList();
  final isPath = (core.startsWith('/') && parts.length >= 2) || core.startsWith('~/') || core.startsWith('./') || parts.length >= 3;
  if (!isPath || !_ascii.hasMatch(core) || parts.isEmpty || !core.contains('/')) return tok;
  return '${m[1]}${parts.last}${m[3]}';
}
