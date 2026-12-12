// The center sync parts against an in-memory center (sync spec §7.0): DocSync with keyed docs, workspace migration
// and same-name folding, rules versions, pins, inputs.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pages/sync_section.dart';
import 'package:rapp/state/center_part.dart';
import 'package:rapp/state/doc_sync.dart';
import 'package:rapp/state/host_call_doc.dart';
import 'package:rapp/state/inputs_sync.dart';
import 'package:rapp/state/keyed_doc.dart';
import 'package:rapp/state/pins_sync.dart';
import 'package:rapp/state/rules_sync.dart';
import 'package:rapp/state/state_link.dart';
import 'package:rapp/state/workspace_sync.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../old_workspace.dart';

/// The center's prefs (open names), rules, pins and inputs in memory, per §7.0.
class FakeCenter extends StateLink {
  FakeCenter({this.store = 's1'}) : super(Uri.parse('http://fake')) {
    prefs = prefsOpen = rules = pins = inputs = true;
  }
  String store;
  final docs = <String, ({int at, Object? data})>{};
  final ruleVersions = <String, List<Map<String, Object?>>>{};
  final pinItems = <String, ({int at, String text})>{};
  final pinGone = <String, int>{};
  final records = <({int seq, Map rec})>[];
  int seq = 0;
  final calls = <String>[];

  /// As the real one gives it back: every object's keys sorted.
  Object? _j(Object? o) => switch (o) {
        Map m => {for (final k in m.keys.cast<String>().toList()..sort()) k: _j(m[k])},
        List l => [for (final e in l) _j(e)],
        _ => o,
      };

  @override
  Future<Map<String, Object?>> prefsAll() async => {
        'store': store,
        for (final e in docs.entries) e.key: {'at': e.value.at, 'data': _j(e.value.data)},
      };

  Map<String, Object?>? _current(String name) {
    final vs = ruleVersions[name];
    if (vs == null || vs.isEmpty) return null;
    final s = [...vs]..sort((a, b) => (a['at'] as int) != (b['at'] as int)
        ? (a['at'] as int).compareTo(b['at'] as int)
        : (a['device'] as String).compareTo(b['device'] as String));
    return s.last;
  }

  @override
  Future<(int, Object?)> call(String method, String path, {Map<String, String>? query, Object? body}) async {
    calls.add('$method $path');
    final b = _j(body);
    final seg = Uri.parse(path).pathSegments;
    if (seg[0] == 'prefs' && method == 'PUT') {
      final m = b as Map;
      final cur = docs[seg[2]];
      if ((cur?.at ?? 0) != m['base']) return (409, {'at': cur?.at ?? 0, 'data': _j(cur?.data)});
      docs[seg[2]] = (at: m['at'] as int, data: m['data']);
      return (204, null);
    }
    if (seg[0] == 'rules') {
      if (seg[2] == 'all') {
        final packs = <String, Object?>{}, gone = <String, Object?>{};
        for (final n in ruleVersions.keys) {
          final c = _current(n)!;
          if (c['deleted'] == true) {
            gone[n] = {'at': c['at'], 'device': c['device']};
          } else {
            packs[n] = {'at': c['at'], 'device': c['device'], 'text': c['text']};
          }
        }
        return (200, {'store': store, 'packs': packs, 'gone': gone});
      }
      final name = seg[3];
      if (seg.length == 4 && method == 'PUT') {
        final m = b as Map;
        (ruleVersions[name] ??= []).add({'at': m['at'], 'device': m['device'], 'text': m['text']});
        return (200, {'current': _current(name)!['at']});
      }
      if (seg.length == 4 && method == 'DELETE') {
        (ruleVersions[name] ??= []).add({'at': int.parse(query!['at']!), 'device': query['device'], 'deleted': true});
        return (200, {'current': _current(name)!['at']});
      }
      if (seg.length == 5 && method == 'GET') {
        final vs = [...?ruleVersions[name]]..sort((a, b) => (b['at'] as int).compareTo(a['at'] as int));
        return (200, {
          'versions': [for (final v in vs) {'at': v['at'], 'device': v['device'], 'size': '${v['text'] ?? ''}'.length, 'deleted': v['deleted'] == true}],
        });
      }
      if (seg.length == 5 && method == 'DELETE') {
        final before = int.parse(query!['before']!);
        final cur = _current(name);
        final vs = ruleVersions[name]!;
        final n = vs.length;
        vs.removeWhere((v) => (v['at'] as int) < before && !identical(v, cur));
        return (200, {'dropped': n - vs.length});
      }
      if (seg.length == 6) {
        final at = int.parse(seg[5]);
        final v = ruleVersions[name]!.firstWhere((v) => v['at'] == at && v['device'] == query!['device']);
        return (200, v);
      }
    }
    if (seg[0] == 'pins') {
      if (seg[2] == 'all') {
        return (200, {
          'store': store,
          'items': {for (final e in pinItems.entries) e.key: {'at': e.value.at}},
          'gone': pinGone,
        });
      }
      final id = seg[3];
      final cur = pinItems[id]?.at ?? 0, g = pinGone[id] ?? 0;
      if (method == 'GET') {
        final p = pinItems[id];
        return p == null ? (404, null) : (200, {'at': p.at, 'text': p.text});
      }
      if (method == 'PUT') {
        final m = b as Map;
        if ((m['at'] as int) <= cur || (m['at'] as int) <= g) return (409, {'at': cur});
        pinItems[id] = (at: m['at'] as int, text: m['text'] as String);
        return (204, null);
      }
      if (method == 'DELETE') {
        final at = int.parse(query!['at']!);
        if (at <= cur) return (409, {'at': cur});
        pinItems.remove(id);
        pinGone[id] = at;
        return (204, null);
      }
    }
    if (seg[0] == 'inputs') {
      if (seg[2] == 'add') {
        for (final r in ((b as Map)['records'] as List)) {
          records.removeWhere((x) => x.rec['id'] == (r as Map)['id']);
          records.add((seq: ++seq, rec: r as Map));
        }
        return (200, {'seq': seq});
      }
      if (seg[2] == 'since') {
        final from = int.parse(query!['seq']!);
        final out = [for (final r in records) if (r.seq > from) {'seq': r.seq, 'rec': r.rec}];
        return (200, {'store': store, 'seq': out.isEmpty ? seq : out.last['seq'], 'more': false, 'records': out});
      }
      if (seg[2] == 'drop') {
        final before = (b as Map)['before'] as String;
        final n = records.length;
        records.removeWhere((r) => (r.rec['ts'] as String).substring(0, 7).compareTo(before) < 0);
        return (200, {'dropped': n - records.length});
      }
    }
    return (404, {'error': 'not found'});
  }
}

