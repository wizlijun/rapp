// The sync log (sync spec §7.4): one JSON line per step of every sync with the center service, so a sync that keeps
// failing shows. Names, times, counts and status codes only; never contents (phrases, titles, records, rule text).
import 'dart:convert';
import 'dart:io';

class SyncLog {
  /// [dir] null: nothing is written (tests, no data dir). The file is `<dir>/sync.log`; past [limit] bytes it moves
  /// to `sync.log.1` (one old file kept).
  SyncLog(this.dir, {this.limit = 1 << 20, DateTime Function()? clock}) : _clock = clock ?? DateTime.now;

  final String? dir;
  final int limit;
  final DateTime Function() _clock;

  /// The last lines, newest last, for the settings page and tests.
  final recent = <String>[];

  void call(String event, [Map<String, Object?> fields = const {}]) {
    final line = jsonEncode({'at': _clock().toUtc().toIso8601String(), 'event': event, ...fields});
    recent.add(line);
    if (recent.length > 200) recent.removeAt(0);
    final d = dir;
    if (d == null) return;
    try {
      Directory(d).createSync(recursive: true);
      final f = File('$d/sync.log');
      if (f.existsSync() && f.lengthSync() > limit) f.renameSync('$d/sync.log.1');
      f.writeAsStringSync('$line\n', mode: FileMode.append, flush: false);
    } catch (_) {}
  }
}
