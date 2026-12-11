import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/overview.dart' show wallColumnWidth;

void main() {
  test('220 is the least; a full row fills the width exactly, gaps unchanged', () {
    for (final w in <double>[220, 300, 452, 463, 700, 1000, 1170, 1194, 1366, 1600, 2048, 2560, 3840]) {
      final c = wallColumnWidth(w);
      expect(c, greaterThanOrEqualTo(220), reason: '$w');
      final n = ((w + 12) / 232).floor();
      // n columns and n-1 gaps of 12 take the whole width; one more would not fit at 220.
      expect(n * c + (n - 1) * 12, closeTo(w, 0.001), reason: '$w');
      expect((n + 1) * 220 + n * 12, greaterThan(w), reason: '$w');
    }
  });
  test('narrower than the least width: it stays at the least width', () {
    expect(wallColumnWidth(180), 220);
    expect(wallColumnWidth(0), 220);
    expect(wallColumnWidth(double.infinity), 220);
  });
  test('exactly n columns of 220 need no stretching', () {
    expect(wallColumnWidth(3 * 220 + 2 * 12), closeTo(220, 0.001));
  });
}
