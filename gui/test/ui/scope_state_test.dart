import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/state/workspace_sync.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late Directory tmp;
  final now = DateTime(2026, 12, 2, 9);

  Future<void> pump() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('scope_state_test');
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
        {'id': '222', 'name': ''},
      ],
    });
    await pump();
  });

  tearDown(() => tmp.deleteSync(recursive: true));

  MainState make() {
    final st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => now);
    addTearDown(st.dispose);
    return st;
  }

  Project project(MainState st, String name, List<String> bundles) {
    final p = st.createProject(name)!;
    for (final b in bundles) {
      st.addMember(p.id, AppRef('111', b, b));
    }
    return p;
  }

  Future<void> open(List<String> bundles) async {
    for (final (i, b) in bundles.indexed) {
      t.emit({'event': 'opened', 'sid': i + 1, 'id': '111', 'app': b, 'path': 'lan'});
    }
    await pump();
  }

  /// A: t1, claude; B: t2, claude; t3 in no project. All four open.
  Future<(MainState, Project, Project)> setup() async {
    final st = make();
    await open(['t1', 't2', 't3', 'claude']);
    final a = project(st, 'A', ['t1', 'claude']);
    final b = project(st, 'B', ['t2', 'claude']);
    return (st, a, b);
  }

  void blockTerm(String id) {
    hub.termLists['111'] = TermList('111', terms: [
      TermRow(id, id, 'claude', null, 1, 0, 0, false, false, ps: const TermPs('blocked', seq: 1)),
    ]);
    hub.notifyListeners();
  }

  test('a device tagged with a project is in that project only, and the tag is saved', () async {
    final (st, a, b) = await setup();
    st.tagDevice('222', a.id, true);
    st.tagDevice('222', a.id, true);
    expect(a.devices, ['222'], reason: 'tagged once');
    expect(st.projectsOfDevice('222'), [a.id]);
    expect(st.deviceInScope('222'), isFalse, reason: '全部');
    st.switchProject(a.id);
    expect(st.deviceInScope('222'), isTrue);
    expect(st.deviceInScope('111'), isFalse);
    st.switchProject(b.id);
    expect(st.deviceInScope('222'), isFalse);
    st.switchFreeZone();
    expect(st.deviceInScope('222'), isFalse, reason: 'tagged with A, not 自由区');
    st.setDeviceFreeZone('222', true);
    expect(st.deviceInScope('222'), isTrue);
    expect(st.projectsOfDevice('222').length, 1);
    expect(st.deviceInFreeZone('222'), isTrue);
    st.switchProject(b.id);
    expect(st.deviceInScope('222'), isFalse);
    final saved = WorkspaceDoc(deviceDir: () => null, sharedDir: () => DataDir(tmp.path).sharedDir).workspace;
    expect(saved.projects.firstWhere((p) => p.id == a.id).devices, ['222']);
    expect(saved.freeZoneDevices, ['222']);
    st.setDeviceFreeZone('222', false);
    expect(st.deviceInFreeZone('222'), isFalse);
    st.tagDevice('222', a.id, false);
    expect(st.projectsOfDevice('222'), isEmpty);
    st.tagDevice('222', 'nope', true);
    expect(st.projectsOfDevice('222'), isEmpty);
  });

  test('scope follows currentProject / freeZone; the epoch and the notifier move on a real change only', () async {
    final (st, a, b) = await setup();
    expect(st.scope, const Scope.all());
    final seen = <Scope>[];
    st.scopeChanges.addListener(() => seen.add(st.scopeChanges.value));
    final e0 = st.scopeEpoch;
    st.switchProject(a.id);
    expect(st.scope, Scope.project(a.id));
    expect(st.scopeEpoch, e0 + 1);
    expect(st.scopeChanges.value, Scope.project(a.id));
    st.switchProject(a.id);
    expect(st.scopeEpoch, e0 + 1);
    // A to B is one change, not two (no 全部 in between).
    st.switchProject(b.id);
    expect(st.scopeEpoch, e0 + 2);
    expect(seen, [Scope.project(a.id), Scope.project(b.id)]);
    st.switchFreeZone();
    expect(st.scope, const Scope.freeZone());
    expect(st.scopeEpoch, e0 + 3);
    st.leaveProject();
    expect(st.scope, const Scope.all());
    expect(st.scopeEpoch, e0 + 4);
    st.leaveProject();
    expect(st.scopeEpoch, e0 + 4);
    st.switchProject(a.id);
    st.deleteProject(a.id);
    expect(st.scope, const Scope.all());
    expect(st.scopeEpoch, e0 + 6);
    expect(st.scopeChanges.value, const Scope.all());
  });

  test('a session outside the project takes the scope to 全部', () async {
    final (st, a, _) = await setup();
    st.switchProject(a.id);
    final e = st.scopeEpoch;
    st.select('111/t3');
    expect(st.scope, const Scope.all());
    expect(st.scopeEpoch, e + 1);
    expect(st.scopeChanges.value, const Scope.all());
  });

  test('tags of sessions and needs', () async {
    final (st, a, b) = await setup();
    expect(st.tagsOfSession('111/claude'), [a.id, b.id]);
    expect(st.tagsOfSession('111/t3'), isEmpty);
    blockTerm('t2');
    final n = st.needs.singleWhere((n) => n.kind == NeedKind.terminal);
    expect(st.tagsOfNeed(n), [b.id]);
    t.emit({'event': 'presence', 'id': '222', 'online': true});
    t.emit({'event': 'presence', 'id': '222', 'online': false});
    await pump();
    final d = st.needs.singleWhere((n) => n.kind == NeedKind.device);
    expect(st.tagsOfNeed(d), isNull);
  });

  test('needs split by scope; device needs stay inside everywhere', () async {
    final (st, a, b) = await setup();
    blockTerm('t2');
    t.emit({'event': 'presence', 'id': '222', 'online': true});
    t.emit({'event': 'presence', 'id': '222', 'online': false});
    await pump();
    final term = st.needs.singleWhere((n) => n.kind == NeedKind.terminal);
    final dev = st.needs.singleWhere((n) => n.kind == NeedKind.device);
    // 全部: everything inside, nothing outside.
    expect(st.scopedNeeds.map((n) => n.target), st.needs.map((n) => n.target));
    expect(st.outsideNeeds, isEmpty);
    expect(st.othersWaiting, isFalse);
    st.switchProject(a.id);
    expect(st.scopedNeeds.map((n) => n.target), [dev.target]);
    expect(st.outsideNeeds.map((n) => n.target), [term.target]);
    expect(st.needInScope(term), isFalse);
    expect(st.needInScope(dev), isTrue);
    expect(st.othersWaiting, isTrue);
    expect(st.projectWaiting(b.id), isTrue);
    expect(st.projectWaiting(a.id), isFalse);
    expect(st.freeZoneWaiting, isFalse);
    expect(st.needs, hasLength(2));
    expect(st.needCount, 2);
    st.switchProject(b.id);
    expect(st.scopedNeeds.map((n) => n.target), containsAll([dev.target, term.target]));
    expect(st.othersWaiting, isFalse);
    st.switchFreeZone();
    expect(st.scopedNeeds.map((n) => n.target), [dev.target]);
    expect(st.othersWaiting, isTrue);
  });

  test('a need in no project waits in 自由区', () async {
    final (st, a, _) = await setup();
    blockTerm('t3');
    expect(st.freeZoneWaiting, isTrue);
    expect(st.projectWaiting(a.id), isFalse);
    st.switchFreeZone();
    expect(st.scopedNeeds, hasLength(1));
    expect(st.othersWaiting, isFalse);
  });

  test('openOutside switches to the session\'s project, or 自由区, and stops on it', () async {
    final (st, a, b) = await setup();
    st.switchProject(a.id);
    st.openOutside('111/t2');
    expect(st.scope, Scope.project(b.id));
    expect(st.currentKey, '111/t2');
    expect(st.previousProject, a.id);
    expect(st.positions.of(b.id).last, '111/t2');
    st.openOutside('111/t3');
    expect(st.scope, const Scope.freeZone());
    expect(st.currentKey, '111/t3');
  });

  test('goToNeed outside the scope switches to it first', () async {
    final (st, a, b) = await setup();
    blockTerm('t2');
    st.switchProject(a.id);
    final n = st.needs.singleWhere((n) => n.kind == NeedKind.terminal);
    st.goToNeed(n);
    await pump();
    expect(st.scope, Scope.project(b.id));
    expect(st.currentKey, '111/t2');
    expect(st.previousProject, a.id);
    expect(st.overview, isFalse);
  });

  test('switching project or scope lands on overview; opening an outside session or layout stays on stage', () async {
    final (st, a, b) = await setup();
    st.select('111/t1');
    expect(st.overview, isFalse);

    st.showPanel(PanelTab.projects);
    st.switchProject(a.id);
    expect((st.overview, st.panel, st.logs), (true, null, false));

    st.select('111/t1');
    expect(st.overview, isFalse);
    st.openLogs();
    st.switchProject(b.id);
    expect((st.overview, st.panel, st.logs), (true, null, false));

    st.select('111/t2');
    expect(st.overview, isFalse);
    st.backToPreviousProject();
    expect((st.currentProject, st.overview), (a.id, true));

    st.select('111/t1');
    expect(st.overview, isFalse);
    st.switchFreeZone();
    expect((st.freeZone, st.overview), (true, true));

    st.select('111/t3');
    expect(st.overview, isFalse);
    st.leaveProject();
    expect((st.scope, st.overview), (const Scope.all(), true));

    // Picking a session from 其他 takes its scope and goes to the stage, not overview.
    st.switchProject(a.id);
    expect(st.overview, isTrue);
    st.openOutside('111/t2');
    expect((st.scope, st.currentKey, st.overview), (Scope.project(b.id), '111/t2', false));
  });

  test('new sessions and copied layouts created under a project scope default to that project', () async {
    final (st, a, b) = await setup();
    // Prepare hub responses for creating and opening a new terminal.
    hub.termLists['111'] = TermList('111', terms: const [], hosts: const [
      TermHost(null, launchers: ['Terminal']),
    ]);
    t.onSend = (cmd) {
      final req = cmd['req'];
      switch (cmd['cmd']) {
        case 'open_term':
          t.emit({'event': 'term_opened', 'req': req, 'id': '111', 'term': 'term:pty:new1'});
        case 'terms':
          t.emit({
            'event': 'terms',
            'req': req,
            'id': '111',
            'terms': [
              {'id': 'term:pty:new1', 'name': 'zsh', 'activity': 1, 'dead': false},
            ],
            'hosts': [
              {'launchers': ['Terminal']},
            ],
          });
        case 'open':
          t.emit({'event': 'opened', 'req': req, 'sid': 99, 'id': cmd['id'], 'app': cmd['app'], 'path': 'lan'});
      }
    };

    // In project A: a newly created terminal joins project A and stays in project A.
    st.switchProject(a.id);
    await st.openText('111');
    await pump();
    await pump();
    expect(st.tagsOfSession('111/term:pty:new1'), [a.id]);
    expect(st.currentProject, a.id);

    // Switching to an already-open session outside A does NOT add it to A.
    await st.openOrSwitch('111', 't2', 't2');
    expect(st.tagsOfSession('111/t2'), [b.id]);

    // In project A: a new layout and a layout copied from B both get project A.
    st.switchProject(b.id);
    final bLayout = st.newLayout(LayoutPreset.leftRight);
    expect(st.panes.layouts.firstWhere((l) => l.id == bLayout).projects, [b.id]);

    st.switchProject(a.id);
    final aLayout = st.newLayout(LayoutPreset.quad);
    expect(st.panes.layouts.firstWhere((l) => l.id == aLayout).projects, [a.id]);
    final copied = st.copyLayout(bLayout);
    expect(st.panes.layouts.firstWhere((l) => l.id == copied).projects, containsAll([b.id, a.id]));
  });

  group('all projects', () {
    const t3 = AppRef('111', 't3', 't3');

    test('everywhere_session_in_every_scope', () async {
      final (st, a, b) = await setup();
      st.setEverywhere('111/t3', true, app: t3);
      final c = st.createProject('C')!;
      bool inside() => st.splitByScope(st.listed, (e) => e.key).inside.any((e) => e.key == '111/t3');
      for (final go in <void Function()>[
        () => st.switchProject(a.id),
        () => st.switchProject(c.id),
        st.switchFreeZone,
        st.leaveProject,
      ]) {
        go();
        expect(inside(), isTrue);
      }
      expect(st.isEverywhere('111/t3'), isTrue);
      expect(make().isEverywhere('111/t3'), isTrue, reason: 'read back from the data dir');
      st.setEverywhere('111/t3', false);
      expect(st.isEverywhere('111/t3'), isFalse);
      st.switchProject(a.id);
      expect(inside(), isFalse);
      st.switchFreeZone();
      expect(inside(), isTrue);
      expect(st.projectsOf('111/t3'), isEmpty);
      expect(b.id, isNotEmpty);
    });

    test('stale_everywhere_adds_nothing', () async {
      final (st, _, _) = await setup();
      st.setEverywhere('111/gone', true, app: const AppRef('111', 'gone', 'gone'));
      expect(st.listed.any((e) => e.key == '111/gone'), isFalse);
    });

    test('everywhere_layout', () async {
      final (st, a, b) = await setup();
      st.switchProject(a.id);
      final id = st.newLayout(LayoutPreset.leftRight);
      st.setEverywhere('layout:$id', true);
      expect(st.layoutsInOrder.firstWhere((l) => l.id == id).projects, [a.id, allProjectsTag]);
      st.switchProject(b.id);
      expect(st.scopedLayouts.any((l) => l.id == id), isTrue);
      st.setEverywhere('layout:$id', false);
      expect(st.layoutsInOrder.firstWhere((l) => l.id == id).projects, [a.id]);
    });

    test('everywhere_device', () async {
      final (st, _, b) = await setup();
      st.setDeviceEverywhere('222', true);
      st.switchProject(b.id);
      expect(st.deviceInScope('222'), isTrue);
      st.switchFreeZone();
      expect(st.deviceInScope('222'), isTrue);
      expect(st.projectsOfDevice('222'), isEmpty);
      final saved = WorkspaceDoc(deviceDir: () => null, sharedDir: () => DataDir(tmp.path).sharedDir).workspace;
      expect(saved.everywhereDevices, ['222']);
      st.setDeviceEverywhere('222', false);
      expect(st.deviceInScope('222'), isFalse);
    });

    test('open_everywhere_not_tagged', () async {
      final (st, a, _) = await setup();
      st.setEverywhere('111/notes', true, app: const AppRef('111', 'notes', 'notes'));
      st.switchProject(a.id);
      unawaited(st.openFavorite(const AppRef('111', 'notes', 'notes')));
      await pump();
      expect(st.entryOfKey('111/notes'), isNotNull, reason: 'it opened');
      expect(st.projectsOf('111/notes'), isEmpty);
    });
  });
}
