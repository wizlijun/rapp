import 'dart:io';
import 'dart:ui' show Rect, Size;

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/stream_choice.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

void main() {
  late Directory tmp;
  late FakeTransport tr;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('layout_fps_test');
    Directory(DataDir(tmp.path).localDir).createSync(recursive: true);
    File('${DataDir(tmp.path).localDir}/service.json').writeAsStringSync('{"id":"dev1"}');
  });
  tearDown(() {
    if (tmp.existsSync()) tmp.deleteSync(recursive: true);
  });

  /// Two embedded sessions: 111/a (sid 1) and 111/aa (sid 2); 111/aa is current. Both have a first frame.
  void env(void Function(FakeAsync a, FakeSessionPort port, MainState st) body) {
    fakeAsync((a) {
      final t = tr = FakeTransport();
      final hub = HubClient(t);
      final port = FakeSessionPort();
      final st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          final n = (m['app'] as String).length;
          t.emit({
            'event': 'opened', 'sid': n, 'id': m['id'], 'app': m['app'], 'path': 'lan',
            if (m['embed'] == true) ...{'port': 5000 + n, 'token': 'tk'},
            'req': m['req'],
          });
        }
      };
      t.emit({'event': 'hosts', 'hosts': [{'id': '111', 'name': 'mini'}]});
      a.flushMicrotasks();
      for (var i = 1; i <= 2; i++) {
        st.openOrSwitch('111', 'a' * i, 'App$i');
        a.flushMicrotasks();
      }
      for (final rs in st.remote.values) {
        rs.sawFrame = true;
      }
      body(a, port, st);
      st.dispose();
    });
  }

  RemoteWindow rw(int id) => RemoteWindow(
        id: id,
        parent: 0,
        kind: WindowKind.normal,
        title: 'w$id',
        rect: const Rect.fromLTWH(0, 0, 400, 328),
        titleBar: 28,
        resizable: true,
        focused: false,
        texture: id,
        visible: const Rect.fromLTWH(0, 0, 1, 1),
      );

  List<Map<String, Object?>> sets(FakeSessionPort port, int sid) =>
      [for (final c in port.calls) if (c.$1 == 'set_stream' && c.$2['sid'] == sid) c.$2];
  List<Map<String, Object?>> resizes(FakeSessionPort port) => [for (final c in port.calls) if (c.$1 == 'resize') c.$2];

  /// Layout of two cells: 111/a in cell 1, 111/aa in cell 2, cell 1 focus.
  void twoCells(MainState st) {
    st.select('111/a');
    st.newLayout(LayoutPreset.leftRight);
    st.placeInCell(2, '111/aa');
  }

  group('effectiveFps cap', () {
    const c = StreamChoice('color16', 'adaptive', 15);
    test('effectiveFps cap 5 of 15 is 5; cap null is 15; not shown is 0', () {
      expect(effectiveFps(c, shown: true, cap: 5), 5);
      expect(effectiveFps(c, shown: true), 15);
      expect(effectiveFps(c, shown: false, cap: 5), 0);
      expect(effectiveFps(const StreamChoice('duogray', 'adaptive', 1), shown: true, cap: 5), 1);
    });
  });

  group('cellChoice', () {
    test('visible tier drops original to adaptive and caps fps at 5', () {
      final v = cellChoice(presetSharpest, CellTier.visible);
      expect(v.density, 'adaptive');
      expect(v.fps, 5);
      expect(v.mode, 'color16');
      expect(cellChoice(const StreamChoice('color16', 'saver1x', 3), CellTier.visible).fps, 3);
      expect(cellChoice(presetSmart, CellTier.visible).smart, isFalse, reason: 'no focus region for a cell out of focus');
    });
    test('focus tier keeps the user choice', () {
      expect(cellChoice(presetSharpest, CellTier.focus), presetSharpest);
      expect(cellChoice(presetSmart, CellTier.focus), presetSmart);
    });
  });

  group('tiers in the stage', () {
    test('no layout: current is focus, the rest hidden', () {
      env((a, port, st) {
        expect(st.tierOf('111/aa'), CellTier.focus);
        expect(st.tierOf('111/a'), CellTier.hidden);
      });
    });

    test('visible cell streams at most 5 fps, hidden at 0, focus at the user choice', () {
      env((a, port, st) {
        st.remote[1]!.setChoice(const StreamChoice('color16', 'original', 30));
        st.remote[2]!.setChoice(const StreamChoice('color16', 'original', 30));
        twoCells(st);
        expect(st.tierOf('111/a'), CellTier.focus);
        expect(st.tierOf('111/aa'), CellTier.visible);
        expect(sets(port, 1).last['fps'], 30);
        expect(sets(port, 1).last['density'], 'original');
        expect(sets(port, 2).last['fps'], 5);
        expect(sets(port, 2).last['density'], 'adaptive');
        expect(st.remote[2]!.choice.fps, 30, reason: 'the choice itself is never changed');
        st.select('111/aa');
        expect(sets(port, 2).last['fps'], 30);
        expect(sets(port, 2).last['density'], 'original');
        expect(sets(port, 1).last['fps'], 5);
      });
    });

    test('zoom makes other cells hidden (fps 0)', () {
      env((a, port, st) {
        twoCells(st);
        expect(sets(port, 2).last['fps'], 5);
        st.toggleLayoutZoom();
        expect(st.tierOf('111/aa'), CellTier.hidden);
        expect(sets(port, 2).last['fps'], 0);
        expect(sets(port, 1).last['fps'], 15);
        st.toggleLayoutZoom();
        expect(sets(port, 2).last['fps'], 5);
      });
    });

    test('a peek is focus and every cell is hidden', () {
      env((a, port, st) {
        st.select('111/a');
        st.newLayout(LayoutPreset.leftRight);
        // 111/aa is in no cell: peeking at it.
        st.select('111/aa');
        expect(st.peekKey, '111/aa');
        expect(st.tierOf('111/aa'), CellTier.focus);
        expect(st.tierOf('111/a'), CellTier.hidden);
        expect(sets(port, 1).last['fps'], 0);
        expect(sets(port, 2).last['fps'], 15);
        st.endPeek();
        expect(sets(port, 1).last['fps'], 15);
        expect(sets(port, 2).last['fps'], 0);
      });
    });

    test('the focus cell session ends: the other cell keeps its visible rate', () {
      env((a, port, st) {
        twoCells(st);
        expect(sets(port, 2).last['fps'], visibleCellFps);
        port.emit(const ClosedEvent(1, 'closed'));
        a.flushMicrotasks();
        expect((st.focusCell, st.currentKey), (1, null));
        expect(st.tierOf('111/aa'), CellTier.visible);
        expect(sets(port, 2).last['fps'], visibleCellFps);
        // The overview covers the stage: then it pauses, as before.
        st.overview = true;
        st.focusCellN(1);
        expect(st.tierOf('111/aa'), CellTier.hidden);
        expect(sets(port, 2).last['fps'], 0);
      });
    });

    test('a focus cell whose session is not open leaves the other cells visible', () {
      env((a, port, st) {
        twoCells(st);
        // 222 is no device this app knows: its session cannot be open.
        st.placeInCell(1, '222/x');
        expect((st.focusCell, st.currentKey, st.currentRecord), (1, '222/x', null));
        expect(st.tierOf('111/aa'), CellTier.visible);
        expect(sets(port, 2).last['fps'], visibleCellFps);
        expect(st.tierOf('111/a'), CellTier.hidden);
        expect(sets(port, 1).last['fps'], 0);
      });
    });

    test('the focus session opens after a load and becomes current', () {
      env((a, port, st) {
        // 111 answers its probe: it is online.
        final answer = tr.onSend!;
        tr.onSend = (m) {
          if (m['cmd'] == 'apps') {
            tr.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
          } else {
            answer(m);
          }
        };
        st.probe('111');
        a.flushMicrotasks();
        expect(st.probes['111']?.lamp, Lamp.active);
        twoCells(st);
        final id = st.loadedLayout!.id;
        // 111/a (cell 1, the focus) ends; away from the layout, the stage shows 111/aa.
        st.endSession('111/a');
        port.emit(const ClosedEvent(1, 'closed'));
        a.flushMicrotasks();
        st.unloadLayout();
        st.select('111/aa');
        expect(st.recordFor('111/a'), isNull);
        st.loadLayout(id);
        a.flushMicrotasks();
        expect(tr.sent.where((m) => m['cmd'] == 'open' && m['app'] == 'a'), hasLength(2));
        expect((st.focusCell, st.currentKey, st.peekKey), (1, '111/a', null));
        expect(st.currentRecord, isNotNull);
        expect(st.tierOf('111/a'), CellTier.focus);
        expect(st.tierOf('111/aa'), CellTier.visible);
        expect(sets(port, 2).last['fps'], visibleCellFps);
      });
    });

    test('a smart session in a visible cell asks for no focus region, in focus it does', () {
      env((a, port, st) {
        st.remote[1]!.setChoice(presetSmart);
        st.remote[2]!.setChoice(presetSmart);
        twoCells(st);
        expect(sets(port, 1).last['focus'], isNot(false));
        expect(sets(port, 2).last['focus'], isNot(true));
        st.focusCellN(2);
        expect(sets(port, 2).last['focus'], true);
        expect(sets(port, 1).last['focus'], isNot(true));
      });
    });
  });

  group('cell sizes', () {
    test('only the focus cell size reaches the policy', () {
      env((a, port, st) {
        port.emit(WindowsEvent(1, [rw(7)]));
        port.emit(WindowsEvent(2, [rw(8)]));
        twoCells(st);
        st.cellSize('111/a', const Size(800, 600));
        st.cellSize('111/aa', const Size(500, 400));
        a.elapse(const Duration(seconds: 1));
        expect(resizes(port), [
          {'sid': 1, 'window': 7, 'w': 800, 'h': 600},
        ]);
      });
    });

    test('focus change sends the new focus cell size', () {
      env((a, port, st) {
        port.emit(WindowsEvent(1, [rw(7)]));
        port.emit(WindowsEvent(2, [rw(8)]));
        twoCells(st);
        st.cellSize('111/a', const Size(800, 600));
        st.cellSize('111/aa', const Size(500, 400));
        a.elapse(const Duration(seconds: 1));
        st.focusCellN(2);
        a.elapse(const Duration(seconds: 1));
        expect(resizes(port).last, {'sid': 2, 'window': 8, 'w': 500, 'h': 400});
      });
    });

    test('after 不用布局 a cell size no longer reaches the policy', () {
      env((a, port, st) {
        port.emit(WindowsEvent(1, [rw(7)]));
        port.emit(WindowsEvent(2, [rw(8)]));
        twoCells(st);
        st.cellSize('111/a', const Size(800, 600));
        st.cellSize('111/aa', const Size(500, 400));
        a.elapse(const Duration(seconds: 1));
        st.unloadLayout();
        st.stageSize(const Size(700, 500));
        a.elapse(const Duration(seconds: 1));
        st.select('111/aa');
        a.elapse(const Duration(seconds: 1));
        expect(resizes(port).last, {'sid': 2, 'window': 8, 'w': 700, 'h': 500});
      });
    });

    test('stageSize is cellSize of the current key', () {
      env((a, port, st) {
        port.emit(WindowsEvent(2, [rw(8)]));
        st.stageSize(const Size(700, 500));
        a.elapse(const Duration(seconds: 1));
        expect(resizes(port).last, {'sid': 2, 'window': 8, 'w': 700, 'h': 500});
      });
    });
  });
}
