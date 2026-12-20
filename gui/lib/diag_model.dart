// 资源诊断 (SF-261211-01, design 2026-12-13 §8): what a device answers `diag` — a run and its plans (`show`), the
// record of what was done (`log`), the prompt (`prompt_get`/`prompt_set`) — read so that a missing or odd field
// never throws, and a refusal in words a person reads.
import 'l10n/root/root_now.dart';
import 'l10n/service/service_args.dart';
import 'l10n/service/service_words.dart';

/// Where a run is: never diagnosed, the AI tool still writing, plans to read, or plans the service could not read.
enum DiagState { none, waiting, ready, bad }

/// The one kind of plan rApp carries out itself (§5).
const diagPauseKind = 'pause_host_cron';

/// How long the last run is shown again instead of opening another, while it still waits for its plans or has one it can
/// carry out that was not done yet (§11, A8, A35).
const diagReuseFor = Duration(minutes: 30);

/// The words for the refusals the panel knows (§8, §3); another one as the device said it.
String get diagNotSupportedText => rootNow.diagModelNotSupported;
String get diagNoToolText => rootNow.diagModelNoTool;
String get diagOldText => rootNow.diagModelOld;

/// `not supported` (with a space) from another device: it does not take this one as holding the same key (as AI 用量's
/// 任务明细 says it). Not the same as `not_supported`, the service's 「only macOS」.
String get diagNotTrustedText => rootNow.diagModelNotTrusted;

/// The terminal's name before the service says it (an older answer).
String get diagTermName => rootNow.diagModelTermName;

const _oldWords = {'old version', 'unknown op', 'unknown cmd'};

/// Keyed by what the device says (English, not translated).
String? _word(String w) => switch (w) {
      'not_supported' => diagNotSupportedText,
      'not supported' => diagNotTrustedText,
      'no_tool' => diagNoToolText,
      'offline' || 'timed out' => rootNow.diagModelOffline,
      'service not running' => rootNow.diagModelServiceNotRunning,
      'rapp-hub is not running' => rootNow.diagModelHubNotRunning,
      'not trusted' => diagNotTrustedText,
      'name taken' => rootNow.diagModelNameTaken,
      'unknown name' || 'unknown host' => rootNow.diagModelUnknownDevice,
      _ => null,
    };

/// [why] (a device's `error`, or what a refusal threw) in the panel's words.
/// A refusal's `code` and `args` in the app's language; null when it has none this app knows (then [diagWhy]).
String? _codedWhy(Map m) => serviceWordNow(m['code'] is String ? m['code'] as String : null, argsOf(m['args']));

String diagWhy(Object? why) {
  var w = '${why ?? ''}'.trim();
  // A thrown refusal reads 「ServiceException: …」 or 「HubException: …」 when it is printed.
  final m = RegExp(r'^\w*Exception: (.*)$', dotAll: true).firstMatch(w);
  if (m != null) w = m.group(1)!.trim();
  if (w.isEmpty) return rootNow.diagModelNotDone;
  if (_oldWords.contains(w)) return diagOldText;
  return _word(w) ?? w;
}

/// The AI tool's name as people know it: 「Claude Code」 for `claude`; one it does not know as the device said it.
String diagToolName(String? tool) {
  final t = (tool ?? '').trim();
  final base = t.split('/').last;
  return switch (base) {
    'claude' => 'Claude Code',
    'codex' => 'Codex',
    'opencode' => 'OpenCode',
    'agy' => 'Antigravity',
    '' => rootNow.diagModelAiTool,
    _ => base,
  };
}

/// A moment as the device writes it: Unix seconds or milliseconds, or an ISO 8601 string; null when it is neither.
DateTime? diagTime(Object? v) {
  if (v is num) {
    if (v <= 0) return null;
    return DateTime.fromMillisecondsSinceEpoch((v > 1e12 ? v : v * 1000).round());
  }
  if (v is String && v.isNotEmpty) {
    final n = num.tryParse(v);
    if (n != null) return diagTime(n);
    return DateTime.tryParse(v)?.toLocal();
  }
  return null;
}

/// A run's number (`YYYYMMDD-HHMMSS`, the local time it started) as that moment; null when it is not one.
DateTime? diagRunTime(String run) {
  final m = RegExp(r'^(\d{4})(\d{2})(\d{2})-(\d{2})(\d{2})(\d{2})$').firstMatch(run);
  if (m == null) return null;
  final v = [for (var i = 1; i <= 6; i++) int.parse(m.group(i)!)];
  return DateTime(v[0], v[1], v[2], v[3], v[4], v[5]);
}

String _two(int n) => n.toString().padLeft(2, '0');

/// 「15:04」.
String diagHm(DateTime t) => '${_two(t.hour)}:${_two(t.minute)}';

/// 「12-13 15:04」.
String diagMdHm(DateTime t) => '${_two(t.month)}-${_two(t.day)} ${diagHm(t)}';

String _str(Object? v) => v is String ? v.trim() : (v is num ? '$v' : '');
String? _opt(Object? v) {
  final s = _str(v);
  return s.isEmpty ? null : s;
}

