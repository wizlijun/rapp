// 能力目录 (who-directory spec §7.6): the center service's `who` table, read whole (`GET /who/v1/all`) when the link
// comes and again at each `who.changed` / `who.seen` push, for the read-only directory page. Not kept on disk: with no
// service the page says so rather than show an old copy (the copy is the CLI's). Not in the 同步 list: nothing here is
// this device's to send.
import 'dart:async';

import 'center_part.dart';
import 'state_link.dart';
import 'sync_log.dart';

class WhoDir extends CenterPart {
  WhoDir({SyncLog? log, this.clock = DateTime.now}) : log = log ?? SyncLog(null);

  final SyncLog log;
  final DateTime Function() clock;

  StateLink? _link;
  bool _attached = false, _supported = true, _failed = false, _none = false;
  int _gen = 0;

  /// The generation a read is waiting to start for: a second push meanwhile adds none.
  int? _queued;
  Future<void> _chain = Future.value();
  bool _disposed = false;

  /// The last table read (`{"store","seq","entries","seen"}`); null before the first read, with no service, and after a
  /// read that failed.
  Map<String, Object?>? all;

  /// When [all] was read.
  DateTime? at;

  /// Connected to a service and its last read did not fail.
  bool get reachable => _attached && !_failed;

  /// Detached because no center service is in use (none set, or switched off), not because it cannot be reached.
  bool get noCenter => !_attached && _none;

  /// The connected service has the directory; true while it is not known (no service).
  bool get supported => !_attached || _supported;

  /// Done when the reads queued so far are.
  Future<void> get settled => _chain;

  @override
  List<SyncItem> get items => const [];

  @override
  Future<void> attach(StateLink link) async {
    final gen = ++_gen;
    _attached = true;
    _failed = false;
    _none = false;
    _supported = link.who;
    _link = link.who ? link : null;
    if (_link == null) all = at = null;
    _notify();
    if (_link == null) return;
    _queue(gen);
    await _chain;
  }

  @override
  void detach({required bool reachable}) {
    _gen++;
    _link = null;
    _attached = false;
    _none = reachable;
    all = at = null;
    _notify();
  }

  @override
  void suspend() {
    _gen++;
    _link = null;
  }

  @override
  void onPush(Map<String, Object?> e) {
    final w = e['what'];
    if ((w == 'who.changed' || w == 'who.seen') && _link != null) _queue(_gen);
  }

  void _queue(int gen) {
    if (_queued == gen) return;
    _queued = gen;
    _chain = _chain.then((_) {
      if (_queued == gen) _queued = null;
      return _read(gen);
    }).catchError((Object e) => log('who_error', {'error': '$e'}));
  }

  Future<void> _read(int gen) async {
    final link = _link;
    if (link == null || gen != _gen) return;
    (int, Object?) reply;
    try {
      reply = await link.call('GET', '/who/v1/all');
    } catch (_) {
      reply = (0, null);
    }
    if (gen != _gen) return;
    final (st, j) = reply;
    if (st == 200 && j is Map) {
      all = j.cast<String, Object?>();
      at = clock();
      _failed = false;
    } else {
      log('who_fetch', {'status': st});
      all = at = null;
      _failed = true;
    }
    _notify();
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
