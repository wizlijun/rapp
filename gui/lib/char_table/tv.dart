// 圆桌的电视 on a phone or tablet: the `tv` op of the round table's `rt` bridge (rt-ios-tv-speak; rt-ios-parity §2 row 17,
// rapp-tv spec §5, §7.2). A phone has no `rapp` command and no service: the app reads and writes the center service's `tv`
// document itself (`/prefs/v1/tv`, as it does `/prefs/v1/context` for 项目经理), and the hub says what the document has on
// and how a switch changes it, by the code `rapp tv` runs (rust/hub/src/tv.rs, `rapp_net::tv`). Where a source plays is
// this phone's own, and always an address the page's web view opens (never a file path):
//   - an https address: as it is;
//   - a port another device shared (`rapp share`): that share as the hub maps it on this phone,
//     `http(s)://127.0.0.1:<local><path>`; not mapped here: `not shared`, or `offline` when that device is;
//   - a file a Host handed over: got from its device by the hub, its preview first, else the original up to 300 MB (as
//     `rapp tv now --fetch`), put next to the page's pictures and played from `rapp-chars://table/tv/<name>`. Not got
//     within [CharTableTv.fetchWait]: `fetching`, and the getting goes on for the next ask.
// What plays is told to the web view ([CharTableTv.allow]): only its origin gets through the page's offline rule. An
// address may carry a token: it is in no log, and in no answer but `now`'s `play.url` (A4). The phone's switches are
// the owner's (`by.owner`), as its `say` is; a phone keeps no audit record.
import 'dart:async';
import 'dart:convert' show utf8;
import 'dart:io';
import 'dart:math';

import 'package:crypto/crypto.dart' show sha256;

import '../hub_client.dart' show HubClient, HubFiles;
import '../l10n/chat/chat_l10n.dart';
import '../l10n/language.dart';
import '../state/state_link.dart';
import '../term/files_api.dart' show FileError, FileTooBig, GotPreview;
import 'bridge.dart' show CharRtAnswer, charRtAddrOf, charRtFailed;
import 'char_table_pane.dart' show charTableIosBase;

/// The center service's `tv` document, as the app reads and writes it.
abstract class TvCenter {
  /// Its `at` and its data; (0, null) when there is none yet. Throws when it cannot be read.
  Future<(int, Object?)> read();

  /// Writes [data] over the copy at [base]: null when written, the copy there now (`at`, data) when [base] was old.
  /// Throws for anything else.
  Future<(int, Object?)?> write(int at, int base, Object? data);
}

/// The center service through a [StateLink]: `/prefs/v1/tv`, the document `rapp tv` reads and writes (`center_doc`).
class LinkTvCenter implements TvCenter {
  const LinkTvCenter(this.link);
  final StateLink link;

  static const path = '/prefs/v1/tv';

  static (int, Object?)? _doc(Object? body) =>
      body is Map && body['at'] is int ? (body['at'] as int, body['data']) : null;

  @override
  Future<(int, Object?)> read() async {
    final (status, body) = await link.call('GET', path);
    // A document not there yet is a 200 with `at` 0 and no data; a 404 is a center service older than documents.
    if (status == 200) return _doc(body) ?? (throw const StateLinkError(200));
    throw StateLinkError(status);
  }

  @override
  Future<(int, Object?)?> write(int at, int base, Object? data) async {
    final (status, body) = await link.call('PUT', path, body: {'at': at, 'base': base, 'data': data});
    if (status == 204 || status == 200) return null;
    // Without the copy there now this is an error: writing over it blind would lose a switch made meanwhile.
    if (status == 409) return _doc(body) ?? (throw const StateLinkError(409));
    throw StateLinkError(status);
  }
}

/// The shared code (`rapp_net::tv`, through the hub).
abstract class TvLogic {
  /// `{answer, src}`: `rapp tv now --json`'s answer without where it plays, and the source on now (null: the meeting).
  Future<Map<String, dynamic>> now(Object? data, Map<String, String> names);

  /// `{data, changed, seq?, tv}` or `{refused}`: [data] with [action] (`show` [name], `meeting` [ifSeq]) done.
  Future<Map<String, dynamic>> change(Object? data,
      {required String action, String? name, int? ifSeq, String? device, required Map<String, String> names});
}

