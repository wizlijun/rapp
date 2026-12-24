import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';

import 'host_soul.dart';
import 'l10n/language.dart';
import 'l10n/root/root_now.dart';
import 'l10n/root/root_l10n.dart';
import 'l10n/service/comp_words.dart';
import 'l10n/service/service_args.dart';
import 'l10n/service/service_words.dart';
import 'l10n/ui_a/ui_a_l10n.dart';
import 'service_client.dart' show ServiceException;
import 'model_tier.dart';
import 'ui/components_page.dart';

/// A slider's stops (Host settings spec §3.4): [values] on the file's side, [words] what each stop says.
class Stops {
  const Stops(this.values, this.words);
  final List<int> values;
  final List<String> words;

  /// The stop nearest [v] (a tie goes to the lower index); [custom] when [v] is not exactly on one.
  ({int index, bool custom}) place(int v) {
    var best = 0;
    for (var i = 1; i < values.length; i++) {
      if ((values[i] - v).abs() < (values[best] - v).abs()) best = i;
    }
    return (index: best, custom: values[best] != v);
  }
}

/// 巡检频率: `every_minutes`.
Stops get frequencyStops => Stops(const [60, 30, 15, 10, 5], [for (final n in const [60, 30, 15, 10, 5]) rootNow.hostSettingsFrequencyStop(n)]);

/// 卡住就报: `blocked_rounds`.
Stops get promptStops => Stops(const [5, 3, 2, 1, 0], [for (final n in const [5, 3, 2, 1]) rootNow.hostSettingsPromptStop(n), rootNow.hostSettingsPromptNow]);

/// 迷宫的额度 (host roles and maze spec §9, §11): `maze.share`, the share of the daily budget; 0 is off.
Stops get mazeStops {
  final w = lookupUiAL10n(currentLanguage.locale);
  return Stops(const [0, 5, 10, 20, 30], [w.hostMazeQuotaOff, for (final n in const [5, 10, 20, 30]) w.hostMazeQuotaStop(n)]);
}

/// `maze` as rapp-host.json has it when it says nothing (rapp-patrol `MazeRules` default).
const mazeDefaults = {
  'share': 30,
  'nap': {'on': true, 'idle_minutes': 20, 'max_minutes': 15},
  'dream': {'start': '22:00', 'end': '10:00', 'adapt': true},
};

/// One AI tool a Host may run, as the device's table has it (`host_get` → `tools`), or one the device found that the
/// table does not have (named by its program).
class HostTool {
  const HostTool(this.program, this.name);
  final String program, name;
}

/// What a program the user names may be, as the device checks it: letters, digits, `.`, `_` and `-`, not starting
/// with `-` or `.`, at most 64.
bool hostProgramOk(String s) => RegExp(r'^[A-Za-z0-9_][A-Za-z0-9._-]{0,63}$').hasMatch(s);

String get hostProgramText => rootNow.hostSettingsProgramRule;
String get hostAgentsMdText => rootNow.hostSettingsAgentsMd;
// Stays Chinese for now: host_settings_page.dart puts it in a const Text (see the i18n notes).
String get hostOtherTool => rootNow.hostSettingsOtherTool;

/// The rows of the device's table; none from a service before it.
List<Map> _table(Map? got) => [for (final t in _list(got?['tools'])) if (t is Map && t['program'] is String) t];

/// The AI tools to pick from on the device: the table's it found, in the table's order, then the programs it found
/// that the table does not have. A service before the table: the programs it found, by their names.
List<HostTool> hostToolChoices(Map? got) {
  final table = _table(got);
  final found = [for (final h in _list(got?['harnesses'])) if (h is String && hostProgramOk(h)) h];
  return [
    for (final t in table)
      if (t['found'] == true) HostTool('${t['program']}', '${t['name'] ?? t['program']}'),
    for (final h in found)
      if (!table.any((t) => t['program'] == h)) HostTool(h, h),
  ];
}

/// What the device can install the skills for: null (any program) with the table; before it, only the programs it
/// lists (`host_set` refuses the rest, and would leave the component written and the rest not).
Set<String>? hostInstallable(Map? got) =>
    _table(got).isNotEmpty ? null : {for (final h in _list(got?['harnesses'])) if (h is String && hostProgramOk(h)) h};

/// Whether 其他… is offered: only a device with the table takes a program it does not know.
bool hostOtherOk(Map? got) => _table(got).isNotEmpty;

/// The name of [program] on screen: the table's, else the program; '—' for none.
String hostToolName(String program, Map? got) {
  if (program.isEmpty) return '—';
  final row = _table(got).where((t) => t['program'] == program).firstOrNull;
  return '${row?['name'] ?? program}';
}

/// Whether [program] is one the user named: the device has a table and it is not in it (its skills go into AGENTS.md).
/// Whether [program] cannot keep the Host out of rApp's data directory, where the approvals are (SF-261213-31 ②): every
/// tool but Claude Code, whose sandbox does (the Host is not started without it). Codex has no setting that keeps a read
/// out; OpenCode's shell has no sandbox; Antigravity's rules are not in the Host directory.
bool hostToolUnguarded(String program) {
  final p = program.trim().split(RegExp(r'[\\/]')).last.toLowerCase();
  return p.isNotEmpty && p != 'claude' && p != 'claude.exe';
}

bool hostToolOwn(String program, Map? got) {
  final table = _table(got);
  return program.isNotEmpty && table.isNotEmpty && !table.any((t) => t['program'] == program);
}

/// The AI tool a start command is for: the program it starts ('' for none).
String toolOf(List<String> start) {
  if (start.isEmpty) return '';
  final base = start.first.split(RegExp(r'[/\\]')).last;
  // Windows: `Claude.EXE` is `claude`.
  return base.toLowerCase().endsWith('.exe') && base.length > 4 ? base.substring(0, base.length - 4).toLowerCase() : base;
}

/// Antigravity's default session settings override for a Host: keeps the Host out of `always-proceed` even when
/// `~/.gemini/antigravity-cli/settings.json` sets it, turns off agy's terminal sandbox so `rapp` can reach local IPC,
/// auto-approves workspace edits (`accept-edits`) and `rapp` commands, and asks before any other shell command.
const agyDefaultSettings =
    '{"agentMode":"accept-edits","enableTerminalSandbox":false,"toolPermission":"request-review","permissions":{"allow":["command(rapp)"]}}';

/// The default start command for AI tool [program].
List<String> defaultStartFor(String program) =>
    program.toLowerCase() == 'agy' ? [program, '--settings', agyDefaultSettings] : [program];

/// The start command after switching to [to]: the new tool's default when [current] is still a default (none, a bare
/// program by its name, or a tool's own default), else null: the user wrote it, keep it.
List<String>? startFor(String to, List<String> current) {
  // None written: the service starts its default, the bare program.
  final plain = current.isEmpty ||
      (current.length == 1 && !current.first.contains(RegExp(r'[/\\]'))) ||
      _eq(current, defaultStartFor(toolOf(current)));
  return plain ? defaultStartFor(to) : null;
}

bool _eq(Object? a, Object? b) => jsonEncode(_sorted(a)) == jsonEncode(_sorted(b));

Object? _sorted(Object? v) => switch (v) {
      Map() => {for (final k in (v.keys.map((k) => '$k').toList()..sort())) k: _sorted(v[k])},
      List() => [for (final x in v) _sorted(x)],
      _ => v,
    };

Map<String, dynamic> _map(Object? v) => v is Map ? v.cast<String, dynamic>() : <String, dynamic>{};

List<Object?> _list(Object? v) => v is List ? v : const [];

/// A whole number from a hand-edited file: `30`, `30.0` or `"30"`; else [or].
int _int(Object? v, int or) => switch (v) {
      final num n when n.isFinite => n.toInt(),
      final String s => int.tryParse(s.trim()) ?? or,
      _ => or,
    };

/// What the service runs a Host component with when its settings name none (`HostCfg::parse`).
const hostDefaultStart = ['claude'];
const hostDefaultName = 'host';

const _reportKeys = ['bad', 'recovered', 'status', 'decide', 'daily'];

// ---- 定时任务 (cron spec 2026-12-10 §7) ----

/// One of the Host's scheduled jobs, as `host_get` → `cron.jobs` (or `host_cron`) has it.
class CronJob {
  CronJob(Map raw) : raw = _map(raw);
  final Map<String, dynamic> raw;

  String get id => '${raw['id'] ?? ''}';
  String get name => '${raw['name'] ?? ''}';
  bool get enabled => raw['enabled'] != false;
  Map<String, dynamic> get schedule => _map(raw['schedule']);
  Map<String, dynamic> get payload => _map(raw['payload']);
  bool get isCommand => payload['kind'] == 'command';
  String get message => '${payload['message'] ?? ''}';
  String get command =>
      payload['command'] is String ? payload['command'] as String : [for (final w in _list(payload['argv'])) _shellWord('$w')].join(' ');

  /// Where it runs, from the Host's directory; null: there.
  String? get cwd => payload['cwd'] is String ? payload['cwd'] as String : null;

  /// What it sets in its environment.
  Map<String, String> get env => {for (final e in _map(payload['env']).entries) e.key: '${e.value}'};

