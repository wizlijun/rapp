// Measurement only (phone-speak-stutter): how a Host's line reaches the page. Skipped unless RAPP_SPEAK_BENCH is set:
//   RAPP_SPEAK_BENCH=1 flutter test test/char_table/speak_bench_test.dart   (about 70 s, prints BENCH lines)
// A fake gateway sends a WAV on a schedule; the real [CharTableSpeak] pushes it; a model of the page's AudioOut
// (rapp-roundtable web/src/audio-out.ts push(): `at = next > now ? next : now + 0.08`) counts the gaps.
import 'dart:convert';
import 'dart:io';
import 'dart:math';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/speak.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/llm_api.dart';

final _zh = lookupChatL10n(const Locale('zh'));

Uint8List wavHead(int rate) {
  final b = BytesBuilder();
  void u16(int v) => b.add([v & 255, v >> 8 & 255]);
  void u32(int v) => b.add([v & 255, v >> 8 & 255, v >> 16 & 255, v >> 24 & 255]);
  b.add(ascii.encode('RIFF'));
  u32(0xFFFFFFFF);
  b.add(ascii.encode('WAVEfmt '));
  u32(16);
  u16(1);
  u16(1);
  u32(rate);
  u32(rate * 2);
  u16(2);
  u16(16);
  b.add(ascii.encode('data'));
  u32(0xFFFFFFFF);
  return b.toBytes();
}

/// Mac → relay → 高桥 (localhost:28004/healthz, 30 tries, 2026-12-31): time to first byte minus the least, ms.
const relayJitter = [0,2,4,9,14,14,16,20,24,24,29,30,32,33,44,46,46,49,52,54,55,62,98,98,105,114,117,120,123,145];

/// [bytes] of PCM sent [atMs] after the request came.
typedef Send = ({int atMs, int bytes});

const rate = 24000, bpms = 48; // bytes per ms

List<Send> inOrder(List<Send> s) {
  // TCP keeps the order: a piece never overtakes the one before it.
  var last = 0;
  return [for (final x in s) (atMs: last = max(last, x.atMs), bytes: x.bytes)];
}

/// Synthesis that streams [chunkMs] pieces at [rtf] (a piece is out rtf×chunkMs after the one before), after [firstMs],
/// each late by [hops] draws of the relay's jitter.
List<Send> streamed(int audioMs, {int chunkMs = 80, double rtf = 0.5, int firstMs = 500, int hops = 0, double stalls = 0, int seed = 1}) {
  final r = Random(seed);
  final out = <Send>[];
  var t = firstMs.toDouble();
  for (var a = 0; a < audioMs; a += chunkMs) {
    var j = 0;
    for (var h = 0; h < hops; h++) {
      j += relayJitter[r.nextInt(relayJitter.length)];
    }
    // Wi-Fi on the phone: now and then a lost packet held back for a retransmission
    if (r.nextDouble() < stalls) j += 300;
    out.add((atMs: (t + j).round(), bytes: min(chunkMs, audioMs - a) * bpms));
    t += chunkMs * rtf;
  }
  return inOrder(out);
}

/// rapp-tts R6.5 when the engine cannot stream: each sentence whole, once it is made ([rtf] × its length).
List<Send> bySentence(List<int> sentencesMs, {double rtf = 0.5, int hops = 0, int seed = 1}) {
  final r = Random(seed);
  final out = <Send>[];
  var t = 0.0;
  for (final s in sentencesMs) {
    t += s * rtf;
    var j = 0;
    for (var h = 0; h < hops; h++) {
      j += relayJitter[r.nextInt(relayJitter.length)];
    }
    // a sentence comes in 16 KB reads, as a socket gives it
    for (var b = 0; b < s * bpms; b += 16384) {
      out.add((atMs: (t + j).round(), bytes: min(16384, s * bpms - b)));
    }
  }
  return inOrder(out);
}

/// The page's AudioOut, as it is: a piece that comes after the last one ran out starts [lead] s after it came.
class Page {
  Page(this.lead);
  final double lead;
  double next = 0;
  int pieces = 0, under = 0;
  double gapMs = 0, firstAt = -1;
  final slack = <double>[]; // ms of sound still queued when a piece came
  void push(double now, double dur) {
    pieces++;
    double at;
    if (next > now) {
      slack.add((next - now) * 1000);
      at = next;
    } else {
      if (next > 0) {
        under++;
        gapMs += (now + lead - next) * 1000;
        slack.add((next - now) * 1000);
      }
      at = now + lead;
    }
    if (firstAt < 0) firstAt = at;
    next = at + dur;
  }
}

double pct(List<double> v, double p) {
  if (v.isEmpty) return double.nan;
  final s = [...v]..sort();
  return s[min(s.length - 1, (p * (s.length - 1)).round())];
}

