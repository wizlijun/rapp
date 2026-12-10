// When a text terminal is asked for its files: only while it is in view, and only when its screen has something new
// that looks like a path (session-resources spec §14). The device decides what is a file; here it is only guessed.
import 'dart:async';

import 'package:clock/clock.dart';
import 'package:flutter/foundation.dart';

import 'files_api.dart';
import 'sgr.dart' show TermLine;
import 'term_model.dart';
import 'term_select.dart';

export 'files_api.dart';

/// From the first sight of a new path to the ask: what comes with it is asked for together.
const _newPathWait = Duration(milliseconds: 400);

/// The least time from one ask by itself to the next for new paths, while those keep coming: after the first, the second,
/// and any later one.
const _gaps = [Duration(seconds: 2), Duration(seconds: 5), Duration(seconds: 10)];

/// Between two asks for the same paths, and after one that failed; each further failure doubles it, up to [_maxWait].
const _againWait = Duration(seconds: 10);
const _maxWait = Duration(minutes: 5);

/// This long without a new path, and the gaps start over.
const _quiet = Duration(seconds: 10);

/// What an ask that began this long ago said still counts for a tap.
const _freshFor = Duration(seconds: 2);

/// The longest a tap waits to hear what its writing means now.
const _tapWait = Duration(milliseconds: 1500);

/// More paths than this are not remembered as asked for.
const _maxAsked = 2000;

/// Most writings that are known at a time.
const _maxWritings = 500;

// The same cuts as the device makes (rust/term/src/paths.rs).
final _token = RegExp('[^\\s"\'`<>|()\\[\\]{}（）「」『』《》【】，。；：、！？]+');
final _tail = RegExp(r'(?:[.,;:!?]|:\d+|#L\d+(?:-L\d+)?)+$');

/// Not only strokes and dots, as in 「//」 or a spinner.
final _letter = RegExp(r'[A-Za-z0-9]|[^\x00-\x7f]');

/// 「3/50」, 「1.2k/200k」, 「5MB/s」: a count that runs is no new path every time.
final _count = RegExp(r'^[\d.,:%]+[kKmMgGtT]?i?[bB]?(?:/(?:[\d.,:%]+[kKmMgGtT]?i?[bB]?|s|sec|min|h))+$');

/// An answer without a look at the screen says as little about it as none.
class _NotLooked implements Exception {
  const _NotLooked();
}

/// The files of one terminal that are, or were, written on its screen.
class TermFiles extends ChangeNotifier {
  TermFiles({required this.model, required Future<FileList?> Function() ask})
      // ignore: prefer_initializing_formals
      : _ask = ask {
    model.addListener(_onModel);
  }

  final TermModel model;

  /// Asks the device; null: it is too old.
  final Future<FileList?> Function() _ask;

  /// What each writing means, as the newest answer that had it said; the one longest not in an answer first.
  Map<String, TermFile> _known = {};
  List<TermFile> _files = const [];

  /// The files with every way they are written on the screen, or were before it scrolled off: the history has links too.
  List<TermFile> get files => _files;

  /// The device can open a file itself, as its last answer said; null: none came yet.
  bool? get opens => _opens;
  bool? _opens;

  bool _active = false;

  /// The terminal can be seen: only then it is asked, and once each time it comes into view. The waits after failures
  /// start over then: the network may be back.
  bool get active => _active;
  set active(bool v) {
    if (v == _active || _disposed) return;
    _active = v;
    if (v) {
      _entered = _changed = true;
      _startOver();
      _wait = Duration.zero;
      _tried.clear();
      _screen = model.screen;
      _plan();
    } else {
      _entered = false;
      _newSince = null;
      _timer?.cancel();
      _timer = null;
    }
  }

  var _disposed = false;

  /// It came into view and was not asked since.
  var _entered = false;

  /// The screen changed since the last ask.
  var _changed = false;
  List<TermLine> _screen = const [];

  /// The device is too old: never asked again.
  var _old = false;

  /// The paths an answer has covered, found or not.
  final _asked = <String>{};

  /// When a path that was not asked for yet was first seen.
  DateTime? _newSince;

  /// How many asks for new paths were answered without [_quiet] between them, and when the last of those paths was asked
  /// for or left the screen.
  var _streak = 0;
  DateTime? _newUntil;

  /// When the last ask by itself began, which the next one keeps its gap from; null: it keeps none.
  DateTime? _gapFrom;
  DateTime? _lastAsk;

