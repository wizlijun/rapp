// AI 用量 (device-tokens spec 2026-12-01): one device's snapshot as its service sends it (the same shape locally and
// through the hub), the tasks and daily rows asked for on demand, and the words the screens use for them. The service
// does every sum and every level; this only reads what it concluded and says it.
import 'dart:math' as math;

import 'l10n/root/root_now.dart';

double? _dn(Object? v) => v is num ? v.toDouble() : null;
int _i(Object? v) => v is num ? v.toInt() : 0;
int? _in(Object? v) => v is num ? v.toInt() : null;
String? _s(Object? v) => v is String && v.isNotEmpty ? v : null;
List<String> _strs(Object? v) => [for (final x in v is List ? v : const []) if (x is String) x];
List<Map<String, dynamic>> _maps(Object? v) =>
    [for (final x in v is List ? v : const []) if (x is Map) Map<String, dynamic>.from(x)];

/// A quota warning's level (spec §10): 正常, 注意 (orange), 危险 (red).
enum AiLevel { ok, warn, danger }

AiLevel aiLevelOf(Object? v) => switch (v) {
      'warn' => AiLevel.warn,
      'danger' => AiLevel.danger,
      _ => AiLevel.ok,
    };

AiLevel aiMaxLevel(AiLevel a, AiLevel b) => a.index >= b.index ? a : b;

/// The four kinds of token. The main number holds input, cache writes and output; cache reads are said apart (many,
/// and they hardly count against a quota).
class AiTokens {
  const AiTokens({this.input = 0, this.cacheWrite = 0, this.cacheRead = 0, this.output = 0});
  final int input, cacheWrite, cacheRead, output;

  int get main => input + cacheWrite + output;
  bool get isEmpty => main == 0 && cacheRead == 0;

  static AiTokens fromJson(Object? v) {
    if (v is! Map) return const AiTokens();
    return AiTokens(
        input: _i(v['input']), cacheWrite: _i(v['cache_write']), cacheRead: _i(v['cache_read']), output: _i(v['output']));
  }
}

/// One quota window: `{kind, model?, used_pct, resets_at, read_at, level, eta_min?, recovered?}`.
class AiWindow {
  const AiWindow({
    required this.kind,
    this.model,
    this.usedPct = 0,
    this.resetsAt,
    this.readAt,
    this.level = AiLevel.ok,
    this.etaMin,
    this.recovered = false,
  });

  /// `5h`, `week`, or another length (`7d`, `24h`).
  final String kind;

  /// For quotas counted per model (agy).
  final String? model;
  final double usedPct;
  final int? resetsAt, readAt;
  final AiLevel level;

  /// At the last 30 minutes' pace it runs out in this many minutes, before it resets.
  final int? etaMin;

  /// Past its reset time: 已恢复, never the old number.
  final bool recovered;

  double get used => recovered ? 0 : usedPct;
  int get left => (100 - used).round().clamp(0, 100);

  /// Over the line (spec §10): 注意 or 危险, or the speed forecast says it runs out before it resets.
  bool get over => !recovered && (level != AiLevel.ok || etaMin != null);

  /// The level it counts as: the forecast alone is 注意.
  AiLevel get shown => recovered ? AiLevel.ok : (etaMin != null ? aiMaxLevel(level, AiLevel.warn) : level);

  static AiWindow? fromJson(Object? v) {
    if (v is! Map || v['kind'] is! String) return null;
    return AiWindow(
      kind: v['kind'] as String,
      model: _s(v['model']),
      usedPct: _dn(v['used_pct']) ?? 0,
      resetsAt: _in(v['resets_at']),
      readAt: _in(v['read_at']),
      level: aiLevelOf(v['level']),
      etaMin: _in(v['eta_min']),
      recovered: v['recovered'] == true,
    );
  }
}

/// A monthly fee as the person paid it.
class AiFee {
  const AiFee(this.amount, this.currency);
  final double amount;
  final String currency;

  static AiFee? fromJson(Object? v) {
    if (v is! Map) return null;
    final a = _dn(v['amount']);
    return a == null ? null : AiFee(a, _s(v['currency']) ?? 'USD');
  }
}

/// One subscription the device counts.
class AiSub {
  const AiSub({
    required this.provider,
    this.name = '',
    this.plan = 'unknown',
    this.planSource = 'auto',
    this.caps = const [],
    this.windows = const [],
    this.level = AiLevel.ok,
    this.readAt,
    this.account,
    this.accountHint,
    this.quotaLink,
    this.monthlyFee,
  });

