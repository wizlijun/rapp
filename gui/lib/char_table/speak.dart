// Host 出声 on a phone or tablet: the `speak` op of the round table's `rt` bridge (rt-ios-tv-speak; rt-ios-parity §2
// row 18, rapp-speak spec §3, §10). A phone has no `rapp speak`; this does what it does, in the app:
//   - The gateway is the one this phone's settings name (`local/llm.json`, [LlmEndpoint]) and no other (A4): no proxy,
//     no redirect followed, an https address not used (§10.6, as the command).
//   - `POST <gateway>/v1/audio/speech`, `Authorization: Bearer <key>`, `{"model":"tts-lite","input":<words>,"voice":<the
//     Host's device id>,"response_format":"wav","stream":true}` (R3.3).
//   - The WAV's head gives the rate; its PCM goes to the page as it comes: `rt.speak({token, sampleRate})` once, then
//     `{token, pcm}` (base64, 16-bit little-endian mono as it came, an even number of bytes), and always
//     `{token, end: true}` last, stopped or failed too. The start's answer comes when the line is done: `{ok: true}`, or
//     `{ok: false, error, message}` with rapp speak's codes (R3.10), `stopped` when it was stopped.
//   - Kept back to smooth it out (phone-speak-stutter): the first [speakPrime] of sound, or all of a shorter line, goes at
//     once; after that pieces of 100–300 ms ([speakPieceMin], [speakPieceMax]; 20 ms when the page has little left). When
//     the page has played all it had before more came (as far as the clock here tells), the next [speakPrime] is kept
//     back again: one short wait, not a stutter. The page plays a piece that comes late 80 ms after it came, so before,
//     each late piece was a gap of its own.
//   - `play: native` (iOS, [CharSpeakSound]): the app plays the PCM itself, in its own audio session, which the ring
//     switch does not silence; the page gets the rate, the level ([CharSpeakSound] pushes it) and the end, no PCM. The
//     answer comes once the sound has played.
//   - One record per line in rt-say.log ([onStats]): timings, sizes, how often the page ran dry. No words, no key.
//   - 20 s to the first sound after the head, 20 s between pieces after it, 120 s in all (R3.7, §10.4).
//   - A stop may come before its start: its token is kept [CharTableSpeak.keepStopped], and that start stops at once.
//   - The key is in no push, no answer and no log (A2: scrubbed from what the gateway says back); the words are logged
//     nowhere (A1).
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import '../l10n/chat/chat_l10n.dart';
import '../l10n/language.dart';
import '../llm_api.dart' show LlmEndpoint;
import 'bridge.dart' show CharRtAnswer, CharRtRefused, charRtFailed;

/// The model rapp speak asks for (§9 item 5).
const speakModel = 'tts-lite';

/// The most characters a line may have (R3.2).
const speakMaxChars = 2000;

/// The sound kept back before a line starts, and again after the page ran dry.
const speakPrime = Duration(milliseconds: 300);

/// Pieces to the page once the line plays, but when it has little left ([speakLow]): then from 20 ms.
const speakPieceMin = Duration(milliseconds: 100), speakPieceMax = Duration(milliseconds: 300);
const speakLow = Duration(milliseconds: 150);

/// A piece that comes late plays this much after it came on the page (its AudioOut's lead): the page ran dry only once
/// what was pushed has played and this has gone by too.
const speakLead = Duration(milliseconds: 80);

/// Where a line plays when the page asks for `play: native` (iOS): the app's own audio session, `.playback`, which
/// the ring switch does not silence. A web view's Web Audio is ambient sound to iOS whatever the app sets (WebKit plays
/// it in its own session), so the ring switch silenced it there.
abstract class CharSpeakSound {
  /// Line [token] plays at [rate]; one that played before is stopped.
  Future<void> begin(String token, int rate);

  /// 16-bit little-endian mono, an even number of bytes, after what came before.
  Future<void> feed(String token, Uint8List pcm);

  /// Done once all of [token] has played: `{dry: n}`, how often it ran out before more came.
  Future<Map<String, Object?>> end(String token);

  /// What is left of [token] is dropped.
  Future<void> stop(String token);
}

/// The most bytes of a refusal's body that are read.
const _errorMax = 64 << 10;

/// The head of a streamed WAV, read as it comes: the rate, and where the PCM begins. 16-bit mono PCM only.
class SpeakWav {
  final _head = BytesBuilder(copy: false);
  int? _rate;
  bool _inData = false;

  /// The samples per second; null until the head is in.
  int? get rate => _rate;

