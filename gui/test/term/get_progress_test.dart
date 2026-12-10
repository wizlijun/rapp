import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/term/get_progress.dart';

const _mb = 1024 * 1024;

/// A megabyte a second.
const _mbs = 1024.0 * 1024;

Duration _s(num s) => Duration(milliseconds: (s * 1000).round());

void main() {
  group('gettingWords', () {
    test('how much came of how much, how fast, and how long it still takes', () {
      expect(gettingWords('a.png', 3355443, 12582912, 1153433), 'a.png 3.2 / 12 MB · 1.1 MB/s · 还要 8 秒');
    });

    test('without a speed only how much came', () {
      expect(gettingWords('a.png', 3355443, 12582912, null), 'a.png 3.2 / 12 MB');
      expect(gettingWords('a.png', 3355443, 12582912, 0), 'a.png 3.2 / 12 MB');
    });

    test('both in the unit of the size', () {
      expect(gettingWords('a.png', 512000, 921600, null), 'a.png 500 / 900 KB');
      expect(gettingWords('a.png', 512000, 12582912, null), 'a.png 0.5 / 12 MB');
      expect(gettingWords('a.png', 300, 900, null), 'a.png 300 / 900 B');
    });

    test('how long: seconds, minutes rounded up, hours from 2 h', () {
      expect(gettingWords('a', 0, 90 * _mb, _mbs), endsWith('还要 2 分钟'));
      expect(gettingWords('a', 0, 3 * 3600 * _mb, _mbs), endsWith('还要 3 小时'));
      expect(gettingWords('a', 0, 119 * 60 * _mb, _mbs), endsWith('还要 119 分钟'));
      expect(gettingWords('a', _mb - 10, _mb, _mbs), endsWith('还要 1 秒'));
      expect(gettingWords('a', 0, 59 * _mb, _mbs), endsWith('还要 59 秒'));
    });

    test('a size of 0 is just the name', () {
      expect(gettingWords('a.png', 0, 0, 1000), 'a.png');
    });
  });

  group('makingWords', () {
    test('how far it is made, or how many are before it', () {
      expect(makingWords('a.mov', 40, 0), '正在压缩 a.mov 40%');
      expect(makingWords('a.mov', 0, 1), '排队压缩 a.mov（前面还有 1 个）');
    });
  });

  group('GetRate', () {
    test('bytes a second over the last 3 s', () {
      final r = GetRate();
      expect(r.perSecond, isNull);
      r.add(0, _s(0));
      expect(r.perSecond, isNull, reason: 'one sample');
      r.add(_mb, _s(1));
      r.add(2 * _mb, _s(2));
      expect(r.perSecond, _mb);
      r.add(2 * _mb, _s(5.5));
      expect(r.perSecond, 0);
    });

    test('samples older than 3 s do not count', () {
      final r = GetRate()
        ..add(0, _s(0))
        ..add(10 * _mb, _s(1))
        ..add(11 * _mb, _s(2))
        ..add(12 * _mb, _s(5));
      // From 2 s on: the newest sample at or before then is where it is counted from.
      expect(r.perSecond, _mb / 3);
    });

    test('less than 1 s of samples is not enough', () {
      final r = GetRate()
        ..add(0, _s(0))
        ..add(_mb, _s(0.5));
      expect(r.perSecond, isNull);
      r.add(2 * _mb, _s(1));
      expect(r.perSecond, 2 * _mb);
    });
  });
}
