// The character table's `rt` bridge (rt-ios-parity §2): what the page asks rApp to do, by
// `window.webkit.messageHandlers.rt.postMessage({op, …})`. The native side (gui/ios/Runner/CharTable.swift, [CharTableRt]
// there) checks the arguments and hands them here over `rapp/char-table` as `rt {id, op, args}`; what [CharTableBridge.call]
// answers is the page's reply, a [CharRtRefused] its rejection. Each op takes the way rApp already has on a phone or tablet
// (wired in char_table_page.dart, `charTablePageOf`):
//   hello  {}                         {v: 1, ops}: the ops below this rApp has (no browser: no view; no recogniser: no voice)
//   log    {device, limit ≤ 50}       `chat log` by the hub, as a Host's chat page reads it ([HubChatSource.logAnswer])
//   say    {device | null, text, queue, trace?, spoken?, all?}
//                                     `chat say` to the Host's own device by the hub, which takes it as the owner's (the chat
//                                     page's way); null: whoever takes up what is said to everyone, as the phone's group line
//                                     finds them (`lead`). A Host that waits on the owner refuses it there (`blocked`): words
//                                     never go into what it asks. `all: true` with null (say-all): to every seated Host
//                                     (`seated`), each to its own device with `all`, as `rapp chat say --all --json` answers:
//                                     {ok, result, all: true, to: [each one's answer]}
//   stop   {device}                   `chat stop` to the Host's own device, as the chat page's 停
//   view   {target, device?}          a web address in the built-in browser; a path of the Host's terminal on [device], got
//                                     and shown as the phone's file list does
//          {addr}                     a file a Host handed over, by its `rapp://device/session/path` (rt-docs, `chat ls`'s
//                                     `docs`): got from that session and shown the same way; that tells its device the owner
//                                     opened it
//   voice  {action: start|stop|cancel} hold to talk's recogniser, as `rapp voice` borrows it ([CharTableVoice]); partials and
//                                     errors are pushed to the page as rt.voice({partial}) / rt.voice({error, message})
//   tv     {action: now}              `rapp tv now --fetch --json`, where it plays on this phone (tv.dart, [CharTableTv])
//          {action: show, name}       `rapp tv show <name> --owner --json`: the center service's `tv` document, by the hub's
//          {action: meeting, ifSeq?}  `rapp tv meeting [--if-seq N] --owner --json`   code of `rapp tv`; only with a center
//   speak  {action: start, device, text, token}  `rapp speak <device> --json -- <text>`, by this phone's own gateway
//          {action: stop, token?}     (speak.dart, [CharTableSpeak]); the sound is pushed as rt.speak({token, …})
//          {…, play: native}          where `hello` lists `speakPlay: [native]` (iOS): the app plays it, the page gets no PCM
//   onboard {action: show, device}     `rapp host onboard show <device> --json`, by a computer's service (onboard.dart,
//          {action: start, device, note, only?}  [CharTableOnboard]); `… start [--note] [--only voice]`, `… again <face|voice>
//          {action: again, device, which, words}  [--words]`, `rapp host face pick <device> <n> [--voice]`: the owner's,
//          {action: pick, device, which, n}       the phone being theirs; only with a center service (it is kept there)
//          {action: files, device}    `{faces: [{n, url}], voices: [{n, url}]}`: the candidates, from the center service,
//                                     at addresses under the page's own
// Replies are `rapp chat … --json`'s: the service's answer as it came; one that did not go through is
// `{ok: false, error, message}` with the answer's other fields, [message] in the app's words.
import 'dart:async';

import '../chat/chat_model.dart';
import '../chat/chat_source.dart' show ChatException;
import '../chat/chat_words.dart';
import '../embed/voice_input.dart';
import '../embed/voice_serve.dart';
import '../hub_client.dart' show HubException;
import '../l10n/chat/chat_l10n.dart';
import '../l10n/embed/embed_words.dart';
import '../l10n/language.dart';
import '../l10n/phone/phone_now.dart';
import 'onboard.dart';
import 'speak.dart';
import 'tv.dart';