  /// When the last ask that was answered began.
  DateTime? _answered;

  /// Since the last answer: when an ask last failed, how long to wait after it ([_againWait] at least), and the paths
  /// there were.
  DateTime? _failed;
  var _wait = _againWait;
  final _tried = <String>{};
  Timer? _timer;

  /// The ask on its way; it never fails.
  Future<FileList?>? _out;

  @override
  void dispose() {
    _disposed = true;
    model.removeListener(_onModel);
    _timer?.cancel();
    super.dispose();
  }

  /// Asks at once, after the one on its way: it follows a person's tap, so it looks neither at [active] nor at the waits.
  /// All files of the session, also those that are not on the screen; null when there is no answer.
  Future<FileList?> askNow() async {
    _startOver();
    while (_out != null) {
      await _out;
    }
    return _disposed || _old ? null : _send();
  }

  /// The file that [written], which a person tapped, means now: the program may have gone to another directory, or the
  /// file grown. Asks when the last answer is not fresh; null when none comes in time. Never fails.
  Future<TermFile?> meant(String written) async {
    final since = clock.now().subtract(_freshFor);
    bool fresh() => _answered != null && !_answered!.isBefore(since);
    _startOver();
    if (fresh()) {
      _plan(); // what waited for its gap
    } else {
      await _askSince(since).timeout(_tapWait, onTimeout: () {});
    }
    return fresh() ? _known[written] : null;
  }

  /// Waits for an ask that began at [since] or later; starts one when there is none, unless the tap no longer waits.
  Future<void> _askSince(DateTime since) async {
    final until = clock.now().add(_tapWait);
    while (_out != null) {
      final began = _lastAsk!;
      await _out;
      if (!began.isBefore(since)) return;
    }
    if (_disposed || _old || !clock.now().isBefore(until)) return;
    await _send();
  }

  /// The gaps begin anew: a person came to the terminal or tapped on it.
  void _startOver() {
    _streak = 0;
    _gapFrom = null;
  }

  void _onModel() {
    if (!_active || _old) return;
    final now = model.screen;
    if (identical(now, _screen)) return; // scrolled, or a note
    // A row that stayed is the same object.
    final same = listEquals(now, _screen);
    _screen = now;
    if (same) return;
    _changed = true;
    // The wait for new paths looks at the screen when it is over.
    if (_newSince != null && _timer != null && _failed == null) return;
    _plan();
  }

  /// Asks now, or sets the timer for when to; neither without a reason.
  void _plan() {
    if (!_active || _old || _disposed || _out != null) return;
    _timer?.cancel();
    _timer = null;
    final at = _due();
    if (at == null) return;
    final wait = at.difference(clock.now());
    if (wait <= Duration.zero) {
      unawaited(_send(tapped: false));
    } else {
      _timer = Timer(wait, _plan);
    }
  }

  DateTime? _due() {
    if (model.screen.isEmpty) return null;
    DateTime at;
    final last = _lastAsk, failed = _failed, paths = _paths();
    if (failed != null && paths.isEmpty) return null;
    if (_entered) {
      at = clock.now();
    } else if (paths.any((p) => !_asked.contains(p.path))) {
      if (_newSince == null) {
        _newSince = clock.now();
        if (_newUntil == null || !_newSince!.isBefore(_newUntil!.add(_quiet))) _streak = 0;
      }
      at = _newSince!.add(_newPathWait);
      final gap = _gapFrom?.add(_gaps[(_streak - 1).clamp(0, _gaps.length - 1)]);
      if (gap != null && gap.isAfter(at)) at = gap;
    } else {
      if (_newSince != null) _newUntil = clock.now();
      _newSince = null;
      // A file may have been made since.
      if (!_changed || last == null || paths.every((p) => p.known)) return null;
      at = last.add(_againWait);
    }
    if (failed == null) return at;
    final short = _wait < _againWait || _untried(paths.map((p) => p.path));
    final not = failed.add(short ? _againWait : _wait);
    return not.isAfter(at) ? not : at;
  }

  /// One of [paths] was in no ask yet, not even in one that failed.
  bool _untried(Iterable<String> paths) => paths.any((p) => !_asked.contains(p) && !_tried.contains(p));

  Future<FileList?> _send({bool tapped = true}) => _out = _answer(tapped);

