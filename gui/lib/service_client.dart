// Local IPC to rapp-service: TCP 127.0.0.1:22029 (macOS: the port in local/ports.json when it moved), token line
// first (spec §3, multi-account design §3.3).
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import 'ai_usage_model.dart';
import 'hub_client.dart' show CleanResult, CleanUndone, TermList, termListFromJson;
import 'l10n/service/service_args.dart';
import 'l10n/service/service_words.dart' show serviceWordNow;
import 'labels.dart';
import 'components_model.dart';
import 'state/service_switch.dart';
import 'load_model.dart';
import 'pages/sec_model.dart';
import 'shares.dart';
import 'term/files_api.dart';
import 'term/link_api.dart';
import 'term/lease.dart' show LeaseApi;
import 'update.dart';
import 'embed/voice_serve.dart';

/// The local IPC's port unless `ports.json` says another ([ipcPortReader]).
const defaultIpcPort = 22029;

/// `term_front` errors: no tab of the terminal app holds it / macOS is asking for automation consent.
const termFrontNotFound = 'not-found';
const termFrontConsent = 'consent';

/// The user refused rApp control of Terminal; only 系统设置 turns it back on.
const termFrontDenied = 'denied';

class ServiceException implements Exception {
  ServiceException(this.said, {this.page, this.code, this.args = const {}});

  /// The service's own words (Chinese); shown when the app has none for [code].
  final String said;

  /// What went wrong as a word that does not change with the language (`code` in the reply), for the app to say in
  /// its language (i18n spec §2.3); null when the service gave none.
  final String? code;

  /// What fills in [code]'s blanks (`args` in the reply).
  final Map<String, Object?> args;

  /// A reply's failure: its `error`, `code`, `args` and `page`.
  factory ServiceException.of(Map<Object?, Object?> r) => ServiceException('${r['error'] ?? 'request failed'}',
      page: r['page']?.toString(), code: codeOf(r), args: argsOf(r['error_code'] is String ? r['error_args'] : r['args']));

  /// A reply's failure code: `error_code` where the reply's `code` says something else (the update commands keep
  /// `code:"failed"` for the CLI), else `code`.
  static String? codeOf(Map<Object?, Object?> r) {
    final c = r['error_code'] ?? r['code'];
    return c is String && c.isNotEmpty ? c : null;
  }

  /// What went wrong in the language the app shows now: [code] said by the app, or [said] for a code it does not
  /// know (an older or newer service).
  String get message => serviceWordNow(code, args) ?? said;

  /// Where to get the installer by hand, when an update command says so (K20).
  final String? page;
  @override
  String toString() => message;
}

/// `set_password` saved the new password but could not clear the logged-in list on disk: not a failure to the
/// person (device-password spec §5.3).
bool passwordSavedAnyway(Object e) => e is ServiceException && e.message.startsWith('password saved');

class ServiceSession {
  const ServiceSession(this.sid, this.peer, this.app, this.path, this.since, {this.name, this.side = false, this.id});
  final Object sid;
  final String peer;
  final String app;
  final String path;
  final Object? since;

  /// The name the peer declared in its hello ("自称", never checked); null when it gave none.
  final String? name;

  /// The peer's device id when the service knows it; null (JSON null or absent) otherwise.
  final String? id;

  /// A file-transfer side connection, not a viewing session.
  final bool side;
}

class ServiceStatus {
  const ServiceStatus({
    this.id,
    this.name = '',
    this.password = '',
    this.screenRecording = false,
    this.accessibility = false,
    this.platform,
    this.desktopError,
    this.resident,
    this.prelogin = false,
    this.sessions = const [],
    this.lanIds = const [],
    this.logDir,
    this.update,
    this.permissionsLostAfterUpdate = false,
    this.autoLock = true,
    this.noLock = false,
    this.noLockHeld = false,
    this.awake,
    this.awakeHeld = false,
    this.awakeBusy = 0,
    this.awakeFailing = false,
    this.relayAddr,
    this.relay = 'off',
    this.relayError,
    this.relayOut,
    this.relayOutError,
    this.hasKey = false,
    this.fp,
    this.capabilities,
    this.port = 22028,
    this.pairedUnreadable = false,
    this.pairedNew = const [],
    this.componentsUnreadable = false,
    this.systemChecks,
  });

  final String? id;
  final String name;
  final String password;
  final bool screenRecording;
  final bool accessibility;
  final String? platform;
  final String? desktopError;
  final String? resident;
  final bool prelogin;
  final List<ServiceSession> sessions;

  /// `id@ip[:port]`, one per local IPv4 (§3): what B types to add this machine.
  final List<String> lanIds;

  /// Where the service writes `service.log` (「打开日志文件夹」).
  final String? logDir;

  /// 版本与升级; null from a service older than online updates.
  final UpdateInfo? update;

  /// Both permissions were granted before the last update and are not now (spec §3.3).
  final bool permissionsLostAfterUpdate;

  /// Lock the screen after the last remote app closes (macOS); on when the service does not say.
  final bool autoLock;

  /// 「不锁屏」 is on, and whether the stay-awake hold is in place.
  final bool noLock;
  final bool noLockHeld;

  /// 有活在跑时不睡 (awake spec §2.3): the switch, null from a service too old to have it; whether the hold is in
  /// place now, how many terminals were at work at the last look, and whether holding failed and has not worked since.
  final bool? awake;
  final bool awakeHeld;
  final int awakeBusy;
  final bool awakeFailing;

  /// `host:port` of the rapp-relay access point; null when none is set.
  final String? relayAddr;

  /// The relay connection: `off`, `connecting`, `connected` or `error`.
  final String relay;
  final String? relayError;

  /// This service's own way out to the relay (port maps, other devices' port lists): `ok`, `error`, or null before
  /// any try or from an older service; [relayOutError] says why it failed.
  final String? relayOut;
  final String? relayOutError;

  /// A valid key is saved (the key itself comes only from [ServiceConnection.showKey]).
  final bool hasKey;

  /// This device's fingerprint.
  final String? fp;
  final Map<String, dynamic>? capabilities;
  /// Actual QUIC listener, distinct from the localhost IPC port.
  final int port;

  /// The logged-in devices' record could not be read: for now any device with the key gets in.
  final bool pairedUnreadable;

  /// The devices let in on the device password this past week, oldest first (SF-261213-31 ①): `fp`, `name`, `since`.
  /// For 「需要你」: a device the person did not add means the password got out.
  final List<({String fp, String name, String since})> pairedNew;

  /// `components.json` could not be read: every component runs as its default until it is saved again.
  final bool componentsUnreadable;

  /// macOS system mode: `filevault` (true is bad), `daemon`, `data_readable`, `autorestart`
  /// (true is good). Null until the service has checked, and outside system mode.
  final Map<String, bool>? systemChecks;

  /// The relay can be used: an address and a valid key (an address alone, e.g. with 0.5.5's key, is not).
  bool get relaySet => hasKey && relayAddr != null;

  /// The ID as people should type it: with a relay set the bare ID first, then the `id@ip` forms;
  /// without, just the `id@ip` forms (bare ID if the machine has no address).
  List<String> get shownIds => relaySet ? [?id, ...lanIds] : (lanIds.isEmpty ? [?id] : lanIds);

