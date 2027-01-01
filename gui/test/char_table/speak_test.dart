// Host 出声 on a phone (rt-ios-tv-speak): the `speak` of the `rt` bridge against a fake gateway on this machine, as
// rapp speak's own tests do (rust/cli/tests/speak.rs): the request, the sound pushed as it comes, every way it ends, the
// key and the words nowhere they should not be. Never the real gateway, never the speech service.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/bridge.dart';
import 'package:rapp/char_table/speak.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/llm_api.dart';

final _zh = lookupChatL10n(const Locale('zh'));

/// The hub's `speak_clean` where the words have nothing to take away (rust/net/src/spoken.rs has the rules and their tests).
Future<String> _asIs(String text) async => text;
const _key = 'sk-test-0123456789';

/// A streamed WAV's head: 16-bit mono at [rate], lengths unknown (0xFFFFFFFF), as the gateway sends it.
Uint8List wavHead({int rate = 24000, int channels = 1, int bits = 16, List<int> extra = const []}) {
  final b = BytesBuilder();
  void u16(int v) => b.add([v & 255, v >> 8 & 255]);
  void u32(int v) => b.add([v & 255, v >> 8 & 255, v >> 16 & 255, v >> 24 & 255]);
  b.add(ascii.encode('RIFF'));
  u32(0xFFFFFFFF);
  b.add(ascii.encode('WAVEfmt '));
  u32(16);
  u16(1);
  u16(channels);
  u32(rate);
  u32(rate * channels * bits ~/ 8);
  u16(channels * bits ~/ 8);
  u16(bits);
  b.add(extra);
  b.add(ascii.encode('data'));
  u32(0xFFFFFFFF);
  return b.toBytes();
}

Uint8List pcm(int n, [int seed = 0]) => Uint8List.fromList([for (var i = 0; i < n; i++) (i * 7 + seed) & 255]);

/// The fake gateway: each request to [handle]; what came is kept.
class Gateway {
  late HttpServer server;
  final requests = <({String method, String path, Map<String, String> headers, String body})>[];
  Future<void> Function(HttpRequest r) handle = (r) async {
    r.response.statusCode = 500;
    await r.response.close();
  };

  Future<void> start() async {
    server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((r) async {
      final body = await utf8.decoder.bind(r).join();
      final headers = <String, String>{};
      r.headers.forEach((k, v) => headers[k] = v.join(','));
      requests.add((method: r.method, path: r.uri.path, headers: headers, body: body));
      try {
        await handle(r);
      } catch (_) {}
    });
  }

  String get url => 'http://127.0.0.1:${server.port}';
}

/// A gateway that takes the connection and never answers: whether the other side hung up.
class Silent {
  late ServerSocket server;
  int accepted = 0;
  final hungUp = Completer<void>();
  final _held = <Socket>[];

  Future<void> start() async {
    server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((s) {
      accepted++;
      _held.add(s);
      s.listen((_) {}, onDone: () {
        if (!hungUp.isCompleted) hungUp.complete();
      }, onError: (_) {
        if (!hungUp.isCompleted) hungUp.complete();
      });
    });
  }

  String get url => 'http://127.0.0.1:${server.port}';

  Future<void> close() async {
    for (final s in _held) {
      s.destroy();
    }
    await server.close();
  }
}

/// Clients made in its zone go through a proxy at [port], unless told otherwise.
class _Decoy extends HttpOverrides {
  _Decoy(this.port);
  final int port;

  @override
  HttpClient createHttpClient(SecurityContext? context) => super.createHttpClient(context)..findProxy = (_) => 'PROXY 127.0.0.1:$port';
}

