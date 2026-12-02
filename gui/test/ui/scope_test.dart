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
}