  factory ServiceStatus.fromJson(Map<String, dynamic> m) {
    final perms = m['permissions'] is Map ? m['permissions'] as Map : const {};
    return ServiceStatus(
      id: m['id']?.toString(),
      name: '${m['name'] ?? ''}',
      password: '${m['password'] ?? ''}',
      screenRecording: perms['screen_recording'] == true,
      accessibility: perms['accessibility'] == true,
      platform: perms['platform'] is String ? perms['platform'] as String : null,
      desktopError: (perms['platform'] == 'linux' || perms['platform'] == 'windows') ? perms['error'] as String? : null,
      resident: m['resident'] is String && (m['resident'] as String).isNotEmpty ? m['resident'] as String : null,
      prelogin: m['prelogin'] == true,
      lanIds: (m['lan_ids'] as List? ?? const []).map((e) => '$e').toList(),
      logDir: m['log_dir']?.toString(),
      update: UpdateInfo.fromJson(m['update']),
      permissionsLostAfterUpdate: m['permissions_lost_after_update'] == true,
      autoLock: m['auto_lock'] != false,
      noLock: m['no_lock'] == true,
      noLockHeld: m['no_lock_held'] == true,
      awake: m['awake'] is bool ? m['awake'] as bool : null,
      awakeHeld: m['awake_held'] == true,
      awakeBusy: m['awake_busy'] is int ? m['awake_busy'] as int : 0,
      awakeFailing: m['awake_failing'] == true,
      relayAddr: (m['relay_addr']?.toString() ?? '').isEmpty ? null : m['relay_addr'].toString(),
      relay: m['relay']?.toString() ?? 'off',
      relayError: (m['relay_error']?.toString() ?? '').isEmpty ? null : m['relay_error'].toString(),
      relayOut: m['relay_out'] is String ? m['relay_out'] as String : null,
      relayOutError: (m['relay_out_error']?.toString() ?? '').isEmpty ? null : m['relay_out_error'].toString(),
      hasKey: m['has_key'] == true,
      fp: m['fp']?.toString(),
      capabilities: m['capabilities'] is Map ? Map<String, dynamic>.from(m['capabilities']) : null,
      port: _serviceUdpPort(m),
      pairedUnreadable: m['paired_unreadable'] == true,
      pairedNew: [
        for (final p in m['paired_new'] is List ? m['paired_new'] as List : const [])
          if (p is Map && p['fp'] is String) (fp: p['fp'] as String, name: '${p['name'] ?? ''}', since: '${p['since'] ?? ''}'),
      ],
      componentsUnreadable: m['components_unreadable'] == true,
      systemChecks: m['system_checks'] is Map
          ? {
              for (final e in (m['system_checks'] as Map).entries)
                if (e.value is bool) '${e.key}': e.value as bool,
            }
          : null,
      sessions: (m['sessions'] as List? ?? const [])
          .whereType<Map>()
          .map((s) => ServiceSession(s['sid'] as Object, '${s['peer'] ?? ''}', '${s['app'] ?? ''}',
              '${s['path'] ?? ''}', s['since'],
              name: s['name'] is String ? s['name'] as String : null, side: s['side'] == true, id: s['id'] is String ? s['id'] as String : null))
          .toList(),
    );
  }
}

int _serviceUdpPort(Map<String, dynamic> m) {
  final port = m['port'];
  if (port is int && port > 0 && port <= 65535) return port;
  // Older services already advertise a custom port in their LAN IDs.
  for (final id in (m['lan_ids'] as List? ?? const [])) {
    final address = '$id'.split('@');
    if (address.length != 2) continue;
    final uri = Uri.tryParse('udp://${address.last}');
    if (uri != null && uri.hasPort && uri.port > 0 && uri.port <= 65535) return uri.port;
  }
  return 22028;
}

/// One authenticated IPC connection. Replies come back in request order;
/// lines carrying `event` go to [events].
class ServiceConnection {
  ServiceConnection._(this._s) {
    _s.done.then((_) {}, onError: (_) {}); // write errors surface via the read side
    _s.cast<List<int>>().transform(utf8.decoder).transform(const LineSplitter()).listen(
          _onLine,
          onError: (_) => _fail(),
          onDone: _fail,
          cancelOnError: true,
        );
  }

  final Socket _s;
  final _waiting = <({Completer<Map<String, dynamic>> c, bool raw})>[];
  final _events = StreamController<Map<String, dynamic>>.broadcast();
  final _done = Completer<void>();
  var _closed = false;

  /// Set by [watch]: every reply line from then on goes here.
  StreamController<Map<String, dynamic>>? _stream;

  Stream<Map<String, dynamic>> get events => _events.stream;

  /// Completes when the service closes the connection.
  Future<void> get done => _done.future;

  /// [owner]: `owner.token`'s, for what only the owner may ask on this connection (the device password, the shared key,
  /// the relay: SF-261213-31 ①); without it the service leaves the password out of `status`.
  static Future<ServiceConnection> connect({
    required String token,
    String? owner,
    String host = '127.0.0.1',
    int port = defaultIpcPort,
    Duration timeout = const Duration(seconds: 2),
  }) async {
    final s = await Socket.connect(host, port, timeout: timeout);
    s.setOption(SocketOption.tcpNoDelay, true);
    final c = ServiceConnection._(s);
    s.write('${jsonEncode({'token': token, 'owner': ?owner})}\n');
    return c;
  }

  Future<Map<String, dynamic>> request(Map<String, dynamic> cmd) => _ask(cmd, raw: false);

  /// Like [request], but an `ok: false` reply is answered too, not thrown (a `stale` one carries the newest item).
  Future<Map<String, dynamic>> requestRaw(Map<String, dynamic> cmd) => _ask(cmd, raw: true);

  Future<Map<String, dynamic>> _ask(Map<String, dynamic> cmd, {required bool raw}) {
    if (_closed) return Future.error(ServiceException('service connection closed'));
    final c = Completer<Map<String, dynamic>>();
    _waiting.add((c: c, raw: raw));
    _s.write('${jsonEncode(cmd)}\n');
    return c.future;
  }

  /// Sends [cmd] and hands every reply line from then on to the stream, which ends with the connection: a stream
  /// command (`watch_load`) takes the connection for itself.
  /// One more line on a [watch]ed connection: `voice_serve` answers on it (rapp-voice spec).
  void send(Map<String, Object?> m) {
    if (_closed) return;
    _s.write('${jsonEncode(m)}\n');
  }

  Stream<Map<String, dynamic>> watch(Map<String, dynamic> cmd) {
    final c = StreamController<Map<String, dynamic>>();
    _stream = c;
    if (_closed) {
      c.close();
    } else {
      _s.write('${jsonEncode(cmd)}\n');
    }
    return c.stream;
  }

  Future<ServiceStatus> status() async => ServiceStatus.fromJson(await request({'cmd': 'status'}));
  Future<void> setPassword(String password) => request({'cmd': 'set_password', 'password': password});

  /// This device's name, the one other devices list it by; the service trims it. Error: `bad name` (empty, over 64
  /// characters, or with control characters).
  Future<void> setName(String name) => request({'cmd': 'set_name', 'name': name});

  /// Empty [relay] / [key] clear them. Errors: `bad key`, `bad address`.
  Future<void> setRelay(String relay, String key) => request({'cmd': 'set_relay', 'relay': relay, 'key': key});

  /// The key text; the only place the service returns it.
  Future<String> showKey() async => '${(await request({'cmd': 'show_key'}))['key'] ?? ''}';
  Future<void> kick(Object sid) => request({'cmd': 'kick', 'sid': sid});

  /// This device's session labels.
  Future<LabelTable> labels() async => LabelTable.fromJson(await request({'cmd': 'labels'}));
  Future<void> setLabel(String app, {required String title, required String note}) =>
      request({'cmd': 'set_label', 'app': app, 'title': title, 'note': note});
  Future<void> resetLabel(String app) => request({'cmd': 'reset_label', 'app': app});
  /// The `changed` events; with [views] `rapp view`'s too (rapp-view spec §6), which the service gives only to the owner:
  /// [owner] is `owner.token`'s.
  Future<void> subscribe({bool views = false, String? owner}) =>
      request({'cmd': 'subscribe', if (views) 'views': true, 'owner': ?owner});

  /// 访问记录, newest first (observability spec §6).
  Future<List<Map<String, dynamic>>> history({int limit = 50}) async {
    final r = await request({'cmd': 'history', 'limit': limit});
    return (r['events'] as List? ?? const []).whereType<Map<String, dynamic>>().toList();
  }

  /// Re-checks A's permissions; with [prompt], macOS is asked for what is missing.
  Future<void> permissions({bool prompt = false}) => request({'cmd': 'permissions', 'prompt': prompt});

  Future<Map<String, Object?>> updateCheck() => request({'cmd': 'update_check'});