Future<String> run(String name, List<Send> plan, {double lead = 0.08, int bridgeMs = 0, int seed = 7}) async {
  final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
  server.listen((r) async {
    await utf8.decoder.bind(r).join();
    final w = Stopwatch()..start();
    r.response.bufferOutput = false;
    r.response.headers.contentType = ContentType('audio', 'wav');
    r.response.add(wavHead(rate));
    await r.response.flush();
    var k = 0;
    for (final s in plan) {
      final wait = s.atMs - w.elapsedMilliseconds;
      if (wait > 0) await Future.delayed(Duration(milliseconds: wait));
      r.response.add(Uint8List.fromList(List.filled(s.bytes, (k++) & 255)));
      await r.response.flush();
    }
    await r.response.close();
  });
  final s = CharTableSpeak(() => LlmEndpoint(url: 'http://127.0.0.1:${server.port}', key: 'k'), clean: (t) async => t, words: () => _zh);
  final clock = Stopwatch()..start();
  final at = <double>[], ms = <double>[], cost = <double>[];
  s.push = (v) {
    final t = clock.elapsedMicroseconds / 1e6;
    final pcm = v['pcm'];
    if (pcm is String) {
      // what the pane does with it before the channel: JSON, then the codec's UTF-8
      final c = Stopwatch()..start();
      utf8.encode(jsonEncode(v));
      cost.add(c.elapsedMicroseconds / 1000);
      at.add(t);
      ms.add(base64Decode(pcm).length / bpms);
    }
  };
  await s.start('d', 'x', 't');
  await server.close(force: true);
  final page = Page(lead);
  final r = Random(seed);
  var last = 0.0;
  for (var i = 0; i < at.length; i++) {
    // the page's main thread busy for up to [bridgeMs]; pieces keep their order
    last = max(last, at[i] + r.nextInt(bridgeMs + 1) / 1000);
    page.push(last, ms[i] / 1000);
  }
  final gaps = [for (var i = 1; i < at.length; i++) (at[i] - at[i - 1]) * 1000];
  final audio = ms.fold<double>(0, (a, b) => a + b);
  String f(double v) => v.toStringAsFixed(0);
  return '$name | audio ${f(audio)} ms | first push ${f(at.first * 1000)} ms | pushes ${at.length} '
      '(${f(pct(ms, 0))}–${f(pct(ms, 1))} ms each) | between pushes p50 ${f(pct(gaps, .5))} p95 ${f(pct(gaps, .95))} max ${f(pct(gaps, 1))} ms '
      '| Dart cost/push p50 ${pct(cost, .5).toStringAsFixed(3)} max ${pct(cost, 1).toStringAsFixed(3)} ms '
      '| page: queued when a piece came p5 ${f(pct(page.slack, .05))} min ${f(pct(page.slack, 0))} ms, ran dry ${page.under}×, silence ${f(page.gapMs)} ms';
}

void main() {
  test('bench', () async {
    final rows = <String>[
      await run('A stream RTF0.5, no hop          ', streamed(6000)),
      await run('B stream RTF0.5, 1 relay hop     ', streamed(6000, hops: 1)),
      await run('C stream RTF0.5, 2 relay hops    ', streamed(6000, hops: 2)),
      await run('D stream RTF0.9, 2 relay hops    ', streamed(6000, rtf: 0.9, hops: 2)),
      await run('E by sentence RTF0.5, 2 hops     ', bySentence([900, 2600, 1800], hops: 2)),
      await run('F whole file at once (3.3 s)     ', [for (var b = 0; b < 6500 * bpms; b += 16384) (atMs: 3300, bytes: min(16384, 6500 * bpms - b))]),
      await run('G RTF0.9, 2 hops, Wi-Fi stalls 5%', streamed(6000, rtf: 0.9, hops: 2, stalls: .05)),
      await run('H RTF1.0, 2 hops                 ', streamed(6000, rtf: 1.0, hops: 2)),
      await run('I RTF0.9, 2 hops, page busy 60ms ', streamed(6000, rtf: 0.9, hops: 2), bridgeMs: 60),
      await run('J RTF0.7, 2 hops, stalls 5%, busy', streamed(6000, rtf: 0.7, hops: 2, stalls: .05), bridgeMs: 60),
      // the relay link's pacer at its floor, 256 kbit/s, under 384 kbit/s of 24 kHz PCM: it comes at 2/3 of the speed it plays
      await run('K paced 256 kbit/s, 2 hops       ', streamed(6000, rtf: 1.5, hops: 2)),
      await run('L RTF1.15, 2 hops                ', streamed(6000, rtf: 1.15, hops: 2)),
    ];
    // ignore: avoid_print
    for (final r in rows) {
      // ignore: avoid_print
      print('BENCH $r');
    }
  }, timeout: const Timeout(Duration(minutes: 3)), skip: Platform.environment['RAPP_SPEAK_BENCH'] == null ? 'a measurement: RAPP_SPEAK_BENCH=1' : false);
}