  /// All that runs besides the command, line by line, for a person to read before 批准: where, and with what.
  List<String> get runs => [
        if (cwd case final w?) rootNow.hostSettingsCronRunsIn(w),
        for (final e in env.entries) rootNow.hostSettingsCronEnv(e.key, e.value),
      ];

  /// The Host added it (else its owner).
  bool get byHost => raw['createdBy'] == 'host';

  /// A command job's `pending`, `ok` or `rejected`; null for a line.
  String? get approval => isCommand ? raw['approval'] as String? : null;
  bool get pending => approval == 'pending' && enabled;

  /// What an approval names: the service's fingerprint of the job's command.
  String? get sig => raw['sig'] as String?;
  String get when => cronWhen(schedule);
  String get what => isCommand ? rootNow.hostSettingsCronRun(command) : rootNow.hostSettingsCronSend(message);

  /// `ok`, `error` or `skipped`; null before it ran.
  String? get lastStatus => _map(raw['state'])['lastRunStatus'] as String?;

  /// The job itself, as `host_cron put` takes it: not what runs left nor what the service works out.
  Map<String, dynamic> get definition =>
      {for (final e in raw.entries) if (!const {'state', 'when', 'what', 'sig'}.contains(e.key)) e.key: e.value};

  /// 「Host 加的 · 上次没跑成」.
  String get note {
    final w = rootNow;
    final who = byHost ? w.hostSettingsCronByHost : w.hostSettingsCronByYou;
    final last = switch (lastStatus) {
      'ok' => w.hostSettingsCronLastOk,
      'error' => w.hostSettingsCronLastError,
      'skipped' => w.hostSettingsCronLastSkipped,
      _ => w.hostSettingsCronNeverRan,
    };
    return '$who · $last';
  }
}

/// A word of an argv as it reads: quoted when it holds what a shell would take apart.
String _shellWord(String w) =>
    w.isNotEmpty && RegExp(r'^[A-Za-z0-9_./:=@%+,-]+$').hasMatch(w) ? w : "'${w.replaceAll("'", r"'\''")}'";

/// A command that waits, changed on the page and not written: 批准 is for what the device has.
String get cronWriteFirstText => rootNow.hostSettingsCronWriteFirst;

/// Under a command that waits: what 批准 also lets through.
String get cronScriptNote => rootNow.hostSettingsCronScriptNote;

const _dayNames = ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat'];

/// A cron field's numbers (`*`, lists, ranges, steps, day names); null when it is not one.
Set<int>? _cronField(String f, int lo, int hi, {bool days = false}) {
  final out = <int>{};
  int? val(String s) {
    final n = int.tryParse(s);
    if (n != null) return n;
    final i = days ? _dayNames.indexOf(s.toLowerCase()) : -1;
    return i < 0 ? null : i;
  }

  for (final part in f.split(',')) {
    final bits = part.split('/');
    final step = bits.length == 2 ? int.tryParse(bits[1]) : 1;
    if (step == null || step < 1 || bits.length > 2) return null;
    final range = bits[0];
    int? a, b;
    if (range == '*') {
      (a, b) = (lo, hi);
    } else if (range.contains('-')) {
      final r = range.split('-');
      if (r.length != 2) return null;
      (a, b) = (val(r[0]), val(r[1]));
    } else {
      a = val(range);
      b = bits.length == 2 ? hi : a;
    }
    if (a == null || b == null || a < lo || b > hi || a > b) return null;
    for (var v = a; v <= b; v += step) {
      out.add(days && v == 7 ? 0 : v);
    }
  }
  return out;
}

/// `+09:00`, `UTC+9` as the service says it (`UTC+9`); null for this device's own.
String? _zoneLabel(Object? tz) {
  final s = '${tz ?? ''}'.trim();
  if (s.isEmpty || s.toLowerCase() == 'local') return null;
  final m = RegExp(r'^(?:UTC|GMT)?(?:([+-])(\d{1,2})(?::?(\d{2}))?)?$', caseSensitive: false).firstMatch(s);
  if (m == null) return s;
  if (m.group(1) == null) return 'UTC+0';
  final mm = int.tryParse(m.group(3) ?? '0') ?? 0;
  return 'UTC${m.group(1)}${int.parse(m.group(2)!)}${mm == 0 ? '' : ':${mm.toString().padLeft(2, '0')}'}';
}

String _two(int n) => n.toString().padLeft(2, '0');

/// The short name of a weekday, 0 Sunday … 6 Saturday.
String _weekday(RootL10n w, int d) => [
      w.hostSettingsWeek0,
      w.hostSettingsWeek1,
      w.hostSettingsWeek2,
      w.hostSettingsWeek3,
      w.hostSettingsWeek4,
      w.hostSettingsWeek5,
      w.hostSettingsWeek6,
    ][d];

/// A month, 1 … 12: an abbreviation in English, its number in 中文 and 日本語.
String _month(RootL10n w, int m) => [
      w.hostSettingsMonth1,
      w.hostSettingsMonth2,
      w.hostSettingsMonth3,
      w.hostSettingsMonth4,
      w.hostSettingsMonth5,
      w.hostSettingsMonth6,
      w.hostSettingsMonth7,
      w.hostSettingsMonth8,
      w.hostSettingsMonth9,
      w.hostSettingsMonth10,
      w.hostSettingsMonth11,
      w.hostSettingsMonth12,
    ][m - 1];

/// How a schedule reads (§7): 「每天 09:00」「工作日 10:00」「每 30 分钟」「12 月 12 日 15:00 一次」; the expression itself when
/// it is not one of those.
String cronWhen(Map schedule) {
  switch (schedule['kind']) {
    case 'every':
      final m = RegExp(r'^(\d+)([mhd])$').firstMatch('${schedule['every'] ?? ''}'.trim());
      if (m == null) return rootNow.hostSettingsCronEveryRaw('${schedule['every']}');
      final n = int.parse(m.group(1)!);
      final minutes = n * switch (m.group(2)) { 'h' => 60, 'd' => 1440, _ => 1 };
      if (minutes % 1440 == 0) return minutes == 1440 ? rootNow.hostSettingsCronOnceADay : rootNow.hostSettingsCronEveryDays(minutes ~/ 1440);
      if (minutes % 60 == 0) return rootNow.hostSettingsCronEveryHours(minutes ~/ 60);
      return rootNow.hostSettingsCronEveryMinutes(minutes);
    case 'at':
      final at = '${schedule['at'] ?? ''}';
      final t = DateTime.tryParse(at)?.toLocal();
      return t == null ? rootNow.hostSettingsCronOnceAtRaw(at) : rootNow.hostSettingsCronOnceAt(_month(rootNow, t.month), t.day, '${_two(t.hour)}:${_two(t.minute)}');
    case 'cron':
      final expr = '${schedule['expr'] ?? ''}'.trim();
      final zone = _zoneLabel(schedule['tz']);
      final w = rootNow;
      final f = expr.split(RegExp(r'\s+'));
      final words = () {
        if (f.length != 5 || f[2] != '*' || f[3] != '*') return null;
        final minute = int.tryParse(f[0]);
        final hours = _cronField(f[1], 0, 23);
        final days = _cronField(f[4], 0, 7, days: true);
        if (minute == null || minute > 59 || hours == null || hours.isEmpty || hours.length > 4 || days == null) return null;
        final times = (hours.toList()..sort()).map((h) => '${_two(h)}:${_two(minute)}').join(w.hostSettingsListComma);
        final d = days.toList()..sort();
        return switch (d.join(',')) {
          _ when d.length == 7 => w.hostSettingsCronDaily(times),
          '1,2,3,4,5' => w.hostSettingsCronWeekdays(times),
          '0,6' => w.hostSettingsCronWeekends(times),
          _ => w.hostSettingsCronWeekly(d.map((x) => _weekday(w, x)).join(w.hostSettingsListComma), times),
        };
      }();
      final when = words ?? 'cron $expr';
      return zone == null ? when : w.hostSettingsCronZone(when, zone);
  }
  return '—';
}

/// The fields of [jobs] that are the jobs, by id.
Map<String, Map<String, dynamic>> _defs(List<Map<String, dynamic>> jobs) => {for (final j in jobs) '${j['id']}': CronJob(j).definition};

/// The Host settings page's edits, held until 「写入」 (spec §3.5). The base is what the device last said; an edit is
/// kept only while it differs from the base, so a value the page never touched is written back as it was.
class HostSettingsDraft extends ChangeNotifier {
  /// [soul]: what `host_get` said of SOUL.md (`{file, rev, levels}`, or `{error}`); null from a service before the
  /// soul matrix. [cron]: what it said of the scheduled jobs. [scope]: what it said of CORE.md's 「## 范围」
  /// (`{file, rev, text}`, or `{error}`); null from a service before the directory.
  HostSettingsDraft(Map component, int componentRev, Map? hostConfig, String? hostRev, {Map? soul, Map? cron, Map? scope})
      : _component = _map(component),
        _componentRev = componentRev,
        _host = hostConfig == null ? null : _map(hostConfig),
        _hostRev = hostRev {
    _takeSoul(soul);
    _cronFrom(cron);
    _takeScope(scope);
  }

