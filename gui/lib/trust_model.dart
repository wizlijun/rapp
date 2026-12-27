// 「放行」 (exec-permission spec §4.3, §4.9): what is open for a device's Host Agent terminal, the 4 classes, and the
// audit lines of the last days. This machine's are read and written here, in its data directory: the local IPC is not
// asked, as the Host's own harness can reach it. Another device's come through the hub (`trust`, `set_trust`), which
// that device answers only to a key-trusted one.
import 'dart:convert';
import 'dart:io';

import 'data_dir.dart' show writePrivate;
import 'hub_client.dart';
import 'l10n/root/root_now.dart';

/// The 4 classes opened as one, with what the page calls them (in the language the app shows now).
List<(String, String)> get trustBuiltin => [
      ('read-only', rootNow.trustReadOnly),
      ('read-file', rootNow.trustReadFile),
      ('write-in-dir', rootNow.trustWriteInDir),
      ('trust-dir', rootNow.trustTrustDir),
    ];

/// The `device` of what rApp opened by default (rapp-net `trust::DEFAULT_DEVICE`).
const trustDefaultDevice = 'rapp';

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

/// A rule of approve-tier (approve-tier spec §3.5, §3.8): a person let an AI tool's questions of [kind] through beyond once,
/// in one session ([session], of the terminal [term] called [termName]) or in the project at [project].
class ApproveRule {
  const ApproveRule(this.id, this.scope, this.kind, {this.project = '', this.term, this.termName, this.since = 0, this.device = '', this.text});
  final String id, scope, kind, project, device;
  final String? term, termName, text;

  /// Unix seconds.
  final int since;

  bool get session => scope == 'session';

  /// The project's directory name, as the card says it.
  String get projectName {
    final parts = project.split(RegExp(r'[/\\]')).where((p) => p.isNotEmpty);
    return parts.isEmpty ? project : parts.last;
  }

  static ApproveRule? parse(Object? v) {
    if (v is! Map || v['id'] is! String || v['kind'] is! String || !const {'session', 'project'}.contains(v['scope'])) return null;
    String? s(Object? x) => x is String && x.isNotEmpty ? x : null;
    return ApproveRule(v['id'] as String, v['scope'] as String, v['kind'] as String,
        project: s(v['project']) ?? '',
        term: s(v['term']),
        termName: s(v['term_name']),
        since: v['since'] is int ? v['since'] as int : 0,
        device: s(v['device']) ?? '',
        text: s(v['text']));
  }
}

/// One line of the audit record.
class AuditLine {
  const AuditLine(this.ts, this.via, this.who, this.decision,
      {this.kinds = const [],
      this.never,
      this.text,
      this.caller,
      this.target,
      this.device,
      this.said,
      this.note,
      this.of,
      this.by = const [],
      this.host,
      this.callerName,
      this.targetName});
  final int ts;
  final String via, who, decision;
  final List<String> kinds;
  final String? never, text, caller, target, device, said, note;

  /// The line this one marks (a regret), in ms.
  final int? of;

  /// What was open that let an `open` line through (`read-only`, `touch`).
  final List<String> by;

  /// Whether the Host was in it; null on a line from before (then [callerName], [targetName] tell, spec §5.0).
  final bool? host;

  /// The terminals' own names only (not their ids).
  final String? callerName, targetName;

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
        note: s(v['note']),
        of: v['of'] is int ? v['of'] as int : null,
        by: [for (final k in (v['by'] is List ? v['by'] as List : const [])) if (k is String) k],
        host: v['host'] is bool ? v['host'] as bool : null,
        callerName: v['caller'] is Map ? s((v['caller'] as Map)['name']) : null,
        targetName: v['target'] is Map ? s((v['target'] as Map)['name']) : null);
  }
}

/// The decisions the proposals are counted from (spec §5.2), as the service's `seen` holds them.
const trustSeen = {'allowed_once', 'denied', 'closed', 'regretted', 'declined'};

/// How many times a person allowed a kind for the Host, with no no in between, before the page proposes it.
const proposeAfter = 5;

/// A kind the page proposes to hand to the Host: allowed [count] times since it was last reset, the last at [lastTs].
class TrustProposal {
  const TrustProposal(this.kind, {this.text, required this.count, required this.lastTs});
  final String kind;

  /// A literal kind's line, from the latest time.
  final String? text;
  final int count, lastTs;
}

/// A question that said nothing of itself: the literal kind of the empty line, every such question.
const _emptyLiteral = 'lit:e3b0c44298fc1c14';

