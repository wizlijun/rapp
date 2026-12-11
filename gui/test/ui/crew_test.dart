import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/crew.dart';

TermRow r(String id, {String? by, bool host = false, bool dead = false, String dev = 'A', TermPs? ps}) =>
    TermRow(id, id, 'zsh', null, 1, 0, 1, dead, false,
        hostAgent: host, by: by == null ? null : TermBy(dev, by, by), ps: ps);

void main() {
  final host = r('h', host: true);
  test('direct, grandchild, someone else\'s, cycle', () {
    final rows = [host, r('a', by: 'h'), r('b', by: 'a'), r('c'), r('d', by: 'c'), r('x', by: 'y'), r('y', by: 'x')];
    bool crew(String id) => isCrew(rows.firstWhere((e) => e.id == id), rows, 'A');
    expect(crew('a'), isTrue);
    expect(crew('b'), isTrue);
    expect(crew('c'), isFalse);
    expect(crew('d'), isFalse);
    expect(crew('x'), isFalse);
    expect(crew('h'), isFalse);
  });
  test('a dead Host, another device, and a chain over 8 steps make nobody a 小弟', () {
    final dead = [r('h', host: true, dead: true), r('a', by: 'h')];
    expect(isCrew(dead[1], dead, 'A'), isFalse);
    final other = [host, r('a', by: 'h', dev: 'B')];
    expect(isCrew(other[1], other, 'A'), isFalse);
    final long = [host, for (var i = 0; i < 10; i++) r('n$i', by: i == 0 ? 'h' : 'n${i - 1}')];
    expect(isCrew(long[8], long, 'A'), isTrue);
    expect(isCrew(long[9], long, 'A'), isFalse);
  });
  test('isAskLike', () {
    expect(isAskLike(const TermPs('blocked')), isFalse);
    expect(isAskLike(const TermPs('blocked', app: 'rapp')), isTrue);
    expect(isAskLike(const TermPs('blocked', ask: TermAsk('command', 'ls'))), isTrue);
    for (final k in ['permission', 'question', 'auth']) {
      expect(isAskLike(TermPs('blocked', kind: k)), isTrue);
    }
    expect(isAskLike(const TermPs('blocked', kind: 'other')), isFalse);
  });
}
