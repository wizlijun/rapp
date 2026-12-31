// Host 入职定制 on a phone or tablet: the `onboard` op of the round table's `rt` bridge (rt-ios-onboard; rt-ios-parity §2
// row 19; rApp's onboard spec 2026-12-31 §4, §7). A phone has no `rapp` command and no service, so:
//   - show, start, again and pick are run by a computer's service, the same code as the round-table window's `rapp host
//     onboard show|start|again` and `rapp host face pick`: the hub's `chat` request (acts `onboard_show`, `onboard_start`,
//     `onboard_again`, `onboard_pick`), which that service takes from a paired device as the owner's, as it takes `say`. The
//     Host's own computer is asked when it is online, else another online one (show reads the center service; start and
//     again wait there for the Host to be back). Another one is asked only when the first did nothing: it does not know the
//     act, or has no center service. What writes is never asked twice (`Op::once`).
//   - files are read from the center service by this app's link, as its outfits are (center.dart): the Host's card in
//     `host-face`, the pictures `c1`… of `host-face-<card>` and, with a round of voices on the card, the recordings `v1`…
//     of `host-voice-<card>`, in pieces `hfb-<first 16 of the sha256>-<k>` (the service's host/face.rs). Each is checked by
//     its size and sum, kept in the round table's cache as `onboard/<device>/<name>-<first 12 of the sha256>.<ext>` and given
//     by its address under the page's own ([charTableBase]): the page shows the pictures and fetches the recordings.
// Answers are `rapp … --json`'s: a success without `ok`, a refusal `{ok: false, error, message}`, [message] in the app's
// words.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart' show sha256;

import '../chat/chat_words.dart' show chatWhyWord;
import '../hub_client.dart' show HubClient, HubException;
import '../l10n/chat/chat_l10n.dart';
import '../l10n/language.dart';
import 'bridge.dart' show CharRtAnswer, charRtFailed;
import 'center.dart' show RtCenter;
import 'char_table_pane.dart' show charTableIosBase;

/// A computer's service, by the hub, for [CharTableOnboard].
abstract class OnboardAsk {
  /// The devices online now, in the hub's order.
  List<String> online();

  /// [act] of [via]'s service with [args]: its answer as it came (`ok: false` too). Throws [HubException] when it is not
  /// asked or does not answer.
  Future<Map<String, dynamic>> ask(String via, String act, Map<String, Object?> args);
}

class HubOnboardAsk implements OnboardAsk {
  HubOnboardAsk(this.hub, {required this.devices});
  final HubClient hub;

  /// The devices online now ([charTableOnline]).
  final List<String> Function() devices;

  @override
  List<String> online() => devices();

  @override
  Future<Map<String, dynamic>> ask(String via, String act, Map<String, Object?> args) => hub.chat(via, act, args);
}

/// The most one candidate may be: a recording is at most 1 MB, a card's pictures together 3 MB (the service's).
const onboardFileMax = 4 << 20;

/// The most pieces of one candidate (the service cuts them in 180 KB, host/face.rs `CHUNK`).
const _partsMax = 32;

/// A device as it goes in a path of the cache: no dot, no colon.
final _pathDevice = RegExp(r'^[A-Za-z0-9_-]{1,64}$');
final _cardId = RegExp(r'^[A-Za-z0-9_-]{1,64}$');
final _sha = RegExp(r'^[0-9a-f]{64}$');

/// The kind of file each candidate's type is saved as; another is not a candidate.
const _faceExt = {'image/png': 'png', 'image/jpeg': 'jpg', 'image/webp': 'webp'};
const _voiceExt = {'audio/wav': 'wav', 'audio/x-wav': 'wav', 'audio/wave': 'wav'};

/// Refusals where the computer asked did nothing: another one may be asked.
const _nothingDone = {'unknown cmd', 'unknown op', 'old version', 'no_center', 'no id', 'offline', 'not connected', 'unreachable', 'no link'};

class CharTableOnboard {
  CharTableOnboard({
    required this.ask,
    required this.center,
    required this.cache,
    this.base = charTableIosBase,
    String Function(String device)? deviceName,
    ChatL10n Function()? words,
    this.readWait = const Duration(seconds: 20),
    this.writeWait = const Duration(seconds: 130),
  })  : _name = deviceName ?? ((d) => d),
        _words = words ?? (() => lookupChatL10n(currentLanguage.locale));

  final OnboardAsk ask;

  /// The center service this app is linked to now; null: none, and no onboarding here (it is kept there).
  final RtCenter? Function() center;