class HubTvLogic implements TvLogic {
  const HubTvLogic(this.hub);
  final HubClient hub;

  @override
  Future<Map<String, dynamic>> now(Object? data, Map<String, String> names) => hub.tvNow(data, names);

  @override
  Future<Map<String, dynamic>> change(Object? data,
          {required String action, String? name, int? ifSeq, String? device, required Map<String, String> names}) =>
      hub.tvChange(data, action: action, name: name, ifSeq: ifSeq, device: device, names: names);
}

/// A file that could not be got here: [why] as `now` says it (`offline`, `gone`, `too big`).
class TvGetFailed implements Exception {
  const TvGetFailed(this.why);
  final String why;

  @override
  String toString() => 'TvGetFailed($why)';
}

/// The largest original got when there is no preview (rapp-tv R7.5).
const tvOriginalMax = 300 << 20;

/// Where things are on this phone, for [CharTableTv].
abstract class TvHere {
  /// The port on this phone that reaches [port] of [device] (a share the hub maps here); null: none.
  int? portOf(String device, int port);

  /// Whether [device] is online now.
  bool online(String device);

  /// The file at [addr] of [device] ([size] bytes, 0: not known) got here, its preview first: its path. Throws
  /// [TvGetFailed].
  Future<String> fetch(String device, String addr, int size);

  /// [path] where the page can load it, for [addr]: its address.
  Future<String> serve(String path, String addr);
}

/// Why getting a file failed, as `now` says it (as `tv_now`'s `got_why`).
String tvGotWhy(String e) => switch (e) {
      'offline' || 'unsure' || 'no reply' => 'offline',
      _ when e.startsWith('relay unreachable') => 'offline',
      _ => 'gone',
    };

/// [HubFiles] and the hub's share maps: what [CharTableTv] needs on a phone or tablet. Files are served from
/// [cache]`/tv/` (the page's `rapp-chars://table/tv/<name>`), the one on now only.
class HubTvHere implements TvHere {
  HubTvHere(this.hub, {required this.cache, required this.isOnline, this.base = charTableIosBase});
  final HubClient hub;

  /// The page's own address ([charTableBase]): a file served is under its `tv/`.
  final String base;

  /// `Application Support/rapp/char-table`, which the shell's scheme handler serves from.
  final Directory cache;
  final bool Function(String device) isOnline;

  @override
  int? portOf(String device, int port) =>
      hub.portMaps.where((m) => m.id == device && m.port == port).firstOrNull?.local;

  @override
  bool online(String device) => isOnline(device);

  @override
  Future<String> fetch(String device, String addr, int size) async {
    final files = HubFiles(hub);
    try {
      final GotPreview? p = await files.preview(device, addr).done;
      if (p != null) return p.path;
    } on FileError catch (e) {
      // No preview to be had: the original, as rapp tv does; anything else is why.
      if (e.why != 'no preview') throw TvGetFailed(tvGotWhy(e.why));
    }
    if (size > tvOriginalMax) throw const TvGetFailed('too big');
    try {
      return (await files.get(device, addr).done).path;
    } on FileTooBig {
      throw const TvGetFailed('too big');
    } on FileError catch (e) {
      throw TvGetFailed(tvGotWhy(e.why));
    }
  }

  @override
  Future<String> serve(String path, String addr) => tvServe(cache, path, addr, base: base);
}

/// The kinds of file the page's TV plays from `rapp-chars://table/tv/` (the shell serves only these).
const tvServedKinds = {'png', 'jpg', 'jpeg', 'webp', 'gif', 'heic', 'bmp', 'mp4', 'mov', 'm4v'};