  /// SOUL.md's levels by key (null: 未设); null when the device said nothing of it.
  Map<String, int?>? _soul;
  String? _soulRev;
  String? _soulProblem;

  void _takeSoul(Map? v) {
    _soulProblem = v?['error'] is String ? v!['error'] as String : null;
    final levels = v?['levels'];
    if (levels is! Map) {
      _soul = null;
      _soulRev = null;
      return;
    }
    _soul = {
      for (final t in soulTraits)
        t.key: switch (levels[t.key]) { final num n when n == n.toInt() && n >= 1 && n <= 5 => n.toInt(), _ => null },
    };
    _soulRev = v!['rev'] as String?;
  }

  /// The device can have the soul matrix written.
  bool get hasSoul => _soul != null;

  /// Why SOUL.md could not be read, as the device said it.
  String? get soulProblem => _soulProblem;
  String? get soulRev => _soulRev;

  /// The level (1–5) of trait [key] as the page has it; null: 未设.
  int? soulLevel(String key) => _get('s.$key') as int?;
  void setSoul(String key, int level) => _put('s.$key', level);
  Map<String, int?> get soulLevels => {for (final t in soulTraits) t.key: soulLevel(t.key)};

  /// CORE.md's 「## 范围」 as the device said it (who-directory spec §5.5); null when it said nothing of it.
  String? _scope;
  String? _scopeRev;
  String? _scopeProblem;

  void _takeScope(Map? v) {
    _scopeProblem = v?['error'] is String ? v!['error'] as String : null;
    final text = v?['text'];
    _scope = text is String ? text : null;
    _scopeRev = text is String ? v!['rev'] as String? : null;
  }

  /// The device can have the scope written.
  bool get hasScope => _scope != null;

  /// Why CORE.md could not be read, as the device said it.
  String? get scopeProblem => _scopeProblem;
  String? get scopeRev => _scopeRev;

  /// The scope as the page has it; the device trims it too, so spaces at either end are no change.
  String get scopeText => '${_get('scope') ?? ''}';
  set scopeText(String v) => _put('scope', v.trim());

  /// The jobs the device said (`host_get` → `cron`); null: it says nothing of them (an older service) or could not read them.
  List<Map<String, dynamic>>? _cronBase;
  String? _cronRev;

  /// Why the jobs cannot be read, when the device said so.
  String? cronProblem;

  /// The jobs as the page has them; null: as the device said.
  List<Map<String, dynamic>>? _cronEdit;

  void _cronFrom(Map? cron) {
    if (cron == null || cron['jobs'] is! List) {
      cronProblem = cron?['error'] as String?;
      return;
    }
    cronProblem = null;
    _cronBase = [for (final j in cron['jobs'] as List) if (j is Map) _map(j)];
    _cronRev = cron['rev'] as String?;
  }

  /// Whether the device has scheduled jobs to show (a service that knows them).
  bool get hasCron => _cronBase != null;

  List<CronJob> get cronJobs => [for (final j in _cronEdit ?? _cronBase ?? const <Map<String, dynamic>>[]) CronJob(j)];

  /// How many jobs differ from what the device said: added, removed or changed.
  int get cronChanges {
    final edit = _cronEdit, base = _cronBase;
    if (edit == null || base == null) return 0;
    final a = _defs(base), b = _defs(edit);
    return {...a.keys, ...b.keys}.where((k) => !_eq(a[k], b[k])).length;
  }

  void _setCron(List<Map<String, dynamic>> jobs) {
    final base = _cronBase;
    _cronEdit = base != null && _eq(_defs(jobs), _defs(base)) && jobs.length == base.length ? null : jobs;
    notifyListeners();
  }

  /// [job] in place of the one with its id, or added at the end.
  void putCronJob(Map<String, dynamic> job) {
    final jobs = [for (final j in cronJobs) j.raw];
    final i = jobs.indexWhere((j) => j['id'] == job['id']);
    if (i < 0) {
      jobs.add(job);
    } else {
      final was = jobs[i];
      jobs[i] = {...was, ...job};
      // Another command is not the one the device's fingerprint names.
      if (!_eq(was['payload'], job['payload'])) jobs[i].remove('sig');
    }
    _setCron(jobs);
  }

  /// Whether job [id] on the page differs from what the device said (or is not there): its 批准 waits for 写入.
  bool cronEdited(String id) {
    final base = _cronBase, edit = _cronEdit;
    if (base == null || edit == null) return false;
    final was = _defs(base)[id], now = _defs(edit)[id];
    return was == null || !_eq(was, now);
  }

  void removeCronJob(String id) => _setCron([for (final j in cronJobs) if (j.id != id) j.raw]);

  void setCronEnabled(String id, bool on) => _setCron([for (final j in cronJobs) j.id == id ? {...j.raw, 'enabled': on} : j.raw]);

  /// Puts the jobs on what the device says now (`host_get` → `cron`, or a `host_cron` answer); the page's own list stays
  /// while it differs.
  void rebaseCron(Map cron) {
    _cronFrom(cron);
    final edit = _cronEdit, base = _cronBase;
    if (edit != null && base != null && _eq(_defs(edit), _defs(base)) && edit.length == base.length) _cronEdit = null;
    notifyListeners();
  }

  Map<String, dynamic> _component;
  int _componentRev;
  Map<String, dynamic>? _host;
  String? _hostRev;
  final _edits = <String, Object?>{};

  /// A new picture for the Host (PNG or JPEG bytes), sent with `host_set`; null: the one it has stays.
  Uint8List? _avatar;
  Uint8List? get avatar => _avatar;
  set avatar(Uint8List? v) {
    _avatar = v;
    notifyListeners();
  }

  int get componentRev => _componentRev;
  String? get hostRev => _hostRev;

  /// Whether `rapp-host.json` is there to edit.
  bool get hasHostFile => _host != null;

  // Field keys: 'c.x' is a component setting, 'h.x' a top-level key of rapp-host.json, 'h.report.x' and 'h.profile.x' inside.
  Object? _base(String key) {
    if (key == 'scope') return _scope;
    final p = key.split('.');
    if (p[0] == 's') return _soul?[p[1]];
    if (p[0] == 'c') {
      return _component[p[1]] ??
          switch (p[1]) { 'patrol' => false, 'start' => hostDefaultStart, 'name' => hostDefaultName, _ => null };
    }
    final h = _host ?? const <String, dynamic>{};
    if (p[1] == 'maze') return _mazeBase(_map(h['maze']), p.sublist(2));
    return switch (p.length == 3 ? '${p[1]}.${p[2]}' : p[1]) {
      'every_minutes' => h['every_minutes'] ?? 15,
      'blocked_rounds' => h['blocked_rounds'] ?? 0,
      'watch' => h['watch'] ?? const <Object?>[],
      'report.bad' || 'report.recovered' || 'report.status' || 'report.decide' || 'report.daily' =>
        _map(h['report'])[p[2]] ?? true,
      'profile.name' || 'profile.call' || 'profile.since' => _map(h['profile'])[p[2]],
      'profile.versions' => _map(h['profile'])['versions'] ?? const <Object?>[],
      _ => null,
    };
  }

  /// `maze.<path>` in [maze] (the file's block), its default when the file does not say.
  static Object? _mazeBase(Map<String, dynamic> maze, List<String> path) {
    Object? file = maze;
    Object? def = mazeDefaults;
    for (final k in path) {
      file = file is Map ? file[k] : null;
      def = def is Map ? def[k] : null;
    }
    return file ?? def;
  }

  Object? _get(String key) => _edits.containsKey(key) ? _edits[key] : _base(key);

  void _put(String key, Object? v) {
    if (_eq(v, _base(key))) {
      _edits.remove(key);
    } else {
      _edits[key] = v;
    }
    notifyListeners();
  }

  /// How many fields differ from the base: 「改了 N 处」.
  int get changes =>
      _edits.keys.where((k) => !k.startsWith('h.maze.dream.')).length +
      // The dream window is one change, made in one dialog, whichever of its three fields it changed.
      (_edits.keys.any((k) => k.startsWith('h.maze.dream.')) ? 1 : 0) +
      (_avatar == null ? 0 : 1) +
      cronChanges;

  void revert() {
    if (changes == 0) return;
    _edits.clear();
    _avatar = null;
    _cronEdit = null;
    notifyListeners();
  }

  int get everyMinutes => _int(_get('h.every_minutes'), 15);
  set everyMinutes(int v) => _put('h.every_minutes', v);
  int get frequencyIndex => frequencyStops.place(everyMinutes).index;

  /// Moving the slider to stop [i] sets that stop's value; not moving it leaves an off-stop value as it is.
  set frequencyIndex(int i) => everyMinutes = frequencyStops.values[i];
  bool get frequencyCustom => frequencyStops.place(everyMinutes).custom;

  int get blockedRounds => _int(_get('h.blocked_rounds'), 0);
  set blockedRounds(int v) => _put('h.blocked_rounds', v);
  int get promptIndex => promptStops.place(blockedRounds).index;
  set promptIndex(int i) => blockedRounds = promptStops.values[i];
  bool get promptCustom => promptStops.place(blockedRounds).custom;

