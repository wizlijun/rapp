// Which cards show and which fold (plan 2026-12-04-rapp-overview-fold-attention).
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/card_memory.dart';

void main() {
  List<String> ks(int n) => [for (var i = 1; i <= n; i++) 'k$i'];

  group('planColumn', () {
    test('with nothing that matters: the first 6 by when they appeared, the rest fold', () {
      final p = planColumn(keys: ks(8), matters: (_) => false, wasShown: const [], mayShrink: true, first: (_) => 0);
      expect(p.shown, ks(6));
      expect(p.folded, ['k7', 'k8']);
    });

    test('everything that matters shows, past 6 too; only the rest fold', () {
      final hot = {'k7', 'k8', 'k1'};
      final p = planColumn(keys: ks(9), matters: hot.contains, wasShown: const [], mayShrink: true, first: (_) => 0);
      expect(p.shown, ['k1', 'k7', 'k8', 'k2', 'k3', 'k4']);
      expect(p.folded, ['k5', 'k6', 'k9']);
      final all = planColumn(keys: ks(9), matters: (_) => true, wasShown: const [], mayShrink: true, first: (_) => 0);
      expect(all.shown, ks(9));
      expect(all.folded, isEmpty);
    });

    test('what showed keeps its order; one that comes to matter goes at the end', () {
      final p = planColumn(
          keys: ks(8),
          matters: (k) => k == 'k8',
          wasShown: ['k3', 'k1', 'k2', 'k4', 'k5', 'k6'],
          mayShrink: false,
          first: (_) => 0);
      expect(p.shown, ['k3', 'k1', 'k2', 'k4', 'k5', 'k6', 'k8']);
      expect(p.folded, ['k7']);
    });

    test('while looked at nothing leaves; when it comes back what no longer matters folds', () {
      final was = ['k1', 'k2', 'k3', 'k4', 'k5', 'k6', 'k8'];
      final held = planColumn(keys: ks(8), matters: (_) => false, wasShown: was, mayShrink: false, first: (_) => 0);
      expect(held.shown, was);
      final back = planColumn(keys: ks(8), matters: (_) => false, wasShown: was, mayShrink: true, first: (_) => 0);
      expect(back.shown, ks(6), reason: 'the first 6 still fill, in their places');
      expect(back.folded, ['k7', 'k8']);
    });

    test('a gone card leaves at once and the others close up; a new one fills at the end', () {
      final p = planColumn(
          keys: ['k1', 'k3', 'k4', 'k5', 'k6', 'k7', 'k9'],
          matters: (_) => false,
          wasShown: ks(6),
          mayShrink: false,
          first: (k) => k == 'k9' ? 5 : 0);
      expect(p.shown, ['k1', 'k3', 'k4', 'k5', 'k6', 'k7']);
      expect(p.folded, ['k9']);
    });

    test('folded ones and newcomers go by when they first appeared', () {
      final first = {'a': 3, 'b': 1, 'c': 2};
      final p = planColumn(
          keys: ['a', 'b', 'c'], matters: (_) => false, wasShown: const [], mayShrink: true, first: (k) => first[k]!, floor: 1);
      expect(p.shown, ['b']);
      expect(p.folded, ['c', 'a']);
    });
  });

  group('CardMemory', () {
    late Directory tmp;
    setUp(() => tmp = Directory.systemTemp.createTempSync('card_memory_test'));
    tearDown(() => tmp.deleteSync(recursive: true));

    test('looked at within 24 hours counts as recent', () {
      final m = CardMemory(dir: () => tmp.path);
      const t = 1000000000000;
      m.noteViewed('d/a', t);
      expect(m.viewedRecently('d/a', t + const Duration(hours: 23).inMilliseconds), isTrue);
      expect(m.viewedRecently('d/a', t + const Duration(hours: 25).inMilliseconds), isFalse);
      expect(m.viewedRecently('d/b', t), isFalse);
    });

    test('the shown order and what was looked at survive a restart', () {
      const t = 1000000000000;
      final m = CardMemory(dir: () => tmp.path);
      m.plan(['a', 'b'], matters: (_) => false, mayShrink: true, now: t);
      m.plan(['a', 'b', 'c'], matters: (k) => k == 'c', mayShrink: false, now: t + 10);
      m.noteViewed('b', t + 20);
      final again = CardMemory(dir: () => tmp.path);
      final p = again.plan(['c', 'b', 'a'], matters: (_) => true, mayShrink: true, now: t + 30);
      expect(p.shown, ['a', 'b', 'c']);
      expect(again.viewedRecently('b', t + 30), isTrue);
    });

    test('a card gone for 7 days is forgotten', () {
      const t = 1000000000000;
      final m = CardMemory(dir: () => tmp.path);
      m.plan(['a', 'b'], matters: (_) => false, mayShrink: true, now: t);
      m.plan(['b'], matters: (_) => false, mayShrink: true, now: t + const Duration(days: 8).inMilliseconds);
      expect(m['a'], isNull);
      expect(m['b'], isNotNull);
    });

    test('an unreadable file starts empty', () {
      File('${tmp.path}/${CardMemory.file}').writeAsStringSync('{nope');
      final m = CardMemory(dir: () => tmp.path);
      expect(m['a'], isNull);
      m.noteViewed('a', 1);
      expect(m['a']?.viewed, 1);
    });
  });
}