void main() {
  late Gateway g;
  late List<Map<String, Object?>> pushed;

  CharTableSpeak speaker(String url,
      {String key = _key,
      Duration first = const Duration(seconds: 5),
      Duration stall = const Duration(seconds: 5),
      Duration total = const Duration(seconds: 10),
      Future<String> Function(String text) clean = _asIs}) {
    final s = CharTableSpeak(() => LlmEndpoint(url: url, key: key), clean: clean, first: first, stall: stall, total: total, words: () => _zh);
    s.push = pushed.add;
    return s;
  }

  List<int> sound(String token) => [
        for (final p in pushed)
          if (p['token'] == token && p['pcm'] is String) ...base64Decode(p['pcm'] as String),
      ];

  setUp(() async {
    pushed = [];
    g = Gateway();
    await g.start();
  });
  tearDown(() => g.server.close(force: true));

  test('asks the gateway in the settings as rapp speak does, and pushes the sound in pieces of 20–300 ms', () async {
    final body = pcm(4800 * 3 + 1001);
    g.handle = (r) async {
      r.response.bufferOutput = false;
      r.response.headers.contentType = ContentType('audio', 'wav');
      r.response.add(wavHead());
      r.response.add(body.sublist(0, 7001));
      await r.response.flush();
      r.response.add(body.sublist(7001));
      await r.response.close();
    };
    final s = speaker('${g.url}/');
    var ready = 0;
    s.ready = () async => ready++;
    expect(await s.start('297283213', '活干完了，测试都过了。', 'rt-1'), {'ok': true});
    final q = g.requests.single;
    expect((q.method, q.path), ('POST', '/v1/audio/speech'));
    expect(q.headers['authorization'], 'Bearer $_key');
    expect(q.headers['content-type'], startsWith('application/json'));
    expect(jsonDecode(q.body),
        {'model': 'tts-lite', 'input': '活干完了，测试都过了。', 'voice': '297283213', 'response_format': 'wav', 'stream': true});
    expect(ready, 1, reason: 'the sound may play before the line');
    expect(pushed.first, {'token': 'rt-1', 'sampleRate': 24000});
    expect(pushed.last, {'token': 'rt-1', 'end': true});
    final pieces = [for (final p in pushed) if (p['pcm'] is String) base64Decode(p['pcm'] as String).length];
    expect(pieces, isNotEmpty);
    for (final n in pieces) {
      expect(n.isEven, isTrue, reason: '$n');
      expect(n, lessThanOrEqualTo(14400), reason: 'at most 300 ms');
    }
    for (final n in pieces.take(pieces.length - 1)) {
      expect(n, greaterThanOrEqualTo(960), reason: 'at least 20 ms, but the last');
    }
    expect(sound('rt-1'), body.sublist(0, body.length - 1), reason: 'as it came; an odd last byte is no sample');
    expect(pushed.where((p) => p['end'] == true).length, 1);
  });

  // speak-clean: the gateway is asked for what the hub's `speak_clean` leaves (rapp speak's own code), never the words as shown.
  group('only what is read', () {
    void answers() => g.handle = (r) async {
          r.response.headers.contentType = ContentType('audio', 'wav');
          r.response.add(wavHead());
          r.response.add(pcm(14400));
          await r.response.close();
        };

    test('the gateway gets the words the hub leaves', () async {
      answers();
      final asked = <String>[];
      final s = speaker(g.url, clean: (t) async {
        asked.add(t);
        return '提交好了';
      });
      const shown = '提交 223bedb16 好了（见 crew/x.md）';
      expect(await s.start('297283213', shown, 'a'), {'ok': true});
      expect(asked, [shown]);
      expect(jsonDecode(g.requests.single.body)['input'], '提交好了');
      expect(pushed.any((p) => p.values.any((v) => v is String && v.contains('223bedb16'))), isFalse, reason: 'no words go to the page');
    });

    test('with nothing left, nothing is said: no gateway, no sound, no failure', () async {
      answers();
      final s = speaker(g.url, clean: (t) async => '');
      expect(await s.start('297283213', '（全在括号里）', 'a'), {'ok': true});
      expect(g.requests, isEmpty);
      expect(pushed, [
        {'token': 'a', 'end': true}
      ]);
    });

    test('when the hub cannot say, the words as shown are never sent', () async {
      answers();
      final s = speaker(g.url, clean: (t) async => throw Exception('rapp-hub is not running'));
      final r = await s.start('297283213', '提交 223bedb16', 'a');
      expect(r['ok'], false);
      expect(r['error'], 'failed');
      expect(g.requests, isEmpty);
      expect(pushed.last, {'token': 'a', 'end': true});
    });
  });

  // phone-speak-stutter: the page plays a piece that comes late 80 ms after it came, so each late one was a gap of its own.
  group('kept back to smooth it out', () {
    /// A gateway that sends each of [steps] (PCM bytes, or a Completer to wait on) in turn, at 24 kHz.
    void sends(List<Object> steps) {
      g.handle = (r) async {
        r.response.bufferOutput = false;
        r.response.add(wavHead());
        await r.response.flush();
        var k = 0;
        for (final s in steps) {
          if (s is Completer<void>) {
            await s.future;
          } else {
            r.response.add(pcm(s as int, k++));
            await r.response.flush();
          }
        }
        await r.response.close();
      };
    }

    List<int> pieces() => [for (final p in pushed) if (p['pcm'] is String) base64Decode(p['pcm'] as String).length];

    Future<void> until(bool Function() ok) async {
      for (var i = 0; i < 200 && !ok(); i++) {
        await Future<void>.delayed(const Duration(milliseconds: 10));
      }
      expect(ok(), isTrue);
    }

    // Long enough for a piece sent to have come, and been pushed if it was to be.
    Future<void> settle() => Future<void>.delayed(const Duration(milliseconds: 150));

    test('the first 300 ms is kept back, then goes at once', () async {
      final more = Completer<void>();
      sends([4800, more, 9600]); // 100 ms, then 200 ms
      final s = speaker(g.url);
      final done = s.start('297283213', '你好', 'a');
      await settle();
      expect(pieces(), isEmpty, reason: '100 ms of 300 is in');
      more.complete();
      await until(() => pieces().isNotEmpty);
      expect(pieces().fold<int>(0, (a, b) => a + b), 14400, reason: 'all 300 ms at once');
      expect(await done, {'ok': true});
      expect(sound('a').length, 14400);
    });

    test('a line shorter than that goes at its end, all of it', () async {
      sends([2400, 2400]); // 100 ms
      final s = speaker(g.url);
      expect(await s.start('297283213', '好', 'a'), {'ok': true});
      expect(sound('a').length, 4800);
      expect(pushed.last, {'token': 'a', 'end': true});
    });

    test('once it plays, pieces of at least 100 ms while the page has plenty; from 20 ms when it has little', () async {
      var now = DateTime(2026, 12, 31, 12);
      final steps = <Object>[14400]; // 300 ms: goes
      final gates = List.generate(4, (_) => Completer<void>());
      steps.addAll([gates[0], 1920, gates[1], 1920, gates[2], 1920, gates[3], 1920]); // 40 ms each
      sends(steps);
      final s = CharTableSpeak(() => LlmEndpoint(url: g.url, key: _key), clean: _asIs, words: () => _zh, clock: () => now);
      s.push = pushed.add;
      final done = s.start('297283213', '你好', 'a');
      await until(() => pieces().length == 1);
      gates[0].complete();
      gates[1].complete();
      await settle();
      expect(pieces(), [14400], reason: '80 ms waits while 300 ms is ahead');
      gates[2].complete();
      await until(() => pieces().length == 2);
      expect(pieces()[1], 5760, reason: '120 ms, once 100 ms is in');
      // 400 ms on: 20 ms is left on the page, so what is in goes
      now = now.add(const Duration(milliseconds: 400));
      gates[3].complete();
      expect(await done, {'ok': true});
      expect(pieces(), [14400, 5760, 1920]);
    });

    test('after the page ran dry, the next 300 ms is kept back again: one wait, not a stutter', () async {
      var now = DateTime(2026, 12, 31, 12);
      final late = Completer<void>(), rest = Completer<void>();
      sends([14400, late, 4800, rest, 9600]);
      final s = CharTableSpeak(() => LlmEndpoint(url: g.url, key: _key), clean: _asIs, words: () => _zh, clock: () => now);
      s.push = pushed.add;
      final stats = <Map<String, Object?>>[];
      s.onStats = stats.add;
      final done = s.start('297283213', '你好', 'a');
      await until(() => pieces().length == 1);
      // 300 ms went; a second on, the page has long played it
      now = now.add(const Duration(seconds: 1));
      late.complete();
      await settle();
      expect(pieces(), [14400], reason: '100 ms after it ran dry waits');
      rest.complete();
      await until(() => pieces().length > 1);
      expect(pieces().skip(1).fold<int>(0, (a, b) => a + b), 14400, reason: 'then 300 ms at once');
      expect(await done, {'ok': true});
      expect(stats.single['dry'], 1);
    });
  });

  group('the app plays it (play: native)', () {
    test('the PCM goes to the sound, not the page; the answer and the end come once it has played', () async {
      g.handle = (r) async {
        r.response.bufferOutput = false;
        r.response.add(wavHead());
        r.response.add(pcm(14400 + 4801));
        await r.response.close();
      };
      final snd = _Sound();
      final s = speaker(g.url)..sound = snd;
      final stats = <Map<String, Object?>>[];
      s.onStats = stats.add;
      var answered = false;
      final done = s.start('297283213', '你好', 'a', native: true)..then((_) => answered = true);
      await snd.ending.future.timeout(const Duration(seconds: 5));
      expect(snd.calls.first, ('begin', 'a', 24000));
      expect(snd.fed('a'), 14400 + 4800, reason: 'all of it but the odd byte');
      expect(pushed.where((p) => p['pcm'] != null), isEmpty, reason: 'no PCM to the page');
      expect(pushed, [
        {'token': 'a', 'sampleRate': 24000}
      ]);
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(answered, isFalse, reason: 'it still plays');
      snd.played.complete({'dry': 2});
      expect(await done, {'ok': true});
      expect(pushed.last, {'token': 'a', 'end': true});
      expect(stats.single['play'], 'native');
      expect(stats.single['dry_there'], 2);
    });

    test('a stop while it plays out drops the rest at once', () async {
      g.handle = (r) async {
        r.response.bufferOutput = false;
        r.response.add(wavHead());
        r.response.add(pcm(14400));
        await r.response.close();
      };
      final snd = _Sound();
      final s = speaker(g.url)..sound = snd;
      final done = s.start('297283213', '你好', 'a', native: true);
      await snd.ending.future.timeout(const Duration(seconds: 5));
      expect(s.speaking, isTrue);
      s.stop('a');
      expect((await done)['error'], 'stopped');
      expect(snd.calls.last, ('stop', 'a', null));
      expect(pushed.last, {'token': 'a', 'end': true});
      expect(s.speaking, isFalse);
    });

    test('without native, or without a sound, the page plays it as before', () async {
      g.handle = (r) async {
        r.response.bufferOutput = false;
        r.response.add(wavHead());
        r.response.add(pcm(4800));
        await r.response.close();
      };
      final snd = _Sound();
      final s = speaker(g.url)..sound = snd;
      expect(await s.start('297283213', '好', 'a'), {'ok': true});
      expect(snd.calls, isEmpty);
      expect(sound('a').length, 4800);
      final s2 = speaker(g.url);
      expect(await s2.start('297283213', '好', 'b', native: true), {'ok': true});
      expect(sound('b').length, 4800);
    });
  });

  test("a line's record: timings and sizes, never the words or the key", () async {
    g.handle = (r) async {
      r.response.bufferOutput = false;
      r.response.add(wavHead());
      r.response.add(pcm(24000));
      await r.response.flush();
      r.response.add(pcm(24000, 1));
      await r.response.close();
    };
    final s = speaker(g.url);
    final stats = <Map<String, Object?>>[];
    s.onStats = stats.add;
    expect(await s.start('297283213', '活干完了，测试都过了。', 'rt-1'), {'ok': true});
    final r = stats.single;
    expect(r['token'], 'rt-1');
    expect(r['result'], 'ok');
    expect(r['play'], 'page');
    expect(r['rate'], 24000);
    expect(r['audio_ms'], 1000);
    for (final k in ['ms_head', 'ms_first', 'came_ms', 'pieces_in', 'pieces_out', 'dry']) {
      expect(r[k], isA<int>(), reason: k);
    }
    final all = jsonEncode(r);
    expect(all.contains('活干完了'), isFalse);
    expect(all.contains(_key), isFalse);
    // a refusal has one too
    g.handle = (r) async {
      r.response.statusCode = 401;
      await r.response.close();
    };
    await s.start('297283213', '好', 'rt-2');
    expect(stats.last['result'], 'gateway_auth');
  });

  test("refusals come back with rapp speak's codes and words, the key cut out, and the end pushed", () async {
    Future<Map> refused(int status, Object? body, {ContentType? type}) async {
      pushed.clear();
      g.handle = (r) async {
        r.response.statusCode = status;
        r.response.headers.contentType = type ?? ContentType.json;
        if (body != null) r.response.write(body is String ? body : jsonEncode(body));
        await r.response.close();
      };
      final a = await speaker(g.url).start('297283213', '你好', 't') as Map;
      expect(pushed, [{'token': 't', 'end': true}]);
      expect(jsonEncode(a), isNot(contains(_key)));
      return a;
    }

    expect(await refused(401, null), {'ok': false, 'error': 'gateway_auth', 'message': _zh.rtSpeakAuth});
    expect(await refused(404, {'error': {'code': 'model_not_found', 'message': 'no'}}),
        {'ok': false, 'error': 'no_tts', 'message': _zh.rtSpeakNoTts});
    expect(await refused(404, {'error': {'code': 'E-NO-VOICE', 'message': '这位还没有声纹'}}),
        {'ok': false, 'error': 'E-NO-VOICE', 'message': '这位还没有声纹'});
    expect(await refused(429, {'error': {'code': 'E-BUSY'}}), {'ok': false, 'error': 'E-BUSY', 'message': _zh.rtSpeakServiceFailed('E-BUSY')});
    expect(await refused(502, {'error': {'code': 'upstream_unreachable', 'message': 'key $_key\nrefused'}}),
        {'ok': false, 'error': 'upstream_unreachable', 'message': _zh.rtSpeakGatewaySays('key … refused')});
    expect(await refused(500, 'oops', type: ContentType.text), {'ok': false, 'error': 'gateway_error', 'message': _zh.rtSpeakStatus(500)});
    expect(await refused(200, {'ok': true}), {'ok': false, 'error': 'bad_audio', 'message': _zh.rtSpeakBadAudio});
  });

  test('a redirect is not followed (A4): the other address is never asked', () async {
    final other = Gateway();
    await other.start();
    addTearDown(() => other.server.close(force: true));
    g.handle = (r) async {
      r.response.statusCode = 307;
      r.response.headers.set('location', '${other.url}/v1/audio/speech');
      await r.response.close();
    };
    expect(await speaker(g.url).start('297283213', '你好', 't'), {'ok': false, 'error': 'gateway_error', 'message': _zh.rtSpeakStatus(307)});
    expect(other.requests, isEmpty);
  });

  test("no proxy is used, whatever this app's clients would use (A4)", () async {
    final decoy = Silent();
    await decoy.start();
    addTearDown(decoy.close);
    g.handle = (r) async {
      r.response.bufferOutput = false;
      r.response.add(wavHead());
      r.response.add(pcm(960));
      await r.response.close();
    };
    final a = await HttpOverrides.runWithHttpOverrides(() => speaker(g.url).start('297283213', '你好', 't'), _Decoy(decoy.server.port));
    expect(a, {'ok': true});
    expect(decoy.accepted, 0);
    expect(g.requests.length, 1);
  });

  test('what is not sound: not a WAV, not 16-bit mono, a head and nothing after it', () async {
    for (final (bytes, message) in [
      (utf8.encode('ID3 not a wav at all...'), _zh.rtSpeakBadAudio),
      (wavHead(channels: 2), _zh.rtSpeakBadAudio),
      (wavHead(bits: 8), _zh.rtSpeakBadAudio),
      (wavHead(rate: 4000), _zh.rtSpeakBadAudio),
      (wavHead(), _zh.rtSpeakEmpty),
    ]) {
      pushed.clear();
      g.handle = (r) async {
        r.response.add(bytes);
        await r.response.close();
      };
      expect(await speaker(g.url).start('297283213', '你好', 't'), {'ok': false, 'error': 'bad_audio', 'message': message});
      expect(pushed.last, {'token': 't', 'end': true});
      expect(pushed.where((p) => p['pcm'] != null), isEmpty);
    }
  });

  test('a gateway that does not answer: given up in time (A3), the connection dropped, the end pushed', () async {
    final silent = Silent();
    await silent.start();
    addTearDown(silent.close);
    final t0 = DateTime.now();
    final a = await speaker(silent.url, first: const Duration(milliseconds: 300)).start('297283213', '你好', 't');
    expect(a, {'ok': false, 'error': 'timeout', 'message': _zh.rtSpeakNoSound(0)});
    expect(DateTime.now().difference(t0), lessThan(const Duration(seconds: 3)));
    await silent.hungUp.future.timeout(const Duration(seconds: 3));
    expect(pushed, [{'token': 't', 'end': true}]);
  });

  test('one that stops halfway: given up after the stall; one that goes on too long: after it all', () async {
    final hold = Completer<void>();
    addTearDown(() => hold.isCompleted ? null : hold.complete());
    g.handle = (r) async {
      r.response.bufferOutput = false;
      r.response.add(wavHead());
      r.response.add(pcm(960));
      await r.response.flush();
      await hold.future;
    };
    final a = await speaker(g.url, stall: const Duration(milliseconds: 300)).start('297283213', '你好', 't');
    expect(a, {'ok': false, 'error': 'timeout', 'message': _zh.rtSpeakStalled(0)});
    expect(pushed.first['sampleRate'], 24000);
    expect(sound('t').length, 960);
    expect(pushed.last, {'token': 't', 'end': true});
    pushed.clear();
    g.handle = (r) async {
      r.response.bufferOutput = false;
      r.response.add(wavHead());
      for (var i = 0; i < 40; i++) {
        r.response.add(pcm(960));
        await r.response.flush();
        await Future<void>.delayed(const Duration(milliseconds: 50));
      }
      await r.response.close();
    };
    final b = await speaker(g.url, stall: const Duration(seconds: 1), total: const Duration(milliseconds: 600)).start('297283213', '你好', 'u');
    expect(b, {'ok': false, 'error': 'timeout', 'message': _zh.rtSpeakTooLong(0)});
    expect(pushed.last, {'token': 'u', 'end': true});
  });

  test('stop: the line ends stopped, its connection dropped, the end pushed; without a token every line', () async {
    final silent = Silent();
    await silent.start();
    addTearDown(silent.close);
    final s = speaker(silent.url);
    final a = s.start('297283213', '你好', 'a');
    final b = s.start('297283213', '再见', 'b');
    await Future<void>.delayed(const Duration(milliseconds: 200));
    expect(s.speaking, isTrue);
    expect(s.stop('a'), {'ok': true});
    expect(await a, {'ok': false, 'error': 'stopped', 'message': _zh.rtSpeakStopped});
    await silent.hungUp.future.timeout(const Duration(seconds: 3));
    expect(s.stop(null), {'ok': true});
    expect(await b, {'ok': false, 'error': 'stopped', 'message': _zh.rtSpeakStopped});
    expect(pushed, [{'token': 'a', 'end': true}, {'token': 'b', 'end': true}]);
    expect(s.speaking, isFalse);
  });

  test('a stop before its start: the start stops at once and asks nothing; after a while it is forgotten', () async {
    var now = DateTime(2026, 12, 30);
    final s = CharTableSpeak(() => LlmEndpoint(url: g.url, key: _key), clean: _asIs, words: () => _zh, clock: () => now);
    s.push = pushed.add;
    g.handle = (r) async {
      r.response.bufferOutput = false;
      r.response.add(wavHead());
      r.response.add(pcm(960));
      await r.response.close();
    };
    expect(s.stop('early'), {'ok': true});
    expect(await s.start('297283213', '你好', 'early'), {'ok': false, 'error': 'stopped', 'message': _zh.rtSpeakStopped});
    expect(pushed, [{'token': 'early', 'end': true}]);
    expect(g.requests, isEmpty);
    expect(await s.start('297283213', '你好', 'early'), {'ok': true}, reason: 'remembered once');
    s.stop('late');
    now = now.add(const Duration(minutes: 2));
    expect(await s.start('297283213', '你好', 'late'), {'ok': true}, reason: 'forgotten after a while');
  });

  test('a second start of a line that is on is refused; the page going stops every line', () async {
    final silent = Silent();
    await silent.start();
    addTearDown(silent.close);
    final s = speaker(silent.url);
    final a = s.start('297283213', '你好', 'a');
    expect(() => s.start('297283213', '你好', 'a'), throwsA(isA<CharRtRefused>()));
    s.dispose();
    expect((await a)['error'], 'stopped');
    expect(s.push, isNull);
  });

  test('no gateway, an https one, one that cannot be reached: no_gateway, no_gateway, gateway_unreachable', () async {
    expect(speaker('').usable, isFalse);
    expect(speaker(g.url, key: '').usable, isFalse);
    expect(speaker('https://gw.test').usable, isFalse);
    expect(speaker(g.url).usable, isTrue);
    expect(await speaker('').start('297283213', '你好', 't'), {'ok': false, 'error': 'no_gateway', 'message': _zh.rtSpeakNoGateway});
    expect(await speaker('https://gw.test').start('297283213', '你好', 't'), {'ok': false, 'error': 'no_gateway', 'message': _zh.rtSpeakHttps});
    final free = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    final port = free.port;
    await free.close();
    expect(await speaker('127.0.0.1:$port').start('297283213', '你好', 't'),
        {'ok': false, 'error': 'gateway_unreachable', 'message': _zh.rtSpeakUnreachable('127.0.0.1:$port')});
    expect(g.requests, isEmpty);
  });

  test('the key and the words are in no push and no answer (A1, A2)', () async {
    const words = '这是一句不该出现在别处的话';
    g.handle = (r) async {
      r.response.statusCode = 503;
      r.response.headers.contentType = ContentType.json;
      r.response.write(jsonEncode({'error': {'code': 'E-NOT-READY', 'message': '没准备好 $_key'}}));
      await r.response.close();
    };
    final a = await speaker(g.url).start('297283213', words, 't');
    final all = jsonEncode([a, ...pushed]);
    expect(all, isNot(contains(_key)));
    expect(all, isNot(contains(words)));
    expect(a['message'], '没准备好 …');
  });

  group('the WAV head', () {
    test('the rate, a chunk before data skipped, and the PCM after it in any cut', () {
      final head = wavHead(rate: 48000, extra: [...ascii.encode('LIST'), 3, 0, 0, 0, 1, 2, 3, 0]);
      final all = [...head, ...pcm(10)];
      for (var cut = 1; cut < all.length; cut++) {
        final w = SpeakWav();
        final got = [...w.feed(all.sublist(0, cut)), ...w.feed(all.sublist(cut))];
        expect(got, pcm(10), reason: 'cut at $cut');
        expect(w.rate, 48000);
      }
    });

    test('no data within the first 4 KB is no WAV', () {
      final w = SpeakWav();
      final head = wavHead(extra: [...ascii.encode('JUNK'), 0, 0x20, 0, 0, ...List.filled(0x2000, 0)]);
      expect(() => w.feed(head.sublist(0, 5000)), throwsFormatException);
    });
  });

  group('the bridge', () {
    CharTableBridge b(CharTableSpeak? s) => CharTableBridge(
          log: (_, _) async => {},
          say: (_, _, {required queue, trace, required spoken, required all}) async => {},
          lead: () async => null,
          seated: () async => [],
          stop: (_) async => {},
          speak: s,
        );

    test('speak is listed only with a gateway set up; its arguments are checked before anything is asked', () async {
      expect((await b(speaker(g.url)).call('hello', {}) as Map)['ops'], ['log', 'say', 'stop', 'speak']);
      expect((await b(speaker('')).call('hello', {}) as Map)['ops'], ['log', 'say', 'stop']);
      expect((await b(null).call('hello', {}) as Map)['ops'], ['log', 'say', 'stop']);
      final ok = b(speaker(g.url));
      for (final (args, why) in <(Map<Object?, Object?>, String)>[
        ({'action': 'louder'}, 'action'),
        ({}, 'action'),
        ({'action': 'start', 'device': '297283213', 'token': 't'}, 'text'),
        ({'action': 'start', 'device': '297283213', 'text': '  ', 'token': 't'}, 'text'),
        ({'action': 'start', 'device': '297283213', 'text': '字' * 2001, 'token': 't'}, 'text'),
        ({'action': 'start', 'device': 'a b', 'text': '好', 'token': 't'}, 'device'),
        ({'action': 'start', 'text': '好', 'token': 't'}, 'device'),
        ({'action': 'start', 'device': '297283213', 'text': '好'}, 'token'),
        ({'action': 'start', 'device': '297283213', 'text': '好', 'token': 'a b'}, 'token'),
        ({'action': 'stop', 'token': 7}, 'token'),
      ]) {
        await expectLater(ok.call('speak', args), throwsA(isA<CharRtRefused>().having((e) => e.why, 'why', why)), reason: '$args');
      }
      expect(g.requests, isEmpty);
      await expectLater(b(null).call('speak', {'action': 'stop'}), throwsA(isA<CharRtRefused>()));
    });

    test('start says the words without the blanks around them; stop with a token or none', () async {
      g.handle = (r) async {
        r.response.bufferOutput = false;
        r.response.add(wavHead());
        r.response.add(pcm(960));
        await r.response.close();
      };
      final ok = b(speaker(g.url));
      expect(await ok.call('speak', {'action': 'start', 'device': '297283213', 'text': '  你好 ', 'token': 'rt-9'}), {'ok': true});
      expect(jsonDecode(g.requests.single.body)['input'], '你好');
      expect(await ok.call('speak', {'action': 'stop', 'token': 'rt-9'}), {'ok': true});
      expect(await ok.call('speak', {'action': 'stop'}), {'ok': true});
      expect(charRtSpoken('字' * 2000).length, 2000);
    });

    test('hello says the app plays a line only where there is a sound; play: native goes to it', () async {
      expect((await b(speaker(g.url)).call('hello', {}) as Map).containsKey('speakPlay'), isFalse);
      expect((await b(speaker('')..sound = _Sound()).call('hello', {}) as Map).containsKey('speakPlay'), isFalse);
      final snd = _Sound()..played.complete({});
      final s = speaker(g.url)..sound = snd;
      expect((await b(s).call('hello', {}) as Map)['speakPlay'], ['native']);
      g.handle = (r) async {
        r.response.bufferOutput = false;
        r.response.add(wavHead());
        r.response.add(pcm(960));
        await r.response.close();
      };
      expect(await b(s).call('speak', {'action': 'start', 'device': '297283213', 'text': '好', 'token': 'n', 'play': 'native'}), {'ok': true});
      expect(snd.fed('n'), 960);
      expect(await b(s).call('speak', {'action': 'start', 'device': '297283213', 'text': '好', 'token': 'p', 'play': 'loud'}), {'ok': true});
      expect(snd.fed('p'), 0, reason: 'anything else: the page');
    });
  });
}

/// The app's player, as the tests see it: what it was told; `end` answers once [played] completes.
class _Sound implements CharSpeakSound {
  final calls = <(String, String, int?)>[];
  final bytes = <String, int>{};
  final ending = Completer<void>();
  final played = Completer<Map<String, Object?>>();

  int fed(String token) => bytes[token] ?? 0;

  @override
  Future<void> begin(String token, int rate) async => calls.add(('begin', token, rate));

  @override
  Future<void> feed(String token, Uint8List pcm) async {
    calls.add(('feed', token, pcm.length));
    bytes[token] = fed(token) + pcm.length;
  }

  @override
  Future<Map<String, Object?>> end(String token) {
    calls.add(('end', token, null));
    if (!ending.isCompleted) ending.complete();
    return played.future;
  }

  @override
  Future<void> stop(String token) async => calls.add(('stop', token, null));
}
