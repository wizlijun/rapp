// 钉住的文字 with the center service's `pins` builtin (sync spec §7.7, §7.0): each `clipboard/<id>.md` is one item
// (`id` is the file name without `.md`, `at` its modified time). A later `at` wins; a delete beats an older edit.
// Pinned images and files (`files/clipboard/`) are not synced. Bookkeeping in `local/pins-sync.json`.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import '../l10n/root/root_now.dart';
import 'center_part.dart';
import 'state_link.dart';
import 'sync_log.dart';

class PinsSync extends CenterPart {
  PinsSync({required this.dir, required this.localDir, this.onFiles, SyncLog? log, this.clock = DateTime.now, this.every = const Duration(seconds: 30)})
      : log = log ?? SyncLog(null) {
    _load();
  }

  /// `clipboard/` (read at each pass).
  final String Function() dir;
  final String localDir;

  /// Files written ([added]) or removed ([removed]) from the service, full paths: the app shows or drops them.
  final void Function(List<String> added, List<String> removed)? onFiles;
  final SyncLog log;
  final DateTime Function() clock;
  final Duration every;

  String? _store;

  /// id -> the `at` this device last agreed on with the service.
  final Map<String, int> _known = {};
  StateLink? _link;
  bool _attached = false, _reachable = true, _supported = true;
  int _gen = 0;
  Timer? _timer;
  Future<void> _chain = Future.value();
  DateTime? _pendingSince;
  bool _disposed = false;

  String get _file => '$localDir/pins-sync.json';

  @override
  List<SyncItem> get items => [
        SyncItem(
          rootNow.pinsSyncLabel,
          !_attached
              ? (_reachable ? SyncState.local : SyncState.waiting)
              : !_supported
                  ? SyncState.old
                  : _pendingSince != null
                      ? SyncState.pending
                      : SyncState.synced,
          since: _pendingSince,
        ),
      ];

  Map<String, int> _scan() {
    final out = <String, int>{};
    try {
      final d = Directory(dir());
      if (!d.existsSync()) return out;
      for (final e in d.listSync(followLinks: false)) {
        final n = e.uri.pathSegments.last;
        if (e is! File || !n.endsWith('.md') || n.startsWith('.')) continue;
        try {
          out[n.substring(0, n.length - 3)] = e.lastModifiedSync().millisecondsSinceEpoch;
        } catch (_) {}
      }
    } catch (_) {}
    return out;
  }

  @override
  Future<void> attach(StateLink link) async {
    final gen = ++_gen;
    _timer?.cancel();
    _attached = true;
    _supported = link.pins;
    _link = link.pins ? link : null;
    _notify();
    if (_link == null) return;
    _queue(gen);
    _timer = Timer.periodic(every, (_) => _queue(gen));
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
    final w = e['what'];
    if ((w == 'pins.item' || w == 'pins.gone') && _link != null) _queue(_gen);
  }

  /// A pin was saved or removed here: send it now.
  void changed() {
    if (_link != null) _queue(_gen);
  }

  void _queue(int gen) {
    _chain = _chain.then((_) => _pass(gen)).catchError((Object e) => log('pins_error', {'error': '$e'}));
  }

  String _path(String id) => '${dir()}/$id.md';