/// Puts [path] (the file of [addr]) in [cache]`/tv/` as `<sha256 of addr>.<ext>`, and takes away any other there: the page
/// plays only what is on. Its address for the page, under [base] (the page's own, [charTableBase]). Throws [TvGetFailed]
/// (`unsupported`: a kind it does not play).
Future<String> tvServe(Directory cache, String path, String addr, {String base = charTableIosBase}) async {
  final dot = path.lastIndexOf('.');
  final ext = dot < 0 ? '' : path.substring(dot + 1).toLowerCase();
  if (!tvServedKinds.contains(ext)) throw const TvGetFailed('unsupported');
  final name = '${sha256.convert(utf8.encode(addr)).toString().substring(0, 32)}.$ext';
  final dir = Directory('${cache.path}/tv');
  try {
    await dir.create(recursive: true);
    final to = File('${dir.path}/$name');
    final from = File(path);
    if (!await to.exists() || await to.length() != await from.length()) {
      final part = File('${to.path}.part');
      await from.copy(part.path);
      await part.rename(to.path);
    }
    await for (final e in dir.list()) {
      if (e is File && e.path != to.path) await e.delete().catchError((_) => e);
    }
  } on FileSystemException {
    throw const TvGetFailed('gone');
  }
  return '${base}tv/$name';
}

/// `tv` (rt-ios-parity §2): `now`, `show`, `meeting`, answered as `rapp tv … --owner --json`.
class CharTableTv {
  CharTableTv({
    required this.center,
    required this.logic,
    required this.here,
    required this.names,
    this.own,
    ChatL10n Function()? words,
    DateTime Function()? clock,
    this.wait = const Duration(seconds: 10),
    this.fetchWait = const Duration(seconds: 60),
  })  : _words = words ?? (() => lookupChatL10n(currentLanguage.locale)),
        _clock = clock ?? DateTime.now;

  /// The center service now; null: none is used here.
  final TvCenter? Function() center;

  /// Null while the hub is not running.
  final TvLogic? Function() logic;
  final TvHere here;

  /// The Hosts' names by device, for `by`.
  final Map<String, String> Function() names;

  /// This phone's device id, for `by`; null when not known.
  final String? Function()? own;
  final ChatL10n Function() _words;
  final DateTime Function() _clock;

  /// The longest a read, a write or the hub is waited for.
  final Duration wait;

  /// How long `now` waits for a file before it says `fetching` (R7.5); the getting goes on.
  final Duration fetchWait;

  /// The web view lets [origin] through (`scheme://host:port` of what plays; null: nothing from outside the app).
  Future<void> Function(String? origin)? allow;

  /// There is a center service and a hub: `hello` lists `tv`.
  bool get usable => center() != null && logic() != null;

  /// The document read last: `now` uses it while the center service does not answer, as `tv_now` does.
  Object? _last;

  /// The gettings of files, by address: the one on now only.
  final _gets = <String, Future<String>>{};
  String? _told;
  bool _toldOnce = false;

  static Map<String, Object?> meetingAnswer(Object? seq) => {
        'ok': true, 'seq': seq ?? 0, 'on': false, 'channel': null, 'title': null, 'kind': null, 'by': null, 'at': null,
        'until': null, 'play': null, 'why': null,
      };

  /// What is on and where it plays here (`rapp tv now --fetch --json`). Never fails: without a center service or a hub it
  /// is the meeting (R3.9); while the center service does not answer, what was read last.
  Future<CharRtAnswer> now() async {
    final l = logic();
    if (l == null) {
      await _allow(null);
      return meetingAnswer(0);
    }
    Object? data = _last;
    final c = center();
    if (c != null) {
      try {
        data = _last = (await c.read().timeout(wait)).$2;
      } catch (_) {
        // As it was read last.
      }
    } else {
      data = null;
    }
    final Map<String, dynamic> m;
    try {
      m = await l.now(data, names()).timeout(wait);
    } catch (_) {
      await _allow(null);
      return meetingAnswer(0);
    }
    final a = m['answer'];
    final answer = a is Map ? <String, Object?>{...a.cast<String, Object?>()} : meetingAnswer(0);
    final src = m['src'];
    if (answer['on'] == true && src is Map) {
      final (play, why) = await _play(src.cast<String, Object?>());
      answer['play'] = play;
      answer['why'] = why;
    }
    await _allow(answer['play']);
    return answer;
  }

  /// The web view is told the origin of [play] when it changed.
  Future<void> _allow(Object? play) async {
    final url = play is Map ? play['url'] : null;
    final u = url is String ? Uri.tryParse(url) : null;
    final origin = u != null && (u.scheme == 'http' || u.scheme == 'https') && u.host.isNotEmpty ? u.origin : null;
    if (_toldOnce && origin == _told) return;
    _toldOnce = true;
    _told = origin;
    await allow?.call(origin);
  }