  /// On ok the service installs once this connection closes, so the caller quits next.
  Future<Map<String, Object?>> updateApply({bool confirm = false}) =>
      request({'cmd': 'update_apply', 'confirm_signature_change': confirm});
  Future<Map<String, Object?>> updateDismiss(String v) => request({'cmd': 'update_dismiss', 'version': v});
  Future<Map<String, Object?>> updateRollback() => request({'cmd': 'update_rollback'});
  Future<Map<String, Object?>> setUpdate({bool? autoUpdate, bool? checkUpdates}) =>
      request({'cmd': 'set_update', 'auto_update': ?autoUpdate, 'check_updates': ?checkUpdates});
  Future<Map<String, Object?>> setAutoLock(bool on) => request({'cmd': 'set_auto_lock', 'on': on});
  Future<Map<String, Object?>> setNoLock(bool on) => request({'cmd': 'set_no_lock', 'on': on});
  Future<Map<String, Object?>> setAwake(bool on) => request({'cmd': 'set_awake', 'on': on});

  /// 「记录终端历史」; null from a service that does not know it.
  Future<bool?> termHistory() async => switch ((await request({'cmd': 'term'}))['history']) {
        final bool on => on,
        _ => null,
      };
  Future<void> setTermHistory(bool on) => request({'cmd': 'set_term', 'history': on});

  /// How many remote windows other than text terminals this GUI has open (cli-update §5.1).
  Future<Map<String, Object?>> guiWindows(int n) => request({'cmd': 'gui_windows', 'count': n});

  /// Clears rApp's own screen recording and accessibility records; the reply says which took.
  Future<Map<String, Object?>> permissionsReset() => request({'cmd': 'permissions_reset'});

  void _onLine(String line) {
    Map<String, dynamic> m;
    try {
      final v = jsonDecode(line);
      if (v is! Map<String, dynamic>) return;
      m = v;
    } on FormatException {
      return;
    }
    if (m.containsKey('event')) {
      _events.add(m);
      return;
    }
    final stream = _stream;
    if (stream != null) {
      stream.add(m);
      return;
    }
    if (_waiting.isEmpty) return;
    final (:c, :raw) = _waiting.removeAt(0);
    if (m['ok'] == true || raw) {
      c.complete(m);
    } else {
      c.completeError(ServiceException.of(m));
    }
  }

  void _fail() {
    if (_closed) return;
    _closed = true;
    for (final w in _waiting) {
      w.c.completeError(ServiceException('service connection closed'));
    }
    _waiting.clear();
    _events.close();
    _stream?.close();
    _done.complete();
    _s.destroy();
  }

  Future<void> close() async => _fail();
}

/// Keeps a live view of the service: connects (retrying), subscribes,
/// and re-reads status on every `changed` event.
class ServiceMonitor extends ChangeNotifier implements SharesApi, ServiceSwitchApi {
  ServiceMonitor({
    required this.readToken,
    this.readOwner,
    this.port,
    this.readPort,
    this.retry = const Duration(seconds: 2),
    this.rewatchGap = const Duration(seconds: 5),
    this.voiceServe,
  });

  /// `rapp voice` (rapp-voice spec): the app records for other programs on this computer through it, on a connection of its
  /// own with the owner's token. Null: this app does not (the connection window, the phone forms, tests).
  final VoiceServe? voiceServe;
  ServiceConnection? _voice;

  /// Reads `ipc.token`; null when the file is missing.
  final Future<String?> Function() readToken;

  /// Reads `owner.token` ([ownerFileReader]): said on the command connection and on [ownConnection], not on the watches.
  final Future<String?> Function()? readOwner;

  Future<String?> _owner() async {
    try {
      return await readOwner?.call();
    } catch (_) {
      return null;
    }
  }

  /// A fixed IPC port (tests); null: [readPort], then [defaultIpcPort].
  final int? port;

  /// Reads where the service's IPC is ([ipcPortReader]); asked again on every connect.
  final int Function()? readPort;
  final Duration retry;

  int _ipcPort() => port ?? readPort?.call() ?? defaultIpcPort;

  /// The port the current connection was opened on: the watches and remote requests go there too.
  int? _at;

  /// After a `term_watch` ends (text terminals turned off, say), a `changed` event opens it again, at most once per gap.
  final Duration rewatchGap;

  ServiceStatus? status;
  String? error;
  bool get running => status != null;

  /// This device's session labels; null until read, or when the service predates them ([labelsUnsupported]).
  LabelTable? labels;
  var labelsUnsupported = false;

  /// Whether this machine keeps the history of its text terminals (「记录终端历史」); null until read, while disconnected, from an
  /// old service, and when its `term.json` cannot be read.
  bool? termHistory;

  /// This machine's load from the service's `watch_load` (device-load spec §7, the 本机 column); null before the
  /// first line, while disconnected, from an old service, and always on iOS (no service there).
  DeviceLoad? load;

  /// This machine's text terminals from the service's `term_watch` (the 本机 column's 终端 card); null before the
  /// first list, while the watch is down (terminals off, disconnected), from an old service, and always on iOS.
  TermList? localTerms;

  /// This machine's components from the service's `watch_components` (components spec §8): the raw items, the whole
  /// list on every change; null before the first list, while the watch is down, from an old service, and on iOS.
  List<Map<String, dynamic>>? components;

  /// The service answered `watch_components` with `unknown cmd`: it predates components (only 系统资源, always on).
  /// Asked again after a reconnect.
  var componentsOld = false;

  /// This machine's AI 用量 snapshot from the service's `watch_ai_usage` (device-tokens spec §11): null while the
  /// component is off, before the first line, while disconnected, from an old service ([aiUsageOld]), and on iOS.
  AiUsage? aiUsage;

  /// The service answered `watch_ai_usage` with `unknown cmd`: not asked again until the next connection.
  var aiUsageOld = false;
  ServiceConnection? _aiUsage;
  var _aiUsageOpening = false;

  ServiceConnection? _cmd;
  ServiceConnection? _sub;
  ServiceConnection? _remote;
  ServiceConnection? _load;
  ServiceConnection? _terms;
  ServiceConnection? _components;
  var _componentsOpening = false;
  DateTime? _componentsTried;
  Timer? _componentsTimer;
  var _loadOpening = false;

  /// The service answered `watch_load` with `unknown cmd`: not opened again until the next connection.
  var _loadOld = false;

  /// Set when the service answered `term_watch` with `unknown cmd`: not asked again until the next connection.
  var _termsOld = false;
  var _termsOpening = false;
  /// When the terminal watch was last opened; a later one waits until [rewatchGap] after it, on [_termsTimer].
  DateTime? _termsTried;
  Timer? _termsTimer;

  /// Counts [_closeAll]s, so a load watch opened for an earlier connection does not take over.
  var _gen = 0;
  Timer? _timer;
  var _disposed = false;
  var _connecting = false;
  int? _guiWindows;

  /// Shows what `rapp view` asks this window for and gives the answer for `view_done` (rapp-view spec §6); null: this
  /// one shows nothing (the connection manager, and the window before it is up).
  Future<Map<String, Object?>> Function(Map<String, dynamic> ask)? _views;

  /// From now on this window shows what `rapp view` asks for, with [show]: said to the service at once when it is
  /// connected, else on connecting.
  void takeViews(Future<Map<String, Object?>> Function(Map<String, dynamic> ask) show) {
    final first = _views == null;
    _views = show;
    final sub = _sub;
    if (first && sub != null) unawaited(_subscribeViews(sub));
  }

  Future<void> _subscribeViews(ServiceConnection sub) async {
    try {
      await sub.subscribe(views: true, owner: await _owner());
    } catch (_) {
      // Gone: the next connection subscribes for them.
    }
  }

  /// A view the service handed over: shown by [_views], and its answer sent back.
  Future<void> _onView(Map<String, dynamic> e) async {
    final show = _views, id = e['id'];
    if (show == null || id is! int) return;
    Map<String, Object?> answer;
    try {
      answer = await show(e);
    } catch (_) {
      answer = {'ok': false, 'code': 'failed'};
    }
    try {
      await _cmd?.request({...answer, 'cmd': 'view_done', 'id': id});
    } catch (_) {
      // It waits no longer, or the service is gone.
    }
  }

  /// Tells the service how many windows would be lost; it counts per connection, so this is sent
  /// again on every reconnect.
  void setGuiWindows(int n) {
    if (_guiWindows == n) return;
    _guiWindows = n;
    _cmd?.guiWindows(n).catchError((_) => <String, Object?>{});
  }

  void start() => _connect();

