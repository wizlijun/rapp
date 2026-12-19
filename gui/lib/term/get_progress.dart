// How far a get is, in the app's words (session-resources spec §18 一): how much came of how much, how fast, and how long
// it still takes; and how far the other device is with a preview it makes.
import 'dart:math' as math;

import '../l10n/embed/embed_words.dart';
import '../ui/load_row.dart' show memBytes;

/// How fast bytes come: bytes a second over the last 3 s.
class GetRate {
  static const _window = Duration(seconds: 3);

  /// (bytes so far, when), oldest first.
  final _samples = <(int, Duration)>[];

  /// [got] bytes so far, [at] some time since the get began.
  void add(int got, Duration at) {
    _samples.add((got, at));
    // The newest sample at or before 3 s back is kept: what came is counted from there. Older ones do not count.
    final from = at - _window;
    while (_samples.length > 1 && _samples[1].$2 <= from) {
      _samples.removeAt(0);
    }
  }

  /// From the newest sample at or before 3 s before the last one, to the last; null while that is less than 1 s
  /// (one sample is none). 0 when nothing came in that time.
  double? get perSecond {
    if (_samples.length < 2) return null;
    final (got0, at0) = _samples.first;
    final (got1, at1) = _samples.last;
    final took = at1 - at0;
    if (took < const Duration(seconds: 1)) return null;
    return math.max(0, got1 - got0) * Duration.microsecondsPerSecond / took.inMicroseconds;
  }
}

/// `a.png 3.2 / 12 MB · 1.1 MB/s · 还要 8 秒`: [got] of [size] bytes, both in the unit of the size, and at [rate] bytes a
/// second (null or 0: not known, and nothing is said of it or of the time). A [size] of 0 is just the name.
String gettingWords(String name, int got, int size, double? rate) {
  if (size <= 0) return name;
  final far = '$name ${_inUnitOf(got, size)} / ${memBytes(size)}';
  if (rate == null || rate <= 0) return far;
  return embedNow.getProgressLeft(far, memBytes(rate), _left(math.max(0, size - got) / rate));
}

/// [b] in the unit [memBytes] writes [size] in, by its rules; without the unit.
String _inUnitOf(int b, int size) {
  if (b == 0) return '0';
  var i = 0;
  for (var s = size.toDouble(); s >= 1024 && i < 5; s /= 1024) {
    i++;
  }
  final v = b / math.pow(1024, i);
  return v < 10 && i > 0 ? v.toStringAsFixed(1) : '${v.round()}';
}

/// Seconds to the nearest, at least 1; minutes rounded up from a minute on; hours rounded up from 2 h on.
String _left(double seconds) {
  if (seconds < 59.5) return embedNow.getProgressSeconds(math.max(1, seconds.round()));
  if (seconds < 2 * 3600) return embedNow.getProgressMinutes((seconds / 60).ceil());
  return embedNow.getProgressHours((seconds / 3600).ceil());
}

/// How far the other device is with the preview of [name]: [pct] made, or [ahead] others before it in the queue.
String makingWords(String name, int pct, int ahead) =>
    ahead > 0 ? embedNow.getProgressQueued(name, ahead) : embedNow.getProgressMaking(name, pct);