  final String provider, name, plan, planSource;
  final List<String> caps;
  final List<AiWindow> windows;
  final AiLevel level;
  final int? readAt;

  /// The account, hashed: only compared, never shown ([accountHint] is the masked word).
  final String? account, accountHint;

  /// Claude and agy: whether their status bar is linked; null for the ones that need no link.
  final bool? quotaLink;
  final AiFee? monthlyFee;

  /// `api` and `none` have no quota.
  bool get quotaPlan => plan != 'api' && plan != 'none';

  /// The window with the least left (the first of equals).
  AiWindow? get tightest {
    AiWindow? out;
    for (final w in windows) {
      if (out == null || w.used > out.used) out = w;
    }
    return out;
  }

  /// When the quota the card shows was read: its tightest window's reading, else the subscription's.
  int? get quotaReadAt => tightest?.readAt ?? readAt;

  /// The highest level among the subscription's own and its windows'.
  AiLevel get worst => windows.fold(level, (a, w) => aiMaxLevel(a, w.shown));

  static AiSub? fromJson(Object? v) {
    if (v is! Map || v['provider'] is! String) return null;
    return AiSub(
      provider: v['provider'] as String,
      name: _s(v['name']) ?? '',
      plan: _s(v['plan']) ?? 'unknown',
      planSource: _s(v['plan_source']) ?? 'auto',
      caps: _strs(v['caps']),
      windows: [for (final w in v['windows'] is List ? v['windows'] as List : const []) ?AiWindow.fromJson(w)],
      level: aiLevelOf(v['level']),
      readAt: _in(v['read_at']),
      account: _s(v['account']),
      accountHint: _s(v['account_hint']),
      quotaLink: v['quota_link'] is bool ? v['quota_link'] as bool : null,
      monthlyFee: AiFee.fromJson(v['monthly_fee']),
    );
  }
}

/// One model's use in a period or a task; [usd] null when it has no price.
class AiModelUse {
  const AiModelUse(this.provider, this.model, this.tokens, this.usd);
  final String provider, model;
  final AiTokens tokens;
  final double? usd;

  static AiModelUse? fromJson(Object? v) {
    if (v is! Map) return null;
    return AiModelUse(_s(v['provider']) ?? '', _s(v['model']) ?? '', AiTokens.fromJson(v['tokens']), _dn(v['usd']));
  }
}

/// A period's cost, in US dollars: [real] is paid (API plans), [equiv] is the API price of what subscriptions did.
class AiCost {
  const AiCost({this.real, this.equiv, this.unpriced = false});
  final double? real, equiv;

  /// Some model had no price: the sums leave it out.
  final bool unpriced;

  bool get isEmpty => real == null && equiv == null;

  /// What the bar chart measures: paid and equivalent together.
  double get total => (real ?? 0) + (equiv ?? 0);

  static AiCost fromJson(Object? v) {
    if (v is! Map) return const AiCost();
    return AiCost(real: _dn(v['real']), equiv: _dn(v['equiv']), unpriced: v['unpriced'] == true);
  }
}

/// Today, this week, this month, or one day of the daily table.
class AiPeriod {
  const AiPeriod({
    this.date,
    this.tasks = 0,
    this.busyMin = 0,
    this.workMin = 0,
    this.tokens = const AiTokens(),
    this.byModel = const [],
    this.byProvider = const {},
    this.cost = const AiCost(),
    this.feeUsd,
  });

  /// `YYYY-MM-DD` for a day.
  final String? date;
  final int tasks, busyMin, workMin;
  final AiTokens tokens;
  final List<AiModelUse> byModel;
  final Map<String, ({double usd, bool unpriced})> byProvider;
  final AiCost cost;

  /// This month's fees, in US dollars (month only).
  final double? feeUsd;

  /// Some model had no price, in the sum or a provider.
  bool get unpriced => cost.unpriced || byProvider.values.any((p) => p.unpriced);

  /// The day, for a daily row; null when it has no readable date.
  DateTime? get day => date == null ? null : DateTime.tryParse(date!);

  static AiPeriod? fromJson(Object? v) {
    if (v is! Map) return null;
    final bp = v['by_provider'];
    return AiPeriod(
      date: _s(v['date']),
      tasks: _i(v['tasks']),
      busyMin: _i(v['busy_min']),
      workMin: _i(v['work_min']),
      tokens: AiTokens.fromJson(v['tokens']),
      byModel: [for (final m in v['by_model'] is List ? v['by_model'] as List : const []) ?AiModelUse.fromJson(m)],
      byProvider: {
        if (bp is Map)
          for (final e in bp.entries)
            if (e.value is Map)
              '${e.key}': (usd: _dn((e.value as Map)['usd']) ?? 0, unpriced: (e.value as Map)['unpriced'] == true),
      },
      cost: AiCost.fromJson(v['cost']),
      feeUsd: _dn(v['fee_usd']),
    );
  }