/// The most turns `log` reads at once.
const charRtLimitMax = 50;

/// Every op the bridge may have, as `hello` lists them.
const charRtOps = ['log', 'say', 'stop', 'view', 'voice', 'tv', 'speak', 'onboard'];

/// The most characters of the owner's words for an onboarding (`--note`, `--words`: `rapp_patrol::onboard::NOTE_MAX`).
const charRtNoteMax = 500;

typedef CharRtAnswer = Map<String, Object?>;

/// Arguments the page should not have sent: the page's call rejects with [why].
class CharRtRefused implements Exception {
  CharRtRefused(this.why);
  final String why;

  @override
  String toString() => 'CharRtRefused($why)';
}

/// A device id as the hub has them.
final _deviceId = RegExp(r'^[A-Za-z0-9._:-]{1,64}$');

/// A line's number as the service keeps it (`chat::trace_of`): letters, digits and `-`, at most 32.
final _trace = RegExp(r'^[A-Za-z0-9-]{1,32}$');

/// A line the page says, for `speak`: letters, digits and `-`.
final _token = RegExp(r'^[A-Za-z0-9-]{1,64}$');

/// What [v] is as an argument of `tv` and `speak`; each throws [CharRtRefused] with the argument's name.
String charRtChannel(Object? v) {
  if (v is String && v.isNotEmpty && v.runes.length <= 20 && !v.contains(RegExp(r'[\x00-\x1f\x7f]'))) return v;
  throw CharRtRefused('name');
}

int? charRtSeq(Object? v) {
  if (v == null) return null;
  if (v is int && v >= 0) return v;
  if (v is double && v >= 0 && v == v.truncateToDouble() && v < 9007199254740992) return v.toInt();
  throw CharRtRefused('ifSeq');
}

String charRtToken(Object? v) {
  if (v is String && _token.hasMatch(v)) return v;
  throw CharRtRefused('token');
}

/// The words of a line to say (R3.2): 1 to 2000 characters once the blanks around them go.
String charRtSpoken(Object? v) {
  final t = v is String ? v.trim() : '';
  if (t.isEmpty || t.runes.length > speakMaxChars) throw CharRtRefused('text');
  return t;
}

/// The owner's words for an onboarding, as [name]: none, or at most [charRtNoteMax] characters.
String? charRtNote(Object? v, String name) {
  if (v == null) return null;
  if (v is String && v.runes.length <= charRtNoteMax) return v;
  throw CharRtRefused(name);
}

/// Which half of an onboarding: `face` or `voice`.
String charRtHalf(Object? v) => v == 'face' || v == 'voice' ? v as String : throw CharRtRefused('which');

/// Which candidate to pick: 1 to 9, a whole JavaScript number.
int charRtPickN(Object? v) {
  final n = switch (v) {
    final int i => i,
    final double d when d == d.truncateToDouble() && d.abs() < 100 => d.toInt(),
    _ => 0,
  };
  if (n < 1 || n > 9) throw CharRtRefused('n');
  return n;
}

/// The device, session and path of `rapp://device/session/path` (the service's `res_addr`); null for anything else.
({String device, String term, String path})? charRtAddrOf(Object? v) {
  if (v is! String || v.length > 4096 || !v.startsWith('rapp://')) return null;
  final parts = v.substring('rapp://'.length).split('/');
  if (parts.length < 3 || parts.skip(2).every((p) => p.isEmpty)) return null;
  String? decoded(String s) {
    try {
      return Uri.decodeComponent(s);
    } on ArgumentError {
      return null;
    }
  }

  final device = decoded(parts[0]), term = decoded(parts[1]);
  final segments = parts.skip(2).map(decoded).toList();
  if (device == null || !_deviceId.hasMatch(device) || term == null || term.isEmpty || segments.contains(null)) return null;
  final path = '/${segments.join('/')}';
  if (path.contains(RegExp(r'[\x00-\x1f\x7f]'))) return null;
  return (device: device, term: term, path: path);
}

