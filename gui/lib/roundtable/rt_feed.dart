// The bubbles on the round table's desk (rt-feed; round-table spec §5.8, 东家 12-26): what the Hosts said back to the
// owner and what the owner said, a short line each, by time, the last few only, on the table under the summary. The data
// is the group chat's (`rapp chat log --all`, asked once with each round of the table); the canvas page draws it from the
// summary's rapp.seat (`feed`) and slides each new one in. Nothing here is worked out by a model: words are only cut.
import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show StringCharacters;

import '../chat/chat_source.dart';
import '../chat/everyone_model.dart';
import '../l10n/chat/chat_l10n.dart';
import 'roundtable_scene.dart' show rtInitial, rtSeatKey, rtSummaryKey;

/// At most this many go to the page; it shows as many as its desk holds (gui/pages/src/canvas/seat.ts FEED_ROWS, 5).
const rtFeedKeep = 6;

/// Nothing older than this is shown: two hours without a word, the desk is empty.
const rtFeedFor = Duration(hours: 2);

/// A Host answering another Host goes up only this long after what the owner said last (a roll call, a relay: the chain
/// the owner started). Later, or with the owner silent, it is a line between seats only (rt-line).
const rtFeedChain = Duration(minutes: 10);

/// Several new at once (a roll call): one each this often, by when each was said.
const rtFeedStep = Duration(milliseconds: 600);

/// How many lines of the group chat each round asks for.
const rtFeedLimit = 20;

/// How wide a line may be: a Chinese (or other wide) character counts two, so about 24 of them or 48 Latin ones.
const rtFeedWidth = 48;

/// What a tap on a Host's bubble opens: `feed:<device>` (its chat).
const rtFeedOpen = 'feed:';

/// Lines a schedule, the maze or a patrol put in: they come in as the owner's (`who: me`), but the owner never said them.
/// They, and what is answered to them, stay off the desk, and they start no chain. By how they begin, until the service
/// marks where a line came from (spec §5.8).
const rtFeedNoise = <String>['迷宫：', '迷宫:', '上线：', '上线:', '到点任务', '定时任务', '巡检', '夜间整理', '项目早报', '每日', '小睡'];

/// Whether [text] is a line of [rtFeedNoise].
bool rtFeedNoisy(String? text) {
  final t = text?.trimLeft() ?? '';
  return t.isNotEmpty && rtFeedNoise.any(t.startsWith);
}

/// What a tap on a Host's bubble of one turn opens (rt-handle): `feed@<at>:<device>`, its chat at that turn.
const rtFeedOpenAt = 'feed@';

final _feedAt = RegExp(r'^feed@(\d+):(.+)$');

/// The device of a bubble's key ([rtFeedOpen], [rtFeedOpenAt]); null for any other key.
String? rtFeedDevice(String key) {
  if (_feedAt.firstMatch(key) case final m?) return m[2];
  return key.startsWith(rtFeedOpen) && key.length > rtFeedOpen.length ? key.substring(rtFeedOpen.length) : null;
}

/// The turn a bubble's key opens its chat at ([rtFeedOpenAt]); null for a key that names none.
int? rtFeedTurn(String key) => int.tryParse(_feedAt.firstMatch(key)?[1] ?? '');

/// The key a tap on [l] opens: its Host's chat, at its turn when it has one.
String rtFeedKey(RtFeedLine l) => l.turn == null ? '$rtFeedOpen${l.device}' : '$rtFeedOpenAt${l.turn}:${l.device}';

/// One bubble: what the owner said ([owner]; [to] the Host it went to, null when said to everyone: the lead took it up),
/// or what the Host of [device] said back.
@immutable
class RtFeedLine {
  const RtFeedLine(
      {required this.id, required this.at, required this.device, required this.name, required this.text, this.owner = false, this.to, this.turn});
  final String id;

  /// Unix seconds: when it was said.
  final int at;

  /// The `at` of the turn it is of, in [device]'s chat (an answer's [at] is when it was answered): where a tap opens the
  /// chat (rt-handle). Null: not known, the chat opens at its end.
  final int? turn;
  final String device, name, text;
  final bool owner;
  final String? to;