  /// The sum of [rows] (a page of the daily table).
  static AiPeriod sum(Iterable<AiPeriod> rows) {
    var tasks = 0, busy = 0, work = 0, input = 0, write = 0, read = 0, output = 0;
    double? real, equiv;
    var unpriced = false;
    for (final r in rows) {
      tasks += r.tasks;
      busy += r.busyMin;
      work += r.workMin;
      input += r.tokens.input;
      write += r.tokens.cacheWrite;
      read += r.tokens.cacheRead;
      output += r.tokens.output;
      if (r.cost.real != null) real = (real ?? 0) + r.cost.real!;
      if (r.cost.equiv != null) equiv = (equiv ?? 0) + r.cost.equiv!;
      unpriced |= r.unpriced;
    }
    return AiPeriod(
      tasks: tasks,
      busyMin: busy,
      workMin: work,
      tokens: AiTokens(input: input, cacheWrite: write, cacheRead: read, output: output),
      cost: AiCost(real: real, equiv: equiv, unpriced: unpriced),
    );
  }
}

/// A CLI found (or not) on the device, for the settings page.
class AiDetected {
  const AiDetected(
      {required this.provider, this.name = '', this.found = false, this.lastUsed, this.supported = false, this.caps = const []});
  final String provider, name;
  final bool found, supported;
  final int? lastUsed;
  final List<String> caps;

  static AiDetected? fromJson(Object? v) {
    if (v is! Map || v['provider'] is! String) return null;
    return AiDetected(
      provider: v['provider'] as String,
      name: _s(v['name']) ?? '',
      found: v['found'] == true,
      lastUsed: _in(v['last_used']),
      supported: v['supported'] == true,
      caps: _strs(v['caps']),
    );
  }
}

/// One device's AI usage snapshot.
class AiUsage {
  const AiUsage({
    this.at = 0,
    this.utcOffset,
    this.backfilling = false,
    this.currency = 'USD',
    this.perUsd = 1,
    this.pricedAt,
    this.subs = const [],
    this.today,
    this.week,
    this.month,
    this.detected = const [],
    this.config,
    this.configDetected = false,
  });

  /// Unix seconds the device made it.
  final int at;

  /// Seconds the device's clock is ahead of UTC (Tokyo 32400): which day its [today] covers. Null from a service
  /// before 2026-12-13.
  final int? utcOffset;

  /// Still reading the logs already there: 统计中….
  final bool backfilling;

  /// The display currency and its rate to the dollar.
  final String currency;
  final double perUsd;
  final String? pricedAt;
  final List<AiSub> subs;
  final AiPeriod? today, week, month;
  final List<AiDetected> detected;

  /// The component's settings as the device holds them (`{version, subscriptions, currency}`).
  final Map<String, dynamic>? config;
  final bool configDetected;

  AiSub? sub(String provider) => subs.where((s) => s.provider == provider).firstOrNull;

  static AiUsage fromJson(Map m) => AiUsage(
        at: _i(m['at']),
        utcOffset: _in(m['utc_offset']),
        backfilling: m['backfilling'] == true,
        currency: _s(m['currency']) ?? 'USD',
        perUsd: _dn(m['per_usd']) ?? 1,
        pricedAt: _s(m['priced_at']),
        subs: [for (final s in m['subscriptions'] is List ? m['subscriptions'] as List : const []) ?AiSub.fromJson(s)],
        today: AiPeriod.fromJson(m['today']),
        week: AiPeriod.fromJson(m['week']),
        month: AiPeriod.fromJson(m['month']),
        detected: [for (final d in m['detected'] is List ? m['detected'] as List : const []) ?AiDetected.fromJson(d)],
        config: m['config'] is Map ? Map<String, dynamic>.from(m['config'] as Map) : null,
        configDetected: m['config_detected'] == true,
      );
}

/// One task (an agent's session).
class AiTask {
  const AiTask({
    required this.id,
    this.provider = '',
    this.title = '',
    this.project = '',
    this.cwd = '',
    this.term,
    this.start = 0,
    this.last = 0,
    this.workMin = 0,
    this.segments = const [],
    this.tokens = const AiTokens(),
    this.cost,
    this.byModel = const [],
    this.subTokens,
    this.subUsd,
    this.model,
  });

