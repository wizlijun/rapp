// SF-261217-04: a terminal a program opened (the Host's, its 小弟's) goes into the project whose context repo holds its
// directory, or into none, and then not into 自由区 either: only 全部. A person's own placing is left alone.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/state/keyed_doc.dart';
import 'package:rapp/state/workspace_sync.dart';
import 'package:rapp/ui/auto_project.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/project_tags.dart' show projectsSummary;
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';

const host = TermBy('111', 'term:pty:host', 'Host');

TermRow row(String id, {TermBy? by = host, List<String> projects = const [], bool hostAgent = false, bool dead = false}) =>
    TermRow(id, id, 'claude', null, 1, 0, 0, dead, false, by: by, projects: projects, hostAgent: hostAgent);

void main() {
  group('the rule', () {
    final a = Project('A', 'a'), b = Project('B', 'b');

    test('one known project settles it; a gone one does not count', () {
      expect(ruleProject(['A'], [a, b]), 'A');
      expect(ruleProject(['gone', 'B'], [a, b]), 'B');
      expect(ruleProject(['gone'], [a, b]), isNull);
      expect(ruleProject([], [a, b], openerTags: ['A']), isNull, reason: 'the opener alone says nothing of the directory');
    });

    test('of several sharing the directory, the one the opener is in', () {
      expect(ruleProject(['A', 'B'], [a, b], openerTags: ['B']), 'B');
      expect(ruleProject(['A', 'B'], [a, b]), isNull);
      expect(ruleProject(['A', 'B'], [a, b], openerTags: ['A', 'B']), isNull);
    });

    test('only terminals a program opened, alive, not the Host itself', () {
      expect(placedByRule(row('term:pty:x')), isTrue);
      expect(placedByRule(row('term:pty:x', by: null)), isFalse, reason: 'a person opened it');
      expect(placedByRule(row('term:pty:x', hostAgent: true)), isFalse);
      expect(placedByRule(row('term:pty:x', dead: true)), isFalse);
    });

    test('placements skip members, 所有项目 and what a person placed', () {
      final w = Workspace(projects: [Project('A', 'a', [Member(const AppRef('111', 'term:pty:m', 'm'))]), Project('B', 'b')]);
      w.everywhere.add(const AppRef('111', 'term:pty:e', 'e'));
      w.byHand.add(const AppRef('111', 'term:pty:h', 'h'));
      final got = rulePlacements(w, {
        '111': [
          for (final id in ['m', 'e', 'h', 'new', 'none']) row('term:pty:$id', projects: id == 'none' ? const [] : const ['B']),
          row('term:pty:me', by: null, projects: const ['B']),
        ],
      }, nameOf: (r) => r.name);
      expect([for (final p in got) (p.projectId, p.app.key)], [('B', '111/term:pty:new')]);
    });

    test('a card the rule left out is in 全部 only', () {
      final ps = [a, b];
      expect(inScope(const Scope.all(), const [unplacedTag], ps), isTrue);
      expect(inScope(const Scope.freeZone(), const [unplacedTag], ps), isFalse);
      expect(inScope(const Scope.project('A'), const [unplacedTag], ps), isFalse);
      expect(inScope(const Scope.freeZone(), const [], ps), isTrue, reason: 'one a person left in no project still is');
      expect(scopeFor(const [unplacedTag], ps), const Scope.all());
      expect(projectsSummary(const [unplacedTag], ps), '没选项目');
      expect(projectsSummary(const [], ps), '自由区');
      expect(withLeftOut(const [], 'k', (_) => true), [unplacedTag]);
      expect(withLeftOut(const ['A'], 'k', (_) => true), ['A']);
    });

    test('what a person placed is synced and read back', () {
      final w = Workspace(byHand: [const AppRef('111', 'term:pty:h', 'h')]);
      final items = workspaceItems(w);
      expect(items.map((e) => e.key), contains('u:111/term:pty:h'));
      final d = KeyedDoc();
      for (final e in items) {
        d.items[e.key] = KeyedItem(1, e.value);
        d.order.add(e.key);
      }
      expect(workspaceOf(d).byHand.map((a) => a.key), ['111/term:pty:h']);
    });

    test('a device list carries the projects', () {
      final l = termListFromJson({
        'id': '111',
        'terms': [
          {'id': 'term:pty:a', 'name': 'a', 'projects': ['A', 3, '']},
          {'id': 'term:pty:b', 'name': 'b'},
        ],
      }, '111');
      expect(l.terms.map((r) => r.projects), [
        ['A'],
        <String>[],
      ]);
    });
  });

  group('in the app', () {
    late FakeTransport t;
    late HubClient hub;
    late Directory tmp;
    Future<void> pump() => Future<void>.delayed(Duration.zero);

    setUp(() async {
      tmp = Directory.systemTemp.createTempSync('auto_project_test');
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

    tearDown(() => tmp.deleteSync(recursive: true));

    MainState make() {
      final st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => DateTime(2026, 12, 17, 9));
      addTearDown(st.dispose);
      return st;
    }

    void list(List<TermRow> rows) {
      hub.termLists['111'] = TermList('111', terms: [row('term:pty:host', by: null, hostAgent: true), ...rows]);
      hub.notifyListeners();
    }

    bool inFree(MainState st, String key) => inScope(const Scope.freeZone(), st.tagsOfSession(key), st.projects);

    test('a terminal opened in a project repo goes into that project, and stays there', () async {
      final st = make();
      final a = st.createProject('rapp')!;
      list([row('term:pty:w', projects: [a.id])]);
      expect(st.tagsOfSession('111/term:pty:w'), [a.id]);
      expect(a.members.single.app.key, '111/term:pty:w');
      expect(inFree(st, '111/term:pty:w'), isFalse);
      // Its program goes elsewhere later: it stays.
      list([row('term:pty:w')]);
      expect(st.tagsOfSession('111/term:pty:w'), [a.id]);
    });

    test('opened elsewhere: no project and not 自由区, only 全部; once the repo is recorded it goes in', () async {
      final st = make();
      final a = st.createProject('rapp')!;
      list([row('term:pty:w')]);
      expect(st.tagsOfSession('111/term:pty:w'), [unplacedTag]);
      expect(inFree(st, '111/term:pty:w'), isFalse);
      expect(inScope(const Scope.all(), st.tagsOfSession('111/term:pty:w'), st.projects), isTrue);
      expect(a.members, isEmpty);
      expect(st.workspace.byHand, isEmpty, reason: 'nothing is stored for it');
      // A person's own terminal in no project is in 自由区 as before.
      list([row('term:pty:w'), row('term:pty:mine', by: null)]);
      expect(inFree(st, '111/term:pty:mine'), isTrue);
      list([row('term:pty:w', projects: [a.id])]);
      expect(st.tagsOfSession('111/term:pty:w'), [a.id]);
    });

    test('of two projects sharing the repo, the one its opener is in; else none', () async {
      final st = make();
      final a = st.createProject('A')!, b = st.createProject('B')!;
      list([row('term:pty:w', projects: [a.id, b.id])]);
      expect(st.tagsOfSession('111/term:pty:w'), [unplacedTag]);
      st.addMember(b.id, const AppRef('111', 'term:pty:host', 'Host'));
      list([row('term:pty:w', projects: [a.id, b.id])]);
      expect(st.tagsOfSession('111/term:pty:w'), [b.id]);
    });

    test('what a person placed is left alone', () async {
      final st = make();
      final a = st.createProject('A')!, b = st.createProject('B')!;
      // Put into B by hand before the rule saw it.
      st.addMember(b.id, const AppRef('111', 'term:pty:b', 'b'));
      // One the rule left out, ticked into 自由区 by hand.
      list([row('term:pty:b', projects: [a.id]), row('term:pty:f')]);
      expect(st.tagsOfSession('111/term:pty:b'), [b.id]);
      st.setSessionFreeZone('111/term:pty:f', true);
      expect(inFree(st, '111/term:pty:f'), isTrue);
      // One the rule put into A, taken out of it by hand.
      list([row('term:pty:b', projects: [a.id]), row('term:pty:f', projects: [a.id]), row('term:pty:u', projects: [a.id])]);
      expect(st.tagsOfSession('111/term:pty:u'), [a.id]);
      st.tagSession('111/term:pty:u', const AppRef('111', 'term:pty:u', 'u'), a.id, false);
      list([row('term:pty:b', projects: [a.id]), row('term:pty:f', projects: [a.id]), row('term:pty:u', projects: [a.id])]);
      expect(st.tagsOfSession('111/term:pty:b'), [b.id]);
      expect(st.tagsOfSession('111/term:pty:f'), isEmpty);
      expect(inFree(st, '111/term:pty:f'), isTrue);
      expect(st.tagsOfSession('111/term:pty:u'), isEmpty);
      expect(inFree(st, '111/term:pty:u'), isTrue);
      // b's membership keeps it (placed before its device listed it: nothing more to note); f and u are noted.
      expect(st.workspace.byHand.map((x) => x.key), ['111/term:pty:f', '111/term:pty:u']);
    });

    test('ones already in 自由区 from before are put right', () async {
      final st = make();
      final a = st.createProject('rapp')!;
      // Before the device's list says where they work, they read as before: in no project, so 自由区.
      expect(inFree(st, '111/term:pty:in'), isTrue);
      expect(inFree(st, '111/term:pty:out'), isTrue);
      list([row('term:pty:in', projects: [a.id]), row('term:pty:out')]);
      expect(st.tagsOfSession('111/term:pty:in'), [a.id]);
      expect(inFree(st, '111/term:pty:in'), isFalse);
      expect(inFree(st, '111/term:pty:out'), isFalse);
    });

    test('a terminal opened on another device goes by that device\'s repos', () async {
      final st = make();
      final a = st.createProject('rapp')!;
      hub.termLists['222'] = TermList('222', terms: [row('term:pty:far', projects: [a.id])]);
      list(const []);
      expect(st.tagsOfSession('222/term:pty:far'), [a.id]);
    });
  });
}
