// HTTP + SSE client for the center service (rapp-center) (`services/center/api/http.md`). Plain dart:io, no dependencies.
// Event text is never logged; it can carry what the user typed.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../loopback_http.dart';
import '../quick/quick_prefs.dart';

/// A failed call. [status] is the HTTP status; 0 for a network error, a timeout, bad JSON or a closed link.
class StateLinkError implements Exception {
  const StateLinkError(this.status);
  final int status;

  @override
  String toString() => 'StateLinkError($status)';
}

class StateLink {
  StateLink(this.base, {this.connect = const Duration(seconds: 5), this.idle = const Duration(seconds: 45)});

  final Uri base;

  /// Connect timeout. A plain request (health, state, queue, seen) may take [connect] + [idle] in all (50 s by
  /// default) before it fails with `StateLinkError(0)`.
  final Duration connect;

  /// A watch that hears nothing (not even a ping) for this long ends with `StateLinkError(0)`.
  final Duration idle;

  final _open = <HttpClient>{};
  bool _closed = false;

  HttpClient _client() {
    if (_closed) throw const StateLinkError(0);
    final c = HttpClient()
      ..connectionTimeout = connect
      ..findProxy = findProxyBypassLoopback;
    _open.add(c);
    return c;
  }

  void _release(HttpClient c) {
    _open.remove(c);
    c.close(force: true);
  }

  /// [path] under [base]'s own path, so a manual `https://host/state` reaches `https://host/state/v1/…`.
  Uri _uri(String path, [Map<String, String>? query]) {
    var prefix = base.path;
    while (prefix.endsWith('/')) {
      prefix = prefix.substring(0, prefix.length - 1);
    }
    return base.replace(path: '$prefix$path', queryParameters: query == null || query.isEmpty ? null : query);
  }

  /// True when the last [health] found a service that lists the `prefs` builtin (v1) in `/v1/routes`.
  bool prefs = false;

  /// True when the last [health] found the `devices` builtin (v1) in `/v1/routes`: device names (`api/devices.md`).
  bool devices = false;

  /// `prefs` takes any document name (`"open": true` on its route; sync spec §6). False: only the quick-area docs.
  bool prefsOpen = false;

  /// The projects' document is called `projects` there (`"projects": true` on the `prefs` route; projects spec §4).
  /// False: a service from before, which only shares it with older apps as `workspace`.
  bool prefsProjects = false;

  /// The `inputs`, `pins` and `rules` builtins (v1) are there (sync spec §7.0).
  bool inputs = false, pins = false, rules = false;

  /// The `pos` builtin (v1) is there: the location log (pos report spec §10).
  bool pos = false;

  /// The `gather` builtin (v1) is there: the records a project's canvas draws (canvas spec §5).
  bool gather = false;

  /// The `who` builtin (v1) is there: the directory of what each Host takes on (who-directory spec §6).
  bool who = false;

  /// Bytes each builtin keeps, from the last [health] (`size`); empty from a service that does not say.
  Map<String, int> size = const {};

  /// True only for a 200 from a center service. Never throws. Also refreshes [prefs] and [devices].
  Future<bool> health() async {
    prefs = false;
    devices = false;
    prefsOpen = prefsProjects = inputs = pins = rules = pos = gather = who = false;
    size = const {};
    try {
      final j = await _getJson(_uri('/v1/health'));
      if (j['name'] != 'rapp-state') return false;
      final sz = j['size'];
      if (sz is Map) size = {for (final e in sz.entries) if (e.key is String && e.value is int) e.key as String: e.value as int};
      if (j['routes'] == true) {
        try {
          final r = await _getJson(_uri('/v1/routes'));
          final list = r['routes'];
          bool has(String n) => list is List && list.any((e) => e is Map && e['name'] == n && e['v'] == 1);
          prefs = has('prefs');
          devices = has('devices');
          bool says(String k) => prefs && list is List && list.any((e) => e is Map && e['name'] == 'prefs' && e[k] == true);
          prefsOpen = says('open');
          prefsProjects = says('projects');
          inputs = has('inputs');
          pins = has('pins');
          rules = has('rules');
          pos = has('pos');
          gather = has('gather');
          who = has('who');
        } catch (_) {
          prefs = false;
          devices = false;
          prefsOpen = prefsProjects = inputs = pins = rules = pos = gather = who = false;
        }
      }
      return true;
    } catch (_) {
      return false;
    }
  }

