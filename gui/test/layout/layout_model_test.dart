import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/layout/layout_model.dart';

CellRef r(String d, String b) => CellRef(d, b, '$b-name');

List<int> nums(Layout l) => cellsOf(l.root).map((c) => c.n).toList();

void main() {
  test('quad preset numbers cells 1..4 left-to-right, top-to-bottom', () {
    final l = Layout.preset(LayoutPreset.quad, id: 'abcd1234', now: 5);
    final root = l.root as Split;
    expect(root.dir, SplitDir.column);
    final top = root.a as Split, bottom = root.b as Split;
    expect(top.dir, SplitDir.row);
    expect([(top.a as Cell).n, (top.b as Cell).n, (bottom.a as Cell).n, (bottom.b as Cell).n], [1, 2, 3, 4]);
    expect(l.shapeAt, 5);
    expect(l.labelAt, 5);
    expect(l.title, '');
  });

  test('presets have the expected cell counts', () {
    int n(LayoutPreset p) => nums(Layout.preset(p, id: 'x', now: 1)).length;
    expect([for (final p in LayoutPreset.values) n(p)], [1, 2, 2, 4, 3]);
  });

  test('split takes the lowest free number', () {
    var l = Layout.preset(LayoutPreset.quad, id: 'x', now: 1);
    l = l.merge(2, 2); // 1 and 2 merge -> keeps 1
    expect(nums(l), [1, 3, 4]);
    l = l.split(1, SplitDir.row, 3);
    expect(nums(l), [1, 2, 3, 4]);
    final s = cellOf(l, 2)!;
    expect(s.ref, isNull);
  });

  test('split past 4 cells is a no-op', () {
    final l = Layout.preset(LayoutPreset.quad, id: 'x', now: 1);
    final l2 = l.split(1, SplitDir.row, 9);
    expect(identical(l, l2) || l2.toJson().toString() == l.toJson().toString(), isTrue);
    expect(l2.shapeAt, 1);
  });

  test('merge keeps the lower number and never renumbers the rest', () {
    var l = Layout.preset(LayoutPreset.quad, id: 'x', now: 1);
    l = l.merge(4, 2); // 3 and 4 merge -> 3
    expect(nums(l), [1, 2, 3]);
    l = Layout.preset(LayoutPreset.quad, id: 'x', now: 1).merge(1, 2); // 1+2 -> 1
    expect(nums(l), [1, 3, 4]);
    expect(l.shapeAt, 2);
  });

  test('merge keeps the ref of the lower-numbered cell', () {
    var l = Layout.preset(LayoutPreset.leftRight, id: 'x', now: 1).place(1, r('a', 'b1'), 2).place(2, r('a', 'b2'), 3);
    l = l.merge(2, 4);
    expect(cellOf(l, 1)!.ref!.bundle, 'b1');
  });

  test('setRatio clamps to 0.1..0.9', () {
    final l = Layout.preset(LayoutPreset.leftRight, id: 'x', now: 1);
    expect((l.setRatio([], 0.01, 2).root as Split).ratio, 0.1);
    expect((l.setRatio([], 0.99, 2).root as Split).ratio, 0.9);
    expect((l.setRatio([], 0.3, 2).root as Split).ratio, 0.3);
    expect(l.setRatio([], 0.3, 2).shapeAt, 2);
    expect((l.root as Split).ratio, 0.5, reason: 'original untouched');
  });

  test('setRatio ignores a ratio that is not a number', () {
    final l = Layout.preset(LayoutPreset.leftRight, id: 'x', now: 1);
    for (final r in [double.nan, double.infinity, double.negativeInfinity]) {
      final m = l.setRatio([], r, 2);
      expect(identical(m, l), isTrue, reason: '$r');
      expect((m.root as Split).ratio, 0.5);
    }
  });

  test('place moves a ref already in another cell', () {
    var l = Layout.preset(LayoutPreset.leftRight, id: 'x', now: 1);
    final ref = r('mac', 'term:1');
    l = l.place(1, ref, 2);
    l = l.place(2, ref, 3);
    expect(cellOf(l, 1)!.ref, isNull);
    expect(cellOf(l, 2)!.ref!.key, 'mac/term:1');
    expect(cellOfKey(l, 'mac/term:1'), 2);
    expect(cellOfKey(l, 'nope'), isNull);
  });

  test("place bumps only that cell's at; split bumps shapeAt", () {
    var l = Layout.preset(LayoutPreset.leftRight, id: 'x', now: 1);
    l = l.place(2, r('a', 'b'), 7);
    expect(cellOf(l, 2)!.at, 7);
    expect(cellOf(l, 1)!.at, 1);
    expect(l.shapeAt, 1);
    l = l.split(1, SplitDir.column, 9);
    expect(l.shapeAt, 9);
    expect(cellOf(l, 2)!.at, 7);
    expect(l.labelAt, 1);
  });

  test('unknown keys survive fromJson→toJson', () {
    final src = {
      'id': 'x',
      'title': 't',
      'note': 'n',
      'projects': ['p1'],
      'shape_at': 3,
      'label_at': 4,
      'future': [1],
      'root': {
        'type': 'split',
        'dir': 'row',
        'ratio': 0.4,
        'a': {'type': 'cell', 'n': 1, 'at': 2, 'ref': {'device': 'a', 'bundle': 'b', 'name': 'c'}, 'future': [1]},
        'b': {'type': 'cell', 'n': 2, 'at': 2, 'future': [1]},
      },
    };
    final l = Layout.fromJson(src)!;
    expect(l.extra['future'], [1]);
    expect(l.toJson(), src);
    expect(Layout.fromJson(l.toJson())!.toJson(), src);
  });

  test('fromJson of garbage is null', () {
    expect(Layout.fromJson(null), isNull);
    expect(Layout.fromJson([]), isNull);
    expect(Layout.fromJson({'root': 5}), isNull);
    expect(Layout.fromJson({'id': 'x', 'root': {'type': 'cell', 'n': 9}}), isNull);
  });

  test('autoName same dir all terms', () {
    var l = Layout.preset(LayoutPreset.leftRight, id: 'x', now: 1)
        .place(1, r('a', 'term:1'), 2)
        .place(2, r('a', 'term:2'), 2);
    expect(autoName(l, dirOf: (_) => 'rapp', index: 0), 'rapp · 2 个终端');
    l = l.place(2, r('a', 'app.x'), 3);
    expect(autoName(l, dirOf: (_) => 'rapp', index: 0), 'rapp · 2 个会话');
  });

  test('autoName mixed', () {
    final l = Layout.preset(LayoutPreset.leftRight, id: 'x', now: 1)
        .place(1, r('a', 'term:1'), 2)
        .place(2, r('a', 'term:2'), 2);
    expect(autoName(l, dirOf: (c) => c.bundle, index: 2), '布局 3');
  });
}
