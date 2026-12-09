// Which terminal opened which: the order and the words (rapp term spec §7).
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart' show TermBy;
import 'package:rapp/ui/term_tree.dart';

void main() {
  group('nestTerms', () {
    /// [items] as `name` or `name<parent`, all on device d; what comes out as `name:depth`.
    List<String> nest(List<String> items) {
      String name(String x) => x.split('<').first;
      final out = nestTerms(
        items,
        keyOf: (x) => 'd/${name(x)}',
        byOf: (x) => x.contains('<') ? TermBy('d', x.split('<').last, 'n') : null,
      );
      return [for (final (:item, :depth) in out) '${name(item)}:$depth'];
    }

    test('nothing opened by a command: the list as it was', () {
      expect(nest([]), isEmpty);
      expect(nest(['b', 'a', 'c']), ['b:0', 'a:0', 'c:0']);
    });

    test('a parent further down keeps its place and its child comes to it', () {
      expect(nest(['kid<boss', 'x', 'boss', 'y']), ['x:0', 'boss:0', 'kid:1', 'y:0']);
    });

    test('two children keep their order', () {
      expect(nest(['boss', 'x', 'k2<boss', 'k1<boss']), ['boss:0', 'k2:1', 'k1:1', 'x:0']);
    });

    test('a child of a child goes one further in, and no deeper than 2', () {
      expect(nest(['c<b', 'x', 'b<a', 'a']), ['x:0', 'a:0', 'b:1', 'c:2']);
      expect(nest(['a', 'b<a', 'c<b', 'e<d', 'd<c', 'f<a']), ['a:0', 'b:1', 'c:2', 'd:2', 'e:2', 'f:1']);
    });

    test('those that point at each other are all there, once', () {
      expect(nest(['a<b', 'x', 'b<a']), ['a:0', 'b:1', 'x:0']);
      expect(nest(['a<a', 'x']), ['a:0', 'x:0']);
      // One that hangs on a ring, before it in the list.
      expect(nest(['k<a', 'a<b', 'b<a']), ['a:0', 'k:1', 'b:1']);
    });

    test('two devices can have the same key: a child goes to the parent on its own', () {
      const boss = 'term:pty:1796734500T00', kid = 'term:pty:1796734501T00', old = 'term:pty:00000000000000aa';
      final by = {
        'a/$kid': const TermBy('a', boss, 'n'),
        'b/$kid': const TermBy('b', boss, 'n'),
        'b/$old': const TermBy('b', kid, 'n'),
      };
      final out = nestTerms(['b/$old', 'b/$kid', 'a/$kid', 'a/$boss', 'b/$boss'], keyOf: (x) => x, byOf: (x) => by[x]);
      expect([for (final (:item, :depth) in out) '$item:$depth'],
          ['a/$boss:0', 'a/$kid:1', 'b/$boss:0', 'b/$kid:1', 'b/$old:2']);
    });

    test('a parent that is not in the list: nothing moves', () {
      expect(nest(['x', 'kid<gone', 'y']), ['x:0', 'kid:0', 'y:0']);
    });
  });

  test('nestBy: only under a parent on the same device that is not known to be gone', () {
    const by = TermBy('d', 'term:pty:boss', 'boss');
    expect(by.key, 'd/term:pty:boss');
    expect(nestBy(null, device: 'd', parentLives: null), isNull);
    expect(nestBy(by, device: 'd', parentLives: true), same(by));
    expect(nestBy(by, device: 'd', parentLives: null), same(by));
    expect(nestBy(by, device: 'd', parentLives: false), isNull);
    expect(nestBy(by, device: 'e', parentLives: true), isNull);
  });

  test('byWord', () {
    const by = TermBy('d', 'term:pty:boss', 'boss');
    String? word(TermBy? by, {String device = 'd', bool nested = false, bool? lives}) =>
        byWord(by, device: device, nested: nested, parentLives: lives, deviceName: (id) => 'name-$id');
    expect(word(null), isNull);
    expect(word(by, nested: true, lives: true), isNull);
    expect(word(by, device: 'e', lives: true), '由 name-d 的 boss 开的');
    expect(word(by, device: 'e'), '由 name-d 的 boss 开的');
    expect(word(by, device: 'e', lives: false), '原来由 name-d 的 boss 开的');
    expect(word(by, lives: false), '原来由 boss 开的');
    expect(word(by, lives: true), '由 boss 开的');
    expect(word(by), '由 boss 开的');
  });
}