  /// `Application Support/rapp/char-table` (the shell serves its `onboard/`).
  final Directory cache;

  /// The page's own address ([charTableBase]).
  final String base;

  /// How long `show` waits (the page asks every 2 seconds while the reception is open), and what writes.
  final Duration readWait, writeWait;

  final String Function(String device) _name;
  final ChatL10n Function() _words;

  final _fetching = <String, Future<CharRtAnswer>>{};

  /// Listed in `hello` only while there is a center service.
  bool get usable => center() != null;

  Future<CharRtAnswer> show(String device) => _run('onboard_show', device, {'device': device}, write: false);

  /// [note]: the owner's words (none when blank); [only]: `voice`, or none for both halves.
  Future<CharRtAnswer> start(String device, String? note, String? only) => _run('onboard_start', device,
      {'device': device, if (note != null && note.trim().isNotEmpty) 'note': note.trim(), 'only': ?only});

  Future<CharRtAnswer> again(String device, String which, String? words) => _run('onboard_again', device,
      {'device': device, 'which': which, if (words != null && words.trim().isNotEmpty) 'words': words.trim()});

  Future<CharRtAnswer> pick(String device, String which, int n) =>
      _run('onboard_pick', device, {'device': device, 'n': n, if (which == 'voice') 'voice': true});

  /// [act] by the Host's own computer when it is online, else by the first other one online that does it.
  Future<CharRtAnswer> _run(String act, String device, Map<String, Object?> args, {bool write = true}) async {
    final w = _words();
    final online = ask.online();
    final order = [if (online.contains(device)) device, ...online.where((d) => d != device)];
    if (order.isEmpty) return charRtFailed('offline', w.rtOnboardNoComputer);
    late CharRtAnswer last;
    for (final via in order) {
      final Map<String, dynamic> m;
      try {
        m = await ask.ask(via, act, args).timeout(write ? writeWait : readWait);
      } on HubException catch (e) {
        last = charRtFailed(e.message, chatWhyWord(w, e.message, device: _name(via)));
        if (!write || _nothingDone.contains(e.message)) continue;
        return last;
      } on TimeoutException {
        last = charRtFailed('no reply', chatWhyWord(w, 'no reply', device: _name(via)));
        if (!write) continue;
        return last;
      }
      final answer = {...m}..removeWhere((k, _) => k == 'act' || k == 'event' || k == 'from');
      if (m['ok'] == true) return answer..remove('ok');
      final code = '${m['error'] ?? 'unknown'}';
      last = charRtFailed(code, _message(code, m, via), answer);
      if (_nothingDone.contains(code)) continue;
      return last;
    }
    return last;
  }

  String _message(String code, Map<String, dynamic> m, String via) {
    final w = _words();
    final said = m['message'];
    return switch (code) {
      'no_center' => w.rtOnboardNoCenter,
      'center_down' => w.rtOnboardCenterDown,
      'no_task' => w.rtOnboardNoTask,
      'not_wanted' => w.rtOnboardNotWanted,
      'face_picked' => w.rtOnboardFacePicked,
      'voice_picked' => w.rtOnboardVoicePicked,
      'no card' => w.rtOnboardNoCard,
      'unknown cmd' || 'unknown op' || 'old version' => chatWhyWord(w, code, device: _name(via)),
      // The service's own words (a usage refusal says what was wrong), else the code.
      _ when said is String && said.trim().isNotEmpty => said,
      _ => w.rtOnboardFailed(code),
    };
  }

  /// `{faces: [{n, url}], voices: [{n, url}]}`: the candidates [device]'s Host has now, by number; none: empty. One being
  /// got for [device] is that one.
  Future<CharRtAnswer> files(String device) {
    final c = center();
    if (c == null || !_pathDevice.hasMatch(device)) return Future.value({'faces': <Object?>[], 'voices': <Object?>[]});
    return _fetching[device] ??= _files(c, device).whenComplete(() {
      _fetching.remove(device);
    });
  }