/// Runs [during] once, after the next write is taken and before its answer arrives.
class SlowCenter extends FakeCenter {
  void Function()? during;
  @override
  Future<(int, Object?)> call(String method, String path, {Map<String, String>? query, Object? body}) async {
    final r = await super.call(method, path, query: query, body: body);
    final f = during;
    during = null;
    f?.call();
    return r;
  }
}

/// A plain keyed doc for DocSync.
class MemDoc extends SyncedDoc {
  MemDoc(this.name);
  @override
  final String name;
  @override
  String get label => name;
  KeyedDoc book = KeyedDoc();
  int _at = 0;
  @override
  int get at => _at;
  @override
  Object? get data => book.toJson();
  void edit(List<MapEntry<String, Object?>> items) {
    final now = stamp!();
    if (book.stamp(items, now)) {
      _at = now;
      onChange!();
    }
  }

  @override
  void adopt(int at, Object? data) {
    book = KeyedDoc.fromJson(data)!;
    _at = at;
  }

  @override
  Object? merge(Object? mine, Object? theirs, {required bool first}) =>
      mergeKeyed(KeyedDoc.fromJson(mine)!, KeyedDoc.fromJson(theirs)!).toJson();
  @override
  bool readable(Object? data) => KeyedDoc.fromJson(data) != null;
}