  /// `GET /devices/v1/all`: `{"devices":{"<id>":{"name","at"}}}`.
  Future<Map<String, Object?>> devicesAll() => _getJson(_uri('/devices/v1/all'));

  /// `PUT /devices/v1/name/<id>`; 204 is success, any other status throws `StateLinkError(status)` (404: an older center).
  Future<void> putDeviceName(String id, {required String name, required int at}) => _send(
    'PUT',
    _uri('/devices/v1/name/${Uri.encodeComponent(id)}'),
    jsonEncode({'name': name, 'at': at}),
    'application/json',
  );

  /// `GET /prefs/v1/all`: the store id, the four documents and the per-device usage.
  Future<Map<String, Object?>> prefsAll() => _getJson(_uri('/prefs/v1/all'));

  /// Puts document [name] (`base` = the `at` we believe the service has). 204 returns null; 409 returns the stored
  /// document; anything else throws `StateLinkError(status)`.
  Future<QuickDoc?> putPref(String name, {required int at, required int base, required Object? data}) async {
    final (status, text) = await _sendRaw(
      'PUT',
      _uri('/prefs/v1/${Uri.encodeComponent(name)}'),
      jsonEncode({'at': at, 'base': base, 'data': data}),
      'application/json',
    );
    if (status == 204) return null;
    if (status == 409) {
      try {
        final j = jsonDecode(text);
        if (j is Map && j['at'] is int) return QuickDoc(j['at'] as int, j['data']);
      } catch (_) {}
      throw const StateLinkError(0);
    }
    throw StateLinkError(status);
  }

  /// Any call to the service: [path] from the root (`/pins/v1/all`), [body] sent as JSON when given. Returns the
  /// status and the reply as JSON (null when empty or not JSON). Throws [StateLinkError] (0) only when the call itself
  /// fails; every status comes back.
  Future<(int, Object?)> call(String method, String path, {Map<String, String>? query, Object? body}) async {
    final (status, text) = await _sendRaw(method, _uri(path, query), body == null ? '' : jsonEncode(body), 'application/json');
    Object? j;
    if (text.isNotEmpty) {
      try {
        j = jsonDecode(text);
      } catch (_) {}
    }
    return (status, j);
  }

  /// Replaces this [device]'s usage whole.
  Future<void> putUsage(String device, {required int at, required Object? data}) => _send(
    'PUT',
    _uri('/prefs/v1/usage/${Uri.encodeComponent(device)}'),
    jsonEncode({'at': at, 'data': data}),
    'application/json',
  );

  Future<Map<String, Object?>> state() => _getJson(_uri('/v1/state'));

  Future<Map<String, Object?>> queue({String? before, int limit = 50}) =>
      _getJson(_uri('/v1/queue', {'before': ?before, 'limit': '$limit'}));

  /// Marks a session row (`fp` + `session`) or a queue row (`eid`) as seen. Throws [StateLinkError] unless 2xx.
  Future<void> seen({String? fp, String? session, String? eid, bool handled = false}) async {
    final body = jsonEncode({
      ...eid != null ? {'eid': eid} : {'fp': fp, 'session': session},
      if (handled) 'handled': true,
    });
    final c = _client();
    try {
      final res = await _run(() async {
        final req = await c.putUrl(_uri('/v1/seen'));
        req.headers.contentType = ContentType.json;
        req.write(body);
        final res = await req.close();
        await res.drain<void>();
        return res;
      });
      if (res.statusCode < 200 || res.statusCode > 299) throw StateLinkError(res.statusCode);
    } finally {
      _release(c);
    }
  }

