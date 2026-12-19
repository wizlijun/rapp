// 汇报位置（pos report spec §5–§9）：开关打开后，用户点卡片时顺带取一次位置（30 分钟最多一次，失败后 5 分钟内不再试），
// 和上一次交出的比，变了才进本机队列，连着有 `pos` 的中心服务就按时间先后交上去，交成功才删。
//
// 全部状态在 `local/pos.json`（0600，临时文件 + rename）：开关、上一条、队列、中心服务的 store、上次成功/失败的时间、
// 失败原因、上次弹过提示的原因。本机日志只记成功/失败码和条数，不记地名和坐标（§11）。
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../data_dir.dart' show writePrivate;
import '../l10n/root/root_now.dart';
import '../state/center_part.dart';
import '../state/state_link.dart';
import '../state/sync_log.dart';
import 'pos_channel.dart';
import 'pos_core.dart';

/// 设置行下面那一行显示什么（spec §5.2）。
sealed class PosStatus {
  const PosStatus();
}

/// 开着，还没取过。
class PosIdle extends PosStatus {
  const PosIdle();
}

/// 取到、交了。[where] 是地名，或「坐标（查不出地名）」。
class PosSent extends PosStatus {
  const PosSent(this.at, this.where);
  final DateTime at;
  final String where;
}

/// 取到、没挪地方，没交。
class PosSame extends PosStatus {
  const PosSame(this.at, this.where);
  final DateTime at;
  final String where;
}

/// 记下了，还有 [count] 条没交给中心服务。
class PosQueued extends PosStatus {
  const PosQueued(this.at, this.count);
  final DateTime at;
  final int count;
}

/// 连着的中心服务还没有 `pos`。
class PosOldCenter extends PosStatus {
  const PosOldCenter();
}

/// 最近一次没取到。
class PosFailed extends PosStatus {
  const PosFailed(this.fail);
  final PosFail fail;
}

/// 取不到的原因，一句话（「取不到位置：」「位置没取到：」后面那段）。[mac]：这台是 Mac。
String posFailReason(PosFail f, {bool mac = false}) => switch (f) {
      PosFail.denied => rootNow.posReporterFailDenied,
      PosFail.off => mac ? rootNow.posReporterFailOffMac : rootNow.posReporterFailOffPhone,
      PosFail.timeout => rootNow.posReporterFailTimeout,
      PosFail.error => rootNow.posReporterFailError,
    };

String _hm(DateTime t) => '${t.hour.toString().padLeft(2, '0')}:${t.minute.toString().padLeft(2, '0')}';

String posStatusText(PosStatus s, {bool mac = false}) => switch (s) {
      PosIdle() => rootNow.posReporterIdle,
      PosSent(:final at, :final where) => rootNow.posReporterSent(_hm(at), where),
      PosSame(:final at, :final where) => rootNow.posReporterSame(_hm(at), where),
      PosQueued(:final at, :final count) => rootNow.posReporterQueued(_hm(at), count),
      PosOldCenter() => rootNow.posReporterOldCenter,
      PosFailed(:final fail) => rootNow.posReporterFailed(posFailReason(fail, mac: mac)),
    };

bool posStatusIsError(PosStatus s) => s is PosFailed;

/// 一条记录给人看的位置：地名，没有地名就是坐标。
String _where(Map<String, Object?> rec) {
  final a = rec['addr'];
  if (a is String && a.isNotEmpty) return a;
  String c(Object? v) => v is num ? v.toStringAsFixed(5) : '?';
  return rootNow.posReporterNoPlace(c(rec['lat']), c(rec['lon']));
}

class PosReporter extends CenterPart {
  PosReporter({
    required this.localDir,
    required this.device,
    required this.os,
    required this.source,
    required this.canFetch,
    this.clock = DateTime.now,
    this.onError,
    SyncLog? log,
  }) : log = log ?? SyncLog(null) {
    _load();
  }

  final String localDir;
  final String? Function() device;

  /// `ios` / `android` / `macos`。
  final String os;
  final PosSource source;

  /// 前台、应用锁没锁、Mac 没锁屏（spec §6 第 3–5 条），由调用方给。
  final bool Function() canFetch;
  final DateTime Function() clock;

  /// 取不到时弹一次轻提示；同一个原因只弹一次。
  final void Function(String message)? onError;
  final SyncLog log;

