import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/roundtable/rt_spots.dart';

Map<String, Object?> seat(String d, num x, num y, {String side = 'left', int ring = 0}) => {
      'id': 'rt/k/seat:$d', 'type': 'text', 'x': x, 'y': y, 'width': 220, 'height': 216,
      'rapp': {'v': 1, 'role': 'card', 'key': 'seat:$d', 'data': {'ring': {'side': side, 'ring': ring}}},
    };

Map<String, Object?> table(List<Map<String, Object?>> seats) => {
      'nodes': [
        {'id': 'rt', 'type': 'group', 'x': 0, 'y': 0, 'width': 1480, 'height': 1140, 'rapp': {'v': 1, 'role': 'frame', 'template': 'roundtable'}},
        {'id': 'rt/k/me', 'type': 'text', 'x': 630, 'y': 884, 'width': 220, 'height': 216, 'rapp': {'v': 1, 'role': 'card', 'key': 'me'}},
        {'id': 'rt/k/summary', 'type': 'text', 'x': 540, 'y': 534, 'width': 400, 'height': 60, 'rapp': {'v': 1, 'role': 'card', 'key': 'summary'}},
        ...seats,
      ],
    };

Map node(Map<String, Object?> s, String d) => (s['nodes'] as List).cast<Map>().firstWhere((n) => n['id'] == 'rt/k/seat:$d');

