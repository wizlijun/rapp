// The phone's pictures straight from the center service (round-table data spec 2026-12-31, plan Task 8): the outfit each
// Host wears, the recruit and the theme in use, their pieces put together and checked; what the center service lacks comes
// from the computers' export, and with it out of reach the last set stays.
import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/cache.dart';
import 'package:rapp/char_table/center.dart';
import 'package:rapp/char_table/sync.dart';
import 'package:rapp/state/state_link.dart';

String _shaOf(List<int> b) => sha256.convert(b).toString();

/// A center service with [docs]; the pieces of pictures are read by name only, never in [all].
class _Center implements RtCenter {
  final docs = <String, Object?>{};
  final read = <String>[];
  bool down = false;

  /// How much a piece holds: the service's 180 KB, fewer to have more pieces.
  int cut = 180 * 1024;

  @override
  Future<Map<String, Object?>> all() async {
    if (down) throw const StateLinkError(0);
    return {
      'store': 's1',
      for (final e in docs.entries)
        if (!e.key.startsWith('hfb-')) e.key: {'at': 1, 'data': jsonDecode(jsonEncode(e.value))},
    };
  }

  @override
  Future<Object?> doc(String name) async {
    if (down) throw const StateLinkError(0);
    read.add(name);
    return docs[name];
  }

  /// [bytes] as a picture of [id]: its pieces put here, its entry given back.
  Map<String, Object?> file(String id, List<int> bytes) {
    final sha = _shaOf(bytes);
    var k = 0;
    for (var at = 0; at < bytes.length; at += cut) {
      docs['hfb-${id.substring(3)}-${sha.substring(0, 16)}-${k++}'] = {
        'data': base64Encode(bytes.sublist(at, min(at + cut, bytes.length))),
      };
    }
    return {'mime': 'image/webp', 'sha256': sha, 'size': bytes.length, 'parts': k};
  }

  /// A character's pictures: the four states and one mask, each with bytes of its own by [tag].
  Map<String, Object?> figure(String id, String tag) => {
        for (final s in ['idle', 'work', 'report', 'wait']) '$s.webp': file(id, utf8.encode('$tag $s')),
        'tint/idle.webp': file(id, utf8.encode('$tag mask')),
      };

  Map<String, Object?> manifest(String name) => {
        'v': 1,
        'kind': 'stills',
        'name': name,
        'color': '#2B8A7E',
        'states': {'idle': 'idle.png'},
        'framing': {'x': 0.5, 'y': 0.2, 'scale': 1.1},
        'outfit': {'level': 2, 'kind': 'smith'},
      };

  void card(String id, String device, {String status = 'sealed'}) {
    final face = docs.putIfAbsent('host-face', () => {'v': 1, 'cards': <String, Object?>{}}) as Map;
    (face['cards'] as Map)[id] = {'v': 1, 'id': id, 'device': device, 'status': status};
  }

  void wears(String card, String tag, {String outfit = 'of-aaaaaaaa'}) => docs['host-wear-$card'] = <String, Object?>{
        'v': 1,
        'id': card,
        'worn': {'outfit': outfit, 'since': '2026-12-31T00:00:00Z', 'by': 'host'},
        'outfits': {
          outfit: {'name': 'l2-smith', 'level': 2, 'kind': 'smith', 'manifest': manifest(tag), 'files': figure(card, tag)},
        },
      };

  void theme(String id, String tag, {List<String> parts = const ['table-bg', 'table-fg', 'docs-1', 'docs-2', 'docs-3']}) {
    docs['rt-theme'] = {
      'v': 1,
      'use': id,
      'items': {
        id: {'name': tag, 'status': 'ready'},
      },
    };
    docs['rt-theme-$id'] = {
      'v': 1,
      'id': id,
      'config': {'v': 1, 'name': tag, 'size': [3072, 1728]},
      'files': {for (final p in parts) '$p.webp': file(id, utf8.encode('$tag $p'))},
    };
  }

  void recruit(String id, String tag) {
    docs['rt-recruit'] = {
      'v': 1,
      'use': id,
      'items': {
        id: {'name': tag, 'status': 'ready'},
      },
    };
    docs['rt-recruit-$id'] = {'v': 1, 'id': id, 'config': manifest(tag), 'files': figure(id, tag)};
  }