  /// The longest head looked through for the `data` chunk.
  static const headMax = 4096;

  /// The PCM in [piece], once the head is through. Throws [FormatException] for what is no such WAV.
  Uint8List feed(List<int> piece) {
    if (_inData) return piece is Uint8List ? piece : Uint8List.fromList(piece);
    _head.add(piece);
    final b = _head.toBytes();
    if (b.length < 12) return Uint8List(0);
    String tag(int at) => String.fromCharCodes(b.sublist(at, at + 4));
    int u16(int at) => b[at] | b[at + 1] << 8;
    int u32(int at) => b[at] | b[at + 1] << 8 | b[at + 2] << 16 | b[at + 3] << 24;
    if (tag(0) != 'RIFF' || tag(8) != 'WAVE') throw const FormatException('not a wav');
    var at = 12;
    int? rate;
    while (at + 8 <= b.length) {
      final id = tag(at), size = u32(at + 4);
      if (id == 'fmt ') {
        if (at + 8 + 16 > b.length) break;
        final format = u16(at + 8), channels = u16(at + 10), bits = u16(at + 22);
        rate = u32(at + 12);
        if ((format != 1 && format != 0xFFFE) || channels != 1 || bits != 16 || rate < 8000 || rate > 192000) {
          throw const FormatException('not 16-bit mono pcm');
        }
      } else if (id == 'data') {
        if (rate == null) throw const FormatException('data before fmt');
        _rate = rate;
        _inData = true;
        return Uint8List.sublistView(b, at + 8);
      }
      // A streamed WAV may say 0xFFFFFFFF for a length: only `data`'s, which is not skipped.
      at += 8 + size + (size & 1);
    }
    if (b.length > headMax) throw const FormatException('no data chunk');
    return Uint8List(0);
  }
}

/// `speak` (rt-ios-parity §2): one Host's voice saying a line, pushed to the page as it comes.
class CharTableSpeak {
  CharTableSpeak(
    this.endpoint, {
    required this.clean,
    this.first = const Duration(seconds: 20),
    this.stall = const Duration(seconds: 20),
    this.total = const Duration(seconds: 120),
    this.keepStopped = const Duration(seconds: 60),
    ChatL10n Function()? words,
    DateTime Function()? clock,
  })  : _words = words ?? (() => lookupChatL10n(currentLanguage.locale)),
        _clock = clock ?? DateTime.now;

  /// The gateway in this phone's settings, as it is now.
  final LlmEndpoint Function() endpoint;

  /// What of a line is read out (speak-clean): the hub's `speak_clean`, the code `rapp speak` runs (rust/net/src/spoken.rs),
  /// so the round table reads the same here as on a computer. Empty: nothing is left to read.
  final Future<String> Function(String text) clean;
  final Duration first, stall, total;

  /// How long a stop that came before its start is remembered.
  final Duration keepStopped;
  final ChatL10n Function() _words;
  final DateTime Function() _clock;

  /// To the page: `rt.speak(v)`.
  void Function(Map<String, Object?> v)? push;

  /// Before each line: makes the sound play (on iOS the audio session; the native side does it).
  Future<void> Function()? ready;

  /// Where `play: native` plays; null: nowhere, the page plays every line.
  CharSpeakSound? sound;

  /// A line's timings when it is done (rt-say.log): no words, no key.
  void Function(Map<String, Object?> stats)? onStats;

  final _on = <String, _Line>{};

  /// Lines whose stream is done, playing out in [sound].
  final _draining = <String, _Line>{};
  final _stopped = <String, DateTime>{};

  /// A gateway is set up here, of the kind this speaks to: `hello` lists `speak`.
  bool get usable {
    final e = endpoint();
    return e.configured && e.base!.startsWith('http://');
  }

  /// Says [text] in the voice of [device]'s Host, pushed under [token]: `{ok: true}` once it is said.
  /// With [native] (and a [sound]), the app plays it.
  Future<CharRtAnswer> start(String device, String text, String token, {bool native = false}) {
    if (_on.containsKey(token) || _draining.containsKey(token)) throw CharRtRefused('token');
    _forget();
    if (_stopped.remove(token) != null) {
      push?.call({'token': token, 'end': true});
      return Future.value(charRtFailed('stopped', _words().rtSpeakStopped));
    }
    final line = _on[token] = _Line(token, _clock, native ? sound : null);
    unawaited(_run(line, device, text));
    return line.done.future;
  }