bool overlaps(Map a, Map b) =>
    (a['x'] as num) < (b['x'] as num) + (b['width'] as num) &&
    (b['x'] as num) < (a['x'] as num) + (a['width'] as num) &&
    (a['y'] as num) < (b['y'] as num) + (b['height'] as num) &&
    (b['y'] as num) < (a['y'] as num) + (a['height'] as num);

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('rt_spots'));
  tearDown(() => tmp.deleteSync(recursive: true));

  test('the document: put, kept in its file, read again; 排整齐 takes all away; 撤销 brings them back', () {
    var now = 1000;
    var changes = 0;
    final d = RtSpotsDoc(deviceDir: () => tmp.path, clock: () => DateTime.fromMillisecondsSinceEpoch(now))..onChange = () => changes++;
    expect(d.spots, isEmpty);
    d.put('a', (x: 100, y: 200));
    d.put('a', (x: 100, y: 200));
    expect(changes, 1, reason: 'the same spot again is no change');
    expect(RtSpotsDoc(deviceDir: () => tmp.path).spots, {'a': (x: 100, y: 200)});
    now = 2000;
    d.clear();
    expect(d.spots, isEmpty);
    expect((d.data as Map)['cleared'], 2000);
    d.restore({'a': (x: 100, y: 200), 'b': (x: 5, y: 6)});
    expect(RtSpotsDoc(deviceDir: () => tmp.path).spots, {'a': (x: 100, y: 200), 'b': (x: 5, y: 6)});
    // Bad files are as none.
    File('${tmp.path}/$rtSpotsFile').writeAsStringSync(jsonEncode({'at': 1, 'doc': {'spots': {'a': {'x': 'no'}}}}));
    expect(RtSpotsDoc(deviceDir: () => tmp.path).spots, isEmpty);
  });

  test('two copies: seat by seat the later; a later 排整齐 takes away what was put before it', () {
    final mine = {'spots': {'a': {'x': 1, 'y': 1, 'set': 10}, 'b': {'x': 2, 'y': 2, 'set': 30}}, 'cleared': 0};
    final theirs = {'spots': {'a': {'x': 9, 'y': 9, 'set': 20}, 'c': {'x': 3, 'y': 3, 'set': 5}}, 'cleared': 25};
    expect(rtMergeSpots(mine, theirs), {
      'spots': {'b': {'x': 2, 'y': 2, 'set': 30}},
      'cleared': 25,
    });
    expect(rtMergeSpots(mine, {'spots': {'a': {'x': 9, 'y': 9, 'set': 20}}}), {
      'spots': {'a': {'x': 9, 'y': 9, 'set': 20}, 'b': {'x': 2, 'y': 2, 'set': 30}},
      'cleared': 0,
    });
  });

  test('placed: the seat moved there, its side the side of the table it is on now; the others as derived', () {
    final s = table([seat('a', 100, 400), seat('b', 1160, 400, side: 'right')]);
    final p = rtPlaced(s, {'a': (x: 1000, y: 100)});
    expect([node(p, 'a')['x'], node(p, 'a')['y']], [1000, 100]);
    expect(((node(p, 'a')['rapp'] as Map)['data'] as Map)['ring'], {'side': 'right', 'ring': 0});
    expect(node(p, 'b'), node(s, 'b'));
    expect(node(s, 'a')['x'], 100, reason: 'the scene given is not changed');
    expect(identical(rtPlaced(s, const {}), s), isTrue);
  });

  test('let go outside the table or on someone: the nearest free spot, inside, with room round it', () {
    final s = table([seat('a', 100, 400), seat('b', 1160, 400, side: 'right')]);
    // Free: where it was let go.
    expect(rtFreeSpot(s, 'seat:a', 300, 100), (x: 300, y: 100));
    // Off the table: inside it.
    expect(rtFreeSpot(s, 'seat:a', -300, -50), (x: 0, y: 0));
    expect(rtFreeSpot(s, 'seat:a', 1400, 1100), isNot((x: 1400, y: 1100)));
    // On b: off it, near.
    for (final (x, y) in [(1150, 410), (1160, 400), (600, 870), (560, 520)]) {
      final at = rtFreeSpot(s, 'seat:a', x, y);
      final put = rtPlaced(s, {'a': at});
      final a = node(put, 'a');
      for (final other in (put['nodes'] as List).cast<Map>().where((n) => n['id'] != 'rt' && n['id'] != 'rt/k/seat:a')) {
        expect(overlaps({...a, 'x': (a['x'] as num) - rtSpotGap + 1, 'width': (a['width'] as num) + 2 * rtSpotGap - 2}, other), isFalse,
            reason: '($x, $y) → $at is on ${other['id']}');
      }
      expect(at.x >= 0 && at.x + 220 <= 1480 && at.y >= 0 && at.y + 216 <= 1140, isTrue);
      expect((at.x - x).abs() + (at.y - y).abs(), lessThan(700), reason: 'near where it was let go');
    }
  });

  test('排整齐: each to the place in the ring nearest where it is; the seat order as that says', () {
    final s = table([seat('a', 100, 400), seat('b', 1160, 400, side: 'right'), seat('c', 200, 100)]);
    // As derived: nothing moves.
    expect(rtTidyOrder(s, ['a', 'b', 'c'], const {}), ['a', 'b', 'c']);
    // a dragged over to b's place, b over to a's: they swap.
    expect(rtTidyOrder(s, ['a', 'b', 'c'], {'a': (x: 1150, y: 420), 'b': (x: 110, y: 390)}), ['b', 'a', 'c']);
    // c dragged next to a's place, a to c's: the nearest pairs first.
    expect(rtTidyOrder(s, ['a', 'b', 'c'], {'c': (x: 120, y: 380), 'a': (x: 210, y: 110)}), ['c', 'b', 'a']);
  });

  test('from behind into a full first ring: swaps with the one there nearest where it was let go', () {
    final s = table([
      seat('a', 300, 400),
      seat('b', 960, 400, side: 'right'),
      seat('z', 40, 40, ring: 1),
    ]);
    // Let go by b (nearer the first ring's places than z's own): b.
    expect(rtSwapInto(s, const {}, 'z', 900, 380), 'b');
    expect(rtSwapInto(s, const {}, 'z', 330, 420), 'a');
    // By its own place behind: no swap.
    expect(rtSwapInto(s, const {}, 'z', 60, 50), isNull);
    // One of the first ring dragged within it: no swap (only from behind).
    expect(rtSwapInto(s, const {}, 'a', 900, 380), isNull);
    // Where they sit now counts: a was put over by b's place.
    expect(rtSwapInto(s, {'a': (x: 1000, y: 420)}, 'z', 1000, 420), 'a');
  });
}
