// Finds, connects to and follows the center service (rapp-center) (`services/center/api/http.md`).
// Only status changes are logged; event text (msg, title, name) never is.
import 'dart:async';

import 'dart:math' as math;

import 'package:flutter/foundation.dart';

import '../quick/quick_sync.dart';
import 'center_part.dart';
import 'device_names.dart';
import 'state_config.dart';
import 'state_link.dart';
import 'state_out.dart';

enum StateStatus { off, none, connecting, connected, unreachable }

typedef Row = Map<String, Object?>;

class StateSync extends ChangeNotifier {
  /// [clock] times only [nextTry]; row times come from the service.
  StateSync({
    required this.localDir,
    required this.find,
    StateLink Function(Uri)? link,
    DateTime Function()? clock,
    StateOut? out,
    this.quick,
    this.names,
  }) : out = out ?? StateOut(),
       _clock = clock ?? DateTime.now,
       _makeLink = link ?? StateLink.new,
       config = StateConfig.load(localDir);

  /// The most queue rows kept: as many as one catch-up brings (the service itself keeps 1000 or 7 days).
  static const maxRows = catchUpRows;

  /// A reconnect pages back to the last row it had, but no further than this many rows or [catchUpAge] before the
  /// newest (phone-offline spec; the service keeps as much).
  static const catchUpRows = 1000;
  static const catchUpAge = Duration(days: 7);
  static const maxPending = 200;
  static const _backoff = [2, 4, 8, 16, 32, 60];

  final String localDir;
  final Future<String?> Function() find;
  final DateTime Function() _clock;

  /// Why the last try failed (an exception, or a [StateLinkError]); null until one failed. Kept after a success, so
  /// the service-down bar can say what it was.
  Object? lastError;

  /// When the next automatic try is due while unreachable; null when none is waiting.
  DateTime? nextTry;
  final StateLink Function(Uri) _makeLink;

  /// The 快捷区 settings sync: attached to each link that comes up, told when the service goes away or sends `prefs.*`.
  final QuickSync? quick;

  /// Device names from the center's `devices` builtin: attached to each link that has it, fed its `devices.name` pushes.
  final DeviceNames? names;

  /// The app's own reports and desk upload; attached while connected.
  final StateOut out;

  StateConfig config;
  StateStatus status = StateStatus.off;
  Uri? url;
  List<Row> rows = [];
  List<Row> needs = [];
  int outage = 0;

  /// Whether [rows], [needs] and the sessions are a snapshot of the service the app may keep showing: true from
  /// the first hello on, still true while a [refresh] reconnects, false once the service is unreachable, found
  /// nothing, is off, or a new config points elsewhere.
  bool hasSnapshot = false;

  /// The last catch-up stopped short of the last row it had ([catchUpRows], [catchUpAge]): the service has rows older
  /// than [rows] that the app did not read (「还有更早的」). [rows] then starts after the gap, nothing older kept.
  bool earlier = false;

  /// The newest queue row had from the service at [_lastAt], in memory only (the phone keeps nothing of it on disk: a
  /// fresh start reads the newest page, as before).
  String? _lastEid;
  Uri? _lastAt;

  List<Row> _devices = [];
  Map<String, Row> _desks = {};

  /// Each device's name as the service last gave it, by device id: from the state, and from `session` and `device`
  /// pushes (a device renamed there is pushed at once).
  Map<String, String> _names = {};

  /// Whether the last `/v1/state` had a `desks` key: a P2 service (0.15.48–0.15.51) has none, and [out] then
  /// sends it nothing.
  bool _hasDesks = false;

  /// Every app's desk by fingerprint, sorted by fp.
  List<Row> get desks => [for (final k in _desks.keys.toList()..sort()) _desks[k]!];

  /// "Seen" marks not sent yet, by device id; the fp is looked up when they go out (spec §9.3).
  final _pending = <(String deviceId, String session)>[];
  StateLink? _link;
  StreamSubscription<Row>? _sub;
  Timer? _timer;

  /// A coming `/v1/state` fetch for a pushed device the app could not place (an older service's push).
  Timer? _refetch;

  /// Pushes that came while the snapshot was being fetched; null while they apply at once.
  List<Row>? _buffer;

  /// A [refresh] of a working link: its first failed try is retried in 2 s without going unreachable.
  bool _grace = false;