  /// Where [src] plays here: `play`, and `why` when it is none.
  Future<(Map<String, Object?>?, String?)> _play(Map<String, Object?> src) async {
    switch (src['kind']) {
      case 'web':
        final as = src['as'];
        final url = src['url'];
        if (url is String) {
          return url.startsWith('https://') || url.startsWith('http://') ? ({'as': as, 'url': url}, null) : (null, 'unsupported');
        }
        final device = src['device'], port = src['port'];
        if (device is! String || port is! int) return (null, 'unsupported');
        final local = here.portOf(device, port);
        if (local == null) return (null, here.online(device) ? 'not shared' : 'offline');
        final proto = src['proto'] == 'https' ? 'https' : 'http';
        final p = src['path'];
        final path = p is String && p.startsWith('/') ? p : '/${p is String ? p : ''}';
        return ({'as': as, 'url': '$proto://127.0.0.1:$local$path'}, null);
      case final String kind when kind == 'image' || kind == 'video':
        final addr = src['addr'];
        final a = charRtAddrOf(addr);
        if (a == null) return (null, 'unsupported');
        final at = addr as String;
        final size = src['size'] is int ? src['size'] as int : 0;
        _gets.removeWhere((k, _) => k != at);
        final job = _gets[at] ??= here.fetch(a.device, at, size).then((p) => here.serve(p, at));
        // One that failed is begun again at the next ask.
        unawaited(job.then((_) {}, onError: (_) {
          if (identical(_gets[at], job)) _gets.remove(at);
        }));
        try {
          return ({'as': kind, 'url': await job.timeout(fetchWait)}, null);
        } on TimeoutException {
          return (null, 'fetching');
        } on TvGetFailed catch (e) {
          return (null, e.why);
        } catch (_) {
          return (null, 'gone');
        }
      default:
        return (null, 'unsupported');
    }
  }

  /// `rapp tv show <name> --owner --json`: the TV on channel [name].
  Future<CharRtAnswer> show(String name) => _change('show', name: name);

  /// `rapp tv meeting [--if-seq N] --owner --json`: back to the meeting; with [ifSeq] only while that switch is on.
  Future<CharRtAnswer> meeting(int? ifSeq) => _change('meeting', ifSeq: ifSeq);

  /// Read, change, write; when the document changed meanwhile, once more on the new copy.
  Future<CharRtAnswer> _change(String action, {String? name, int? ifSeq}) async {
    final w = _words();
    final c = center(), l = logic();
    if (c == null) return charRtFailed('no_center', w.rtTvNoCenter);
    if (l == null) return charRtFailed('center', w.rtTvUnreachable);
    final me = own?.call();
    try {
      var (base, data) = await c.read().timeout(wait);
      for (var i = 0; i < 2; i++) {
        final m = await l.change(data, action: action, name: name, ifSeq: ifSeq, device: me, names: names()).timeout(wait);
        if (m['refused'] case final String why) {
          return why == 'no channel' ? charRtFailed('no channel', w.rtTvNoChannel(name ?? ''), {'name': name}) : charRtFailed(why, w.rtTvUnreachable);
        }
        final answer = <String, Object?>{
          'ok': true,
          'changed': m['changed'] == true,
          if (m['seq'] != null) 'seq': m['seq'],
          'tv': m['tv'],
          'me': ?me,
        };
        if (m['changed'] != true) {
          _last = data;
          return answer;
        }
        final stale = await c.write(max(_clock().millisecondsSinceEpoch, base + 1), base, m['data']).timeout(wait);
        if (stale == null) {
          _last = m['data'];
          return answer;
        }
        (base, data) = stale;
      }
      return charRtFailed('center', w.rtTvKeepsChanging);
    } catch (_) {
      return charRtFailed('center', w.rtTvUnreachable);
    }
  }

  /// The page went: nothing more is let through for it.
  void dispose() {
    final a = allow;
    allow = null;
    if (_toldOnce && _told != null) unawaited(a?.call(null));
  }
}