/// A web address or a path: what `view` opens. Null for anything else (another scheme, a share, a blank).
enum CharRtTarget { url, path }

CharRtTarget? charRtTargetOf(String s) {
  if (s.isEmpty || s.length > 4096 || s.trim() != s || s.contains(RegExp(r'[\x00-\x1f\x7f]'))) return null;
  if (s.startsWith('http://') || s.startsWith('https://')) {
    final uri = Uri.tryParse(s);
    return uri != null && uri.host.isNotEmpty && !s.contains(' ') ? CharRtTarget.url : null;
  }
  // A path as the Host wrote it, of its device (rt-doc-open): absolute, from home, a drive of Windows (with the `\\?\` that
  // following links puts before it, too), or relative to where the Host works. Not a share (`//x`, `\\x`), nothing that
  // reads as a flag, nothing with a scheme.
  final drive = RegExp(r'^(\\\\\?\\)?[A-Za-z]:[\\/]');
  if (drive.hasMatch(s)) return CharRtTarget.path;
  if (RegExp(r'^[A-Za-z][A-Za-z0-9+.-]*:').hasMatch(s) || s.startsWith('//') || s.startsWith(r'\\') || s.startsWith('-')) return null;
  return CharRtTarget.path;
}

/// Whether [s], a path, is relative: it means something only on the device of the Host that wrote it.
bool charRtRelative(String s) => !(s.startsWith('/') || s.startsWith('~/') || s.startsWith('~\\') || RegExp(r'^(\\\\\?\\)?[A-Za-z]:[\\/]').hasMatch(s));

CharRtAnswer charRtFailed(String error, String message, [Map<String, dynamic> more = const {}]) =>
    {...more, 'ok': false, 'error': error, 'message': message};

String _device(Object? v) {
  if (v is String && _deviceId.hasMatch(v)) return v;
  throw CharRtRefused('device');
}

class CharTableBridge {
  CharTableBridge({
    required this.log,
    required this.say,
    required this.lead,
    required this.seated,
    required this.stop,
    this.view,
    this.voice,
    this.tv,
    this.speak,
    this.onboard,
    String Function(String device)? deviceName,
    ChatL10n Function()? words,
  })  : _name = deviceName ?? ((d) => d),
        _words = words ?? (() => lookupChatL10n(currentLanguage.locale));

  /// [device]'s latest [limit] turns: the answer as it came; throws as [HubChatSource.log] does.
  final Future<Map<String, dynamic>> Function(String device, int limit) log;

  /// Says [text] to [device]'s Host as the owner: the answer as it came (`ok: false` too); throws [HubException].
  /// [spoken] (spoken-say): the owner listens with the speaker on; that device's service asks the Host for a short spoken
  /// answer first, with the same line as `rapp chat say --spoken`. An older device leaves it be (no `spoken` in the answer).
  /// [all] (say-all): it is one of a line said to everyone; that device's service tells the Host so, with the same line as
  /// `rapp chat say --all`. An older device leaves it be (no `all` in the answer).
  final Future<Map<String, dynamic>> Function(String device, String text,
      {required bool queue, String? trace, required bool spoken, required bool all}) say;

  /// The devices of every seated Host, nearest first, online or not (say-all).
  final Future<List<String>> Function() seated;

  /// The device of whoever takes up what is said to everyone, online; null: nobody does.
  final Future<String?> Function() lead;

  /// Stops [device]'s Host: the answer as it came; throws [HubException].
  final Future<Map<String, dynamic>> Function(String device) stop;

  /// Opens [target] ([charRtTargetOf]), a path on [device]'s Host's terminal; with [addr] ([charRtAddrOf]) the file of that
  /// address, [target] its path. Null: nothing can be opened here.
  final Future<CharRtAnswer> Function(String target, String? device, {String? addr})? view;