  final String id, provider, title, project, cwd;

  /// The rapp terminal it runs in, while it is open.
  final String? term;
  final int start, last, workMin;
  final List<(int, int)> segments;
  final AiTokens tokens;

  /// US dollars; null when it has none (no price, `none`, or no tokens).
  final double? cost;
  final List<AiModelUse> byModel;

  /// What its subtasks used, already inside the totals.
  final AiTokens? subTokens;
  final double? subUsd;

  /// The model of its own latest usage: what it is on now. Null from a service before 2026-12-12.
  final String? model;

  static AiTask? fromJson(Object? v) {
    if (v is! Map || v['id'] == null) return null;
    final sub = v['subtasks'];
    return AiTask(
      id: '${v['id']}',
      provider: _s(v['provider']) ?? '',
      title: _s(v['title']) ?? '',
      project: _s(v['project']) ?? '',
      cwd: _s(v['cwd']) ?? '',
      term: _s(v['term']),
      start: _i(v['start']),
      last: _i(v['last']),
      workMin: _i(v['work_min']),
      segments: [
        for (final s in v['segments'] is List ? v['segments'] as List : const [])
          if (s is List && s.length == 2 && s[0] is num && s[1] is num) ((s[0] as num).toInt(), (s[1] as num).toInt()),
      ],
      tokens: AiTokens.fromJson(v['tokens']),
      cost: _dn(v['cost']),
      byModel: [for (final m in v['by_model'] is List ? v['by_model'] as List : const []) ?AiModelUse.fromJson(m)],
      subTokens: sub is Map ? AiTokens.fromJson(sub['tokens']) : null,
      subUsd: sub is Map ? _dn(sub['usd']) : null,
      model: _s(v['model']),
    );
  }

  static List<AiTask> listFrom(Object? v) => [for (final t in v is List ? v : const []) ?AiTask.fromJson(t)];
}

/// The daily rows asked for, newest first, with the currency they are shown in.
class AiDaily {
  const AiDaily(this.days, {this.currency = 'USD', this.perUsd = 1});
  final List<AiPeriod> days;
  final String currency;
  final double perUsd;

  static AiDaily fromJson(Map m) => AiDaily(
        [for (final d in _maps(m['days'])) ?AiPeriod.fromJson(d)],
        currency: _s(m['currency']) ?? 'USD',
        perUsd: _dn(m['per_usd']) ?? 1,
      );
}

// ---- words ----

/// A provider as the screens name it.
String aiProviderName(String provider, [String name = '']) => switch (provider) {
      'claude' => 'Claude',
      'codex' => 'Codex',
      'agy' => 'agy',
      'gemini' => 'Gemini CLI',
      'opencode' => 'opencode',
      _ => name.isNotEmpty ? name : provider,
    };

/// The plans each provider can be set to by hand (settings page), in the order the service lists them.
const aiPlans = <String, List<String>>{
  'claude': ['claude-pro', 'claude-max-5x', 'claude-max-20x', 'claude-team', 'claude-enterprise'],
  'codex': ['chatgpt-plus', 'chatgpt-pro', 'chatgpt-business', 'chatgpt-enterprise'],
  'agy': ['google-ai-pro', 'google-ai-ultra'],
};

/// A plan's name: 「Max 20x」「Plus」「Google AI Pro」「API 按量」「只统计 token」「未知」.
String aiPlanName(String plan) => switch (plan) {
      'claude-pro' => 'Pro',
      'claude-max-5x' => 'Max 5x',
      'claude-max-20x' => 'Max 20x',
      'claude-team' => 'Team',
      'claude-enterprise' => 'Enterprise',
      'chatgpt-free' => 'Free',
      'chatgpt-plus' => 'Plus',
      'chatgpt-pro' => 'Pro',
      'chatgpt-business' => 'Business',
      'chatgpt-enterprise' => 'Enterprise',
      'google-ai-pro' => 'Google AI Pro',
      'google-ai-ultra' => 'Google AI Ultra',
      'api' => rootNow.aiUsagePlanApi,
      'none' => rootNow.aiUsagePlanTokensOnly,
      'unknown' || '' || 'auto' => rootNow.aiUsagePlanUnknown,
      _ => plan,
    };

