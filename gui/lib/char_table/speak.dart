// Host 出声 on a phone or tablet: the `speak` op of the round table's `rt` bridge (rt-ios-tv-speak; rt-ios-parity §2
// row 18, rapp-speak spec §3, §10). A phone has no `rapp speak`; this does what it does, in the app:
//   - The gateway is the one this phone's settings name (`local/llm.json`, [LlmEndpoint]) and no other (A4): no proxy,
//     no redirect followed, an https address not used (§10.6, as the command).
//   - `POST <gateway>/v1/audio/speech`, `Authorization: Bearer <key>`, `{"model":"tts-lite","input":<words>,"voice":<the
//     Host's device id>,"response_format":"wav","stream":true}` (R3.3).
//   - The WAV's head gives the rate; its PCM goes to the page as it comes: `rt.speak({token, sampleRate})` once, then
//     `{token, pcm}` (base64, 16-bit little-endian mono as it came, an even number of bytes, 20–100 ms each), and always
//     `{token, end: true}` last, stopped or failed too. The start's answer comes when the line is done: `{ok: true}`, or
//     `{ok: false, error, message}` with rapp speak's codes (R3.10), `stopped` when it was stopped.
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
  final Duration first, stall, total;

  /// How long a stop that came before its start is remembered.
  final Duration keepStopped;
  final ChatL10n Function() _words;
  final DateTime Function() _clock;

  /// To the page: `rt.speak(v)`.
  void Function(Map<String, Object?> v)? push;

  /// Before each line: makes the sound play (on iOS the audio session; the native side does it).
  Future<void> Function()? ready;

  final _on = <String, _Line>{};
  final _stopped = <String, DateTime>{};

  /// A gateway is set up here, of the kind this speaks to: `hello` lists `speak`.
  bool get usable {
    final e = endpoint();
    return e.configured && e.base!.startsWith('http://');
  }

  /// Says [text] in the voice of [device]'s Host, pushed under [token]: `{ok: true}` once it is said.
  Future<CharRtAnswer> start(String device, String text, String token) {
    if (_on.containsKey(token)) throw CharRtRefused('token');
    _forget();
    if (_stopped.remove(token) != null) {
      push?.call({'token': token, 'end': true});
      return Future.value(charRtFailed('stopped', _words().rtSpeakStopped));
    }
    final line = _on[token] = _Line(token);
    unawaited(_run(line, device, text));
    return line.done.future;
  }

  /// Stops the line of [token] (one not started yet, when it is); every line without one.
  CharRtAnswer stop(String? token) {
    if (token == null) {
      for (final l in [..._on.values]) {
        _finish(l, _stoppedAnswer());
      }
      return {'ok': true};
    }
    final l = _on[token];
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
  bool get speaking => _on.isNotEmpty;

  CharRtAnswer _stoppedAnswer() => charRtFailed('stopped', _words().rtSpeakStopped);

  void _forget() {
    final now = _clock();
    _stopped.removeWhere((_, at) => now.difference(at) > keepStopped);
  }

  void _finish(_Line l, CharRtAnswer answer) {
    if (l.ended) return;
    l.ended = true;
    l.wait?.cancel();
    l.all?.cancel();
    l.client?.close(force: true);
    if (identical(_on[l.token], l)) _on.remove(l.token);
    if (answer['ok'] == true) l.flush(push);
    push?.call({'token': l.token, 'end': true});
    l.done.complete(answer);
  }

  Future<void> _run(_Line line, String device, String text) async {
    final w = _words();
    final e = endpoint();
    final base = e.base;
    if (base == null || e.key.isEmpty) return _finish(line, charRtFailed('no_gateway', w.rtSpeakNoGateway));
    if (!base.startsWith('http://')) return _finish(line, charRtFailed('no_gateway', w.rtSpeakHttps));
    final uri = Uri.parse('$base/v1/audio/speech');
    final addr = uri.host.contains(':') ? '[${uri.host}]:${uri.port}' : '${uri.host}:${uri.port}';
    line.arm(first, () => _finish(line, charRtFailed('timeout', w.rtSpeakNoSound(first.inSeconds))));
    line.all = Timer(total, () => _finish(line, charRtFailed('timeout', w.rtSpeakTooLong(total.inSeconds))));
    try {
      await ready?.call();
    } catch (_) {
      // The page plays what it can.
    }
    if (line.ended) return;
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
          {'model': speakModel, 'input': text, 'voice': device, 'response_format': 'wav', 'stream': true})));
      final res = await req.close();
      answered = true;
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
  _Line(this.token);
  final String token;
  final done = Completer<CharRtAnswer>();
  HttpClient? client;
  Timer? wait, all;
  bool ended = false, toldRate = false;
  int rate = 24000;
  final _pending = BytesBuilder();

  void arm(Duration d, void Function() then) {
    wait?.cancel();
    wait = Timer(d, then);
  }

  /// [pcm] to the page in pieces of 20–100 ms, each an even number of bytes; what is short of 20 ms waits for more.
  void out(Uint8List pcm, void Function(Map<String, Object?>)? push) {
    _pending.add(pcm);
    final least = _even(rate * 2 ~/ 50), most = _even(rate * 2 ~/ 10);
    while (_pending.length >= least) {
      final b = _pending.takeBytes();
      final n = _even(b.length < most ? b.length : most);
      push?.call({'token': token, 'pcm': base64Encode(Uint8List.sublistView(b, 0, n))});
      _pending.add(Uint8List.sublistView(b, n));
    }
  }

  /// What waited, at the end (an odd last byte is no sample).
  void flush(void Function(Map<String, Object?>)? push) {
    final b = _pending.takeBytes();
    final n = _even(b.length);
    if (n > 0) push?.call({'token': token, 'pcm': base64Encode(Uint8List.sublistView(b, 0, n))});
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