  /// Stops the line of [token] (one not started yet, when it is); every line without one.
  CharRtAnswer stop(String? token) {
    if (token == null) {
      for (final l in [..._on.values, ..._draining.values]) {
        _finish(l, _stoppedAnswer());
      }
      return {'ok': true};
    }
    final l = _on[token] ?? _draining[token];
    if (l != null) {
      _finish(l, _stoppedAnswer());
    } else {
      _forget();
      _stopped[token] = _clock();
      while (_stopped.length > 64) {
        _stopped.remove(_stopped.keys.first);
      }
    }
    return {'ok': true};
  }

  /// A line is being said.
  bool get speaking => _on.isNotEmpty || _draining.isNotEmpty;

  CharRtAnswer _stoppedAnswer() => charRtFailed('stopped', _words().rtSpeakStopped);

  void _forget() {
    final now = _clock();
    _stopped.removeWhere((_, at) => now.difference(at) > keepStopped);
  }

  void _finish(_Line l, CharRtAnswer answer) {
    final stopped = answer['error'] == 'stopped';
    if (l.ended) {
      // Stopped while it plays out: the rest is dropped.
      if (stopped && identical(_draining.remove(l.token), l)) {
        unawaited(l.sound!.stop(l.token).catchError((_) {}));
        _done(l, answer);
      }
      return;
    }
    l.ended = true;
    l.wait?.cancel();
    l.all?.cancel();
    l.client?.close(force: true);
    if (identical(_on[l.token], l)) _on.remove(l.token);
    // What came plays out, cut off midway too; only a stop drops it.
    if (!stopped) l.flush(push);
    final s = l.sound;
    if (s != null && l.fed) {
      if (stopped) {
        unawaited(s.stop(l.token).catchError((_) {}));
      } else {
        _draining[l.token] = l;
        // As long as the sound left to play, and a while more: a sound that never says it is done ends anyway.
        final left = l.playsUntil?.difference(_clock()) ?? Duration.zero;
        unawaited(s.end(l.token).timeout(left + const Duration(seconds: 10)).then((r) {
          final dry = r['dry'];
          if (dry is int) l.dryThere = dry;
        }, onError: (_) {}).whenComplete(() {
          if (identical(_draining.remove(l.token), l)) _done(l, answer);
        }));
        return;
      }
    }
    _done(l, answer);
  }

  void _done(_Line l, CharRtAnswer answer) {
    if (l.done.isCompleted) return;
    push?.call({'token': l.token, 'end': true});
    l.done.complete(answer);
    final st = onStats;
    if (st == null) return;
    try {
      st(l.stats(answer));
    } catch (_) {
      // A record that cannot be made never stops a line.
    }
  }