Map<String, Object?> _vals(KeyedDoc d) => {for (final k in d.keys) k: d.items[k]!.v};

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('center_sync'));
  tearDown(() => tmp.deleteSync(recursive: true));

  group('keyed doc', () {
    test('at the same time, both sides pick the same one whatever the order of the fields', () {
      final a = KeyedDoc(items: {'x': const KeyedItem(5, {'b': 1, 'a': 2})}), b = KeyedDoc(items: {'x': const KeyedItem(5, {'a': 3, 'b': 1})});
      final a2 = KeyedDoc(items: {'x': const KeyedItem(5, {'a': 2, 'b': 1})});
      expect((mergeKeyed(a, b).items['x']!.v as Map)['a'], 3);
      expect((mergeKeyed(a2, b).items['x']!.v as Map)['a'], 3);
    });

    test('merge keeps both sides, is the same either way round, and a later delete wins', () {
      final a = KeyedDoc(), b = KeyedDoc();
      a.stamp([const MapEntry('x', 1), const MapEntry('y', 2)], 10);
      b.stamp([const MapEntry('x', 1), const MapEntry('y', 2)], 10);
      a.stamp([const MapEntry('x', 5), const MapEntry('y', 2)], 20); // edit x
      b.stamp([const MapEntry('x', 1)], 30); // delete y
      b.stamp([const MapEntry('x', 1), const MapEntry('z', 9)], 31); // add z
      final m1 = mergeKeyed(a, b), m2 = mergeKeyed(b, a);
      expect(jsonEncode(m1.toJson()), jsonEncode(m2.toJson()));
      expect(_vals(m1), {'x': 5, 'z': 9});
      expect(m1.gone['y'], 30);
    });

    test('an edit after a delete brings the item back; one before does not', () {
      final a = KeyedDoc()..stamp([const MapEntry('x', 1)], 10);
      final b = a.copy()..stamp([], 20);
      final late = a.copy()..stamp([const MapEntry('x', 2)], 25);
      final early = a.copy()..stamp([const MapEntry('x', 3)], 15);
      expect(_vals(mergeKeyed(b, late)), {'x': 2});
      expect(_vals(mergeKeyed(b, early)), isEmpty);
    });

    test('the order of the fields is no change', () {
      final d = KeyedDoc()..stamp([const MapEntry('x', {'b': 1, 'a': {'d': 2, 'c': [{'f': 3, 'e': 4}]}})], 10);
      expect(d.stamp([const MapEntry('x', {'a': {'c': [{'e': 4, 'f': 3}], 'd': 2}, 'b': 1})], 20), isFalse);
      expect(d.items['x']!.at, 10);
      expect(d.stamp([const MapEntry('x', {'a': {'c': [{'e': 4, 'f': 3}], 'd': 5}, 'b': 1})], 30), isTrue);
    });
  });

  group('DocSync', () {
    test('an empty service gets the local doc; a second device merges, both keep their items', () async {
      final c = FakeCenter();
      final d1 = MemDoc('workspace');
      final s1 = DocSync(localDir: '${tmp.path}/a', docs: [d1], debounce: Duration.zero);
      d1.edit([const MapEntry('p:1', 'one')]);
      await s1.attach(c);
      expect(c.docs['workspace'], isNotNull);
      final d2 = MemDoc('workspace');
      final s2 = DocSync(localDir: '${tmp.path}/b', docs: [d2], debounce: Duration.zero);
      d2.edit([const MapEntry('p:2', 'two')]);
      await s2.attach(c);
      expect(_vals(KeyedDoc.fromJson(c.docs['workspace']!.data)!), {'p:1': 'one', 'p:2': 'two'});
      expect(_vals(d2.book), {'p:1': 'one', 'p:2': 'two'});
      // the first device takes the merged one on its next push
      s1.onPush({'what': 'prefs.workspace', 'doc': {'at': c.docs['workspace']!.at, 'data': c.docs['workspace']!.data}});
      await s1.attach(c);
      expect(_vals(d1.book), {'p:1': 'one', 'p:2': 'two'});
      expect(s1.items.single.state, SyncState.synced);
      expect(s2.items.single.state, SyncState.synced);
    });

    test('both changed since the last sync: merged, not overwritten', () async {
      final c = FakeCenter();
      final d1 = MemDoc('apps'), d2 = MemDoc('apps');
      final s1 = DocSync(localDir: '${tmp.path}/a', docs: [d1]), s2 = DocSync(localDir: '${tmp.path}/b', docs: [d2]);
      d1.edit([const MapEntry('a', 1)]);
      await s1.attach(c);
      await s2.attach(c);
      s1.detach(reachable: false);
      s2.detach(reachable: false);
      d1.edit([const MapEntry('a', 1), const MapEntry('b', 2)]);
      d2.edit([const MapEntry('a', 1), const MapEntry('c', 3)]);
      await s1.attach(c);
      await s2.attach(c);
      expect(_vals(KeyedDoc.fromJson(c.docs['apps']!.data)!), {'a': 1, 'b': 2, 'c': 3});
    });

    test('a service without open names: the doc stays here and says so', () async {
      final c = FakeCenter()..prefsOpen = false;
      final d = MemDoc('panes');
      final s = DocSync(localDir: tmp.path, docs: [d]);
      d.edit([const MapEntry('l', 1)]);
      await s.attach(c);
      expect(c.docs, isEmpty);
      expect(s.items.single.state, SyncState.old);
    });
  });

  group('workspace', () {
    Workspace ws(List<String> names) => Workspace(projects: [for (final (i, n) in names.indexed) Project('id-$n-$i', n)]);

    late String shared, dev, local;
    setUp(() {
      shared = '${tmp.path}/shared';
      dev = '${tmp.path}/dev';
      local = '${tmp.path}/local';
    });
    WorkspaceDoc open([String id = '111']) => WorkspaceDoc(deviceDir: () => dev, sharedDir: () => shared, device: () => id);
    DocSync sync(WorkspaceDoc d) => DocSync(localDir: local, docs: [d], debounce: Duration.zero);
    List<String> names(WorkspaceDoc d) => [for (final p in d.workspace.projects) p.name];
    File now() => File('$shared/projects.json');
    List<String> atCenter(FakeCenter c, [String name = 'projects']) =>
        [for (final p in workspaceOf(KeyedDoc.fromJson(c.docs[name]!.data)!).projects) p.name];

    test('everywhere_items_round_trip', () {
      final w = Workspace(everywhere: [const AppRef('111', 't1', 'T1')], everywhereDevices: ['222']);
      final items = {for (final e in workspaceItems(w)) e.key: e.value};
      expect(items['e:111/t1'], {'device': '111', 'bundle': 't1', 'name': 'T1'});
      expect(items['a:222'], {'device': '222'});
      final d = KeyedDoc()..stamp(workspaceItems(w), 10);
      final back = workspaceOf(d);
      expect([for (final a in back.everywhere) a.key], ['111/t1']);
      expect(back.everywhereDevices, ['222']);
    });

    test('min_tier goes with its project, and a first join keeps it', () {
      final w = Workspace(projects: [Project('t', 'rapp', [], false, null, null, 'top')]);
      final d = KeyedDoc()..stamp(workspaceItems(w), 10);
      expect((d.items['p:t']!.v as Map)['min_tier'], 'top');
      expect(workspaceOf(d).projects.single.minTier, 'top');
      // Here under another id, without it: folded into theirs, which has it.
      final mine = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('u', 'rapp')])), 70);
      final joined = KeyedDoc.fromJson(open().merge(mine.toJson(), d.toJson(), first: true))!;
      expect(workspaceOf(joined).projects.single.minTier, 'top');
    });

    test('malformed_items_skipped', () {
      final d = KeyedDoc()
        ..stamp([
          ...workspaceItems(ws(['A'])),
          const MapEntry<String, Object?>('e:x', 'junk'),
          const MapEntry<String, Object?>('e:y', {'device': ''}),
          const MapEntry<String, Object?>('a:z', <String, Object?>{}),
        ], 10);
      final back = workspaceOf(d);
      expect(back.everywhere, isEmpty);
      expect(back.everywhereDevices, isEmpty);
      expect([for (final p in back.projects) p.name], ['A']);
    });

    test('older_save_drops_them', () {
      final p = ws(['A']);
      final d = KeyedDoc()..stamp(workspaceItems(Workspace(projects: p.projects, everywhere: [const AppRef('111', 't1', 'T1')])), 10);
      d.stamp(workspaceItems(Workspace(projects: p.projects)), 20);
      expect(d.gone.containsKey('e:111/t1'), isTrue);
      final back = workspaceOf(d);
      expect(back.everywhere, isEmpty);
      expect([for (final x in back.projects) x.id], [for (final x in p.projects) x.id]);
    });

    test('nothing there: empty, and no file', () {
      final d = open();
      expect([d.at, d.problem, names(d)], [0, null, isEmpty]);
      expect(now().existsSync(), isFalse);
    });

    test('moves the version 1 file over with every item at 0, and leaves it as it was', () {
      saveWorkspace(shared, ws(['A']));
      final before = File('$shared/workspace.json').readAsStringSync();
      final d = open();
      expect(d.at, 0);
      expect(names(d), ['A']);
      expect(now().existsSync(), isTrue);
      d.stamp = () => 100;
      d.saved(ws(['A', 'B']));
      expect([open().at, names(open())], [100, ['A', 'B']]);
      expect(File('$shared/workspace.json').readAsStringSync(), before);
      expect(Directory(dev).existsSync(), isFalse);
    });

    test("moves the device's file over before the version 1 one, and leaves both as they were", () {
      saveWorkspace(shared, ws(['old']));
      saveDeviceWorkspace(dev, 50, ws(['A']));
      final before = File('$dev/workspace.json').readAsStringSync();
      final d = open();
      expect([d.at, names(d)], [50, ['A']]);
      d.stamp = () => 100;
      d.saved(ws(['A', 'B']));
      expect(names(open()), ['A', 'B']);
      expect(File('$dev/workspace.json').readAsStringSync(), before);
      final j = jsonDecode(now().readAsStringSync()) as Map;
      expect((j['at'], j['by'], KeyedDoc.fromJson(j['doc'])!.items.length), (100, '111', 2));
    });

    test('changed in the version before after going back to it: both changes stay, taken once', () {
      saveDeviceWorkspace(dev, 50, ws(['A']));
      final d = open()..stamp = () => 100;
      d.saved(ws(['A', 'B']));
      // back in the old version, from its own file: C is added
      final old = KeyedDoc()..stamp(workspaceItems(ws(['A'])), 50);
      final a = ws(['A']).projects.single;
      old.stamp(workspaceItems(Workspace(projects: [a, Project('c', 'C')])), 200);
      File('$dev/workspace.json').writeAsStringSync(jsonEncode({'at': 200, 'doc': old.toJson()}));
      final again = open();
      expect(names(again).toSet(), {'A', 'B', 'C'});
      expect(again.at, greaterThan(200));
      expect(again.rejoin, isTrue);
      final third = open();
      expect((third.at, third.rejoin), (again.at, false));
    });

    test('a broken file goes to .bad, with a hint, and the one from before is used', () {
      saveDeviceWorkspace(dev, 50, ws(['A']));
      open();
      now().writeAsStringSync('{x');
      final d = open();
      expect([d.problem, names(d), d.rejoin], [loadOldProblem, ['A'], true]);
      expect(File('$shared/projects.json.bad').readAsStringSync(), '{x');
      Directory(dev).deleteSync(recursive: true);
      now().writeAsStringSync('{"at":1,"doc":7}');
      final e = open();
      expect([e.problem, names(e)], [loadProblem, isEmpty]);
    });

    test('a failed write leaves the old file whole and says why', () {
      final d = open()..stamp = () => 100;
      d.saved(ws(['A']));
      Directory('$shared/projects.json.tmp').createSync();
      d.saved(ws(['A', 'B']));
      expect(d.saveError, isA<FileSystemException>());
      expect(names(open()), ['A']);
    });

    test('a service that knows projects gets that name, one from before gets workspace', () async {
      for (final (knows, name, other) in [(true, 'projects', 'workspace'), (false, 'workspace', 'projects')]) {
        final c = FakeCenter()..prefsProjects = knows;
        final d = WorkspaceDoc(deviceDir: () => null, sharedDir: () => '${tmp.path}/$name');
        final s = DocSync(localDir: '${tmp.path}/l-$name', docs: [d], debounce: Duration.zero);
        d.saved(ws(['A']));
        await s.attach(c);
        expect(c.calls, ['PUT /prefs/v1/$name']);
        expect(atCenter(c, name), ['A']);
        Map<String, Object?> push(String n, String project) {
          final b = KeyedDoc.fromJson(c.docs[name]!.data)!..stamp(workspaceItems(ws([project])), d.at + 10);
          return {'what': 'prefs.$n', 'doc': {'at': d.at + 10, 'data': b.toJson()}};
        }

        s.onPush(push(other, 'no'));
        await pumpEventQueue();
        expect(names(d), ['A']);
        s.onPush(push(name, 'yes'));
        await pumpEventQueue();
        expect(names(d), ['yes']);
      }
    });

    test("the version before's bookkeeping stays with its file", () async {
      Directory(local).createSync();
      File('$local/center-sync.json').writeAsStringSync('{"store":"s1","synced":{"workspace":50}}');
      saveDeviceWorkspace(dev, 50, ws(['A']));
      final c = FakeCenter()..prefsProjects = true;
      final d = open();
      await sync(d).attach(c);
      final j = jsonDecode(File('$local/center-sync.json').readAsStringSync()) as Map;
      expect(j['synced'], {'workspace': 50, 'projects': d.at});
    });

    for (final (what, spoil) in <(String, void Function())>[
      ('gone', () => now().deleteSync()),
      ('broken', () => now().writeAsStringSync('{x')),
      ("another device's older one", () {
        final b = KeyedDoc()..stamp(workspaceItems(ws(['A'])), 50);
        now().writeAsStringSync(jsonEncode({'at': 50, 'by': '222', 'doc': b.toJson()}));
      }),
    ]) {
      test('the file is $what: the service is not written over, even after an offline change and a restart', () async {
        saveDeviceWorkspace(dev, 50, ws(['A']));
        final c = FakeCenter()..prefsProjects = true;
        final d = open();
        final s = sync(d);
        await s.attach(c);
        d.saved(Workspace(projects: [...d.workspace.projects, Project('b', 'B')]));
        await s.attach(c);
        expect(atCenter(c), ['A', 'B']);
        s.dispose();
        spoil();
        final d2 = open();
        sync(d2).dispose(); // started without the service
        d2.saved(Workspace(projects: [...d2.workspace.projects, Project('c', 'C')]));
        final d3 = open();
        await sync(d3).attach(c);
        expect(atCenter(c).toSet(), {'A', 'B', 'C'});
        expect(names(d3).toSet(), {'A', 'B', 'C'});
      });
    }

    // What the review of 2026-12-08 found: an upgrade is not a first join, and nothing taken out comes back.
    void met(String l) {
      Directory(l).createSync(recursive: true);
      File('$l/center-sync.json').writeAsStringSync('{"store":"s1","synced":{"workspace":50}}');
    }

    FakeCenter holding(KeyedDoc b, int at) =>
        FakeCenter()..prefsProjects = true..docs['projects'] = (at: at, data: b.toJson());
    Member m(String b) => Member(AppRef('1', b, b));
    List<String> at(FakeCenter c) => [
          for (final p in workspaceOf(KeyedDoc.fromJson(c.docs['projects']!.data)!).projects)
            '${p.id}:${p.name}[${p.members.map((m) => m.app.bundle).join(',')}]',
        ];

    test('upgrade after the project was deleted elsewhere and a new one took its name: the old one stays out', () async {
      for (final known in [true, false]) {
        final l = '${tmp.path}/l-$known', dv = '${tmp.path}/d-$known';
        if (known) met(l);
        final old = Workspace(projects: [Project('k', 'rapp', [m('old')])]);
        saveDeviceWorkspace(dv, 50, old);
        final b = KeyedDoc()..stamp(workspaceItems(old), 50);
        b.stamp(workspaceItems(Workspace(projects: [Project('t', 'rapp', [m('new')])])), 60);
        final c = holding(b, 60);
        final d = WorkspaceDoc(deviceDir: () => dv, sharedDir: () => '${tmp.path}/s-$known', device: () => '111');
        await DocSync(localDir: l, docs: [d], debounce: Duration.zero).attach(c);
        expect(at(c), ['t:rapp[new]'], reason: 'met before: $known');
        expect(names(d), ['rapp']);
      }
    });

    test('upgrade with two same-named projects and an unsent change: neither is folded, the change goes up', () async {
      met(local);
      final b = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('t', 'rapp', [m('a')])])), 50);
      final mine = b.copy()..stamp(workspaceItems(Workspace(projects: [Project('t', 'rapp', [m('a'), m('b')]), Project('u', 'rapp')])), 70);
      Directory(dev).createSync();
      File('$dev/workspace.json').writeAsStringSync(jsonEncode({'at': 70, 'doc': mine.toJson()}));
      final c = holding(b, 50);
      await sync(open()).attach(c);
      expect(at(c), ['t:rapp[a,b]', 'u:rapp[]']);
    });

    test('a real first join starts from the later copy of the project it folds into', () {
      final theirs = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('t', 'rapp', [m('a')])])), 50);
      final mine = theirs.copy()..stamp(workspaceItems(Workspace(projects: [Project('t', 'rapp', [m('a'), m('b')]), Project('u', 'rapp', [m('c')])])), 70);
      final d = KeyedDoc.fromJson(open().merge(mine.toJson(), theirs.toJson(), first: true))!;
      expect(workspaceOf(d).projects.single.members.map((m) => m.app.bundle), ['a', 'b', 'c']);
      expect(d.order, ['p:t']);
    });

    test('folded in the version before after going back: up again shows it once', () async {
      saveDeviceWorkspace(dev, 50, Workspace(projects: [Project('k', 'rapp', [m('a')])]));
      final d = open()..stamp = () => 100;
      d.saved(Workspace(projects: [...d.workspace.projects, Project('m', 'M')]));
      // back: the old version joins a service that has a project of the same name, and folds k into t
      final b = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('t', 'rapp', [m('z')])])), 120);
      final joined = mergeKeyed(foldSameNames(KeyedDoc.fromJson((jsonDecode(File('$dev/workspace.json').readAsStringSync()) as Map)['doc'])!, b), b);
      File('$dev/workspace.json').writeAsStringSync(jsonEncode({'at': 130, 'doc': joined.toJson()}));
      final c = holding(joined, 130);
      File('$local/center-sync.json')..createSync(recursive: true)..writeAsStringSync('{"store":"s1","synced":{"workspace":130}}');
      final up = open();
      expect(names(up)..sort(), ['M', 'rapp'], reason: 'before any service is met');
      await sync(up).attach(c);
      expect(at(c).toSet(), {'t:rapp[z,a]', 'm:M[]'});
      final order = KeyedDoc.fromJson(c.docs['projects']!.data)!.order;
      expect(order.toSet().length, order.length);
    });

    test('a first join does not fold into a project deleted here', () {
      final theirs = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('t', 'rapp')])), 50);
      final mine = theirs.copy()..stamp(workspaceItems(Workspace(projects: [Project('u', 'rapp')])), 70);
      final d = KeyedDoc.fromJson(open().merge(mine.toJson(), theirs.toJson(), first: true))!;
      expect(workspaceOf(d).projects.map((p) => p.id), ['u']);
    });

    test('a first join does not fold into a project renamed here', () {
      final theirs = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('t', 'rapp')])), 50);
      final mine = theirs.copy()..stamp(workspaceItems(Workspace(projects: [Project('t', 'other'), Project('u', 'rapp')])), 70);
      final d = KeyedDoc.fromJson(open().merge(mine.toJson(), theirs.toJson(), first: true))!;
      expect(workspaceOf(d).projects.map((p) => p.name), ['other', 'rapp']);
    });

    group('a project folded elsewhere comes back with a copy from before:', () {
      KeyedDoc doc(int at, List<Project> ps, {Map<String, String>? alias, Map<String, int>? gone}) =>
          KeyedDoc(alias: alias, gone: gone)..stamp(workspaceItems(Workspace(projects: ps)), at);
      List<String> merged(KeyedDoc a, KeyedDoc b) {
        List<String> one(KeyedDoc x, KeyedDoc y) => [
              for (final p in workspaceOf(KeyedDoc.fromJson(open().merge(x.toJson(), y.toJson(), first: false))!).projects)
                '${p.id}:${p.name}[${([for (final m in p.members) m.app.bundle]..sort()).join(',')}]',
            ]..sort();
        expect(one(a, b), one(b, a), reason: 'the same either way round');
        return one(a, b);
      }

      Project k([String name = 'rapp', String member = 'a']) => Project('k', name, [m(member)]);

      test('the same name is folded again, with the members it got meanwhile', () {
        final service = doc(100, [Project('t', 'rapp', [m('z')])], alias: {'k': 't'});
        expect(merged(doc(50, [k()]), service), ['t:rapp[a,z]']);
        expect(merged(doc(150, [k()]), service), ['t:rapp[a,z]']);
      });

      test('a renamed one stays, whichever is later', () {
        final service = doc(100, [Project('t', 'rapp', [m('z')])], alias: {'k': 't'});
        expect(merged(doc(50, [k('写作')]), service), ['k:写作[a]', 't:rapp[z]']);
        expect(merged(doc(150, [k('写作')]), service), ['k:写作[a]', 't:rapp[z]']);
      });

      test('one the service has beside the alias stays', () {
        final service = doc(100, [Project('t', 'rapp'), k('写作')], alias: {'k': 't'});
        expect(merged(doc(50, [Project('t', 'rapp')], alias: {'k': 't'}), service), ['k:写作[a]', 't:rapp[]']);
        final same = doc(100, [Project('t', 'rapp'), k()], alias: {'k': 't'});
        expect(merged(doc(50, [k()]), same), ['k:rapp[a]', 't:rapp[]']);
      });

      test('folded twice in a row, whatever the order of the aliases', () {
        for (final alias in [{'k': 't', 't': 'u'}, {'t': 'u', 'k': 't'}]) {
          final service = doc(100, [Project('u', 'rapp')], alias: alias);
          expect(merged(doc(50, [k()]), service), ['u:rapp[a]']);
          expect(merged(doc(50, [k(), Project('t', 'rapp', [m('b')])]), service), ['u:rapp[a,b]']);
        }
      });

      test('into one deleted since: gone, unless changed after that', () {
        expect(merged(doc(10, [k()]), KeyedDoc(alias: {'k': 't'}, gone: {'p:t': 20})), isEmpty);
        expect(merged(doc(10, [k()]), KeyedDoc(alias: {'k': 't'}, gone: {'p:t': 5})), ['k:rapp[a]']);
      });
    });

    test('an alias going round in a circle takes nothing out', () {
      final a = KeyedDoc(alias: {'k': 't', 't': 'k'})..stamp(workspaceItems(Workspace(projects: [Project('k', 'K')])), 10);
      final d = KeyedDoc.fromJson(open().merge(a.toJson(), KeyedDoc().toJson(), first: false))!;
      expect(workspaceOf(d).projects.single.id, 'k');
    });

    test('a copy that could not be saved is not taken for the synced one after a restart', () async {
      final c = FakeCenter()..prefsProjects = true;
      final d = open();
      final s = sync(d);
      d.saved(ws(['A']));
      await s.attach(c);
      Directory('$shared/projects.json.tmp').createSync(); // writes fail from here
      final b = KeyedDoc.fromJson(c.docs['projects']!.data)!;
      b.stamp(workspaceItems(Workspace(projects: [...d.workspace.projects, Project('y', 'Y')])), d.at + 10);
      c.docs['projects'] = (at: d.at + 10, data: b.toJson());
      await s.attach(c);
      expect(d.saveError, isNotNull);
      s.dispose();
      Directory('$shared/projects.json.tmp').deleteSync();
      final d2 = open();
      expect(names(d2), ['A']);
      final s2 = sync(d2);
      d2.saved(Workspace(projects: [...d2.workspace.projects, Project('z', 'Z')]));
      await s2.attach(c);
      expect(atCenter(c).toSet(), {'A', 'Y', 'Z'});
    });

    test('another data folder: merged with the service, also when it changes while a write is out', () async {
      for (final midway in [false, true]) {
        final c = SlowCenter()..prefsProjects = true;
        var root = '${tmp.path}/one-$midway';
        final d = WorkspaceDoc(deviceDir: () => null, sharedDir: () => root, device: () => '111');
        final s = DocSync(localDir: '${tmp.path}/l-$midway', docs: [d], debounce: Duration.zero);
        d.saved(Workspace(projects: [Project('x', 'X')]));
        await s.attach(c);
        final later = d.at + 100000;
        final other = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('q', 'Q')])), later);
        final two = '${tmp.path}/two-$midway';
        Directory(two).createSync();
        File('$two/projects.json').writeAsStringSync(jsonEncode({'at': later, 'by': '111', 'doc': other.toJson()}));
        void move() {
          root = two;
          d.reload();
        }

        if (midway) {
          d.saved(Workspace(projects: [...d.workspace.projects, Project('y', 'Y')]));
          c.during = move;
        } else {
          move();
          d.saved(Workspace(projects: [...d.workspace.projects, Project('y', 'Y')]));
        }
        await s.attach(c);
        expect(atCenter(c).toSet(), {'X', 'Y', 'Q'}, reason: 'midway: $midway');
        s.dispose();
      }
    });

    test('它叫你: the call given last wins on every device, also on a first join', () async {
      final c = FakeCenter();
      var now = DateTime(2026, 12, 11, 9);
      (HostCallDoc, DocSync) dev(String n) {
        final d = HostCallDoc(deviceDir: () => '${tmp.path}/$n/dev', clock: () => now);
        return (d, DocSync(localDir: '${tmp.path}/$n/local', docs: [d], debounce: Duration.zero, clock: () => now));
      }

      final (a, sa) = dev('a');
      final (b, sb) = dev('b');
      a.set('峻哥');
      now = now.add(const Duration(minutes: 1));
      b.set('老板');
      // a meets the service first, b later: b's is the newer one, so it wins on both.
      await sa.attach(c);
      await sb.attach(c);
      expect(b.call, '老板');
      sa.onPush({'what': 'prefs.host-call', 'doc': {'at': c.docs['host-call']!.at, 'data': c.docs['host-call']!.data}});
      await sa.attach(c);
      expect(a.call, '老板');
      // A change on a goes over.
      now = now.add(const Duration(minutes: 1));
      a.set('东家大人');
      await sa.attach(c);
      sb.onPush({'what': 'prefs.host-call', 'doc': {'at': c.docs['host-call']!.at, 'data': c.docs['host-call']!.data}});
      await sb.attach(c);
      expect(b.call, '东家大人');
      // A device that never set one takes the service's.
      final (fresh, sf) = dev('c');
      expect(fresh.call, isNull);
      await sf.attach(c);
      expect(fresh.call, '东家大人');
    });

    test('the sample the service documents reads as projects', () {
      final line = File('../services/center/api/samples/prefs.ndjson').readAsLinesSync().first;
      final w = workspaceOf(KeyedDoc.fromJson(((jsonDecode(line) as Map)['projects'] as Map)['data'])!);
      expect([w.projects.single.name, w.favorites.single.name, w.freeZoneDevices], ['rapp', 'Safari', ['123456789']]);
    });

    test('a first join folds a same-named project into the service one and notes the alias', () {
      final mine = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('m1', 'rapp', [Member(const AppRef('d1', 'b1', 'x'))])])), 0);
      final theirs = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('t1', 'rapp', [Member(const AppRef('d2', 'b2', 'y'))])])), 50);
      final d = WorkspaceDoc(deviceDir: () => null, sharedDir: () => '${tmp.path}/s');
      final merged = KeyedDoc.fromJson(d.merge(mine.toJson(), theirs.toJson(), first: true))!;
      final w = workspaceOf(merged);
      expect(w.projects.single.id, 't1');
      expect(w.projects.single.members.map((m) => m.key), ['d2/b2', 'd1/b1']);
      expect(merged.alias, {'m1': 't1'});
    });

    test('two devices each rename another project offline: both names stay', () async {
      final c = FakeCenter();
      (WorkspaceDoc, DocSync) dev(String n) {
        final d = WorkspaceDoc(deviceDir: () => '${tmp.path}/$n/dev', sharedDir: () => '${tmp.path}/$n/shared');
        return (d, DocSync(localDir: '${tmp.path}/$n/local', docs: [d], debounce: Duration.zero));
      }

      final (a, sa) = dev('a');
      final (b, sb) = dev('b');
      a.saved(ws(['A', 'B']));
      await sa.attach(c);
      await sb.attach(c);
      sa.detach(reachable: false);
      sb.detach(reachable: false);
      a.saved(a.workspace..projects[0].name = 'A2');
      await Future<void>.delayed(const Duration(milliseconds: 5));
      b.saved(b.workspace..projects[1].name = 'B2');
      await sb.attach(c);
      await sa.attach(c);
      await sb.attach(c);
      for (final d in [a, b]) {
        expect(d.workspace.projects.map((p) => p.name), ['A2', 'B2']);
      }
    });

    test('fields of a project this version does not know stay', () {
      final theirs = Workspace.fromJson({
        'version': 1,
        'projects': [{'id': 't1', 'name': 'rapp', 'repo': 'x', 'more': {'a': 1}}],
      });
      theirs.projects.single.name = 'new';
      final v = (theirs.toJson()['projects'] as List).single as Map;
      expect([v['name'], v['repo'], v['more']], ['new', 'x', {'a': 1}]);
      final mine = KeyedDoc()..stamp([const MapEntry('p:m1', {'id': 'm1', 'name': 'new', 'mine': 2})], 0);
      final merged = foldSameNames(mine, KeyedDoc()..stamp(workspaceItems(theirs), 50));
      final w = merged.items['p:t1']!.v as Map;
      expect((w['id'], w['repo'], w['mine']), ('t1', 'x', 2));
    });

    test('a first join keeps the device tags of both same-named projects', () {
      final mine = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('m1', 'rapp', [], false, ['111', '222'])])), 0);
      final theirs = KeyedDoc()..stamp(workspaceItems(Workspace(projects: [Project('t1', 'rapp', [], false, ['222', '333'])])), 50);
      final d = WorkspaceDoc(deviceDir: () => null, sharedDir: () => '${tmp.path}/s');
      final merged = KeyedDoc.fromJson(d.merge(mine.toJson(), theirs.toJson(), first: true))!;
      expect(workspaceOf(merged).projects.single.devices, ['222', '333', '111']);
    });

    test('devices tagged with 自由区 sync as their own items and merge from both sides', () {
      final mine = KeyedDoc()..stamp(workspaceItems(Workspace(freeZoneDevices: ['111'])), 0);
      final theirs = KeyedDoc()..stamp(workspaceItems(Workspace(freeZoneDevices: ['222'])), 50);
      expect(mine.items.keys, ['z:111']);
      final d = WorkspaceDoc(deviceDir: () => null, sharedDir: () => '${tmp.path}/s');
      final merged = KeyedDoc.fromJson(d.merge(mine.toJson(), theirs.toJson(), first: true))!;
      expect(workspaceOf(merged).freeZoneDevices.toSet(), {'111', '222'});
    });
  });

  group('rules', () {
    test('a change goes up as a version, the newest wins everywhere, the older one stays in the history', () async {
      final c = FakeCenter();
      final d1 = '${tmp.path}/r1', d2 = '${tmp.path}/r2';
      Directory(d1).createSync();
      Directory(d2).createSync();
      File('$d1/claude.json').writeAsStringSync('{"v":1}');
      File('$d1/claude.json').setLastModifiedSync(DateTime.fromMillisecondsSinceEpoch(1000));
      var applied = 0;
      final r1 = RulesSync(dir: () => d1, localDir: '${tmp.path}/l1', device: () => '111111111');
      final r2 = RulesSync(dir: () => d2, localDir: '${tmp.path}/l2', device: () => '222222222', onApplied: () => applied++);
      await r1.attach(c);
      await r2.attach(c);
      expect(File('$d2/claude.json').readAsStringSync(), '{"v":1}');
      expect(applied, 1);
      File('$d2/claude.json').writeAsStringSync('{"v":2}');
      File('$d2/claude.json').setLastModifiedSync(DateTime.fromMillisecondsSinceEpoch(5000));
      r2.changed();
      await r2.attach(c);
      await r1.attach(c);
      expect(File('$d1/claude.json').readAsStringSync(), '{"v":2}');
      final h = await r1.history('claude');
      expect(h.length, 2);
      expect(await r1.version('claude', h.last), '{"v":1}');
      // restore the old one: a new version
      await r1.restore('claude', '{"v":1}');
      await r2.attach(c);
      expect(File('$d2/claude.json').readAsStringSync(), '{"v":1}');
      expect((await r1.history('claude')).length, 3);
      // cleanup keeps the current one
      final cur = (await r1.history('claude')).first;
      expect(await r1.dropBefore('claude', cur.at + 1), 2);
      expect((await r1.history('claude')).single.at, cur.at);
    });

    test('a delete goes to every device', () async {
      final c = FakeCenter();
      final d1 = '${tmp.path}/r1', d2 = '${tmp.path}/r2';
      Directory(d1).createSync();
      File('$d1/x.json').writeAsStringSync('{}');
      final r1 = RulesSync(dir: () => d1, localDir: '${tmp.path}/l1', device: () => '1');
      final r2 = RulesSync(dir: () => d2, localDir: '${tmp.path}/l2', device: () => '2');
      await r1.attach(c);
      await r2.attach(c);
      expect(File('$d2/x.json').existsSync(), isTrue);
      File('$d1/x.json').deleteSync();
      await r1.attach(c);
      await r2.attach(c);
      expect(File('$d2/x.json').existsSync(), isFalse);
    });
  });

  group('pins', () {
    test('a pin shows on the other device, and an unpin removes it there', () async {
      final c = FakeCenter();
      final p1 = '${tmp.path}/c1', p2 = '${tmp.path}/c2';
      Directory(p1).createSync();
      File('$p1/20261202-120000-笔记.md').writeAsStringSync('你好');
      final added = <String>[], removed = <String>[];
      final s1 = PinsSync(dir: () => p1, localDir: '${tmp.path}/l1');
      final s2 = PinsSync(dir: () => p2, localDir: '${tmp.path}/l2', onFiles: (a, r) {
        added.addAll(a);
        removed.addAll(r);
      });
      await s1.attach(c);
      await s2.attach(c);
      expect(File('$p2/20261202-120000-笔记.md').readAsStringSync(), '你好');
      expect(added.single, endsWith('笔记.md'));
      File('$p1/20261202-120000-笔记.md').deleteSync();
      await s1.attach(c);
      await s2.attach(c);
      expect(File('$p2/20261202-120000-笔记.md').existsSync(), isFalse);
      expect(removed.single, endsWith('笔记.md'));
      // nothing comes back on later passes
      await s1.attach(c);
      expect(File('$p1/20261202-120000-笔记.md').existsSync(), isFalse);
    });
  });

  group('inputs', () {
    test('own records go up once; other devices come down into the cache; a drop removes old months here', () async {
      final c = FakeCenter();
      final own1 = '${tmp.path}/dev1/inputs', own2 = '${tmp.path}/dev2/inputs';
      Directory(own1).createSync(recursive: true);
      File('$own1/2026-11-30.jsonl').writeAsStringSync(
          '${jsonEncode({'id': 'a', 'ts': '2026-11-30T10:00:00+09:00', 'from': {'id': '111'}, 'text': '旧的'})}\n'
          '${jsonEncode({'id': 'b', 'ts': '2026-11-30T11:00:00+09:00', 'from': {'id': '111'}, 'text': '你好'})}\n'
          '{"id":"torn"');
      var news = 0;
      final i1 = InputsSync(ownDir: () => own1, localDir: '${tmp.path}/l1', device: () => '111');
      final i2 = InputsSync(ownDir: () => own2, localDir: '${tmp.path}/l2', device: () => '222', onNew: () => news++);
      await i1.attach(c);
      expect(c.records.length, 2);
      await i1.attach(c);
      expect(c.records.length, 2, reason: 'sent once');
      await i2.attach(c);
      final cached = File('${tmp.path}/l2/inputs-cache/111/2026-11-30.jsonl').readAsStringSync();
      expect(const LineSplitter().convert(cached).length, 2);
      expect(news, 1);
      final dropped = await i2.drop('2026-12');
      expect(dropped, 2);
      expect(File('${tmp.path}/l2/inputs-cache/111/2026-11-30.jsonl').existsSync(), isFalse);
      i1.onPush({'what': 'inputs.dropped', 'before': '2026-12'});
      expect(File('$own1/2026-11-30.jsonl').existsSync(), isFalse);
    });
  });

  test('a record taken out here is taken out on the other device', () async {
    final c = FakeCenter();
    final own1 = '${tmp.path}/dev1/inputs';
    Directory(own1).createSync(recursive: true);
    File('$own1/2026-12-01.jsonl').writeAsStringSync('${jsonEncode({'id': 'a', 'ts': '2026-12-01T10:00:00+09:00', 'from': {'id': '111'}, 'text': 'x'})}\n');
    final i1 = InputsSync(ownDir: () => own1, localDir: '${tmp.path}/l1', device: () => '111');
    final i2 = InputsSync(ownDir: () => null, localDir: '${tmp.path}/l2', device: () => '222');
    await i1.attach(c);
    await i2.attach(c);
    File('$own1/2026-12-01.jsonl').writeAsStringSync('');
    i1.removed('a');
    await i1.attach(c);
    await i2.attach(c);
    final lines = [
      for (final f in Directory('${tmp.path}/l2/inputs-cache/111').listSync().whereType<File>())
        ...const LineSplitter().convert(f.readAsStringSync()),
    ];
    expect(lines.map(jsonDecode), contains(containsPair('deleted', true)));
    expect(c.records.single.rec['deleted'], true);
  });

  test('size lines: per block and in all', () {
    expect(sizeOver({'prefs': 1, 'inputs': 1}), isEmpty);
    expect(sizeOver({'inputs': 600 << 20}), {'inputs'});
    expect(sizeOver({'inputs': 499 << 20, 'pins': 63 << 20, 'state': 500 << 20}), {'total'});
  });
}
