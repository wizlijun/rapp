import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' show Rect;

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/layout/layout_store.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/project_positions.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late Directory tmp;
  late DataDir data;

  Future<void> pump() => Future<void>.delayed(Duration.zero);

  Map<String, dynamic> opened(int sid, String id, String app) =>
      {'event': 'opened', 'sid': sid, 'id': id, 'app': app, 'path': 'lan'};

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('layout_state_test');
    data = DataDir(tmp.path);
    Directory(data.localDir).createSync(recursive: true);
    File('${data.localDir}/service.json').writeAsStringSync('{"id":"dev1"}');
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await pump();
  });

  tearDown(() {
    if (tmp.existsSync()) tmp.deleteSync(recursive: true);
  });

  MainState make() {
    final st = MainState(hub: hub, data: data, prefs: UiPrefs());
    addTearDown(st.dispose);
    return st;
  }

  /// Opens 111/a, 111/b, 111/c (sids 1, 2, 3) through the hub, no embedding.
  Future<MainState> withThree() async {
    final st = make();
    t.emit(opened(1, '111', 'a'));
    t.emit(opened(2, '111', 'b'));
    t.emit(opened(3, '111', 'c'));
    await pump();
    return st;
  }

  String? refOf(MainState st, int n) => cellOf(st.loadedLayout!, n)?.ref?.key;

  test('without a layout select sets currentKey as today', () async {
    final st = await withThree();
    st.select('111/b');
    expect(st.currentKey, '111/b');
    expect(st.loadedLayout, isNull);
    expect(st.peekKey, isNull);
    expect(st.layoutKeys, isEmpty);
    st.select('111/c');
    st.goBack();
    expect(st.currentKey, '111/b');
  });

  test('a layout picked from 全景 shows: load, load again, new and 不用布局 all leave it; delete stays', () async {
    final st = await withThree();
    st.select('111/a');
    final id = st.newLayout(LayoutPreset.leftRight);
    st.toggleOverview();
    expect(st.overview, isTrue);
    st.loadLayout(id); // the one already loaded
    expect(st.overview, isFalse);
    st.toggleOverview();
    st.unloadLayout();
    expect(st.overview, isFalse);
    st.toggleOverview();
    st.loadLayout(id);
    expect(st.overview, isFalse);
    st.toggleOverview();
    final quad = st.newLayout(LayoutPreset.quad);
    expect(st.overview, isFalse);
    st.toggleOverview();
    st.deleteLayout(quad);
    expect(st.loadedLayout, isNull);
    expect(st.overview, isTrue);
  });

  test('select of a key in a cell focuses that cell', () async {
    final st = await withThree();
    st.select('111/a');
    st.newLayout(LayoutPreset.quad);
    // What is on the stage goes into cell 1 (§6.8).
    expect(refOf(st, 1), '111/a');
    st.placeInCell(2, '111/b');
    expect(st.focusCell, 1);
    expect(st.currentKey, '111/a');
    expect(st.layoutKeys, {'111/a', '111/b'});
    st.select('111/b');
    expect(st.focusCell, 2);
    expect(st.currentKey, '111/b');
    expect(st.peekKey, isNull);
  });

  test('select of a key outside the layout peeks; endPeek returns to the focus cell', () async {
    final st = await withThree();
    st.select('111/a');
    st.newLayout(LayoutPreset.leftRight);
    st.placeInCell(2, '111/b');
    st.select('111/c');
    expect(st.peekKey, '111/c');
    expect(st.currentKey, '111/c');
    expect(st.focusCell, 1);
    expect(refOf(st, 1), '111/a');
    expect(refOf(st, 2), '111/b');
    st.endPeek();
    expect(st.peekKey, isNull);
    expect(st.currentKey, '111/a');
    // Placing the peeked session ends the peek and the focus follows it.
    st.select('111/c');
    st.placeInCell(2, '111/c');
    expect(st.peekKey, isNull);
    expect(st.focusCell, 2);
    expect(st.currentKey, '111/c');
  });

  test('back / forward in a layout follow the history: a cell takes the focus, a peek ends or comes back', () async {
    final st = await withThree();
    st.select('111/a');
    st.newLayout(LayoutPreset.quad);
    st.placeInCell(3, '111/c');
    st.focusCellN(3);
    st.select('111/b'); // in no cell: a peek
    expect(st.peekKey, '111/b');
    st.goBack();
    expect((st.focusCell, st.currentKey, st.peekKey), (3, '111/c', null));
    st.goBack();
    expect((st.focusCell, st.currentKey), (1, '111/a'));
    // An empty focus cell is no view: forward still goes on from where back left it.
    st.focusCellN(2);
    expect(st.currentKey, isNull);
    st.goForward();
    expect((st.focusCell, st.currentKey), (3, '111/c'));
    st.goForward();
    expect((st.focusCell, st.currentKey, st.peekKey), (3, '111/b', '111/b'));
    expect(st.loadedLayout, isNotNull);
  });

  test('a layout made in P is reloaded when 全部打开 switches back to P, its cells and focus as left', () async {
    final st = await withThree();
    final p = st.createProject('P')!;
    st.addMember(p.id, AppRef('111', 'c', 'c'));
    st.switchProject(p.id);
    final id = st.newLayout(LayoutPreset.leftRight);
    st.placeInCell(2, '111/b');
    st.focusCellN(2);
    expect(st.currentProject, p.id);
    // 自由区 has no layout of its own: the single stage.
    st.switchFreeZone();
    expect(st.freeZone, isTrue);
    expect(st.loadedLayout, isNull);
    st.openAll(p.id);
    expect(st.currentProject, p.id);
    expect(st.loadedLayout?.id, id);
    expect(st.currentKey, '111/b');
    expect(st.focusCell, 2);
    expect([refOf(st, 1), refOf(st, 2)], ['111/c', '111/b']);
  });

  test('focusing a cell outside the current project keeps the project and 自由区', () async {
    final st = await withThree();
    final p = st.createProject('P')!;
    st.addMember(p.id, AppRef('111', 'a', 'a'));
    st.switchProject(p.id);
    final id = st.newLayout(LayoutPreset.leftRight);
    st.placeInCell(2, '111/b');
    st.focusCellN(2);
    expect(st.currentKey, '111/b');
    expect(st.currentProject, p.id);
    st.goBack();
    st.select('111/b'); // back to the cell outside P by the dropdown
    expect(st.currentProject, p.id);
    st.select('111/c'); // a peek outside P
    expect(st.peekKey, '111/c');
    expect(st.currentProject, p.id);
    // The member's focus is still remembered for P.
    st.select('111/a');
    expect(st.positions.of(p.id).last, '111/a');
    // 自由区: focusing a cell whose session is in a project stays in 自由区.
    st.focusCellN(2);
    st.switchFreeZone();
    st.loadLayout(id); // 自由区 has no layout of its own yet
    expect(st.freeZone, isTrue);
    st.focusCellN(1);
    expect(st.currentKey, '111/a');
    expect(st.freeZone, isTrue);
    st.goBack();
    expect(st.freeZone, isTrue);
  });

  test('ended focus session leaves the cell, no jump', () async {
    final st = await withThree();
    st.select('111/a');
    st.newLayout(LayoutPreset.leftRight);
    st.placeInCell(2, '111/b');
    // A peeked session that ends goes back to the focus cell.
    st.select('111/c');
    t.emit({'event': 'closed', 'sid': 3});
    await pump();
    expect(st.peekKey, isNull);
    expect(st.currentKey, '111/a');
    // The focus cell's session ends: nothing is current, the cell keeps its ref.
    st.focusCellN(2);
    t.emit({'event': 'closed', 'sid': 2});
    await pump();
    expect(st.currentKey, isNull);
    expect(st.focusCell, 2);
    expect(refOf(st, 2), '111/b');
    expect(refOf(st, 1), '111/a');
  });

  test('the focus session coming back while nothing is current becomes current', () async {
    final st = await withThree();
    st.select('111/a');
    st.newLayout(LayoutPreset.leftRight);
    st.placeInCell(2, '111/b');
    st.focusCellN(2);
    t.emit({'event': 'closed', 'sid': 2});
    await pump();
    expect(st.currentKey, isNull);
    // The same session opens again (by another path, unrouted): it is the focus cell's, so it is current.
    t.emit(opened(5, '111', 'b'));
    await pump();
    expect((st.focusCell, st.currentKey, st.peekKey), (2, '111/b', null));
  });

  group('opening the cells (§6.3)', () {
    List<Map<String, dynamic>> opens(FakeTransport tr) => [for (final m in tr.sent) if (m['cmd'] == 'open') m];

    test('load opens a not-open cell session on an online device, once, without selecting it', () async {
      final st = await withThree();
      st.select('111/a');
      final id = st.newLayout(LayoutPreset.leftRight);
      st.placeInCell(2, '111/x');
      st.unloadLayout();
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      await pump();
      // Not loaded: nothing opens.
      expect(opens(t), isEmpty);
      st.loadLayout(id);
      expect(opens(t).map((m) => (m['id'], m['app'])), [('111', 'x')]);
      expect((st.focusCell, st.currentKey, st.peekKey), (1, '111/a', null));
      // More hub news while it opens: no second open.
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      await pump();
      st.loadLayout(id);
      await pump();
      expect(opens(t), hasLength(1));
    });

    test('a live terminal opens, an ended one keeps 已结束 · 重开', () async {
      final st = await withThree();
      hub.termLists['111'] = TermList('111', terms: [
        const TermRow('term:pty:live', 'zsh', 'zsh', null, 1, 0, 0, false, false),
      ], hosts: [TermHost(null, launchers: const ['Terminal'])]);
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      await pump();
      st.select('111/a');
      final id = st.newLayout(LayoutPreset.quad);
      st.placeInCell(2, '111/term:pty:live');
      st.placeInCell(3, '111/term:pty:old');
      st.unloadLayout();
      st.loadLayout(id);
      expect(opens(t).map((m) => m['app']), ['term:pty:live']);
    });

    test('a cell session that ended is not opened again', () async {
      final st = await withThree();
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      await pump();
      st.select('111/a');
      st.newLayout(LayoutPreset.leftRight);
      st.placeInCell(2, '111/b');
      t.emit({'event': 'closed', 'sid': 2});
      await pump();
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      await pump();
      expect(opens(t), isEmpty);
    });

    test('an offline device is not opened', () async {
      final st = await withThree();
      st.select('111/a');
      final id = st.newLayout(LayoutPreset.leftRight);
      st.placeInCell(2, '111/x');
      st.unloadLayout();
      t.emit({'event': 'presence', 'id': '111', 'online': false, 'error': 'relay unreachable'});
      await pump();
      st.loadLayout(id);
      await pump();
      expect(opens(t), isEmpty);
      // It comes back: now the cell opens, once.
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      await pump();
      expect(opens(t).map((m) => m['app']), ['x']);
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      await pump();
      expect(opens(t), hasLength(1));
    });

    test('startup with a loaded layout opens the cells once hosts arrive', () async {
      final first = MainState(hub: hub, data: data, prefs: UiPrefs());
      first.newLayout(LayoutPreset.leftRight);
      first.placeInCell(1, '222/x');
      first.placeInCell(2, '222/y');
      first.focusCellN(1);
      first.dispose();
      final t2 = FakeTransport();
      // The device list and the device's apps answer as a hub does: the probe finds 222 online.
      t2.onSend = (m) {
        if (m['cmd'] == 'hosts') {
          t2.emit({
            'event': 'hosts',
            'req': m['req'],
            'hosts': [
              {'id': '222', 'name': 'box'},
            ],
          });
        } else if (m['cmd'] == 'apps') {
          t2.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
        }
      };
      final hub2 = HubClient(t2);
      final st = MainState(hub: hub2, data: data, prefs: UiPrefs());
      addTearDown(st.dispose);
      expect(st.loadedLayout, isNotNull);
      expect(st.currentKey, '222/x');
      await pump();
      expect(opens(t2).map((m) => m['app']).toSet(), {'x', 'y'});
      expect(opens(t2), hasLength(2));
      expect((st.focusCell, st.currentKey, st.peekKey), (1, '222/x', null));
      t2.emit({'event': 'presence', 'id': '222', 'online': true});
      await pump();
      expect(opens(t2), hasLength(2));
    });
  });

  group('embedded', () {
    /// Inside fakeAsync: an embedded MainState with 111/a and 111/aa (sids 1, 2) open.
    (FakeTransport, FakeSessionPort, MainState) embedded(FakeAsync a) {
      final t = FakeTransport();
      final hub = HubClient(t);
      final port = FakeSessionPort();
      final st = MainState(hub: hub, data: data, prefs: UiPrefs(), port: port);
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
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini'},
        ],
      });
      a.flushMicrotasks();
      for (final b in ['a', 'aa']) {
        st.openOrSwitch('111', b, b);
        a.flushMicrotasks();
      }
      return (t, port, st);
    }

    test('offline device keeps the cell ref', () {
      fakeAsync((a) {
        final (t, _, st) = embedded(a);
        expect(st.currentKey, '111/aa');
        st.newLayout(LayoutPreset.leftRight);
        st.placeInCell(2, '111/a');
        t.emit({'event': 'presence', 'id': '111', 'online': false, 'error': 'relay unreachable'});
        t.emit({'event': 'closed', 'sid': 1});
        t.emit({'event': 'closed', 'sid': 2});
        a.elapse(const Duration(seconds: 30));
        expect(refOf(st, 1), '111/aa');
        expect(refOf(st, 2), '111/a');
        expect(st.focusCell, 1);
        expect(st.currentKey, '111/aa');
        t.emit({'event': 'presence', 'id': '111', 'online': true});
        a.elapse(const Duration(seconds: 30));
        expect(refOf(st, 1), '111/aa');
        expect(refOf(st, 2), '111/a');
        expect(st.currentKey, '111/aa');
        st.dispose();
      });
    });

    test('load with a detached member shows placeholder', () {
      fakeAsync((a) {
        final (_, port, st) = embedded(a);
        port.emit(const DetachedEvent(1, true));
        final id = st.newLayout(LayoutPreset.leftRight);
        st.placeInCell(2, '111/a');
        st.focusCellN(2);
        st.unloadLayout();
        expect(st.loadedLayout, isNull);
        st.select('111/aa');
        port.calls.clear();
        st.loadLayout(id);
        expect(refOf(st, 2), '111/a');
        expect(st.focusCell, 2);
        expect(st.currentKey, '111/a');
        expect(st.currentRemote!.detached, isTrue);
        expect(port.calls.where((c) => c.$1 == 'attach'), isEmpty);
        // The member can still be put back: 「放回主窗口」 and ⌃⌘D attach it.
        expect(st.canToggleDetach, isTrue);
        st.toggleDetach();
        expect(port.calls.where((c) => c.$1 == 'attach').single.$2['sid'], 1);
        st.dispose();
      });
    });

    // §6.7a: 已经分离出去的会话放进格子：先放回主窗口，再进格子.
    test('placing a detached session into a cell attaches it', () {
      fakeAsync((a) {
        final (_, port, st) = embedded(a);
        port.emit(const DetachedEvent(1, true));
        st.select('111/aa');
        st.newLayout(LayoutPreset.leftRight);
        expect(refOf(st, 1), '111/aa');
        // 111/aa is on the stage: nothing to put back.
        expect(port.calls.where((c) => c.$1 == 'attach'), isEmpty);
        st.placeInCell(2, '111/a');
        expect(refOf(st, 2), '111/a');
        expect(port.calls.where((c) => c.$1 == 'attach').single.$2['sid'], 1);
        st.dispose();
      });
    });

    test('newLayout with a detached current session attaches it', () {
      fakeAsync((a) {
        final (_, port, st) = embedded(a);
        port.emit(const DetachedEvent(1, true));
        st.select('111/a');
        port.calls.clear();
        st.newLayout(LayoutPreset.leftRight);
        expect(refOf(st, 1), '111/a');
        expect(port.calls.where((c) => c.$1 == 'attach').single.$2['sid'], 1);
        st.dispose();
      });
    });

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

    // §6.7a: a session in a cell stays on the stage; the menu greys 「分离成独立窗口」.
    test('detach greyed for a session in a cell', () {
      fakeAsync((a) {
        final (_, port, st) = embedded(a);
        port.emit(WindowsEvent(1, [rw(7)]));
        port.emit(WindowsEvent(2, [rw(8)]));
        st.select('111/a');
        expect(st.canToggleDetach, isTrue);
        expect(st.detachInLayout, isFalse);
        st.newLayout(LayoutPreset.leftRight);
        expect(refOf(st, 1), '111/a');
        expect(st.currentKey, '111/a');
        expect(st.canToggleDetach, isFalse);
        expect(st.detachInLayout, isTrue);
        // Cleared from its cell, it can go again.
        st.clearCell(1);
        st.select('111/a');
        expect(st.layoutKeys, isEmpty);
        expect(st.canToggleDetach, isTrue);
        expect(st.detachInLayout, isFalse);
        st.dispose();
      });
    });

    test('peeked session can still detach', () {
      fakeAsync((a) {
        final (_, port, st) = embedded(a);
        port.emit(WindowsEvent(1, [rw(7)]));
        port.emit(WindowsEvent(2, [rw(8)]));
        st.select('111/a');
        st.newLayout(LayoutPreset.leftRight);
        st.select('111/aa');
        expect(st.peekKey, '111/aa');
        expect(st.canToggleDetach, isTrue);
        expect(st.detachInLayout, isFalse);
        port.calls.clear();
        st.toggleDetach();
        a.flushMicrotasks();
        expect(port.calls.where((c) => c.$1 == 'detach').single.$2['sid'], 2);
        st.dispose();
      });
    });

    test('ctrl-cmd-d does nothing in a cell', () {
      fakeAsync((a) {
        final (_, port, st) = embedded(a);
        port.emit(WindowsEvent(1, [rw(7)]));
        st.select('111/a');
        st.newLayout(LayoutPreset.leftRight);
        expect(st.currentKey, '111/a');
        port.calls.clear();
        // ⌃⌘D and the composer's `d` both call toggleDetach; a direct detach is held too.
        st.toggleDetach();
        a.flushMicrotasks();
        unawaited(st.detach());
        a.flushMicrotasks();
        expect(port.calls.where((c) => c.$1 == 'detach'), isEmpty);
        expect(st.currentRemote!.detached, isFalse);
        st.dispose();
      });
    });

    test('a detach in flight is dropped when the session goes into a cell', () {
      fakeAsync((a) {
        final (_, port, st) = embedded(a);
        port.emit(WindowsEvent(1, [rw(7)]));
        st.select('111/a');
        port.calls.clear();
        // The detach starts outside any layout, then waits on the draft read.
        st.toggleDetach();
        st.newLayout(LayoutPreset.leftRight);
        expect(refOf(st, 1), '111/a');
        a.flushMicrotasks();
        expect(port.calls.where((c) => c.$1 == 'detach'), isEmpty);
        expect(st.currentRemote!.detached, isFalse);
        st.dispose();
      });
    });
  });

  test('newLayout quad then loadLayout survives a restart', () async {
    final st = MainState(hub: hub, data: data, prefs: UiPrefs());
    final id = st.newLayout(LayoutPreset.quad);
    expect(id, matches(RegExp(r'^[A-Za-z0-9]{8}$')));
    expect(st.loadedLayout!.id, id);
    expect(cellsOf(st.loadedLayout!.root).map((c) => c.n), [1, 2, 3, 4]);
    expect(st.currentKey, isNull);
    st.placeInCell(3, '111/x');
    st.focusCellN(3);
    st.toggleLayoutZoom();
    expect(st.layoutZoom, isTrue);
    st.dispose(); // writes the waiting saves
    expect(File('${data.deviceDir('dev1')}/$panesFile').existsSync(), isTrue);
    expect(File('${data.localDir}/$layoutViewFile').existsSync(), isTrue);

    final again = make();
    expect(again.loadedLayout?.id, id);
    expect(again.panes.order, [id]);
    expect(cellsOf(again.loadedLayout!.root).length, 4);
    expect(refOf(again, 3), '111/x');
    expect(again.focusCell, 3);
    expect(again.layoutZoom, isTrue);
    expect(again.currentKey, '111/x');
    again.unloadLayout();
    expect(again.loadedLayout, isNull);
    expect(again.layoutZoom, isFalse);
    again.loadLayout(id);
    expect(again.focusCell, 3);
  });

  test('saves wait a second and come as one write', () {
    fakeAsync((a) {
      final st = MainState(hub: hub, data: data, prefs: UiPrefs());
      final panes = File('${data.deviceDir('dev1')}/$panesFile');
      final view = File('${data.localDir}/$layoutViewFile');
      st.newLayout(LayoutPreset.leftRight);
      st.placeInCell(2, '111/x');
      st.focusCellN(2);
      a.elapse(const Duration(milliseconds: 900));
      expect(panes.existsSync(), isFalse);
      expect(view.existsSync(), isFalse);
      a.elapse(const Duration(milliseconds: 200));
      expect(panes.existsSync(), isTrue);
      final v = jsonDecode(view.readAsStringSync()) as Map;
      expect(v['focus'], 2);
      st.dispose();
    });
  });

  test('flushLayout writes the waiting saves at once (quit); after dispose an edit starts no timer', () {
    fakeAsync((a) {
      final st = MainState(hub: hub, data: data, prefs: UiPrefs());
      final panes = File('${data.deviceDir('dev1')}/$panesFile');
      final view = File('${data.localDir}/$layoutViewFile');
      st.newLayout(LayoutPreset.leftRight);
      st.placeInCell(2, '111/x');
      st.focusCellN(2);
      var done = false;
      st.flushLayout().then((_) => done = true);
      a.flushMicrotasks();
      expect(done, isTrue);
      expect(panes.existsSync(), isTrue);
      expect((jsonDecode(view.readAsStringSync()) as Map)['focus'], 2);
      st.dispose();
      // A late edit (a callback after dispose) writes at once instead of arming a timer nobody flushes.
      st.focusCellN(1);
      expect(a.pendingTimers.where((t) => t.duration == const Duration(seconds: 1)), isEmpty);
      expect((jsonDecode(view.readAsStringSync()) as Map)['focus'], 1);
    });
  });

  test('a loaded id missing from panes starts with no layout; a bad focus falls back to the lowest cell', () async {
    final st = MainState(hub: hub, data: data, prefs: UiPrefs());
    final id = st.newLayout(LayoutPreset.leftRight);
    st.placeInCell(2, '111/x');
    st.dispose();
    // A focus on a cell the layout lacks.
    File('${data.localDir}/$layoutViewFile').writeAsStringSync(jsonEncode({'loaded': id, 'focus': 4, 'focus_of': {id: 4}}));
    final s2 = make();
    expect(s2.loadedLayout?.id, id);
    expect(s2.focusCell, 1);
    expect(s2.currentKey, isNull);
    // A loaded id that is not in panes.json.
    File('${data.localDir}/$layoutViewFile').writeAsStringSync(jsonEncode({'loaded': 'gone1234', 'focus': 2}));
    final s3 = make();
    expect(s3.loadedLayout, isNull);
    expect(s3.currentKey, isNull);
    // A broken view file.
    File('${data.localDir}/$layoutViewFile').writeAsStringSync('{nope');
    expect(make().loadedLayout, isNull);
  });

  group('reopen', () {
    /// 111/a open in cell 1 of a 左右 layout; ended terminal 111/term:pty:old in cell 2, focused. The device makes
    /// term:pty:new on open_term, lists it, and opens whatever is asked.
    /// [held]: open_term waits there for the test to answer it ([answer]).
    Future<MainState> ended({Map<String, Map<String, String>>? labels, List<Map<String, dynamic>>? held}) async {
      t.onSend = (m) {
        switch (m['cmd']) {
          case 'open_term':
            if (held != null) {
              held.add(m);
            } else {
              t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:new'});
            }
          case 'terms':
            t.emit({
              'event': 'terms',
              'req': m['req'],
              'id': m['id'],
              'terms': [
                {'id': 'term:pty:new', 'name': 'zsh', 'command': 'zsh', 'panes': 1, 'attached': 0, 'activity': 0},
              ],
              'hosts': [
                {'host': null, 'launchers': ['Terminal']},
              ],
            });
          case 'open':
            t.emit({'event': 'opened', 'sid': 9, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req']});
        }
      };
      final st = make();
      t.emit(opened(1, '111', 'a'));
      await pump();
      hub.termLists['111'] = TermList('111', terms: const [], hosts: [TermHost(null, launchers: const ['Terminal'])]);
      if (labels != null) t.emit({'event': 'labels', 'id': '111', 'rev': 1, 'labels': labels});
      await pump();
      st.select('111/a');
      st.newLayout(LayoutPreset.leftRight);
      st.placeInCell(2, '111/term:pty:old');
      st.focusCellN(2);
      expect(st.currentKey, '111/term:pty:old');
      return st;
    }

    void answer(Map<String, dynamic> m) =>
        t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:new'});

    /// Lets the open and its follow-ups run.
    Future<void> settle() async {
      for (var i = 0; i < 8; i++) {
        await pump();
      }
    }

    test('reopen a labelled ended term goes through openStandby and the cell follows the new id', () async {
      final st = await ended(labels: {
        'term:pty:old': {'title': '后端', 'note': ''},
      });
      // Gone: no card stands for it (SF-261215-01), but 重开 still carries its label.
      expect(st.standbyEntries.where((e) => e.key == '111/term:pty:old'), isEmpty);
      final peeks = <String?>[];
      st.addListener(() => peeks.add(st.peekKey));
      await st.reopenCell(2);
      await settle();
      final open = t.sent.singleWhere((m) => m['cmd'] == 'open_term');
      expect(open['label_from'], 'term:pty:old');
      expect(open.containsKey('from'), isFalse);
      expect(refOf(st, 2), '111/term:pty:new');
      expect(refOf(st, 1), '111/a');
      expect((st.focusCell, st.currentKey, st.peekKey), (2, '111/term:pty:new', null));
      // Never peeked at on the way into the cell.
      expect(peeks.whereType<String>(), isEmpty);
      expect(st.hint, contains('原来的目录没有记下，已在家目录新开'));
    });

    test('a stopped 所有项目 term reopened under a new key keeps 所有项目 there and drops the old key', () async {
      final st = await ended(labels: {
        'term:pty:old': {'title': '后端', 'note': ''},
      });
      st.setEverywhere('111/term:pty:old', true, app: const AppRef('111', 'term:pty:old', '后端'));
      expect(st.isEverywhere('111/term:pty:old'), isTrue);
      await st.reopenCell(2);
      await settle();
      expect(refOf(st, 2), '111/term:pty:new');
      expect(st.isEverywhere('111/term:pty:new'), isTrue);
      expect(st.isEverywhere('111/term:pty:old'), isFalse);
      expect(st.workspace.everywhere.map((a) => a.key), ['111/term:pty:new']);
    });

    test('reopen an unlabelled ended term opens from the old id', () async {
      final st = await ended();
      final peeks = <String?>[];
      st.addListener(() => peeks.add(st.peekKey));
      await st.reopenCell(2);
      await settle();
      final open = t.sent.singleWhere((m) => m['cmd'] == 'open_term');
      expect((open['app'], open['from']), ('Terminal', 'term:pty:old'));
      expect(open.containsKey('label_from'), isFalse);
      expect(refOf(st, 2), '111/term:pty:new');
      expect((st.focusCell, st.currentKey, st.peekKey), (2, '111/term:pty:new', null));
      expect(peeks.whereType<String>(), isEmpty);
      expect(t.sent.where((m) => m['cmd'] == 'open').map((m) => m['app']), ['term:pty:new']);
    });

    test('a failed reopen says why and keeps the cell', () async {
      final st = await ended();
      hub.termLists['111'] = TermList('111', terms: const [], hosts: [TermHost(null, launchers: const [])]);
      await st.reopenCell(2);
      await settle();
      expect(t.sent.where((m) => m['cmd'] == 'open_term'), isEmpty);
      expect(st.hint, '这台设备没有可用的终端窗口');
      expect(refOf(st, 2), '111/term:pty:old');
      expect(st.focusCell, 2);
    });
    for (final labelled in [false, true]) {
      final what = labelled ? 'labelled' : 'unlabelled';

      test('a second 重开 while the first waits opens nothing more ($what)', () async {
        final held = <Map<String, dynamic>>[];
        final st = await ended(
            held: held,
            labels: labelled
                ? {
                    'term:pty:old': {'title': '后端', 'note': ''},
                  }
                : null);
        final first = st.reopenCell(2);
        await pump();
        await st.reopenCell(2);
        await pump();
        expect(held, hasLength(1));
        answer(held.single);
        await first;
        await settle();
        expect(t.sent.where((m) => m['cmd'] == 'open_term'), hasLength(1));
        expect(refOf(st, 2), '111/term:pty:new');
        // Released: once it is done, the guard does not hold the old key.
        st.placeInCell(2, '111/term:pty:old');
        unawaited(st.reopenCell(2));
        await pump();
        expect(held, hasLength(2));
      });

      test('a late 重开 leaves a layout loaded meanwhile alone ($what)', () async {
        final held = <Map<String, dynamic>>[];
        final st = await ended(
            held: held,
            labels: labelled
                ? {
                    'term:pty:old': {'title': '后端', 'note': ''},
                  }
                : null);
        final first = st.loadedLayout!.id;
        final f = st.reopenCell(2);
        await pump();
        expect(held, hasLength(1));
        st.select('111/a');
        final other = st.newLayout(LayoutPreset.leftRight);
        expect(refOf(st, 2), isNull);
        answer(held.single);
        await f;
        await settle();
        expect(st.loadedLayout!.id, other);
        // The other layout's cell 2 is untouched; the new terminal is only peeked at.
        expect(refOf(st, 2), isNull);
        expect(refOf(st, 1), '111/a');
        expect(st.peekKey, '111/term:pty:new');
        st.loadLayout(first);
        expect(refOf(st, 2), '111/term:pty:old');
      });

      test('a late 重开 leaves a cell changed meanwhile alone ($what)', () async {
        final held = <Map<String, dynamic>>[];
        final st = await ended(
            held: held,
            labels: labelled
                ? {
                    'term:pty:old': {'title': '后端', 'note': ''},
                  }
                : null);
        final f = st.reopenCell(2);
        await pump();
        st.clearCell(2);
        answer(held.single);
        await f;
        await settle();
        expect(refOf(st, 2), isNull);
        expect(st.peekKey, '111/term:pty:new');
      });
    }
  });

  group('the layout follows the scope (scope spec §4.5)', () {
    /// Projects A (111/a) and B (111/b) over three open sessions.
    Future<(MainState, String, String)> twoProjects() async {
      final st = await withThree();
      final a = st.createProject('A')!, b = st.createProject('B')!;
      st.addMember(a.id, AppRef('111', 'a', 'a'));
      st.addMember(b.id, AppRef('111', 'b', 'b'));
      return (st, a.id, b.id);
    }

    test('§10 8a: each project gets its last layout back, focus and all; one never used is the single stage',
        () async {
      final (st, a, b) = await twoProjects();
      st.switchProject(b);
      final bTwo = st.newLayout(LayoutPreset.leftRight);
      st.renameLayout(bTwo, 'B 双屏', '');
      st.placeInCell(2, '111/c');
      st.focusCellN(2);
      expect(st.currentKey, '111/c');
      // A has never had a layout: the single stage, on A's own session.
      st.switchProject(a);
      expect(st.loadedLayout, isNull);
      expect(st.currentKey, '111/a');
      final aQuad = st.newLayout(LayoutPreset.quad);
      st.renameLayout(aQuad, 'A 四格', '');
      expect(st.panes.layouts.firstWhere((l) => l.id == aQuad).projects, [a]);
      // Back to B: 「B 双屏」 as it was left, focus on cell 2.
      st.switchProject(b);
      expect(st.loadedLayout?.id, bTwo);
      expect(st.focusCell, 2);
      expect(st.currentKey, '111/c');
      expect([refOf(st, 1), refOf(st, 2)], ['111/b', '111/c']);
      // A used 「A 四格」 last: it loads.
      st.switchProject(a);
      expect(st.loadedLayout?.id, aQuad);
      expect(st.currentKey, '111/a');
      // What each scope used is written down.
      final saved = ProjectPositions.load(data.localDir).byProject;
      expect(saved[a]?.layout, aQuad);
      expect(saved[b]?.layout, bTwo);
    });

    test('a remembered layout that lost the project tag is not loaded', () async {
      final (st, a, b) = await twoProjects();
      st.switchProject(a);
      final aQuad = st.newLayout(LayoutPreset.quad);
      st.switchProject(b);
      expect(st.loadedLayout, isNull);
      st.tagLayout(aQuad, a, false);
      st.switchProject(a);
      expect(st.loadedLayout, isNull);
      expect(st.currentKey, '111/a');
    });

    test('全部 and 自由区 each get their last layout back', () async {
      final (st, a, _) = await twoProjects();
      st.select('111/a');
      final all = st.newLayout(LayoutPreset.leftRight);
      st.placeInCell(2, '111/b');
      st.focusCellN(2);
      st.switchFreeZone();
      expect(st.loadedLayout, isNull);
      expect(st.currentKey, '111/c');
      final free = st.newLayout(LayoutPreset.quad);
      st.switchProject(a);
      expect(st.loadedLayout, isNull);
      st.leaveProject();
      expect(st.loadedLayout?.id, all);
      expect(st.focusCell, 2);
      expect(st.currentKey, '111/b');
      st.switchFreeZone();
      expect(st.loadedLayout?.id, free);
      // A remembered layout that has since been deleted: the single stage.
      st.deleteLayout(all);
      st.leaveProject();
      expect(st.loadedLayout, isNull);
      expect(st.positions.freeZone.layout, free);
    });

    test('a session picked outside the project in the single stage takes 全部 and its layout, still on it', () async {
      final (st, a, _) = await twoProjects();
      st.select('111/b');
      final all = st.newLayout(LayoutPreset.leftRight);
      st.switchProject(a);
      expect(st.loadedLayout, isNull);
      st.select('111/c');
      expect(st.currentProject, isNull);
      expect(st.loadedLayout?.id, all);
      expect(st.currentKey, '111/c');
      expect(st.peekKey, '111/c');
    });

    test('a zoomed layout comes back zoomed, an unzoomed one unzoomed', () async {
      final (st, a, b) = await twoProjects();
      st.switchProject(b);
      final bTwo = st.newLayout(LayoutPreset.leftRight);
      st.toggleLayoutZoom();
      expect(st.layoutZoom, isTrue);
      st.switchProject(a);
      expect(st.layoutZoom, isFalse);
      final aQuad = st.newLayout(LayoutPreset.quad);
      expect(st.layoutZoom, isFalse);
      st.switchProject(b);
      expect((st.loadedLayout?.id, st.layoutZoom), (bTwo, true));
      st.toggleLayoutZoom();
      st.switchProject(a);
      expect((st.loadedLayout?.id, st.layoutZoom), (aQuad, false));
      st.toggleLayoutZoom();
      st.switchProject(b);
      expect((st.loadedLayout?.id, st.layoutZoom), (bTwo, false));
      st.switchProject(a);
      expect((st.loadedLayout?.id, st.layoutZoom), (aQuad, true));
    });

    test('a layout picked in 其他 loads with its scope; the one that scope last had opens nothing', () async {
      final (st, a, b) = await twoProjects();
      List<Map<String, dynamic>> opens() => [for (final m in t.sent) if (m['cmd'] == 'open') m];
      st.switchProject(b);
      final bTwo = st.newLayout(LayoutPreset.leftRight);
      st.placeInCell(2, '111/x'); // not open; the device is not seen online yet, so it waits
      st.switchProject(a);
      final picked = st.newLayout(LayoutPreset.quad);
      st.tagLayout(picked, b, true);
      st.tagLayout(picked, a, false);
      st.unloadLayout();
      t.emit({'event': 'presence', 'id': '111', 'online': true});
      await pump();
      expect(opens(), isEmpty);
      expect(st.outsideLayouts.map((l) => l.id), containsAll([bTwo, picked]));
      st.openLayoutOutside(picked);
      expect((st.currentProject, st.loadedLayout?.id, st.overview), (b, picked, false));
      expect(opens(), isEmpty);
      expect(st.positions.of(b).layout, picked);
    });

    test('a load or 不用布局 is written for the scope at once; a layout the app starts with is not 全部\'s', () async {
      final (st, a, _) = await twoProjects();
      st.switchProject(a);
      final quad = st.newLayout(LayoutPreset.quad);
      expect(ProjectPositions.load(data.localDir).byProject[a]?.layout, quad);
      st.unloadLayout();
      expect(ProjectPositions.load(data.localDir).byProject[a]?.layout, isNull);
      st.loadLayout(quad);
      await st.flushLayout();
      // Quit in A with the layout loaded, start again: 全部 with it on the stage (the saved view).
      final again = make();
      expect((again.currentProject, again.loadedLayout?.id), (null, quad));
      again.switchProject(a);
      expect(again.loadedLayout?.id, quad);
      again.leaveProject();
      // 全部 never had a layout of its own: the single stage, and none written down for it.
      expect(again.loadedLayout, isNull);
      expect(again.positions.all.layout, isNull);
      expect(ProjectPositions.load(data.localDir).all.layout, isNull);
    });
  });
}
