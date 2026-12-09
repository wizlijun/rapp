// The files kept here from other devices, on a real directory (session-resources spec §6.5, §16).
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/files/came.dart';
import 'package:rapp/files/from_store.dart';

void main() {
  late Directory tmp;
  late String from;
  late FromStore store;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('from_store_test');
    from = [tmp.path, 'data', 'files', 'from'].join(Platform.pathSeparator);
    store = FromStore([tmp.path, 'data'].join(Platform.pathSeparator));
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  String at(String rel) => [from, ...rel.split('/')].join(Platform.pathSeparator);
  File put(String rel, [String text = 'x']) => File(at(rel))
    ..createSync(recursive: true)
    ..writeAsStringSync(text);
  Future<Map<String, String?>> sources() async => {for (final f in await store.list()) f.path: f.source};

  test('where a file came from is told by its place', () async {
    expect(await store.list(), isEmpty);
    expect(await store.bytes(), 0);
    final want = {
      '123456789/tmp/a.md': '/tmp/a.md',
      '123456789/a': '/a',
      '123456789/C/a/b.md': r'C:\a\b.md',
      '123456789/w/a.md': '/w/a.md',
      '123456789/20261209/x.png': null,
      // A directory of that name on the other device.
      '123456789/20261209/d/x.png': '/20261209/d/x.png',
      '123456789/20261309/x.png': '/20261309/x.png',
      '123456789/20260230/x.png': '/20260230/x.png',
    };
    for (final rel in want.keys) {
      put(rel);
    }
    put('987654321/20261209', 'a file of that name');
    expect(await sources(), {for (final e in want.entries) at(e.key): e.value, at('987654321/20261209'): '/20261209'});
  });

  test('size, device and when it was got, which is not the time of the source', () async {
    final f = put('123456789/tmp/a.md', 'hello');
    f.setLastModifiedSync(DateTime(2020));
    final got = (await store.list()).single;
    expect((got.device, got.name, got.size), ('123456789', 'a.md', 5));
    expect(got.at.difference(DateTime.now()).abs(), lessThan(const Duration(minutes: 1)));
  });

  group('when a copy came', () {
    // On Windows Dart's FileStat.changed has 1-second resolution.
    Future<void> step() => Future<void>.delayed(
        Platform.isWindows ? const Duration(milliseconds: 1100) : const Duration(milliseconds: 30));

    // As the system does with a file it opens.
    test('stays when an attribute is written', () async {
      final f = put('123456789/tmp/a.md');
      f.setLastModifiedSync(DateTime(2020));
      final came = (await store.list()).single.at;
      expect(cameAt(f.path), came);
      await step();
      expect(Process.runSync('/usr/bin/xattr', ['-w', 'rapp.test', '1', f.path]).exitCode, 0);
      expect((await store.list()).single.at, came);
      expect(cameAt(f.path), came);
    }, skip: !Platform.isMacOS);

    test('is newer for a newer version in its place', () async {
      final f = put('123456789/tmp/a.md'), came = cameAt(f.path);
      await step();
      put('123456789/tmp/a.md.rapp-part', 'new').renameSync(f.path);
      expect(cameAt(f.path).isAfter(came), isTrue);
      expect((await store.list()).single.at, cameAt(f.path));
    });

    test('is the change time where there is no other', () {
      expect(cameAt('/dev/null'), FileStat.statSync('/dev/null').changed);
    }, skip: !Platform.isMacOS);
  });

  test('no parts, nothing of the Finder, nothing beside the devices', () async {
    put('123456789/tmp/a.md');
    put('123456789/tmp/b.md.rapp-part', 'half');
    put('123456789/tmp/.DS_Store');
    put('stray');
    expect((await sources()).values, ['/tmp/a.md']);
    expect(await store.bytes(), 7, reason: 'what is on the disk, parts too');
  });

  test('companions of documents are not listed, but count and are cleared', () async {
    put('123456789/t/a.md');
    for (final rel in [
      'd/rapp/files/cards/t/a.md.card.md',
      'd/rapp/files/cards/t/a.md.toc.md',
      'C/u/rapp/files/cards/C/t/a.md.card.md',
    ]) {
      put('123456789/$rel');
    }
    // Someone's own files.
    final own = ['t/a.md.card.md', 'd/files/cards/t/a.md', 'd/myfiles/cards/a.toc.md', '20261209/a.card.md'];
    for (final rel in own) {
      put('123456789/$rel');
    }
    expect((await sources()).keys, unorderedEquals([at('123456789/t/a.md'), for (final rel in own) at('123456789/$rel')]));
    expect(await store.bytes(), 8);
    expect(await store.clear(), (freed: 8, left: false));
  });

  test('links are neither listed nor followed, and nothing is deleted through one', () async {
    final out = Directory('${tmp.path}/out')..createSync();
    final mine = File('${out.path}/mine.txt')..writeAsStringSync('mine');
    put('123456789/tmp/a.md');
    Link(at('123456789/tmp/file')).createSync(mine.path);
    Link(at('123456789/dir')).createSync(out.path);
    Link(at('987654321')).createSync(out.path);
    expect((await sources()).values, ['/tmp/a.md']);
    expect(await store.bytes(), 1);
    for (final rel in ['123456789/tmp/file', '123456789/dir/mine.txt', '987654321/mine.txt', '../../../out/mine.txt']) {
      final f = FromFile(device: '123456789', path: at(rel), source: '/x', at: DateTime.now(), size: 4);
      expect(await store.delete(f), isFalse, reason: rel);
    }
    expect(await store.delete(FromFile(device: '1', path: mine.path, source: '/x', at: DateTime.now(), size: 4)), isFalse);
    expect(await store.clear(), (freed: 1, left: false));
    expect(mine.readAsStringSync(), 'mine');

    Directory(from).deleteSync(recursive: true);
    Link(from).createSync(tmp.path);
    expect(await store.list(), isEmpty);
    expect(await store.clear(), (freed: 0, left: false));
    expect(mine.readAsStringSync(), 'mine');
  }, skip: Platform.isWindows);

  test('a directory that goes while it is listed is skipped', () {
    for (final id in ['1', '2', '3']) {
      put('$id/tmp/a.md');
    }
    final seen = <String>[];
    for (final e in below(from)) {
      if (e is! File) continue;
      if (seen.isEmpty) {
        for (final id in ['1', '2', '3']) {
          if (!e.path.startsWith(at(id))) Directory(at(id)).deleteSync(recursive: true);
        }
      }
      seen.add(e.path);
    }
    expect(seen, hasLength(1));
  });

  test('a deleted file takes the directories with it that it leaves empty', () async {
    put('123456789/w/docs/img/a.png');
    put('123456789/w/docs/img/.DS_Store');
    put('123456789/w/b.md');
    FromFile named(List<FromFile> l, String name) => l.singleWhere((f) => f.name == name);
    final l = await store.list();
    expect(await store.delete(named(l, 'a.png')), isTrue);
    expect(Directory(at('123456789/w/docs')).existsSync(), isFalse);
    expect(File(at('123456789/w/b.md')).existsSync(), isTrue);
    expect(await store.delete(named(l, 'a.png')), isTrue, reason: 'it is gone, which is what was wanted');
    expect(await store.delete(named(l, 'b.md')), isTrue);
    expect(Directory(at('123456789')).existsSync(), isFalse);
    expect(Directory(from).existsSync(), isTrue);
  });

  test('clearing leaves what is being written', () async {
    put('123456789/w/a.md', 'four');
    put('123456789/w/b.md.rapp-part', 'half').setLastModifiedSync(DateTime(2020));
    put('987654321/20261209/x.png', 'abc');
    expect(await store.clear(), (freed: 7, left: false), reason: 'a part is no file yet');
    expect(File(at('123456789/w/b.md.rapp-part')).existsSync(), isTrue);
    expect(Directory(at('987654321')).existsSync(), isFalse);
    expect(await store.bytes(), 4);
    expect(await store.clear(now: DateTime.now().add(const Duration(minutes: 11))), (freed: 4, left: false));
    expect(Directory(from).listSync(), isEmpty);
  });

  group('previews', () {
    String prev(String rel) => [tmp.path, 'data', 'files', 'previews', ...rel.split('/')].join(Platform.pathSeparator);
    File putPreview(String rel, String text) => File(prev(rel))
      ..createSync(recursive: true)
      ..writeAsStringSync(text);

    test('count and are cleared, but are not listed', () async {
      put('1/d/a.png', 'abc');
      putPreview('1/d/a.png.jpg', 'fives');
      expect(await store.list(), hasLength(1));
      expect(await store.bytes(), 8);
      expect(await store.clear(), (freed: 8, left: false));
      expect(Directory(from).listSync(), isEmpty);
      expect(Directory(prev('')).listSync(), isEmpty);
    });

    test('a fresh part stays, and nothing is deleted through a link', () async {
      final out = Directory('${tmp.path}/out')..createSync();
      final mine = File('${out.path}/mine.txt')..writeAsStringSync('mine');
      putPreview('1/d/b.mp4.rapp-part', 'half');
      putPreview('1/d/c.jpg', 'xy');
      Link(prev('1/d/link.jpg')).createSync(mine.path);
      Link(prev('2')).createSync(out.path);
      expect(await store.clear(), (freed: 2, left: false));
      expect(File(prev('1/d/b.mp4.rapp-part')).existsSync(), isTrue);
      expect(FileSystemEntity.isLinkSync(prev('1/d/link.jpg')), isTrue, reason: 'links are left in place');
      expect(FileSystemEntity.isLinkSync(prev('2')), isTrue);
      expect(mine.readAsStringSync(), 'mine');
    }, skip: Platform.isWindows);

    test('no previews directory changes nothing', () async {
      put('1/d/a.png', 'abc');
      expect(await store.bytes(), 3);
      expect(await store.clear(), (freed: 3, left: false));
    });
  });

  test('a copy that came after the clearing began stays', () async {
    put('123456789/w/a.md');
    expect(await store.clear(now: DateTime.now().subtract(const Duration(seconds: 5))), (freed: 0, left: true));
    expect(await store.list(), hasLength(1));
  });

  test('clearing tells that something could not be deleted', () async {
    put('123456789/w/a.md', 'four');
    final kept = put('123456789/x/b.md'), dir = kept.parent.path;
    Process.runSync('chmod', ['555', dir]);
    addTearDown(() => Process.runSync('chmod', ['755', dir]));
    expect(await store.clear(), (freed: 4, left: true));
    expect((await store.list()).single.path, kept.path);
  }, skip: Platform.isWindows);

  test('5,000 files, newest first, in another isolate', () async {
    for (var i = 0; i < 5000; i++) {
      put('${100000000 + i % 5}/w/${i % 50}/$i.txt');
    }
    Never no(String _) => throw StateError('on the isolate of the app');
    final l = await IOOverrides.runZoned(store.list, createDirectory: no, createFile: no, statSync: no);
    expect(l, hasLength(5000));
    for (var i = 1; i < l.length; i++) {
      expect(l[i].at.isAfter(l[i - 1].at), isFalse);
    }
  });
}
