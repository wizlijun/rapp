import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/workspace_store.dart';

Member m(String k) {
  final i = k.split('/');
  return Member(AppRef(i[0], i[1], i[1]));
}

void main() {
  final ps = [
    Project('a', 'A', [m('111/t1'), m('111/claude')]),
    Project('b', 'B', [m('111/t2'), m('111/claude')], true),
  ];
  test('sessionTags', () {
    expect(sessionTags(ps, '111/claude'), ['a', 'b']);
    expect(sessionTags(ps, '111/t3'), isEmpty);
  });
  test('inScope', () {
    expect(inScope(const Scope.project('a'), ['a', 'b'], ps), isTrue);
    expect(inScope(const Scope.project('a'), ['b'], ps), isFalse);
    expect(inScope(const Scope.freeZone(), [], ps), isTrue);
    expect(inScope(const Scope.freeZone(), ['gone'], ps), isTrue);
    expect(inScope(const Scope.freeZone(), ['a'], ps), isFalse);
    expect(inScope(const Scope.all(), ['a'], ps), isTrue);
  });
  test('自由区 beside projects: the tag, its scope, the count, and its round trip through workspace.json', () {
    final free = [
      Project('a', 'A', [Member(const AppRef('111', 't1', 't1'), '', true)]),
      Project('b', 'B', [Member(const AppRef('111', 't1', 't1'))]),
    ];
    expect(sessionTags(free, '111/t1'), ['a', 'b', freeZoneTag]);
    expect(inScope(const Scope.freeZone(), ['a', freeZoneTag], ps), isTrue);
    expect(inScope(const Scope.project('a'), ['a', freeZoneTag], ps), isTrue);
    expect(inScope(const Scope.project('b'), [freeZoneTag], ps), isFalse);
    expect(tagCount(['a', 'b', freeZoneTag], ps), 3);
    expect(tagCount(['a'], ps), 1);
    expect(tagCount([freeZoneTag], ps), 0, reason: 'in no project it is plain 自由区');
    expect(tagCount(['gone', freeZoneTag], ps), 0);
    expect(scopeFor(['b', freeZoneTag], ps), const Scope.project('b'));
    final back = Workspace.fromJson(Workspace(projects: free).toJson());
    expect([for (final p in back.projects) p.members.single.free], [true, false]);
    // Unset, nothing is written: what older versions wrote reads the same.
    final b = (Workspace(projects: [free[1]]).toJson()['projects'] as List).single as Map;
    expect((b['members'] as List).single, isNot(contains('freeZone')));
  });
  test('recordTags', () {
    expect(recordTags(ps, project: 'a', sessionKey: '111/claude'), ['a']);
    expect(recordTags(ps, project: 'gone', sessionKey: '111/claude'), isEmpty);
    expect(recordTags(ps, project: null, sessionKey: '111/t2'), ['b']);
  });
  test('recordTagger reads a session\'s tags once and agrees with recordTags', () {
    final tags = recordTagger(ps);
    expect(tags('a', '111/claude'), ['a']);
    expect(tags('gone', '111/claude'), isEmpty);
    expect(tags(null, '111/t2'), ['b']);
    expect(tags(null, '111/claude'), recordTags(ps, project: null, sessionKey: '111/claude'));
    expect(identical(tags(null, '111/t2'), tags(null, '111/t2')), isTrue);
  });
  test('splitScope', () {
    final r = splitScope(['t1', 't2', 't3', 'pinned'], const Scope.project('a'), ps,
        (x) => sessionTags(ps, '111/$x'), always: (x) => x == 'pinned');
    expect(r.inside, ['t1', 'pinned']);
    expect(r.outside, ['t2', 't3']);
  });
  test('scopeFor and equality', () {
    expect(scopeFor(['a', 'b'], ps), const Scope.project('b'));
    expect(scopeFor([], ps), const Scope.freeZone());
    expect(const Scope.project('a'), const Scope.project('a'));
    expect(const Scope.project('a').hashCode, const Scope.project('a').hashCode);
    expect(const Scope.all().filters, isFalse);
    expect(const Scope.freeZone().filters, isTrue);
  });
  test('all_projects_tag', () {
    const all = allProjectsTag;
    expect(inScope(const Scope.project('a'), [all], ps), isTrue);
    expect(inScope(const Scope.freeZone(), ['a', all], ps), isTrue);
    expect(inScope(const Scope.all(), [all], ps), isTrue);
    expect(sessionTags(ps, '111/t3', everywhere: {'111/t3'}), [all]);
    expect(sessionTags(ps, '111/claude', everywhere: {'111/claude'}), ['a', 'b', all]);
    expect(hasProject([all], ps), isFalse);
    expect(scopeFor([all], ps), const Scope.freeZone());
    final tag = recordTagger(ps, everywhere: {'111/t3'});
    expect(tag(null, '111/t3'), contains(all));
    expect(tag('a', '111/t3'), ['a']);
  });
}