  /// 迷宫 (host roles and maze spec §11): the quota's stop, the nap switch and the dream window.
  int get mazeShareIndex => mazeStops.place(_int(_get('h.maze.share'), 30)).index;
  set mazeShareIndex(int i) => _put('h.maze.share', mazeStops.values[i]);
  bool get napOn => _get('h.maze.nap.on') != false;
  int get napIdleMinutes => _int(_get('h.maze.nap.idle_minutes'), 20);
  set napOn(bool v) => _put('h.maze.nap.on', v);
  ({String start, String end, bool adapt}) get dream => (
    start: '${_get('h.maze.dream.start')}',
    end: '${_get('h.maze.dream.end')}',
    adapt: _get('h.maze.dream.adapt') != false,
  );
  set dream(({String start, String end, bool adapt}) v) {
    _put('h.maze.dream.start', v.start);
    _put('h.maze.dream.end', v.end);
    _put('h.maze.dream.adapt', v.adapt);
  }

  /// The whole `maze` block as the page has it: the edits on the file's values, the defaults where neither says.
  Map<String, dynamic> get _mazeBlock => {
    'share': _get('h.maze.share'),
    'nap': {for (final k in const ['on', 'idle_minutes', 'max_minutes']) k: _get('h.maze.nap.$k')},
    'dream': {for (final k in const ['start', 'end', 'adapt']) k: _get('h.maze.dream.$k')},
  };

  ({bool bad, bool recovered, bool status, bool decide, bool daily}) get report => (
        bad: _get('h.report.bad') == true,
        recovered: _get('h.report.recovered') == true,
        status: _get('h.report.status') == true,
        decide: _get('h.report.decide') == true,
        daily: _get('h.report.daily') == true,
      );
  set report(({bool bad, bool recovered, bool status, bool decide, bool daily}) r) {
    _put('h.report.bad', r.bad);
    _put('h.report.recovered', r.recovered);
    _put('h.report.status', r.status);
    _put('h.report.decide', r.decide);
    _put('h.report.daily', r.daily);
  }

  bool get patrol => _get('c.patrol') == true;
  set patrol(bool v) => _put('c.patrol', v);

  /// `{every_minutes, text}` or null: none.
  Map<String, dynamic>? get say => _get('c.say') is Map ? _map(_get('c.say')) : null;
  set say(Map<String, dynamic>? v) => _put('c.say', v);

  String get dir => '${_get('c.dir') ?? ''}';
  set dir(String v) => _put('c.dir', v);

  List<String> get start => [for (final s in _list(_get('c.start'))) '$s'];
  set start(List<String> v) => _put('c.start', v);
  String get tool => toolOf(start);

  String get termName => '${_get('c.name') ?? ''}';
  set termName(String v) => _put('c.name', v);

  List<String> get watch => [for (final s in _list(_get('h.watch'))) '$s'];
  set watch(List<String> v) => _put('h.watch', v);

  String get name => '${_get('h.profile.name') ?? ''}';
  set name(String v) => _put('h.profile.name', v);
  String get call => '${_get('h.profile.call') ?? ''}';
  set call(String v) => _put('h.profile.call', v);

  /// 它叫你 differs from what the file says.
  bool get callChanged => _edits.containsKey('h.profile.call');
  String get since => '${_get('h.profile.since') ?? ''}';
  set since(String v) => _put('h.profile.since', v);
  List<Map<String, dynamic>> get versions => [for (final v in _list(_get('h.profile.versions'))) _map(v)];
  set versions(List<Map<String, dynamic>> v) => _put('h.profile.versions', v);

  /// The profile as the page has it now: the file's whole, the edits on top.
  Map<String, dynamic> get profile {
    final p = {..._map(_host?['profile'])};
    for (final k in ['name', 'call', 'since', 'versions']) {
      if (_edits.containsKey('h.profile.$k')) p[k] = _edits['h.profile.$k'];
    }
    return p;
  }

  /// Only what changed: the component settings (the whole config, its edits on top, at its `rev`) and the
  /// `host_set` body (the changed top-level keys of rapp-host.json, whole, and the new avatar, at its `rev`; `install`
  /// when the AI tool changed).
  ({Map<String, dynamic>? component, Map<String, dynamic>? hostSet, Map<String, dynamic>? soul, Map<String, dynamic>? cron, Map<String, dynamic>? scope})
      pending() {
    final c = {for (final e in _edits.entries) if (e.key.startsWith('c.')) e.key.substring(2): e.value};
    Map<String, dynamic>? component;
    if (c.isNotEmpty) {
      final config = {..._component};
      c.forEach((k, v) => v == null ? config.remove(k) : config[k] = v);
      component = {'config': config, 'rev': _componentRev};
    }
    final set = <String, dynamic>{};
    final h = _host ?? const <String, dynamic>{};
    if (_edits.keys.any((k) => k.startsWith('h.report.'))) {
      set['report'] = {..._map(h['report']), for (final k in _reportKeys) k: _get('h.report.$k')};
    }
    for (final k in ['every_minutes', 'blocked_rounds', 'watch']) {
      if (_edits.containsKey('h.$k')) set[k] = _edits['h.$k'];
    }
    if (_edits.keys.any((k) => k.startsWith('h.profile.'))) set['profile'] = profile;
    // The settings page writes the whole block (rapp-patrol `edit::KEYS` takes `maze` whole).
    if (_edits.keys.any((k) => k.startsWith('h.maze.'))) set['maze'] = _mazeBlock;
    final tool = installTool;
    Map<String, dynamic>? hostSet;
    final pic = _avatar;
    if (set.isNotEmpty || pic != null || tool != null) {
      hostSet = {
        if (set.isNotEmpty || pic != null) 'rev': _hostRev,
        if (set.isNotEmpty) 'set': set,
        if (pic != null) 'avatar': base64Encode(pic),
        'install': ?tool,
      };
    }
    final levels = {for (final e in _edits.entries) if (e.key.startsWith('s.')) e.key.substring(2): e.value};
    final jobs = _cronEdit;
    final cron = jobs == null || cronChanges == 0
        ? null
        : <String, dynamic>{'act': 'put', 'rev': _cronRev ?? '', 'jobs': [for (final j in jobs) CronJob(j).definition]};
    return (
      component: component,
      hostSet: hostSet,
      soul: levels.isEmpty ? null : {'rev': _soulRev, 'levels': levels},
      cron: cron,
      scope: _edits.containsKey('scope') ? {'rev': _scopeRev, 'text': _edits['scope']} : null,
    );
  }

  /// The AI tool to install when the start command's tool changed; null when it did not (or it is no program's name).
  String? get installTool {
    if (!_edits.containsKey('c.start')) return null;
    final now = toolOf(start);
    final was = _list(_base('c.start'));
    if (installable case final only? when !only.contains(now)) return null;
    return !hostProgramOk(now) || now == toolOf(was.isEmpty ? hostDefaultStart : [for (final s in was) '$s']) ? null : now;
  }

  /// What the device can install (`hostInstallable`); null: any program.
  Set<String>? installable;

  /// What the last [writeDraft] wrote but has to tell (the service could not add a rule to the AI tool's settings):
  /// not a failure (review N2).
  final List<String> notes = [];

  /// What a 写入 now is about (apply-now spec §3): the edits, each one's value before it, and the parts `host_act apply`
  /// names; kept for 「重试」 and 「退回上次」. [avatarBefore]: the picture the Host has now, when a new one is on the page.
  HostSettingsSnapshot snapshot({Uint8List? avatarBefore}) {
    final cron = cronChanges > 0 ? _cronEdit : null;
    final parts = <String>{
      for (final k in _edits.keys)
        if (k.startsWith('s.'))
          'soul'
        else if (k.startsWith('h.report.') || const {'h.every_minutes', 'h.blocked_rounds', 'h.watch', 'c.patrol'}.contains(k))
          'patrol'
        else if (k.startsWith('h.profile.'))
          k.substring('h.profile.'.length)
        else if (k == 'c.start')
          'start',
      if (installTool != null) ...['harness', 'skills'],
      if (cron != null) 'cron',
      if (_avatar != null) 'avatar',
    };
    return HostSettingsSnapshot._(
      edits: Map.of(_edits),
      before: {for (final k in _edits.keys) k: _base(k)},
      cronEdit: cron == null ? null : [for (final j in cron) Map.of(j)],
      cronBefore: cron == null ? null : [for (final j in _cronBase ?? const <Map<String, dynamic>>[]) Map.of(j)],
      avatar: _avatar,
      avatarBefore: _avatar == null ? null : avatarBefore,
      parts: [for (final p in _applyParts) if (parts.contains(p)) p],
    );
  }

  /// Puts [s]'s edits back on the page ([back]: false, for 「重试」), or the values before them ([back]: true, for
  /// 「退回上次」); whatever else the page held is dropped. What the device has already is no edit.
  void restore(HostSettingsSnapshot s, {required bool back}) {
    _edits.clear();
    (back ? s.before : s.edits).forEach((k, v) {
      if (!_eq(v, _base(k))) _edits[k] = v;
    });
    _cronEdit = null;
    if (back ? s.cronBefore : s.cronEdit case final jobs?) _setCron([for (final j in jobs) Map.of(j)]);
    _avatar = back ? (s.avatarWritten ? s.avatarBefore : null) : (s.avatarWritten ? null : s.avatar);
    notifyListeners();
  }

