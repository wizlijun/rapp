import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/term/files_api.dart';

void main() {
  test('a file of the list says whether it is a folder', () {
    expect(TermFile.fromJson({'addr': 'a', 'path': '/d', 'dir': true})!.dir, isTrue);
    expect(TermFile.fromJson({'addr': 'a', 'path': '/d', 'dir': 'yes'})!.dir, isFalse);
    expect(TermFile.fromJson({'addr': 'a', 'path': '/d'})!.dir, isFalse);
    expect(const TermFile(addr: 'a', path: '/d', dir: true) == const TermFile(addr: 'a', path: '/d'), isFalse);
  });

  group('what is in a folder', () {
    test('its entries in order, and how many more there are', () {
      final l = DirListing.from({
        'ok': true,
        'path': '/w/docs',
        'items': [
          {'name': 'sub', 'path': '/w/docs/sub', 'addr': 'rapp://1/t/w/docs/sub', 'dir': true, 'enter': true},
          {'name': 'a.md', 'path': '/w/docs/a.md', 'addr': 'rapp://1/t/w/docs/a.md', 'size': 3, 'mtime': 5},
        ],
        'more': 2,
      });
      expect(l.path, '/w/docs');
      expect(l.more, 2);
      expect([for (final e in l.entries) (e.name, e.path, e.addr, e.dir, e.enter, e.size, e.mtime)], [
        ('sub', '/w/docs/sub', 'rapp://1/t/w/docs/sub', true, true, null, null),
        ('a.md', '/w/docs/a.md', 'rapp://1/t/w/docs/a.md', false, false, 3, 5),
      ]);
    });

    test('without more there are none; an entry without its name, path or address is left out', () {
      final l = DirListing.from({
        'path': '/w',
        'items': [
          {'name': 'a', 'path': '/w/a'},
          {'name': 'b', 'path': '/w/b', 'addr': 'rapp://b'},
          7,
        ],
      });
      expect(l.more, 0);
      expect([for (final e in l.entries) e.name], ['b']);
    });

    test('a reply without a path or items is a bad one', () {
      for (final m in <Map<String, dynamic>>[
        {'items': []},
        {'path': '/w'},
        {'path': 3, 'items': []},
      ]) {
        expect(() => DirListing.from(m), throwsA(isA<FileError>().having((e) => e.why, 'why', 'bad reply')), reason: '$m');
      }
    });
  });
}
