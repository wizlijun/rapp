import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/layout_store.dart';

CellRef r(String d, String b) => CellRef(d, b, '$b-name');

Layout lay(String id, int now) => Layout.preset(LayoutPreset.leftRight, id: id, now: now);

PanesDoc doc(List<Layout> ls, {Map<String, int> gone = const {}, List<String>? order}) =>
    PanesDoc(layouts: ls, order: order ?? [for (final l in ls) l.id], gone: {...gone});

Cell cell(Layout l, int n) => cellOf(l, n)!;

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('panes'));
  tearDown(() => tmp.deleteSync(recursive: true));

  test('missing file loads empty', () {
    final d = PanesDoc.load(tmp.path);
    expect(d.layouts, isEmpty);
    expect(d.order, isEmpty);
    expect(d.gone, isEmpty);
    expect(PanesDoc.load(null).layouts, isEmpty);
  });

  test('corrupt file loads empty', () {
    File('${tmp.path}/panes.json').writeAsStringSync('{not json');
    expect(PanesDoc.load(tmp.path).layouts, isEmpty);
    File('${tmp.path}/panes.json').writeAsStringSync('[1,2]');
    expect(PanesDoc.load(tmp.path).layouts, isEmpty);
  });

  test('a corrupt file is kept as panes.json.bad before anything is saved over it', () async {
    File('${tmp.path}/panes.json').writeAsStringSync('{not json');
    final d = PanesDoc.load(tmp.path);
    expect(File('${tmp.path}/panes.json.bad').readAsStringSync(), '{not json');
    await d.save(tmp.path);
    expect(File('${tmp.path}/panes.json.bad').readAsStringSync(), '{not json');
    // Not a map either.
    File('${tmp.path}/panes.json').writeAsStringSync('[1,2]');
    PanesDoc.load(tmp.path);
    expect(File('${tmp.path}/panes.json.bad').readAsStringSync(), '[1,2]');
    // A good file and a missing one are left alone.
    File('${tmp.path}/panes.json.bad').deleteSync();
    await doc([lay('aaaa', 1)]).save(tmp.path);
    PanesDoc.load(tmp.path);
    expect(File('${tmp.path}/panes.json.bad').existsSync(), isFalse);
    File('${tmp.path}/panes.json').deleteSync();
    PanesDoc.load(tmp.path);
    expect(File('${tmp.path}/panes.json.bad').existsSync(), isFalse);
  });

  test('save then load round-trips', () async {
    final l = lay('aaaa', 3).place(1, r('d', 'b'), 4);
    await doc([l], gone: {'zzzz': 9}).save(tmp.path);
    final back = PanesDoc.load(tmp.path);
    expect(back.layouts.single.id, 'aaaa');
    expect(cell(back.layouts.single, 1).ref!.key, 'd/b');
    expect(back.order, ['aaaa']);
    expect(back.gone, {'zzzz': 9});
    expect(File('${tmp.path}/panes.json.tmp').existsSync(), isFalse);
  });

  test('one bad layout is skipped', () {
    final j = {
      'version': 1,
      'layouts': [
        lay('aaaa', 1).toJson(),
        {...lay('bbbb', 1).toJson(), 'root': {'type': 'oops'}},
        lay('cccc', 1).toJson(),
      ],
      'order': ['aaaa', 'bbbb', 'cccc'],
    };
    File('${tmp.path}/panes.json').writeAsStringSync(jsonEncode(j));
    final d = PanesDoc.load(tmp.path);
    expect(d.layouts.map((l) => l.id), ['aaaa', 'cccc']);
  });

  test('unknown keys round-trip', () async {
    final lj = lay('aaaa', 1).toJson();
    lj['future_l'] = 7;
    ((lj['root'] as Map)['a'] as Map)['future_c'] = 'x';
    File('${tmp.path}/panes.json').writeAsStringSync(jsonEncode({
      'version': 1,
      'layouts': [lj],
      'order': ['aaaa'],
      'future_top': {'k': 1},
    }));
    final d = PanesDoc.load(tmp.path);
    await d.save(tmp.path);
    final j = jsonDecode(File('${tmp.path}/panes.json').readAsStringSync()) as Map;
    expect(j['future_top'], {'k': 1});
    final l = (j['layouts'] as List).single as Map;
    expect(l['future_l'], 7);
    expect((l['root']['a'] as Map)['future_c'], 'x');
  });

  test('merge takes each cell from the later side', () {
    final base = lay('aaaa', 1);
    final mine = doc([base.place(1, r('d', 'one'), 10)]);
    final theirs = doc([base.place(2, r('d', 'two'), 20)]);
    final m = mergePanes(mine, theirs).layouts.single;
    expect(cell(m, 1).ref!.key, 'd/one');
    expect(cell(m, 2).ref!.key, 'd/two');
    expect(cell(m, 1).at, 10);
    expect(cell(m, 2).at, 20);
  });

  test('merge shape by shapeAt, label by labelAt', () {
    final base = lay('aaaa', 1);
    final mineL = base.split(2, SplitDir.column, 50); // shape newer here, 3 cells
    final t0 = base;
    final theirL = Layout(
        id: 'aaaa', title: 'T', note: 'N', root: t0.root, shapeAt: 5, labelAt: 40, extra: const {});
    final m = mergePanes(doc([mineL]), doc([theirL])).layouts.single;
    expect(cellsOf(m.root).length, 3);
    expect(m.shapeAt, 50);
    expect(m.title, 'T');
    expect(m.note, 'N');
    expect(m.labelAt, 40);
    // symmetric
    final m2 = mergePanes(doc([theirL]), doc([mineL])).layouts.single;
    expect(cellsOf(m2.root).length, 3);
    expect(m2.title, 'T');
  });

  test('delete wins over older edits, loses to newer ones', () {
    final a = lay('aaaa', 10), b = lay('bbbb', 10);
    final mine = doc([a, b], gone: {'aaaa': 20, 'bbbb': 5});
    final m = mergePanes(mine, doc([]));
    expect(m.layouts.map((l) => l.id), ['bbbb']);
    expect(m.gone, {'aaaa': 20, 'bbbb': 5});
    // a newer cell edit on the other side revives
    final edited = a.place(1, r('d', 'x'), 30);
    final m2 = mergePanes(doc([], gone: {'aaaa': 20}), doc([edited]));
    expect(m2.layouts.map((l) => l.id), ['aaaa']);
    // later delete time wins in the union
    final m3 = mergePanes(doc([], gone: {'q': 3}), doc([], gone: {'q': 8}));
    expect(m3.gone['q'], 8);
  });

  test('order: mine first, missing appended in theirs order; extra from mine', () {
    final a = lay('aaaa', 1), b = lay('bbbb', 1), c = lay('cccc', 1);
    final mine = doc([b, a])..extra['k'] = 'mine';
    final theirs = doc([c, a, b])..extra['k'] = 'theirs';
    final m = mergePanes(mine, theirs);
    expect(m.order, ['bbbb', 'aaaa', 'cccc']);
    expect(m.layouts.map((l) => l.id), ['bbbb', 'aaaa', 'cccc']);
    expect(m.extra['k'], 'mine');
  });

  test('merge never leaves one ref in two cells', () {
    final base = lay('aaaa', 1);
    final mine = base.place(2, r('d', 'X'), 40);
    final theirs = base.place(1, r('d', 'X'), 30);
    for (final m in [mergePanes(doc([mine]), doc([theirs])), mergePanes(doc([theirs]), doc([mine]))]) {
      final l = m.layouts.single;
      final back = Layout.fromJson(jsonDecode(jsonEncode(l.toJson())));
      expect(back, isNotNull);
      expect(cellsOf(back!.root).where((c) => c.ref?.key == 'd/X').map((c) => c.n), [2]);
      expect(cell(l, 1).ref, isNull);
      expect(cell(l, 1).at, 40);
    }
  });

  test('merge cell only on one side', () {
    final base = lay('aaaa', 1);
    final three = base.split(2, SplitDir.column, 50).place(3, r('d', 'new'), 60);
    final old = base.place(3 - 1, r('d', 'two'), 70); // cell 2 newer on the loser side
    // winner (three, shapeAt 50) has cell 3 the other lacks: kept as is
    final m = mergePanes(doc([three]), doc([old])).layouts.single;
    expect(cellsOf(m.root).map((c) => c.n), [1, 2, 3]);
    expect(cell(m, 3).ref!.key, 'd/new');
    expect(cell(m, 2).ref!.key, 'd/two');
    // loser has a cell the winner's shape lacks: ignored
    final loserWide = three.place(3, r('d', 'ghost'), 99);
    final winner = Layout(id: 'aaaa', root: base.root, shapeAt: 60);
    final m2 = mergePanes(doc([winner]), doc([loserWide])).layouts.single;
    expect(cellsOf(m2.root).map((c) => c.n), [1, 2]);
  });

  test('delete vs edit by shapeAt alone and by labelAt alone', () {
    final base = lay('aaaa', 10);
    final shaped = base.split(2, SplitDir.column, 30); // shapeAt 30, cell at 30 too
    final shapeOnly = Layout(id: 'aaaa', root: base.root, shapeAt: 30, labelAt: 10);
    final labelOnly = Layout(id: 'aaaa', root: base.root, shapeAt: 10, labelAt: 30);
    expect(shaped.shapeAt, 30);
    for (final l in [shapeOnly, labelOnly]) {
      expect(mergePanes(doc([l]), doc([], gone: {'aaaa': 20})).layouts, hasLength(1));
      expect(mergePanes(doc([l]), doc([], gone: {'aaaa': 30})).layouts, isEmpty);
    }
  });

  test('view remembers focus per layout', () async {
    expect(LayoutView.load(tmp.path).focus, 1);
    final v = LayoutView.load(tmp.path)
      ..loaded = 'aaaa'
      ..focus = 3
      ..zoom = true
      ..focusOf['aaaa'] = 3
      ..focusOf['bbbb'] = 2;
    await v.save(tmp.path);
    final back = LayoutView.load(tmp.path);
    expect(back.loaded, 'aaaa');
    expect(back.focus, 3);
    expect(back.zoom, isTrue);
    expect(back.focusOf, {'aaaa': 3, 'bbbb': 2});
    File('${tmp.path}/layout-view.json').writeAsStringSync('garbage');
    expect(LayoutView.load(tmp.path).loaded, isNull);
  });
}