  /// Puts the edits on a new base (what the device says now, or what was just written); an edit the new base already
  /// has is no edit any more.
  void rebase({Map? hostConfig, String? hostRev, Map? component, int? componentRev, Map? soul, Map? scope}) {
    if (soul != null) _takeSoul(soul);
    if (scope != null) _takeScope(scope);
    if (hostConfig != null) _host = _map(hostConfig);
    if (hostRev != null) _hostRev = hostRev;
    if (component != null) _component = _map(component);
    if (componentRev != null) _componentRev = componentRev;
    _edits.removeWhere((k, v) => _eq(v, _base(k)));
    notifyListeners();
  }
}

/// A 写入 of the soul matrix that a service on the way did not pass on; [who] is whose rApp that is ([hostOldWho]).
String soulOldText(String who) => rootNow.hostSettingsSoulOld(who);

/// A 写入 of the scope that a service on the way did not pass on, as [soulOldText].
String scopeOldText(String who) => rootNow.hostSettingsScopeOld(who);

/// Whose rApp may have dropped the soul matrix: this computer's own service passes the request on ([ownService]) to
/// the device named [name], unless it is this one ([local]); without one, the device alone.
String hostOldWho({required bool ownService, required bool local, required String name}) =>
    ownService ? (local ? rootNow.hostSettingsWhoThisComputer : rootNow.hostSettingsWhoThisOr(name)) : rootNow.hostSettingsWhoNamed(name);

/// A 写入 that found the files changed elsewhere: the page has the newest, with its edits on top.
String get hostStaleText => rootNow.hostSettingsStale;

/// What a service says of a `host_set` past its time (`WRITE_SLOW`): the write goes on behind it. The service's own
/// words, compared: not translated.
const hostWriteSlow = '写得太慢，没等到结果：可能已经写进去了，刷新看看';

/// What an older service says then (`SLOW`): its write goes on behind it too.
const _oldSlow = '读 Host 目录太慢，过一会儿再试';

bool _isSlow(String why) => why.contains(hostWriteSlow) || why.contains(_oldSlow);

/// The codes a service gives those two (i18n spec §2.3): judged first, as the words may be in another language.
const _slowCodes = {'hset_write_slow', 'hset_slow'};

/// A failed reply [r] is a slow one.
bool _slowReply(Map r) => _slowCodes.contains(r['code']) || _isSlow('${r['error'] ?? ''}');

/// A thrown [e] is a slow one.
bool _slowError(Object e) => e is ServiceException ? _slowCodes.contains(e.code) || _isSlow(e.said) : _isSlow(_why(e));

/// A failed reply's words in the app's language (its codes), else as the service said them.
String _replyWhy(Map r, RootL10n w) => compFailureNow(r) ?? '${r['error'] ?? w.hostSettingsUnknownError}';

/// Writes [d]'s edits in parts, each if it has edits: the component settings through [comps], `rapp-host.json`, the
/// jobs through [hostCron], and then SOUL.md and CORE.md's 「## 范围」 each through a [hostSet] of its own. Both are tried; null when all went, else the reason in words, naming the part that did not.
/// A part that went is the base now; a stale one is rebased onto what the device holds.
Future<String?> writeDraft(
  HostSettingsDraft d, {
  required ComponentsSource comps,
  required Future<Map<String, dynamic>> Function(Map) hostSet,
  Future<Map<String, dynamic>> Function()? hostGet,
  String? oldWho,
  Future<Map<String, dynamic>> Function(Map)? hostCron,
}) async {
  final w = rootNow;
  final p = d.pending();
  d.notes.clear();
  final failed = <String>[];
  var stale = false;
  // What the device says of [doc] (`soul` or `scope`), a file written alone, as the new base.
  void take(String doc, Map now) => doc == 'soul' ? d.rebase(soul: now) : d.rebase(scope: now);
  // A part past its time may be written behind it: read again ([hostGet]) and see. Null: it is.
  // [doc]: `soul` or `scope`, a file written alone; null: rapp-host.json.
  Future<String?> slow(String part, {String? doc}) async {
    if (hostGet == null) return w.hostSettingsPartSlow(part);
    final Map<String, dynamic> got;
    try {
      got = await hostGet();
    } catch (_) {
      return w.hostSettingsPartSlow(part);
    }
    if (doc != null) {
      if (got[doc] case final Map now) take(doc, now);
      final left = doc == 'soul' ? d._edits.keys.any((k) => k.startsWith('s.')) : d._edits.containsKey('scope');
      return left ? w.hostSettingsPartSlowNotSeen(part) : null;
    }
    final cfg = got['config'];
    d.rebase(hostConfig: cfg is Map ? cfg : null, hostRev: got['rev'] as String?);
    final pic = d._avatar;
    final picLeft = pic != null && _map(_map(cfg)['profile'])['avatar'] != avatarFileName(pic);
    if (d._edits.keys.any((k) => k.startsWith('h.')) || picLeft) {
      return w.hostSettingsPartSlowNotSeen(part);
    }
    d._avatar = null;
    return null;
  }
  // A file written alone, [doc] being its key (`soul`, `scope`) in `host_set` and `host_get`: [body] sent at its rev;
  // stale, the device's version taken. [part] names it in a failure; [oldText] is said of an ok without [doc] back,
  // which a service on the way (this device's own, older) dropped: nothing was written.
  Future<void> alone(String doc, Map<String, dynamic> body, String part, String oldText) async {
    Future<void> fail(String why, bool isSlow) async {
      if (!isSlow) {
        failed.add(w.hostSettingsPartFailed(part, why));
      } else if (await slow(part, doc: doc) case final s?) {
        failed.add(s);
      }
    }

    try {
      final r = await hostSet({doc: body});
      if (r['error'] == 'stale') {
        stale = true;
        if (r[doc] case final Map now) take(doc, now);
      } else if (r['error'] != null || r['ok'] == false) {
        await fail(_replyWhy(r, w), _slowReply(r));
      } else if (r[doc] case final Map now) {
        take(doc, now);
      } else {
        failed.add(oldText);
      }
    } catch (e) {
      await fail(_why(e), _slowError(e));
    }
  }

  final c = p.component;
  if (c != null) {
    try {
      final r = await comps.set('host', config: _map(c['config']), rev: c['rev'] as int);
      final item = r.item;
      d.rebase(component: item.config, componentRev: item.rev);
      stale = stale || r.stale;
    } catch (e) {
      failed.add(w.hostSettingsPartFailed(w.hostSettingsPartComponent, _why(e)));
    }
  }
  final h = p.hostSet;
  if (h != null) {
    try {
      final r = await hostSet(h);
      if (r['error'] == 'stale') {
        stale = true;
        d.rebase(hostConfig: r['config'] is Map ? r['config'] as Map : null, hostRev: r['rev'] as String?);
      } else if (r['error'] != null || r['ok'] == false) {
        final why = _replyWhy(r, w);
        if (!_slowReply(r)) {
          failed.add(w.hostSettingsPartFailed(w.hostSettingsPartConfig, why));
        } else if (await slow(w.hostSettingsPartConfig) case final s?) {
          failed.add(s);
        }
      } else {
        final cfg = {..._map(d._host), ..._map(h['set'])};
        // The service named the picture in the profile: so does the base, or a later profile edit would drop it.
        if (d._avatar case final pic?) {
          cfg['profile'] = {..._map(cfg['profile']), 'avatar': avatarFileName(pic)};
          d._avatar = null;
        }
        d.rebase(hostConfig: cfg, hostRev: r['rev'] as String?);
        // What installing could not add to the tool's settings (the rules that keep the Host off rApp's data): said,
        // as the service words it; the write itself went.
        if (r['warnings'] case final List w) d.notes.addAll([for (final s in w) '$s']);
        // Installing may have put the place of the skills in `watch`: the draft takes the file as it is now, or a
        // later `watch` edit would drop it.
        if (h['install'] != null && hostGet != null) {
          try {
            final got = await hostGet();
            if (got['config'] case final Map now) d.rebase(hostConfig: now, hostRev: got['rev'] as String?);
          } catch (_) {}
        }
      }
    } catch (e) {
      final why = _why(e);
      if (!_slowError(e)) {
        failed.add(w.hostSettingsPartFailed(w.hostSettingsPartConfig, why));
      } else if (await slow(w.hostSettingsPartConfig) case final s?) {
        failed.add(s);
      }
    }
  }
  final j = p.cron;
  if (j != null && hostCron != null) {
    try {
      final r = await hostCron(j);
      if (r['error'] == 'stale') {
        stale = true;
        d.rebaseCron(r);
      } else if (r['error'] != null || r['ok'] == false) {
        failed.add(w.hostSettingsPartFailed(w.hostSettingsPartCron, _replyWhy(r, w)));
      } else {
        d._cronEdit = null;
        d.rebaseCron(r);
      }
    } catch (e) {
      failed.add(w.hostSettingsPartFailed(w.hostSettingsPartCron, _why(e)));
    }
  }
  // SOUL.md, then CORE.md's 「## 范围」 (who-directory spec §5.5): a service takes each only alone.
  final who = oldWho ?? w.hostSettingsWhoThisDevice;
  if (p.soul case final s?) await alone('soul', s, w.hostSettingsPartSoul, soulOldText(who));
  if (p.scope case final s?) await alone('scope', s, w.hostSettingsPartScope, scopeOldText(who));
  if (failed.isEmpty && !stale) return null;
  return [...failed, if (stale) hostStaleText].join(w.hostSettingsListSemicolon);
}

