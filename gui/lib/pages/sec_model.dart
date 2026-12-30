// 安全巡检 (security patrol spec §6.1; plan 2026-12-30 「数据约定」): what the service's `sec_ls`, `sec_status`, `sec_show`
// and `sec_scan` say, read into plain objects. Nothing here talks to a device or draws anything. A field that is
// missing or of another type reads as empty, never as a failure: an older or newer service may leave one out.

/// The three levels, as the service writes them (`rapp_sec::finding::{HIGH, MEDIUM, LOW}`).
const secHigh = '高', secMedium = '中', secLow = '低';

/// 3 for 高, 2 for 中, 1 for 低, 0 for anything else.
int secRank(String level) => switch (level) { secHigh => 3, secMedium => 2, secLow => 1, _ => 0 };

/// A finding's states (`state`): 新 and 已看 are still open; 正常 and 已处理 are done.
const secNew = '新', secSeen = '已看', secNormal = '正常', secDone = '已处理';

String? _str(Object? v) => v is String && v.isNotEmpty ? v : null;
int _int(Object? v) => v is num ? v.toInt() : 0;
bool _bool(Object? v) => v == true;
Map<String, dynamic> _map(Object? v) => v is Map ? v.cast<String, dynamic>() : const {};
List<String> _strings(Object? v) => switch (v) {
      final List l => [for (final x in l) if (x is String) x],
      final String s => [s],
      _ => const [],
    };

/// A stored time (RFC 3339, UTC) as a local [DateTime]; null when it is not one.
DateTime? _time(Object? v) => v is String ? DateTime.tryParse(v)?.toLocal() : null;

/// Unix seconds as a local [DateTime]; null for none.
DateTime? _secs(Object? v) => v is num ? DateTime.fromMillisecondsSinceEpoch(v.toInt() * 1000) : null;

/// Who a finding is about (`subject`). [fp] is whole only on this machine's pages, for the revoke line.
class SecSubject {
  const SecSubject({this.id, this.name, this.fp8, this.fp, this.mine = false});
  factory SecSubject.fromJson(Object? v) {
    final m = _map(v);
    return SecSubject(id: _str(m['id']), name: _str(m['name']), fp8: _str(m['fp8']), fp: _str(m['fp']), mine: _bool(m['mine']));
  }
  final String? id, name, fp8, fp;
  final bool mine;

  /// What the revoke line names: the whole fingerprint, else its start.
  String? get revokeKey => fp ?? fp8;
}

/// Where it came from (`from`): the whole IP, and its first two parts.
class SecFrom {
  const SecFrom({required this.ip, required this.ip2, this.seen});
  final String ip, ip2;

  /// Seen before from this device; null when the service does not say.
  final bool? seen;

  static SecFrom? fromJson(Object? v) {
    final m = _map(v);
    final ip = _str(m['ip']), ip2 = _str(m['ip2']);
    if (ip == null && ip2 == null) return null;
    return SecFrom(ip: ip ?? ip2!, ip2: ip2 ?? ip!, seen: m['seen'] is bool ? m['seen'] as bool : null);
  }
}

/// What it caused (`effect`, spec §4.7): the locks and this home's devices locked out with it.
class SecEffect {
  const SecEffect({this.key = '', this.waves = 0, this.maxSecs = 0, this.totalSecs = 0, this.hit = const [], this.otherCause = false});
  final String key;
  final int waves, maxSecs, totalSecs;
  final List<SecSubject> hit;
  final bool otherCause;

  /// The public address's key (every device behind it), not one device's own.
  bool get byIp => key == 'ip';

  static SecEffect? fromJson(Object? v) {
    if (v is! Map) return null;
    final m = _map(v);
    return SecEffect(
      key: _str(m['key']) ?? '',
      waves: _int(m['waves']),
      maxSecs: _int(m['max_secs']),
      totalSecs: _int(m['total_secs']),
      hit: [for (final h in (m['hit'] is List ? m['hit'] as List : const [])) SecSubject.fromJson(h)],
      otherCause: _bool(m['other_cause']),
    );
  }
}

class SecEvidence {
  const SecEvidence(this.source, this.date, this.n);
  final String source, date;
  final int n;
}

