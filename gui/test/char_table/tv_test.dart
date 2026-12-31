// 圆桌的电视 on a phone (rt-ios-tv-speak): `now`, `show` and `meeting` of the `rt` bridge's `tv`, over a center service and
// the hub's shared code that the tests stand in for; where each kind of source plays here; files put where the page loads them.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/bridge.dart';
import 'package:rapp/char_table/char_table_pane.dart' show charTableAndroidBase;
import 'package:rapp/char_table/tv.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';

final _zh = lookupChatL10n(const Locale('zh'));

/// A center service with one document: its `at` and data; [conflicts] PUTs answered 409 first (with [theirs] put there).
class _Center implements TvCenter {
  int at = 7;
  Object? data;
  int conflicts = 0;
  Object? theirs;
  Object? readThrows;
  final writes = <(int, int, Object?)>[];

  @override
  Future<(int, Object?)> read() async {
    if (readThrows case final e?) throw e;
    return (at, data);
  }

  @override
  Future<(int, Object?)?> write(int at, int base, Object? data) async {
    writes.add((at, base, data));
    if (conflicts > 0) {
      conflicts--;
      this.at += 1;
      this.data = theirs;
      return (this.at, theirs);
    }
    this.at = at;
    this.data = data;
    return null;
  }
}

/// The hub's `tv_now` / `tv_change` as rust/hub/src/tv.rs answers (its own tests hold the rules).
class _Logic implements TvLogic {
  Map<String, dynamic> nowIs = {'answer': TvMeeting.answer, 'src': null};
  Map<String, dynamic>? changeIs;
  final asked = <(String, Object?, Object?)>[];

  @override
  Future<Map<String, dynamic>> now(Object? data, Map<String, String> names) async {
    asked.add(('now', data, names));
    return nowIs;
  }

  @override
  Future<Map<String, dynamic>> change(Object? data,
      {required String action, String? name, int? ifSeq, String? device, required Map<String, String> names}) async {
    asked.add((action, data, (name, ifSeq, device)));
    return changeIs ??
        {'data': {'v': 1, 'seq': 1, 'from': data}, 'changed': true, 'seq': 1, 'tv': {'seq': 1, 'on': null, 'channels': []}};
  }
}

abstract final class TvMeeting {
  static const answer = {
    'ok': true, 'seq': 3, 'on': false, 'channel': null, 'title': null, 'kind': null, 'by': null, 'at': null, 'until': null,
    'play': null, 'why': null,
  };
}

Map<String, dynamic> _on(Map<String, Object?> src, {String kind = 'web'}) => {
      'answer': {
        'ok': true, 'seq': 4, 'on': true, 'channel': '鱼缸', 'title': '鱼缸', 'kind': kind,
        'by': {'device': '462920235', 'name': '小庇', 'owner': false}, 'at': 5, 'until': null, 'play': null, 'why': null,
      },
      'src': src,
    };

class _Here implements TvHere {
  final ports = <(String, int), int>{};
  final up = <String>{'462920235'};
  final fetched = <(String, String, int)>[];
  Completer<String>? fetching;
  Object? fetchThrows;

  @override
  int? portOf(String device, int port) => ports[(device, port)];

  @override
  bool online(String device) => up.contains(device);

  @override
  Future<String> fetch(String device, String addr, int size) async {
    fetched.add((device, addr, size));
    if (fetchThrows case final e?) throw e;
    if (fetching case final c?) return c.future;
    return '/data/files/from/$device/a.png';
  }

  @override
  Future<String> serve(String path, String addr) async => 'rapp-chars://table/tv/${path.split('/').last}';
}