  Future<void> _connect() async {
    if (_disposed || _connecting) return;
    _connecting = true;
    try {
      final token = await readToken();
      if (token == null || token.isEmpty) throw ServiceException('no ipc.token');
      final at = _ipcPort();
      final cmd = await ServiceConnection.connect(token: token, owner: await _owner(), port: at);
      final sub = await ServiceConnection.connect(token: token, port: at);
      _at = at;
      _cmd = cmd;
      _sub = sub;
      final views = _views != null;
      await sub.subscribe(views: views, owner: views ? await _owner() : null);
      sub.events.listen((e) {
        if (e['event'] == 'changed') refresh();
        if (e['event'] == 'view') unawaited(_onView(e));
      });
      cmd.done.then((_) => _lost());
      sub.done.then((_) => _lost());
      status = await cmd.status();
      await _readLabels(cmd);
      await _readTermHistory(cmd);
      final w = _guiWindows;
      // An older service does not know the command: that is no reason to stay disconnected.
      if (w != null) await cmd.guiWindows(w).catchError((_) => <String, Object?>{});
      error = null;
      if (_disposed) return _closeAll();
      unawaited(_watchLoad(token));
      unawaited(_watchTerms(token));
      // The AI usage watch opens once the components list says AI 用量 is on (_aiUsageBackOn).
      unawaited(_watchComponents(token));
      unawaited(_watchVoice(token));
      notifyListeners();
    } catch (e) {
      _closeAll();
      status = null;
      error = e is SocketException ? 'service not running' : '$e';
      if (!_disposed) {
        notifyListeners();
        _schedule();
      }
    } finally {
      _connecting = false;
    }
  }

  /// The load stream, on a connection of its own (each line can wait 5 s for a sample). It is opened with the others,
  /// and again when the components list says 系统资源 is on while no load watch is open ([_loadBackOn]): switched off,
  /// the service ends the watch with `component_off` and the 余力 row goes until then. An old service answers
  /// `unknown cmd` once, and is not asked again until it restarts.
  Future<void> _watchLoad(String token) async {
    if (defaultTargetPlatform == TargetPlatform.iOS || _loadOpening) return;
    final gen = _gen;
    _loadOpening = true;
    final ServiceConnection c;
    try {
      c = await ServiceConnection.connect(token: token, port: _at ?? _ipcPort());
    } catch (_) {
      return;
    } finally {
      _loadOpening = false;
    }
    if (_disposed || gen != _gen) {
      c.close();
      return;
    }
    _load = c;
    c.watch({'cmd': 'watch_load'}).listen((m) {
      if (!identical(_load, c)) return;
      if (m['ok'] != true) {
        if ('${m['error']}'.contains('unknown')) _loadOld = true;
        c.close();
        return;
      }
      final was = load;
      load = was == null || m.containsKey('history') ? DeviceLoad.fromJson(m) : was.next(m);
      notifyListeners();
    });
    c.done.then((_) {
      if (!identical(_load, c)) return;
      _load = null;
      if (load == null) return;
      load = null;
      if (!_disposed) notifyListeners();
    });
  }

  /// The terminal list stream, on a connection of its own. It ends with an error line when text terminals are off;
  /// [refresh] opens it again on a later `changed`. An old service's `unknown cmd` is not asked again until reconnect.
  Future<void> _watchTerms(String token) async {
    if (defaultTargetPlatform == TargetPlatform.iOS || _termsOpening) return;
    final gen = _gen;
    _termsOpening = true;
    _termsTried = DateTime.now();
    final ServiceConnection c;
    try {
      c = await ServiceConnection.connect(token: token, port: _at ?? _ipcPort());
    } catch (_) {
      return;
    } finally {
      _termsOpening = false;
    }
    if (_disposed || gen != _gen) {
      c.close();
      return;
    }
    _terms = c;
    c.watch({'cmd': 'term_watch'}).listen((m) {
      if (!identical(_terms, c)) return;
      if (m['ok'] != true) {
        if ('${m['error']}'.contains('unknown cmd')) _termsOld = true;
        c.close();
        return;
      }
      localTerms = termListFromJson(m, 'local');
      notifyListeners();
    });
    c.done.then((_) {
      if (!identical(_terms, c)) return;
      _terms = null;
      if (localTerms == null) return;
      localTerms = null;
      if (!_disposed) notifyListeners();
    });
  }

  /// `voice_serve` (rapp-voice spec), on a connection of its own: `{"ok":true}` first, then the service's `op` lines, which
  /// [voiceServe] answers on it. An old service's `unknown cmd` ends it until the next connection; a recording of a
  /// connection that ends is dropped.
  Future<void> _watchVoice(String token) async {
    final serve = voiceServe;
    if (serve == null) return;
    final gen = _gen;
    final ServiceConnection c;
    try {
      c = await ServiceConnection.connect(token: token, owner: await _owner(), port: _at ?? _ipcPort());
    } catch (_) {
      return;
    }
    if (_disposed || gen != _gen) {
      c.close();
      return;
    }
    _voice = c;
    var first = true;
    c.watch({'cmd': 'voice_serve'}).listen((m) {
      if (first) {
        first = false;
        if (m['ok'] != true) c.close();
        return;
      }
      serve.op(m, c.send);
    });
    c.done.then((_) {
      serve.lost(c.send);
      if (identical(_voice, c)) _voice = null;
    });
  }

  /// The components stream, on a connection of its own: the whole list first, then again at every change. An old
  /// service's `unknown cmd` sets [componentsOld]; a watch that ends otherwise is opened again on a later `changed`.
  Future<void> _watchComponents(String token) async {
    if (defaultTargetPlatform == TargetPlatform.iOS || _componentsOpening) return;
    final gen = _gen;
    _componentsOpening = true;
    _componentsTried = DateTime.now();
    final ServiceConnection c;
    try {
      c = await ServiceConnection.connect(token: token, port: _at ?? _ipcPort());
    } catch (_) {
      return;
    } finally {
      _componentsOpening = false;
    }
    if (_disposed || gen != _gen) {
      c.close();
      return;
    }
    _components = c;
    c.watch({'cmd': 'watch_components'}).listen((m) {
      if (!identical(_components, c)) return;
      if (m['ok'] != true) {
        if ('${m['error']}'.contains('unknown')) componentsOld = true;
        c.close();
        return;
      }
      final list = m['components'];
      components = [for (final x in list is List ? list : const []) if (x is Map) x.cast<String, dynamic>()];
      _loadBackOn();
      _aiUsageBackOn();
      notifyListeners();
    });
    c.done.then((_) {
      if (!identical(_components, c)) return;
      _components = null;
      components = null;
      if (!_disposed) notifyListeners();
    });
  }

  /// 系统资源 is on in the latest list, but no load watch is open (it ended with `component_off`): open it again.
  /// Only a new list calls this, so a service that keeps ending the watch is not asked in a loop.
  void _loadBackOn() {
    final on = components?.any((c) => c['id'] == 'load' && c['on'] == true) ?? false;
    if (!on || _load != null || _loadOpening || _loadOld || _cmd == null) return;
    unawaited(() async {
      final token = await readToken();
      if (token == null || token.isEmpty || _load != null || _cmd == null) return;
      await _watchLoad(token);
    }());
  }

  /// The AI usage stream, on a connection of its own: the snapshot first (once the first pass is done), then one per
  /// change. Switched off, it ends with `component_off` and the card goes; [_aiUsageBackOn] opens it again when the list
  /// says the component is on (it is only opened then). An old service's `unknown cmd` is not asked again until it restarts.
  Future<void> _watchAiUsage(String token) async {
    if (defaultTargetPlatform == TargetPlatform.iOS || _aiUsageOpening || aiUsageOld) return;
    final gen = _gen;
    _aiUsageOpening = true;
    final ServiceConnection c;
    try {
      c = await ServiceConnection.connect(token: token, port: _at ?? _ipcPort());
    } catch (_) {
      return;
    } finally {
      _aiUsageOpening = false;
    }
    if (_disposed || gen != _gen) {
      c.close();
      return;
    }
    _aiUsage = c;
    c.watch({'cmd': 'watch_ai_usage'}).listen((m) {
      if (!identical(_aiUsage, c)) return;
      if (m['ok'] != true) {
        if ('${m['error']}'.contains('unknown')) aiUsageOld = true;
        c.close();
        return;
      }
      aiUsage = AiUsage.fromJson(m);
      notifyListeners();
    });
    c.done.then((_) {
      if (!identical(_aiUsage, c)) return;
      _aiUsage = null;
      if (aiUsage == null) return;
      aiUsage = null;
      if (!_disposed) notifyListeners();
    });
  }

