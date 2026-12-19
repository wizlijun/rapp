// The 日志 screen's data: query, reply types and the Chinese wording of a row.
import 'dart:convert';

import 'access_log.dart';
import 'l10n/root/root_now.dart';

enum LogKind {
  unreachable,
  refused,
  fault;

  String get wire => name;
  static LogKind? parse(Object? s) {
    for (final k in values) {
      if (k.name == s) return k;
    }
    return null;
  }
}

class LogEntry {
  LogEntry({
    required this.src,
    required this.at,
    required this.raw,
    this.kind,
    this.repeat = 0,
    this.truncated = false,
    Map<String, dynamic>? fields,
  }) : fields = fields ?? _parse(raw);

  final String src, at, raw;
  final LogKind? kind;
  final int repeat;
  final bool truncated;

  /// `jsonDecode(raw)`; empty when it does not parse.
  final Map<String, dynamic> fields;

  factory LogEntry.fromJson(Map<String, dynamic> j) => LogEntry(
        src: '${j['src'] ?? ''}',
        at: '${j['at'] ?? ''}',
        raw: '${j['raw'] ?? ''}',
        kind: LogKind.parse(j['kind']),
        repeat: j['repeat'] is int ? j['repeat'] as int : 0,
        truncated: j['truncated'] == true,
      );

  static Map<String, dynamic> _parse(String raw) {
    try {
      final v = jsonDecode(raw);
      if (v is Map) return Map<String, dynamic>.from(v);
    } catch (_) {}
    return const {};
  }
}

class LogPage {
  const LogPage({
    required this.events,
    required this.more,
    this.gap = false,
    this.again = const [],
    this.older,
    this.newer,
    this.counts,
    this.latest,
    this.launchd,
  });

  final List<LogEntry> events;
  final bool more;

  /// An `after` poll was cut short: refresh in full.
  final bool gap;

  /// An `after` poll's rows sent before whose `repeat` grew: replace in place, never add.
  final List<LogEntry> again;
  final String? older, newer;
  final Map<LogKind, int>? counts;
  final Map<LogKind, LogEntry>? latest;
  final List<String>? launchd;

  factory LogPage.fromJson(Map<String, dynamic> j) {
    Map<LogKind, T>? byKind<T>(Object? m, T? Function(Object?) f) {
      if (m is! Map) return null;
      return {
        for (final k in LogKind.values)
          k: ?f(m[k.wire]),
      };
    }

    return LogPage(
      events: [for (final e in j['events'] as List? ?? const []) if (e is Map) LogEntry.fromJson(Map<String, dynamic>.from(e))],
      more: j['more'] == true,
      gap: j['gap'] == true,
      again: [for (final e in j['again'] as List? ?? const []) if (e is Map) LogEntry.fromJson(Map<String, dynamic>.from(e))],
      older: j['older'] as String?,
      newer: j['newer'] as String?,
      counts: byKind<int>(j['counts'], (v) => v is int ? v : null),
      latest: byKind<LogEntry>(j['latest'], (v) => v is Map ? LogEntry.fromJson(Map<String, dynamic>.from(v)) : null),
      launchd: j['launchd'] is List ? [for (final l in j['launchd'] as List) '$l'] : null,
    );
  }
}

class LogQuery {
  const LogQuery({
    this.before,
    this.after,
    this.around,
    this.q,
    this.problems = false,
    this.tailLaunchd = false,
    this.kind,
    this.src,
    this.limit,
  });

  final String? before, after, around, q;
  final bool problems, tailLaunchd;
  final LogKind? kind;
  final Set<String>? src;
  final int? limit;

  /// A new key must also be a field of Rust's `LogQuery` (rust/net/src/logq.rs): the hub parses the command
  /// into it, so any other key is dropped before it reaches this device or a peer.
  Map<String, dynamic> toJson() => {
        'before': ?before,
        'after': ?after,
        'around': ?around,
        'q': ?q,
        if (problems) 'problems': true,
        if (tailLaunchd) 'tail_launchd': true,
        if (kind != null) 'kind': kind!.wire,
        if (src != null) 'src': src!.toList(),
        'limit': ?limit,
      };
}

class LogLine {
  const LogLine({required this.time, required this.summary, required this.warn, required this.fields});

  /// Local time: `HH:mm:ss` today, otherwise `MM-dd HH:mm:ss`.
  final String time, summary;
  final bool warn;
  final List<(String, String)> fields;
}

String? _name(String k) => switch (k) {
      'peer' => rootNow.logViewFieldPeer,
      'path' => rootNow.logViewFieldPath,
      'reason' => rootNow.logViewFieldReason,
      'sid' => rootNow.logViewFieldSession,
      'secs' => rootNow.logViewFieldDuration,
      'id' => rootNow.logViewFieldDevice,
      'name' => rootNow.logViewFieldName,
      'result' => rootNow.logViewFieldResult,
      'error' => rootNow.logViewFieldError,
      'msg' => rootNow.logViewFieldMessage,
      _ => null,
    };

String _two(int n) => n.toString().padLeft(2, '0');

String _time(String ts, DateTime now) {
  final t = DateTime.tryParse(ts)?.toLocal();
  if (t == null) return '';
  final hms = '${_two(t.hour)}:${_two(t.minute)}:${_two(t.second)}';
  if (t.year == now.year && t.month == now.month && t.day == now.day) return hms;
  return '${_two(t.month)}-${_two(t.day)} $hms';
}

