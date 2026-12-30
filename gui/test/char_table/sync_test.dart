// Pictures from the Mac to the phone (iOS spec §8.2, plan Task 11): the export of the newest computer that has one, only
// the files not here yet, pieced from chunks and checked by sha256, kept out of backups, the old files pruned.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/cache.dart';
import 'package:rapp/char_table/sync.dart';
import 'package:rapp/hub_client.dart';

import '../fakes.dart';

final _fixture = File('test/fixtures/char_table/ios-index.json').readAsStringSync();

/// One computer's export: its index.json and the files it names, by `<sha256>.<ext>`.
class _Export {
  _Export(this.index, this.files);
  final Map<String, dynamic> index;
  final Map<String, Uint8List> files;
}

/// The fixture's export made at [madeAt], every file given real bytes: [content] by `<device>/<rel>` (theme files under
/// `theme/<rel>`), else that key itself. [declare] overrides a file's declared byte count. [backdrop] false: an export
/// with no table pictures (`"theme": null`), as a public build with no theme installed writes it.
_Export _make(String madeAt,
    {Map<String, List<int>> content = const {}, Map<String, int> declare = const {}, bool backdrop = true}) {
  final index = jsonDecode(_fixture) as Map<String, dynamic>..['made_at'] = madeAt;
  final files = <String, Uint8List>{};
  void fill(String prefix, Map<String, dynamic> entry) {
    final fs = (entry['files'] as Map?)?.cast<String, dynamic>() ?? {};
    for (final rel in fs.keys.toList()) {
      final key = '$prefix/$rel';
      final bytes = Uint8List.fromList(content[key] ?? utf8.encode(key));
      final sha = sha256.convert(bytes).toString();
      fs[rel] = {'sha256': sha, 'bytes': declare[key] ?? bytes.length};
      files['$sha.${rel.split('.').last}'] = bytes;
    }
  }

  fill('@default', index['recruit'] as Map<String, dynamic>);
  for (final p in (index['packs'] as List).cast<Map<String, dynamic>>()) {
    fill(p['device'] as String, p);
  }
  if (backdrop) {
    fill('theme', index['theme'] as Map<String, dynamic>);
  } else {
    index['theme'] = null;
  }
  return _Export(index, files);
}

/// No answer at all.
const _silent = #silent;

/// The computers' `rt_index` and `rt_file`: [exports] by device, a [_Export], null for none, or [_silent].
class _Api implements RtExportApi {
  _Api(this.exports);
  final Map<String, Object?> exports;
  final asked = <String>[];
  final chunks = <({String device, String name, int from, int len})>[];

  /// Names whose every chunk comes back with its first byte flipped.
  final spoil = <String>{};

  @override
  Future<Map<String, dynamic>> index(String device) async {
    asked.add(device);
    final e = exports[device];
    if (e == _silent) return Completer<Map<String, dynamic>>().future;
    if (e is! _Export) throw RtExportException('none');
    return jsonDecode(jsonEncode(e.index)) as Map<String, dynamic>;
  }

  @override
  Future<({Uint8List data, int size})> chunk(String device, String name, int from, int len) async {
    chunks.add((device: device, name: name, from: from, len: len));
    final bytes = (exports[device] as _Export).files[name]!;
    final data = Uint8List.fromList(bytes.sublist(from, min(from + len, bytes.length)));
    if (spoil.contains(name) && data.isNotEmpty) data[0] ^= 0xff;
    return (data: data, size: bytes.length);
  }
}

/// The sha256 [e] gives the file [key] (`<device>/<rel>` or `theme/<rel>`).
String _sha(_Export e, String key) {
  final cut = key.indexOf('/');
  final (prefix, rel) = (key.substring(0, cut), key.substring(cut + 1));
  final entry = prefix == 'theme'
      ? e.index['theme']
      : prefix == '@default'
          ? e.index['recruit']
          : (e.index['packs'] as List).firstWhere((p) => p['device'] == prefix);
  return (entry['files'][rel] as Map)['sha256'] as String;
}