  /// The recogniser; null: there is none (or 「内置语音输入」 is off).
  final CharTableVoice? voice;

  /// The TV; listed only while there is a center service ([CharTableTv.usable]).
  final CharTableTv? tv;

  /// The Hosts' voices; listed only while a gateway is set up here ([CharTableSpeak.usable]).
  final CharTableSpeak? speak;

  /// Host onboarding; listed only while there is a center service ([CharTableOnboard.usable]).
  final CharTableOnboard? onboard;

  final String Function(String device) _name;
  final ChatL10n Function() _words;

  /// What `hello` lists.
  List<String> get ops => [
        'log',
        'say',
        'stop',
        if (view != null) 'view',
        if (voice != null) 'voice',
        if (tv?.usable ?? false) 'tv',
        if (speak?.usable ?? false) 'speak',
        if (onboard?.usable ?? false) 'onboard',
      ];

  /// The page's [op] with [args]: its reply. Throws [CharRtRefused] for an op not here or arguments that are wrong.
  Future<Object?> call(String op, Map<Object?, Object?> args) async {
    switch (op) {
      case 'hello':
        // `play: native` is there where the app can play a line itself (iOS: [CharTableSpeak.sound]).
        return {'v': 1, 'ops': ops, if ((speak?.usable ?? false) && speak?.sound != null) 'speakPlay': ['native']};
      case 'log':
        final device = _device(args['device']);
        final n = args['limit'];
        final limit = n is num ? n.toInt().clamp(1, charRtLimitMax) : charRtLimitMax;
        return _asked(device, () => log(device, limit));
      case 'say':
        return _say(args);
      case 'stop':
        final device = _device(args['device']);
        return _asked(device, () => stop(device), why: (code) => code == 'asking' ? _words().chatWhyBlocked : null);
      case 'view' when args['addr'] != null:
        final a = charRtAddrOf(args['addr']);
        if (a == null) throw CharRtRefused('addr');
        final v = view;
        if (v == null) return charRtFailed('unsupported', phoneWordsNow.viewLinkLeadsOut);
        return v(a.path, a.device, addr: args['addr'] as String);
      case 'view':
        final target = args['target'];
        if (target is! String || charRtTargetOf(target) == null) throw CharRtRefused('target');
        final d = args['device'];
        final device = d == null ? null : _device(d);
        // From where the Host works: without its device, no file at all.
        if (device == null && charRtTargetOf(target) == CharRtTarget.path && charRtRelative(target)) throw CharRtRefused('device');
        final v = view;
        if (v == null) return charRtFailed('unsupported', phoneWordsNow.viewLinkLeadsOut);
        return v(target, device);
      case 'voice':
        final v = voice;
        if (v == null) throw CharRtRefused('voice');
        return switch (args['action']) {
          'start' => v.start(),
          'stop' => v.stop(),
          'cancel' => v.cancel(),
          _ => throw CharRtRefused('action'),
        };
      case 'tv':
        final t = tv;
        if (t == null) throw CharRtRefused('tv');
        return switch (args['action']) {
          'now' => t.now(),
          'show' => t.show(charRtChannel(args['name'])),
          'meeting' => t.meeting(charRtSeq(args['ifSeq'])),
          _ => throw CharRtRefused('action'),
        };
      case 'speak':
        final sp = speak;
        if (sp == null) throw CharRtRefused('speak');
        switch (args['action']) {
          case 'start':
            final device = _device(args['device']);
            return sp.start(device, charRtSpoken(args['text']), charRtToken(args['token']), native: args['play'] == 'native');
          case 'stop':
            final t = args['token'];
            return sp.stop(t == null ? null : charRtToken(t));
        }
        throw CharRtRefused('action');
      case 'onboard':
        final o = onboard;
        if (o == null) throw CharRtRefused('onboard');
        final action = args['action'];
        if (!const ['show', 'start', 'again', 'pick', 'files'].contains(action)) throw CharRtRefused('action');
        final device = _device(args['device']);
        switch (action) {
          case 'show':
            return o.show(device);
          case 'start':
            final note = charRtNote(args['note'], 'note');
            // As the round-table window: one half by itself is only ever the voice.
            final only = args['only'];
            if (only != null && only != 'voice') throw CharRtRefused('only');
            return o.start(device, note, only as String?);
          case 'again':
            return o.again(device, charRtHalf(args['which']), charRtNote(args['words'], 'words'));
          case 'pick':
            return o.pick(device, charRtHalf(args['which']), charRtPickN(args['n']));
        }
        return o.files(device);
    }
    throw CharRtRefused('op');
  }

