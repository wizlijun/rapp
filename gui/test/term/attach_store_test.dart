import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/term/attach_store.dart';

void main() {
  late Directory tmp;
  late String root;
  late AttachStore store;
  late List<String> denied;
  var last = 0;

  String put(String name, [String text = 'hello']) {
    final f = File('${tmp.path}/$name')..createSync(recursive: true);
    f.writeAsStringSync(text);
    return f.path;
  }

  List<FileSystemEntity> left() => Directory(root).existsSync() ? Directory(root).listSync() : const [];

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('attach_store_test');
    root = '${tmp.path}/data/files/pasted';
    last = 0;
    denied = [];
    store = AttachStore(root: () => root, denied: () => denied, number: () => ++last);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  test('a file is copied when it is added, in a directory of its own', () async {
    final a = put('报价 1.pdf'), b = put('other/报价 1.pdf', 'two');
    final r = await store.addFiles([a, b]);
    expect(r.refusal, isNull);
    expect([for (final x in r.added) (x.n, x.name, x.origin, x.bytes, x.image, x.remote)],
        [(1, '报价 1.pdf', a, 5, false, null), (2, '报价 1.pdf', b, 3, false, null)]);
    File(a).writeAsStringSync('rewritten');
    File(b).deleteSync();
    expect([for (final x in r.added) File(x.staged).readAsStringSync()], ['hello', 'two']);
    for (final x in r.added) {
      final dir = File(x.staged).parent;
      expect(x.staged, '${dir.path}/报价 1.pdf');
      expect(dir.parent.path, root);
      expect(dir.statSync().mode & 0x1ff, 0x1c0, reason: 'mode 700');
    }
    expect(store[1], same(r.added.first));
  }, testOn: '!windows');

  test('a moved data root is followed', () async {
    final a = put('a.txt');
    await store.addFiles([a]);
    root = '${tmp.path}/moved/files/pasted';
    final r = await store.addFiles([a]);
    expect(File(r.added.single.staged).parent.parent.path, root);
  });

  test('256 MB pass, one more byte does not', () async {
    expect(maxAttach, 256 * 1024 * 1024);
    String sized(String name, int bytes) {
      final path = put(name, '');
      File(path).openSync(mode: FileMode.write)
        ..truncateSync(bytes)
        ..closeSync();
      return path;
    }

    final r = await store.addFiles([sized('over', maxAttach + 1), sized('full', maxAttach)]);
    expect([for (final x in r.added) (x.name, x.bytes)], [('full', maxAttach)]);
    expect(r.refusal, '太大了，最多 256 MB');
    expect(left().length, 1);
  });

  test('a folder and a missing file are refused by name, the others of the pick are added', () async {
    Directory('${tmp.path}/图').createSync();
    final ok = put('a.md');
    var r = await store.addFiles(['${tmp.path}/图', ok]);
    expect((r.added.single.name, r.refusal), ('a.md', '不支持文件夹：图'));
    r = await store.addFiles(['${tmp.path}/none.md', ok]);
    expect((r.added.single.name, r.refusal), ('a.md', '文件已经不在了：none.md'));
    r = await store.addFiles(['${tmp.path}/图/', '${tmp.path}/none.md']);
    expect((r.added.length, r.refusal), (0, '不支持文件夹：图；文件已经不在了：none.md'));
  });

  test('what the service may not send is not copied out of its place either, links followed', () async {
    final ssh = '${tmp.path}/home/.ssh';
    final key = put('home/.ssh/id', 'k'), near = put('home/.sshx/id');
    final link = '${tmp.path}/innocent.txt';
    Link(link).createSync(key);
    Link('${tmp.path}/alias').createSync(ssh);
    // The place itself may be a link, or not be there.
    for (final places in [
      [ssh],
      ['${tmp.path}/alias'],
      ['${tmp.path}/home/.aws', ssh],
    ]) {
      denied = places;
      final r = await store.addFiles([key, link, '${tmp.path}/alias/id', near]);
      expect(r.added.single.origin, near);
      expect(r.refusal, '这个位置的文件不能送');
    }
    expect(left().length, 3);
  }, testOn: '!windows');

  test('the denied places are the five of the service', () {
    expect(deniedPlaces({'HOME': '/h'}, 'macos', const DataDir('/d')), ['/d/local', '/h/.ssh', '/h/.gnupg', '/h/.aws', '/h/.rapp']);
    expect(deniedPlaces({'USERPROFILE': r'C:\u'}, 'windows', const DataDir(r'D:\d', os: 'windows')),
        [r'D:\d\local', r'C:\u\.ssh', r'C:\u\.gnupg', r'C:\u\.aws', r'C:\u\.rapp']);
  });

  test('images: a pasted one is image.png, a picked one is told by its name', () async {
    final png = Uint8List.fromList(utf8.encode('png'));
    final a = await store.addImage(png), b = await store.addImage(png);
    expect([for (final x in [a, b]) (x.n, x.name, x.origin, x.bytes, x.image)],
        [(1, 'image.png', null, 3, true), (2, 'image.png', null, 3, true)]);
    expect(File(a.staged).readAsBytesSync(), png);
    expect(a.staged, isNot(b.staged));
    final r = await store.addFiles([put('a.JPG'), put('b.webp'), put('png')]);
    expect([for (final x in r.added) x.image], [true, true, false]);
  });

  test('drop and dispose delete the copies; one that is kept stays', () async {
    final r = await store.addFiles([put('a'), put('b'), put('c')]);
    store.drop(1);
    expect(store[1], isNull);
    expect(File(r.added[0].staged).parent.existsSync(), isFalse);
    expect(File('${tmp.path}/a').existsSync(), isTrue);
    r.added[1].kept = true;
    store.drop(9);
    store.dispose();
    expect([for (final x in r.added) File(x.staged).existsSync()], [false, true, false]);
    expect(left().length, 1);
  });

  test('disposed while a file is being copied: nothing is left', () async {
    final adding = store.addFiles([put('a'), put('b')]);
    store.dispose();
    expect((await adding).added, isEmpty);
    expect(left(), isEmpty);
  });

  test('quotedPath', () {
    const same = ['/a/b.png', '/a/报价.pdf', r'C:\a\b.png', r'C:\a\报价.png', '/a/b-1_2@3+4=5,6:7%.md'];
    for (final p in same) {
      expect(quotedPath(p), p);
    }
    const table = {
      '/a b/c': "'/a b/c'",
      "/a/it's.md": r"'/a/it'\''s.md'",
      r'/a/$(x);y.md': r"'/a/$(x);y.md'",
      '/a/(1)*.md': "'/a/(1)*.md'",
      // The blank macOS puts before PM in the name of a screenshot.
      '/a/b\u{202f}PM.png': "'/a/b\u{202f}PM.png'",
      r'/a/b\c': r"'/a/b\c'",
      r'C:\Users\A B\c.png': r'"C:\Users\A B\c.png"',
      r'C:\a\x&y.png': r'"C:\a\x&y.png"',
      r'\\nas\A B\c.png': r'"\\nas\A B\c.png"',
    };
    table.forEach((p, q) => expect(quotedPath(p), q));
  });
}