  /// Whether a `/v1/state` was applied since the last config change.
  bool _known = false;
  int _gen = 0;
  int _attempt = 0;
  bool _started = false;
  bool _disposed = false;
  bool _flushing = false;

  Row? session(String fp, String id) {
    for (final d in _devices) {
      if (d['fp'] != fp) continue;
      for (final s in _sessions(d)) {
        if (s['session'] == id) return s;
      }
    }
    return null;
  }

  /// Every session of every device the service listed, with the device's 9-digit id; devices without an id are skipped.
  Iterable<(String id, Row session)> get sessionRows sync* {
    for (final d in _devices) {
      final id = d['id'];
      if (id is! String) continue;
      for (final s in _sessions(d)) {
        yield (id, s);
      }
    }
  }

  /// Marks the queue row [eid] as handled. Not connected: nothing happens, and nothing is queued for later.
  Future<void> markHandled(String eid) async {
    final link = _link;
    if (link == null || status != StateStatus.connected) return;
    try {
      await link.seen(eid: eid, handled: true);
    } catch (_) {}
  }

  String? fpOf(String deviceId) {
    for (final d in _devices) {
      if (d['id'] == deviceId) return d['fp'] as String?;
    }
    return null;
  }

  /// The name device [id] goes by in the center service; null when the service does not name it.
  String? deviceName(String id) => _names[id];

  /// Notes the id and name [from] (a device entry or a push) carries; a push that names no device keeps the name.
  void _noteName(Row from) {
    final id = from['id'];
    final name = from['device'];
    if (id is! String || name is! String) return;
    if (name.trim().isEmpty) {
      _names.remove(id);
    } else {
      _names[id] = name.trim();
    }
  }

  String? idOf(String fp) {
    for (final d in _devices) {
      if (d['fp'] == fp) return d['id'] as String?;
    }
    return null;
  }

  bool fresh(Row row) {
    final s = session('${row['fp']}', '${row['session']}');
    if (s == null) return false;
    final at = row['at'];
    final seen = s['seen'];
    return at is num && at > (seen is num ? seen : 0);
  }

  void start() {
    if (_started || _disposed) return;
    _started = true;
    _connect();
  }

  Future<void> setConfig(StateConfig c) {
    config = c;
    c.save(localDir);
    // Another service, or none: what the old one said is not shown again.
    _drop();
    return _connect();
  }

  /// Reconnects and fetches everything again (back in the foreground). From a working link the last snapshot
  /// stays on show meanwhile, and one failed try is not yet an outage.
  Future<void> refresh() {
    _grace = status == StateStatus.connected || (status == StateStatus.connecting && hasSnapshot);
    return _connect();
  }

  void pause() {
    _gen++;
    _cancelAll();
  }

  /// Tells the service [session] on [deviceId] was looked at. Kept (at most [maxPending], oldest dropped) until
  /// connected. Once the app knows the service's devices, a device it does not list is dropped at once.
  void markSeen(String deviceId, String session) {
    if (_known && fpOf(deviceId) == null && _refetch == null) return;
    _pending
      ..removeWhere((p) => p.$1 == deviceId && p.$2 == session)
      ..add((deviceId, session));
    if (_pending.length > maxPending) _pending.removeAt(0);
    if (status == StateStatus.connected) _flush();
  }

  @override
  void dispose() {
    _disposed = true;
    _gen++;
    _cancelAll();
    super.dispose();
  }

  /// Every other kind of data kept with the center service (sync spec §5): attached, detached and told the pushes
  /// along with [quick] and [names].
  final List<CenterPart> parts = [];

  /// Set when the status has really been set to off or none (not the starting [status], which is off before the first
  /// try settles, nor while auto mode is still looking for an address); cleared by any other status.
  bool _noService = false;

  /// Adds [p]; attached at once when connected, and told at once when no service is in use, as the parts already here
  /// were: the app adds its parts after [start], and with the service switched off that may have settled already.
  void addPart(CenterPart p) {
    parts.add(p);
    final link = _link;
    if (status == StateStatus.connected && link != null) unawaited(p.attach(link));
    if (_noService) p.detach(reachable: true);
  }

  /// The link to the service while connected; null otherwise.
  StateLink? get link => status == StateStatus.connected ? _link : null;

  /// What the service keeps, in bytes per builtin (`size` of the last health; empty from an older one).
  Map<String, int> get centerSize => _link?.size ?? const {};