void main() {
  late _Center center;
  late _Logic logic;
  late _Here here;
  late List<String?> allowed;
  CharTableTv tv({bool withCenter = true, bool withHub = true, Duration fetchWait = const Duration(seconds: 1)}) {
    final t = CharTableTv(
      center: () => withCenter ? center : null,
      logic: () => withHub ? logic : null,
      here: here,
      names: () => {'462920235': '小庇'},
      own: () => '537063009',
      words: () => _zh,
      clock: () => DateTime.fromMillisecondsSinceEpoch(1000),
      fetchWait: fetchWait,
    );
    t.allow = (o) async => allowed.add(o);
    return t;
  }

  setUp(() {
    center = _Center()..data = {'v': 1, 'seq': 3};
    logic = _Logic();
    here = _Here();
    allowed = [];
  });

  group('now', () {
    test('the meeting as the hub says it, the document read and the names given; nothing let through', () async {
      final t = tv();
      expect(await t.now(), TvMeeting.answer);
      final (op, data, names) = logic.asked.single;
      expect(op, 'now');
      expect(data, {'v': 1, 'seq': 3});
      expect(names, {'462920235': '小庇'});
      expect(allowed, [null]);
      await t.now();
      expect(allowed, [null], reason: 'told once, until it changes');
      expect(t.usable, isTrue);
    });

    test('without a center service or a hub: the meeting (R3.9), and tv is not listed', () async {
      expect(await tv(withCenter: false).now(), TvMeeting.answer);
      expect(logic.asked.single.$2, isNull, reason: 'no document: the hub reads the empty one');
      final none = tv(withHub: false);
      expect((await none.now())['on'], false);
      expect(none.usable, isFalse);
      expect(tv(withCenter: false).usable, isFalse);
    });

    test('while the center service does not answer, what was read last', () async {
      final t = tv();
      await t.now();
      center.readThrows = const SocketException('down');
      await t.now();
      expect(logic.asked.last.$2, {'v': 1, 'seq': 3});
    });

    test('an https address plays as it is, its query too; only its origin is let through', () async {
      logic.nowIs = _on({'kind': 'web', 'as': 'page', 'url': 'https://e.test/live?token=s3cret'});
      final a = await tv().now();
      expect(a['play'], {'as': 'page', 'url': 'https://e.test/live?token=s3cret'});
      expect(a['why'], isNull);
      expect((a['on'], a['seq'], a['channel']), (true, 4, '鱼缸'));
      expect(allowed, ['https://e.test']);
    });

    test("another device's port plays through the hub's map of its share here; not mapped: not shared, or offline", () async {
      final src = {'kind': 'web', 'as': 'video', 'device': '462920235', 'port': 8080, 'proto': 'http', 'path': '/cam/i.m3u8?k=s3cret'};
      logic.nowIs = _on(src);
      here.ports[('462920235', 8080)] = 28011;
      final t = tv();
      expect((await t.now())['play'], {'as': 'video', 'url': 'http://127.0.0.1:28011/cam/i.m3u8?k=s3cret'});
      expect(allowed, ['http://127.0.0.1:28011']);
      here.ports.clear();
      var a = await t.now();
      expect((a['play'], a['why']), (null, 'not shared'));
      expect(allowed, ['http://127.0.0.1:28011', null]);
      here.up.clear();
      a = await t.now();
      expect((a['play'], a['why']), (null, 'offline'));
      logic.nowIs = _on({...src, 'proto': 'https', 'path': 'x'});
      here.ports[('462920235', 8080)] = 28012;
      expect((await t.now())['play'], {'as': 'video', 'url': 'https://127.0.0.1:28012/x'});
    });

    test('a file a Host handed over is got here and played from the page\'s own address', () async {
      const addr = 'rapp://462920235/term:pty:1/Users/x/a.png';
      logic.nowIs = _on({'kind': 'image', 'addr': addr, 'name': 'a.png', 'size': 9}, kind: 'image');
      final t = tv();
      final a = await t.now();
      expect(a['play'], {'as': 'image', 'url': 'rapp-chars://table/tv/a.png'});
      expect(here.fetched.single, ('462920235', addr, 9));
      expect(allowed, [null], reason: 'nothing from outside the app');
      await t.now();
      expect(here.fetched.length, 1, reason: 'got once');
    });

    test('a file not got in time is fetching, and the getting goes on; one that failed is tried again', () async {
      const addr = 'rapp://462920235/term:pty:1/Users/x/v.mp4';
      logic.nowIs = _on({'kind': 'video', 'addr': addr, 'name': 'v.mp4', 'size': 9}, kind: 'video');
      here.fetching = Completer();
      final t = tv(fetchWait: const Duration(milliseconds: 20));
      var a = await t.now();
      expect((a['play'], a['why']), (null, 'fetching'));
      here.fetching!.complete('/data/files/previews/v.mp4');
      a = await t.now();
      expect(a['play'], {'as': 'video', 'url': 'rapp-chars://table/tv/v.mp4'});
      expect(here.fetched.length, 1);
      final t2 = tv();
      here.fetching = null;
      here.fetchThrows = const TvGetFailed('offline');
      expect((await t2.now())['why'], 'offline');
      here.fetchThrows = const TvGetFailed('too big');
      expect((await t2.now())['why'], 'too big');
      expect(here.fetched.length, 3, reason: 'asked again after it failed');
    });

    test('a kind it does not know plays nowhere: unsupported (R5.6)', () async {
      logic.nowIs = _on({'kind': 'window', 'id': 7}, kind: 'window');
      expect((await tv().now())['why'], 'unsupported');
      logic.nowIs = _on({'kind': 'web', 'as': 'page', 'url': 'rtsp://cam/1'});
      expect((await tv().now())['why'], 'unsupported');
      logic.nowIs = _on({'kind': 'image', 'addr': 'file:///etc/passwd'}, kind: 'image');
      expect((await tv().now())['why'], 'unsupported');
      expect(here.fetched, isEmpty);
    });
  });

  group('show and meeting', () {
    test("the hub's change is written over the copy read, by this phone's owner", () async {
      final r = await tv().show('鱼缸');
      expect((logic.asked.single.$1, logic.asked.single.$3), ('show', ('鱼缸', null, '537063009')));
      expect(logic.asked.single.$2, {'v': 1, 'seq': 3});
      final (at, base, written) = center.writes.single;
      expect((at, base), (1000, 7));
      expect(written, {'v': 1, 'seq': 1, 'from': {'v': 1, 'seq': 3}});
      expect(r, {'ok': true, 'changed': true, 'seq': 1, 'tv': {'seq': 1, 'on': null, 'channels': []}, 'me': '537063009'});
    });

    test('written after a copy newer than the clock: just after it', () async {
      center.at = 5000;
      await tv().meeting(null);
      expect(center.writes.single.$1, 5001);
    });

    test('changed meanwhile: done again on the new copy, once; twice is said', () async {
      center.conflicts = 1;
      center.theirs = {'v': 1, 'seq': 9};
      expect((await tv().show('鱼缸'))['ok'], true);
      expect(logic.asked.map((a) => a.$2), [{'v': 1, 'seq': 3}, {'v': 1, 'seq': 9}]);
      expect(center.writes.length, 2);
      center.conflicts = 2;
      expect(await tv().show('鱼缸'), {'ok': false, 'error': 'center', 'message': _zh.rtTvKeepsChanging});
    });

    test('a channel that is not there, no center service, one that does not answer: {ok: false, error, message}', () async {
      logic.changeIs = {'refused': 'no channel'};
      expect(await tv().show('门口'), {'ok': false, 'error': 'no channel', 'message': _zh.rtTvNoChannel('门口'), 'name': '门口'});
      expect(center.writes, isEmpty);
      expect(await tv(withCenter: false).show('鱼缸'), {'ok': false, 'error': 'no_center', 'message': _zh.rtTvNoCenter});
      center.readThrows = const SocketException('down');
      expect(await tv().meeting(4), {'ok': false, 'error': 'center', 'message': _zh.rtTvUnreachable});
    });

    test('meeting with ifSeq that no longer matches writes nothing (R3.6)', () async {
      logic.changeIs = {'data': null, 'changed': false, 'tv': {'seq': 5}};
      expect(await tv().meeting(4), {'ok': true, 'changed': false, 'tv': {'seq': 5}, 'me': '537063009'});
      expect(logic.asked.single.$3, (null, 4, '537063009'));
      expect(center.writes, isEmpty);
    });

    test('the page went: what was let through is taken back', () async {
      logic.nowIs = _on({'kind': 'web', 'as': 'page', 'url': 'https://e.test/a'});
      final t = tv();
      await t.now();
      t.dispose();
      await Future<void>.delayed(Duration.zero);
      expect(allowed, ['https://e.test', null]);
      expect(t.allow, isNull);
    });
  });

  group('files for the page', () {
    late Directory dir;
    setUp(() async => dir = await Directory.systemTemp.createTemp('tv-serve'));
    tearDown(() => dir.delete(recursive: true));

    test('copied into tv/ by a name of the address, the one on now only; a kind the TV does not play is refused', () async {
      final a = File('${dir.path}/a.PNG')..writeAsBytesSync([1, 2, 3]);
      final cache = Directory('${dir.path}/char-table');
      final url = await tvServe(cache, a.path, 'rapp://1/t/a.png');
      expect(url, matches(RegExp(r'^rapp-chars://table/tv/[0-9a-f]{32}\.png$')));
      final name = url.split('/').last;
      expect(File('${cache.path}/tv/$name').readAsBytesSync(), [1, 2, 3]);
      expect(await tvServe(cache, a.path, 'rapp://1/t/a.png'), url, reason: 'the same address, the same name');
      final b = File('${dir.path}/b.mp4')..writeAsBytesSync([4]);
      final url2 = await tvServe(cache, b.path, 'rapp://1/t/b.mp4');
      expect(cache.listSync().whereType<Directory>().single.listSync().map((e) => e.path.split('/').last), [url2.split('/').last]);
      await expectLater(tvServe(cache, '${dir.path}/x.html', 'rapp://1/t/x.html'), throwsA(isA<TvGetFailed>()));
    });

    test("on Android the file's address is under the page's own made-up http origin (CharTable.kt serves it)", () async {
      final a = File('${dir.path}/a.mp4')..writeAsBytesSync([1]);
      final cache = Directory('${dir.path}/char-table');
      final url = await tvServe(cache, a.path, 'rapp://1/t/a.mp4', base: charTableAndroidBase);
      expect(url, matches(RegExp(r'^http://table\.rapp-chars\.invalid/tv/[0-9a-f]{32}\.mp4$')));
    });

    test('why a getting failed, as rapp tv now says it', () {
      expect([for (final e in ['offline', 'unsure', 'no reply', 'relay unreachable: x', 'not handed over', 'gone']) tvGotWhy(e)],
          ['offline', 'offline', 'offline', 'offline', 'gone', 'gone']);
    });
  });

  group('the bridge', () {
    test('tv is listed only while it can be used; its arguments are checked before anything is asked', () async {
      CharTableBridge b(CharTableTv? t) => CharTableBridge(
            log: (_, _) async => {},
            say: (_, _, {required queue, trace, required spoken, required all}) async => {},
            lead: () async => null,
            seated: () async => [],
            stop: (_) async => {},
            tv: t,
          );
      expect((await b(tv()).call('hello', {}) as Map)['ops'], ['log', 'say', 'stop', 'tv']);
      expect((await b(tv(withCenter: false)).call('hello', {}) as Map)['ops'], ['log', 'say', 'stop']);
      final ok = b(tv());
      expect((await ok.call('tv', {'action': 'now'}) as Map)['on'], false);
      expect((await ok.call('tv', {'action': 'show', 'name': '鱼缸'}) as Map)['ok'], true);
      expect((await ok.call('tv', {'action': 'meeting', 'ifSeq': 4}) as Map)['ok'], true);
      expect((await ok.call('tv', {'action': 'meeting'}) as Map)['ok'], true);
      expect(logic.asked.map((a) => (a.$1, a.$3)).skip(1), [('show', ('鱼缸', null, '537063009')), ('meeting', (null, 4, '537063009')), ('meeting', (null, null, '537063009'))]);
      final asked = logic.asked.length;
      for (final (args, why) in <(Map<Object?, Object?>, String)>[
        ({'action': 'louder'}, 'action'),
        ({}, 'action'),
        ({'action': 'show'}, 'name'),
        ({'action': 'show', 'name': ''}, 'name'),
        ({'action': 'show', 'name': 'a\nb'}, 'name'),
        ({'action': 'show', 'name': '字' * 21}, 'name'),
        ({'action': 'meeting', 'ifSeq': -1}, 'ifSeq'),
        ({'action': 'meeting', 'ifSeq': '4'}, 'ifSeq'),
        ({'action': 'meeting', 'ifSeq': 1.5}, 'ifSeq'),
      ]) {
        await expectLater(ok.call('tv', args), throwsA(isA<CharRtRefused>().having((e) => e.why, 'why', why)), reason: '$args');
      }
      expect(logic.asked.length, asked);
      await expectLater(b(null).call('tv', {'action': 'now'}), throwsA(isA<CharRtRefused>()));
    });
  });
}
