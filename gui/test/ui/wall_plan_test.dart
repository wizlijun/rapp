import 'dart:math' as math;

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/overview.dart' show rowPlan, wallPlan;

/// The width of each column in a row of [n] across [w] with gaps of 12.
double share(double w, int n) => (w - (n - 1) * 12) / n;

void main() {
  group('wallPlan (SF-261212-17, SF-261213-01, SF-261213-06)', () {
    test('fewer open than fit: one row of just those, stretched to the whole width', () {
      // 1000 wide fits 4 at 220. SF-261212-01 put 1, 2 or 3 on that grid of 4 and left 759, 506, 253 empty.
      for (final n in [1, 2, 3, 4]) {
        final p = wallPlan(1000, open: n);
        expect(p.rows, [n]);
        expect(p.deck, 0);
        expect(p.col, closeTo(share(1000, n), 0.001));
        expect(p.col * n + (n - 1) * 12, closeTo(1000, 0.001));
      }
    });

    test('more open than fit: the first row full, the rest in order, every column as wide as the first row\'s', () {
      // SF-261212-17 balanced these (3 + 2, 4 + 3, 3 + 3 + 3, 4 + 4 + 3 + 3); now that a short row keeps the first
      // row's width, the first row is filled first.
      expect(wallPlan(1000, open: 5).rows, [4, 1]);
      expect(wallPlan(1000, open: 7).rows, [4, 3]);
      expect(wallPlan(1000, open: 8).rows, [4, 4]);
      expect(wallPlan(1000, open: 9).rows, [4, 4, 1]);
      expect(wallPlan(1000, open: 14).rows, [4, 4, 4, 2]);
      expect(wallPlan(1000, open: 5).col, closeTo(share(1000, 4), 0.001));
      for (final w in <double>[220, 452, 669, 927, 1170, 1676, 2376]) {
        final fit = math.min(5, ((w + 12) / 232).floor());
        for (var n = 1; n <= 20; n++) {
          final p = wallPlan(w, open: n);
          final rows = p.rows;
          expect(rows.fold<int>(0, (a, b) => a + b), n, reason: '$w/$n');
          expect(rows.first, n < fit ? n : fit, reason: '$w/$n');
          for (var i = 0; i < rows.length - 1; i++) {
            expect(rows[i], rows.first, reason: '$w/$n: only the last row is short');
          }
          expect(rows.last, inInclusiveRange(1, rows.first), reason: '$w/$n');
          expect(rows.first, lessThanOrEqualTo(5), reason: '$w/$n: at most 5 a row');
          // The first row fills the width; every column is that wide, at least 220.
          expect(p.col * rows.first + (rows.first - 1) * 12, closeTo(w, 0.001), reason: '$w/$n');
          expect(p.col, greaterThanOrEqualTo(220 - 0.001), reason: '$w/$n');
        }
      }
    });

    test('at most 5 a row, however wide (SF-261213-06)', () {
      // 1676 fits 7 at 220, 2376 fits 10; SF-261213-01 put 7 open on 1676 as 7 at 229, now 5 + 2 at 326.
      expect(wallPlan(1676, open: 7).rows, [5, 2]);
      expect(wallPlan(1676, open: 7).col, closeTo(share(1676, 5), 0.001));
      expect(wallPlan(2376, open: 11).rows, [5, 5, 1]);
      expect(wallPlan(2376, open: 11).col, closeTo(share(2376, 5), 0.001));
      // 1 to 5 open still fill one row.
      for (final n in [1, 2, 3, 4, 5]) {
        expect(wallPlan(2376, open: n).rows, [n]);
        expect(wallPlan(2376, open: n).col, closeTo(share(2376, n), 0.001));
      }
      // The folded deck is a card, not a column: 5 still stand beside it.
      expect(wallPlan(2376, open: 6, cards: true).rows, [5, 1]);
      // Unbounded: still 5 a row (4 beside an open 本机).
      expect(wallPlan(double.infinity, open: 7).rows, [5, 2]);
      expect(wallPlan(double.infinity, open: 7, localOpen: true).rows, [4, 3]);
    });

    test('the folded deck (one card wide) takes its share first', () {
      // Duo unfolded, landscape: the wall is 951 - 24 = 927; the 本机 card and a gap leave 855, which fits 3.
      final p = wallPlan(927, open: 2, cards: true);
      expect(p.deck, 60);
      expect(p.rows, [2]);
      expect(p.col, closeTo(share(855, 2), 0.001));
      final q = wallPlan(927, open: 4, cards: true);
      expect(q.rows, [3, 1]);
      expect(q.col, closeTo(share(855, 3), 0.001));
      // Portrait: 645 - 72 = 573 fits 2.
      expect(wallPlan(645, open: 3, cards: true).rows, [2, 1]);
      expect(wallPlan(645, open: 3, cards: true).col, closeTo(share(573, 2), 0.001));
    });

    test('an open 本机 is one of the first row and as wide as every column', () {
      final p = wallPlan(1676, open: 3, localOpen: true);
      expect(p.rows, [3]);
      expect(p.deck, closeTo(share(1676, 4), 0.001));
      expect(p.col, p.deck);
      // 7 fit at 1676, but a row holds 5 at most, 本机 one of them: 9 open are 4 + 4 + 1 beside it (SF-261213-06).
      final q = wallPlan(1676, open: 9, localOpen: true);
      expect(q.rows, [4, 4, 1]);
      expect(q.deck, closeTo(share(1676, 5), 0.001));
      expect(wallPlan(1676, open: 5, localOpen: true).rows, [4, 1]);
      expect(q.col, q.deck);
      // Alone, it takes the wall.
      expect(wallPlan(1676, open: 0, localOpen: true).deck, 1676);
    });

    test('narrower than two columns: one a row, still filling the width', () {
      expect(wallPlan(180, open: 2).rows, [1, 1]);
      expect(wallPlan(180, open: 2).col, 180);
      expect(wallPlan(400, open: 1, localOpen: true).rows, [1]);
      expect(wallPlan(400, open: 1, localOpen: true).deck, closeTo(share(400, 2), 0.001));
    });

    test('nothing open: no rows', () {
      expect(wallPlan(1000, open: 0).rows, isEmpty);
      expect(wallPlan(1000, open: 0, cards: true).deck, 60);
    });
  });

  group('rowPlan: the project cells go by the same rows (SF-261213-24)', () {
    test('at most 6 a row at 200, the first row filling the width, the rest as wide', () {
      // 1256 (Mac 1280 less 12 a side) fits 5 at 200: 8 cells are 5 + 3, each (1256 - 48) / 5 wide.
      final p = rowPlan(1256, 8, min: 200, most: 6);
      expect(p.rows, [5, 3]);
      expect(p.col, closeTo(share(1256, 5), 0.001));
      // 2536 fits 12 at 200 but a row holds 6.
      expect(rowPlan(2536, 14, min: 200, most: 6).rows, [6, 6, 2]);
      // Fewer than fit: one row, stretched.
      expect(rowPlan(1256, 2, min: 200, most: 6).rows, [2]);
      expect(rowPlan(1256, 2, min: 200, most: 6).col, closeTo(share(1256, 2), 0.001));
      // Phone: 366 fits 1; it takes the whole width.
      expect(rowPlan(366, 3, min: 200, most: 6).rows, [1, 1, 1]);
      expect(rowPlan(366, 3, min: 200, most: 6).col, 366);
      expect(rowPlan(366, 0, min: 200, most: 6).rows, isEmpty);
    });

    test('the wall is rowPlan with its least width and 5 a row', () {
      for (final w in <double>[220, 669, 927, 1194, 1676, 2376]) {
        for (var n = 0; n <= 12; n++) {
          final p = wallPlan(w, open: n);
          final q = rowPlan(w, n, min: 220, most: 5);
          expect(p.rows, q.rows, reason: '$w/$n');
          expect(p.col, q.col, reason: '$w/$n');
        }
      }
    });
  });
}