/// The proposals (spec §5.1) from [seen] (in any order), newest first: each kind allowed once by a person for the
/// Host at least [n] times since its last reset (a person's no for the Host, or a close, regret or decline on the
/// page). What is [open], always asked, or a literal kind without its line is never proposed. A line from before the
/// `host` mark counts when its caller or target is called [hostName].
List<TrustProposal> trustProposals(List<AuditLine> seen, List<TrustOpen> open, {required int n, String? hostName}) {
  bool forHost(AuditLine l) => l.host ?? (hostName != null && (l.callerName == hostName || l.targetName == hostName));
  // Pages give newest first: turned oldest first, so the stable sort keeps lines of the same ms in written order.
  final lines = seen.length > 1 && seen.first.ts > seen.last.ts ? seen.reversed.toList() : seen;
  final order = [for (var i = 0; i < lines.length; i++) i]
    ..sort((a, b) => lines[a].ts != lines[b].ts ? lines[a].ts.compareTo(lines[b].ts) : a.compareTo(b));
  final count = <String, int>{}, last = <String, int>{}, text = <String, String?>{};
  for (final i in order) {
    final l = lines[i];
    final person = l.who == 'person' && forHost(l);
    if (person && l.decision == 'allowed_once' && l.never == null) {
      for (final k in l.kinds) {
        count[k] = (count[k] ?? 0) + 1;
        last[k] = l.ts;
        text[k] = l.text;
      }
    } else if ((person && l.decision == 'denied') ||
        (l.via == 'trust' && const {'closed', 'regretted', 'declined'}.contains(l.decision))) {
      for (final k in l.kinds) {
        count.remove(k);
      }
    }
  }
  final out = <TrustProposal>[
    for (final MapEntry(key: k, value: c) in count.entries)
      if (c >= n && !open.any((o) => o.kind == k) && k != _emptyLiteral)
        if (!k.startsWith('lit:'))
          TrustProposal(k, count: c, lastTs: last[k]!)
        else if (text[k] case final t? when t.trim().isNotEmpty)
          TrustProposal(k, text: t, count: c, lastTs: last[k]!),
  ];
  return out..sort((a, b) => b.lastTs.compareTo(a.lastTs));
}

/// This machine's Host component's terminal name, from the service's components list; null without a Host component.
String? hostComponentName(List<Map<String, dynamic>>? components) {
  final host = components?.where((c) => c['id'] == 'host').firstOrNull;
  if (host == null) return null;
  final config = host['config'];
  final name = config is Map ? config['name'] : null;
  return name is String && name.isNotEmpty ? name : 'host';
}

/// The page as a device gave it.
class TrustView {
  const TrustView(
      {this.open = const [],
      this.recent = const [],
      this.seen,
      this.hostName,
      this.why,
      this.unsupported = false,
      this.failed,
      this.approve = const [],
      this.approveWhy});
  final List<TrustOpen> open;

  /// What a person let AI tools' questions through for beyond once (approve-tier spec §3.8); empty from an old device.
  final List<ApproveRule> approve;

  /// Why there are none: `approve.json` could not be read.
  final String? approveWhy;

  /// Newest first.
  final List<AuditLine> recent;

  /// The answers of the last 30 days, newest first, to count proposals from; null from a device too old for them.
  final List<AuditLine>? seen;

  /// The device's Host component's terminal name, to tell lines from before the `host` mark.
  final String? hostName;

  /// The device takes 「不用」 and 「这次不该放」.
  bool get canMark => seen != null;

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
        seen: page['seen'] is List ? [for (final l in page['seen'] as List) ?AuditLine.parse(l)] : null,
        hostName: page['host_name'] is String ? page['host_name'] as String : null,
        why: page['why'] is String ? page['why'] as String : null,
        approve: [for (final r in (page['approve'] as List? ?? const [])) ?ApproveRule.parse(r)],
        approveWhy: page['approve_why'] is String ? page['approve_why'] as String : null,
      );
}

/// Where a device's page comes from and where a change goes.
abstract class TrustSource {
  String get deviceName;
  Future<TrustView> load();

  /// Opens or closes [kind]; [text]: a literal kind's own line.
  Future<TrustView> set(String kind, {required bool open, String? text});

  /// 「不用」: [kind] is not opened, and counts from 0 again.
  Future<TrustView> decline(String kind, {String? text});

  /// 「这次不该放」 on [line] (spec §5.3): the opened items that let an `open` line, or the Host's `allowed_once`
  /// answer, through are closed (an old one without `by`: those of its kinds that are open; a person's
  /// `allowed_once` closes nothing), then each of its kinds is marked `regretted` and counts from 0 again.
  Future<TrustView> regret(AuditLine line);
}