/// A model as a short word: 「opus」 for `claude-opus-5-6`, 「Pro」 (with [cap]) for `gemini-3-pro`, 「carbon」 for
/// `gemini-4-carbon-high` or `Gemini 4 Carbon (High)`, 「hydrogen」 for `gemini-4-hydrogen-tiered-high`.
String aiModelShort(String model, {bool cap = false}) {
  const drop = {
    'claude', 'gemini', 'gpt', 'models', 'tiered',
    'none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'extra', 'max',
  };
  var s = model.trim();
  final paren = RegExp(r'\(([^)]*)\)\s*$').firstMatch(s);
  if (paren != null && drop.contains(paren[1]!.trim().toLowerCase())) {
    s = s.substring(0, paren.start).trim();
  }
  final dot = s.indexOf('·');
  if (dot >= 0) s = s.substring(0, dot).trim();
  final parts = [
    for (final p in s.split(RegExp(r'[-_ /]')))
      if (p.isNotEmpty && !drop.contains(p.toLowerCase()) && !RegExp(r'^[\d.]+[a-z]?$').hasMatch(p)) p,
  ];
  if (parts.isEmpty) return model;
  final w = parts.join(' ');
  return cap ? '${w[0].toUpperCase()}${w.substring(1)}' : w;
}

/// The model a quota counts: 「Gemini」 for agy's `gemini` bucket, 「第三方」 for its `3p` (other makers' models),
/// 「Pro」 for `gemini-3-pro`.
String aiQuotaModel(String model) {
  if (model.toLowerCase() == '3p') return rootNow.aiUsageThirdParty;
  final s = aiModelShort(model, cap: true);
  return s.isEmpty ? model : '${s[0].toUpperCase()}${s.substring(1)}';
}

/// A window's length: 「5 小时」「本周」「7 天」.
String aiWindowName(String kind) {
  if (kind == '5h') return rootNow.aiUsageWindow5h;
  if (kind == 'week' || kind == '7d') return rootNow.aiUsageWindowWeek;
  final m = RegExp(r'^(\d+)([hd])$').firstMatch(kind);
  if (m != null) {
    final n = int.parse(m[1]!);
    return m[2] == 'h' ? rootNow.aiUsageWindowHours(n) : rootNow.aiUsageWindowDays(n);
  }
  return kind;
}

DateTime aiTime(int unix) => DateTime.fromMillisecondsSinceEpoch(unix * 1000);
int aiUnix(DateTime t) => t.millisecondsSinceEpoch ~/ 1000;

String _two(int n) => n.toString().padLeft(2, '0');
String aiClock(DateTime t) => '${_two(t.hour)}:${_two(t.minute)}';
String aiWeekday(DateTime t) {
  final w = rootNow;
  return switch (t.weekday) {
    DateTime.monday => w.aiUsageWeekdayMon,
    DateTime.tuesday => w.aiUsageWeekdayTue,
    DateTime.wednesday => w.aiUsageWeekdayWed,
    DateTime.thursday => w.aiUsageWeekdayThu,
    DateTime.friday => w.aiUsageWeekdayFri,
    DateTime.saturday => w.aiUsageWeekdaySat,
    _ => w.aiUsageWeekdaySun,
  };
}

/// 「12-01 周二」, for a daily row.
String aiDayWord(DateTime d) => '${_two(d.month)}-${_two(d.day)} ${aiWeekday(d)}';

/// When a window comes back: 「2h14m 后恢复」 within 12 hours, else 「周四 09:00 恢复」; 「已恢复」 when past.
String aiResetWord(AiWindow w, DateTime now) {
  final r = w.resetsAt;
  if (w.recovered) return rootNow.aiUsageRecovered;
  if (r == null) return '';
  final secs = r - aiUnix(now);
  if (secs <= 0) return rootNow.aiUsageRecovered;
  if (secs < 12 * 3600) {
    final mins = (secs / 60).ceil();
    final h = mins ~/ 60, m = mins % 60;
    return rootNow.aiUsageResetsIn(h == 0 ? '${m}m' : (m == 0 ? '${h}h' : '${h}h${m}m'));
  }
  return rootNow.aiUsageResetsAt(_dayWord(aiTime(r), now));
}

/// The same in a sentence (需要你): 「2 小时 14 分后恢复」「周六 21:00 恢复」.
String aiResetSentence(AiWindow w, DateTime now) {
  final r = w.resetsAt;
  if (r == null) return '';
  final secs = r - aiUnix(now);
  final say = rootNow;
  if (secs <= 0) return say.aiUsageRecoveredInSentence;
  if (secs < 12 * 3600) {
    final mins = (secs / 60).ceil();
    final h = mins ~/ 60, m = mins % 60;
    if (h == 0) return say.aiUsageResetInMinutes(m);
    return m == 0 ? say.aiUsageResetInHours(h) : say.aiUsageResetInHoursMinutes(h, m);
  }
  return say.aiUsageResetAtInSentence(_dayWord(aiTime(r), now));
}