  void _cancelAll() {
    out.detach();
    names?.detach();
    quick?.suspend();
    for (final p in parts) {
      p.suspend();
    } // the link below is closed; the 快捷区 line keeps what it showed until the next try settles
    _timer?.cancel();
    _timer = null;
    _refetch?.cancel();
    _refetch = null;
    _buffer = null;
    _sub?.cancel();
    _sub = null;
    _link?.close();
    _link = null;
  }

  /// Forgets everything the service said.
  void _drop() {
    hasSnapshot = false;
    earlier = false;
    _lastEid = null;
    _lastAt = null;
    _known = false;
    _devices = [];
    _desks = {};
    _names = {};
    rows = [];
    needs = [];
  }

  void _set(StateStatus s) {
    if (_disposed) return;
    if (s == StateStatus.off || s == StateStatus.none) _drop();
    // Unreachable keeps the rows for the next page merge but stops showing them.
    if (s == StateStatus.unreachable) hasSnapshot = false;
    if (s == StateStatus.unreachable && status != StateStatus.unreachable) outage++;
    if (s == StateStatus.off || s == StateStatus.none) {
      quick?.detach(reachable: true);
      names?.detach();
      for (final p in parts) {
        p.detach(reachable: true);
      }
    }
    if (s != status) debugPrint('state_sync: ${s.name}');
    _noService = s == StateStatus.off || s == StateStatus.none;
    status = s;
    notifyListeners();
  }

  Future<void> _connect() async {
    if (_disposed) return;
    final gen = ++_gen;
    _cancelAll();
    bool stale() => _disposed || gen != _gen;

    if (config.mode == StateMode.off) {
      url = null;
      return _set(StateStatus.off);
    }
    String? found;
    if (config.mode == StateMode.manual) {
      found = config.url;
    } else {
      try {
        found = await find();
      } catch (_) {
        found = null;
      }
      if (stale()) return;
    }
    final uri = found == null || StateConfig.checkUrl(found) != null ? null : Uri.parse(found.trim());
    if (uri == null) {
      url = null;
      _set(StateStatus.none);
      // A manual address that does not parse stays none until the user fixes it; auto looks again.
      if (config.mode == StateMode.auto) _timer = Timer(const Duration(seconds: 60), _connect);
      return;
    }
    url = uri;
    // A retry keeps showing unreachable, so one outage counts once however many retries it takes.
    if (status != StateStatus.unreachable) _set(StateStatus.connecting);
    final link = _link = _makeLink(uri);
    try {
      if (!await link.health()) return _fail(gen, 'not a center service');
    } catch (e) {
      return _fail(gen, e);
    }
    if (stale()) return;
    // The watch opens first and its pushes wait while the snapshot is fetched (on hello), so nothing that
    // changes in between is lost.
    _buffer = [];
    _sub = link.watch().listen(
      (e) => _onPush(gen, e),
      onError: (Object e) => _fail(gen, e),
      onDone: () => _fail(gen, 'connection closed'),
      cancelOnError: true,
    );
  }

  /// The watch said hello: fetch the snapshot, apply it, then the pushes that came meanwhile, in order.
  Future<void> _onHello(int gen) async {
    final link = _link;
    if (link == null) return;
    _buffer ??= [];
    try {
      final st = await link.state();
      final (page, short) = await _catchUp(link, await link.queue(limit: 50));
      if (_disposed || gen != _gen) return;
      _applyState(st);
      earlier = short;
      _applyPage(page, replace: short);
    } catch (e) {
      return _fail(gen, e);
    }
    final held = _buffer ?? const <Row>[];
    _buffer = null;
    for (final e in held) {
      _apply(e);
    }
    hasSnapshot = true;
    nextTry = null;
    _attempt = 0;
    _grace = false;
    _set(StateStatus.connected);
    _attachOut(link);
    _flush();
    final q = quick;
    if (q != null) {
      if (link.prefs) {
        unawaited(q.attach(link));
      } else {
        q.detach(reachable: true);
      }
    }
    final n = names;
    if (n != null) unawaited(n.attach(link));
    for (final p in parts) {
      unawaited(p.attach(link));
    }
  }

  void _attachOut(StateLink link) => out.attach(link, {'devices': _devices, if (_hasDesks) 'desks': desks});

