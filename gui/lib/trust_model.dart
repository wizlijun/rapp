// 「放行」 (exec-permission spec §4.3, §4.9): what is open for a device's Host Agent terminal, the 4 classes, and the
// audit lines of the last days. This machine's are read and written here, in its data directory: the local IPC is not
// asked, as the Host's own harness can reach it. Another device's come through the hub (`trust`, `set_trust`), which
// that device answers only to a key-trusted one.
import 'dart:convert';
import 'dart:io';

import 'data_dir.dart' show writePrivate;
import 'hub_client.dart';

/// The 4 classes opened as one, with what the page calls them.
const trustBuiltin = [
  ('read-only', '只看不改的命令'),
  ('read-file', '读文件'),
  ('write-in-dir', '在任务目录里写'),
  ('trust-dir', '信任任务目录'),
];

/// One kind that is open.
class TrustOpen {
  const TrustOpen(this.kind, {this.since = 0, this.device = '', this.text});
  final String kind, device;
  final int since;

  /// A literal kind's own line.
  final String? text;

  static TrustOpen? parse(Object? v) => v is Map && v['kind'] is String
      ? TrustOpen(v['kind'] as String,
          since: v['since'] is int ? v['since'] as int : 0,
          device: v['device'] is String ? v['device'] as String : '',
          text: v['text'] is String ? v['text'] as String : null)
      : null;

  Map<String, Object?> toJson() => {'kind': kind, 'since': since, 'device': device, 'text': ?text};
}

/// One line of the audit record.
class AuditLine {
  const AuditLine(this.ts, this.via, this.who, this.decision,
      {this.kinds = const [], this.never, this.text, this.caller, this.target, this.device, this.said, this.note});
  final int ts;
  final String via, who, decision;
  final List<String> kinds;
  final String? never, text, caller, target, device, said, note;

  static AuditLine? parse(Object? v) {
    if (v is! Map || v['ts'] is! int || v['decision'] is! String) return null;
    String? s(Object? x) => x is String && x.isNotEmpty ? x : null;
    String? term(Object? t) => t is Map ? s(t['name']) ?? s(t['id']) : null;
    return AuditLine(v['ts'] as int, s(v['via']) ?? '', s(v['who']) ?? '', v['decision'] as String,
        kinds: [for (final k in (v['kind'] as List? ?? const [])) if (k is String) k],
        never: s(v['never']),
        text: s(v['text']),
        caller: term(v['caller']),
        target: term(v['target']),
        device: s(v['device']),
        said: s(v['said']),
        note: s(v['note']));
  }
}

/// The page as a device gave it.
class TrustView {
  const TrustView({this.open = const [], this.recent = const [], this.why, this.unsupported = false, this.failed});
  final List<TrustOpen> open;

  /// Newest first.
  final List<AuditLine> recent;

  /// Why nothing is open: the record could not be read.
  final String? why;

  /// The device's rApp is too old for this page.
  final bool unsupported;

  /// It could not be asked (offline, refused).
  final String? failed;

  bool has(String kind) => open.any((o) => o.kind == kind);

  static TrustView parse(Map<String, Object?> page) => TrustView(
        open: [for (final o in (page['open'] as List? ?? const [])) ?TrustOpen.parse(o)],
        recent: [for (final l in (page['recent'] as List? ?? const [])) ?AuditLine.parse(l)],
        why: page['why'] is String ? page['why'] as String : null,
      );
}

/// Where a device's page comes from and where a change goes.
abstract class TrustSource {
  String get deviceName;
  Future<TrustView> load();

  /// Opens or closes [kind]; [text]: a literal kind's own line.
  Future<TrustView> set(String kind, {required bool open, String? text});
}