String _dayWord(DateTime t, DateTime now) {
  final days = DateTime(t.year, t.month, t.day).difference(DateTime(now.year, now.month, now.day)).inDays;
  if (days == 0) return rootNow.aiUsageTodayAt(aiClock(t));
  if (days == 1) return rootNow.aiUsageTomorrowAt(aiClock(t));
  if (days < 7) return '${aiWeekday(t)} ${aiClock(t)}';
  return '${t.month}-${t.day} ${aiClock(t)}';
}

/// How old a reading or a snapshot may be before it counts as out of date (spec §8): the card greys it then.
const aiStaleAfter = Duration(minutes: 30);

/// [unix] (a reading's or a snapshot's time) is more than [aiStaleAfter] before [now].
bool aiIsStale(int? unix, DateTime now) => unix != null && unix > 0 && aiUnix(now) - unix > aiStaleAfter.inSeconds;

/// When [unix] goes out of date; null when it has no time or already is.
DateTime? aiStaleAt(int? unix, DateTime now) {
  if (unix == null || unix <= 0 || aiIsStale(unix, now)) return null;
  return aiTime(unix + aiStaleAfter.inSeconds + 1);
}

/// When the numbers were last refreshed: 「14:20」 today, 「昨天 14:20」, else 「12-08 14:20」.
String aiRefreshWord(int unix, DateTime now) {
  final t = aiTime(unix);
  final days = DateTime(now.year, now.month, now.day).difference(DateTime(t.year, t.month, t.day)).inDays;
  if (days == 0) return aiClock(t);
  if (days == 1) return rootNow.aiUsageYesterdayAt(aiClock(t));
  return '${_two(t.month)}-${_two(t.day)} ${aiClock(t)}';
}

/// A reading older than 30 minutes: 「45 分钟前」「3 小时前」; null when fresh (spec §8).
String? aiStaleWord(int? readAt, DateTime now) {
  if (!aiIsStale(readAt, now)) return null;
  return _agoWord((aiUnix(now) - readAt!) ~/ 60);
}

String _agoWord(int mins) {
  final w = rootNow;
  if (mins < 60) return w.aiUsageMinutesAgo(mins);
  if (mins < 48 * 60) return w.aiUsageHoursAgo(mins ~/ 60);
  return w.aiUsageDaysAgo(mins ~/ (24 * 60));
}

/// 「3 分钟前」「1 小时前」「2 天前」, for 最近使用.
String aiAgoWord(int unix, DateTime now) {
  final mins = math.max(0, (aiUnix(now) - unix) ~/ 60);
  if (mins < 1) return rootNow.aiUsageJustNow;
  return _agoWord(mins);
}

/// Hours: 「6.2h」, 「102h」 from 100 on.
String aiHours(int minutes) {
  final h = minutes / 60;
  if (h >= 100) return '${h.round()}h';
  return '${h.toStringAsFixed(1)}h';
}

/// Tokens in millions: 「5.1M」「131M」「0.9M」, small ones in thousands.
String aiTokenWord(int n) {
  if (n >= 100000000) return '${(n / 1000000).round()}M';
  if (n >= 100000) return '${(n / 1000000).toStringAsFixed(1)}M';
  if (n >= 1000) return '${(n / 1000).round()}K';
  return '$n';
}

String _grouped(int n) {
  final s = n.abs().toString();
  final b = StringBuffer(n < 0 ? '-' : '');
  for (var i = 0; i < s.length; i++) {
    if (i > 0 && (s.length - i) % 3 == 0) b.write(',');
    b.write(s[i]);
  }
  return b.toString();
}

String aiCurrencySymbol(String currency) => switch (currency) {
      'CNY' => '¥',
      'JPY' => 'JP¥',
      _ => r'$',
    };

/// The display currencies the settings page offers, by code, with their names in the app's language.
Map<String, String> get aiCurrencies => {
      'USD': rootNow.aiUsageCurrencyUsd,
      'CNY': rootNow.aiUsageCurrencyCny,
      'JPY': rootNow.aiUsageCurrencyJpy,
    };

/// A number of money in [currency]: 「$41.3」「$1,050」「JP¥6,200」.
String aiAmount(double v, String currency) {
  final sym = aiCurrencySymbol(currency);
  if (currency == 'JPY' || v.abs() >= 1000) return '$sym${_grouped(v.round())}';
  return '$sym${v.toStringAsFixed(1)}';
}