  /// A new components list: AI 用量 on with no watch open → open it; off → its snapshot goes at once.
  void _aiUsageBackOn() {
    final item = components?.where((c) => c['id'] == 'ai_usage').firstOrNull;
    if (item != null && item['on'] != true && aiUsage != null) aiUsage = null;
    if (item?['on'] != true || _aiUsage != null || _aiUsageOpening || aiUsageOld || _cmd == null) return;
    unawaited(() async {
      final token = await readToken();
      if (token == null || token.isEmpty || _aiUsage != null || _cmd == null) return;
      await _watchAiUsage(token);
    }());
  }

  /// This machine's tasks active between [since] and [until] (Unix seconds), newest first.
  Future<List<AiTask>> aiUsageTasks({required int since, int? until}) async =>
      AiTask.listFrom((await _remoteRequest({'cmd': 'ai_usage_tasks', 'since': since, 'until': ?until}))['tasks']);

  /// The Host profile of this machine, or with [device] (an id or a name) of that one, which then also says its
  /// `device_name`. [avatar] is the tag of the picture already held, whose data then does not come again. Refusals
  /// (`component_off`, `old version`, `offline`) are thrown.
  Future<Map<String, dynamic>> hostProfile({String? avatar, String? device}) =>
      _remoteRequest({'cmd': 'host_profile', 'avatar': ?avatar, 'device': ?device});

  /// Host settings (`host_get`, `host_set`, `host_init`): this machine's, or with [device] that one's. A stale `host_set` and a
  /// `host_init` that stopped at a step are answered (`error: stale` with the newest file, or `steps`); other refusals are thrown.
  Future<Map<String, dynamic>> hostGet({String? device}) => _remoteRequest({'cmd': 'host_get', 'device': ?device});
  Future<Map<String, dynamic>> hostSet(Map<String, dynamic> body, {String? device}) => _hostAsk('host_set', body, device);
  Future<Map<String, dynamic>> hostInit(Map<String, dynamic> body, {String? device}) => _hostAsk('host_init', body, device);

  /// The Host's scheduled jobs (`host_cron`, cron spec §7); a stale `put` is answered with the newest list.
  Future<Map<String, dynamic>> hostCron(Map<String, dynamic> body, {String? device}) => _hostAsk('host_cron', body, device);

  /// `host_act` (apply-now spec §6.1): this machine's Host, or with [device] that one's. The device's answer comes
  /// back, `ok` or not; a refusal without `act` (`component_off`, `old version`, `offline`, an older service's
  /// `unknown cmd`) is thrown. On a connection of its own: 重新上岗 can take most of a minute, and the others (⌘T,
  /// the Host's profile, 余力) must not queue behind it.
  Future<Map<String, dynamic>> hostAct(Map<String, dynamic> body, {String? device}) async {
    final c = await ownConnection();
    try {
      final r = await c.requestRaw({...body, 'cmd': 'host_act', 'device': ?device});
      if (r['ok'] != true && r['act'] == null) throw ServiceException.of(r);
      return r;
    } finally {
      c.close();
    }
  }

  /// 资源诊断 (`diag`, SF-261211-01 design §8): this machine, or with [device] (an id or a name) that one. Always
  /// `via: app`, so the service's log says the app asked (`start`, `prompt_set` as well as `apply`). The answer
  /// comes back `ok` or not (`no_tool`, `not_supported`, a plan changed since it was seen, an older service's
  /// `unknown cmd`): the panel says each in its words. `start` and `apply` on a connection of their own: opening a
  /// terminal can take a while, and the rest (⌘T, 余力) must not queue behind it.
  Future<Map<String, dynamic>> diag(Map<String, dynamic> body, {String? device}) async {
    final req = {...body, 'cmd': 'diag', 'via': 'app', 'device': ?device};
    if (body['act'] != 'start' && body['act'] != 'apply') return (await _remoteConnection()).requestRaw(req);
    final c = await ownConnection();
    try {
      return await c.requestRaw(req);
    } finally {
      c.close();
    }
  }

  Future<Map<String, dynamic>> _hostAsk(String cmd, Map<String, dynamic> body, String? device) async {
    final r = await (await _remoteConnection()).requestRaw({...body, 'cmd': cmd, 'device': ?device});
    if (r['ok'] != true && r['error'] != 'stale' && r['steps'] is! List) throw ServiceException.of(r);
    return r;
  }

  /// 安全巡检 (security patrol plan 2026-12-30 「数据约定」): `sec_status`.
  Future<SecStatus> secStatus() async => SecStatus.fromJson(await _remoteRequest({'cmd': 'sec_status'}));

  /// `sec_ls`: the findings of the last [days] (7 by default, at most 90) at [level] (高/中/低) or all, the allow list and
  /// the status. With [device] the service asks that device (the one that sums up).
  Future<SecList> secLs({String? level, int? days, String? device}) async =>
      SecList.fromJson(await _remoteRequest({'cmd': 'sec_ls', 'level': ?level, 'days': ?days, 'device': ?device}));

  /// `sec_show`: one finding in full; null when there is none of that id.
  Future<SecFinding?> secShow(String id) async => SecFinding.fromJson((await _remoteRequest({'cmd': 'sec_show', 'id': id}))['finding']);

  /// `sec_scan`: 现在查一次 — a run now on the device that sums up ([device] asks that one). A device that does not sum
  /// up, or one already running, is an answer too ([SecScan.elsewhere], [SecScan.busy]); a run takes a while, so on a
  /// connection of its own.
  Future<SecScan> secScan({int? since, String? device}) async {
    final c = await ownConnection();
    try {
      final r = await c.requestRaw({'cmd': 'sec_scan', 'since': ?since, 'device': ?device});
      if (r['ok'] != true && r['error'] != 'not_summarizer' && r['error'] != 'busy') throw ServiceException.of(r);
      return SecScan.fromJson(r);
    } finally {
      c.close();
    }
  }

  /// `sec_on` (owner only): this computer sums up from now. [everyH]: hours between asking the others (6 by default);
  /// [daily]: when the daily line is made (`HH:MM`); [take]: take it from the device that holds it. Held by another
  /// without [take]: [SecSwitch.heldBy] says who.
  Future<SecSwitch> secOn({int? everyH, String? daily, bool take = false}) async {
    final r = await (await _remoteConnection())
        .requestRaw({'cmd': 'sec_on', 'every_h': ?everyH, 'daily': ?daily, if (take) 'take': true});
    if (r['ok'] != true && r['error'] != 'held') throw ServiceException.of(r);
    return SecSwitch.fromJson(r);
  }

  /// `sec_off` (owner only): 定时巡检 off here.
  Future<SecStatus> secOff() async {
    final r = await _remoteRequest({'cmd': 'sec_off'});
    return SecStatus.fromJson(r['status'] is Map ? r['status'] : r);
  }

  /// `sec_act` (owner only): a finding's button ([act]: `ok`, `quiet`, `mine`, `seen`; [days] for `ok`), sent on to
  /// [device], the one that sums up (none: this one). The finding as it is then, when the reply has it.
  Future<SecFinding?> secAct({String? device, required String id, required String act, int? days}) async =>
      SecFinding.fromJson((await _remoteRequest({'cmd': 'sec_act', 'device': ?device, 'id': id, 'act': act, 'days': ?days}))['finding']);

  /// `sec_revoke` (owner only): revokes [target] (a whole fingerprint, its first 8 or more, or an ID) on the relay, from
  /// this computer. A refusal is an answer ([SecRevoke.error] and the service's [SecRevoke.msg]); a failed connection
  /// throws.
  Future<SecRevoke> secRevoke(String target) async =>
      SecRevoke.fromJson(await (await _remoteConnection()).requestRaw({'cmd': 'sec_revoke', 'target': target}));

