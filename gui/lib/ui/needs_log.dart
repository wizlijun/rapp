// 提醒日志 (needs-ignore spec §6): what 需要你 showed and what the person did with it, for a later assistant to learn
// from. One JSON line per event in `devices/<id>/needs-log/YYYY-MM-DD.jsonl`; kept for ever, never synced.
import 'dart:async';

import '../history/input_log.dart';
import '../history/record_id.dart';

class NeedsLog {
  NeedsLog({required this.dir, required this.enabled, required this.device, DateTime Function()? clock, void Function(String)? log})
      : _clock = clock ?? DateTime.now,
        _log = log ?? ((_) {});

  /// This device's `needs-log` folder; null while the id is unknown (nothing is written).
  final String? Function() dir;

  /// 「记下提醒和我的处理」.
  final bool Function() enabled;
  final String? Function() device;
  final DateTime Function() _clock;
  final void Function(String) _log;

  /// Every record as it is made, written or not (tests).
  void Function(Map<String, Object?> record)? onRecord;

  /// Appends one event: [ev] and its [fields] (null values left out).
  void add(String ev, Map<String, Object?> fields) {
    if (!enabled()) return;
    final at = _clock();
    final record = <String, Object?>{
      'v': 1,
      'id': newRecordId(at),
      'ts': isoWithOffset(at),
      'ev': ev,
      'from': device(),
      for (final e in fields.entries)
        if (e.value != null) e.key: e.value,
    };
    onRecord?.call(record);
    final d = dir();
    if (d == null) return;
    unawaited(InputLog(() => d).append(record, at).catchError((Object e) => _log('rapp: 提醒日志没有写上：$e')));
  }
}
