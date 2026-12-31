// Host onboarding on a phone or tablet (rt-ios-onboard): which computer runs each action, what the page gets back, and the
// candidates read from the center service into the round table's cache at addresses the page can load.
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart' show sha256;
import 'package:flutter/widgets.dart' show Locale;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/center.dart';
import 'package:rapp/char_table/onboard.dart';
import 'package:rapp/hub_client.dart' show HubException;
import 'package:rapp/l10n/chat/chat_l10n.dart';

final _zh = lookupChatL10n(const Locale('zh'));

/// 小静, the new Host, on its own computer; another computer of the owner's.
const _xj = '278612169', _other = '250068177';

class _Ask implements OnboardAsk {
  List<String> up = [_xj, _other];
  final asked = <(String, String, Map<String, Object?>)>[];
  final answers = <String, Object>{};

  @override
  List<String> online() => up;

  @override
  Future<Map<String, dynamic>> ask(String via, String act, Map<String, Object?> args) async {
    asked.add((via, act, args));
    final a = answers[via] ?? {'ok': true, 'act': act, 'from': via};
    if (a is Exception) throw a;
    return {...a as Map<String, dynamic>};
  }
}

class _Center implements RtCenter {
  final docs = <String, Object?>{};
  Object? fails;
  final read = <String>[];

  @override
  Future<Map<String, Object?>> all() async => throw UnimplementedError();

  @override
  Future<Object?> doc(String name) async {
    read.add(name);
    if (fails case final e?) throw e;
    return docs[name];
  }

  /// [bytes] as the service puts a file up: its pieces, and its entry in a list.
  Map<String, Object?> put(Uint8List bytes, String mime, {int piece = 7}) {
    final sha = sha256.convert(bytes).toString();
    var k = 0;
    for (var i = 0; i < bytes.length; i += piece, k++) {
      docs['hfb-${sha.substring(0, 16)}-$k'] = {'data': base64Encode(bytes.sublist(i, (i + piece).clamp(0, bytes.length)))};
    }
    return {'mime': mime, 'sha256': sha, 'size': bytes.length, 'parts': k};
  }
}

Uint8List _b(String s) => Uint8List.fromList(utf8.encode(s));