  Future<void> _run(_Line line, String device, String text) async {
    final w = _words();
    final e = endpoint();
    final base = e.base;
    if (base == null || e.key.isEmpty) return _finish(line, charRtFailed('no_gateway', w.rtSpeakNoGateway));
    if (!base.startsWith('http://')) return _finish(line, charRtFailed('no_gateway', w.rtSpeakHttps));
    final uri = Uri.parse('$base/v1/audio/speech');
    final addr = uri.host.contains(':') ? '[${uri.host}]:${uri.port}' : '${uri.host}:${uri.port}';
    // speak-clean (峻哥（owner）01-01): only what is read goes to the gateway, never the words as shown; with nothing left,
    // nothing is said, and that is no failure. When the hub cannot say what is read, the line is not said.
    final String said;
    try {
      said = (await clean(text).timeout(first)).trim();
    } catch (e) {
      return _finish(line, charRtFailed('failed', '$e'));
    }
    if (line.ended) return;
    if (said.isEmpty) return _finish(line, {'ok': true});
    line.arm(first, () => _finish(line, charRtFailed('timeout', w.rtSpeakNoSound(first.inSeconds))));
    line.all = Timer(total, () => _finish(line, charRtFailed('timeout', w.rtSpeakTooLong(total.inSeconds))));
    try {
      await ready?.call();
    } catch (_) {
      // The page plays what it can.
    }
    if (line.ended) return;
    line.asked = _clock();
    final client = line.client = HttpClient()
      ..findProxy = ((_) => 'DIRECT')
      ..connectionTimeout = first
      ..autoUncompress = false;
    var answered = false;
    try {
      final req = await client.postUrl(uri);
      req.followRedirects = false;
      req.headers
        ..set(HttpHeaders.authorizationHeader, 'Bearer ${e.key}')
        ..contentType = ContentType.json
        ..set(HttpHeaders.acceptHeader, 'audio/wav');
      req.add(utf8.encode(jsonEncode(
          {'model': speakModel, 'input': said, 'voice': device, 'response_format': 'wav', 'stream': true})));
      final res = await req.close();
      answered = true;
      line.head = _clock();
      if (line.ended) return;
      final json = (res.headers.contentType?.mimeType ?? '').toLowerCase().contains('json');
      if (res.statusCode != 200 || json) {
        final body = <int>[];
        await for (final p in res) {
          body.addAll(p);
          if (body.length >= _errorMax) break;
        }
        if (line.ended) return;
        return _finish(line,
            res.statusCode == 200 ? charRtFailed('bad_audio', w.rtSpeakBadAudio) : speakRefusal(res.statusCode, body, e.key, w));
      }
      final wav = SpeakWav();
      var sound = false;
      await for (final piece in res) {
        if (line.ended) return;
        final pcm = wav.feed(piece);
        if (!line.toldRate && wav.rate != null) {
          line.toldRate = true;
          line.rate = wav.rate!;
          push?.call({'token': line.token, 'sampleRate': wav.rate});
          final s = line.sound;
          if (s != null) unawaited(s.begin(line.token, wav.rate!).catchError((_) {}));
        }
        if (pcm.isEmpty) continue;
        sound = true;
        line.arm(stall, () => _finish(line, charRtFailed('timeout', w.rtSpeakStalled(stall.inSeconds))));
        line.out(pcm, push);
      }
      if (line.ended) return;
      if (!sound) return _finish(line, charRtFailed('bad_audio', wav.rate == null ? w.rtSpeakBadAudio : w.rtSpeakEmpty));
      _finish(line, {'ok': true});
    } on FormatException {
      _finish(line, charRtFailed('bad_audio', w.rtSpeakBadAudio));
    } on SocketException {
      _finish(line, answered ? charRtFailed('gateway_error', w.rtSpeakCut) : charRtFailed('gateway_unreachable', w.rtSpeakUnreachable(addr)));
    } on HttpException {
      _finish(line, answered ? charRtFailed('gateway_error', w.rtSpeakCut) : charRtFailed('gateway_unreachable', w.rtSpeakUnreachable(addr)));
    } catch (_) {
      _finish(line, charRtFailed('gateway_error', w.rtSpeakCut));
    }
  }

  /// The page went: every line stops, nothing more is pushed.
  void dispose() {
    stop(null);
    push = null;
    ready = null;
  }
}

class _Line {
  _Line(this.token, this._clock, this.sound);
  final String token;
  final DateTime Function() _clock;

  /// Where it plays when the app plays it (`play: native`); null: the page.
  final CharSpeakSound? sound;
  final done = Completer<CharRtAnswer>();
  HttpClient? client;
  Timer? wait, all;
  bool ended = false, toldRate = false;
  int rate = 24000;
  final _pending = BytesBuilder();

  /// Kept back until [speakPrime] is in: at the start, and after the page ran dry.
  bool _priming = true;

  /// When what went out has played, as far as the clock here tells (the page's lead aside); null: nothing went yet.
  DateTime? playsUntil;

  /// Something went to [sound].
  bool fed = false;

  // What [stats] says.
  DateTime? asked, head, firstSound, _lastPiece;
  final _between = <int>[];
  int _bytes = 0, _pieces = 0, _sent = 0, dryHere = 0;
  int? dryThere;
  Duration _held = Duration.zero;

  void arm(Duration d, void Function() then) {
    wait?.cancel();
    wait = Timer(d, then);
  }

  int _bytesOf(Duration d) => _even(rate * 2 * d.inMicroseconds ~/ 1000000);
  Duration _length(int bytes) => Duration(microseconds: bytes * 1000000 ~/ (rate * 2));

  /// [pcm] as it came from the gateway: kept back or sent on (the top of this file says how).
  void out(Uint8List pcm, void Function(Map<String, Object?>)? push) {
    final now = _clock();
    firstSound ??= now;
    if (_lastPiece != null) _between.add(now.difference(_lastPiece!).inMilliseconds);
    _lastPiece = now;
    _bytes += pcm.length;
    _pieces++;
    _pending.add(pcm);
    final until = playsUntil;
    if (!_priming && until != null && now.isAfter(until.add(speakLead))) {
      // The page played all it had before this came: keep back enough to go on smoothly.
      _priming = true;
      dryHere++;
    }
    if (_priming) {
      if (_pending.length < _bytesOf(speakPrime)) return;
      _priming = false;
      if (until == null && asked != null) _held = now.difference(firstSound!);
      _send(_bytesOf(speakPieceMax), push, least: 2);
      return;
    }
    final low = until == null || until.difference(now) < speakLow;
    _send(_bytesOf(speakPieceMax), push, least: low ? _bytesOf(const Duration(milliseconds: 20)) : _bytesOf(speakPieceMin));
  }

