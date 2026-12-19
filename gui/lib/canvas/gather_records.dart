// The records a project's canvas draws (canvas spec §5, D27; plan C7): pulled from the center service's `gather`
// builtin by project, one cursor per watched project. The same `id` later replaces the one before; a new `store`
// (another service) pulls the project again from 0. Each watched project is kept in
// `<local>/gather-cache/<project id encoded>.json` (`{"store","seq","records"}`), written at most every [save], and read
// back when the project is watched, so a canvas has its cards with no service.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../l10n/phone/phone_now.dart';
import '../state/center_part.dart';
import '../state/state_link.dart';
import '../state/sync_log.dart';

const gatherCacheDir = 'gather-cache';

class _Project {
  int watchers = 0;
  String? store;
  int seq = 0;
  Map<String, Map<String, Object?>> byId = {};
  List<Map<String, Object?>>? sorted;
  bool dirty = false;
}

class GatherRecords extends CenterPart {
  GatherRecords({required this.localDir, SyncLog? log, this.clock = DateTime.now, this.save = const Duration(seconds: 5)})
      : log = log ?? SyncLog(null);

  final String localDir;
  final SyncLog log;
  final DateTime Function() clock;

  /// The longest a change waits before it is written to disk.
  final Duration save;

  final _projects = <String, _Project>{};

  /// Projects waiting for a pull; the value says from 0 (after the service dropped months).
  final _queued = <String, bool>{};

  /// Projects whose last pull failed, since when.
  final _failing = <String, DateTime>{};
  final _changed = StreamController<String>.broadcast();
  StateLink? _link;
  bool _attached = false, _reachable = true, _supported = true;
  int _gen = 0;
  Timer? _saveTimer;
  Future<void> _chain = Future.value();
  bool _disposed = false;

  String get cacheDir => '$localDir/$gatherCacheDir';
  String _file(String project) => '$cacheDir/${Uri.encodeComponent(project)}.json';

  /// The connected service has `gather`. False with no service.
  bool get supported => _attached && _supported;

  bool get attached => _attached;

  /// A project whose records changed.
  Stream<String> get changed => _changed.stream;

  /// Done when the pulls queued so far are.
  Future<void> get settled => _chain;

  @override
  List<SyncItem> get items {
    DateTime? since;
    for (final t in _failing.values) {
      if (since == null || t.isBefore(since)) since = t;
    }
    return [
      SyncItem(
        phoneWordsNow.canvasSyncData,
        !_attached
            ? (_reachable ? SyncState.local : SyncState.waiting)
            : !_supported
                ? SyncState.old
                : since != null
                    ? SyncState.pending
                    : SyncState.synced,
        since: since,
      ),
    ];
  }

  /// Starts keeping [project]'s records; counted, so each [watch] needs its [unwatch].
  void watch(String project) {
    final p = _projects.putIfAbsent(project, () => _load(project));
    p.watchers++;
    if (p.watchers == 1 && _link != null) _queue(project, _gen);
  }

  /// The last one stops pulling [project] and lets its records go (they stay on disk).
  void unwatch(String project) {
    final p = _projects[project];
    if (p == null) return;
    if (--p.watchers > 0) return;
    if (p.dirty) _write(project, p);
    _projects.remove(project);
    _queued.remove(project);
    if (_failing.remove(project) != null) _notify();
  }

  /// [project]'s records by `seq`, oldest first, one per `id` (the newest). Empty when it is not watched. The maps are
  /// the ones kept here: read them, never change them.
  List<Map<String, Object?>> of(String project) {
    final p = _projects[project];
    if (p == null) return const [];
    return p.sorted ??= List.unmodifiable(p.byId.values.toList()..sort((a, b) => (a['seq'] as int).compareTo(b['seq'] as int)));
  }

  /// The newest `at` of [project]'s cards (not links, not `gone`); null when there is none.
  int? latest(String project) {
    int? best;
    for (final r in _projects[project]?.byId.values ?? const <Map<String, Object?>>[]) {
      if (r['link'] != null || r['gone'] == true) continue;
      final at = r['at'];
      if (at is int && (best == null || at > best)) best = at;
    }
    return best;
  }

  @override
  Future<void> attach(StateLink link) async {
    final gen = ++_gen;
    _queued.clear();
    _attached = true;
    _supported = link.gather;
    _link = link.gather ? link : null;
    _notify();
    if (_link == null) return;
    for (final project in _projects.keys) {
      _queue(project, gen);
    }
    await _chain;
  }

  @override
  void detach({required bool reachable}) {
    _gen++;
    _queued.clear();
    _link = null;
    _attached = false;
    _reachable = reachable;
    _failing.clear();
    _notify();
  }

  @override
  void suspend() {
    _gen++;
    _queued.clear();
    _link = null;
  }

  @override
  void onPush(Map<String, Object?> e) {
    if (_link == null) return;
    final what = e['what'];
    if (what != 'gather.added' && what != 'gather.dropped') return;
    for (final project in _projects.keys) {
      _queue(project, _gen, fresh: what == 'gather.dropped');
    }
  }

