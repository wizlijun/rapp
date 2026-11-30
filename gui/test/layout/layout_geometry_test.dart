import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/layout/layout_geometry.dart';
import 'package:rapp/layout/layout_model.dart';

void main() {
  test('quad 1000x800 gives four 498x398 rects', () {
    final l = Layout.preset(LayoutPreset.quad, id: 'x', now: 1);
    final r = cellRects(l.root, const Size(1000, 800));
    expect(r.length, 4);
    expect(r[1], const Rect.fromLTWH(0, 0, 498, 398));
    expect(r[2], const Rect.fromLTWH(502, 0, 498, 398));
    expect(r[3], const Rect.fromLTWH(0, 402, 498, 398));
    expect(r[4], const Rect.fromLTWH(502, 402, 498, 398));
  });

  test('ratio 0.3 left-right puts the divider at 300', () {
    const root = Split(SplitDir.row, 0.3, Cell(1), Cell(2));
    final d = dividers(root, const Size(1000, 800));
    expect(d.length, 1);
    expect(d.single.path, <int>[]);
    expect(d.single.dir, SplitDir.row);
    expect(d.single.span.center.dx, 300);
    expect(d.single.hit.center.dx, 300);
    expect(d.single.hit.width, 8);
    expect(d.single.hit.height, 800);
    final r = cellRects(root, const Size(1000, 800));
    expect(r[1]!.right, 298);
    expect(r[2]!.left, 302);
  });

  test('nested split path is [1,0]', () {
    final l = Layout.preset(LayoutPreset.quad, id: 'x', now: 1);
    final d = dividers(l.root, const Size(1000, 800));
    expect(d.length, 3);
    expect([for (final x in d) x.path.join(',')], ['', '0', '1']);
    final nested = dividers(
        const Split(SplitDir.row, 0.5, Cell(1), Split(SplitDir.column, 0.5, Cell(2), Split(SplitDir.row, 0.5, Cell(3), Cell(4)))),
        const Size(1000, 800));
    expect(nested.map((x) => x.path.join(',')), contains('1'));
    expect(nested.map((x) => x.path.join(',')), contains('1,1'));
    final l3 = Layout.preset(LayoutPreset.leftOneRightTwo, id: 'y', now: 1);
    final d3 = dividers(l3.root, const Size(1000, 800));
    final inner = d3.firstWhere((x) => x.path.length == 1);
    expect(inner.path, [1]);
    expect(inner.dir, SplitDir.column);
    expect(inner.span.left, greaterThan(500));
    // path [1,0]: b then a
    final deep = dividers(
        const Split(SplitDir.row, 0.5, Cell(1), Split(SplitDir.column, 0.5, Split(SplitDir.row, 0.5, Cell(2), Cell(3)), Cell(4))),
        const Size(1000, 800));
    expect(deep.any((x) => x.path.length == 2 && x.path[0] == 1 && x.path[1] == 0), isTrue);
  });

  test('narrowStage 599x900 true, 600x480 false', () {
    expect(narrowStage(const Size(599, 900)), isTrue);
    expect(narrowStage(const Size(600, 480)), isFalse);
    expect(narrowStage(const Size(900, 479)), isTrue);
  });
}