// ---- 模型 (model tier spec §5) ----

/// One row of MODELS.md's table, as the device says it: a maker's id, a model's id, a depth (0 L M H XH MX) and a tier
/// (top strong mid light).
class HostModelRow {
  const HostModelRow(this.vendor, this.model, this.effort, this.tier);
  final String vendor, model, effort, tier;

  static HostModelRow? from(Object? v) {
    if (v is! Map) return null;
    final [a, b, c, d] = [for (final k in ['vendor', 'model', 'effort', 'tier']) v[k]];
    if (a is! String || b is! String || c is! String || d is! String) return null;
    return HostModelRow(a, b, c, d);
  }

  Map<String, String> toJson() => {'vendor': vendor, 'model': model, 'effort': effort, 'tier': tier};

  /// The same maker, model and depth: what the table has once.
  bool sameAs(HostModelRow o) => o.vendor == vendor && o.model == model && o.effort == effort;

  HostModelRow withTier(String t) => HostModelRow(vendor, model, effort, t);
}

/// A line of the table the device could not read: its number, as it is written, and why.
typedef HostModelsBad = ({int line, String text, String why});

/// MODELS.md as `host_get` (or a `host_set`) said it: its revision, the rows, 「哪类活用哪一档」 (null: not there),
/// whether the owner confirmed it and whether it is still rApp's draft, the lines not read; [problem] when it could not
/// be read at all.
class HostModels {
  const HostModels({this.rev, this.rows = const [], this.uses, this.confirmed = false, this.draft = false, this.errors = const [], this.problem});

  factory HostModels.from(Map m) {
    if (m['error'] case final String e) return HostModels(problem: e);
    return HostModels(
      rev: m['rev'] as String?,
      rows: [for (final r in _list(m['rows'])) ?HostModelRow.from(r)],
      uses: m['uses'] as String?,
      confirmed: m['confirmed'] == true,
      draft: m['draft'] == true,
      errors: [
        for (final e in _list(m['errors']))
          if (e is Map) (line: _int(e['line'], 0), text: '${e['text'] ?? ''}', why: '${e['why'] ?? ''}'),
      ],
    );
  }

  final String? rev;
  final List<HostModelRow> rows;
  final String? uses;
  final bool confirmed, draft;
  final List<HostModelsBad> errors;
  final String? problem;

  /// 确认 can be pressed: every line read, and at least one row.
  bool get canConfirm => problem == null && errors.isEmpty && rows.isNotEmpty;
}

/// The 模型 tab's words.
String get hostModelsUnconfirmedText => rootNow.hostSettingsModelsUnconfirmed;
String get hostModelsConfirmedText => rootNow.hostSettingsModelsConfirmed;
String get hostModelsErrorsText => rootNow.hostSettingsModelsErrors;
String get hostModelsEmptyText => rootNow.hostSettingsModelsEmpty;
String get hostModelsStaleText => rootNow.hostSettingsModelsStale;
String get hostModelsNoUsesText => rootNow.hostSettingsModelsNoUses;

/// `host_set`'s body for the model policy: `models` alone, at [m]'s revision; [rows] and [uses] when they change,
/// [confirm] to record the rows as the owner's. The device writes no rows over lines of the table it could not read
/// unless [dropUnreadable] (「删掉读不懂的行」).
Map<String, dynamic> hostModelsBody(HostModels m, {List<HostModelRow>? rows, String? uses, bool confirm = false, bool dropUnreadable = false}) => {
      'models': {
        'rev': m.rev,
        if (rows != null) 'rows': [for (final r in rows) r.toJson()],
        'uses': ?uses,
        if (confirm) 'confirm': true,
        if (dropUnreadable) 'drop_unreadable': true,
      },
    };

/// Writes [body] through [hostSet]: what MODELS.md is now ([now]; null when the device did not say), and what to tell
/// the owner ([said]; null when it went).
Future<({HostModels? now, String? said})> writeHostModels(Future<Map<String, dynamic>> Function(Map) hostSet, Map body,
    {String? oldWho}) async {
  final w = rootNow;
  try {
    final r = await hostSet(body);
    final now = r['models'] is Map ? HostModels.from(r['models'] as Map) : null;
    if (r['error'] == 'stale') return (now: now, said: hostModelsStaleText);
    if (r['error'] != null || r['ok'] == false) {
      return (now: now, said: w.hostSettingsPartFailed(w.hostSettingsPartModels, _replyWhy(r, w)));
    }
    // An ok with nothing back: a service on the way dropped it, nothing was written.
    if (now == null) return (now: null, said: w.hostSettingsModelsOld(oldWho ?? w.hostSettingsWhoThisDevice));
    return (now: now, said: null);
  } catch (e) {
    return (now: null, said: w.hostSettingsPartFailed(w.hostSettingsPartModels, _why(e)));
  }
}

/// A model·depth the 模型 tab offers (「＋」, 「加一个」, a cell tapped): the maker as a row writes it ([known]: one the table
/// has), the model as a row writes it (the table's id, or the id the Host's AI tool takes), the depth, the name to show,
/// and the tier it goes into from 「加一个」: the table's, else that of the family the table matches, else 中.
class HostModelOption {
  const HostModelOption({required this.vendor, required this.model, required this.effort, required this.name, required this.tier});
  final String vendor, model, name;
  final Effort effort;
  final Tier tier;

  Vendor? get known => vendorOf(vendor);

  /// As a key and in tests: 「anthropic/claude-opus-5-5·H」.
  String get id => '$vendor/$model·${effort.abbr}';

  /// What it says: 「Opus 5.5 · H」.
  String get label => '$name · ${effort.abbr}';

  HostModelRow row(Tier into) => HostModelRow(vendor, model, effort.abbr, into.name);

  bool isRow(HostModelRow r) => r.vendor == vendor && r.model == model && r.effort == effort.abbr;

  HostModelOption named(String n) => HostModelOption(vendor: vendor, model: model, effort: effort, name: n, tier: tier);

  @override
  String toString() => id;
}

/// One maker's options: those to show at once, and those under 「更多」.
typedef HostModelGroup = ({String vendor, List<HostModelOption> first, List<HostModelOption> more});

/// The models the Host's own AI tool lists (`host_get`'s `model_list`, SF-261214-02): opencode's and agy's, each id as
/// the tool takes it and the name it shows (null: none).
typedef HostToolModels = ({String prog, List<({String id, String? name})> models});

/// [v] (`host_get`'s `model_list`) read; null when it is not there (an older device, a tool of one maker, a list not
/// read) or has no model.
HostToolModels? hostToolModels(Object? v) {
  if (v is! Map || v['prog'] is! String) return null;
  final models = [
    for (final m in _list(v['models']))
      if (m is Map && m['id'] is String && (m['id'] as String).trim().isNotEmpty)
        (id: (m['id'] as String).trim(), name: m['name'] is String && (m['name'] as String).trim().isNotEmpty ? (m['name'] as String).trim() : null),
  ];
  return models.isEmpty ? null : (prog: v['prog'] as String, models: models);
}

final _depthTail = RegExp(r'-(none|minimal|low|medium|high|xhigh|max)$');

/// The table's model that [id] is exactly (its maker's prefix, `opencode/`, and a depth at its end, agy's `-high`,
/// left out): not a family match, so 「claude-opus-4-5」 is not 「Opus 5.5」.
TableModel? hostTableModelOf(ModelTable? table, String id) {
  if (table == null) return null;
  final s = id.trim().toLowerCase();
  final bare = s.substring(s.lastIndexOf('/') + 1);
  final stripped = bare.replaceFirst(_depthTail, '').replaceFirst(RegExp(r'-tiered$'), '');
  return table.model(bare) ??
      table.model(stripped) ??
      table.models.where((m) => m.id.replaceAll('.', '-') == stripped).firstOrNull;
}

