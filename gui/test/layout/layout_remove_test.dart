// 「删掉这一格」 (layout spec §6.8): the model, and MainState's focus, 撤销 and what it leaves open.
import 'dart:io';

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/layout_store.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

CellRef r(String b) => CellRef('111', b, b);

List<int> nums(Layout l) => cellsOf(l.root).map((c) => c.n).toList();

void main() {
  group('Layout.remove', () {
    test('左一右二: removing 1 leaves 2 over 3 with their ratio', () {
      var l = Layout.preset(LayoutPreset.leftOneRightTwo, id: 'x', now: 1)
          .place(1, r('a'), 1)
          .place(2, r('b'), 1)
          .place(3, r('c'), 1)
          .setRatio(const [1], .3, 2);
      l = l.remove(1, 7);
      expect(nums(l), [2, 3]);
      final root = l.root as Split;
      expect(root.dir, SplitDir.column);
      expect(root.ratio, .3);
      expect(((root.a as Cell).n, (root.b as Cell).n), (2, 3));
      expect(cellOf(l, 2)!.ref!.bundle, 'b');
      expect(cellOf(l, 3)!.ref!.bundle, 'c');
      expect(l.shapeAt, 7);
    });

    test('two cells: either one goes, the other keeps its number and session', () {
      final l = Layout.preset(LayoutPreset.leftRight, id: 'x', now: 1).place(1, r('a'), 1).place(2, r('b'), 1);
      final no1 = l.remove(1, 2);
      expect(no1.root, isA<Cell>());
      expect(((no1.root as Cell).n, (no1.root as Cell).ref!.bundle), (2, 'b'));
      final no2 = l.remove(2, 2);
      expect(((no2.root as Cell).n, (no2.root as Cell).ref!.bundle), (1, 'a'));
    });

    test('four cells: one goes, its neighbour takes the room, no number changes', () {
      final quad = Layout.preset(LayoutPreset.quad, id: 'x', now: 1).setRatio(const [], .7, 1);
      final l = quad.remove(2, 3);
      expect(nums(l), [1, 3, 4]);
      final root = l.root as Split;
      expect(root.ratio, .7);
      expect((root.a as Cell).n, 1);
      expect(root.b, isA<Split>());
      // Then the split beside 1 takes all the room when 1 goes.
      final m = l.remove(1, 4);
      expect(nums(m), [3, 4]);
      expect((m.root as Split).dir, SplitDir.row);
      // And the free number is the one split takes next.
      expect(nums(l.split(4, SplitDir.row, 5)), [1, 2, 3, 4]);
    });

    test('the only cell, or a cell not there: unchanged', () {
      final one = Layout.preset(LayoutPreset.one, id: 'x', now: 1);
      expect(identical(one.remove(1, 9), one), isTrue);
      final two = Layout.preset(LayoutPreset.leftRight, id: 'x', now: 1);
      expect(identical(two.remove(3, 9), two), isTrue);
      expect(two.remove(3, 9).shapeAt, 1);
    });
  });

  group('MainState.removeCell', () {
    late FakeTransport t;
    late HubClient hub;
    late Directory tmp;
    late DataDir data;

    setUp(() {
      tmp = Directory.systemTemp.createTempSync('layout_remove_test');
      data = DataDir(tmp.path);
      Directory(data.localDir).createSync(recursive: true);
      File('${data.localDir}/service.json').writeAsStringSync('{"id":"dev1"}');
    });
    tearDown(() {
      if (tmp.existsSync()) tmp.deleteSync(recursive: true);
    });

    /// Inside fakeAsync: 111/a..c open, in a 左一右二 layout (cell k holds the k-th), focus on [focus].
    MainState three(FakeAsync a, {int focus = 1}) {
      t = FakeTransport();
      hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini'},
        ],
      });
      a.flushMicrotasks();
      final st = MainState(hub: hub, data: data, prefs: UiPrefs());
      for (final (i, b) in ['a', 'b', 'c'].indexed) {
        t.emit({'event': 'opened', 'sid': i + 1, 'id': '111', 'app': b, 'path': 'lan'});
      }
      a.flushMicrotasks();
      st.select('111/a');
      st.newLayout(LayoutPreset.leftOneRightTwo);
      st.placeInCell(2, '111/b');
      st.placeInCell(3, '111/c');
      st.focusCellN(focus);
      a.flushMicrotasks();
      return st;
    }

    String? refOf(MainState st, int n) => cellOf(st.loadedLayout!, n)?.ref?.key;

    test('the focus cell goes: focus to the lowest cell of what took the room; no session ends', () {
      fakeAsync((a) {
        final st = three(a);
        t.sent.clear();
        st.removeCell(1);
        expect(nums(st.loadedLayout!), [2, 3]);
        expect(st.focusCell, 2);
        expect(st.currentKey, '111/b');
        expect(st.layoutKeys, {'111/b', '111/c'});
        // 111/a is still open, only out of the layout: nothing is closed or ended.
        expect(st.listed.map((e) => e.key), contains('111/a'));
        expect(t.sent.where((m) => m['cmd'] == 'close' || m['cmd'] == 'stop' || m['cmd'] == 'kill'), isEmpty);
        expect(st.toast?.text, '已删掉第 1 格');
        a.elapse(const Duration(seconds: 2));
        final saved = PanesDoc.load(data.prefsDir() ?? data.localDir).layouts.single;
        expect(nums(saved), [2, 3]);
        st.dispose();
      });
    });

    test('another cell goes: the focus stays; zoomed on the cell that goes: back to the grid', () {
      fakeAsync((a) {
        final st = three(a, focus: 3);
        st.removeCell(2);
        expect(nums(st.loadedLayout!), [1, 3]);
        expect((st.focusCell, st.currentKey), (3, '111/c'));
        st.toggleLayoutZoom();
        expect(st.layoutZoom, isTrue);
        st.removeCell(3);
        expect(st.layoutZoom, isFalse);
        expect((st.focusCell, st.currentKey), (1, '111/a'));
        st.dispose();
      });
    });

    test('only one cell: nothing happens', () {
      fakeAsync((a) {
        final st = three(a);
        st.removeCell(1);
        st.removeCell(2);
        expect(nums(st.loadedLayout!), [3]);
        final before = st.loadedLayout;
        st.removeCell(3);
        expect(identical(st.loadedLayout, before), isTrue);
        expect(st.toast?.text, '已删掉第 2 格');
        st.dispose();
      });
    });

    test('撤销 within 5 seconds brings the layout back, the session in its cell and the focus with it', () {
      fakeAsync((a) {
        final st = three(a);
        final before = st.loadedLayout!.toJson()['root'];
        st.removeCell(1);
        a.elapse(const Duration(seconds: 4));
        st.toast!.undo();
        expect(st.toast, isNull);
        expect(st.loadedLayout!.toJson()['root'], before);
        expect(refOf(st, 1), '111/a');
        expect((st.focusCell, st.currentKey), (1, '111/a'));
        a.elapse(const Duration(seconds: 2));
        expect(nums(PanesDoc.load(data.prefsDir() ?? data.localDir).layouts.single), [1, 2, 3]);
        st.dispose();
      });
    });

    test('after 5 seconds there is no 撤销', () {
      fakeAsync((a) {
        final st = three(a);
        st.removeCell(1);
        a.elapse(const Duration(seconds: 5, milliseconds: 100));
        expect(st.toast, isNull);
        expect(nums(st.loadedLayout!), [2, 3]);
        st.dispose();
      });
    });

    test('another edit here within the 5 seconds: the 撤销 goes and nothing is put back', () {
      fakeAsync((a) {
        final st = three(a);
        st.removeCell(1);
        st.setLayoutRatio(const [], .4);
        expect(st.toast, isNull);
        expect(nums(st.loadedLayout!), [2, 3]);
        st.dispose();
      });
      fakeAsync((a) {
        final st = three(a);
        st.removeCell(1);
        st.clearCell(3);
        expect(st.toast, isNull);
        st.dispose();
      });
    });

    test('a shape change synced from another device within the 5 seconds: the 撤销 goes', () {
      fakeAsync((a) {
        final st = three(a);
        st.removeCell(1);
        expect(st.toast, isNotNull);
        // The same shape coming back from the sync keeps it.
        st.panesDoc.adopt(st.panesDoc.at + 1, st.panes.toSynced());
        expect(st.toast?.text, '已删掉第 1 格');
        final other = PanesDoc.fromJson(st.panes.toSynced())!;
        other.layouts[0] = other.layouts[0].setRatio(const [], .25, DateTime.now().millisecondsSinceEpoch + 1000);
        st.panesDoc.adopt(st.panesDoc.at + 2, other.toSynced());
        expect(st.toast, isNull);
        expect((st.loadedLayout!.root as Split).ratio, .25);
        expect(nums(st.loadedLayout!), [2, 3]);
        st.dispose();
      });
    });

    test('a second remove replaces the first one\'s 撤销', () {
      fakeAsync((a) {
        final st = three(a);
        st.removeCell(1);
        st.removeCell(2);
        expect(st.toast?.text, '已删掉第 2 格');
        st.toast!.undo();
        expect(nums(st.loadedLayout!), [2, 3]);
        expect(refOf(st, 2), '111/b');
        st.dispose();
      });
    });
  });
}