/// One finding (spec §6.1).
class SecFinding {
  const SecFinding({
    required this.id,
    this.rule = const [],
    this.level = '',
    this.title = '',
    this.hint,
    this.subject = const SecSubject(),
    this.from,
    this.target,
    this.count = 0,
    this.first,
    this.last,
    this.effect,
    this.evidence = const [],
    this.fix,
    this.actions = const [],
    this.state = secNew,
    this.note,
    this.scope,
    this.segs = 0,
    this.quietUntil,
  });

  /// Null for what is not a finding (no `id`).
  static SecFinding? fromJson(Object? v) {
    final m = _map(v);
    final id = _str(m['id']);
    if (id == null) return null;
    return SecFinding(
      id: id,
      rule: _strings(m['rule']),
      level: _str(m['level']) ?? '',
      title: _str(m['title']) ?? '',
      hint: _str(m['hint']),
      subject: SecSubject.fromJson(m['subject']),
      from: SecFrom.fromJson(m['from']),
      target: _str(m['target']),
      count: _int(m['count']),
      first: _time(m['first']),
      last: _time(m['last']),
      effect: SecEffect.fromJson(m['effect']),
      evidence: [
        for (final e in (m['evidence'] is List ? m['evidence'] as List : const []))
          if (e is Map) SecEvidence(_str(e['source']) ?? '', _str(e['date']) ?? '', _int(e['n'])),
      ],
      fix: _str(m['fix']),
      actions: _strings(m['actions']),
      state: _str(m['state']) ?? secNew,
      note: _str(m['note']),
      scope: _str(m['scope']),
      segs: _int(m['segs']),
      quietUntil: _time(m['quiet_until']),
    );
  }

  final String id;
  final List<String> rule;
  final String level, title;
  final String? hint;
  final SecSubject subject;
  final SecFrom? from;

  /// The ID or port it went for.
  final String? target;
  final int count;

  /// Local times; null when the service gave none.
  final DateTime? first, last;
  final SecEffect? effect;
  final List<SecEvidence> evidence;
  final String? fix;

  /// The buttons, as the service names them (`正常`, `30 天别报`, `是我加的`, `吊销这台`, `稍后再说`).
  final List<String> actions;
  final String state;

  /// The patrol crew's words on it (spec §5.3).
  final String? note;

  /// The IP range or tier the allow list knows it by.
  final String? scope;

  /// How many separate stretches of the day it came back in.
  final int segs;

  /// 「30 天别报」 until then: still recorded, not said.
  final DateTime? quietUntil;

  /// Not dealt with yet: 新 or 已看.
  bool get open => state == secNew || state == secSeen;

  int get rank => secRank(level);
}

/// What a button of a finding asks the service to do (`sec_act`'s `act`); `revoke` is not `sec_act`'s: on a computer it
/// is `sec_revoke` after asking, on a phone only how (Q1 B). Null for a button this app does not know.
String? secActOf(String action) => switch (action) {
      '正常' => 'ok',
      '30 天别报' => 'quiet',
      '是我加的' => 'mine',
      '吊销这台' => 'revoke',
      '稍后再说' => 'seen',
      _ => null,
    };

/// Open ones first, then 高 before 中 before 低, then the latest first.
List<SecFinding> secOrdered(Iterable<SecFinding> all) {
  final out = [...all];
  final never = DateTime.fromMillisecondsSinceEpoch(0);
  out.sort((a, b) {
    if (a.open != b.open) return a.open ? -1 : 1;
    if (a.rank != b.rank) return b.rank.compareTo(a.rank);
    return (b.last ?? b.first ?? never).compareTo(a.last ?? a.first ?? never);
  });
  return out;
}

/// One line of 「我说过正常的」 (`rapp_sec::allow::Item`): `why` `ok` (正常, 90 days by default) or `mine` (是我加的, for good).
class SecAllowItem {
  const SecAllowItem({this.rule = '', this.fp8 = '', this.scope, this.why = 'ok', this.at, this.until});
  factory SecAllowItem.fromJson(Object? v) {
    final m = _map(v);
    return SecAllowItem(
      rule: _str(m['rule']) ?? '',
      fp8: _str(m['fp8']) ?? '',
      scope: _str(m['scope']),
      why: _str(m['why']) ?? 'ok',
      at: _secs(m['at']),
      until: _secs(m['until']),
    );
  }
  final String rule, fp8, why;
  final String? scope;