void main() {
  late Directory tmp;
  late _Ask ask;
  late _Center center;
  late CharTableOnboard o;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('rt-onboard');
    ask = _Ask();
    center = _Center();
    o = CharTableOnboard(ask: ask, center: () => center, cache: tmp, words: () => _zh, deviceName: (d) => d == _xj ? '小静' : d);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  group('which computer', () {
    test("the Host's own computer first; a success is rapp's, without ok", () async {
      ask.answers[_xj] = {'ok': true, 'act': 'onboard_show', 'from': _xj, 'event': 'chat', 'device': _xj, 'name': '小静', 'task': {'state': 'none'}};
      expect(await o.show(_xj), {'device': _xj, 'name': '小静', 'task': {'state': 'none'}});
      expect((ask.asked.single.$1, ask.asked.single.$2), (_xj, 'onboard_show'));
      expect(ask.asked.single.$3, {'device': _xj});
    });

    test('its computer away: another one online, which reads the center service as well', () async {
      ask.up = [_other];
      await o.show(_xj);
      expect(ask.asked.single.$1, _other);
    });

    test('one that did nothing (too old, no center service) hands it to the next', () async {
      ask.answers[_xj] = {'ok': false, 'act': 'onboard_start', 'error': 'unknown cmd'};
      expect(await o.start(_xj, null, null), {});
      expect([for (final a in ask.asked) a.$1], [_xj, _other]);
      ask.asked.clear();
      ask.answers[_xj] = HubException('old version');
      await o.pick(_xj, 'face', 2);
      expect([for (final a in ask.asked) a.$1], [_xj, _other]);
    });

    test('a write that may have been done is never asked of another', () async {
      ask.answers[_xj] = HubException('unsure');
      final r = await o.again(_xj, 'face', null);
      expect((r['ok'], r['error']), (false, 'unsure'));
      expect(ask.asked.length, 1);
      ask.asked.clear();
      ask.answers[_xj] = {'ok': false, 'act': 'onboard_again', 'error': 'center_down'};
      expect((await o.again(_xj, 'face', null))['message'], _zh.rtOnboardCenterDown);
      expect(ask.asked.length, 1, reason: 'center_down: refused there, and so it would be anywhere');
    });

    test('a read is asked of the next whatever went wrong', () async {
      ask.answers[_xj] = HubException('unsure');
      await o.show(_xj);
      expect(ask.asked.length, 2);
    });

    test('no computer online: said so', () async {
      ask.up = [];
      expect(await o.show(_xj), {'ok': false, 'error': 'offline', 'message': _zh.rtOnboardNoComputer});
    });
  });

  test("the arguments are the window's: a blank note none, only voice, pick's --voice", () async {
    await o.start(_xj, '  话少，声音低一点 ', 'voice');
    await o.start(_xj, ' ', null);
    await o.again(_xj, 'voice', '再沉一点');
    await o.again(_xj, 'face', '');
    await o.pick(_xj, 'voice', 3);
    await o.pick(_xj, 'face', 1);
    expect([for (final a in ask.asked) a.$2], ['onboard_start', 'onboard_start', 'onboard_again', 'onboard_again', 'onboard_pick', 'onboard_pick']);
    expect([for (final a in ask.asked) a.$3], [
      {'device': _xj, 'note': '话少，声音低一点', 'only': 'voice'},
      {'device': _xj},
      {'device': _xj, 'which': 'voice', 'words': '再沉一点'},
      {'device': _xj, 'which': 'face'},
      {'device': _xj, 'n': 3, 'voice': true},
      {'device': _xj, 'n': 1},
    ]);
  });

  test("a refusal is rapp's: ok false, its code, the app's words (the service's own for a usage)", () async {
    Future<Map> refused(Map<String, dynamic> a) async {
      ask.answers[_xj] = {'act': 'x', ...a};
      return o.again(_xj, 'face', null);
    }

    expect(await refused({'ok': false, 'error': 'face_picked'}), {'ok': false, 'error': 'face_picked', 'message': _zh.rtOnboardFacePicked});
    expect((await refused({'ok': false, 'error': 'voice_picked'}))['message'], _zh.rtOnboardVoicePicked);
    expect((await refused({'ok': false, 'error': 'no_task'}))['message'], _zh.rtOnboardNoTask);
    expect((await refused({'ok': false, 'error': 'not_wanted'}))['message'], _zh.rtOnboardNotWanted);
    expect((await refused({'ok': false, 'error': 'usage', 'message': '东家的话最多 500 字'}))['message'], '东家的话最多 500 字');
    expect((await refused({'ok': false, 'error': 'odd'}))['message'], _zh.rtOnboardFailed('odd'));
  });

  test('only with a center service', () {
    expect(o.usable, isTrue);
    expect(CharTableOnboard(ask: ask, center: () => null, cache: tmp).usable, isFalse);
  });

  group('files', () {
    late Map<String, Object?> c1, c2, v1, v2;
    setUp(() {
      c1 = center.put(_b('\x89PNG face one'), 'image/png');
      c2 = center.put(_b('RIFF....WEBP face two'), 'image/webp');
      v1 = center.put(_b('RIFF....WAVE voice one'), 'audio/wav');
      v2 = center.put(_b('RIFF....WAVE voice two'), 'audio/wav');
      center.docs['host-face'] = {
        'cards': {
          'hc-old': {'id': 'hc-old', 'device': _xj, 'status': 'retired'},
          'hc-xj': {'id': 'hc-xj', 'device': _xj, 'status': 'candidates', 'voice_round': {'candidates': []}},
        },
      };
      center.docs['host-face-hc-xj'] = {
        'files': {'c2': c2, 'c1': c1, 'face': c1, 'c3': {...c1, 'mime': 'text/html'}},
      };
      center.docs['host-voice-hc-xj'] = {'files': {'v2': v2, 'v1': v1, 'voice': v1}};
    });

    String sha12(Map<String, Object?> f) => (f['sha256'] as String).substring(0, 12);

    test("the candidates by number, at the page's addresses, kept in the cache whole", () async {
      final r = await o.files(_xj);
      expect(r, {
        'faces': [
          {'n': 1, 'url': 'rapp-chars://table/onboard/$_xj/c1-${sha12(c1)}.png'},
          {'n': 2, 'url': 'rapp-chars://table/onboard/$_xj/c2-${sha12(c2)}.webp'},
        ],
        'voices': [
          {'n': 1, 'url': 'rapp-chars://table/onboard/$_xj/v1-${sha12(v1)}.wav'},
          {'n': 2, 'url': 'rapp-chars://table/onboard/$_xj/v2-${sha12(v2)}.wav'},
        ],
      });
      expect(File('${tmp.path}/onboard/$_xj/v1-${sha12(v1)}.wav').readAsStringSync(), 'RIFF....WAVE voice one');
      expect(center.read, isNot(contains('host-face-hc-old')), reason: 'a retired card is not the one');
      // Asked again: what is here whole is not got again.
      center.read.clear();
      await o.files(_xj);
      expect(center.read.where((n) => n.startsWith('hfb-')), isEmpty);
    });

    test("Android's address", () async {
      final android = CharTableOnboard(ask: ask, center: () => center, cache: tmp, base: 'http://table.rapp-chars.invalid/');
      expect(((await android.files(_xj))['faces'] as List).first['url'], startsWith('http://table.rapp-chars.invalid/onboard/$_xj/c1-'));
    });

    test('a piece missing or not the one: that candidate is left out', () async {
      center.docs.remove('hfb-${(c2['sha256'] as String).substring(0, 16)}-1');
      center.docs['hfb-${(v2['sha256'] as String).substring(0, 16)}-0'] = {'data': base64Encode(_b('RIFF..x'))};
      final r = await o.files(_xj);
      expect([for (final f in r['faces'] as List) f['n']], [1]);
      expect([for (final f in r['voices'] as List) f['n']], [1]);
      expect(Directory('${tmp.path}/onboard/$_xj').listSync().length, 2, reason: 'nothing half written');
    });

    test('three more: the last round goes from the cache', () async {
      await o.files(_xj);
      final c4 = center.put(_b('\x89PNG a new one'), 'image/png');
      center.docs['host-face-hc-xj'] = {'files': {'c1': c4}};
      center.docs['host-face'] = {
        'cards': {'hc-xj': {'id': 'hc-xj', 'device': _xj, 'status': 'candidates'}},
      };
      final r = await o.files(_xj);
      expect(r, {
        'faces': [
          {'n': 1, 'url': 'rapp-chars://table/onboard/$_xj/c1-${sha12(c4)}.png'},
        ],
        'voices': [],
      });
      expect(Directory('${tmp.path}/onboard/$_xj').listSync().map((f) => f.uri.pathSegments.last), ['c1-${sha12(c4)}.png']);
    });

    test('no card, no center service, a device that is no name for a folder: nothing; the center not answering: said so', () async {
      expect(await o.files('183996212'), {'faces': [], 'voices': []});
      expect(await o.files('../x'), {'faces': [], 'voices': []});
      expect(await CharTableOnboard(ask: ask, center: () => null, cache: tmp).files(_xj), {'faces': [], 'voices': []});
      center.fails = Exception('down');
      expect(await o.files(_xj), {'ok': false, 'error': 'center_down', 'message': _zh.rtOnboardCenterDown});
    });
  });

  test('onboardCandidates leaves out what is not one', () {
    final ok = {'mime': 'audio/wav', 'sha256': 'a' * 64, 'size': 10, 'parts': 1};
    final list = onboardCandidates({
      'files': {
        'v1': ok,
        'v0': ok,
        'v10': ok,
        'voice': ok,
        'v2': {...ok, 'size': onboardFileMax + 1},
        'v3': {...ok, 'parts': 0},
        'v4': {...ok, 'sha256': 'x'},
        'v5': {...ok, 'mime': 'audio/mpeg'},
        'c1': ok,
      },
    }, 'v', const {'audio/wav': 'wav'});
    expect([for (final f in list) f.name], ['v1']);
  });
}