  Future<CharRtAnswer> _say(Map<Object?, Object?> args) async {
    final text = args['text'];
    if (text is! String || text.trim().isEmpty) throw CharRtRefused('text');
    final d = args['device'];
    final device = d == null ? null : _device(d);
    final queue = args['queue'] == true;
    final t = args['trace'];
    final trace = t is String && _trace.hasMatch(t) ? t : null;
    final spoken = args['spoken'] == true;
    final all = args['all'] == true;
    if (all && device == null) return _sayAll(text, queue: queue, trace: trace, spoken: spoken);
    final w = _words();
    final String? to;
    try {
      to = device ?? await lead();
    } catch (e) {
      return _thrown(e, device ?? '');
    }
    if (to == null) return charRtFailed('no lead', w.everyoneNoLead);
    return _sayOne(to, text, queue: queue, trace: trace, spoken: spoken, all: all);
  }

  /// say-all (峻哥（owner）12-31: what is said to everyone reaches everyone, as in a group chat): to every seated Host at once,
  /// each to its own device as a line to one goes, with `all`; one that did not go stops none of the others. Ok when any
  /// went; each one's answer in `to`, in the order they sit, its device in it.
  Future<CharRtAnswer> _sayAll(String text, {required bool queue, String? trace, required bool spoken}) async {
    final w = _words();
    final List<String> seats;
    try {
      seats = await seated();
    } catch (e) {
      return _thrown(e, '');
    }
    if (seats.isEmpty) return charRtFailed('no seats', w.everyoneNoLead, {'all': true});
    final to = await Future.wait(seats.map((d) async =>
        <String, Object?>{'device': d, ...await _sayOne(d, text, queue: queue, trace: trace, spoken: spoken, all: true)}));
    if (to.any((m) => m['ok'] == true)) return {'ok': true, 'result': 'sent', 'all': true, 'to': to};
    return charRtFailed('not sent', '${to.first['message']}', {'result': 'failed', 'all': true, 'to': to});
  }

  /// [text] to [to]'s Host: the answer as it came, or why it did not go.
  Future<CharRtAnswer> _sayOne(String to, String text,
      {required bool queue, String? trace, required bool spoken, required bool all}) async {
    final w = _words();
    final Map<String, dynamic> m;
    try {
      m = await say(to, text, queue: queue, trace: trace, spoken: spoken, all: all);
    } catch (e) {
      return _thrown(e, to);
    }
    if (m['ok'] == true) return {...m};
    final s = ChatSend.fromJson(text, m, queue: queue);
    final code = s.reason ?? 'unknown';
    final message = switch (code) {
      'blocked' => w.rtAnswerFirst,
      'unsure' => w.chatUnsure,
      _ => chatSendWord(w, s, device: _name(to)),
    };
    return charRtFailed(code, message, m);
  }

  /// [ask]'s answer as it came; one that did not go through, or a throw, with its [message] ([why] first, then the chat's).
  Future<CharRtAnswer> _asked(String device, Future<Map<String, dynamic>> Function() ask,
      {String? Function(String code)? why}) async {
    final Map<String, dynamic> m;
    try {
      m = await ask();
    } catch (e) {
      return _thrown(e, device, why: why);
    }
    if (m['ok'] != false) return {...m, 'ok': true};
    final code = '${m['error'] ?? 'unknown'}';
    return charRtFailed(code, why?.call(code) ?? chatWhyWord(_words(), code, device: _name(device)), m);
  }

