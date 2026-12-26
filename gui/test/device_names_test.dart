import 'dart:convert';
import 'dart:io';

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/state/device_names.dart';
import 'package:rapp/state/state_link.dart';

class FakeLink extends StateLink {
  FakeLink({this.hasDevices = true, this.hasPrefs = true, this.store = 's1'}) : super(Uri.parse('http://127.0.0.1:1'));
  bool hasDevices;
  bool hasPrefs;
  String store;
  Map<String, Object?> served = {};
  int putStatus = 204;
  final puts = <(String, String, int)>[];

  void setUp() {
    devices = hasDevices;
    prefs = hasPrefs;
  }

  @override
  Future<Map<String, Object?>> prefsAll() async => {'store': store};

  @override
  Future<Map<String, Object?>> devicesAll() async => {'devices': served};

  @override
  Future<void> putDeviceName(String id, {required String name, required int at}) async {
    puts.add((id, name, at));
    if (putStatus != 204) throw StateLinkError(putStatus);
  }
}

Map<String, Object?> doc(String name, int at) => {'name': name, 'at': at};

void main() {
  late Directory dir;
  setUp(() => dir = Directory.systemTemp.createTempSync('names'));
  tearDown(() => dir.deleteSync(recursive: true));

  DeviceNames make({String? selfId = '111111111', bool putSelf = false, String Function()? selfName}) =>
      DeviceNames(localDir: dir.path, selfId: selfId, putSelf: putSelf, selfName: selfName);

  void writeCache(Object? v) => File('${dir.path}/device-names.json').writeAsStringSync(v is String ? v : jsonEncode(v));

  test('clean passes the shared samples', () {
    final root = Directory.current.path.endsWith('gui') ? '..' : '.';
    final cases = jsonDecode(File('$root/services/center/api/samples/device-names.json').readAsStringSync()) as List;
    expect(cases, isNotEmpty);
    // The center refuses a name with a line break; this side sends it with a space instead (name-line), which the
    // center takes. Every name made here passes the center's rule.
    for (final c in cases) {
      final got = DeviceNames.clean(c['in'] as String);
      if (c['out'] != null) expect(got, c['out'], reason: jsonEncode(c['in']));
      if (got != null) {
        expect(got.runes.length, inInclusiveRange(1, 64), reason: jsonEncode(c['in']));
        expect(got.runes.any((r) => r <= 0x1f || (r >= 0x7f && r <= 0x9f)), isFalse, reason: jsonEncode(c['in']));
      }
    }
    expect(DeviceNames.clean('a\nb'), 'a b');
    expect(DeviceNames.clean('小三\u{2028}xi 小加'), '小三 xi 小加');
    expect(DeviceNames.clean('a\x7fb'), 'a b');
    expect(DeviceNames.clean('a\x85b'), 'a b');
    expect(DeviceNames.clean(' \u{2028}\x85 '), isNull);
  });

  group('cache', () {
    test('a good file is read; this device itself is null', () {
      writeCache({'store': 's1', 'names': {'222222222': doc('书房', 5), '111111111': doc('me', 6)}});
      final n = make();
      expect(n.name('222222222'), '书房');
      expect(n.name('111111111'), isNull);
      expect(n.name('333333333'), isNull);
    });

    test('no file, a bad file and a wrong shape are empty', () {
      expect(make().name('222222222'), isNull);
      writeCache('{nope');
      expect(make().name('222222222'), isNull);
      writeCache({'store': 1, 'names': {}});
      expect(make().name('222222222'), isNull);
    });

    test('attach merges: adds and changes, never deletes', () async {
      writeCache({'store': 's1', 'names': {'222222222': doc('old', 1), '333333333': doc('kept', 1)}});
      final n = make();
      final l = FakeLink()..served = {'222222222': doc('new', 2), '444444444': doc('added', 2)};
      l.setUp();
      var told = 0;
      n.addListener(() => told++);
      await n.attach(l);
      expect(n.name('222222222'), 'new');
      expect(n.name('333333333'), 'kept');
      expect(n.name('444444444'), 'added');
      expect(told, greaterThan(0));
      expect(make().name('444444444'), 'added', reason: 'saved');
    });

    test('a changed store replaces the whole cache', () async {
      writeCache({'store': 's0', 'names': {'333333333': doc('gone', 1)}});
      final n = make();
      final l = FakeLink(store: 's1')..served = {'222222222': doc('b', 2)};
      l.setUp();
      await n.attach(l);
      expect(n.name('333333333'), isNull);
      expect(n.name('222222222'), 'b');
      expect(jsonDecode(File('${dir.path}/device-names.json').readAsStringSync())['store'], 's1');
    });

    test('without prefs the store is empty and the cache is never replaced', () async {
      writeCache({'store': 's0', 'names': {'333333333': doc('kept', 1)}});
      final n = make();
      final l = FakeLink(hasPrefs: false)..served = {'222222222': doc('b', 2)};
      l.setUp();
      await n.attach(l);
      expect(n.name('333333333'), 'kept');
      expect(n.name('222222222'), 'b');
    });
  });

  test('a watch push updates one name and tells the listeners', () async {
    final n = make();
    final l = FakeLink();
    l.setUp();
    await n.attach(l);
    var told = 0;
    n.addListener(() => told++);
    n.onWatch({'what': 'devices.name', 'id': '222222222', 'doc': doc('书房的 Mac', 9)});
    expect(n.name('222222222'), '书房的 Mac');
    expect(told, 1);
    n.onWatch({'what': 'devices.name', 'id': '222222222', 'doc': doc('书房的 Mac', 9)});
    expect(told, 1, reason: 'same again');
    n.onWatch({'what': 'prefs.quick', 'id': '333333333', 'doc': doc('x', 1)});
    n.onWatch({'what': 'devices.name', 'id': 'bad', 'doc': doc('x', 1)});
    n.onWatch({'what': 'devices.name', 'id': '333333333', 'doc': doc(' \n ', 1)});
    expect(n.name('333333333'), isNull);
    // name-line: one written with a line break in it (an old app) shows on one line.
    n.onWatch({'what': 'devices.name', 'id': '333333333', 'doc': doc('小三\u{2028}Mac', 2)});
    expect(n.name('333333333'), '小三 Mac');
    n.detach();
    n.onWatch({'what': 'devices.name', 'id': '444444444', 'doc': doc('late', 1)});
    expect(n.name('444444444'), isNull);
  });

  test('available follows the devices route', () async {
    final n = make();
    expect(n.available, isFalse);
    final l = FakeLink();
    l.setUp();
    await n.attach(l);
    expect(n.available, isTrue);
    final old = FakeLink(hasDevices: false);
    old.setUp();
    await n.attach(old);
    expect(n.available, isFalse);
  });

  test('putSelf sends the own name after attach and every 24 hours', () {
    fakeAsync((t) {
      final n = make(putSelf: true, selfName: () => '  我的手机 ');
      final l = FakeLink();
      l.setUp();
      n.attach(l);
      t.flushMicrotasks();
      expect(l.puts.map((p) => (p.$1, p.$2)), [('111111111', '我的手机')]);
      t.elapse(const Duration(hours: 24));
      expect(l.puts.length, 2);
      n.detach();
      t.elapse(const Duration(hours: 48));
      expect(l.puts.length, 2);
    });
  });

  test('a desktop (putSelf false) sends nothing; a failed put is swallowed', () async {
    final l = FakeLink();
    l.setUp();
    await make(putSelf: false, selfName: () => 'x').attach(l);
    expect(l.puts, isEmpty);
    final l2 = FakeLink()..putStatus = 404;
    l2.setUp();
    final n = make(putSelf: true, selfName: () => 'x');
    await n.attach(l2);
    await Future<void>.delayed(Duration.zero);
    expect(l2.puts.length, 1);
    n.detach();
  });

  test('detach makes it unavailable; an old center is told apart from none', () async {
    final n = make();
    expect(n.tooOld, isFalse);
    final l = FakeLink();
    l.setUp();
    await n.attach(l);
    expect((n.available, n.tooOld), (true, false));
    var told = 0;
    n.addListener(() => told++);
    n.detach();
    expect((n.available, n.tooOld), (false, false));
    expect(told, 1);
    final old = FakeLink(hasDevices: false);
    old.setUp();
    await n.attach(old);
    expect((n.available, n.tooOld), (false, true));
    n.detach();
    expect((n.available, n.tooOld), (false, false));
  });

  test('putOwn sends the own name now, for the id it has now', () async {
    final n = make(putSelf: true, selfName: () => '手机');
    await n.putOwn(); // not attached: nothing
    final l = FakeLink();
    l.setUp();
    await n.attach(l);
    await Future<void>.delayed(Duration.zero);
    expect(l.puts.length, 1);
    n.selfId = '222222222';
    await n.putOwn();
    expect((l.puts.last.$1, l.puts.last.$2), ('222222222', '手机'));
    n.detach();
  });

  test('putName stores on 204 and keeps the cache when refused', () async {
    final n = make();
    final l = FakeLink();
    l.setUp();
    await n.attach(l);
    expect(await n.putName('111111111', '  新名字 '), isTrue);
    expect(l.puts.single.$2, '新名字');
    l.putStatus = 404;
    expect(await n.putName('222222222', 'x'), isFalse);
    expect(n.name('222222222'), isNull);
    expect(await n.putName('222222222', ''), isFalse);
  });
}
