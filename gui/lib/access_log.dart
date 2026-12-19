// 访问记录 (observability spec §6): one `history` event as a display row.
import 'l10n/root/root_now.dart';

/// Path words shared with the 日志 screen.
Map<String, String> get pathWords =>
    {'lan': rootNow.accessLogPathLan, 'direct': rootNow.accessLogPathDirect, 'relay': rootNow.accessLogPathRelay};

class HistoryRow {
  const HistoryRow({
    required this.time,
    required this.who,
    required this.path,
    required this.app,
    required this.duration,
    required this.result,
    required this.warn,
  });

  /// Local time, `MM-dd HH:mm:ss`.
  final String time;

  /// `name（自称）· addr`, or just the address when B sent no name.
  final String who;
  final String path;
  final String app;
  final String duration;
  final String result;

  /// Refused (auth_fail, rejected, failed request): shown in the warning colour.
  final bool warn;
}

HistoryRow historyRow(Map<String, dynamic> ev) {
  String s(String k) => ev[k] is String ? ev[k] as String : '';
  final peer = s('peer'), name = s('name');
  final (result, warn) = switch (s('ev')) {
    'session_start' => (rootNow.accessLogStarted, false),
    'session_end' => (s('reason') == 'taken over' ? (s('by').isEmpty ? rootNow.accessLogTakenOverByOther : rootNow.accessLogTakenOverBy(s('by'))) : _endReason(s('reason')), false),
    'input_blocked' => (
      s('by') == 'elevated'
          ? rootNow.accessLogElevated
          : rootNow.accessLogInputBlocked(s('by').isEmpty ? rootNow.accessLogAnotherDevice : s('by')),
      false,
    ),
    'auth_fail' => (rootNow.accessLogRefused(s('reason')), true),
    'request' => (rootNow.accessLogFailed(s('result')), true),
    // The host turned the session away (busy, version mismatch, bad token).
    'rejected' => (rootNow.accessLogRefused(s('reason')), true),
    'unlock' => (rootNow.accessLogUnlock, false),
    'auto_lock' => (rootNow.accessLogAutoLock, false),
    'auto_lock_failed' => (rootNow.accessLogAutoLockFailed(s('error')), true),
    'no_lock_set' => (ev['on'] == true ? rootNow.accessLogNoLockOn : rootNow.accessLogNoLockOff, false),
    'no_lock_refused' => (rootNow.accessLogNoLockRefused(s('reason')), true),
    'no_lock_hold_failed' => (rootNow.accessLogNoLockHoldFailed(s('stderr')), true),
    final other => (other, false),
  };
  return HistoryRow(
    time: _localTime(s('ts')),
    who: name.isEmpty ? peer : rootNow.accessLogWhoNamed(name, peer),
    path: pathWords[s('path')] ?? s('path'),
    app: s('op') == 'list_apps' ? rootNow.accessLogListApps : _appWord(s('app')),
    duration: ev['secs'] is int ? _duration(ev['secs'] as int) : '',
    result: result,
    warn: warn,
  );
}

String _appWord(String app) => app == 'desktop:'
    ? rootNow.accessLogDesktop
    : app.startsWith('desktop:')
        ? rootNow.accessLogDesktopOther
        : app;

String _endReason(String reason) => switch (reason) {
      'closed' => rootNow.accessLogEnded,
      'kicked' => rootNow.accessLogKicked,
      _ => rootNow.accessLogDropped(reason),
    };

String _two(int n) => n.toString().padLeft(2, '0');

String _localTime(String ts) {
  final t = DateTime.tryParse(ts)?.toLocal();
  if (t == null) return '';
  return '${_two(t.month)}-${_two(t.day)} ${_two(t.hour)}:${_two(t.minute)}:${_two(t.second)}';
}

String _duration(int secs) {
  if (secs < 60) return rootNow.accessLogSecs(secs);
  if (secs < 3600) return rootNow.accessLogMinSecs(secs ~/ 60, _two(secs % 60));
  return rootNow.accessLogHourMins(secs ~/ 3600, _two(secs % 3600 ~/ 60));
}