/// A source that can take a rule of approve-tier away (approve-tier spec §3.8).
abstract interface class ApproveRevoker {
  /// Takes the rule [id] away; the page as it is then.
  Future<TrustView> revokeApprove(String id);
}

/// Takes the rule [id] of [source] away, where the source can; else the page as it is.
Future<TrustView> revokeApprove(TrustSource source, String id) =>
    switch (source) { ApproveRevoker r => r.revokeApprove(id), _ => source.load() };

/// Whether [line] was let through by what is open: an `open` line, or the Host's answer to a question (`term`,
/// `allowed_once`), which it may give only when the kind is open.
bool _letThrough(AuditLine line) => line.decision == 'open' || (line.who == 'term' && line.decision == 'allowed_once');

/// What a regret of [line] means to close (spec §5.3): what let it through, its `by`; a line without one, its kinds.
/// Closing what is not open changes nothing, here or in the service.
List<String> regretCloses(AuditLine line) => !_letThrough(line) ? const [] : (line.by.isNotEmpty ? line.by : line.kinds);

String? _litText(String kind, AuditLine line) => kind.startsWith('lit:') ? line.text : null;

/// Whether [kind] may be opened (§4.3): a class, or a kind of a line lately that was not always asked; a literal one
/// with its own line.
bool mayOpen(String kind, List<AuditLine> seen, {String? text}) =>
    trustBuiltin.any((b) => b.$1 == kind) ||
    seen.any((l) =>
        l.never == null && l.kinds.contains(kind) && (!kind.startsWith('lit:') || (text != null && text.trim().isNotEmpty && l.text == text)));

/// This machine's: its `local/trust.json` and `local/audit/`, as rapp-service and rapp-term write them.
class LocalTrustSource implements TrustSource, ApproveRevoker {
  LocalTrustSource(this.localDir, {required this.deviceName, required this.deviceId, this._hostName, DateTime Function()? now})
      : _now = now ?? DateTime.now;
  final String localDir, deviceId;
  @override
  final String deviceName;
  final DateTime Function() _now;

  /// The Host component's terminal name as it is now ([hostComponentName]).
  final String? Function()? _hostName;

  String get _trust => '$localDir/trust.json';
  String get _approve => '$localDir/approve.json';

  /// The rules of `approve.json`, as rapp-term and rapp-service write it; and why there are none when it cannot be used.
  (List<ApproveRule>, String?) _rules() {
    final f = File(_approve);
    if (!f.existsSync()) return (const [], null);
    try {
      final v = jsonDecode(f.readAsStringSync());
      if (v is! Map || (v['rules'] != null && v['rules'] is! List)) return (const [], rootNow.trustBadFormat);
      return ([for (final r in (v['rules'] as List? ?? const [])) ?ApproveRule.parse(r)], null);
    } catch (_) {
      return (const [], rootNow.trustUnreadable);
    }
  }

  /// Takes the rule [id] away from `approve.json`, with a line, as rapp-service does (approve-tier spec §3.8). Only what
  /// this app reads as rules is written back: a rule of a scope it does not know is left out, as the device reads it.
  @override
  Future<TrustView> revokeApprove(String id) async {
    final f = File(_approve);
    List<Object?> all;
    try {
      final v = jsonDecode(f.readAsStringSync());
      all = v is Map && v['rules'] is List ? List<Object?>.from(v['rules'] as List) : const [];
    } catch (_) {
      return load();
    }
    final gone = [for (final r in all) if (r is Map && r['id'] == id) ApproveRule.parse(r)].nonNulls.firstOrNull;
    if (gone == null) return load();
    final keep = [for (final r in all) if (!(r is Map && r['id'] == id)) r];
    writePrivate(_approve, utf8.encode(const JsonEncoder.withIndent('  ').convert({'version': 1, 'rules': keep})));
    final t = _now();
    _append(t, {
      'ts': t.millisecondsSinceEpoch,
      'via': 'approve',
      'who': 'person',
      'device': deviceId,
      if (gone.term != null) 'target': {'id': gone.term, 'name': ?gone.termName, 'cwd': gone.project},
      'kind': [gone.kind],
      'text': ?gone.text,
      'decision': 'closed',
      'by': [gone.id],
    });
    return load();
  }

  /// Adds [line] to the day's audit file of [t].
  void _append(DateTime t, Map<String, Object?> line) {
    final s = jsonEncode(line);
    final f = File(_day(t));
    if (f.existsSync()) {
      f.writeAsStringSync('$s\n', mode: FileMode.append, flush: true);
    } else {
      writePrivate(f.path, utf8.encode('$s\n'));
    }
  }
  String _day(DateTime d) =>
      '$localDir/audit/${d.year.toString().padLeft(4, '0')}-${d.month.toString().padLeft(2, '0')}-${d.day.toString().padLeft(2, '0')}.jsonl';