  List<String> get pieces => read.where((n) => n.startsWith('hfb-')).toList();
}

/// A computer's export of two Hosts, a recruit and the backdrop, every file with bytes of its own.
class _Api implements RtExportApi {
  String madeAt = '2026-12-31T10:00:00Z';
  final files = <String, Uint8List>{};
  final asked = <String>[];

  Map<String, Object?> _entry(String text) {
    final b = Uint8List.fromList(utf8.encode(text));
    files['${_shaOf(b)}.png'] = b;
    return {'sha256': _shaOf(b), 'bytes': b.length};
  }

  Map<String, Object?> _pack(String device) => {
        'device': device,
        'ok': true,
        'name': 'mac $device',
        'states': {'idle': 'idle.png'},
        'files': {'idle.png': _entry('mac $device')},
      };

  @override
  Future<Map<String, dynamic>> index(String device) async => jsonDecode(jsonEncode({
        'v': 1,
        'made_at': madeAt,
        'recruit': _pack('@default'),
        'packs': [_pack('d1'), _pack('d2')],
        'theme': {
          'files': {'table-bg.png': _entry('mac bg'), 'table-fg.png': _entry('mac fg')},
        },
      })) as Map<String, dynamic>;

  @override
  Future<({Uint8List data, int size})> chunk(String device, String name, int from, int len) async {
    asked.add(name);
    final b = files[name]!;
    return (data: Uint8List.fromList(b.sublist(from, min(from + len, b.length))), size: b.length);
  }
}