  void _fail(int gen, [Object? error]) {
    if (_disposed || gen != _gen) return;
    if (error != null) lastError = error;
    // Later failures of this same try (the watch and a fetch both failing) are not new ones.
    _gen++;
    _cancelAll();
    if (_grace) {
      // The first failed try after a refresh of a working link: keep showing what it had (the 快捷区 line too), try
      // again soon.
      _grace = false;
      _timer = Timer(Duration(seconds: _backoff.first), _connect);
      return;
    }
    quick?.detach(reachable: false);
    for (final p in parts) {
      p.detach(reachable: false);
    }
    _set(StateStatus.unreachable);
    final secs = _backoff[_attempt < _backoff.length ? _attempt : _backoff.length - 1];
    _attempt++;
    nextTry = _clock().add(Duration(seconds: secs));
    _timer = Timer(Duration(seconds: secs), _connect);
  }

  List<Row> _sessions(Row device) {
    final s = device['sessions'];
    return s is List ? s.whereType<Row>().toList() : const [];
  }

  void _applyState(Row st) {
    _known = true;
    final d = st['devices'];
    _devices = [
      if (d is List)
        for (final x in d)
          if (x is Row) {...x, 'sessions': _sessions(x).map((s) => {...s}).toList()},
    ];
    _names = {};
    _devices.forEach(_noteName);
    final ds = st['desks'];
    _hasDesks = st.containsKey('desks');
    _desks = {
      if (ds is List)
        for (final x in ds)
          if (x is Row && x['fp'] is String) x['fp'] as String: x,
    };
    final n = st['needs'];
    needs = n is List ? n.whereType<Row>().toList() : [];
  }

  /// From the newest page, back to the last row had from this service: page after page, at most [catchUpRows] rows and
  /// none older than [catchUpAge] before the newest. No last row (a first connect): the page as it is. Also whether it
  /// stopped short of the last row while the service has more.
  Future<(Row, bool)> _catchUp(StateLink link, Row first) async {
    final last = _lastAt == url ? _lastEid : null;
    List<Row> list(Row p) => p['events'] is List ? (p['events'] as List).whereType<Row>().toList() : <Row>[];
    final events = list(first);
    var more = first['more'] == true;
    if (last == null || events.isEmpty || events.any((r) => r['eid'] == last)) return (first, false);
    final floor = _at(events.first) - catchUpAge.inSeconds;
    var found = false, old = false;
    while (more && !found && !old && events.length < catchUpRows) {
      final p = await link.queue(before: '${events.last['eid']}', limit: math.min(200, catchUpRows - events.length));
      final got = list(p);
      if (got.isEmpty) break;
      more = p['more'] == true;
      for (final r in got) {
        if (r['eid'] == last) found = true;
        if (_at(r) < floor) {
          old = more = true; // older than the floor: left with the service
          break;
        }
        events.add(r);
      }
    }
    return ({'events': events, 'more': more}, !found && more);
  }

  /// Merges a page: it replaces the rows as new as it is and keeps the older ones; [replace]: keeps none (a gap lies
  /// between them).
  void _applyPage(Row page, {bool replace = false}) {
    final e = page['events'];
    final events = e is List ? e.whereType<Row>().toList() : <Row>[];
    if (events.isEmpty) {
      if (replace) rows = [];
      return _noteLast();
    }
    var oldest = _at(events.first);
    for (final r in events) {
      if (_at(r) < oldest) oldest = _at(r);
    }
    rows = _dedupe([...events, if (!replace) ...rows.where((r) => _at(r) < oldest)]);
    _noteLast();
  }

  /// [rows]' newest is the last row had from this service.
  void _noteLast() {
    final eid = rows.firstOrNull?['eid'];
    if (eid is! String) return;
    _lastEid = eid;
    _lastAt = url;
  }

  num _at(Row r) => r['at'] is num ? r['at'] as num : 0;

  List<Row> _dedupe(List<Row> list) {
    final seen = <Object?>{};
    final out = <Row>[];
    for (final r in list) {
      if (seen.add(r['eid'])) out.add(r);
      if (out.length >= maxRows) break;
    }
    return out;
  }

  void _onPush(int gen, Row e) {
    if (_disposed || gen != _gen) return;
    if (e['what'] == 'hello') {
      _onHello(gen);
      return;
    }
    final held = _buffer;
    if (held != null) {
      held.add(e);
      return;
    }
    if (_apply(e)) notifyListeners();
  }