  /// What waited, at the end (an odd last byte is no sample).
  void flush(void Function(Map<String, Object?>)? push) => _send(_bytesOf(speakPieceMax), push, least: 2);

  /// What waits, in pieces of at most [most] bytes, while at least [least] is there.
  void _send(int most, void Function(Map<String, Object?>)? push, {required int least}) {
    while (_pending.length >= least && _pending.length >= 2) {
      final b = _pending.takeBytes();
      final n = _even(b.length < most ? b.length : most);
      final piece = Uint8List.sublistView(b, 0, n);
      final now = _clock();
      final from = playsUntil == null || now.isAfter(playsUntil!) ? now : playsUntil!;
      playsUntil = from.add(_length(n));
      _sent++;
      final s = sound;
      if (s != null) {
        fed = true;
        unawaited(s.feed(token, Uint8List.fromList(piece)).catchError((_) {}));
      } else {
        push?.call({'token': token, 'pcm': base64Encode(piece)});
      }
      _pending.add(Uint8List.sublistView(b, n));
    }
  }

  /// This line's record (rt-say.log): how long to the answer's head and to the first sound, how long the sound was and
  /// the time it took to come (over 1: it came slower than it plays), the waits between pieces, how often the page ran
  /// dry (as the clock here tells; and as the app's player counted, when it played it).
  Map<String, Object?> stats(CharRtAnswer answer) {
    int? ms(DateTime? a, DateTime? b) => a == null || b == null ? null : b.difference(a).inMilliseconds;
    final end = _lastPiece;
    final audio = _length(_bytes).inMilliseconds;
    final came = ms(firstSound, end);
    final s = [..._between]..sort();
    int? pct(double p) => s.isEmpty ? null : s[((s.length - 1) * p).round()];
    return {
      'token': token,
      'result': answer['ok'] == true ? 'ok' : '${answer['error']}',
      'play': sound == null ? 'page' : 'native',
      'rate': rate,
      'ms_head': ms(asked, head),
      'ms_first': ms(asked, firstSound),
      'ms_held': _held.inMilliseconds,
      'audio_ms': audio,
      'came_ms': came,
      'came_per_played': came == null || audio == 0 ? null : double.parse((came / audio).toStringAsFixed(2)),
      'pieces_in': _pieces,
      'pieces_out': _sent,
      'gap_p50': pct(.5),
      'gap_p95': pct(.95),
      'gap_max': s.isEmpty ? null : s.last,
      'dry': dryHere,
      'dry_there': ?dryThere,
    };
  }

  static int _even(int n) => n & ~1;
}

/// [s] on one line, without [key] in it (A2), as rapp speak's `scrub`.
String speakScrub(String s, String key) {
  final t = key.isEmpty ? s : s.replaceAll(key, '…');
  return t.replaceAll(RegExp(r'[\r\n]'), ' ').replaceAll(RegExp(r'[\x00-\x1f\x7f]'), '').trim();
}

/// What a refusal of the gateway, or of the speech service behind it (tts spec §11), comes to: rapp speak's `refusal`.
CharRtAnswer speakRefusal(int status, List<int> body, String key, ChatL10n w) {
  Object? j;
  try {
    j = jsonDecode(utf8.decode(body, allowMalformed: true));
  } catch (_) {}
  final err = j is Map && j['error'] is Map ? j['error'] as Map : const {};
  final code = err['code'] is String ? err['code'] as String : '';
  final said = err['message'] is String ? speakScrub(err['message'] as String, key) : '';
  if (code == 'invalid_api_key' || (status == 401 && code.isEmpty)) return charRtFailed('gateway_auth', w.rtSpeakAuth);
  if (code == 'model_not_found') return charRtFailed('no_tts', w.rtSpeakNoTts);
  if (code.startsWith('E-')) {
    final c = speakScrub(code, key);
    return charRtFailed(c, said.isNotEmpty ? said : w.rtSpeakServiceFailed(c));
  }
  if (code.isNotEmpty) {
    final c = speakScrub(code, key);
    return charRtFailed(c, w.rtSpeakGatewaySays(said.isNotEmpty ? said : c));
  }
  return charRtFailed('gateway_error', w.rtSpeakStatus(status));
}