/// Dollars shown in the display currency: 「≈$41.3」 for an equivalent ([equiv]), 「约¥297.4」 for a paid amount
/// converted, 「$12.0」 for a paid amount in dollars.
String aiMoney(double usd, {String currency = 'USD', double perUsd = 1, bool equiv = false}) {
  final converted = currency != 'USD';
  final amount = aiAmount(usd * (converted ? perUsd : 1), currency);
  if (equiv) return '≈$amount';
  return converted ? rootNow.aiUsageAbout(amount) : amount;
}

/// A cost as one word: 「≈$41.3」, 「$12.0」, or both apart 「实付 $12.0 · 折算 ≈$41.3」; null when it has none.
String? aiCostWord(AiCost c, {String currency = 'USD', double perUsd = 1}) {
  final real = c.real, equiv = c.equiv;
  String m(double v, bool e) => aiMoney(v, currency: currency, perUsd: perUsd, equiv: e);
  if (real != null && equiv != null) return rootNow.aiUsagePaidAndEquiv(m(real, false), m(equiv, true));
  if (real != null) return m(real, false);
  if (equiv != null) return m(equiv, true);
  return null;
}

/// 「月费 $200 · 约 5.3 倍」 beside this month's equivalent cost; null without a fee or an equivalent.
String? aiFeeWord(AiUsage u) {
  final month = u.month, fee = month?.feeUsd, equiv = month?.cost.equiv;
  if (fee == null || fee <= 0 || equiv == null) return null;
  final fees = [for (final s in u.subs) ?s.monthlyFee];
  final same = fees.isNotEmpty && fees.every((f) => f.currency == u.currency);
  final sum = fees.fold(0.0, (a, f) => a + f.amount);
  // A fee is a round number as people pay it: 「$200」, not 「$200.0」.
  final feeWord = same
      ? (sum == sum.roundToDouble() ? '${aiCurrencySymbol(u.currency)}${_grouped(sum.round())}' : aiAmount(sum, u.currency))
      : aiMoney(fee, currency: u.currency, perUsd: u.perUsd);
  return rootNow.aiUsageFeeTimes(feeWord, (equiv / fee).toStringAsFixed(1));
}

/// One subscription's part of the card's first line: 「Claude 剩 38%」, and whether its reading is out of date.
typedef AiQuotaPart = ({String text, bool stale});

/// The card's first line (spec §11.1): 「额度 Claude 剩 38% · Codex 剩 71%」, its parts, and the level its colour takes
/// (from the parts read in the last 30 minutes, with [now]; an out-of-date part is shown grey, not coloured); null
/// when no subscription has a quota to say.
({String text, AiLevel level, List<AiQuotaPart> parts})? aiQuotaLine(AiUsage u, {DateTime? now}) {
  final parts = <AiQuotaPart>[];
  var level = AiLevel.ok;
  for (final s in u.subs) {
    if (!s.quotaPlan) continue;
    final name = aiProviderName(s.provider, s.name);
    if (s.quotaLink == false) {
      parts.add((text: rootNow.aiUsageQuotaNotLinked(name), stale: false));
      continue;
    }
    final w = s.tightest;
    if (w == null) continue;
    final stale = now != null && aiIsStale(s.quotaReadAt, now);
    parts.add((
      text: w.model == null
          ? rootNow.aiUsageQuotaLeft(name, w.left)
          : rootNow.aiUsageQuotaLeftModel(name, w.left, aiQuotaModel(w.model!)),
      stale: stale,
    ));
    if (!stale) level = aiMaxLevel(level, s.worst);
  }
  if (parts.isEmpty) return null;
  return (text: rootNow.aiUsageQuotaLine(parts.map((p) => p.text).join(' · ')), level: level, parts: parts);
}

/// The card's second line: 「今天 7 个任务 · 工时 12.4h · 忙碌 6.2h · ≈$41.3」 (工时 first, as 今日算力 says them);
/// 「统计中…」 while backfilling; offline puts 「离线 · 截至 18:20」 first.
String aiTodayLine(AiUsage u, {bool offline = false}) {
  // Offline goes first: a long line is cut at its end, and that it is offline matters most (SF-261213-27).
  final w = rootNow;
  final parts = <String>[if (offline) w.aiUsageOfflineAsOf(aiClock(aiTime(u.at)))];
  if (u.backfilling) {
    parts.add(w.aiUsageCounting);
  } else {
    final d = u.today ?? const AiPeriod();
    parts.add(w.aiUsageTodayTasks(d.tasks));
    parts.add(w.aiUsageWorkTime(aiHours(d.workMin)));
    parts.add(w.aiUsageBusyTime(aiHours(d.busyMin)));
    final c = aiCostWord(d.cost, currency: u.currency, perUsd: u.perUsd);
    if (c != null) parts.add(c);
  }
  return parts.join(' · ');
}