  /// Pulls one after another; a project already waiting is not queued twice.
  void _queue(String project, int gen, {bool fresh = false}) {
    final was = _queued[project];
    _queued[project] = fresh || (was ?? false);
    if (was != null) return;
    _chain = _chain.then((_) {
      // Queued before an attach, detach or suspend: the slot (if any) belongs to the pull queued after it.
      if (gen != _gen) return null;
      final f = _queued.remove(project);
      if (f == null) return null;
      return _pull(project, gen, fresh: f);
    }).catchError((Object e) => log('gather_error', {'error': '$e'}));
  }

  Future<void> _pull(String project, int gen, {required bool fresh}) async {
    final link = _link;
    final p = _projects[project];
    if (link == null || gen != _gen || p == null) return;
    // From 0 (a new service, or months dropped): gather into a new set and swap at the end, so nothing goes blank
    // while it comes. Otherwise each page is merged as it comes and counts even when a later one fails.
    Map<String, Map<String, Object?>>? into = fresh ? {} : null;
    final was = (store: p.store, seq: p.seq);
    var store = p.store, seq = fresh ? 0 : p.seq;
    var changed = false, failed = false, stale = false;
    while (true) {
      (int, Object?) reply;
      try {
        reply = await link.call('GET', '/gather/v1/since', query: {'seq': '$seq', 'limit': '5000', 'scope': project});
      } catch (e) {
        reply = (0, null);
        log('gather_fetch', {'error': '$e'});
      }
      if (gen != _gen || !identical(_projects[project], p)) {
        stale = true;
        break;
      }
      final (st, j) = reply;
      if (st != 200 || j is! Map) {
        if (st != 0) log('gather_fetch', {'status': st});
        failed = true;
        break;
      }
      if (j['store'] != store) {
        final first = store == null && seq == 0 && into == null;
        log('gather_new_store', {'was': store});
        store = j['store'] as String?;
        if (!first) {
          into = {};
          seq = 0;
          continue;
        }
      }
      final recs = j['records'];
      if (recs is List) {
        for (final r in recs) {
          if (r is! Map || r['id'] is! String || r['seq'] is! int) continue;
          final rec = r.cast<String, Object?>();
          final id = rec['id'] as String;
          if (into != null) {
            into[id] = rec;
          } else if (!_same(p.byId[id], rec)) {
            p.byId[id] = rec;
            changed = true;
          }
        }
      }
      if (j['seq'] is int) seq = j['seq'] as int;
      if (into == null) {
        // Incremental pages count as they come.
        p.store = store;
        p.seq = seq;
      }
      if (j['more'] != true) break;
    }
    if (!stale && !failed && into != null) {
      if (!_same(into, p.byId)) {
        p.byId = into;
        changed = true;
      }
      p.store = store;
      p.seq = seq;
    }
    // Bookkeeping on every way out, so what was merged shows and is kept.
    if (changed) {
      p.sorted = null;
      log('gather_fetched', {'count': p.byId.length, 'seq': p.seq});
      if (!_changed.isClosed) _changed.add(project);
    }
    if (changed || p.store != was.store || p.seq != was.seq) p.dirty = true;
    if (p.dirty && !_disposed) _saveTimer ??= Timer(save, _flush);
    var failing = false;
    if (!stale) {
      failing = failed ? _failing[project] == null : _failing.remove(project) != null;
      if (failed) _failing[project] ??= clock();
    }
    if (changed || failing) _notify();
  }

  _Project _load(String project) {
    final p = _Project();
    try {
      final j = jsonDecode(File(_file(project)).readAsStringSync());
      if (j is! Map) return p;
      if (j['store'] is String) p.store = j['store'] as String;
      if (j['seq'] is int) p.seq = j['seq'] as int;
      final recs = j['records'];
      if (recs is List) {
        for (final r in recs) {
          if (r is Map && r['id'] is String && r['seq'] is int) p.byId[r['id'] as String] = r.cast<String, Object?>();
        }
      }
    } catch (_) {}
    return p;
  }

  void _flush() {
    _saveTimer = null;
    for (final e in _projects.entries) {
      if (e.value.dirty) _write(e.key, e.value);
    }
  }

  void _write(String project, _Project p) {
    try {
      Directory(cacheDir).createSync(recursive: true);
      final f = _file(project);
      final tmp = File('$f.tmp');
      tmp.writeAsStringSync(jsonEncode({'store': p.store, 'seq': p.seq, 'records': of(project)}));
      tmp.renameSync(f);
      p.dirty = false;
    } catch (e) {
      log('gather_save_failed', {'error': '$e'});
    }
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _gen++;
    _saveTimer?.cancel();
    _flush();
    _changed.close();
    super.dispose();
  }
}

/// Deep equality of decoded JSON.
bool _same(Object? a, Object? b) {
  if (a is Map && b is Map) {
    if (a.length != b.length) return false;
    for (final e in a.entries) {
      if (!b.containsKey(e.key) || !_same(e.value, b[e.key])) return false;
    }
    return true;
  }
  if (a is List && b is List) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (!_same(a[i], b[i])) return false;
    }
    return true;
  }
  return a == b;
}