  Future<FileList?> _answer(bool tapped) async {
    final paths = {for (final p in _paths()) p.path};
    final written = _written(), entered = _entered, began = clock.now();
    _timer?.cancel();
    _timer = null;
    _entered = _changed = false;
    _newSince = null;
    _lastAsk = began;
    final news = paths.any((p) => !_asked.contains(p));
    if (tapped || entered) {
      _startOver();
    } else {
      _gapFrom = began;
    }
    FileList? got;
    try {
      got = await Future.sync(_ask);
      _old = got == null;
      if (got != null) _opens = got.opens;
      if (got?.looked == false) throw const _NotLooked();
      _answered = began;
      _failed = null;
      _tried.clear();
      if (_asked.length > _maxAsked) _asked.clear();
      _asked.addAll(paths);
      // Unless a tap started over meanwhile.
      if (news && _gapFrom == began) {
        _streak++;
        _newUntil = clock.now();
      }
    } catch (_) {
      // Nothing was learnt of the screen: the same reasons hold once the wait is over.
      final twice = _wait * 2;
      final over = _failed == null || twice < _againWait || _untried(paths);
      _wait = over ? _againWait : (twice < _maxWait ? twice : _maxWait);
      _failed = clock.now();
      if (_tried.length > _maxAsked) _tried.clear();
      _tried.addAll(paths);
      _changed = true;
      _entered |= entered && _active;
    }
    _out = null;
    if (_disposed) return got;
    if (got != null && got.looked) _merge(got.items, written);
    _plan();
    return got;
  }

  /// Takes an answer over what is known. [written]: the known writings that were on the screen when it was asked for.
  void _merge(List<TermFile> got, Set<String> written) {
    final byAddr = {for (final f in got) f.addr: f};
    final now = {
      for (final f in got)
        for (final w in f.seen) w: TermFile(addr: f.addr, path: f.path, size: f.size, dir: f.dir),
    };
    // Still there, and no file any more.
    final gone = _written().intersection(written).difference(now.keys.toSet());
    final next = <String, TermFile>{
      for (final MapEntry(key: w, value: f) in _known.entries)
        if (!now.containsKey(w) && !gone.contains(w))
          w: TermFile(addr: f.addr, path: f.path, size: byAddr[f.addr]?.size ?? f.size, dir: f.dir),
      ...now,
    };
    while (next.length > _maxWritings) {
      next.remove(next.keys.first);
    }
    final same = mapEquals(next, _known);
    _known = next;
    if (same) return;
    final seen = <TermFile, List<String>>{};
    next.forEach((w, f) => (seen[f] ??= []).add(w));
    _files = [for (final MapEntry(key: f, value: s) in seen.entries) TermFile(addr: f.addr, path: f.path, size: f.size, seen: s, dir: f.dir)];
    notifyListeners();
  }

  /// The lines of the current screen that can have a path in them, wrapped rows joined; with [broken], also the words a
  /// program broke across rows itself, joined as the device joins them (no reason to ask: their pieces are asked for).
  Iterable<String> _lines({bool broken = false}) sync* {
    final screen = model.screen, wrapped = model.wrapped;
    final line = StringBuffer();
    for (var y = 0; y < screen.length; y++) {
      line.write(screen[y].text);
      if (wrapped.contains(y) && y + 1 < screen.length) continue;
      final text = line.toString();
      line.clear();
      if (hasSeparator(text)) yield text;
    }
    if (!broken) return;
    for (final w in brokenWords([for (final l in screen) l.text])) {
      if (hasSeparator(w.text)) yield w.text;
    }
  }

  /// The known writings on the current screen.
  Set<String> _written() => {
        for (final text in _lines(broken: true))
          for (final t in targetsIn(text, files: _files))
            if (t.target case FileTarget(:final written)) written,
      };

  /// What looks like a path on the current screen, and whether a known file is written there. Looser than the device: a
  /// part of a quoted path with blanks counts too.
  List<({String path, bool known})> _paths() {
    final out = <({String path, bool known})>[];
    for (final text in _lines()) {
      final links = targetsIn(text, files: _files);
      for (final m in _token.allMatches(text)) {
        final t = m[0]!;
        if (t.length > 1024 || !hasSeparator(t) || t.contains('://')) continue;
        final path = t.replaceFirst(_tail, '');
        if (!hasSeparator(path) || !_letter.hasMatch(path) || _count.hasMatch(path)) continue;
        out.add((path: path, known: links.any((l) => l.target is FileTarget && l.start < m.end && l.end > m.start)));
      }
    }
    return out;
  }
}