/// 「按模型：Claude opus $35.2 · sonnet $2.1 · Codex $4.0」; null when there is no model.
String? aiModelsLine(AiPeriod p, {String currency = 'USD', double perUsd = 1}) {
  final by = <String, List<AiModelUse>>{};
  for (final m in p.byModel) {
    by.putIfAbsent(m.provider, () => []).add(m);
  }
  if (by.isEmpty) return null;
  final parts = <String>[];
  for (final MapEntry(key: provider, value: models) in by.entries) {
    final name = aiProviderName(provider);
    for (final (i, m) in models.indexed) {
      final short = aiModelShort(m.model);
      final money = m.usd == null ? '—' : aiAmount(m.usd! * (currency == 'USD' ? 1 : perUsd), currency);
      final label = short.isEmpty || short.toLowerCase() == name.toLowerCase() ? '' : '$short ';
      parts.add(i == 0 ? '$name $label$money' : '$label$money');
    }
  }
  return rootNow.aiUsageByModel(parts.join(' · '));
}

// ---- 需要你 (spec §12, §13) ----

/// One device's snapshot as 需要你 reads it.
typedef AiDeviceUsage = ({String id, String name, AiUsage usage});

/// One row of 需要你: a window of one account over the line, merged across the devices that share it.
class AiQuotaNeed {
  const AiQuotaNeed({
    required this.key,
    required this.provider,
    required this.text,
    required this.level,
    required this.devices,
  });

  /// The account and window it stands for, for 忽略.
  final String key;
  final String provider;
  final String text;
  final AiLevel level;

  /// The devices that share it, ids.
  final List<String> devices;
}

String _accountOf(AiSub s) => s.account != null ? '${s.provider}|a:${s.account}' : '${s.provider}|p:${s.plan}';

String _windowKey(AiSub s, AiWindow w) => s.account != null
    ? '${_accountOf(s)}|${w.kind}|${w.model ?? ''}'
    : '${_accountOf(s)}|${w.kind}|${w.model ?? ''}|${w.resetsAt ?? ''}';

/// Every account's window over the line, once (spec §12): one account seen on several devices is one row, read from the
/// newest reading, and says where it is shared 「（MacBook、omarchy 共用）」. Without an account, the same provider, plan
/// and reset time are the same window.
List<AiQuotaNeed> aiQuotaNeeds(List<AiDeviceUsage> devices, DateTime now) {
  final groups = <String, List<(AiDeviceUsage, AiSub, AiWindow)>>{};
  for (final d in devices) {
    for (final s in d.usage.subs) {
      if (!s.quotaPlan || s.quotaLink == false) continue;
      for (final w in s.windows) {
        groups.putIfAbsent(_windowKey(s, w), () => []).add((d, s, w));
      }
    }
  }
  int read((AiDeviceUsage, AiSub, AiWindow) x) => x.$3.readAt ?? x.$2.readAt ?? 0;
  final out = <AiQuotaNeed>[];
  for (final MapEntry(key: key, value: list) in groups.entries) {
    final (_, s, w) = list.reduce((a, b) => read(b) > read(a) ? b : a);
    if (!w.over) continue;
    final names = <String>[];
    final ids = <String>[];
    for (final (d, _, _) in list) {
      if (ids.contains(d.id)) continue;
      ids.add(d.id);
      names.add(d.name);
    }
    final name = aiProviderName(s.provider, s.name);
    final say = rootNow;
    final window = aiWindowName(w.kind), used = w.used.round();
    final head = w.model == null
        ? say.aiUsageNeedHead(name, window, used)
        : say.aiUsageNeedHeadModel(name, aiQuotaModel(w.model!), window, used);
    final tail = w.level == AiLevel.ok && w.etaMin != null ? say.aiUsageRunsOutIn(w.etaMin!) : aiResetSentence(w, now);
    final where = names.length > 1 ? say.aiUsageNeedShared(names.join(say.aiUsageNameSep)) : say.aiUsageNeedOne(names.single);
    out.add(AiQuotaNeed(
      key: key,
      provider: s.provider,
      text: tail.isEmpty ? '$head$where' : say.aiUsageNeedWithTail(head, tail, where),
      level: w.shown,
      devices: ids,
    ));
  }
  return out;
}
