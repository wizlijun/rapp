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

/// Between two asks for the same paths, and after one that failed.
const _againWait = Duration(seconds: 10);

/// More paths than this are not remembered as asked for.
const _maxAsked = 2000;

// The same cuts as the device makes (rust/term/src/paths.rs).
final _token = RegExp('[^\\s"\'`<>|()\\[\\]{}（）「」『』《》【】，。；：、！？]+');
final _tail = RegExp(r'(?:[.,;:!?]|:\d+|#L\d+(?:-L\d+)?)+$');

/// Not only strokes and dots, as in 「//」 or a spinner.
final _letter = RegExp(r'[A-Za-z0-9]|[^\x00-\x7f]');

/// 「3/50」, 「1.2k/200k」, 「5MB/s」: a count that runs is no new path every time.
final _count = RegExp(r'^[\d.,:%]+[kKmMgGtT]?i?[bB]?(?:/(?:[\d.,:%]+[kKmMgGtT]?i?[bB]?|s|sec|min|h))+$');

/// The files of one terminal that are written on its screen.
class TermFiles extends ChangeNotifier {
  TermFiles({required this.model, required Future<List<TermFile>?> Function() ask})
      // ignore: prefer_initializing_formals
      : _ask = ask {
    model.addListener(_onModel);
  }

  final TermModel model;

  /// Asks the device; null: it is too old.
  final Future<List<TermFile>?> Function() _ask;

  List<TermFile> _files = const [];

  /// The ones on the screen, as the last answer had them.
  List<TermFile> get files => _files;

  bool _active = false;

  /// The terminal can be seen: only then it is asked, and once each time it comes into view.
  bool get active => _active;
  set active(bool v) {
    if (v == _active || _disposed) return;
    _active = v;
    if (v) {
      _entered = _changed = true;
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
  DateTime? _lastAsk;

  /// After a failure, no ask before this.
  DateTime? _notBefore;
  Timer? _timer;

  /// The ask on its way; it never fails.
  Future<List<TermFile>?>? _out;

  @override
  void dispose() {
    _disposed = true;
    model.removeListener(_onModel);
    _timer?.cancel();
    super.dispose();
  }

  /// For a person who waits: asks at once, after the one on its way. All files of the session, also those that are not on
  /// the screen; null when there is no answer.
  Future<List<TermFile>?> askNow() async {
    while (_out != null) {
      await _out;
    }
    return _disposed || _old ? null : _send();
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
    // The running wait looks at the screen when it is over.
    if (_newSince != null && _timer != null) return;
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
      unawaited(_send());
    } else {
      _timer = Timer(wait, _plan);
    }
  }

  DateTime? _due() {
    if (model.screen.isEmpty) return null;
    final DateTime at;
    final last = _lastAsk;
    if (_entered) {
      at = clock.now();
    } else {
      final paths = _paths();
      if (paths.any((p) => !_asked.contains(p.path))) {
        at = (_newSince ??= clock.now()).add(_newPathWait);
      } else {
        _newSince = null;
        // A file may have been made since.
        if (!_changed || last == null || paths.every((p) => p.known)) return null;
        at = last.add(_againWait);
      }
    }
    final not = _notBefore;
    return not != null && not.isAfter(at) ? not : at;
  }

  Future<List<TermFile>?> _send() => _out = _answer();

  Future<List<TermFile>?> _answer() async {
    final paths = {for (final p in _paths()) p.path};
    final entered = _entered;
    _timer?.cancel();
    _timer = null;
    _entered = _changed = false;
    _newSince = null;
    _lastAsk = clock.now();
    List<TermFile>? got;
    try {
      got = await Future.sync(_ask);
      _notBefore = null;
      _old = got == null;
      if (_asked.length > _maxAsked) _asked.clear();
      _asked.addAll(paths);
    } catch (_) {
      // Nothing was answered: the same reasons hold once the wait is over.
      _notBefore = clock.now().add(_againWait);
      _changed = true;
      _entered |= entered && _active;
    }
    _out = null;
    if (_disposed) return got;
    if (got != null) {
      final on = [for (final f in got) if (f.seen.isNotEmpty) f];
      if (!listEquals(on, _files)) {
        _files = on;
        notifyListeners();
      }
    }
    _plan();
    return got;
  }

  /// What looks like a path on the current screen, wrapped rows joined, and whether a known file is written there. Looser
  /// than the device: a part of a quoted path with blanks counts too.
  List<({String path, bool known})> _paths() {
    final out = <({String path, bool known})>[];
    final screen = model.screen, wrapped = model.wrapped;
    final line = StringBuffer();
    for (var y = 0; y < screen.length; y++) {
      line.write(screen[y].text);
      if (wrapped.contains(y) && y + 1 < screen.length) continue;
      final text = line.toString();
      line.clear();
      if (!hasSeparator(text)) continue;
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