void main() {
  late Directory tmp, root;
  late CharTableCache cache;
  late _Center center;
  late _Api api;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('char-table-center');
    root = Directory('${tmp.path}/char-table');
    cache = CharTableCache(root);
    center = _Center();
    api = _Api();
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  CharTableSync sync({List<String> online = const [], bool linked = true}) =>
      CharTableSync(api: api, cache: cache, online: () => online, center: () => linked ? center : null);

  Map<String, dynamic> json(String name) =>
      jsonDecode(File('${root.path}/$name').readAsStringSync()) as Map<String, dynamic>;

  /// What the page gets at [route]: the text of the file its route leads to; null without one.
  String? at(String route) {
    final to = json('routes.json')[route];
    return to == null ? null : File('${root.path}/$to').readAsStringSync();
  }

  List<Object?> devices() => [for (final p in json('page-index.json')['packs'] as List) (p as Map)['device']];

  void two() {
    center
      ..card('hf-aaaaaaaa', 'd1')
      ..card('hf-bbbbbbbb', 'd3')
      ..wears('hf-aaaaaaaa', 'one')
      ..wears('hf-bbbbbbbb', 'two')
      ..theme('th-cccccccc', 'terrace');
  }

  test('a theme and two outfits: the index, the pictures by their sum, no computer needed', () async {
    two();
    expect(await sync().once(), SyncResult.updated);
    expect(devices(), ['d1', 'd3']);
    final one = (json('page-index.json')['packs'] as List).first as Map;
    expect(one['ok'], isTrue);
    expect(one['kind'], 'stills');
    expect(one['name'], 'one');
    expect(one['color'], '#2B8A7E');
    expect(one['framing'], [0.5, 0.2, 1.1]);
    expect(one['states'], {'idle': 'idle.webp', 'work': 'work.webp', 'report': 'report.webp', 'wait': 'wait.webp'});
    expect(one['tint'], {'idle': 'tint/idle.webp'});
    expect(one['outfit'], {'level': 2, 'kind': 'smith'});
    expect(one['version'], isA<int>());
    expect(one.containsKey('files'), isFalse);
    expect(at('packs/d1/idle.webp'), 'one idle');
    expect(at('packs/d3/tint/idle.webp'), 'two mask');
    expect(json('routes.json')['packs/d1/idle.webp'], 'files/${_shaOf(utf8.encode('one idle'))}.webp');
    expect(((await cache.index())!['theme'] as Map)['name'], 'terrace');
  });

  test('the theme: its own config, each part by its name and by the name the page knew', () async {
    two();
    expect(await sync().once(), SyncResult.updated);
    expect(jsonDecode(at('theme/theme.json')!), {'v': 1, 'name': 'terrace', 'size': [3072, 1728]});
    expect(at('theme/table-bg.webp'), 'terrace table-bg');
    expect(at('theme/table-bg.png'), 'terrace table-bg');
    expect(json('routes.json')['theme/table-bg.png'], endsWith('.webp'));
    expect(at('theme/table-fg.png'), 'terrace table-fg');
    expect(at('theme/docs-1.webp'), 'terrace docs-1');
    expect(at('theme/table-docs-1.png'), 'terrace docs-1');
    expect(at('theme/table-chair.png'), isNull);
  });

  test('a picture is put together from its pieces, in order', () async {
    center.cut = 5;
    two();
    expect(await sync().once(), SyncResult.updated);
    expect(at('theme/table-bg.webp'), 'terrace table-bg');
    expect(center.pieces.length, greaterThan(15));
  });

  test('the second round, nothing changed: no picture asked for', () async {
    two();
    final s = sync();
    expect(await s.once(), SyncResult.updated);
    center.read.clear();
    expect(await s.once(), SyncResult.same);
    expect(center.pieces, isEmpty);
  });

  test('another outfit put on: only its pictures, another version', () async {
    two();
    final s = sync();
    await s.once();
    final before = ((json('page-index.json')['packs'] as List).first as Map)['version'];
    center.read.clear();
    center.wears('hf-aaaaaaaa', 'winter', outfit: 'of-bbbbbbbb');
    expect(await s.once(), SyncResult.updated);
    expect(at('packs/d1/idle.webp'), 'winter idle');
    expect(at('packs/d3/idle.webp'), 'two idle');
    expect(((json('page-index.json')['packs'] as List).first as Map)['version'], isNot(before));
    expect(center.pieces.every((n) => n.startsWith('hfb-aaaaaaaa-')), isTrue);
  });

  test('a piece that is not the one: that outfit stays as it was, the rest goes on', () async {
    two();
    final s = sync();
    await s.once();
    center.wears('hf-aaaaaaaa', 'winter', outfit: 'of-bbbbbbbb');
    center.wears('hf-bbbbbbbb', 'spring', outfit: 'of-bbbbbbbb');
    final sha = _shaOf(utf8.encode('winter work'));
    center.docs['hfb-aaaaaaaa-${sha.substring(0, 16)}-0'] = {'data': base64Encode(utf8.encode('spoilt work'))};
    expect(await s.once(), SyncResult.updated);
    expect(at('packs/d1/idle.webp'), 'one idle');
    expect(at('packs/d3/idle.webp'), 'spring idle');
    expect(await cache.has('$sha.webp'), isFalse);
    // Nothing else new: it says that something could not be had.
    expect(await s.once(), SyncResult.failed);
    expect(at('packs/d1/idle.webp'), 'one idle');
    // Put right, it comes.
    center.wears('hf-aaaaaaaa', 'winter', outfit: 'of-bbbbbbbb');
    expect(await s.once(), SyncResult.updated);
    expect(at('packs/d1/idle.webp'), 'winter idle');
  });

  test('a broken outfit never had before: the computer has that Host', () async {
    two();
    center.docs.removeWhere((n, _) => n.startsWith('hfb-aaaaaaaa-'));
    expect(await sync(online: ['mac']).once(), SyncResult.updated);
    expect(at('packs/d1/idle.png'), 'mac d1');
    expect(at('packs/d3/idle.webp'), 'two idle');
  });

  test('outfits only: the backdrop, the recruit and the other Hosts from the computer', () async {
    center
      ..card('hf-aaaaaaaa', 'd1')
      ..wears('hf-aaaaaaaa', 'one');
    final s = sync(online: ['mac']);
    expect(await s.once(), SyncResult.updated);
    expect(devices().toSet(), {'d1', 'd2'});
    expect(at('packs/d1/idle.webp'), 'one idle');
    expect(at('packs/d1/idle.png'), isNull);
    expect(at('packs/d2/idle.png'), 'mac d2');
    expect(at('packs/@default/idle.png'), 'mac @default');
    expect(at('theme/table-bg.png'), 'mac bg');
    expect(at('theme/theme.json'), isNull);
    expect(s.themeFrom, 'mac');
    // Nothing the center service has is asked of the computer.
    expect(api.asked, isNot(contains('${_shaOf(utf8.encode('mac d1'))}.png')));
    api.asked.clear();
    expect(await s.once(), SyncResult.same);
    expect(api.asked, isEmpty);
  });

  test('the recruit in use there, before the computer\'s', () async {
    center.recruit('rc-dddddddd', 'newcomer');
    expect(await sync(online: ['mac']).once(), SyncResult.updated);
    expect((json('page-index.json')['recruit'] as Map)['device'], '@default');
    expect(at('packs/@default/idle.webp'), 'newcomer idle');
    expect(devices(), ['d1', 'd2']);
  });

  test('nothing of the round table there, or no center service: as before', () async {
    expect(await sync().once(), SyncResult.none);
    expect(root.existsSync(), isFalse);
    expect(await sync(online: ['mac']).once(), SyncResult.updated);
    final index = await cache.index();
    expect(index, await api.index('mac'));
    expect(File('${root.path}/parts.json').existsSync(), isFalse);
    expect(await sync(online: ['mac'], linked: false).once(), SyncResult.same);
  });

  test('out of reach: the last set stays, also after a restart and with a newer export', () async {
    two();
    expect(await sync(online: ['mac']).once(), SyncResult.updated);
    center.down = true;
    expect(await sync().once(), SyncResult.none);
    expect(at('packs/d1/idle.webp'), 'one idle');
    expect(await sync(online: ['mac']).once(), SyncResult.same);
    api.madeAt = '2026-12-31T11:00:00Z';
    expect(await sync(online: ['mac'], linked: false).once(), SyncResult.updated);
    expect(at('packs/d1/idle.webp'), 'one idle');
    expect(at('packs/d2/idle.png'), 'mac d2');
    expect(at('theme/table-bg.png'), 'terrace table-bg');
  });

  test('the computers gone: what they gave stays next to the center service\'s', () async {
    two();
    await sync(online: ['mac']).once();
    center.wears('hf-aaaaaaaa', 'winter', outfit: 'of-bbbbbbbb');
    expect(await sync().once(), SyncResult.updated);
    expect(at('packs/d1/idle.webp'), 'winter idle');
    expect(at('packs/d2/idle.png'), 'mac d2');
    expect(at('packs/@default/idle.png'), 'mac @default');
  });

  /// The owner is back to the app's own [name] ('rt-theme' or 'rt-recruit').
  void own(String name) => center.docs[name] = {
        'v': 1,
        'use': null,
        'items': <String, Object?>{},
        'log': [
          {'at': '2026-12-31T10:00:00Z', 'what': 'use', 'id': null},
        ],
      };
  void off(String card) => (center.docs['host-wear-$card'] as Map)['worn'] = {'outfit': null, 'since': '', 'by': 'owner'};

  test('back to the app\'s own and an outfit taken off: the app\'s, though a computer still has them', () async {
    two();
    center.recruit('rc-dddddddd', 'plain');
    final s = sync(online: ['mac']);
    await s.once();
    own('rt-theme');
    own('rt-recruit');
    off('hf-aaaaaaaa');
    void bare() {
      expect(at('theme/table-bg.png'), isNull);
      expect(at('theme/theme.json'), isNull);
      expect(at('packs/@default/idle.webp') ?? at('packs/@default/idle.png'), isNull);
      expect(devices(), isNot(contains('d1')));
      expect(at('packs/d2/idle.png'), 'mac d2');
      expect(at('packs/d3/idle.webp'), 'two idle');
    }

    expect(await s.once(), SyncResult.updated);
    bare();
    expect(await s.once(), SyncResult.same);
    // Out of reach, also after a restart and with a newer export.
    center.down = true;
    api.madeAt = '2026-12-31T11:00:00Z';
    await sync(online: ['mac']).once();
    bare();
  });

  test('all of it back to the app\'s own, no computer: nothing of it stays', () async {
    center
      ..card('hf-aaaaaaaa', 'd1')
      ..wears('hf-aaaaaaaa', 'one')
      ..theme('th-cccccccc', 'terrace')
      ..recruit('rc-dddddddd', 'plain');
    final s = sync();
    await s.once();
    own('rt-theme');
    own('rt-recruit');
    off('hf-aaaaaaaa');
    expect(await s.once(), SyncResult.updated);
    expect(json('routes.json'), isEmpty);
    expect(devices(), isEmpty);
    expect(await s.once(), SyncResult.same);
  });

  test('taken off there when nothing of it shows here: known all the same out of reach', () async {
    center.docs['rt-theme'] = {'v': 1, 'use': null, 'items': <String, Object?>{}, 'log': <Object?>[]};
    center.recruit('rc-dddddddd', 'plain');
    await sync().once();
    own('rt-theme');
    expect(await sync().once(), SyncResult.same);
    center.down = true;
    await sync(online: ['mac']).once();
    expect(at('theme/table-bg.png'), isNull);
    expect(at('packs/d1/idle.png'), 'mac d1');
  });

  test('candidates only, none chosen yet: the computer\'s', () async {
    center.docs['rt-theme'] = {
      'v': 1,
      'use': null,
      'items': {
        'th-cccccccc': {'name': 'x', 'status': 'candidate'},
      },
      'log': [
        {'at': '2026-12-31T10:00:00Z', 'what': 'submit', 'id': 'th-cccccccc'},
      ],
    };
    await sync(online: ['mac']).once();
    expect(at('theme/table-bg.png'), 'mac bg');
  });

  group('rtCenterIndex', () {
    Map<String, Object?>? indexOf(_Center c) =>
        rtCenterIndex({for (final e in c.docs.entries) e.key: {'at': 1, 'data': e.value}});

    test('no round-table document is null', () {
      expect(rtCenterIndex({'store': 's1', 'phrases': {'at': 3, 'data': []}}), isNull);
      center.card('hf-aaaaaaaa', 'd1');
      expect(indexOf(center), isNull);
    });

    test('a retired card, nothing worn, an outfit that is not there: no pack', () {
      center
        ..card('hf-aaaaaaaa', 'd1', status: 'retired')
        ..wears('hf-aaaaaaaa', 'one')
        ..card('hf-bbbbbbbb', 'd2')
        ..wears('hf-bbbbbbbb', 'two')
        ..card('hf-cccccccc', 'd3')
        ..wears('hf-cccccccc', 'three')
        ..card('hf-dddddddd', 'd4')
        ..wears('hf-dddddddd', 'four');
      (center.docs['host-wear-hf-bbbbbbbb'] as Map)['worn'] = null;
      (center.docs['host-wear-hf-cccccccc'] as Map)['worn'] = {'outfit': 'of-zzzzzzzz'};
      expect([for (final p in indexOf(center)!['packs'] as List) (p as Map)['device']], ['d4']);
    });

    test('a list that is not one (a path out, a bad sum, a file too big, half a backdrop) is left out', () {
      Map<String, Object?> files(String doc) => (center.docs[doc] as Map)['files'] as Map<String, Object?>;
      center.theme('th-cccccccc', 'half', parts: ['table-bg']);
      expect(indexOf(center), isNull);
      center.theme('th-cccccccc', 'out');
      files('rt-theme-th-cccccccc')['../x.webp'] = center.file('th-cccccccc', [1]);
      expect(indexOf(center), isNull);
      center.theme('th-cccccccc', 'big');
      (files('rt-theme-th-cccccccc')['table-bg.webp'] as Map)['size'] = rtModelMax + 1;
      expect(indexOf(center), isNull);
      center.theme('th-cccccccc', 'sum');
      (files('rt-theme-th-cccccccc')['table-bg.webp'] as Map)['sha256'] = 'zz';
      expect(indexOf(center), isNull);
      center.theme('th-cccccccc', 'good');
      expect((indexOf(center)!['theme'] as Map)['id'], 'th-cccccccc');
    });
  });

  test('LinkRtCenter reads all of it and one document by name', () async {
    final link = _Link();
    final c = LinkRtCenter(link);
    expect(await c.all(), {'store': 's9'});
    expect(await c.doc('hfb-a-b-0'), {'data': 'AQ=='});
    expect(link.asked, ['GET /prefs/v1/hfb-a-b-0']);
    link.status = 404;
    await expectLater(c.doc('hfb-a-b-0'), throwsA(isA<StateLinkError>()));
  });
}

class _Link extends StateLink {
  _Link() : super(Uri.parse('http://127.0.0.1:1'));
  final asked = <String>[];
  int status = 200;

  @override
  Future<Map<String, Object?>> prefsAll() async => {'store': 's9'};

  @override
  Future<(int, Object?)> call(String method, String path, {Map<String, String>? query, Object? body}) async {
    asked.add('$method $path');
    return (status, {'at': 1, 'data': {'data': 'AQ=='}});
  }
}
