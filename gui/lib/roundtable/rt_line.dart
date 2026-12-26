// The faint line between two seated Hosts (round-table spec §5.7; rt-line, 东家 12-26): how faint it is by now, and the
// card a tap on it opens: what those two said last, very short. Pure functions; the controller and the page use them.
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart' show StringCharacters;

import '../canvas/canvas_link.dart' show CanvasRect;
import '../chat/chat_model.dart';
import '../chat/everyone_model.dart';
import 'roundtable_scene.dart';

/// How much of the line is left [now] (Unix seconds) for a line sent at [at]: 1 when it was just sent (as dark as the line
/// always was), down in a straight line to 0 at [rtLineFor]. A time a little ahead of this clock counts as just now.
double rtLineFade(int at, int now) {
  final age = now - at;
  if (age <= 0) return 1;
  final left = 1 - age / rtLineFor.inSeconds;
  return left <= 0 ? 0 : left;
}

/// The two devices of a line's key (`line:<from>:<to>`), when both are among [devices] (device ids may hold a colon).
(String, String)? rtLinePair(String key, Iterable<String> devices) {
  if (!key.startsWith('line:')) return null;
  for (final a in devices) {
    for (final b in devices) {
      if (a != b && key == 'line:$a:$b') return (a, b);
    }
  }
  return null;
}

/// [scene] with each faint line's `rapp.fade` (two decimals) from when [board] says its words were sent, and `rapp.on` on
/// the line whose card is open ([on], its key). Lines of no Host in [board] keep their look. [scene] is not changed.
Map<String, Object?> rtWithLines(Map<String, Object?> scene, {required ChatBoard board, required int now, String? on}) {
  final edges = scene['edges'];
  if (edges is! List || edges.isEmpty) return scene;
  final devices = [for (final h in board.hosts) h.device];
  final hosts = {for (final h in board.hosts) h.device: h};
  Object? line(Object? e) {
    if (e is! Map) return e;
    final rapp = e['rapp'];
    if (rapp is! Map || rapp['rel'] != 'says') return e;
    final key = rapp['record'];
    final pair = key is String ? rtLinePair(key, devices) : null;
    final from = pair == null ? null : hosts[pair.$2]?.fromHost;
    final at = from?['at'];
    if (pair == null || at is! num || from?['device'] != pair.$1) return e;
    final fade = (rtLineFade(at.toInt(), now) * 100).round() / 100;
    return {
      ...Map<String, Object?>.from(e),
      'rapp': {...Map<String, Object?>.from(rapp), 'fade': fade, if (key == on) 'on': true},
    };
  }

  return {...scene, 'edges': [for (final e in edges) line(e)]};
}

// ---- the card's words ---------------------------------------------------------------------------------------------------

/// How long a line on the card may be, in the width of Latin letters: a CJK character counts two, so about 20 of those or
/// 40 letters.
const rtLineWidth = 40;

final _source = RegExp(r'[（(]\s*(?:来自|from\b)[^（）()]*[）)]', caseSensitive: false);
final _term = RegExp(r'#\d*/?term:\S+|\bterm:pty:\S+');
final _task = RegExp(r'\btask[_ -]?id\s*[:=：]\s*\S+|\btoolu_\w+|\b[0-9a-f]{12,}\b', caseSensitive: false);
// A path: two parts or more (/Users/x, a/b/c.md), or one after ~/ ./ ../; not a /command.
final _path = RegExp(r'(?<![\w:/.])(?:(?:~|\.{1,2})/[^\s，。；、）)]+|/?[\w.@+-]+(?:/[\w.@+-]+)+/?|[A-Za-z]:\\[^\s，。；、）)]+)');
final _url = RegExp(r'\b[a-z][a-z0-9+.-]*://\S+', caseSensitive: false);
final _space = RegExp(r'\s+');
final _beforeMark = RegExp(r' ([，。；：、！？）,.;:!?)])');
final _empty = RegExp(r'[（(]\s*[）)]');
// A space with CJK (or its marks) on both sides: what was taken out between them, or a line break; Chinese has none there.
final _wideSpace = RegExp(r'(?<=[\u{2E80}-\u{A4CF}\u{AC00}-\u{D7A3}\u{F900}-\u{FAFF}\u{FE30}-\u{FE4F}\u{FF00}-\u{FF60}]) (?=[\u{2E80}-\u{A4CF}\u{AC00}-\u{D7A3}\u{F900}-\u{FAFF}\u{FE30}-\u{FE4F}\u{FF00}-\u{FF60}])', unicode: true);

/// [s] as the card says it: no 「（来自 … #…/term:pty:…）」 source, no task id, no path, on one line. A web address stays.
String rtLineClean(String s) {
  final t = s.replaceAll(_source, ' ').replaceAll(_term, ' ').replaceAll(_task, ' ');
  final out = t.splitMapJoin(_url, onMatch: (m) => m[0]!, onNonMatch: (p) => p.replaceAll(_path, ' '));
  return out.replaceAll(_empty, ' ').replaceAll(_space, ' ').replaceAllMapped(_beforeMark, (m) => m[1]!).replaceAll(_wideSpace, '').trim();
}