  @override
  bool operator ==(Object other) =>
      other is RtFeedLine && other.id == id && other.at == at && other.device == device && other.name == name && other.text == text &&
      other.owner == owner && other.to == to && other.turn == turn;

  @override
  int get hashCode => Object.hash(id, at, device, name, text, owner, to, turn);

  @override
  String toString() => 'RtFeedLine($id, $name: $text)';
}

final _source = RegExp(r'[（(]\s*来自[^（）()]*[）)]');
final _taskId = RegExp(r'task_id\s*[=:：]\s*[\w.-]+', caseSensitive: false);
final _term = RegExp(r'term:pty:\S+');
final _link = RegExp(r'\[([^\]]*)\]\([^)]*\)');
final _url = RegExp(r'https?://\S+');
// A path: from the root, the home or here; or two slashes and more; or one and a file's ending.
final _paths = [
  RegExp(r'(?<![\w.])(?:~|\.{1,2})?/[^\s，。；、,;）)」』"\x27]+'),
  RegExp(r'[\w.@-]+(?:/[\w.@-]+){2,}/?'),
  RegExp(r'[\w.@-]+/[\w.@-]*\.[A-Za-z]\w{0,4}\b'),
];
final _lineMark = RegExp(r'^\s*(?:#{1,6}\s+|>\s*|[-*+•·]\s+|\d+[.)、]\s+)');
final _marks = RegExp(r'\*\*|__|\x60+|~~');
final _emptyPair = RegExp(r'[（(]\s*[）)]|【\s*】|\[\s*\]|「\s*」');
final _space = RegExp(r'\s+');
final _ends = RegExp(r'^[\s,，:：;；、]+|[\s,，:：;；、]+$');

int _wide(String c) => c.runes.first > 0x2E7F ? 2 : 1;

/// [text] as one short line (spec §5.8): no source (「（来自 … ）」), task_id, terminal, path or link address, no
/// markdown, no line break; cut to [width] ([_wide] counts a wide character two) with 「…」.
String rtFeedShort(String text, {int width = rtFeedWidth}) {
  var t = text.replaceAll(_source, '').replaceAll(_taskId, '').replaceAll(_term, '');
  t = t.replaceAllMapped(_link, (m) => m[1]!).replaceAll(_url, '');
  for (final p in _paths) {
    t = t.replaceAll(p, '');
  }
  t = t.split('\n').map((l) => l.replaceFirst(_lineMark, '')).join(' ');
  t = t.replaceAll(_marks, '').replaceAll(_emptyPair, '').replaceAll(_space, ' ').replaceAll(_ends, '');
  var used = 0;
  for (final c in t.characters) {
    used += _wide(c);
  }
  if (used <= width) return t;
  final out = StringBuffer();
  used = 0;
  for (final c in t.characters) {
    if (used + _wide(c) > width - 1) break;
    used += _wide(c);
    out.write(c);
  }
  return '${out.toString().trimRight()}…';
}

/// The owner's words in [t] and the Host they went to: `@名字` at the start (the group chat names who it went to) is taken
/// off; unnamed in the lead's chat, said to everyone (null).
(String words, String? to) _said(EveryoneTurn t, Everyone g) {
  final words = t.text!.trim();
  if (words.startsWith('@') || words.startsWith('＠')) {
    final r = routeOf(words, g);
    if (r.named && r.host?.device == t.device) return (r.text, t.name);
  }
  return (words, t.device == g.lead ? null : t.name);
}