  /// Applies one push; false for one the app does not know.
  bool _apply(Row e) {
    switch (e['what']) {
      case 'session':
        _onSession(e);
      case 'queue':
        final r = e['row'];
        if (r is Row) rows = _dedupe([if (!rows.any((x) => x['eid'] == r['eid'])) r, ...rows]);
        _noteLast();
      case 'need':
        final n = e['needs'];
        if (n is List) needs = n.whereType<Row>().toList();
      case 'seen':
        _onSeen(e);
      case 'device':
        _onDevice(e);
      case 'desk':
        final fp = e['fp'];
        final d = e['desk'];
        if (fp is String) {
          if (d is Row) {
            _desks[fp] = {'fp': fp, ...d};
          } else {
            _desks.remove(fp);
          }
        }
      default:
        final w = e['what'];
        if (w is String && w.startsWith('prefs.')) quick?.onPush(e);
        if (w == 'devices.name') names?.onWatch(e);
        for (final p in parts) {
          p.onPush(e);
        }
        return false;
    }
    return true;
  }

  void _onSession(Row e) {
    final fp = e['fp'];
    final id = e['session'];
    final row = e['row'];
    if (fp is! String) return;
    var dev = _devices.where((d) => d['fp'] == fp).firstOrNull;
    if (dev == null) {
      if (row is! Row) return;
      final devId = e['id'];
      if (devId is! String) {
        // An older service names no device in its push: look at the whole state again, once for a burst.
        _refetchSoon();
        return;
      }
      dev = {'fp': fp, 'id': devId, 'device': ?e['device'], 'sessions': <Row>[]};
      _devices.add(dev);
    } else {
      for (final k in ['id', 'device']) {
        if (e[k] is String) dev[k] = e[k];
      }
    }
    _noteName(e);
    final list = _sessions(dev)..removeWhere((s) => s['session'] == id);
    if (row is Row) list.add({...row});
    dev['sessions'] = list;
  }

  /// A device's id or name changed (renamed there): its entry follows, and one the app had not seen is added.
  void _onDevice(Row e) {
    final fp = e['fp'];
    if (fp is! String) return;
    final dev = _devices.where((d) => d['fp'] == fp).firstOrNull;
    if (dev != null) {
      for (final k in ['id', 'device']) {
        if (e[k] is String) dev[k] = e[k];
      }
    } else if (e['id'] is String) {
      _devices.add({'fp': fp, 'id': e['id'], 'device': ?e['device'], 'sessions': <Row>[]});
    }
    _noteName(e);
  }

  void _refetchSoon() {
    if (_refetch != null) return;
    final gen = _gen;
    _refetch = Timer(const Duration(seconds: 1), () async {
      final link = _link;
      try {
        if (link == null) return;
        final st = await link.state();
        if (_disposed || gen != _gen) return;
        _applyState(st);
        _attachOut(link);
        notifyListeners();
      } catch (_) {
        // The watch notices a dead link itself; a failed look leaves things as they were.
      } finally {
        if (gen == _gen) _refetch = null;
      }
      if (!_disposed && gen == _gen) _flush();
    });
  }

  void _onSeen(Row e) {
    final at = e['at'];
    if (e['eid'] != null) {
      for (final r in rows) {
        if (r['eid'] == e['eid']) {
          r['seen'] = at;
          if (e['handled'] == true) r['handled'] = true;
        }
      }
      return;
    }
    final s = session('${e['fp']}', '${e['session']}');
    if (s != null) s['seen'] = at;
  }

  /// Sends the kept marks in order, one PUT per session however many marks it has. A mark whose device the
  /// service does not list is dropped, unless a fetch that may bring it is coming.
  Future<void> _flush() async {
    if (_flushing) return;
    _flushing = true;
    final sent = <String>{};
    try {
      var i = 0;
      while (i < _pending.length && status == StateStatus.connected && !_disposed) {
        final link = _link;
        if (link == null) return;
        final item = _pending[i];
        final fp = fpOf(item.$1);
        if (fp == null) {
          if (_refetch != null) {
            i++;
          } else {
            _pending.removeAt(i);
          }
          continue;
        }
        _pending.removeAt(i);
        if (!sent.add('$fp\n${item.$2}')) continue;
        try {
          await link.seen(fp: fp, session: item.$2);
        } on StateLinkError catch (e) {
          if (e.status == 0) {
            _pending.insert(i, item);
            return;
          }
        } catch (_) {
          return;
        }
      }
    } finally {
      _flushing = false;
    }
  }
}