  Future<void> _pass(int gen) async {
    final link = _link;
    if (link == null || gen != _gen) return;
    var (status, all) = await link.call('GET', '/pins/v1/all');
    if (gen != _gen) return;
    if (status != 200 || all is! Map) {
      log('pins_fetch', {'status': status});
      return;
    }
    if (all['store'] != _store) {
      log('pins_new_store', {'was': _store});
      _store = all['store'] as String?;
      _known.clear();
    }
    final items = <String, int>{
      if (all['items'] is Map)
        for (final e in (all['items'] as Map).entries)
          if (e.key is String && e.value is Map && (e.value as Map)['at'] is int) e.key as String: (e.value as Map)['at'] as int,
    };
    final gone = <String, int>{
      if (all['gone'] is Map)
        for (final e in (all['gone'] as Map).entries)
          if (e.key is String && e.value is int) e.key as String: e.value as int,
    };
    final local = _scan();
    var pending = false;
    final added = <String>[], removed = <String>[];
    for (final id in {...local.keys, ...items.keys, ...gone.keys, ..._known.keys}) {
      final l = local[id], k = _known[id], s = items[id], g = gone[id];
      if (l != null && (k == null || l > k)) {
        // New or changed here.
        if (g != null && g >= l && k != null) {
          // Deleted elsewhere after this copy: goes.
          _delete(id, removed);
          _known.remove(id);
          continue;
        }
        if (s != null && s > l) {
          // The service's copy was written after this one: it wins.
          if (await _fetch(link, id, added)) _known[id] = s;
          continue;
        }
        final text = _read(id);
        if (text == null) continue;
        final at = max(l, max(s ?? 0, g ?? 0) + (s != null || g != null ? 1 : 0));
        final (st, _) = await link.call('PUT', '/pins/v1/item/${Uri.encodeComponent(id)}', body: {'at': at, 'text': text});
        if (gen != _gen) return;
        log('pins_put', {'at': at, 'status': st});
        if (st == 204) {
          _known[id] = l; // the file's own time, so it reads as in step next scan
        } else if (st != 409) {
          pending = true;
        }
      } else if (l == null && k != null) {
        // Removed here.
        if (s != null && s > k) {
          if (await _fetch(link, id, added)) _known[id] = s; // changed elsewhere after: comes back
          continue;
        }
        final at = max(clock().millisecondsSinceEpoch, max(s ?? 0, k) + 1);
        final (st, _) = await link.call('DELETE', '/pins/v1/item/${Uri.encodeComponent(id)}', query: {'at': '$at'});
        if (gen != _gen) return;
        log('pins_delete', {'status': st});
        if (st == 204 || st == 409) {
          _known.remove(id);
        } else {
          pending = true;
        }
      } else if (l != null && k != null && g != null && g > k) {
        _delete(id, removed);
        _known.remove(id);
      } else if (s != null && (k == null ? l == null : s > k)) {
        if (await _fetch(link, id, added)) _known[id] = s;
      }
    }
    _pendingSince = pending ? (_pendingSince ?? clock()) : null;
    _save();
    _notify();
    if (added.isNotEmpty || removed.isNotEmpty) onFiles?.call(added, removed);
  }

  String? _read(String id) {
    try {
      return File(_path(id)).readAsStringSync();
    } catch (_) {
      return null;
    }
  }

  void _delete(String id, List<String> removed) {
    try {
      File(_path(id)).deleteSync();
      removed.add(_path(id));
    } catch (_) {}
  }

  /// Writes the service's copy of [id]; its modified time becomes the item's `at`.
  Future<bool> _fetch(StateLink link, String id, List<String> added) async {
    final (st, j) = await link.call('GET', '/pins/v1/item/${Uri.encodeComponent(id)}');
    if (st != 200 || j is! Map || j['text'] is! String || j['at'] is! int) return false;
    try {
      Directory(dir()).createSync(recursive: true);
      final f = File(_path(id));
      final existed = f.existsSync();
      final tmp = File('${dir()}/.$id.md.tmp');
      tmp.writeAsStringSync(j['text'] as String);
      tmp.renameSync(f.path);
      f.setLastModifiedSync(DateTime.fromMillisecondsSinceEpoch(j['at'] as int));
      if (!existed) added.add(f.path);
      return true;
    } catch (e) {
      log('pins_write_failed', {'error': '$e'});
      return false;
    }
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  void _load() {
    try {
      final j = jsonDecode(File(_file).readAsStringSync());
      if (j is! Map) return;
      if (j['store'] is String) _store = j['store'] as String;
      final k = j['known'];
      if (k is Map) {
        k.forEach((id, at) {
          if (id is String && at is int) _known[id] = at;
        });
      }
    } catch (_) {}
  }

  void _save() {
    try {
      Directory(localDir).createSync(recursive: true);
      final tmp = File('$_file.tmp');
      tmp.writeAsStringSync(jsonEncode({'store': _store, 'known': _known}));
      tmp.renameSync(_file);
    } catch (_) {}
  }

  @override
  void dispose() {
    _disposed = true;
    _gen++;
    _timer?.cancel();
    super.dispose();
  }
}