  /// `host_send` (`rapp host send`'s IPC): [text] to this computer's Host, from the app (no terminal of its own). Sent
  /// or queued behind someone typing is taken; anything else (no Host, refused) throws, with the service's code.
  Future<void> hostSend(String text) async {
    final c = await ownConnection();
    try {
      final r = await c.requestRaw({'cmd': 'host_send', 'text': text});
      if (r['ok'] != true) throw ServiceException.of(r);
    } finally {
      c.close();
    }
  }

  /// This machine's last [days] daily rows, newest first.
  Future<AiDaily> aiUsageDaily(int days) async => AiDaily.fromJson(await _remoteRequest({'cmd': 'ai_usage_daily', 'days': days}));

  /// Reads the files again now; the snapshot after it, which also replaces [aiUsage].
  Future<AiUsage> aiUsageRefresh() => _aiSnapshot({'cmd': 'ai_usage_refresh'});

  /// Links ([on]) or unlinks [provider]'s quota (Claude, agy); whether it is linked now.
  Future<bool> aiUsageLink(String provider, bool on) async =>
      (await _remoteRequest({'cmd': 'ai_usage_link', 'provider': provider, 'on': on}))['quota_link'] == true;

  /// Clears the AI usage history; the snapshot after it.
  Future<AiUsage> aiUsageClear() => _aiSnapshot({'cmd': 'ai_usage_clear'});

  Future<AiUsage> _aiSnapshot(Map<String, dynamic> cmd) async {
    final r = await _remoteRequest(cmd);
    final u = AiUsage.fromJson(r);
    if (r['at'] != null) {
      aiUsage = u;
      if (!_disposed) notifyListeners();
    }
    return u;
  }

  /// On a `changed`: the components watch is down (not from an old service) → open it again, at most once per
  /// [rewatchGap] (one that comes sooner waits for the gap's end).
  Future<void> _rewatchComponents() async {
    if (_components != null || componentsOld || _componentsOpening || _cmd == null || _componentsTimer != null) return;
    final tried = _componentsTried;
    final wait = tried == null ? Duration.zero : rewatchGap - DateTime.now().difference(tried);
    if (wait > Duration.zero) {
      _componentsTimer = Timer(wait, () {
        _componentsTimer = null;
        unawaited(_rewatchComponents());
      });
      return;
    }
    final token = await readToken();
    if (token == null || token.isEmpty || _components != null || _cmd == null) return;
    await _watchComponents(token);
  }

  /// Switches this machine's component [id] on or off, or sets its [config] with the [rev] it was read at
  /// (components spec §8.1). A stale [config] comes back with `stale` and the newest item; any other refusal is
  /// thrown with its words.
  Future<ComponentSet> setComponent(String id, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    final c = await _remoteConnection();
    final r = await c.requestRaw({'cmd': 'set_component', 'id': id, 'on': ?on, 'config': ?config, 'rev': ?rev});
    final raw = r['component'];
    final item = ComponentItem.fromJson(raw);
    if (item == null || raw is! Map || (r['ok'] != true && r['error'] != 'stale')) {
      throw ServiceException.of(r);
    }
    final list = components;
    if (list != null) {
      final i = list.indexWhere((x) => x['id'] == item.id);
      if (i >= 0) list[i] = raw.cast<String, dynamic>();
      if (!_disposed) notifyListeners();
    }
    return ComponentSet(item, stale: r['ok'] != true);
  }

  /// On a `changed`: the terminal watch is down (not from an old service) → open it again, at most once per
  /// [rewatchGap]; one that comes sooner waits for the gap's end rather than being dropped (terminals turned off
  /// and straight back on send their last `changed` inside it).
  Future<void> _rewatchTerms() async {
    if (_terms != null || _termsOld || _termsOpening || _cmd == null || _termsTimer != null) return;
    final tried = _termsTried;
    final wait = tried == null ? Duration.zero : rewatchGap - DateTime.now().difference(tried);
    if (wait > Duration.zero) {
      _termsTimer = Timer(wait, () {
        _termsTimer = null;
        unawaited(_rewatchTerms());
      });
      return;
    }
    final token = await readToken();
    if (token == null || token.isEmpty || _terms != null || _cmd == null) return;
    await _watchTerms(token);
  }

  /// Opens a text terminal on this machine in the terminal app [app]; the new terminal's id. [onInstead] is told [app]
  /// when the terminal came up in Terminal, as macOS refuses rApp control of [app].
  Future<String> termOpen({String? shell, required String app, String? from, void Function(String app)? onInstead}) async {
    final r = await _remoteRequest({'cmd': 'term_open', 'app': app, 'shell': ?shell, 'from': ?from});
    if (r['instead_of'] case final String refused) onInstead?.call(refused);
    return '${r['id'] ?? ''}';
  }

  /// Brings this machine's text terminal [term] to the front in its terminal app. Errors: [termFrontNotFound],
  /// [termFrontConsent], `unsupported`.
  Future<void> termFront(String term) async {
    await _remoteRequest({'cmd': 'term_front', 'term': term});
  }

  /// Ends this machine's text terminal [term] (its program too): a new one that came after its 新建 was given up
  /// (SF-261213-33). An older service refuses it.
  Future<void> termClose(String term) async {
    await _remoteRequest({'cmd': 'term_close', 'term': term});
  }

  /// 「清理」 on this machine (term-clean spec §7.2), a person's: with [dry] it only looks and answers what it would
  /// close; without, it closes exactly the live ones [terms] (their ids) and takes exactly [keys] out of the restore
  /// list, those still empty; empty lists close nothing. An older service refuses it with `unknown cmd`.
  Future<CleanResult> termClean({bool dry = false, List<String> terms = const [], List<String> keys = const []}) async =>
      CleanResult.fromJson(await _remoteRequest(
          {'cmd': 'term_clean_app', if (dry) 'dry': true else ...{'terms': terms, 'keys': keys}}));

  /// What a 清理 here did to [keys] (those it closed and took away), undone.
  Future<CleanUndone> termCleanUndo(List<String> keys) async =>
      CleanUndone.fromJson(await _remoteRequest({'cmd': 'term_clean_undo_app', 'keys': keys}));

  /// Puts this machine's text terminal [term]'s window at the top left of its screen and the standard size
  /// (SF-261211-03). Errors as [termFront]'s.
  Future<void> termReset(String term) async {
    await _remoteRequest({'cmd': 'term_reset', 'term': term});
  }

  /// Keeps this machine's terminal apps in the order [apps]; [localTerms] has it at once, before the watch sends it.
  Future<void> setTermApps(List<String> apps) async {
    await _remoteRequest({'cmd': 'set_term_apps', 'apps': apps});
    localTerms = localTerms?.withApps(apps);
    if (!_disposed) notifyListeners();
  }

  /// This machine's load once; [top] asks for the process list too.
  Future<Map<String, dynamic>> loadNow({bool top = false}) => _remoteRequest({'cmd': 'load', if (top) 'top': true});

  /// Has the service try its own way out to the relay now (the service-down bar's 「重试」), then reads the status.
  Future<void> relayCheck() async {
    final c = _cmd;
    if (c == null) return;
    try {
      await c.request({'cmd': 'relay_check'});
    } catch (_) {
      // Still down, or an older service that does not know it: the status says which.
    }
    await refresh();
  }

  Future<void> refresh() async {
    final c = _cmd;
    if (c == null) return;
    try {
      status = await c.status();
      await _readLabels(c);
      await _readTermHistory(c);
      if (!_disposed) notifyListeners();
      unawaited(_rewatchTerms());
      unawaited(_rewatchComponents());
    } catch (_) {
      // _lost handles a dead connection.
    }
  }

  Future<void> _readLabels(ServiceConnection c) async {
    if (labelsUnsupported) return;
    try {
      labels = await c.labels();
    } on ServiceException catch (e) {
      // An older service: no labels on this device.
      if ('$e'.contains('unknown')) labelsUnsupported = true;
    }
  }

  Future<void> _readTermHistory(ServiceConnection c) async {
    bool? on;
    try {
      on = await c.termHistory();
    } on ServiceException catch (_) {}
    if (identical(c, _cmd)) termHistory = on;
  }

  /// Switches 「记录终端历史」 of this machine; a refusal is thrown.
  Future<void> setTermHistory(bool on) async {
    await _need().setTermHistory(on);
    termHistory = on;
    if (!_disposed) notifyListeners();
  }