/// The bubbles of [g] at [now] (Unix seconds), by time, and when the owner said something last ([ownerBefore] is that of
/// an earlier fetch: a chain it started goes on). Spec §5.8:
/// - the owner's lines (typed in the app; one typed in the terminal itself has no words to show) and the Host's answer;
/// - a Host answering another Host within [rtFeedChain] after the owner's last line, its answer only;
/// - never a crew's, a terminal's, a patrol's or the Host's own turn, a suggestion (note), or a line of [rtFeedNoise];
/// - nothing older than [rtFeedFor].
(List<RtFeedLine>, int?) rtFeedPick(Everyone g, {required int now, int? ownerBefore}) {
  final turns = [for (final l in g.lines) if (l is EveryoneTurn) l]..sort((a, b) => a.at.compareTo(b.at));
  final owners = <int>[?ownerBefore, for (final t in turns) if (t.byOwner && !rtFeedNoisy(t.text)) t.at]..sort();
  int? ownerBy(int at) {
    int? got;
    for (final o in owners) {
      if (o <= at) got = o;
    }
    return got;
  }

  final out = <RtFeedLine>[];
  void add(EveryoneTurn t, String kind, int at, String text, {bool owner = false, String? to}) {
    final short = rtFeedShort(text);
    if (short.isEmpty) return;
    out.add(RtFeedLine(id: '${t.device}/${t.at}/$kind', at: at, device: t.device, name: t.name, text: short, owner: owner, to: to, turn: t.at));
  }

  for (final t in turns) {
    final answer = t.answer;
    final answerAt = t.answerAt ?? t.at;
    if (t.byOwner) {
      if (rtFeedNoisy(t.text)) continue;
      if (t.text != null && t.text!.trim().isNotEmpty) {
        final (words, to) = _said(t, g);
        add(t, 'o', t.at, words, owner: true, to: to);
      }
      if (answer != null) add(t, 'a', answerAt, answer);
    } else if (t.who == EveryoneWho.host && answer != null) {
      final o = ownerBy(answerAt);
      if (o != null && answerAt - o <= rtFeedChain.inSeconds) add(t, 'a', answerAt, answer);
    }
  }
  final since = now - rtFeedFor.inSeconds;
  final kept = [for (final l in out) if (l.at >= since) l];
  // By time; at the same second the owner's line first.
  kept.sort((a, b) => a.at != b.at ? a.at.compareTo(b.at) : (a.owner == b.owner ? 0 : (a.owner ? -1 : 1)));
  return (kept, owners.isEmpty ? null : owners.last);
}

bool _no() => false;

/// What the desk shows and how new lines come onto it: the first fetch puts the last ones there at once; after that each
/// new one comes in by itself, [step] apart, by when it was said; with [still] (减少动画, Paper) all at once.
class RtFeed extends ChangeNotifier {
  RtFeed({required this.load, DateTime Function()? clock, this.still = _no, this.step = rtFeedStep, this.keep = rtFeedKeep})
      : _clock = clock ?? DateTime.now;

  /// The group chat, the last [rtFeedLimit] lines ([rtFeedLoad]).
  final Future<Everyone> Function() load;
  final DateTime Function() _clock;
  final bool Function() still;
  final Duration step;
  final int keep;

  List<RtFeedLine> _shown = const [];
  final _queue = <RtFeedLine>[];
  var _known = <String>{};
  bool _first = true, _busy = false, _disposed = false;
  Timer? _timer;
  int? _owner;

  /// On the desk now, oldest first.
  List<RtFeedLine> get shown => _shown;

  int get _now => _clock().millisecondsSinceEpoch ~/ 1000;

  /// Asks once (a round of the table); one still on its way, or one that fails, changes nothing.
  Future<void> fetch() async {
    if (_busy || _disposed) return;
    _busy = true;
    try {
      final g = await load().timeout(const Duration(seconds: 10));
      if (!_disposed) take(g);
    } catch (_) {
      // What is on the desk stays; the next round asks again.
    } finally {
      _busy = false;
    }
  }

  /// [g] came: what changed in place changes, what is new goes in line.
  void take(Everyone g) {
    if (_disposed) return;
    final now = _now;
    final (lines, owner) = rtFeedPick(g, now: now, ownerBefore: _owner);
    if (owner != null) _owner = owner;
    final byId = {for (final l in lines) l.id: l};
    final since = now - rtFeedFor.inSeconds;
    final before = _shown;
    // An answer that grew is the same bubble with its words now; one two hours old goes.
    _shown = [for (final s in _shown) if ((byId[s.id] ?? s).at >= since) byId[s.id] ?? s];
    for (var i = 0; i < _queue.length; i++) {
      _queue[i] = byId[_queue[i].id] ?? _queue[i];
    }
    final fresh = [for (final l in lines) if (!_known.contains(l.id)) l];
    _known = {...byId.keys, for (final s in _shown) s.id, for (final q in _queue) q.id};
    if (_first) {
      _first = false;
      _shown = lines.length > keep ? lines.sublist(lines.length - keep) : lines;
      _queue.clear();
    } else if (fresh.isNotEmpty) {
      _queue.addAll(fresh.length > keep ? fresh.sublist(fresh.length - keep) : fresh);
      if (still()) {
        _flush();
      } else if (_timer == null) {
        _reveal();
        return;
      }
    }
    if (!listEquals(before, _shown)) notifyListeners();
  }