  CharRtAnswer _thrown(Object e, String device, {String? Function(String code)? why}) {
    final code = switch (e) {
      ChatException(:final code) => code,
      HubException(:final message) => message,
      TimeoutException() => 'no reply',
      _ => '$e',
    };
    return charRtFailed(code, why?.call(code) ?? chatWhyWord(_words(), code, device: _name(device)));
  }
}

/// `voice` (rt-ios-parity §2): hold to talk's recogniser for the page, as `rapp voice` borrows it on a computer
/// ([VoiceServe], its engine, permissions and hotwords), in front: leaving rApp stops it as leaving the button does.
/// start: `{ok}` once it listens; stop: `{ok, final}`; cancel: `{ok}`. What it hears on the way and what goes wrong are
/// [push]ed (`{partial}`, `{error, message}`). The final words go out by the page's own `say` (each line numbered there).
class CharTableVoice {
  CharTableVoice(this.recogniser, {void Function(String line)? log})
      : _serve = VoiceServe(voice: recogniser, log: log, background: false);

  /// The recogniser now; null while 「内置语音输入」 is off.
  final VoiceInput? Function() recogniser;
  final VoiceServe _serve;

  /// To the page: `rt.voice(v)`.
  void Function(Map<String, Object?> v)? push;

  int _n = 0;
  String? _id;
  Completer<CharRtAnswer>? _starting, _stopping;

  /// A recording is going on.
  bool get live => _id != null;

  String _message(String code) {
    final w = embedNow;
    return switch (code) {
      'denied' => recogniser()?.deniedText ?? w.voiceInputMicDenied,
      'asked' => w.voiceInputMicAsked,
      _ => recogniser()?.unavailableText ?? w.voiceInputMicUnavailable,
    };
  }

  Future<CharRtAnswer> start() {
    if (_id != null) return Future.value(charRtFailed('busy', _message('busy')));
    final id = 'rt-${++_n}';
    _id = id;
    final c = _starting = Completer();
    _serve.op({'op': 'start', 'id': id}, _heard);
    return c.future;
  }

  Future<CharRtAnswer> stop() {
    final id = _id;
    if (id == null) return Future.value({'ok': true, 'final': ''});
    final c = _stopping ??= Completer();
    _serve.op({'op': 'stop', 'id': id}, _heard);
    return c.future;
  }

  Future<CharRtAnswer> cancel() async {
    final id = _id;
    if (id == null) return {'ok': true};
    _serve.op({'op': 'cancel', 'id': id}, _heard);
    _end();
    _starting?.complete(charRtFailed('cancelled', ''));
    _stopping?.complete({'ok': true, 'final': ''});
    _starting = _stopping = null;
    return {'ok': true};
  }

  void _end() => _id = null;

  void _heard(Map<String, Object?> ev) {
    if (ev['id'] != _id) return;
    switch (ev['ev']) {
      case 'started':
        _starting?.complete({'ok': true});
        _starting = null;
      case 'partial':
        if (ev['text'] case final String text) push?.call({'partial': text});
      case 'final':
        _end();
        final text = ev['text'] is String ? ev['text'] as String : '';
        // Stopped while it was starting: it did start, and this is what it heard.
        _starting?.complete({'ok': true});
        _stopping?.complete({'ok': true, 'final': text});
        _starting = _stopping = null;
      case 'error':
        _end();
        final code = ev['error'] is String ? ev['error'] as String : 'failed';
        final failed = charRtFailed(code, _message(code));
        if (_starting != null || _stopping != null) {
          _starting?.complete(failed);
          _stopping?.complete(failed);
          _starting = _stopping = null;
        } else {
          push?.call({'error': code, 'message': failed['message']});
        }
    }
  }

  /// The page went: a recording of it does not go on.
  void dispose() {
    push = null;
    unawaited(cancel());
  }
}