  Future<CharRtAnswer> _files(RtCenter c, String device) async {
    final dir = Directory('${cache.path}/onboard/$device');
    final faces = <(int, String)>[], voices = <(int, String)>[];
    try {
      final card = onboardCardOf(await c.doc('host-face'), device);
      final id = card?['id'];
      if (card != null && id is String && _cardId.hasMatch(id)) {
        final kept = <String>{};
        Future<void> list(String doc, String kind, Map<String, String> exts, List<(int, String)> into) async {
          for (final e in onboardCandidates(await c.doc(doc), kind, exts)) {
            final name = '${e.name}-${e.sha256.substring(0, 12)}.${e.ext}';
            if (!await _have(dir, name, e) && !await _get(c, dir, name, e)) continue;
            kept.add(name);
            into.add((e.n, '${base}onboard/$device/$name'));
          }
        }

        await list('host-face-$id', 'c', _faceExt, faces);
        if (card['voice_round'] is Map) await list('host-voice-$id', 'v', _voiceExt, voices);
        _prune(dir, kept);
      } else {
        _prune(dir, const {});
      }
    } catch (_) {
      return charRtFailed('center_down', _words().rtOnboardCenterDown);
    }
    List<Map<String, Object?>> out(List<(int, String)> l) =>
        [for (final (n, url) in l..sort((a, b) => a.$1.compareTo(b.$1))) {'n': n, 'url': url}];
    return {'faces': out(faces), 'voices': out(voices)};
  }

  /// Whether [name] is in [dir] already, whole.
  Future<bool> _have(Directory dir, String name, OnboardFile e) async {
    final f = File('${dir.path}/$name');
    try {
      if (await f.length() != e.size) return false;
      return sha256.convert(await f.readAsBytes()).toString() == e.sha256;
    } on FileSystemException {
      return false;
    }
  }

  /// [e] got from its pieces in [c] and checked, into [dir] as [name], whole or not at all.
  Future<bool> _get(RtCenter c, Directory dir, String name, OnboardFile e) async {
    final out = BytesBuilder(copy: false);
    for (var k = 0; k < e.parts; k++) {
      final d = await c.doc('hfb-${e.sha256.substring(0, 16)}-$k');
      final data = d is Map ? d['data'] : null;
      if (data is! String) return false;
      final Uint8List piece;
      try {
        piece = base64Decode(data);
      } on FormatException {
        return false;
      }
      out.add(piece);
      if (out.length > e.size) return false;
    }
    final bytes = out.takeBytes();
    if (bytes.length != e.size || sha256.convert(bytes).toString() != e.sha256) return false;
    await dir.create(recursive: true);
    final tmp = File('${dir.path}/.$name.tmp');
    await tmp.writeAsBytes(bytes, flush: true);
    await tmp.rename('${dir.path}/$name');
    return true;
  }

  /// Only what [device]'s Host has as candidates now stays.
  void _prune(Directory dir, Set<String> kept) {
    try {
      for (final f in dir.listSync()) {
        if (f is File && !kept.contains(f.uri.pathSegments.last)) f.deleteSync();
      }
    } on FileSystemException {
      // Not there yet, or gone meanwhile.
    }
  }
}

/// The card of [device]'s Host in the center service's `host-face` [doc]: the first by its id that is not retired (the
/// service's `face::card_of`); null: none.
Map<Object?, Object?>? onboardCardOf(Object? doc, String device) {
  final cards = doc is Map ? doc['cards'] : null;
  if (cards is! Map) return null;
  for (final id in cards.keys.whereType<String>().toList()..sort()) {
    final card = cards[id];
    if (card is Map && card['device'] == device && card['status'] != 'retired') return card;
  }
  return null;
}

/// A candidate as a card's list of files has it.
class OnboardFile {
  const OnboardFile({required this.name, required this.n, required this.sha256, required this.size, required this.parts, required this.ext});
  final String name, sha256, ext;
  final int n, size, parts;
}

/// The candidates `<kind><n>` of a list of files [doc] (`host-face-<card>`, `host-voice-<card>`), of a type in [exts]; one not
/// as it must be is left out.
List<OnboardFile> onboardCandidates(Object? doc, String kind, Map<String, String> exts) {
  final files = doc is Map ? doc['files'] : null;
  if (files is! Map) return const [];
  final out = <OnboardFile>[];
  for (final MapEntry(:key, :value) in files.entries) {
    final m = key is String ? RegExp('^$kind([1-9])\$').firstMatch(key) : null;
    if (m == null || value is! Map) continue;
    final ext = exts[value['mime']];
    final sha = value['sha256'], size = value['size'], parts = value['parts'];
    if (ext == null || sha is! String || !_sha.hasMatch(sha)) continue;
    if (size is! int || size <= 0 || size > onboardFileMax || parts is! int || parts < 1 || parts > _partsMax) continue;
    out.add(OnboardFile(name: key as String, n: int.parse(m.group(1)!), sha256: sha, size: size, parts: parts, ext: ext));
  }
  return out;
}