  bool _enabled = false;
  Map<String, Object?>? _last;
  final List<Map<String, Object?>> _queue = [];
  String? _store;
  DateTime? _lastOk, _lastFail;
  PosFail? _fail, _warned;

  StateLink? _link;
  bool _attached = false, _supported = true;
  int _gen = 0;
  Future<void> _chain = Future.value();
  Future<void>? _running;
  bool _disposed = false;

  String get _file => '$localDir/pos.json';

  bool get enabled => _enabled;

  /// 正在取。
  bool get busy => _running != null;

  PosStatus get status {
    final f = _fail;
    if (f != null) return PosFailed(f);
    if (_attached && !_supported) return const PosOldCenter();
    if (_queue.isNotEmpty) {
      final a = _queue.last['at'];
      return PosQueued(a is int ? DateTime.fromMillisecondsSinceEpoch(a) : (_lastOk ?? clock()), _queue.length);
    }
    final last = _last, ok = _lastOk;
    if (last == null || ok == null) return const PosIdle();
    return last['at'] == ok.millisecondsSinceEpoch ? PosSent(ok, _where(last)) : PosSame(ok, _where(last));
  }

  /// 打开：立刻取一次（不管 30 分钟，但要能取、没在取）。关上：只存开关，上一条和队列留着。
  Future<void> setEnabled(bool on) async {
    if (on == _enabled) return;
    _enabled = on;
    _save();
    _notify();
    log('pos_enabled', {'on': on});
    if (on && canFetch() && _running == null) await _start();
  }

  /// 用户操作了卡片。门都过了才在后台取，不等、不抛（spec §6）。
  void onCardAction() {
    if (!_enabled || _running != null || !canFetch()) return;
    final now = clock();
    final ok = _lastOk, fail = _lastFail;
    if (ok != null && now.difference(ok) < posEvery) return;
    if (fail != null && now.difference(fail) < posRetry) return;
    unawaited(_start());
  }

  Future<void> openSettings() => source.openSettings();

  /// 正在取的这一次、正在交的都做完（测试用，也给调用方等一等）。
  @visibleForTesting
  Future<void> settled() async {
    while (_running != null) {
      await _running;
    }
    await _chain;
  }

  Future<void> _start() {
    final f = _fetch().catchError((Object e) => log('pos_error', {'error': e.runtimeType.toString()}));
    _running = f;
    return f.whenComplete(() {
      if (identical(_running, f)) _running = null;
    });
  }

  Future<void> _fetch() async {
    Map<String, Object?> reply;
    try {
      reply = await source.fetch();
    } catch (_) {
      reply = const {'ok': false, 'code': 'error'};
    }
    if (_disposed || !_enabled) return;
    final now = clock();
    final fix = _parse(reply);
    final dev = device();
    if (fix == null || dev == null) {
      final f = fix == null ? parsePosFail(reply['code']) : PosFail.error;
      log('pos_fetch', {'ok': false, 'code': f.name});
      _fail = f;
      _lastFail = now;
      if (_warned != f) {
        _warned = f;
        onError?.call(rootNow.posReporterFetchFailed(posFailReason(f, mac: os == 'macos')));
      }
      _save();
      _notify();
      return;
    }
    _fail = null;
    _lastFail = null;
    _warned = null;
    _lastOk = now;
    final rec = posRecord(fix: fix, device: dev, now: now, os: os);
    final changed = posChanged(_last, rec);
    log('pos_fetch', {'ok': true, 'changed': changed, 'named': rec.containsKey('addr')});
    if (changed) {
      _last = rec;
      _queue.add(rec);
      if (_queue.length > posQueueMax) _queue.removeRange(0, _queue.length - posQueueMax);
    }
    _save();
    _notify();
    if (changed && _link != null) _pass(_gen);
  }

  /// 原生的回复，不合格就是 null（按 `error` 处理，或用它自己的 `code`）。
  static PosFix? _parse(Map<String, Object?> r) {
    if (r['ok'] != true) return null;
    final lat = r['lat'], lon = r['lon'], acc = r['acc'];
    if (lat is! num || lon is! num || !lat.isFinite || !lon.isFinite) return null;
    final p = r['place'];
    return PosFix(
      lat: lat.toDouble(),
      lon: lon.toDouble(),
      acc: acc is num && acc.isFinite ? acc.round() : 0,
      place: p is Map ? PosPlace.fromJson(p) : null,
    );
  }