/// The choices of 「加一个」, 「＋」 and a cell, but those [have] lists: from the Host's AI tool's own list where the device
/// gives one ([tool]; opencode, agy), else from [table] (each maker, its models at each depth it has); a maker a group.
List<HostModelGroup> hostModelChoices(ModelTable table, List<HostModelRow> have, {HostToolModels? tool}) {
  final options = tool == null ? _tableOptions(table) : _toolOptions(table, tool);
  final out = <HostModelGroup>[];
  for (final vendor in [
    for (final v in Vendor.values)
      if (options.any((o) => o.vendor == v.name)) v.name,
    ...{for (final o in options) o.vendor}.where((v) => vendorOf(v) == null),
  ]) {
    var os = [
      for (final o in options)
        if (o.vendor == vendor && !have.any(o.isRow)) o,
    ];
    // Two providers of one model (opencode's `ones/…` and `opencode/…`): each says which.
    os = [
      for (final o in os)
        if (os.where((x) => x.name == o.name && x.effort == o.effort).length > 1 && o.model.contains('/'))
          o.named(rootNow.hostSettingsModelProvider(o.name, o.model.substring(0, o.model.lastIndexOf('/'))))
        else
          o,
    ];
    if (os.isEmpty) continue;
    // A tool's list: each model once at H at once, its other depths under 「更多」.
    final o = tool == null
        ? pickerOrderBy(os, tier: (o) => o.tier, effort: (o) => o.effort)
        : (first: os.where((o) => o.effort == Effort.high).toList(), more: os.where((o) => o.effort != Effort.high).toList());
    out.add((vendor: vendor, first: o.first, more: o.more));
  }
  return out;
}

List<HostModelOption> _tableOptions(ModelTable table) {
  final defaults = ModelPolicy.defaults(table);
  return [
    for (final v in Vendor.values)
      if (table.efforts[v] case final efforts?)
        for (final m in table.models.where((m) => m.vendor == v))
          for (final e in efforts) HostModelOption(vendor: v.name, model: m.id, effort: e, name: m.name, tier: defaults.tierOf(m, e) ?? m.tier),
  ];
}

/// A tool's models: the maker as the table detects it, else the first word of the id (`glm`, `kimi`); each at the
/// depth its id says (agy's `-high`), else at each depth the maker has (L M H for a maker the table does not know),
/// else (agy, where the depth is part of the model) at H.
List<HostModelOption> _toolOptions(ModelTable table, HostToolModels tool) {
  final defaults = ModelPolicy.defaults(table);
  final out = <HostModelOption>[];
  for (final m in tool.models) {
    final model = m.id.toLowerCase();
    // What MODELS.md can hold.
    if (model.length > 80 || !RegExp(r'^[a-z0-9._:/-]+$').hasMatch(model)) continue;
    final seen = table.identify(model);
    final exact = hostTableModelOf(table, model);
    final known = exact?.vendor ?? seen.vendor;
    final vendor = known?.name ?? RegExp(r'^[a-z]+').firstMatch(seen.plain)?[0] ?? 'other';
    final depthInName = agyDepth(tool.prog, model);
    final efforts = switch ((tool.prog, depthInName, known)) {
      (_, final e?, _) => [e],
      ('agy', _, _) => [Effort.high],
      (_, _, final v?) => table.efforts[v] ?? Effort.values,
      _ => const [Effort.low, Effort.medium, Effort.high],
    };
    // The tool's own name, less a depth it adds (「Gemini 4 Neon (High)」); else the id without its provider.
    final own = m.name?.replaceFirst(RegExp(r'\s*\([^)]*\)\s*$'), '').trim();
    final shown = exact?.name ?? (own != null && own.isNotEmpty && depthInName != null ? own : m.name) ?? model.substring(model.lastIndexOf('/') + 1);
    for (final e in efforts) {
      final tier = exact != null ? defaults.tierOf(exact, e) ?? exact.tier : seen.model?.tier ?? Tier.mid;
      out.add(HostModelOption(vendor: vendor, model: model, effort: e, name: shown, tier: tier));
    }
  }
  return out;
}

/// The depth agy's model [id] carries (`gemini-4-neon-high`); null for another tool, or an id that carries none.
Effort? agyDepth(String prog, String id) => prog == 'agy' ? parseEffort(_depthTail.firstMatch(id)?[1]) : null;

/// One line of the 模型 tab's matrix (SF-261213-03): a maker as MODELS.md names it ([known]: the table's), and its rows
/// in each tier, the deepest first (MX XH H M L 0).
typedef HostModelLine = ({String vendor, Vendor? known, Map<Tier, List<HostModelRow>> cells});

/// [rows] as the matrix has them: a line for each maker that has a row, in the table's order, makers the table does
/// not know last (in the order MODELS.md has them). Rows of one maker, tier and depth keep MODELS.md's order.
List<HostModelLine> hostModelMatrix(List<HostModelRow> rows) {
  final seen = <String>[];
  for (final r in rows) {
    if (!seen.contains(r.vendor)) seen.add(r.vendor);
  }
  final ids = [
    for (final v in Vendor.values)
      if (seen.contains(v.name)) v.name,
    ...seen.where((id) => vendorOf(id) == null),
  ];
  int depth(HostModelRow r) => effortOfAbbr(r.effort)?.index ?? -1;
  return [
    for (final id in ids)
      (
        vendor: id,
        known: vendorOf(id),
        cells: {
          for (final tier in Tier.values)
            tier: () {
              final at = [
                for (final (i, r) in rows.indexed)
                  if (r.vendor == id && tierOf(r.tier) == tier) (i, r),
              ]..sort((a, b) => depth(b.$2) != depth(a.$2) ? depth(b.$2).compareTo(depth(a.$2)) : a.$1.compareTo(b.$1));
              return [for (final (_, r) in at) r];
            }(),
        },
      ),
  ];
}

/// How a cell of the matrix names [r]'s model: the table's name (else its id as it is) without the maker's name that
/// the line already shows (「DeepSeek V4 Pro」 is 「V4 Pro」; 「GPT」 and 「Gemini」 are the model's own).
String hostModelCellName(HostModelRow r) {
  final table = ModelTable.current;
  // A tool's id: the table's name for it, else the id without its provider (opencode's `opencode/`).
  final name = hostTableModelOf(table, r.model)?.name ?? r.model.substring(r.model.lastIndexOf('/') + 1);
  final maker = switch (vendorOf(r.vendor)) { final v? => table?.vendorNames[v], _ => null };
  if (maker != null && name.length > maker.length + 1 && name.toLowerCase().startsWith('${maker.toLowerCase()} ')) {
    return name.substring(maker.length + 1);
  }
  return name;
}

/// What a cell says of [r]: 「V4 Pro · H」.
String hostModelCellText(HostModelRow r) => '${hostModelCellName(r)} · ${r.effort}';

/// The file the service writes [bytes] to (`edit::avatar_name`): by their first bytes.
String avatarFileName(Uint8List bytes) =>
    bytes.length >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8 && bytes[2] == 0xff ? 'avatar.jpg' : 'avatar.png';

String _why(Object e) => '$e'.replaceFirst(RegExp(r'^[A-Za-z]*Exception: '), '');

// ---- 写入即生效、立即上岗、重新上岗 (apply-now spec 2026-12-11 §3–§4, §6.1) ----

/// The parts `host_act apply` knows, in the order they are sent.
const _applyParts = ['name', 'call', 'since', 'versions', 'soul', 'skills', 'start', 'harness', 'patrol', 'cron', 'avatar'];

/// A 写入 as it was asked ([HostSettingsDraft.snapshot]).
class HostSettingsSnapshot {
  HostSettingsSnapshot._({
    required this.edits,
    required this.before,
    required this.cronEdit,
    required this.cronBefore,
    required this.avatar,
    required this.avatarBefore,
    required this.parts,
  });

  /// The edits by field key, and what each field was before them.
  final Map<String, Object?> edits, before;

  /// The jobs as the page had them, and as the device had them; null: the jobs were not changed.
  final List<Map<String, dynamic>>? cronEdit, cronBefore;

  /// The new picture, and the one the Host had (null: not known, it stays as it is on 退回).
  final Uint8List? avatar, avatarBefore;

  /// What `host_act apply` is told changed.
  final List<String> parts;

  /// The new picture went (a 重试 sends it no more; a 退回 sends the old one).
  bool avatarWritten = false;
}

/// What a device answered `host_act` (or what came instead: a refusal, no answer).
class HostActResult {
  const HostActResult({
    required this.ok,
    this.error,
    this.told = false,
    this.later = false,
    this.resumed,
    this.note,
    this.term,
    this.old = false,
    this.instead,
  });

  factory HostActResult.from(Map m) => HostActResult(
        ok: m['ok'] == true,
        error: m['ok'] == true
            ? null
            : (m['error'] == null ? rootNow.hostSettingsNotApplied : compFailureNow(m) ?? hostActWhy('${m['error']}')),
        told: m['told'] == true,
        later: m['later'] == true,
        resumed: m['resumed'] is bool ? m['resumed'] as bool : null,
        note: m['note'] is String ? serviceWordNow(m['note_code'] as String?, argsOf(m['note_args'])) ?? m['note'] as String : null,
        term: m['term'] is String ? m['term'] as String : null,
      );

  final bool ok;

  /// Why it did not take effect, in the device's words.
  final String? error;

  /// apply: the Host was told to read its files again; the new start command waits for 重新上岗.
  final bool told, later;

  /// restart: whether it took up the conversation it had; [note] says so when not.
  final bool? resumed;
  final String? note;

  /// The Host's terminal now.
  final String? term;

  /// The device's rApp has no `host_act`.
  final bool old;

  /// An apply that could not be asked but needs none: what the page says after 「写好了，」.
  final String? instead;
}

String get hostApplyOldText => rootNow.hostSettingsApplyOld;
String get hostApplyOffText => rootNow.hostSettingsApplyOff;
String get hostActOldText => rootNow.hostSettingsActOld;
String get hostActNoAnswer => rootNow.hostSettingsActNoAnswer;