/// Whether [kind] may be opened (§4.3): a class, or a kind of a line lately that was not always asked; a literal one
/// with its own line.
bool mayOpen(String kind, List<AuditLine> seen, {String? text}) =>
    trustBuiltin.any((b) => b.$1 == kind) ||
    seen.any((l) =>
        l.never == null && l.kinds.contains(kind) && (!kind.startsWith('lit:') || (text != null && text.trim().isNotEmpty && l.text == text)));

/// This machine's: its `local/trust.json` and `local/audit/`, as rapp-service and rapp-term write them.
class LocalTrustSource implements TrustSource {
  LocalTrustSource(this.localDir, {required this.deviceName, required this.deviceId, DateTime Function()? now})
      : _now = now ?? DateTime.now;
  final String localDir, deviceId;
  @override
  final String deviceName;
  final DateTime Function() _now;

  String get _trust => '$localDir/trust.json';
  String _day(DateTime d) =>
      '$localDir/audit/${d.year.toString().padLeft(4, '0')}-${d.month.toString().padLeft(2, '0')}-${d.day.toString().padLeft(2, '0')}.jsonl';

  (List<TrustOpen>, String?) _open() {
    final f = File(_trust);
    if (!f.existsSync()) return (const [], null);
    try {
      final v = jsonDecode(f.readAsStringSync());
      if (v is! Map || (v['open'] != null && v['open'] is! List)) return (const [], '放行记录的格式不对，当作什么都没放开');
      return ([for (final o in (v['open'] as List? ?? const [])) ?TrustOpen.parse(o)], null);
    } catch (_) {
      return (const [], '放行记录读不了，当作什么都没放开');
    }
  }

  List<AuditLine> _lines(int days) {
    final out = <AuditLine>[];
    final today = _now();
    for (var back = 0; back < days; back++) {
      final f = File(_day(DateTime(today.year, today.month, today.day - back)));
      if (!f.existsSync()) continue;
      for (final l in f.readAsLinesSync()) {
        try {
          if (AuditLine.parse(jsonDecode(l)) case final a?) out.add(a);
        } catch (_) {}
      }
    }
    out.sort((a, b) => b.ts.compareTo(a.ts));
    return out;
  }

  @override
  Future<TrustView> load() async {
    final (open, why) = _open();
    return TrustView(open: open, recent: _lines(7).take(200).toList(), why: why);
  }

  @override
  Future<TrustView> set(String kind, {required bool open, String? text}) async {
    final (now, _) = _open();
    final has = now.any((o) => o.kind == kind);
    if (open && !mayOpen(kind, _lines(30), text: text)) throw StateError('这一类还没在记录里出现过，不能放开');
    if (open == has) return load();
    final t = _now();
    final next = open
        ? [...now, TrustOpen(kind, since: t.millisecondsSinceEpoch ~/ 1000, device: deviceId, text: text)]
        : [for (final o in now) if (o.kind != kind) o];
    writePrivate(_trust, utf8.encode(const JsonEncoder.withIndent('  ').convert({'version': 1, 'open': [for (final o in next) o.toJson()]})));
    final line = jsonEncode({
      'ts': t.millisecondsSinceEpoch,
      'via': 'trust',
      'who': 'person',
      'device': deviceId,
      'kind': [kind],
      'text': ?text,
      'decision': open ? 'opened' : 'closed',
    });
    final f = File(_day(t));
    if (f.existsSync()) {
      f.writeAsStringSync('$line\n', mode: FileMode.append, flush: true);
    } else {
      writePrivate(f.path, utf8.encode('$line\n'));
    }
    return load();
  }
}

/// Another device's, through the hub.
class HubTrustSource implements TrustSource {
  HubTrustSource(this.hub, this.id, {required this.deviceName});
  final HubClient hub;
  final String id;
  @override
  final String deviceName;

  @override
  Future<TrustView> load() async {
    try {
      return await hub.trust(id);
    } catch (e) {
      return TrustView(failed: '$e');
    }
  }

  @override
  Future<TrustView> set(String kind, {required bool open, String? text}) => hub.setTrust(id, kind, open: open, text: text);
}