/// A list of job ids: each a string, or a map with `id` (the name with it, when the device says it).
List<DiagJob> _jobs(Object? v) => [
      if (v is List)
        for (final j in v)
          if (j is String && j.trim().isNotEmpty)
            DiagJob(j.trim())
          else if (j is Map && _opt(j['id']) != null)
            DiagJob(_str(j['id']), name: _opt(j['name']), off: j['enabled'] == false || j['off'] == true),
    ];

/// A pause plan's `detail` (design A14): each job's id, name and whether it is on now.
List<DiagJob> _detail(Object? v) => [
      if (v is List)
        for (final j in v)
          if (j is Map && _opt(j['id']) != null) DiagJob(_str(j['id']), name: _opt(j['name']), off: j['on'] == false),
    ];

/// One of the Host's scheduled jobs a plan names: its id, and its name when known.
class DiagJob {
  const DiagJob(this.id, {this.name, this.off = false});
  final String id;
  final String? name;

  /// Already stopped.
  final bool off;

  /// 「每小时备份（backup）」, or the id alone when there is no name.
  String get word => name == null || name == id ? id : rootNow.diagModelJobWord(name!, id);

  @override
  bool operator ==(Object other) => other is DiagJob && other.id == id && other.name == name && other.off == off;

  @override
  int get hashCode => Object.hash(id, name, off);
}

/// One plan of a run (§8): what it is, why, what doing it does, and whether rApp can do it here.
class DiagPlan {
  const DiagPlan({
    required this.n,
    required this.title,
    this.why = '',
    this.effect = '',
    this.kind = 'advice',
    this.jobs = const [],
    this.steps = '',
    this.runnable = false,
    this.sig,
    this.note,
    this.done,
  });

  factory DiagPlan.fromJson(Map m, int index) => DiagPlan(
        n: m['n'] is num ? (m['n'] as num).toInt() : index + 1,
        title: _str(m['title']),
        why: _str(m['why']),
        effect: _str(m['effect']),
        kind: _opt(m['kind']) ?? 'advice',
        jobs: _detail(m['detail']).isNotEmpty ? _detail(m['detail']) : _jobs(m['jobs']),
        steps: _str(m['steps']),
        runnable: m['runnable'] == true && _opt(m['sig']) != null,
        sig: _opt(m['sig']),
        note: serviceWordNow(_opt(m['note_code']), argsOf(m['note_args'])) ?? _opt(m['note']),
        done: diagTime(m['done']),
      );

  /// From 1, as `apply` takes it.
  final int n;
  final String title, why, effect, kind, steps;
  final List<DiagJob> jobs;

  /// rApp can carry it out (a `pause_host_cron` whose jobs are all there), with [sig] as the device worked it out.
  final bool runnable;
  final String? sig;

  /// What the device says about it (a job that is not there, a kind rApp does not do…).
  final String? note;

  /// When it was carried out; null: not yet.
  final DateTime? done;

  bool get pause => kind == diagPauseKind;

  DiagPlan withDone(DateTime at) => DiagPlan(
      n: n, title: title, why: why, effect: effect, kind: kind, jobs: jobs, steps: steps, runnable: runnable, sig: sig, note: note, done: at);
}

/// A run as `show` (or `start`) answers it (§8). [ok] false: the device refused, [error] why.
class DiagRun {
  const DiagRun({
    this.ok = true,
    this.error,
    this.run = '',
    this.at,
    this.tool,
    this.term,
    this._name,
    this.dir,
    this.state = DiagState.none,
    this.why,
    this.summary,
    this.plans = const [],
  });

  factory DiagRun.fromJson(Map? m) {
    if (m == null) return DiagRun(ok: false, error: rootNow.diagModelNoReply);
    final run = _str(m['run']);
    final plans = m['plans'];
    final ok = m['ok'] != false;
    return DiagRun(
      ok: ok,
      error: ok ? null : _codedWhy(m) ?? diagWhy(m['error']),
      run: run,
      at: diagTime(m['at']) ?? diagRunTime(run),
      tool: _opt(m['tool']),
      term: _opt(m['term']),
      name: _opt(m['name']),
      dir: _opt(m['dir']),
      state: switch (m['state']) {
        'waiting' => DiagState.waiting,
        'ready' => DiagState.ready,
        'bad' => DiagState.bad,
        // A run that has a number but says no state (an answer to `start`): it waits for its plans.
        _ => run.isEmpty ? DiagState.none : DiagState.waiting,
      },
      why: _opt(m['why']),
      summary: _opt(m['summary']),
      plans: [
        if (plans is List)
          for (final (i, p) in plans.indexed)
            if (p is Map && _str(p['title']).isNotEmpty) DiagPlan.fromJson(p, i),
      ],
    );
  }

  final bool ok;
  final String? error;
  final String run;

  /// When it started.
  final DateTime? at;
  final String? tool, term, dir;

  /// The terminal's name: `资源诊断 <run>`; before the service says it (an older answer), [diagTermName].
  String get name => _name ?? diagTermName;
  final String? _name;
  final DiagState state;