  /// When it was said; until when it holds (null: for good).
  final DateTime? at, until;

  bool get mine => why == 'mine';
}

/// A device, as `summarizer` names it.
class SecWho {
  const SecWho(this.device, this.name);
  static SecWho? fromJson(Object? v) {
    final m = _map(v);
    final device = _str(m['device']), name = _str(m['name']);
    if (device == null && name == null) return null;
    return SecWho(device ?? '', name ?? device!);
  }

  final String device, name;
}

/// 高, 中 and 低, counted.
class SecCounts {
  const SecCounts({this.high = 0, this.medium = 0, this.low = 0});
  static SecCounts? fromJson(Object? v) {
    if (v is! Map) return null;
    final m = _map(v);
    return SecCounts(high: _int(m['high']), medium: _int(m['medium']), low: _int(m['low']));
  }

  final int high, medium, low;
  int get total => high + medium + low;
}

/// The patrol crew on duty (`crew` in `sec_status`, spec §5.3): its terminal and name, today's wakes ([used] of [max]),
/// the rounds in a row it did not answer, and whether a round waits for it now.
class SecCrew {
  const SecCrew({this.term = '', this.name = '', this.used = 0, this.max = 0, this.missed = 0, this.waiting = false});

  /// Null for what is not one (`null`, or not a map).
  static SecCrew? fromJson(Object? v) {
    if (v is! Map) return null;
    final m = _map(v);
    final w = m['waiting'];
    return SecCrew(
      term: _str(m['term']) ?? '',
      name: _str(m['name']) ?? '',
      used: _int(m['used']),
      max: _int(m['max']),
      missed: _int(m['missed']),
      waiting: w == true || (w is num && w > 0),
    );
  }

  final String term, name;
  final int used, max, missed;
  final bool waiting;

  /// The last two rounds (or more) went unanswered.
  bool get missedTwice => missed >= 2;
}

/// What 交给 Host sends this computer's Host (spec §5.3「谁开」): the Host opens the crew by its skill and registers it.
const secHandWords = '开一个安全巡检小弟：这台在汇总安全巡检。照技能 rapp-host-sec 开一个常驻小弟，开好后跑 rapp sec crew <会话>。';

/// `sec_status`, and `status` in `sec_ls` and `sec_scan`.
class SecStatus {
  const SecStatus({
    this.on = false,
    this.me = false,
    this.summarizer,
    this.both = const [],
    this.last = const {},
    this.fails = 0,
    this.coverage = const [],
    this.yesterday,
    this.open,
    this.learning = false,
    this.crew,
    this.host,
    this.revoked = const [],
  });
  factory SecStatus.fromJson(Object? v) {
    final m = _map(v);
    return SecStatus(
      on: _bool(m['on']),
      me: _bool(m['me']),
      summarizer: SecWho.fromJson(m['summarizer']),
      both: _strings(m['both']),
      last: {for (final e in _map(m['last']).entries) if (e.value is String) e.key: e.value as String},
      fails: _int(m['fails']),
      coverage: _strings(m['coverage']),
      yesterday: SecCounts.fromJson(m['yesterday']),
      open: SecCounts.fromJson(m['open']),
      learning: _bool(m['learning']),
      crew: SecCrew.fromJson(m['crew']),
      host: m['host'] is bool ? m['host'] as bool : null,
      revoked: [for (final f in _strings(m['revoked'])) if (f.isNotEmpty) f],
    );
  }

  /// 定时巡检 is on here.
  final bool on;

  /// This device is the one that sums up.
  final bool me;

  /// Who sums up; null: nobody is checking.
  final SecWho? summarizer;

  /// With no center service, the devices that are all checking at once (this one among them).
  final List<String> both;

  /// When each part last ran (`digest`, `collect`, `daily`), as the service wrote it.
  final Map<String, String> last;

  /// Runs that failed in a row.
  final int fails;

