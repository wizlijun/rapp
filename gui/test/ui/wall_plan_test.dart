import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/overview.dart' show wallPlan;

/// The width of each column in a row of [n] across [w] with gaps of 12.
double share(double w, int n) => (w - (n - 1) * 12) / n;

void main() {
  group('wallPlan (SF-261212-17)', () {
    test('fewer open than fit: one row of just those, stretched to the whole width', () {
      // 1000 wide fits 4 at 220. SF-261212-01 put 1, 2 or 3 on that grid of 4 and left 759, 506, 253 empty.
      for (final n in [1, 2, 3, 4]) {
        final p = wallPlan(1000, open: n);
        expect(p.rows, [n]);
        expect(p.deck, 0);
        expect(share(1000, n) * n + (n - 1) * 12, closeTo(1000, 0.001));
      }
    });

    test('more open than fit: balanced rows, the longer first, none past fit', () {
      expect(wallPlan(1000, open: 5).rows, [3, 2]);
      expect(wallPlan(1000, open: 7).rows, [4, 3]);
      expect(wallPlan(1000, open: 8).rows, [4, 4]);
      expect(wallPlan(1000, open: 9).rows, [3, 3, 3]);
      expect(wallPlan(1000, open: 14).rows, [4, 4, 3, 3]);
      for (final w in <double>[220, 452, 669, 927, 1170, 1676, 2376]) {
        final fit = ((w + 12) / 232).floor();
        for (var n = 1; n <= 20; n++) {
          final rows = wallPlan(w, open: n).rows;
          expect(rows.fold<int>(0, (a, b) => a + b), n, reason: '$w/$n');
          expect(rows.every((r) => r <= fit && r >= 1), isTrue, reason: '$w/$n');
          expect(rows.reduce((a, b) => a > b ? a : b) - rows.reduce((a, b) => a < b ? a : b), lessThanOrEqualTo(1));
          // Every row is at least 220 a column: the fewest in a row is the most-in-a-row minus one at worst.
          expect(share(w, rows.first), greaterThanOrEqualTo(220 - 0.001), reason: '$w/$n');
        }
      }
    });

    test('the folded deck (one card wide) takes its share first', () {
      // Duo unfolded, landscape: the wall is 951 - 24 = 927; the 本机 card and a gap leave 855, which fits 3.
      final p = wallPlan(927, open: 2, cards: true);
      expect(p.deck, 60);
      expect(p.rows, [2]);
      expect(wallPlan(927, open: 4, cards: true).rows, [2, 2]);
      // Portrait: 645 - 72 = 573 fits 2.
      expect(wallPlan(645, open: 3, cards: true).rows, [2, 1]);
    });

    test('an open 本机 is one of the first row and as wide as its columns', () {
      final p = wallPlan(1676, open: 3, localOpen: true);
      expect(p.rows, [3]);
      expect(p.deck, closeTo(share(1676, 4), 0.001));
      // 7 fit at 1676: 本机 and 6 more; 9 open are 5 + 4 beside it.
      final q = wallPlan(1676, open: 9, localOpen: true);
      expect(q.rows, [5, 4]);
      expect(q.deck, closeTo(share(1676, 6), 0.001));
      // Alone, it takes the wall.
      expect(wallPlan(1676, open: 0, localOpen: true).deck, 1676);
    });

    test('narrower than two columns: one a row, still filling the width', () {
      expect(wallPlan(180, open: 2).rows, [1, 1]);
      expect(wallPlan(400, open: 1, localOpen: true).rows, [1]);
      expect(wallPlan(400, open: 1, localOpen: true).deck, closeTo(share(400, 2), 0.001));
    });

    test('nothing open: no rows', () {
      expect(wallPlan(1000, open: 0).rows, isEmpty);
      expect(wallPlan(1000, open: 0, cards: true).deck, 60);
    });
  });
}