  // ---- CenterPart ----

  @override
  List<SyncItem> get items => const [];

  @override
  Future<void> attach(StateLink link) async {
    final gen = ++_gen;
    _attached = true;
    _supported = link.pos;
    _link = link.pos ? link : null;
    _notify();
    if (_link == null) return;
    _pass(gen);
    await _chain;
  }

  @override
  void detach({required bool reachable}) {
    _gen++;
    _link = null;
    _attached = false;
    _notify();
  }

  @override
  void suspend() {
    _gen++;
    _link = null;
  }

  @override
  void onPush(Map<String, Object?> e) {}

  void _pass(int gen) {
    _chain = _chain.then((_) => _send(gen)).catchError((Object e) => log('pos_error', {'error': e.runtimeType.toString()}));
  }

  Future<(int, Object?)> _call(StateLink link, String method, String path, {Map<String, String>? query, Object? body}) async {
    try {
      return await link.call(method, path, query: query, body: body);
    } on StateLinkError catch (e) {
      return (e.status, null);
    }
  }

  /// 先看 store（换了中心服务就忘掉上一条），再按时间先后把队列交上去，每批最多 [posQueueMax] 条，200 才删。
  Future<void> _send(int gen) async {
    final link = _link;
    if (link == null || gen != _gen) return;
    final (st, j) = await _call(link, 'GET', '/pos/v1/since', query: {'seq': '9223372036854775807', 'limit': '1'});
    if (gen != _gen) return;
    if (st != 200 || j is! Map || j['store'] is! String) {
      log('pos_store', {'status': st});
      return;
    }
    if (j['store'] != _store) {
      log('pos_new_store', {'had': _store != null});
      _store = j['store'] as String;
      // What is still queued goes to this one, so the newest of it is what it will have last; with nothing queued it
      // has nothing of ours, and the next fix goes up whatever it is.
      _last = _queue.isEmpty ? null : _queue.last;
      _save();
      _notify();
    }
    while (_queue.isNotEmpty) {
      final batch = [..._queue]..sort((a, b) => ((a['at'] as num?) ?? 0).compareTo((b['at'] as num?) ?? 0));
      if (batch.length > posQueueMax) batch.removeRange(posQueueMax, batch.length);
      final (st, _) = await _call(link, 'POST', '/pos/v1/add', body: {'records': batch});
      log('pos_add', {'count': batch.length, 'status': st, 'device': device()});
      if (gen != _gen || st != 200) return;
      final sent = {for (final r in batch) r['id']};
      _queue.removeWhere((r) => sent.contains(r['id']));
      _save();
      _notify();
    }
  }

  // ---- disk ----

  void _load() {
    try {
      final j = jsonDecode(File(_file).readAsStringSync());
      if (j is! Map) return;
      _enabled = j['enabled'] == true;
      Map<String, Object?>? rec(Object? o) =>
          o is Map && o['id'] is String ? {for (final e in o.entries) if (e.key is String) e.key as String: e.value} : null;
      _last = rec(j['last']);
      final q = j['queue'];
      if (q is List) {
        for (final o in q) {
          final r = rec(o);
          if (r != null) _queue.add(r);
        }
      }
      if (_queue.length > posQueueMax) _queue.removeRange(0, _queue.length - posQueueMax);
      if (j['store'] is String) _store = j['store'] as String;
      DateTime? t(Object? v) => v is int ? DateTime.fromMillisecondsSinceEpoch(v) : null;
      _lastOk = t(j['lastOk']);
      _lastFail = t(j['lastFail']);
      PosFail? f(Object? v) => v is String ? parsePosFail(v) : null;
      _fail = f(j['fail']);
      _warned = f(j['warned']);
    } catch (_) {}
  }

  void _save() {
    try {
      writePrivate(
        _file,
        utf8.encode(jsonEncode({
          'enabled': _enabled,
          'last': _last,
          'queue': _queue,
          'store': _store,
          'lastOk': _lastOk?.millisecondsSinceEpoch,
          'lastFail': _lastFail?.millisecondsSinceEpoch,
          'fail': _fail?.name,
          'warned': _warned?.name,
        })),
      );
    } catch (e) {
      log('pos_save_failed', {'error': e.runtimeType.toString()});
    }
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _gen++;
    super.dispose();
  }
}
