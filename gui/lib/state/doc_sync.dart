// Keeps whole documents in the center service's `prefs` (open names; sync spec §6, §7.1): 布局 (panes), 项目和常用
// (projects), 我的 app 配置 (apps). Same table as the quick area (quick-row spec §10.3) except that when both sides
// changed, or on a first join, the document's own merge runs (a keyed merge: nothing either side has is lost).
// Bookkeeping in `local/center-sync.json`: the service's store id and each document's `synced`.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import '../quick/quick_prefs.dart' show QuickDoc;
import 'center_part.dart';
import 'keyed_doc.dart' show canonJson;
import 'state_link.dart';
import 'sync_log.dart';

/// One document as this device holds it.
abstract class SyncedDoc {
  /// Its name in `prefs` (`panes`, `projects`, `apps`) and in the bookkeeping.
  String get name;

  /// The name [link]'s service knows it by.
  String wire(StateLink link) => name;

  /// Its key in the bookkeeping of versions before, when it had another name.
  String? get before => null;

  /// What is held here may be older than what was last synced (another copy was read): the next meeting merges the
  /// two. [DocSync] sets it back once it has noted that.
  bool rejoin = false;

  /// What the user calls it.
  String get label;

  /// Its `at` (ms): when it last changed here or was taken from the service; 0 when never changed since a migration.
  int get at;

  /// The whole document as JSON.
  Object? get data;

  /// Takes the service's (or a merged) document: replaces the local one, saves, tells the UI. No [onChange].
  void adopt(int at, Object? data);

  /// Both sides changed (or the first meeting with this service, [first]): one document holding both.
  Object? merge(Object? mine, Object? theirs, {required bool first});

  /// Whether [data] is a document of this kind (anything else counts as missing).
  bool readable(Object? data);

  /// Set by [DocSync]: the adapter calls it after each local change (its [at] already moved on).
  void Function()? onChange;

  /// Set by [DocSync]: the `at` a local change must take (above the service's copy and the old one).
  int Function()? stamp;
}

class DocSync extends CenterPart {
  DocSync({required this.localDir, required this.docs, SyncLog? log, this.clock = DateTime.now, this.debounce = const Duration(seconds: 1)})
      : log = log ?? SyncLog(null) {
    _load();
    for (final d in docs) {
      d.onChange = () => _changed(d.name);
      d.stamp = () => _stampFor(d);
    }
    _doubt(start: true);
  }

  final String localDir;
  final List<SyncedDoc> docs;
  final SyncLog log;
  final DateTime Function() clock;
  final Duration debounce;

  String? _store;
  final Map<String, int> _synced = {};
  final Map<String, QuickDoc?> _server = {};
  final Map<String, String> _wire = {};
  final Map<String, DateTime> _pendingSince = {};
  StateLink? _link;
  bool _open = false;
  bool _reachable = true;
  bool _attached = false;
  int _gen = 0;
  Future<void> _chain = Future.value();
  Timer? _timer;
  bool _disposed = false;

  String get _file => '$localDir/center-sync.json';
  int _now() => clock().millisecondsSinceEpoch;

  SyncedDoc? _doc(String name) => docs.where((d) => d.name == name).firstOrNull;

  /// `synced` of a document this service has met, held here in a copy that may be older: below every `at`, so both
  /// sides count as changed and are merged. Not 0: that is a first join, which also folds same-named projects.
  static const _met = -1;

  /// Notes [_met] for each [SyncedDoc.rejoin], and at [start] for a file older than the last sync (it could not be
  /// saved then).
  void _doubt({bool start = false}) {
    var noted = false;
    for (final d in docs) {
      final synced = _synced[d.name] ?? _synced[d.before] ?? 0;
      if (!d.rejoin && !(start && d.at > 0 && d.at < synced)) continue;
      d.rejoin = false;
      if (synced == 0 || _synced[d.name] == _met) continue;
      _synced[d.name] = _met;
      noted = true;
    }
    if (noted) _save();
  }

  int _stampFor(SyncedDoc d) {
    final s = _server[d.name]?.at ?? 0;
    return max(_now(), max(s, max(d.at, _synced[d.name] ?? 0)) + 1);
  }

  @override
  List<SyncItem> get items => [
        for (final d in docs)
          SyncItem(
            d.label,
            !_attached
                ? (_reachable ? SyncState.local : SyncState.waiting)
                : !_open
                    ? SyncState.old
                    : d.at > (_synced[d.name] ?? 0)
                        ? SyncState.pending
                        : SyncState.synced,
            since: _pendingSince[d.name],
          ),
      ];

  @override
  Future<void> attach(StateLink link) async {
    final gen = ++_gen;
    _timer?.cancel();
    _link = null;
    _server.clear();
    _attached = true;
    _open = link.prefs && link.prefsOpen;
    if (!_open) {
      log('docs_attach', {'open': false});
      _notify();
      return;
    }
    Map<String, Object?> all;
    try {
      all = await link.prefsAll();
    } catch (e) {
      if (gen != _gen) return;
      log('docs_fetch_failed', {'error': '$e'});
      _attached = false;
      _reachable = false;
      _notify();
      return;
    }
    if (gen != _gen) return;
    final store = all['store'];
    if (store is! String || store.isEmpty) return;
    if (store != _store) {
      log('docs_new_store', {'was': _store, 'store': store});
      _store = store;
      _synced.clear();
    }
    for (final d in docs) {
      _wire[d.name] = d.wire(link);
      _server[d.name] = _docFrom(all[_wire[d.name]]);
    }
    _link = link;
    _save();
    log('docs_attach', {for (final d in docs) d.name: {'at': d.at, 'synced': _synced[d.name] ?? 0, 'server': _server[d.name]?.at}});
    for (final d in docs) {
      _queue(d.name);
    }
    _notify();
    await _chain;
  }

