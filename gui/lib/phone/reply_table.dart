import '../embed/strip_tools.dart';
import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';

/// Keys one AI tool takes for the phone reply cards. A null list means the tool has no such key.
class ToolKeys {
  const ToolKeys({this.allow, this.deny, this.options = false, this.planOk, this.planRevise});

  final List<String>? allow;

  /// Null means "ask [denyKeysFor]" (agy: the key depends on the message). Claude Code's is fixed.
  final List<String>? deny;

  /// Whether the tool shows a numbered option list the card can answer.
  final bool options;
  final List<String>? planOk, planRevise;
}

const _claudeKeys = ToolKeys(
  allow: ['1'],
  deny: ['Esc'],
  options: true,
  planOk: ['2'],
  planRevise: ['3'],
);
const _codexKeys = ToolKeys();
const _agyKeys = ToolKeys(allow: ['1']);

/// Null for tools without a table: opencode, dsh and Gemini CLI, whose cards come from what was read off their screen
/// (`reply_model.dart`), and unknown ones.
ToolKeys? toolKeysOf(AgentTool? tool) => switch (tool?.id) {
      'claude-code' => _claudeKeys,
      'codex' => _codexKeys,
      'agy' => _agyKeys,
      _ => null,
    };

/// Keys that refuse an approval. Empty when the tool has no way to refuse.
List<String> denyKeysFor(AgentTool tool, String msg) => switch (tool.id) {
      'claude-code' => const ['Esc'],
      'agy' => msg.startsWith('Approve Edit:') ? const ['2'] : const ['Esc'],
      _ => const [],
    };

sealed class ParsedAsk {
  const ParsedAsk();
}

class AskApprove extends ParsedAsk {
  const AskApprove(this.tool, this.target);
  final String tool, target;
}

class AskOptions extends ParsedAsk {
  const AskOptions(this.question, this.options);
  final String question;
  final List<String> options;
}

class AskPlan extends ParsedAsk {
  const AskPlan();
}

final _ccApprove = RegExp(r'^approve (\S+?): (.+)$');
final _agyApprove = RegExp(r'^Approve (\S+?): (.+)$');
final _ccOptions = RegExp(r'^answer: (.*\S)\s+\((.*)\)$');

ParsedAsk? parseAsk(AgentTool tool, String? kind, String msg) {
  if (msg.isEmpty) return null;
  final lower = msg.toLowerCase();
  if (lower.contains('trust this folder')) return null;
  switch (tool.id) {
    case 'claude-code':
      if (kind == 'permission' && msg == 'approve plan') return const AskPlan();
      final a = _ccApprove.firstMatch(msg);
      if (a != null) return AskApprove(a[1]!, a[2]!);
      final o = _ccOptions.firstMatch(msg);
      if (o != null) {
        final inner = o[2]!;
        final opts = inner.split(' · ');
        if (opts.length < 2 || opts.length > 4) return null;
        if (opts.any((e) => e.isEmpty || e.contains('·') || e.contains('(') || e.contains(')'))) return null;
        return AskOptions(o[1]!, opts);
      }
      return null;
    case 'agy':
      final a = _agyApprove.firstMatch(msg);
      if (a != null) return AskApprove(a[1]!, a[2]!);
      return null;
    default:
      return null;
  }
}

final _split = RegExp(r'&&|\|\||;|\||\n|&');
final _assign = RegExp(r'^[A-Za-z_][A-Za-z0-9_]*=');
const _wrappers = {'sudo', 'env', 'xargs', 'time', 'nohup', 'command'};
const _sudoArgFlags = {'-u', '-g', '-h', '-p', '-C', '-U', '-r', '-t'};

/// Drops `NAME=value` words, wrappers (`sudo`, `env`, `xargs`, ...) with their flags, and git's global options, so
/// the program word comes first.
String _normalise(String seg) {
  final t = seg.split(RegExp(r'\s+')).where((e) => e.isNotEmpty).toList();
  var i = 0;
  while (i < t.length) {
    if (_assign.hasMatch(t[i])) {
      i++;
    } else if (_wrappers.contains(t[i])) {
      final w = t[i++];
      while (i < t.length && t[i].startsWith('-')) {
        final f = t[i++];
        if (w == 'sudo' && _sudoArgFlags.contains(f) && i < t.length) i++;
      }
    } else {
      break;
    }
  }
  final rest = t.sublist(i);
  if (rest.isNotEmpty && rest[0] == 'git') {
    var j = 1;
    while (j < rest.length && rest[j].startsWith('-')) {
      j += (rest[j] == '-C' || rest[j] == '-c') ? 2 : 1;
    }
    return ['git', ...rest.sublist(j > rest.length ? rest.length : j)].join(' ');
  }
  return rest.join(' ');
}

List<String> _segments(String command) =>
    command.split(_split).map((e) => _normalise(e.trim())).where((e) => e.isNotEmpty).toList();

bool _starts(String seg, String prefix) => seg == prefix || seg.startsWith('$prefix ');

enum _Plain { test, build, commit, push, delete, install }