  Future<void> setLabel(String app, {required String title, required String note}) async {
    await _need().setLabel(app, title: title, note: note);
    await refresh();
  }

  Future<void> resetLabel(String app) async {
    await _need().resetLabel(app);
    await refresh();
  }

  void _lost() {
    if (_disposed || (_cmd == null && _sub == null)) return;
    _closeAll();
    status = null;
    // The next service may be a newer one (an upgrade restarts it): ask it about labels afresh.
    labelsUnsupported = false;
    error = 'service not running';
    notifyListeners();
    _schedule();
  }

  void _schedule() {
    _timer?.cancel();
    _timer = Timer(retry, _connect);
  }

  void _closeAll() {
    final c = _cmd, s = _sub, r = _remote, l = _load, t = _terms, cm = _components, ai = _aiUsage;
    final vc = _voice;
    _voice = null;
    vc?.close();
    _gen++;
    _at = null;
    _aiUsage = null;
    aiUsage = null;
    aiUsageOld = false;
    _components = null;
    components = null;
    componentsOld = false;
    _componentsTried = null;
    _componentsTimer?.cancel();
    _componentsTimer = null;
    _loadOld = false;
    _terms = null;
    localTerms = null;
    termHistory = null;
    _termsOld = false;
    _termsTried = null;
    _termsTimer?.cancel();
    _termsTimer = null;
    _cmd = null;
    _sub = null;
    _remote = null;
    _load = null;
    load = null;
    c?.close();
    s?.close();
    r?.close();
    l?.close();
    t?.close();
    cm?.close();
    ai?.close();
  }

  ServiceConnection _need() => _cmd ?? (throw ServiceException('service not running'));

  Future<void> setPassword(String pw) async {
    try {
      await _need().setPassword(pw);
    } catch (e) {
      // Saved anyway: the page shows the new password. A failed re-read must not hide why.
      if (passwordSavedAnyway(e)) {
        try {
          await refresh();
        } catch (_) {}
      }
      rethrow;
    }
    await refresh();
  }

  Future<void> setRelay(String relay, String key) async {
    await _need().setRelay(relay, key);
    await refresh();
  }

  Future<String> showKey() => _need().showKey();

  Future<void> kick(Object sid) async {
    await _need().kick(sid);
    await refresh();
  }

  Future<List<Map<String, dynamic>>> history({int limit = 50}) => _need().history(limit: limit);

  /// The address of the center service (rapp-center) this machine's service knows of; null when there is none or on any error.
  Future<String?> stateUrl() async {
    try {
      final r = await _need().request({'cmd': 'state'});
      final u = r['url'];
      return u is String ? u : null;
    } catch (_) {
      return null;
    }
  }

  /// Renames this computer (IPC `set_name`): true when the service took [name], false when it refused or is not
  /// running, null when it is too old to know the command.
  Future<bool?> setName(String name) async {
    try {
      await _need().request({'cmd': 'set_name', 'name': name});
    } on ServiceException catch (e) {
      return e.message == 'unknown cmd' ? null : false;
    }
    try {
      await refresh();
    } catch (_) {}
    return true;
  }

  /// This computer's connect string (IPC `connect`); null when the service is too old to know the command.
  Future<String?> connectString() async {
    try {
      return '${(await _need().request({'cmd': 'connect'}))['text'] ?? ''}';
    } on ServiceException catch (e) {
      if (e.message == 'unknown cmd') return null;
      rethrow;
    }
  }

  Future<void> checkPermissions({bool prompt = false}) async {
    await _need().permissions(prompt: prompt);
    await refresh();
  }

  Future<Map<String, Object?>> _then(Future<Map<String, Object?>> Function(ServiceConnection) f) async {
    final r = await f(_need());
    await refresh();
    return r;
  }

  Future<Map<String, Object?>> updateCheck() => _then((c) => c.updateCheck());
  Future<Map<String, Object?>> updateApply({bool confirm = false}) => _then((c) => c.updateApply(confirm: confirm));
  Future<Map<String, Object?>> updateDismiss(String v) => _then((c) => c.updateDismiss(v));
  Future<Map<String, Object?>> updateRollback() => _then((c) => c.updateRollback());
  Future<Map<String, Object?>> setUpdate({bool? autoUpdate, bool? checkUpdates}) =>
      _then((c) => c.setUpdate(autoUpdate: autoUpdate, checkUpdates: checkUpdates));
  Future<Map<String, Object?>> setAutoLock(bool on) => _then((c) => c.setAutoLock(on));
  Future<Map<String, Object?>> setNoLock(bool on) => _then((c) => c.setNoLock(on));
  Future<Map<String, Object?>> setAwake(bool on) => _then((c) => c.setAwake(on));
  Future<Map<String, Object?>> permissionsReset() => _then((c) => c.permissionsReset());

  /// A call to another device can wait seconds for it, so these commands get a connection of their own,
  /// opened on first use and again after it breaks; the status connection never queues behind them.
  Future<Map<String, dynamic>> _remoteRequest(Map<String, dynamic> cmd) async => (await _remoteConnection()).request(cmd);

  /// One of the canvas file commands (`canvas_list`, `canvas_files`, `project_file`, `canvas_place`; canvas spec §9) for
  /// this computer's repos. The reply as it came, `{"ok":false,"error":…}` included (an older service: `unknown cmd`);
  /// a connection that fails throws a [ServiceException].
  Future<Map<String, dynamic>> canvasCall(Map<String, dynamic> cmd) async => (await _remoteConnection()).requestRaw(cmd);

  Future<ServiceConnection> _remoteConnection() async {
    if (_cmd == null) throw ServiceException('service not running');
    var c = _remote;
    if (c == null) {
      c = await ownConnection();
      _remote = c;
      final made = c;
      c.done.then((_) {
        if (identical(_remote, made)) _remote = null;
      });
    }
    return c;
  }

  /// A connection for one long request, which would hold up the others; who asked closes it.
  Future<ServiceConnection> ownConnection() async {
    if (_cmd == null) throw ServiceException('service not running');
    final token = await readToken();
    if (token == null || token.isEmpty) throw ServiceException('service not running');
    try {
      return await ServiceConnection.connect(token: token, owner: await _owner(), port: _at ?? _ipcPort());
    } on SocketException {
      throw ServiceException('service not running');
    }
  }

  @override
  Future<ShareTable> shares({String? to}) async =>
      ShareTable.fromJson(await _remoteRequest({'cmd': 'shares', 'to': ?to}));

  @override
  Future<List<Shared>> share({String? to, required List<int> ports, String? note, List<String>? allow, String? proto}) async {
    final r = await _remoteRequest({'cmd': 'share', 'to': ?to, 'ports': ports, 'note': ?note, 'allow': ?allow, 'proto': ?proto});
    return [
      for (final s in (r['shared'] as List? ?? const []))
        if (s is Map) Shared(port: (s['port'] as num).toInt(), warn: s['warn']?.toString()),
    ];
  }

  @override
  Future<Map<String, Object?>> stateService({String? to, bool? on}) async =>
      Map<String, Object?>.from(await _remoteRequest({'cmd': 'state', 'to': ?to, 'on': ?on}));

  @override
  Future<String?> stateHost() async {
    try {
      final r = await _need().request({'cmd': 'state'});
      final o = r['outbox'];
      final d = o is Map ? o['dest'] : null;
      if (d is! Map) return null;
      if (d['id'] is String) return d['id'] as String;
      if (d['local'] != null) return status?.id;
    } catch (_) {}
    return null;
  }

  @override
  Future<bool> unshare({String? to, required int port}) async =>
      (await _remoteRequest({'cmd': 'unshare', 'to': ?to, 'port': port}))['was'] == true;

  @override
  void dispose() {
    _disposed = true;
    _timer?.cancel();
    _closeAll();
    super.dispose();
  }
}

/// The local IPC's port from `ports.json`, which a macOS service writes (its ports move up while another account's
/// rApp holds them, multi-account design §3.3); [defaultIpcPort] when there is none or it cannot be read. [localDir] is
/// asked on every read. A stale file finds nobody there, or a service whose token is not ours: both read as the
/// service not running. `service.json` is not read: the GUI never did, and a macOS service always writes this file.
int Function() ipcPortReader(String Function() localDir) => () {
      try {
        final v = jsonDecode(File('${localDir()}${Platform.pathSeparator}ports.json').readAsStringSync());
        final p = v is Map ? v['ipc_port'] : null;
        if (p is int && p > 0 && p <= 65535) return p;
      } catch (_) {}
      return defaultIpcPort;
    };