  /// Why the plans could not be read (`bad`).
  final String? why;
  final String? summary;
  final List<DiagPlan> plans;

  /// A plan rApp can carry out that was not carried out yet.
  bool get hasPending => plans.any((p) => p.pause && p.runnable && p.done == null);

  /// Started less than [diagReuseFor] before [now], and still waiting or with a plan left to carry out: shown again
  /// instead of a new one (A8, A35).
  bool reusable(DateTime now) {
    final t = at;
    if (!ok || t == null || now.difference(t) >= diagReuseFor) return false;
    return state == DiagState.waiting || (state == DiagState.ready && hasPending);
  }

  DiagRun copyWith({String? tool, String? name, List<DiagPlan>? plans}) => DiagRun(
      ok: ok,
      error: error,
      run: run,
      at: at,
      tool: tool ?? this.tool,
      term: term,
      name: name ?? _name,
      dir: dir,
      state: state,
      why: why,
      summary: summary,
      plans: plans ?? this.plans);
}

/// Who carried a plan out (§9).
class DiagBy {
  const DiagBy({this.via = '', this.device, this.name});
  factory DiagBy.fromJson(Object? v) =>
      v is Map ? DiagBy(via: _str(v['via']), device: _opt(v['device']), name: _opt(v['name'])) : const DiagBy();
  final String via;
  final String? device, name;

  /// 「在 rApp 里点的」「从 iPad 点的」「在命令行确认的」.
  String get word => switch (via) {
        'cli' => rootNow.diagModelByCli,
        'remote' => rootNow.diagModelByRemote(name ?? device ?? rootNow.diagModelAnotherDevice),
        'app' => rootNow.diagModelByApp,
        _ => name ?? device ?? '',
      };
}

/// One line of the record (§9).
class DiagRecord {
  const DiagRecord({
    this.at,
    this.run = '',
    this.plan = 0,
    this.title = '',
    this.kind = '',
    this.jobs = const [],
    this.paused = const [],
    this.skipped = const [],
    this.ok = false,
    this.error,
    this.errorCode,
    this.errorArgs,
    this.by = const DiagBy(),
  });

  factory DiagRecord.fromJson(Map m) => DiagRecord(
        at: diagTime(m['ts']) ?? diagTime(m['at']),
        run: _str(m['run']),
        plan: m['plan'] is num ? (m['plan'] as num).toInt() : 0,
        title: _str(m['title']),
        kind: _str(m['kind']),
        jobs: _jobs(m['jobs']),
        paused: _jobs(m['paused']),
        skipped: _jobs(m['skipped']),
        ok: m['ok'] == true,
        error: _opt(m['error']),
        errorCode: _opt(m['error_code']),
        errorArgs: m['error_args'],
        by: DiagBy.fromJson(m['by']),
      );

  static List<DiagRecord> listFrom(Object? v) => [
        if (v is List)
          for (final r in v)
            if (r is Map) DiagRecord.fromJson(r),
      ];

  final DateTime? at;
  final String run;
  final int plan;
  final String title, kind;
  final List<DiagJob> jobs, paused, skipped;
  final bool ok;
  final String? error;
  final DiagBy by;

  /// 「停了：backup、daily」 and 「本来就停着：…」; the jobs it named when it did neither.
  String get what {
    final parts = [
      if (paused.isNotEmpty) rootNow.diagModelPaused(paused.map((j) => j.word).join(rootNow.diagModelListSep)),
      if (skipped.isNotEmpty) rootNow.diagModelAlreadyOff(skipped.map((j) => j.word).join(rootNow.diagModelListSep)),
    ];
    if (parts.isEmpty && jobs.isNotEmpty) parts.add(rootNow.diagModelJobs(jobs.map((j) => j.word).join(rootNow.diagModelListSep)));
    return parts.join(rootNow.diagModelPartSep);
  }

  /// Why it did not go through, in words; null when it did.
  String? get why => ok ? null : serviceWordNow(errorCode, argsOf(errorArgs)) ?? diagWhy(error ?? rootNow.diagModelNoReason);

  /// [error]'s `error_code` and `error_args` (i18n spec §2.3); null from an older service.
  final String? errorCode;
  final Object? errorArgs;
}

/// The prompt (`prompt_get`, `prompt_set`): what it says now, where it is, and whether that is rApp's default (A15).
class DiagPrompt {
  const DiagPrompt({this.ok = true, this.error, this.text = '', this.path, this.isDefault = false});
  factory DiagPrompt.fromJson(Map? m) {
    if (m == null) return DiagPrompt(ok: false, error: rootNow.diagModelNoReply);
    final ok = m['ok'] != false;
    return DiagPrompt(
      ok: ok,
      error: ok ? null : _codedWhy(m) ?? diagWhy(m['error']),
      text: m['text'] is String ? m['text'] as String : '',
      path: _opt(m['path']),
      isDefault: m['default'] == true,
    );
  }
  final bool ok;
  final String? error;
  final String text;
  final String? path;
  final bool isDefault;
}