const _plain = <(String, _Plain)>[
  ('cargo test', _Plain.test),
  ('flutter test', _Plain.test),
  ('npm test', _Plain.test),
  ('pytest', _Plain.test),
  ('go test', _Plain.test),
  ('cargo build', _Plain.build),
  ('flutter build', _Plain.build),
  ('npm run build', _Plain.build),
  ('git commit', _Plain.commit),
  ('git push', _Plain.push),
  ('rm', _Plain.delete),
  ('npm install', _Plain.install),
  ('pip install', _Plain.install),
  ('cargo add', _Plain.install),
];

String _plainWord(_Plain p, PhoneL10n w) => switch (p) {
      _Plain.test => w.replyPlainTest,
      _Plain.build => w.replyPlainBuild,
      _Plain.commit => w.replyPlainCommit,
      _Plain.push => w.replyPlainPush,
      _Plain.delete => w.replyPlainDelete,
      _Plain.install => w.replyPlainInstall,
    };

/// Plain words for a shell command (first matching segment); null when unknown. [words]: null for the language the
/// app shows now.
String? plainWords(String command, {PhoneL10n? words}) {
  for (final seg in _segments(command)) {
    for (final (prefix, p) in _plain) {
      if (_starts(seg, prefix)) return _plainWord(p, words ?? phoneWordsNow);
    }
  }
  return null;
}

/// Plain words for a tool name such as `Write`.
String? plainWordsForTool(String toolName, {PhoneL10n? words}) => switch (toolName) {
      'Write' || 'Edit' => (words ?? phoneWordsNow).replyPlainEdit,
      'Read' => (words ?? phoneWordsNow).replyPlainRead,
      _ => null,
    };

enum _Why { deleted, pushed, published, merged, released, request, data }

const _risky = <(String, _Why)>[
  ('rm', _Why.deleted),
  ('git clean', _Why.deleted),
  ('git reset --hard', _Why.deleted),
  ('git push', _Why.pushed),
  ('npm publish', _Why.published),
  ('cargo publish', _Why.published),
  ('gh pr merge', _Why.merged),
  ('gh release', _Why.released),
];

String _whyWord(_Why why, PhoneL10n w) => switch (why) {
      _Why.deleted => w.replyRiskDeleted,
      _Why.pushed => w.replyRiskPushed,
      _Why.published => w.replyRiskPublished,
      _Why.merged => w.replyRiskMerged,
      _Why.released => w.replyRiskReleased,
      _Why.request => w.replyRiskRequest,
      _Why.data => w.replyRiskData,
    };

final _dataWords = RegExp(r'\b(drop|delete|truncate)\b', caseSensitive: false);

/// Short options of curl that take a value, glued on or as the next word.
const _curlShortValue = 'AbcCdDeEFHKmoPQrtTuUwxXyYz';
final _curlWrites = RegExp(r'^(POST|PUT|PATCH|DELETE)$');

/// Whether a `curl` sends data: a body, a form, a file, or a method that writes. Short options may be glued together
/// and to their value (`-sSd@f`, `-Fx=y`, `-XPOST`). Read as the serve's card headline reads it.
bool _curlSends(String seg) {
  if (!_starts(seg, 'curl')) return false;
  final toks = seg.split(RegExp(r'\s+'));
  bool next(int i) => i + 1 < toks.length && _curlWrites.hasMatch(toks[i + 1]);
  for (var i = 1; i < toks.length; i++) {
    final x = toks[i];
    if (x.startsWith('--')) {
      final eq = x.indexOf('=');
      final name = eq < 0 ? x.substring(2) : x.substring(2, eq);
      if (name.startsWith('data') || const {'form', 'form-string', 'json', 'upload-file'}.contains(name)) return true;
      if (name == 'request' && (eq < 0 ? next(i) : _curlWrites.hasMatch(x.substring(eq + 1)))) return true;
      continue;
    }
    if (!x.startsWith('-')) continue;
    for (var j = 1; j < x.length; j++) {
      final ch = x[j];
      if (ch == 'd' || ch == 'F' || ch == 'T') return true;
      if (_curlShortValue.contains(ch)) {
        final rest = x.substring(j + 1);
        if (ch == 'X' && (rest.isEmpty ? next(i) : _curlWrites.hasMatch(rest))) return true;
        break;
      }
    }
  }
  return false;
}

/// The first can't-undo thing in the command, with the reason; null when none. [word] is the command's own word;
/// [why] is in [words] (null: the language the app shows now).
({String word, String why})? riskOf(String command, {PhoneL10n? words}) {
  String why(_Why y) => _whyWord(y, words ?? phoneWordsNow);
  for (final seg in _segments(command)) {
    for (final (prefix, y) in _risky) {
      if (_starts(seg, prefix)) return (word: prefix, why: why(y));
    }
    if (_curlSends(seg)) return (word: 'curl', why: why(_Why.request));
    final m = _dataWords.firstMatch(seg);
    if (m != null) return (word: m[0]!.toLowerCase(), why: why(_Why.data));
  }
  return null;
}

final _mdLink = RegExp(r'\[([^\]]*)\]\([^)]*\)');

/// One line for a finished turn; markdown links shrink to their text. [words]: null for the language the app shows
/// now.
String doneLine(String? msg, {PhoneL10n? words}) {
  final s = (msg ?? '').replaceAllMapped(_mdLink, (m) => m[1]!).trim();
  return s.isEmpty ? (words ?? phoneWordsNow).replyDone : s;
}