  @override
  void detach({required bool reachable}) {
    _gen++;
    _timer?.cancel();
    _link = null;
    _attached = false;
    _reachable = reachable;
    _notify();
  }

  @override
  void suspend() {
    _gen++;
    _timer?.cancel();
    _link = null;
  }

  @override
  void onPush(Map<String, Object?> e) {
    final what = e['what'];
    if (what is! String || !what.startsWith('prefs.')) return;
    final d = docs.where((d) => _wire[d.name] == what.substring(6)).firstOrNull;
    if (d == null || _link == null) return;
    final doc = _docFrom(e['doc']);
    if (doc == null) return;
    final known = _server[d.name];
    if (known != null && known.at >= doc.at) return;
    _server[d.name] = doc;
    _queue(d.name);
  }

  void _changed(String name) {
    _doubt();
    _pendingSince.putIfAbsent(name, clock);
    _notify();
    if (_link == null) return; // goes with the next attach
    _timer?.cancel();
    _timer = Timer(debounce, () {
      for (final d in docs) {
        if (d.at > (_synced[d.name] ?? 0)) _queue(d.name);
      }
    });
  }

  void _queue(String name) {
    final gen = _gen;
    _chain = _chain.then((_) => _pass(name, gen)).catchError((Object e) => log('docs_error', {'doc': name, 'error': '$e'}));
  }

  static QuickDoc? _docFrom(Object? j) {
    if (j is! Map) return null;
    final at = j['at'];
    if (at is! int || at < 0) return null;
    if (at == 0 && j['data'] == null) return null;
    return QuickDoc(at, j['data']);
  }

  Future<void> _pass(String name, int gen) async {
    final d = _doc(name)!;
    for (var round = 0; round < 4; round++) {
      if (gen != _gen || _link == null) return;
      _doubt();
      final synced = _synced[name] ?? 0;
      final server = _server[name];
      final serverOk = server != null && d.readable(server.data);
      final first = synced == 0 || (server != null && server.at < synced) || (synced > 0 && server == null);
      final changedHere = d.at > synced;
      int at;
      Object? data;
      int base = server?.at ?? 0;
      if (!serverOk) {
        // Nothing usable there: ours goes up.
        at = d.at == 0 ? max(_now(), base + 1) : max(d.at, base + 1);
        data = d.data;
      } else if (first || (changedHere && server.at > synced)) {
        final merged = d.merge(d.data, server.data, first: first);
        if (canonJson(merged) == canonJson(server.data)) {
          _take(d, server, 'merge_same');
          return;
        }
        at = max(_now(), max(server.at, d.at) + 1);
        data = merged;
        log('docs_merge', {'doc': name, 'first': first, 'local': d.at, 'server': server.at});
      } else if (changedHere) {
        at = max(d.at, server.at + 1);
        data = d.data;
      } else if (server.at > synced) {
        _take(d, server, 'adopt');
        return;
      } else {
        return; // in step
      }
      if (at != d.at || canonJson(data) != canonJson(d.data)) d.adopt(at, data);
      final int status;
      final Object? reply;
      try {
        (status, reply) = await _link!.call('PUT', '/prefs/v1/${_wire[name]}', body: {'at': at, 'base': base, 'data': data});
      } catch (e) {
        log('docs_put_failed', {'doc': name, 'at': at, 'error': '$e'});
        return;
      }
      if (gen != _gen) return;
      log('docs_put', {'doc': name, 'at': at, 'base': base, 'status': status});
      if (status == 204) {
        _synced[name] = at;
        _server[name] = QuickDoc(at, data);
        if (d.at == at) _pendingSince.remove(name);
        _save();
        _notify();
        if (d.rejoin || d.at > at) continue; // changed again, or another copy was read, while out
        return;
      }
      if (status == 409) {
        final got = _docFrom(reply);
        _server[name] = got;
        continue;
      }
      return; // 4xx/5xx: stays pending, logged
    }
  }

  void _take(SyncedDoc d, QuickDoc server, String why) {
    if (d.at != server.at || canonJson(d.data) != canonJson(server.data)) d.adopt(server.at, server.data);
    _synced[d.name] = server.at;
    _pendingSince.remove(d.name);
    _save();
    log('docs_take', {'doc': d.name, 'why': why, 'at': server.at});
    _notify();
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  void _load() {
    try {
      final j = jsonDecode(File(_file).readAsStringSync());
      if (j is! Map) return;
      if (j['store'] is String) _store = j['store'] as String;
      final s = j['synced'];
      if (s is Map) {
        for (final e in s.entries) {
          if (e.key is String && e.value is int) _synced[e.key as String] = e.value as int;
        }
      }
    } catch (_) {}
  }

  void _save() {
    try {
      Directory(localDir).createSync(recursive: true);
      final tmp = File('$_file.tmp');
      tmp.writeAsStringSync(jsonEncode({'store': _store, 'synced': _synced}));
      tmp.renameSync(_file);
    } catch (e) {
      log('docs_save_failed', {'error': '$e'});
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _gen++;
    _timer?.cancel();
    super.dispose();
  }
}
