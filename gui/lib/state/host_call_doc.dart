// 它叫你 as the owner gave it last (Host settings spec §7): the default of 上岗's first step on every device. A synced
// document (`host-call`) like 常用语: `{"call", "set"}` (`set`: when the owner gave it, ms), kept on this device in
// `devices/<id>/host-call.json` as `{"at", "doc"}`.
import 'dart:convert';
import 'dart:io';

import '../l10n/root/root_now.dart';
import 'doc_sync.dart';

const hostCallFile = 'host-call.json';

class HostCallDoc extends SyncedDoc {
  /// [deviceDir] null: no device id yet, nothing written.
  HostCallDoc({required this.deviceDir, DateTime Function()? clock}) : _clock = clock ?? DateTime.now {
    _read();
  }

  String? Function() deviceDir;
  final DateTime Function() _clock;

  String? _call;
  int _set = 0;
  int _at = 0;

  /// Why the file could not be written (last try), or null.
  Object? saveError;

  @override
  String get name => 'host-call';
  @override
  String get label => rootNow.hostCallDocLabel;
  @override
  int get at => _at;
  @override
  Object? get data => {'call': _call, 'set': _set};

  /// The call given last (empty: the Host says 东家); null when none was given on any device yet.
  String? get call => _call;

  void _read() {
    _call = null;
    _set = _at = 0;
    final dir = deviceDir();
    if (dir == null) return;
    try {
      final j = jsonDecode(File('$dir/$hostCallFile').readAsStringSync());
      if (j is! Map || !readable(j['doc'])) return;
      _take(j['doc'] as Map);
      _at = j['at'] is int ? j['at'] as int : _set;
    } catch (_) {}
  }

  void _take(Map d) {
    _call = d['call'] as String?;
    _set = d['set'] is int ? d['set'] as int : 0;
  }

  /// After a relocate: read again.
  void reload() => _read();

  /// The owner gave [call] (the settings page or 上岗).
  void set(String call) {
    final c = call.trim();
    if (c == _call) return;
    _call = c;
    _set = _clock().millisecondsSinceEpoch;
    _at = stamp?.call() ?? _set;
    _write();
    onChange?.call();
  }

  void _write() {
    saveError = null;
    final dir = deviceDir();
    if (dir == null) return;
    try {
      Directory(dir).createSync(recursive: true);
      final tmp = File('$dir/$hostCallFile.tmp');
      tmp.writeAsStringSync(jsonEncode({'at': _at, 'doc': data}));
      tmp.renameSync('$dir/$hostCallFile');
    } catch (e) {
      saveError = e;
    }
  }

  @override
  void adopt(int at, Object? data) {
    if (!readable(data)) return;
    _take(data as Map);
    _at = at;
    _write();
  }

  /// The one given later; the same time: theirs, so both sides pick the same.
  @override
  Object? merge(Object? mine, Object? theirs, {required bool first}) {
    int setOf(Object? d) => d is Map && d['set'] is int ? d['set'] as int : 0;
    if (!readable(theirs)) return mine;
    if (!readable(mine)) return theirs;
    return setOf(mine) > setOf(theirs) ? mine : theirs;
  }

  @override
  bool readable(Object? data) => data is Map && (data['call'] == null || data['call'] is String);
}