void main() {
  late Directory tmp;
  late Directory root;
  late List<String> noBackup;
  late CharTableCache cache;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('char-table-sync');
    root = Directory('${tmp.path}/char-table');
    noBackup = [];
    cache = CharTableCache(root, noBackup: (p) async => noBackup.add(p));
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  CharTableSync sync(_Api api, List<String> online, {Duration? ask}) =>
      CharTableSync(api: api, cache: cache, online: () => online, ask: ask ?? const Duration(seconds: 3));

  Map<String, dynamic> json(String name) =>
      jsonDecode(File('${root.path}/$name').readAsStringSync()) as Map<String, dynamic>;

  test('the newest made_at among online devices wins', () async {
    final a = _make('2026-12-28T10:00:00Z'), b = _make('2026-12-28T11:00:00Z');
    final api = _Api({'a': a, 'b': b, 'c': null, 'd': _make('2026-12-28T12:00:00Z')});
    final s = sync(api, ['a', 'b', 'c']);
    expect(await s.once(), SyncResult.updated);
    expect(s.from, 'b');
    expect((await cache.index())!['made_at'], '2026-12-28T11:00:00Z');
    expect(api.asked.toSet(), {'a', 'b', 'c'});
    expect(api.chunks.map((c) => c.device).toSet(), {'b'});
    expect(json('from.json')['device'], 'b');
  });

  // The backdrop (table-bg, table-fg) comes only with an export whose computer has the theme; a public build without
  // one writes `"theme": null`. So the packs come from the newest export and the backdrop from the newest that has one.
  Map<String, List<int>> bg(String tag) =>
      {'theme/table-bg.png': utf8.encode('bg $tag'), 'theme/table-fg.png': utf8.encode('fg $tag')};

  test('the newest export has no backdrop: its packs, the older one\'s backdrop', () async {
    final a = _make('2026-12-28T10:00:00Z', content: {...bg('a'), '250068177/idle.png': utf8.encode('old outfit')});
    final b = _make('2026-12-28T11:00:00Z', content: {'250068177/idle.png': utf8.encode('new outfit')}, backdrop: false);
    final api = _Api({'a': a, 'b': b});
    final s = sync(api, ['a', 'b']);
    expect(await s.once(), SyncResult.updated);
    expect(s.from, 'b');
    expect(s.themeFrom, 'a');
    final index = (await cache.index())!;
    expect(index['made_at'], '2026-12-28T11:00:00Z');
    expect(index['packs'], b.index['packs']);
    expect(index['theme'], a.index['theme']);
    final routes = json('routes.json');
    expect(routes['packs/250068177/idle.png'], 'files/${_sha(b, '250068177/idle.png')}.png');
    expect(routes['theme/table-bg.png'], 'files/${_sha(a, 'theme/table-bg.png')}.png');
    expect(routes['theme/table-fg.png'], 'files/${_sha(a, 'theme/table-fg.png')}.png');
    for (final v in routes.values) {
      expect(File('${root.path}/$v').existsSync(), isTrue, reason: '$v');
    }
    // Each file from the computer whose index names it.
    final theme = {_sha(a, 'theme/table-bg.png'), _sha(a, 'theme/table-fg.png')};
    for (final c in api.chunks) {
      expect(c.device, theme.contains(c.name.split('.').first) ? 'a' : 'b', reason: c.name);
    }
    expect(api.chunks.map((c) => c.device).toSet(), {'a', 'b'});
    // The next round is the same, nothing asked again.
    api.chunks.clear();
    expect(await s.once(), SyncResult.same);
    expect(api.chunks, isEmpty);
  });

  test('no export has a backdrop: the newest, no backdrop', () async {
    final a = _make('2026-12-28T10:00:00Z', backdrop: false), b = _make('2026-12-28T11:00:00Z', backdrop: false);
    final s = sync(_Api({'a': a, 'b': b}), ['a', 'b']);
    expect(await s.once(), SyncResult.updated);
    expect(s.from, 'b');
    expect(s.themeFrom, isNull);
    final index = (await cache.index())!;
    expect(index['made_at'], '2026-12-28T11:00:00Z');
    expect(index['theme'], isNull);
    expect(json('routes.json').keys.where((k) => k.startsWith('theme/')), isEmpty);
  });

  test('both have a backdrop: the newest one\'s, all from it', () async {
    final a = _make('2026-12-28T10:00:00Z', content: bg('a')), b = _make('2026-12-28T11:00:00Z', content: bg('b'));
    final api = _Api({'a': a, 'b': b});
    final s = sync(api, ['a', 'b']);
    expect(await s.once(), SyncResult.updated);
    expect((s.from, s.themeFrom), ('b', 'b'));
    expect((await cache.index())!['theme'], b.index['theme']);
    expect(json('routes.json')['theme/table-bg.png'], 'files/${_sha(b, 'theme/table-bg.png')}.png');
    expect(api.chunks.map((c) => c.device).toSet(), {'b'});
  });

  test('the computer with the newest backdrop goes offline: the newest backdrop of the rest', () async {
    final a = _make('2026-12-28T09:00:00Z', content: bg('a'));
    final b = _make('2026-12-28T10:00:00Z', content: bg('b'));
    final c = _make('2026-12-28T11:00:00Z', backdrop: false);
    final online = ['a', 'b', 'c'];
    final api = _Api({'a': a, 'b': b, 'c': c});
    final s = CharTableSync(api: api, cache: cache, online: () => online);
    expect(await s.once(), SyncResult.updated);
    expect((s.from, s.themeFrom), ('c', 'b'));
    expect((await cache.index())!['theme'], b.index['theme']);

    online.remove('b');
    api.chunks.clear();
    expect(await s.once(), SyncResult.updated);
    expect((s.from, s.themeFrom), ('c', 'a'));
    expect((await cache.index())!['theme'], a.index['theme']);
    expect(json('routes.json')['theme/table-bg.png'], 'files/${_sha(a, 'theme/table-bg.png')}.png');
    expect(api.chunks.map((c) => c.device).toSet(), {'a'});

    // None with a backdrop left online: the one in use stays (森·太一 12-31: a Mac offline for a while must not take the
    // table away), and nothing is asked for.
    online.remove('a');
    api.chunks.clear();
    expect(await s.once(), SyncResult.same);
    expect((s.from, s.themeFrom), ('c', 'a'));
    expect((await cache.index())!['theme'], a.index['theme']);
    expect(api.chunks, isEmpty);
  });

  test('none online has a backdrop: the cached one stays, with the newest packs', () async {
    final a = _make('2026-12-28T10:00:00Z', content: bg('a'));
    expect(await sync(_Api({'a': a}), ['a']).once(), SyncResult.updated);
    // A restart; the Mac with the backdrop is offline, a public one has a newer export.
    final b = _make('2026-12-28T11:00:00Z', content: {'250068177/idle.png': utf8.encode('new outfit')}, backdrop: false);
    final api = _Api({'b': b});
    final s = sync(api, ['b']);
    expect(await s.once(), SyncResult.updated);
    expect(s.from, 'b');
    final index = (await cache.index())!;
    expect(index['made_at'], '2026-12-28T11:00:00Z');
    expect(index['packs'], b.index['packs']);
    expect(index['theme'], a.index['theme']);
    expect(json('routes.json')['theme/table-bg.png'], 'files/${_sha(a, 'theme/table-bg.png')}.png');
    expect(api.chunks.where((c) => c.name.startsWith(_sha(a, 'theme/table-bg.png'))), isEmpty);
    api.chunks.clear();
    expect(await s.once(), SyncResult.same);
    expect(api.chunks, isEmpty);
  });

  test('a cached backdrop whose files are gone is not kept', () async {
    final a = _make('2026-12-28T10:00:00Z', content: bg('a'));
    expect(await sync(_Api({'a': a}), ['a']).once(), SyncResult.updated);
    File('${root.path}/files/${_sha(a, 'theme/table-bg.png')}.png').deleteSync();
    final b = _make('2026-12-28T11:00:00Z', backdrop: false);
    final s = sync(_Api({'b': b}), ['b']);
    expect(await s.once(), SyncResult.updated);
    expect((await cache.index())!['theme'], isNull);
  });

  test('a half backdrop (one of the two pictures) counts as none', () async {
    final a = _make('2026-12-28T10:00:00Z', content: bg('a'));
    final b = _make('2026-12-28T11:00:00Z', content: bg('b'));
    (b.index['theme']['files'] as Map).remove('table-fg.png');
    final s = sync(_Api({'a': a, 'b': b}), ['a', 'b']);
    expect(await s.once(), SyncResult.updated);
    expect((s.from, s.themeFrom), ('b', 'a'));
    expect((await cache.index())!['theme'], a.index['theme']);
  });

  test('a device silent for 3 s is skipped', () async {
    expect(CharTableSync(api: _Api({}), cache: cache, online: () => []).ask, const Duration(seconds: 3));
    final api = _Api({'quiet': _silent, 'b': _make('2026-12-28T11:00:00Z')});
    final s = sync(api, ['quiet', 'b'], ask: const Duration(milliseconds: 200));
    expect(await s.once().timeout(const Duration(seconds: 5)), SyncResult.updated);
    expect(s.from, 'b');
  });

  test('only missing files are asked for', () async {
    final api = _Api({'a': _make('2026-12-28T10:00:00Z')});
    final s = sync(api, ['a']);
    expect(await s.once(), SyncResult.updated);
    // The recruit's two, one pack's one, the two theme pictures.
    expect(api.chunks.map((c) => c.name).toSet(), hasLength(5));
    api.chunks.clear();

    final next = _make('2026-12-28T10:05:00Z', content: {'250068177/idle.png': utf8.encode('a new outfit')});
    api.exports['a'] = next;
    expect(await s.once(), SyncResult.updated);
    expect(api.chunks.map((c) => c.name), ['${_sha(next, '250068177/idle.png')}.png']);
  });

  test('a file is put together from chunks', () async {
    final big = List<int>.generate(600000, (i) => (i * 7) & 0xff);
    final e = _make('2026-12-28T10:00:00Z', content: {'250068177/idle.png': big});
    final api = _Api({'a': e});
    expect(await sync(api, ['a']).once(), SyncResult.updated);
    final name = '${_sha(e, '250068177/idle.png')}.png';
    final asked = api.chunks.where((c) => c.name == name).toList();
    expect(rtChunk, 262144);
    expect(asked.map((c) => (c.from, c.len)), [(0, rtChunk), (rtChunk, rtChunk), (2 * rtChunk, 600000 - 2 * rtChunk)]);
    expect(File('${root.path}/files/$name').readAsBytesSync(), big);
  });

  test('a wrong sha256 is asked once more, then the update fails and the old index stays', () async {
    final api = _Api({'a': _make('2026-12-28T10:00:00Z')});
    final s = sync(api, ['a']);
    expect(await s.once(), SyncResult.updated);

    final next = _make('2026-12-28T10:05:00Z', content: {'250068177/idle.png': utf8.encode('spoilt on the way')});
    final name = '${_sha(next, '250068177/idle.png')}.png';
    api.exports['a'] = next;
    api.spoil.add(name);
    api.chunks.clear();
    expect(await s.once(), SyncResult.failed);
    expect(api.chunks.where((c) => c.name == name && c.from == 0), hasLength(2));
    expect((await cache.index())!['made_at'], '2026-12-28T10:00:00Z');
    expect(await cache.has(name), isFalse);
  });

  test('a still over 4 MB is refused', () async {
    expect(rtStillMax, 4 << 20);
    expect(rtModelMax, 8 << 20);
    final e = _make('2026-12-28T10:00:00Z', declare: {'250068177/idle.png': (4 << 20) + 1});
    final api = _Api({'a': e});
    expect(await sync(api, ['a']).once(), SyncResult.failed);
    expect(api.chunks, isEmpty);
    expect(await cache.index(), isNull);
  });

  test('routes point every pack file and both theme pictures at files/', () async {
    final e = _make('2026-12-28T10:00:00Z');
    expect(await sync(_Api({'a': e}), ['a']).once(), SyncResult.updated);
    final routes = json('routes.json');
    expect(routes, {
      for (final k in ['@default/idle.png', '@default/tint/idle.png', '250068177/idle.png'])
        'packs/$k': 'files/${_sha(e, k)}.png',
      'theme/table-bg.png': 'files/${_sha(e, 'theme/table-bg.png')}.png',
      'theme/table-fg.png': 'files/${_sha(e, 'theme/table-fg.png')}.png',
    });
    for (final v in routes.values) {
      expect(File('${root.path}/$v').existsSync(), isTrue, reason: '$v');
    }
  });

  test('page-index has relative paths and no files', () async {
    expect(await sync(_Api({'a': _make('2026-12-28T10:00:00Z')}), ['a']).once(), SyncResult.updated);
    final page = json('page-index.json');
    expect(page.keys.toSet(), {'recruit', 'packs'});
    final recruit = page['recruit'] as Map;
    expect(recruit.containsKey('files'), isFalse);
    expect(recruit['states'], {'idle': 'idle.png', 'report': 'report.png', 'wait': 'wait.png', 'work': 'work.png'});
    expect(recruit['tint'], {'idle': 'tint/idle.png'});
    final packs = (page['packs'] as List).cast<Map>();
    expect(packs.map((p) => p['device']), ['250068177', '250068178']);
    expect(packs.any((p) => p.containsKey('files')), isFalse);
    expect(packs[0]['outfit'], {'level': 2, 'kind': 'smith'});
    expect(packs[1]['ok'], isFalse);
    expect(packs[1]['problems'], isNotEmpty);
    expect(jsonEncode(page).contains(root.path), isFalse);
  });

  test('prune keeps the files of the last two indexes', () async {
    final api = _Api({});
    final s = sync(api, ['a']);
    final names = <String>[];
    for (final (i, t) in ['10:00', '10:05', '10:10'].indexed) {
      final e = _make('2026-12-28T$t:00Z', content: {'250068177/idle.png': utf8.encode('outfit $i')});
      api.exports['a'] = e;
      expect(await s.once(), SyncResult.updated);
      names.add('${_sha(e, '250068177/idle.png')}.png');
    }
    // Under 300 MB nothing goes.
    await cache.prune();
    expect(await Future.wait(names.map(cache.has)), [true, true, true]);
    await cache.prune(maxBytes: 0);
    expect(await Future.wait(names.map(cache.has)), [false, true, true]);
    for (final v in json('routes.json').values) {
      expect(File('${root.path}/$v').existsSync(), isTrue, reason: '$v');
    }
  });

  test('no export anywhere is none and writes nothing', () async {
    expect(await sync(_Api({}), []).once(), SyncResult.none);
    final api = _Api({'a': null, 'b': null});
    final s = sync(api, ['a', 'b']);
    expect(await s.once(), SyncResult.none);
    expect(api.asked.toSet(), {'a', 'b'});
    expect(s.from, isNull);
    expect(root.existsSync(), isFalse);
    expect(noBackup, isEmpty);
  });

  test('the same made_at again is same and asks for no file', () async {
    final api = _Api({'a': _make('2026-12-28T10:00:00Z')});
    final s = sync(api, ['a']);
    expect(await s.once(), SyncResult.updated);
    api.chunks.clear();
    expect(await s.once(), SyncResult.same);
    expect(api.chunks, isEmpty);
    expect(s.from, 'a');
  });

  test('the cache folder is kept out of backups', () async {
    expect(await sync(_Api({'a': _make('2026-12-28T10:00:00Z')}), ['a']).once(), SyncResult.updated);
    expect(noBackup, [root.path]);
  });

  test('the computer it came from is read back after a restart, and still wins a tie', () async {
    final e = _make('2026-12-28T10:00:00Z');
    expect(await sync(_Api({'b': e}), ['b']).once(), SyncResult.updated);
    // A restart: a new sync over the same cache, that computer offline now.
    final later = sync(_Api({}), ['c']);
    expect(await later.once(), SyncResult.none);
    expect(later.from, 'b');
    // Two computers with the same export: the one it came from wins.
    final tie = sync(_Api({'a': e, 'b': e}), ['a', 'b']);
    expect(await tie.once(), SyncResult.same);
    expect(tie.from, 'b');
  });

  test('HubRtExport asks the hub for rt_index and rt_file and reads the base64', () async {
    final calls = <(String, String, Map<String, Object?>)>[];
    final hub = _Hub((id, act, args) async {
      calls.add((id, act, args));
      return switch ((id, act)) {
        ('a', 'rt_index') => {'ok': true, 'index': {'v': 1, 'made_at': 'x'}},
        ('a', 'rt_file') => {'ok': true, 'data': base64Encode([1, 2, 3]), 'size': 9},
        _ => {'ok': false, 'error': 'none'},
      };
    });
    final api = HubRtExport(hub);
    expect(await api.index('a'), {'v': 1, 'made_at': 'x'});
    final c = await api.chunk('a', 'f.png', 3, 3);
    expect(c.data, [1, 2, 3]);
    expect(c.size, 9);
    expect((calls[1].$1, calls[1].$2), ('a', 'rt_file'));
    expect(calls[1].$3, {'name': 'f.png', 'from': 3, 'len': 3});
    await expectLater(api.index('b'), throwsA(isA<RtExportException>().having((e) => e.error, 'error', 'none')));
  });
}

/// The hub, its `chat` answered by [answer].
class _Hub extends HubClient {
  _Hub(this.answer) : super(FakeTransport());
  final Future<Map<String, dynamic>> Function(String id, String act, Map<String, Object?> args) answer;

  @override
  Future<Map<String, dynamic>> chat(String id, String act, Map<String, Object?> args) => answer(id, act, args);
}