/// After 「退回上次」 took effect.
String get hostBackText => rootNow.hostSettingsBack;

/// How long the app waits for a `host_act`: past the device's own wait (30 s, restart 50 s), the hub's (60 s) and the
/// service's for another device (75 s).
Duration hostActWait(String act) => Duration(seconds: act == 'restart' ? 95 : 85);

/// What a device that has no `host_act` answers: these words only (not every error with `unknown` in it).
const _oldWords = {'old version', 'unknown cmd', 'unknown op'};

/// The words the services and the hub refuse with (theirs, in English: never translated), as the page says them.
String? _actWord(String why) {
  final w = rootNow;
  return switch (why) {
    'no reply' || 'unsure' => w.hostSettingsActNoReply,
    'offline' || 'timed out' => w.hostSettingsActOffline,
    'service not running' => w.hostSettingsActNoService,
    'not trusted' => w.hostSettingsActNotTrusted,
    'component_off' => w.hostSettingsActOffDuty,
    'unknown name' || 'unknown host' => w.hostSettingsActUnknownDevice,
    'bad request' => w.hostSettingsActBadRequest,
    'not supported' => w.hostSettingsActNotSupported,
    _ => null,
  };
}

/// [why] in words for the page: a refusal it knows in its own words, another without a Chinese character with what it said.
String hostActWhy(String why) {
  final w = why.trim();
  if (_actWord(w) case final s?) return s;
  if (w.runes.any((r) => r >= 0x4e00 && r <= 0x9fff)) return w;
  return rootNow.hostSettingsActFailedCode(w);
}

/// Asks [ask] (a `host_act` [act]) and reads its answer; a refusal or no answer within [wait] is a result too. An
/// apply a device cannot be asked (an older rApp, the Host off) is no failure: the write went.
Future<HostActResult> askHostAct(String act, Future<Map<String, dynamic>> Function() ask, {Duration? wait}) async {
  try {
    return HostActResult.from(await ask().timeout(wait ?? hostActWait(act)));
  } on TimeoutException {
    return HostActResult(ok: false, error: hostActNoAnswer);
  } catch (e) {
    // Compared as the service said it: a ServiceException's message is in the app's language.
    final why = (e is ServiceException ? e.said : _why(e)).trim();
    if (_oldWords.contains(why)) {
      return act == 'apply'
          ? HostActResult(ok: true, old: true, instead: hostApplyOldText)
          : HostActResult(ok: false, old: true, error: hostActOldText);
    }
    if (why == 'component_off' && act == 'apply') return HostActResult(ok: true, instead: hostApplyOffText);
    return HostActResult(ok: false, error: e is ServiceException && e.code != null ? hostActWhy(e.message) : hostActWhy(why));
  }
}

/// What the page says after a 写入 that took effect: with [notes], they come after it as a reminder, not as a failure.
String appliedText(HostActResult r, List<String> notes) {
  final w = rootNow;
  final head = r.instead != null
      ? w.hostSettingsWroteInstead(r.instead!)
      : [w.hostSettingsApplied, if (r.told) w.hostSettingsAppliedTold, if (r.later) w.hostSettingsAppliedLater].join(' · ');
  return notes.isEmpty ? head : w.hostSettingsAppliedNotes(head, notes.join(w.hostSettingsListSemicolon));
}

/// What a Host in state [state] (its terminal's `ps`) is doing that 重新上岗 cuts off; null: nothing.
String? hostBusyWord(String? state) =>
    switch (state) { 'working' => rootNow.hostSettingsBusyWorking, 'blocked' => rootNow.hostSettingsBusyBlocked, _ => null };

String hostRestartQuestion(String name, String? busy) =>
    busy == null ? rootNow.hostSettingsRestartQuestion(name) : rootNow.hostSettingsRestartQuestionBusy(name, busy);

String hostRestartedText(String name, HostActResult r) =>
    r.resumed == false
        ? rootNow.hostSettingsRestartedNew(name, r.note ?? rootNow.hostSettingsRestartNoResume)
        : rootNow.hostSettingsRestartedResumed(name);

String hostOnboardedText(String name) => rootNow.hostSettingsOnboarded(name);

/// A 写入, 立即上岗 or 重新上岗 that did not take effect.
String hostNotAppliedText(String why) => rootNow.hostSettingsNotAppliedWhy(why);

/// The banner a 写入 (or an act) that did not take effect leaves on the page (spec §3): [why], and which buttons.
class HostApplyProblem {
  const HostApplyProblem(this.why, {this.retry = false, this.back = false});
  final String why;
  final bool retry, back;
}

/// 写入 then 生效 (spec §3): [write] writes the page's draft (null: all of it went, else why not), then [apply] asks
/// the device to take it up now. What did not take effect stays in [problem] until a button is used or a later 写入
/// takes; 「退回上次」 goes to what the device had before the 写入 that left it. 立即上岗 / 重新上岗 leave a banner of their
/// own ([actProblem], 「重试」 only), so that the 写入's and its 「退回上次」 stay.
class HostApply extends ChangeNotifier {
  HostApply({required this.write, required this.apply});
  final Future<String?> Function() write;
  final Future<HostActResult> Function(List<String> parts) apply;

  HostApplyProblem? _problem;
  HostApplyProblem? get problem => _problem;

  /// What a 立即上岗 / 重新上岗 left that did not take effect.
  HostApplyProblem? _actProblem;
  HostApplyProblem? get actProblem => _actProblem;

  bool _busy = false;
  bool get busy => _busy;

  HostSettingsSnapshot? _snap;

  /// The act [actProblem] is about, how its success reads, and whether it is 重新上岗 (asked again before a 重试).
  ({Future<HostActResult?> Function() f, String Function(HostActResult) ok, bool restart})? _act;

  /// 「重试」 of [actProblem] is 重新上岗: the page asks first, as it did the first time.
  bool get retryAsks => _act?.restart == true;

  /// 「写入」: [wrote] when every part went (and nothing was stale); [said] what to say when it took effect.
  Future<({bool wrote, String? said})> save(HostSettingsDraft d, {Uint8List? avatarBefore}) {
    final s = _snap = d.snapshot(avatarBefore: avatarBefore);
    return _run(d, s, back: false);
  }

  /// [actProblem]'s 「重试」: the same act again.
  Future<String?> retryAct() async {
    final a = _act;
    if (a == null) return null;
    return act(a.f, a.ok, restart: a.restart);
  }

  /// 「重试」: the same 写入 again.
  Future<({bool wrote, String? said})> retry(HostSettingsDraft d) async {
    final s = _snap;
    if (s == null) return (wrote: false, said: null);
    d.restore(s, back: false);
    return _run(d, s, back: false);
  }

  /// 「退回上次」: what the device had before, written back and taken up.
  Future<({bool wrote, String? said})> back(HostSettingsDraft d) {
    final s = _snap;
    if (s == null) return Future.value((wrote: false, said: null));
    d.restore(s, back: true);
    return _run(d, s, back: true);
  }

  Future<({bool wrote, String? said})> _run(HostSettingsDraft d, HostSettingsSnapshot s, {required bool back}) async {
    _busy = true;
    notifyListeners();
    String? wrote;
    try {
      wrote = await write();
    } catch (e) {
      wrote = rootNow.hostSettingsNotSaved(_why(e));
    }
    if (!back && s.avatar != null && d.avatar == null) s.avatarWritten = true;
    final notes = [...d.notes];
    final r = await apply(s.parts);
    _busy = false;
    final failed = wrote != null && wrote != hostStaleText;
    String? said;
    if (!failed && r.ok) {
      _problem = null;
      if (back) _snap = null;
      said = wrote ?? (back ? hostBackText : appliedText(r, notes));
    } else {
      final why = [?(failed ? wrote : null), if (!r.ok) r.error ?? rootNow.hostSettingsNotApplied].join(rootNow.hostSettingsListSemicolon);
      _problem = back ? HostApplyProblem(rootNow.hostSettingsBackFailed(why)) : HostApplyProblem(hostNotAppliedText(why), retry: true, back: true);
      if (back) _snap = null;
    }
    notifyListeners();
    return (wrote: !back && wrote == null, said: said);
  }

  /// 立即上岗 / 重新上岗 ([restart]) from the page: [f] (null: one is already under way); what [ok] says when it took
  /// effect, else null and [actProblem] with 「重试」 only (a failed 重新上岗 does not take the settings back). The 写入's
  /// banner is left as it is.
  Future<String?> act(Future<HostActResult?> Function() f, String Function(HostActResult) ok, {bool restart = false}) async {
    _busy = true;
    notifyListeners();
    final r = await f();
    _busy = false;
    String? said;
    if (r == null) {
      // Nothing was asked.
    } else if (r.ok) {
      _actProblem = null;
      _act = null;
      said = ok(r);
    } else {
      _actProblem = HostApplyProblem(hostNotAppliedText(r.error ?? rootNow.hostSettingsNotApplied), retry: true);
      _act = (f: f, ok: ok, restart: restart);
    }
    notifyListeners();
    return said;
  }
}