LogLine logLine(LogEntry e, {DateTime? now, String? Function(String id)? nameOf}) {
  final f = e.fields;
  String s(String k) => f[k] == null ? '' : '${f[k]}';
  String dev() {
    final id = s('id');
    return (id.isEmpty ? null : nameOf?.call(id)) ?? id;
  }

  String join(Iterable<String> parts) => parts.where((p) => p.isNotEmpty).join(' · ');
  String head(String w, Iterable<String> rest) {
    final r = join(rest);
    return r.isEmpty ? w : '$w $r';
  }

  final ev = s('ev');
  var summary = switch (ev) {
    _ when f.isEmpty => e.raw,
    'auth_fail' || 'rejected' => head(rootNow.logViewRefused, [s('peer'), s('reason')]),
    'map_refused' => head(rootNow.logViewMapRefused, [
        dev(),
        s('port').isEmpty ? (s('local').isEmpty ? '' : rootNow.logViewLocalPort(s('local'))) : rootNow.logViewPort(s('port')),
        s('reason'),
      ]),
    'forward_refused' => head(rootNow.logViewForwardRefused, [s('peer'), s('reason')]),
    'relay_revoked' => rootNow.logViewRelayRevoked,
    'request' => s('result') == 'ok'
        ? head(rootNow.logViewRequest, [s('peer'), s('op'), s('app')])
        : head(rootNow.logViewRequestFailed, [s('peer'), s('op'), s('result')]),
    'trust' => head(s('result') == 'refused' ? rootNow.logViewTrustRefused : rootNow.logViewTrust, [dev().isEmpty ? s('peer') : dev(), s('reason')]),
    'route' => head(rootNow.logViewRouteFailed, [dev(), pathWords[s('path')] ?? s('path'), s('result').isEmpty ? s('reason') : s('result')]),
    'relay' => head(rootNow.logViewRelay, [s('state') == 'error' ? rootNow.logViewRelayError : s('state'), s('error')]),
    // A start's result is 开始 again: only the end says one (i18n spec §1.4 D7).
    'session_start' || 'session_end' => head(ev == 'session_start' ? rootNow.logViewSessionStart : rootNow.logViewSessionEnd, [
        s('peer'),
        if (ev == 'session_end') historyRow(f).result,
      ]),
    'input_blocked' ||
    'unlock' ||
    'auto_lock' ||
    'auto_lock_failed' ||
    'no_lock_set' ||
    'no_lock_refused' ||
    'no_lock_hold_failed' =>
      historyRow(f).result,
    'term_inputs' => head(rootNow.logViewTermInputs, [
        if (s('inputs').isNotEmpty) int.tryParse(s('inputs')) == null ? s('inputs') : rootNow.logViewTimes(int.parse(s('inputs'))),
      ]),
    'service_start' => rootNow.logViewServiceStart,
    'service_stop' => rootNow.logViewServiceStop,
    'update_check' => switch (s('result')) {
        'available' => head(rootNow.logViewUpdateCheck, [rootNow.logViewUpdateAvailable, s('latest')]),
        'up_to_date' => head(rootNow.logViewUpdateCheck, [rootNow.logViewUpToDate, s('latest')]),
        'failed' => head(rootNow.logViewUpdateCheckFailed, [s('reason')]),
        _ => head(rootNow.logViewUpdateCheck, [s('result'), s('reason')]),
      },
    'update_failed' => head(rootNow.logViewUpdateFailed, [s('stage'), s('reason')]),
    'update_applied' => head(rootNow.logViewUpdateApplied, [s('from').isEmpty && s('to').isEmpty ? '' : '${s('from')} → ${s('to')}']),
    'presence' => f['online'] == false || s('state') == 'offline'
        ? rootNow.logViewOffline(dev().isEmpty ? s('name') : dev())
        : rootNow.logViewOnline(dev().isEmpty ? s('name') : dev()),
    'opened' => head(rootNow.logViewOpened, [s('host_name').isEmpty ? dev() : s('host_name'), s('app'), pathWords[s('path')] ?? s('path')]),
    'closed' => head(rootNow.logViewClosed, [dev(), s('app'), s('reason')]),
    'worker_exit' => head(rootNow.logViewWorkerExit, [
        s('app'),
        s('reason'),
        if (f['code'] is num && f['code'] != 0) rootNow.logViewExitCode('${f['code']}'),
      ]),
    final other => join([other, s('msg')]),
  };
  if (e.repeat > 0) summary += rootNow.logViewRepeated(e.repeat);

  final lvl = s('lvl');
  final warn = e.kind != null || lvl == 'warn' || lvl == 'error';
  return LogLine(
    time: _time(s('ts'), now ?? DateTime.now()),
    summary: summary,
    warn: warn,
    fields: [
      for (final k in f.keys)
        if (k != 'ts' && k != 'ev' && k != 'lvl')
          (
            _name(k) ?? k,
            switch (k) {
              'path' => pathWords[s(k)] ?? s(k),
              'secs' when f[k] is int => rootNow.logViewSecs(f[k] as int),
              _ => s(k),
            }
          ),
    ],
  );
}