/// How wide [c] is: 2 for CJK, kana, Hangul, full-width forms and pictures, else 1.
int _width(String c) {
  final r = c.runes.first;
  final wide = (r >= 0x1100 && r <= 0x115F) ||
      (r >= 0x2E80 && r <= 0xA4CF) ||
      (r >= 0xAC00 && r <= 0xD7A3) ||
      (r >= 0xF900 && r <= 0xFAFF) ||
      (r >= 0xFE30 && r <= 0xFE4F) ||
      (r >= 0xFF00 && r <= 0xFF60) ||
      (r >= 0xFFE0 && r <= 0xFFE6) ||
      (r >= 0x1F300 && r <= 0x1FAFF) ||
      (r >= 0x20000 && r <= 0x3FFFD);
  return wide ? 2 : 1;
}

/// [s] cleaned ([rtLineClean]) and cut to [width] ([rtLineWidth]), 「…」 at the end when it was cut.
String rtLineShort(String s, {int width = rtLineWidth}) {
  final t = rtLineClean(s);
  var used = 0;
  for (final c in t.characters) {
    used += _width(c);
  }
  if (used <= width) return t;
  final out = StringBuffer();
  used = 0;
  for (final c in t.characters) {
    final w = _width(c);
    if (used + w > width - 1) break;
    out.write(c);
    used += w;
  }
  return '${out.toString().trimRight()}…';
}

/// One row of the card: [name] (of [device]) said [text]; [to], [toName]: to whom, when the row says so (a line nobody has
/// answered yet: 「小布 → 老布：…」). [chat], [at]: the turn it is of, in whose chat (the one it went to), where a tap on the
/// words opens that chat (rt-handle).
typedef RtLineRow = ({String device, String name, String? to, String? toName, String text, String chat, int at});

/// What the card says of the two of [pair] from their lines in [g] (`chat_log {all, pair}`): the latest line one sent the
/// other, short; answered, two rows, the question and the answer. Empty when they have said nothing yet. [nameOf]: a
/// device's Host as the table names it (else the log's name).
List<RtLineRow> rtLineRows(Everyone g, (String, String) pair, {String? Function(String device)? nameOf}) {
  final (a, b) = pair;
  EveryoneTurn? last;
  var lastAt = -1;
  for (final l in g.lines) {
    if (l is! EveryoneTurn || (l.device != a && l.device != b)) continue;
    if (rtLineShort(l.text ?? '').isEmpty && rtLineShort(l.answer ?? '').isEmpty) continue;
    final at = math.max(l.at, l.answerAt ?? 0);
    if (at >= lastAt) {
      last = l;
      lastAt = at;
    }
  }
  final t = last;
  if (t == null) return const [];
  final to = t.device, from = to == a ? b : a;
  final toName = nameOf?.call(to) ?? t.name;
  final fromName = nameOf?.call(from) ?? t.fromName ?? from;
  final q = rtLineShort(t.text ?? ''), ans = rtLineShort(t.answer ?? '');
  return [
    if (q.isNotEmpty && ans.isNotEmpty) ...[
      (device: from, name: fromName, to: null, toName: null, text: q, chat: to, at: t.at),
      (device: to, name: toName, to: null, toName: null, text: ans, chat: to, at: t.at),
    ] else if (q.isNotEmpty)
      (device: from, name: fromName, to: to, toName: toName, text: q, chat: to, at: t.at)
    else
      (device: to, name: toName, to: null, toName: null, text: ans, chat: to, at: t.at),
  ];
}

// ---- where the card goes ------------------------------------------------------------------------------------------------

/// How far the card stands off the point tapped.
const rtLineCardGap = 12.0;

/// Where the card of a line goes in a [size] window: under the point the page says was tapped ([at], its middle), above
/// it when there is no room below, kept inside the window. Without [at] (a page that does not say), by the middle between
/// the two seats as a window that fits [scene] has them. Null when neither is known or the window is too small.
ui.Offset? rtLineCardSpot(
    {CanvasRect? at, Map<String, Object?>? scene, required (String, String) pair, required ui.Size size, required ui.Size card}) {
  ui.Offset? p;
  if (at != null) {
    p = ui.Offset(at.x + at.width / 2, at.y + at.height / 2);
  } else {
    final a = rtOnScreen(scene, rtSeatKey(pair.$1), size), b = rtOnScreen(scene, rtSeatKey(pair.$2), size);
    if (a != null && b != null) p = (a.center + b.center) / 2;
  }
  if (p == null) return null;
  final maxX = size.width - rtCardEdge - card.width, maxY = size.height - rtCardEdge - card.height;
  if (maxX < rtCardEdge || maxY < rtCardEdge) return null;
  final below = p.dy + rtLineCardGap;
  final y = below <= maxY ? below : p.dy - rtLineCardGap - card.height;
  return ui.Offset((p.dx - card.width / 2).clamp(rtCardEdge, maxX), y.clamp(rtCardEdge, maxY));
}
