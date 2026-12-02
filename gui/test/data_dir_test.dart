import 'dart:io';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/data_dir.dart';

void main() {
  late Directory tmp;
  late String root, legacy;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('rapp_dd');
    root = '${tmp.path}/root';
    legacy = '${tmp.path}/legacy';
    Directory(legacy).createSync(recursive: true);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  String read(String p) => File(p).readAsStringSync();
  void put(String p, String s) {
    File(p).parent.createSync(recursive: true);
    File(p).writeAsStringSync(s);
  }

  String mode(String p) {
    return (FileStat.statSync(p).mode & 0x1ff).toRadixString(8);
  }

  void oldConfig(String d) {
    put('$d/service.json', '{"id":"123456789","secret":"s"}');
    for (final f in [
      'hosts.json',
      'update.json',
      'update-applied.json',
      'workspace.json',
      'apps.json',
      'gui.json',
      'permission-guide-shown',
      'ipc.token',
    ]) {
      put('$d/$f', 'old $f');
    }
    put('$d/previous/rapp.app/x', 'x');
  }

  test('no legacy dir (iOS): the layout, and nothing to migrate', () {
    expect(prepareDataDir(root, null), isFalse);
    expect(Directory('$root/files/transfers').existsSync(), isTrue);
    expect(File('$root/README.md').existsSync(), isTrue);
    expect(File('$root/local/$migratedFrom').existsSync(), isFalse);
  });

  group('isValidDeviceId', () {
    test('agrees with the samples shared with rapp_net', () {
      final s = jsonDecode(File('../rust/net/tests/id_samples.json').readAsStringSync()) as Map;
      for (final id in s['valid'] as List) {
        expect(isValidDeviceId(id as String), isTrue, reason: id);
      }
      for (final id in s['invalid'] as List) {
        expect(isValidDeviceId(id as String), isFalse, reason: id);
      }
    });
  });

  group('regenerateDeviceId (the relay said id taken)', () {
    late String local;
    setUp(() {
      local = '${tmp.path}/local';
      put('$local/service.json', '{"id":"123456789","relay":"r:1","key":"k","extra":{"a":[1]}}');
    });

    test('writes both files and keeps the other fields', () {
      final id = regenerateDeviceId(local, '123456789')!;
      expect(isValidDeviceId(id), isTrue);
      expect(id, isNot('123456789'));
      expect(jsonDecode(read('$local/service.json')), {'id': id, 'relay': 'r:1', 'key': 'k', 'extra': {'a': [1]}});
      final ch = jsonDecode(read('$local/id-changed.json')) as Map;
      expect([ch['from'], ch['to'], ch['n']], ['123456789', id, 1]);
      expect(ch['at'], greaterThan(1700000000));
      expect(ch.keys.toSet(), {'from', 'to', 'at', 'n'});
    });

    test('keeps the first old id and stops after three', () {
      var cur = '123456789';
      for (var n = 1; n <= 3; n++) {
        cur = regenerateDeviceId(local, cur)!;
        final ch = jsonDecode(read('$local/id-changed.json')) as Map;
        expect([ch['from'], ch['to'], ch['n']], ['123456789', cur, n]);
      }
      expect(regenerateDeviceId(local, cur), isNull);
      expect((jsonDecode(read('$local/service.json')) as Map)['id'], cur);
    });

    test('service.json that is not JSON is left alone', () {
      put('$local/service.json', 'oops');
      expect(() => regenerateDeviceId(local, '123456789'), throwsA(isA<FormatException>()));
      expect(read('$local/service.json'), 'oops');
      expect(File('$local/id-changed.json').existsSync(), isFalse);
    });
  });

  group('savedDeviceName / saveDeviceName', () {
    late String local;
    setUp(() => local = '${tmp.path}/local');

    test('no file, no name, or a blank one: null', () {
      expect(savedDeviceName(local), isNull);
      put('$local/service.json', '{"id":"123456789"}');
      expect(savedDeviceName(local), isNull);
      put('$local/service.json', '{"id":"123456789","name":"  "}');
      expect(savedDeviceName(local), isNull);
      put('$local/service.json', 'oops');
      expect(savedDeviceName(local), isNull);
    });

    test('saves the name and keeps the other fields', () {
      put('$local/service.json', '{"id":"123456789","relay":"r:1","key":"k","extra":{"a":[1]}}');
      saveDeviceName(local, '客厅 iPad');
      expect(savedDeviceName(local), '客厅 iPad');
      expect(jsonDecode(read('$local/service.json')),
          {'id': '123456789', 'relay': 'r:1', 'key': 'k', 'extra': {'a': [1]}, 'name': '客厅 iPad'});
      saveDeviceName(local, 'B');
      expect(savedDeviceName(local), 'B');
    });

    test('no service.json yet: made with only the name', () {
      saveDeviceName(local, 'iPad');
      expect(jsonDecode(read('$local/service.json')), {'name': 'iPad'});
    });

    test('service.json that is not JSON is left alone', () {
      put('$local/service.json', 'oops');
      expect(() => saveDeviceName(local, 'x'), throwsA(isA<FormatException>()));
      expect(read('$local/service.json'), 'oops');
    });
  });

  group('ensureDeviceId (iOS: no service picks the id)', () {
    final idShape = RegExp(r'^[1-9][0-9]{8}$');

    test('picks a 9-digit id, keeps relay and key, and writes device.json', () {
      prepareDataDir(root, null);
      put('$root/local/service.json', '{"relay":"vps:22026","key":"rappK"}');
      final id = ensureDeviceId(root, name: 'iPad', os: 'ios');
      expect(id, matches(idShape));
      final svc = jsonDecode(read('$root/local/service.json')) as Map;
      expect(svc, {'relay': 'vps:22026', 'key': 'rappK', 'id': id});
      expect(jsonDecode(read('$root/devices/$id/device.json')), {'id': id, 'name': 'iPad', 'os': 'ios'});
    });

    test('no service.json yet: one is made with only the id', () {
      prepareDataDir(root, null);
      final id = ensureDeviceId(root, name: 'iPad', os: 'ios');
      expect(jsonDecode(read('$root/local/service.json')), {'id': id});
    });

    test('the id stays the same on every start; a new name is written', () {
      prepareDataDir(root, null);
      final id = ensureDeviceId(root, name: 'iPad', os: 'ios');
      expect(ensureDeviceId(root, name: 'Bruce 的 iPad', os: 'ios'), id);
      expect((jsonDecode(read('$root/devices/$id/device.json')) as Map)['name'], 'Bruce 的 iPad');
    });

    test('an empty name keeps the one written before', () {
      prepareDataDir(root, null);
      final id = ensureDeviceId(root, name: 'iPad', os: 'ios');
      ensureDeviceId(root, name: '', os: 'ios');
      expect((jsonDecode(read('$root/devices/$id/device.json')) as Map)['name'], 'iPad');
    });

    test('a bad id is replaced; an unreadable file is left alone and throws', () {
      prepareDataDir(root, null);
      put('$root/local/service.json', '{"id":"012","relay":"r"}');
      final id = ensureDeviceId(root, name: 'iPad', os: 'ios');
      expect(id, matches(idShape));
      expect((jsonDecode(read('$root/local/service.json')) as Map)['relay'], 'r');
      put('$root/local/service.json', 'not json');
      expect(() => ensureDeviceId(root, name: 'iPad', os: 'ios'), throwsA(isA<FormatException>()));
      expect(read('$root/local/service.json'), 'not json');
    });
  });

  test('fresh root gets the layout', () {
    expect(prepareDataDir(root, legacy), isFalse);
    for (final d in [
      'shared',
      'devices',
      'agent',
      'clipboard',
      'files/transfers',
      'files/clipboard',
      'local',
    ]) {
      expect(Directory('$root/$d').existsSync(), isTrue, reason: d);
    }
    expect(read('$root/README.md').startsWith(readmeMarker), isTrue);
    expect(File('$root/.gitignore').existsSync(), isFalse);
    expect(Directory('$root/.git').existsSync(), isFalse);
    expect(dataReadme, isNot(contains('git')));
    expect(read('$root/agent/README.md'), agentReadme);
    for (final s in ['id-changed.json', 'relay-registered.json', 'device-names.json', '不要把 `local/` 拷到别的电脑']) {
      expect(read('$root/README.md'), contains(s));
    }
    if (!Platform.isWindows) expect(mode('$root/local'), '700');
  });

  test('gui.json is not copied when the old id is not a plain id', () {
    for (final id in ['"../x"', '""', '7', 'null']) {
      final t = Directory.systemTemp.createTempSync('rapp_dd_id');
      final r = '${t.path}/root', l = '${t.path}/legacy';
      put('$l/service.json', '{"id":$id}');
      put('$l/gui.json', 'old gui');
      expect(prepareDataDir(r, l), isTrue, reason: id);
      expect(Directory('$r/devices').listSync(), isEmpty, reason: id);
      expect(File('${t.path}/x/gui.json').existsSync(), isFalse, reason: id);
      t.deleteSync(recursive: true);
    }
  });

  test('existing texts are kept', () {
    put('$root/README.md', 'mine');
    put('$root/agent/README.md', 'mine too');
    put('$root/.gitignore', 'files/\n');
    put('$root/.git/HEAD', 'ref: refs/heads/main\n');
    prepareDataDir(root, legacy);
    expect(read('$root/README.md'), 'mine');
    expect(read('$root/agent/README.md'), 'mine too');
    expect(read('$root/.gitignore'), 'files/\n');
    expect(read('$root/.git/HEAD'), 'ref: refs/heads/main\n');
  });

  test('migrates by the table and copies only', () {
    oldConfig(legacy);
    expect(prepareDataDir(root, legacy), isTrue);
    for (final (old, nu) in [
      ('service.json', 'local/service.json'),
      ('hosts.json', 'local/hosts.json'),
      ('update.json', 'local/update.json'),
      ('update-applied.json', 'local/update-applied.json'),
      ('permission-guide-shown', 'local/permission-guide-shown'),
      ('workspace.json', 'shared/workspace.json'),
      ('apps.json', 'shared/apps.json'),
      ('gui.json', 'devices/123456789/gui.json'),
    ]) {
      expect(read('$root/$nu'), read('$legacy/$old'), reason: nu);
      expect(File('$legacy/$old').existsSync(), isTrue, reason: 'old $old kept');
    }
    expect(File('$root/local/ipc.token').existsSync(), isFalse);
    expect(Directory('$root/local/previous').existsSync(), isFalse);
    expect(read('$root/local/migrated-from').trim(), legacy);
    if (!Platform.isWindows) {
      expect(mode('$root/local/service.json'), '600');
      expect(mode('$root/local/hosts.json'), '600');
    }
  });

  test('second run is a no-op', () {
    oldConfig(legacy);
    expect(prepareDataDir(root, legacy), isTrue);
    put('$root/shared/workspace.json', 'edited');
    expect(prepareDataDir(root, legacy), isFalse);
    expect(read('$root/shared/workspace.json'), 'edited');
  });

  test('never overwrites an existing file', () {
    oldConfig(legacy);
    put('$root/local/hosts.json', 'local one');
    expect(prepareDataDir(root, legacy), isTrue);
    expect(read('$root/local/hosts.json'), 'local one');
    expect(read('$root/local/service.json'), read('$legacy/service.json'));
  });

  test('rApp home flat layout migrates into local', () {
    final home = '${tmp.path}/home';
    oldConfig(home);
    expect(prepareDataDir(home, home), isTrue);
    expect(read('$home/local/service.json'), read('$home/service.json'));
    expect(read('$home/shared/apps.json'), 'old apps.json');
  });

  test('client-only migration keeps hosts, projects and pending preferences', () {
    put('$legacy/workspace.json', 'w');
    put('$legacy/hosts.json', 'h');
    put('$legacy/gui.json', 'g');
    expect(prepareDataDir(root, legacy), isTrue);
    expect(read('$root/shared/workspace.json'), 'w');
    expect(read('$root/local/hosts.json'), 'h');
    expect(read('$root/local/gui.json'), 'g');
    expect(File('$root/local/service.json').existsSync(), isFalse);
    expect(read('$legacy/hosts.json'), 'h');
    File('$root/shared/workspace.json').deleteSync();
    expect(prepareDataDir(root, legacy), isFalse);
    expect(
      File('$root/shared/workspace.json').existsSync(),
      isFalse,
      reason: 'a completed migration must not resurrect deleted data',
    );
    put('$root/local/service.json', '{"id":"123456789"}');
    expect(prepareDataDir(root, legacy), isFalse);
    expect(read('$root/devices/123456789/gui.json'), 'g');
    put('$root/devices/123456789/gui.json', 'edited');
    prepareDataDir(root, legacy);
    expect(read('$root/devices/123456789/gui.json'), 'edited');
  });

  test('a new service identity does not prevent client migration', () {
    put('$root/local/service.json', '{"id":"987654321"}');
    put('$legacy/hosts.json', 'h');
    put('$legacy/gui.json', 'g');
    expect(prepareDataDir(root, legacy), isTrue);
    expect(read('$root/local/hosts.json'), 'h');
    expect(read('$root/devices/987654321/gui.json'), 'g');
    expect(read('$root/local/service.json'), '{"id":"987654321"}');
  });

  test('a failed copy leaves no service.json', () {
    oldConfig(legacy);
    final hosts = '$legacy/hosts.json';
    Process.runSync('chmod', ['000', hosts]);
    addTearDown(() => Process.runSync('chmod', ['600', hosts]));
    try {
      File(hosts).readAsBytesSync();
      return; // running as root; cannot test
    } on FileSystemException {
      // expected
    }
    expect(() => prepareDataDir(root, legacy), throwsA(isA<FileSystemException>()));
    expect(File('$root/local/service.json').existsSync(), isFalse);
  }, skip: Platform.isWindows);

  test('templates match the Rust copies word for word', () {
    expect(dataReadme, File('../rust/net/src/datadir/README.md').readAsStringSync());
    expect(agentReadme, File('../rust/net/src/datadir/agent-README.md').readAsStringSync());
    expect(dataReadme.split('\n').first, readmeMarker);
  });

  test('isRappDataDir: only a README whose first line is the marker', () {
    expect(isRappDataDir(root), isFalse);
    put('$root/README.md', '# 别的\n');
    expect(isRappDataDir(root), isFalse);
    put('$root/README.md', dataReadme);
    expect(isRappDataDir(root), isTrue);
  });

  test('chmod: false leaves local alone; the next default call chmods again', () {
    final b = '${tmp.path}/b';
    prepareDataDir(b, null, chmod: false);
    expect(Directory('$b/local').existsSync(), isTrue);
    expect(mode('$b/local'), isNot('700'));
    final a = '${tmp.path}/a';
    prepareDataDir(a, null);
    expect(mode('$a/local'), '700', reason: 'each call sets the flag again');
  }, skip: Platform.isWindows);
}