/// The owner's token reader (`owner.token`, SF-261213-31 ①), as [tokenFileReader]; null when the file is missing (an older
/// service).
Future<String?> Function() ownerFileReader(String Function() localDir) => () async {
      final f = File('${localDir()}${Platform.pathSeparator}owner.token');
      if (!await f.exists()) return null;
      final t = (await f.readAsString()).trim();
      return t.isEmpty ? null : t;
    };

/// Token reader; [localDir] is asked on every read, so a moved data root is followed.
Future<String?> Function() tokenFileReader(String Function() localDir) => () async {
      final f = File('${localDir()}${Platform.pathSeparator}ipc.token');
      if (!await f.exists()) return null;
      return (await f.readAsString()).trim();
    };

/// Leases on a computer: its service asks the other device and maps the port, on a connection of its own (the
/// answer can take a while). Errors are the service's, as [ServiceException].
class ServiceLeases implements LeaseApi {
  ServiceLeases(this.monitor);
  final ServiceMonitor monitor;

  @override
  Future<({int local, bool temp})> lease(String device, int port, String proto, {String? term}) async {
    final c = await monitor.ownConnection();
    try {
      final m = await c.request({'cmd': 'lease', 'to': device, 'port': port, 'proto': proto, 'term': ?term});
      if (m['local'] case final int local) return (local: local, temp: m['temp'] == true);
      throw ServiceException('bad reply');
    } finally {
      c.close();
    }
  }
}

/// The files of sessions on a computer: its service asks the other device, each time on a connection of its own.
class ServiceFiles implements FilesApi, LinkApi, SaidFiles {
  ServiceFiles(this.monitor);
  final ServiceMonitor monitor;

  /// What an older device answers, and an older service here.
  static const _old = {'unknown op', 'old version', 'unknown cmd'};

  @override
  Future<FileList?> list(String device, String term) async {
    final c = await monitor.ownConnection();
    try {
      return FileList.from(await c.request({'cmd': 'res_ls', 'device': device, 'term': term, 'dirs': true}));
    } on ServiceException catch (e) {
      if (_old.contains(e.message)) return null;
      rethrow;
    } finally {
      c.close();
    }
  }

  /// The address names the device.
  @override
  FileGet get(String device, String addr, {int? askOver, bool refs = false, void Function(int got, int size)? onProgress}) =>
      _ServiceGet(monitor, {'cmd': 'res_get', 'addr': addr, 'ui': true, 'ask_over': ?askOver, if (refs) 'refs': true, 'progress': true},
          onProgress);

  /// A computer shows originals.
  @override
  FilePreviewGet preview(String device, String addr,
          {void Function(int pct, int ahead)? onMaking, void Function(int got, int size)? onProgress}) =>
      const _NoPreview();

  /// The address names the device.
  @override
  Future<DirListing> listDir(String device, String addr) async {
    ServiceConnection? c;
    try {
      c = await monitor.ownConnection();
      return DirListing.from(await c.request({'cmd': 'res_dir', 'addr': addr}));
    } on ServiceException catch (e) {
      // Only this computer's own service answers `unknown cmd`.
      throw FileError(e.message == 'unknown cmd' ? oldService : e.message);
    } finally {
      c?.close();
    }
  }

  @override
  Future<TermFile> find(String device, String term, String written) async {
    ServiceConnection? c;
    try {
      c = await monitor.ownConnection();
      return foundIn(await c.request({'cmd': 'res_find', 'device': device, 'term': term, 'path': written}), written);
    } on ServiceException catch (e) {
      // Only this computer's own service answers `unknown cmd`.
      throw FileError(e.message == 'unknown cmd' ? oldService : e.message);
    } finally {
      c?.close();
    }
  }

  @override
  Future<({String app, String name})> openThere(String device, String addr) async {
    ServiceConnection? c;
    try {
      c = await monitor.ownConnection();
      return openedIn(await c.request({'cmd': 'res_open', 'addr': addr}));
    } on ServiceException catch (e) {
      // Only this computer's own service answers `unknown cmd`.
      throw FileError(e.message == 'unknown cmd' ? oldService : e.message);
    } finally {
      c?.close();
    }
  }

  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    ServiceConnection? c;
    try {
      c = await monitor.ownConnection();
      final m = await c.requestRaw({'cmd': 'res_link', 'device': device, 'term': ?term, 'path': path, ...settings});
      if (m['ok'] == false) {
        // Only this computer's own service answers `unknown cmd`.
        if (m['error'] == 'unknown cmd') throw const FileError(oldService);
        throw LinkError(m['error']?.toString() ?? 'bad reply', name: m['name'] as String?);
      }
      return linkedIn(m);
    } on ServiceException catch (e) {
      throw FileError(e.message == 'unknown cmd' ? oldService : e.message);
    } finally {
      c?.close();
    }
  }

  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) =>
      _ServicePut(
          monitor,
          {'cmd': 'res_put', 'to': '$device/$term', 'file': file, 'ui': true, 'progress': true, if (again) 'again': true},
          onProgress);
}

class _ServicePut implements FilePut {
  _ServicePut(ServiceMonitor monitor, Map<String, dynamic> cmd, void Function(int, int)? onProgress) {
    done = _run(monitor, cmd, onProgress);
  }

  ServiceConnection? _c;
  var _stopped = false;

  @override
  late final Future<String> done;

  Future<String> _run(ServiceMonitor monitor, Map<String, dynamic> cmd, void Function(int, int)? onProgress) async {
    final ServiceConnection c;
    try {
      c = _c = await monitor.ownConnection();
    } on ServiceException catch (e) {
      throw FileError(e.message);
    }
    try {
      if (_stopped) throw const FileError(brokenOff);
      (int, int)? far;
      // Lines of how far it is, then the reply; an older service here has only that.
      await for (final m in c.watch(cmd)) {
        switch (m) {
          case {'ok': true, 'path': final String path}:
            return path;
          case {'ok': _}:
            // Only this computer's own service answers `unknown cmd`.
            throw FileError(m['error'] == 'unknown cmd' ? oldService : '${m['error']}');
          case {'sent': final int sent, 'size': final int size}:
            far = (sent, size);
            onProgress?.call(sent, size);
        }
      }
      // Closed by [stop], or the service went.
      throw FileError(unanswered(far));
    } finally {
      c.close();
    }
  }

  /// The service breaks the transfer off when its asker is gone.
  @override
  void stop() {
    _stopped = true;
    _c?.close();
  }
}

class _NoPreview implements FilePreviewGet {
  const _NoPreview();
  @override
  Future<GotPreview?> get done => Future.value();
  @override
  void stop() {}
}

class _ServiceGet implements FileGet {
  _ServiceGet(ServiceMonitor monitor, Map<String, dynamic> cmd, void Function(int, int)? onProgress) {
    done = _run(monitor, cmd, onProgress);
  }

  ServiceConnection? _c;
  var _stopped = false;

  @override
  late final Future<GotFile> done;

  Future<GotFile> _run(ServiceMonitor monitor, Map<String, dynamic> cmd, void Function(int, int)? onProgress) async {
    final ServiceConnection c;
    try {
      c = _c = await monitor.ownConnection();
    } on ServiceException catch (e) {
      throw FileError(e.message);
    }
    try {
      if (_stopped) throw const FileError(brokenOff);
      // Lines of how far it is, then the reply; an older service here has only that.
      await for (final m in c.watch(cmd)) {
        switch (m) {
          case {'error': 'big', 'size': final int size}:
            throw FileTooBig(size);
          case {'ok': true}:
            return GotFile.fromJson(m);
          case {'ok': _}:
            throw FileError('${m['error']}');
          case {'got': final int got, 'size': final int size}:
            onProgress?.call(got, size);
        }
      }
      // No answer came: closed by [stop], or the service went.
      throw const FileError(brokenOff);
    } finally {
      c.close();
    }
  }

  /// The service breaks the transfer off when its asker is gone.
  @override
  void stop() {
    _stopped = true;
    _c?.close();
  }
}