  /// What the last run could not look at, one line each, in the service's words.
  final List<String> coverage;

  /// Yesterday's findings by level (the daily line); open ones by level.
  final SecCounts? yesterday, open;

  /// Still learning what is usual (spec §4.3).
  final bool learning;

  /// The patrol crew on duty; null: none (or an older service).
  final SecCrew? crew;

  /// This device has a Host now; null: the service does not say (older than the third round).
  final bool? host;

  /// The fingerprints the relay revoked, as this computer's relay link last heard (fourth round); empty: none, or an
  /// older service.
  final List<String> revoked;

  /// Someone else sums up.
  bool get elsewhere => summarizer != null && !me;
}

/// `sec_revoke`'s answer: revoked ([changed]: just now; else it already was), or why not ([error], one of
/// `old_relay`, `no_relay`, `not_computer`, `own_device`, `unknown_device`, `ambiguous`, `limit`, `failed`), with the
/// service's words for it ([msg], Chinese).
class SecRevoke {
  const SecRevoke({this.ok = false, this.changed = false, this.fp, this.error, this.msg});
  factory SecRevoke.fromJson(Object? v) {
    final m = _map(v);
    return SecRevoke(ok: _bool(m['ok']), changed: _bool(m['changed']), fp: _str(m['fp']), error: _str(m['error']), msg: _str(m['msg']));
  }
  final bool ok, changed;
  final String? fp, error, msg;
}

/// `sec_ls`: the findings of the days asked for, the allow list, and the status.
class SecList {
  const SecList({this.findings = const [], this.allow = const [], this.status = const SecStatus()});
  factory SecList.fromJson(Object? v) {
    final m = _map(v);
    return SecList(
      findings: [for (final f in (m['findings'] is List ? m['findings'] as List : const [])) ?SecFinding.fromJson(f)],
      allow: [for (final a in (m['allow'] is List ? m['allow'] as List : const [])) if (a is Map) SecAllowItem.fromJson(a)],
      status: SecStatus.fromJson(m['status']),
    );
  }

  final List<SecFinding> findings;
  final List<SecAllowItem> allow;
  final SecStatus status;
}

/// What 「现在查一次」 came back with: the findings and the status, or why there was no run.
class SecScan {
  const SecScan({this.findings = const [], this.coverage = const [], this.status, this.elsewhere, this.busy = false, this.error});

  /// A `sec_scan` reply: `{report, status}`, or `{ok:false, error:"not_summarizer", summarizer}` / `{error:"busy"}`.
  factory SecScan.fromJson(Object? v) {
    final m = _map(v);
    final error = _str(m['error']);
    if (error == 'not_summarizer') return SecScan(elsewhere: SecWho.fromJson(m['summarizer']) ?? const SecWho('', ''), error: error);
    if (error == 'busy') return const SecScan(busy: true, error: 'busy');
    final report = _map(m['report']);
    return SecScan(
      findings: [for (final f in (report['findings'] is List ? report['findings'] as List : const [])) ?SecFinding.fromJson(f)],
      coverage: _strings(report['coverage']),
      status: m['status'] is Map ? SecStatus.fromJson(m['status']) : null,
      error: m['ok'] == false ? error ?? 'failed' : null,
    );
  }

  final List<SecFinding> findings;
  final List<String> coverage;
  final SecStatus? status;

  /// Not run here: this device does not sum up, [elsewhere] does (its name may be empty when not said).
  final SecWho? elsewhere;

  /// A run is going on already.
  final bool busy;

  /// Why it did not run; null when it ran.
  final String? error;
}

/// What switching 定时巡检 came back with: the status, or who holds the lease (`sec_on` without `take`: `error:"held"`).
class SecSwitch {
  const SecSwitch({this.status, this.heldBy});
  factory SecSwitch.fromJson(Object? v) {
    final m = _map(v);
    if (m['error'] == 'held') return SecSwitch(heldBy: SecWho.fromJson(m['summarizer']) ?? const SecWho('', ''));
    return SecSwitch(status: SecStatus.fromJson(m['status'] is Map ? m['status'] : m));
  }

  final SecStatus? status;
  final SecWho? heldBy;
}