  /// The change feed. Single subscription; the request starts on listen and a cancel aborts it. The first event is
  /// `{"what":"hello"}`. A non-200 reply is an error `StateLinkError(status)`; [idle] of silence is `StateLinkError(0)`;
  /// the service closing the connection ends the stream normally.
  Stream<Map<String, Object?>> watch() {
    late final StreamController<Map<String, Object?>> out;
    HttpClient? client;
    StreamSubscription<String>? sub;
    Timer? timer;
    var finished = false;

    void finish([Object? error]) {
      if (finished) return;
      finished = true;
      timer?.cancel();
      sub?.cancel();
      if (client != null) _release(client!);
      if (error != null) out.addError(error);
      out.close();
    }

    void arm() {
      timer?.cancel();
      timer = Timer(idle, () => finish(const StateLinkError(0)));
    }

    Future<void> start() async {
      try {
        client = _client();
        arm();
        final req = await client!.getUrl(_uri('/v1/watch'));
        req.headers.set(HttpHeaders.acceptHeader, 'text/event-stream');
        final res = await req.close();
        if (finished) return;
        if (res.statusCode != 200) {
          await res.drain<void>().catchError((_) {});
          return finish(StateLinkError(res.statusCode));
        }
        arm();
        final data = StringBuffer();
        sub = res.transform(utf8.decoder).transform(const LineSplitter()).listen((line) {
          arm();
          if (line.isEmpty) {
            if (data.isEmpty) return;
            final text = data.toString();
            data.clear();
            try {
              final j = jsonDecode(text);
              if (j is! Map<String, Object?>) return finish(const StateLinkError(0));
              out.add(j);
            } catch (_) {
              finish(const StateLinkError(0));
            }
          } else if (line.startsWith('data:')) {
            if (data.isNotEmpty) data.write('\n');
            data.write(line.substring(5).trimLeft());
          }
        }, onError: (_) => finish(const StateLinkError(0)), onDone: finish, cancelOnError: true);
      } on StateLinkError catch (e) {
        finish(e);
      } catch (_) {
        finish(const StateLinkError(0));
      }
    }

    out = StreamController<Map<String, Object?>>(
      onListen: start,
      onCancel: () {
        finished = true;
        timer?.cancel();
        sub?.cancel();
        if (client != null) _release(client!);
      },
    );
    return out.stream;
  }

  /// Posts [events] (one JSON object per line). Any 2xx is success; another status throws `StateLinkError(status)`.
  Future<void> postEvents(List<Map<String, Object?>> events) =>
      _send('POST', _uri('/v1/events'), '${events.map(jsonEncode).join('\n')}\n', 'application/x-ndjson');

  /// Puts this app's desk [body] under fingerprint [fp]. A service without the desk route answers 404.
  Future<void> putDesk(String fp, Map<String, Object?> body) =>
      _send('PUT', _uri('/v1/desk/${Uri.encodeComponent(fp)}'), jsonEncode(body), 'application/json');

  Future<void> _send(String method, Uri url, String body, String contentType) async {
    final (status, _) = await _sendRaw(method, url, body, contentType);
    if (status < 200 || status >= 300) throw StateLinkError(status);
  }

  /// Sends a request and returns the status and the reply body, whatever the status. The body always goes out as
  /// UTF-8 and says so: `write` would encode it as Latin-1 (the default for a type without a charset) and throw on
  /// any Chinese, which kept every 常用语 list, device name, window title and event with Chinese off the service.
  Future<(int, String)> _sendRaw(String method, Uri url, String body, String contentType) async {
    final c = _client();
    try {
      return await _run(() async {
        final req = await c.openUrl(method, url);
        final type = ContentType.parse(contentType);
        req.headers.contentType = ContentType(type.primaryType, type.subType, charset: 'utf-8');
        final bytes = utf8.encode(body);
        req.contentLength = bytes.length;
        req.add(bytes);
        final res = await req.close();
        final text = await utf8.decoder.bind(res).join();
        return (res.statusCode, text);
      });
    } finally {
      _release(c);
    }
  }

  /// Aborts every request in flight (they fail with `StateLinkError(0)`, a watch ends). Safe to call twice.
  void close() {
    _closed = true;
    for (final c in _open.toList()) {
      c.close(force: true);
    }
    _open.clear();
  }

  Future<Map<String, Object?>> _getJson(Uri url) async {
    final c = _client();
    try {
      return await _run(() async {
        final req = await c.getUrl(url);
        final res = await req.close();
        final text = await utf8.decoder.bind(res).join();
        if (res.statusCode != 200) throw StateLinkError(res.statusCode);
        final j = jsonDecode(text);
        if (j is! Map<String, Object?>) throw const StateLinkError(0);
        return j;
      });
    } finally {
      _release(c);
    }
  }

  /// Runs [f] with the plain-request timeout; any failure that is not already a [StateLinkError] becomes status 0.
  Future<T> _run<T>(Future<T> Function() f) async {
    try {
      return await f().timeout(connect + idle);
    } on StateLinkError {
      rethrow;
    } catch (_) {
      throw const StateLinkError(0);
    }
  }
}