  (List<TrustOpen>, String?) _open() {
    final f = File(_trust);
    if (!f.existsSync()) return (const [], null);
    try {
      final v = jsonDecode(f.readAsStringSync());
      if (v is! Map || (v['open'] != null && v['open'] is! List)) return (const [], rootNow.trustBadFormat);
      return ([for (final o in (v['open'] as List? ?? const [])) ?TrustOpen.parse(o)], null);
    } catch (_) {
      return (const [], rootNow.trustUnreadable);
    }
  }

  /// Which defaults the file has had added (rapp-net `trust::add_defaults`), kept by every write so that a default
  /// closed here is not added again.
  int _defaults() {
    try {
      final v = jsonDecode(File(_trust).readAsStringSync());
      return v is Map && v['defaults'] is int ? v['defaults'] as int : 0;
    } catch (_) {
      return 0;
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
    final (rules, approveWhy) = _rules();
    return TrustView(
        open: open,
        recent: _lines(7).take(200).toList(),
        seen: _lines(30).where((l) => trustSeen.contains(l.decision)).take(2000).toList(),
        hostName: _hostName?.call(),
        why: why,
        approve: rules,
        approveWhy: approveWhy);
  }

  @override
  Future<TrustView> set(String kind, {required bool open, String? text}) async {
    if (open && !mayOpen(kind, _lines(30), text: text)) throw StateError(rootNow.trustNotSeen);
    _set(kind, open: open, text: text);
    return load();
  }

  @override
  Future<TrustView> decline(String kind, {String? text}) async {
    _note(kind, 'declined', text: text);
    return load();
  }

  @override
  Future<TrustView> regret(AuditLine line) async {
    for (final k in regretCloses(line)) {
      _set(k, open: false, text: _litText(k, line));
    }
    for (final k in line.kinds) {
      _note(k, 'regretted', text: _litText(k, line), of: line.ts);
    }
    return load();
  }

  /// Opens or closes [kind] in `trust.json`, with its line when it changed.
  void _set(String kind, {required bool open, String? text}) {
    final (now, _) = _open();
    if (open == now.any((o) => o.kind == kind)) return;
    final t = _now();
    final next = open
        ? [...now, TrustOpen(kind, since: t.millisecondsSinceEpoch ~/ 1000, device: deviceId, text: text)]
        : [for (final o in now) if (o.kind != kind) o];
    writePrivate(
        _trust,
        utf8.encode(const JsonEncoder.withIndent('  ')
            .convert({'version': 1, 'defaults': _defaults(), 'open': [for (final o in next) o.toJson()]})));
    _note(kind, open ? 'opened' : 'closed', text: text);
  }

  /// A person's line from the page, as rapp-service writes it.
  void _note(String kind, String decision, {String? text, int? of}) {
    final t = _now();
    final line = jsonEncode({
      'ts': t.millisecondsSinceEpoch,
      'via': 'trust',
      'who': 'person',
      'device': deviceId,
      'kind': [kind],
      'text': ?text,
      'decision': decision,
      'of': ?of,
    });
    final f = File(_day(t));
    if (f.existsSync()) {
      f.writeAsStringSync('$line\n', mode: FileMode.append, flush: true);
    } else {
      writePrivate(f.path, utf8.encode('$line\n'));
    }
  }
}

/// Another device's, through the hub.
class HubTrustSource implements TrustSource, ApproveRevoker {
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

  @override
  Future<TrustView> revokeApprove(String rule) => hub.setApprove(id, rule);

  // A mark always goes with open:false: a device too old for marks then at most closes the kind, never opens it.
  @override
  Future<TrustView> decline(String kind, {String? text}) => hub.setTrust(id, kind, open: false, text: text, mark: 'decline');

  /// A step the device did not take (`{"ok":false}`, too old) ends the regret there, and is what it gives.
  @override
  Future<TrustView> regret(AuditLine line) async {
    TrustView? v;
    for (final k in regretCloses(line)) {
      v = await hub.setTrust(id, k, open: false, text: _litText(k, line));
      if (v.failed != null || v.unsupported) return v;
    }
    for (final k in line.kinds) {
      v = await hub.setTrust(id, k, open: false, text: _litText(k, line), mark: 'regret', of: line.ts);
      if (v.failed != null || v.unsupported) return v;
    }
    return v ?? await load();
  }
}