  void _put(RtFeedLine l) {
    final next = [..._shown, l];
    _shown = next.length > keep ? next.sublist(next.length - keep) : next;
  }

  void _flush() {
    _timer?.cancel();
    _timer = null;
    for (final l in _queue) {
      _put(l);
    }
    _queue.clear();
  }

  void _reveal() {
    _timer = null;
    if (_disposed || _queue.isEmpty) return;
    if (still()) {
      _flush();
    } else {
      _put(_queue.removeAt(0));
      if (_queue.isNotEmpty) _timer = Timer(step, _reveal);
    }
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _timer?.cancel();
    super.dispose();
  }
}

/// How [source] asks for the group chat's last [limit] lines: this computer's service, or the device the hub asks for
/// everyone's chats (a phone, a tablet: one more ask a round). Null for any other source.
Future<Everyone> Function()? rtFeedLoad(ChatSource source, {int limit = rtFeedLimit}) {
  Everyone read(Map<String, dynamic> m) {
    if (m['ok'] == false) throw ChatException('${m['error'] ?? 'unknown'}');
    return Everyone.fromJson(m);
  }

  if (source is ServiceChatSource) {
    return () async {
      final c = await source.connect();
      try {
        return read(await c.requestRaw(everyoneLogCmd(limit: limit)));
      } finally {
        unawaited(c.close());
      }
    };
  }
  if (source is HubChatSource) {
    return () async {
      final via = source.via() ?? (throw ChatException('offline'));
      return read(await source.hub.chat(via, 'log', everyoneLogCmd(limit: limit)..remove('cmd')));
    };
  }
  return null;
}

/// [scene] with [lines] on the summary's seat as `feed` (contract: gui/pages/src/canvas/types.ts SeatFeed): a Host's row
/// with its name, initial, the avatar its seat has and the way to its chat; the owner's with 「你」 or 「你 → 小布」. [still]:
/// the page puts them in place without sliding. No lines: no feed (the desk is empty, nothing says so). [scene] is not
/// changed.
Map<String, Object?> rtWithFeed(Map<String, Object?> scene, List<RtFeedLine> lines, {required ChatL10n w, required bool still}) {
  final nodes = scene['nodes'];
  if (nodes is! List || lines.isEmpty) return scene;
  final avatars = <String, String>{};
  for (final n in nodes) {
    final rapp = n is Map ? n['rapp'] : null;
    final seat = rapp is Map ? rapp['seat'] : null;
    final key = rapp is Map ? rapp['key'] : null;
    if (key is String && seat is Map && seat['avatar'] is String) avatars[key] = seat['avatar'] as String;
  }
  final rows = [
    for (final l in lines)
      if (l.owner)
        {'id': l.id, 'me': true, 'name': l.to == null ? w.rtYou : '${w.rtYou} → ${l.to}', 'text': l.text}
      else
        {
          'id': l.id,
          'name': l.name,
          'initial': rtInitial(l.name),
          'avatar': ?avatars[rtSeatKey(l.device)],
          'open': rtFeedKey(l),
          'text': l.text,
        },
  ];
  return {
    ...scene,
    'nodes': [
      for (final n in nodes)
        if (n is Map && n['rapp'] is Map && (n['rapp'] as Map)['key'] == rtSummaryKey && (n['rapp'] as Map)['seat'] is Map)
          {
            ...Map<String, Object?>.from(n),
            'rapp': {
              ...Map<String, Object?>.from(n['rapp'] as Map),
              'seat': {...Map<String, Object?>.from((n['rapp'] as Map)['seat'] as Map), 'feed': {'still': still, 'rows': rows}},
            },
          }
        else
          n,
    ],
  };
}
