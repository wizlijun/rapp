// 今日算力 (SF-261213-23): the overview's sum of every device's AI 用量 today, and each device's row of its menu.
// Pure Dart. Two numbers (SF-261213-27): 工时, every task's time added up, then 忙碌, the time some task ran; 工时
// over 忙碌 is how much ran side by side. Both come from the same devices, the same day and the same rules.
//
// The rules (Host 2026-12-13): 「今天」 is the viewer's local day. A device's busy time adds to the others' (it is 算力,
// not wall time), but a session counted on one device is not counted again on another. A reading older than 30
// minutes is left out and greyed. An offline device counts with the last numbers it sent, when they are of today.
// Costs come from each device's service, which prices them with the same table as `rapp tokens`: always 「≈」.
import 'dart:math' as math;


import '../ai_usage_model.dart';
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';

/// The words of a caller that passes none (callers not yet given a context's words): the app's language
/// ([currentLanguage]). Widgets pass `context.uiAWords`.
UiAL10n get _fallbackWords => lookupUiAL10n(currentLanguage.locale);

/// One device as 今日算力 counts it: its last snapshot, whether that is from a device now offline, and its tasks of
/// the viewer's day when they were fetched (to count a session once, and to count a device in another time zone).
/// [id] is null for this machine.
typedef ComputeInput = ({String? id, String name, AiUsage usage, bool offline, List<AiTask>? tasks});

/// One device's row of the menu.
class ComputeRow {
  const ComputeRow({
    required this.id,
    required this.name,
    required this.at,
    this.workMin = 0,
    this.busyMin = 0,
    this.tasks = 0,
    this.cost = const AiCost(),
    this.counted = false,
    this.offline = false,
    this.note = '',
  });

  final String? id;
  final String name;

  /// When its numbers were made (Unix seconds).
  final int at;

  /// What it adds to the sum (after a session counted elsewhere is taken out); its own today when left out.
  final int workMin, busyMin, tasks;
  final AiCost cost;

  /// In the sum; a row left out is greyed.
  final bool counted;
  final bool offline;

  /// Why it is left out or counted otherwise: 「离线 · 14:20 的数」「超过 30 分钟没更新，没算」; '' when plain.
  final String note;
}

/// The 今日算力 block and its menu.
class ComputeToday {
  const ComputeToday({
    required this.value,
    required this.sub,
    this.rows = const [],
    this.counted = 0,
    this.at,
    this.workMin = 0,
    this.busyMin = 0,
    this.subParts = const [],
  });

  /// 工时/忙碌 (「12.4/6.2h」) and 「7 个任务 · ≈$41.3」; 「—」 with nothing to count.
  final String value, sub;

  /// The sums the value says.
  final int workMin, busyMin;

  /// [sub] in its parts, most needed first (a narrow block keeps the first ones).
  final List<String> subParts;
  final List<ComputeRow> rows;

  /// How many devices the sum adds.
  final int counted;

  /// The newest reading among the devices: 「最后更新」.
  final int? at;

  bool get summed => counted > 1;
}

/// What the two numbers are: the head of the menu's rows (SF-261213-27). The block says it on a hover only.
/// Widgets read `context.uiAWords.computeTodayHead`.
String get computeWords => _fallbackWords.computeTodayHead;

/// What a hover or a long press on the block says.
/// Widgets read `context.uiAWords.computeTodayTip`.
String get computeTip => _fallbackWords.computeTodayTip;

/// 「12.4/6.2h」: 工时 first, then 忙碌, in hours as [aiHours] says them, the unit once at the end (SF-261213-32).
/// Both numbers are said one way: a tenth of an hour (「0.5/0.2h」, 「0.0/0.0h」), or whole hours for both when one
/// reaches 100 (「120/10h」).
String computePair(int workMin, int busyMin) {
  final whole = math.max(workMin, busyMin) >= 100 * 60;
  String h(int m) => whole ? '${(m / 60).round()}' : (m / 60).toStringAsFixed(1);
  return '${h(workMin)}/${h(busyMin)}h';
}

/// The widest value the 今日算力 block shows below 100 hours, which the first row sizes itself for.
final computeWidest = computePair(99 * 60, 99 * 60);

String _two(int n) => n.toString().padLeft(2, '0');

/// `YYYY-MM-DD` of [t]'s local day.
String computeDayKey(DateTime t) => '${t.year}-${_two(t.month)}-${_two(t.day)}';

/// The start and end (exclusive) of [now]'s local day, Unix seconds.
(int, int) computeDayBounds(DateTime now) =>
    (aiUnix(DateTime(now.year, now.month, now.day)), aiUnix(DateTime(now.year, now.month, now.day + 1)));

/// [u]'s 「今天」 is the viewer's: the same date, and the same time zone when the device says it.
bool computeSameDay(AiUsage u, DateTime now) {
  final date = u.today?.date ?? computeDayKey(now);
  if (date != computeDayKey(now)) return false;
  final off = u.utcOffset;
  return off == null || off == DateTime(now.year, now.month, now.day).timeZoneOffset.inSeconds;
}

int _workIn(AiTask t, int a, int b) => t.segments.fold(0, (n, s) => n + math.max(0, math.min(s.$2, b) - math.max(s.$1, a)));

/// Seconds covered by [spans] (overlaps once).
int _union(List<(int, int)> spans) {
  spans.sort((x, y) => x.$1.compareTo(y.$1));
  var total = 0;
  int? cs, ce;
  for (final (s, e) in spans) {
    if (ce != null && s <= ce) {
      ce = math.max(ce, e);
    } else {
      if (cs != null) total += ce! - cs;
      cs = s;
      ce = e;
    }
  }
  if (cs != null) total += ce! - cs;
  return total;
}

/// What a plan makes of a cost: paid (`api`), not counted (`none`), else an API-price equivalent.
bool? _paid(AiUsage u, String provider) => switch (u.sub(provider)?.plan ?? _configPlan(u, provider)) {
      'api' => true,
      'none' => false,
      _ => null,
    };

String? _configPlan(AiUsage u, String provider) {
  final subs = u.config?['subscriptions'];
  if (subs is! List) return null;
  for (final s in subs) {
    if (s is Map && s['provider'] == provider && s['plan'] is String) return s['plan'] as String;
  }
  return null;
}

/// The part of [tasks]' cost that falls in `[a, b)`, by their share of work there (≈), as a cost.
AiCost _costIn(AiUsage u, Iterable<AiTask> tasks, int a, int b) {
  double? real, equiv;
  var unpriced = false;
  for (final t in tasks) {
    final paid = _paid(u, t.provider);
    if (paid == false) continue;
    final all = _workIn(t, -1 << 40, 1 << 40);
    final usd = t.cost;
    if (usd == null) {
      unpriced |= !t.tokens.isEmpty;
      continue;
    }
    final part = all == 0 ? usd : usd * _workIn(t, a, b) / all;
    if (paid == true) {
      real = (real ?? 0) + part;
    } else {
      equiv = (equiv ?? 0) + part;
    }
  }
  return AiCost(real: real, equiv: equiv, unpriced: unpriced);
}

double? _minus(double? a, double? b) => a == null ? null : math.max(0, a - (b ?? 0));

double? _plus(double? a, double? b) => a == null && b == null ? null : (a ?? 0) + (b ?? 0);

/// A cost as the block says it, always an estimate: 「≈$41.3」, 「实付 ≈$12.0 · 折算 ≈$41.3」.
String? computeCostWord(AiCost c, {String currency = 'USD', double perUsd = 1, UiAL10n? words}) {
  final w = words ?? _fallbackWords;
  String m(double v) => aiMoney(v, currency: currency, perUsd: perUsd, equiv: true);
  if (c.real != null && c.equiv != null) return w.computeTodayPaidEquiv(m(c.real!), m(c.equiv!));
  if (c.real != null) return m(c.real!);
  if (c.equiv != null) return m(c.equiv!);
  return null;
}

/// The 今日算力 block over [all], in their order, at [now] (the viewer's clock and time zone), in [words].
ComputeToday computeToday(List<ComputeInput> all, DateTime now, {UiAL10n? words}) {
  final w = words ?? _fallbackWords;
  if (all.isEmpty) return const ComputeToday(value: '—', sub: '');
  final today = computeDayKey(now);
  final (a, b) = computeDayBounds(now);
  final seen = <String>{};
  final rows = <ComputeRow>[];
  var work = 0, busy = 0, tasks = 0, counted = 0, filling = 0;
  double? real, equiv;
  var unpriced = false;
  int? newest;
  for (final d in all) {
    final u = d.usage;
    final p = u.today ?? const AiPeriod();
    final date = p.date ?? today;
    newest = newest == null ? u.at : math.max(newest, u.at);
    ComputeRow left(String note) => ComputeRow(
        id: d.id,
        name: d.name,
        at: u.at,
        workMin: p.workMin,
        busyMin: p.busyMin,
        tasks: p.tasks,
        cost: p.cost,
        offline: d.offline,
        note: note);
    if (u.backfilling) {
      filling++;
      rows.add(left(w.computeTodayBackfilling));
      continue;
    }
    if (d.offline && date != today) {
      rows.add(left(w.computeTodayOfflineNotToday));
      continue;
    }
    if (!d.offline && aiIsStale(u.at, now)) {
      rows.add(left(w.computeTodayStale));
      continue;
    }
    final same = computeSameDay(u, now);
    // Its tasks of the viewer's day, when known (never for an offline device: it cannot be asked).
    final list = d.offline ? null : d.tasks;
    final inDay = [for (final t in list ?? const <AiTask>[]) if (_workIn(t, a, b) > 0) t];
    final dups = [for (final t in inDay) if (seen.contains(t.id)) t];
    final notes = <String>[if (d.offline) w.computeTodayOfflineAt(aiClock(aiTime(u.at)))];
    int rowWork, rowBusy, rowTasks;
    AiCost rowCost;
    if (list != null && (!same || dups.isNotEmpty)) {
      // Counted again from its tasks: the viewer's day, each session once.
      final keep = [for (final t in inDay) if (!seen.contains(t.id)) t];
      // 工时: each kept task's time within the day, added up (as the device adds them); 忙碌: their union.
      rowWork = keep.fold(0, (n, t) => n + _workIn(t, a, b)) ~/ 60;
      rowBusy = _union([
        for (final t in keep)
          for (final (s, e) in t.segments)
            if (e > a && s < b) (math.max(s, a), math.min(e, b)),
      ]) ~/ 60;
      rowTasks = keep.length;
      if (same) {
        final off = _costIn(u, dups, a, b);
        rowCost = AiCost(real: _minus(p.cost.real, off.real), equiv: _minus(p.cost.equiv, off.equiv), unpriced: p.cost.unpriced);
      } else {
        rowCost = _costIn(u, keep, a, b);
        notes.add(w.computeTodayOtherZone);
      }
      if (dups.isNotEmpty) notes.add(w.computeTodayCountedElsewhere(dups.length));
    } else if (!same) {
      if (date != today) {
        final m = RegExp(r'^\d{4}-(\d{2})-(\d{2})$').firstMatch(date);
        rows.add(left(m == null ? w.computeTodayNotTodayThere : w.computeTodayDateThere('${m[1]}-${m[2]}')));
        continue;
      }
      rowWork = p.workMin;
      rowBusy = p.busyMin;
      rowTasks = p.tasks;
      rowCost = p.cost;
      notes.add(w.computeTodayTheirDay);
    } else {
      rowWork = p.workMin;
      rowBusy = p.busyMin;
      rowTasks = p.tasks;
      rowCost = p.cost;
    }
    seen.addAll(inDay.map((t) => t.id));
    counted++;
    work += rowWork;
    busy += rowBusy;
    tasks += rowTasks;
    real = _plus(real, rowCost.real);
    equiv = _plus(equiv, rowCost.equiv);
    unpriced |= rowCost.unpriced;
    rows.add(ComputeRow(
        id: d.id,
        name: d.name,
        at: u.at,
        workMin: rowWork,
        busyMin: rowBusy,
        tasks: rowTasks,
        cost: rowCost,
        counted: true,
        offline: d.offline,
        note: notes.join(' · ')));
  }
  if (counted == 0) {
    return ComputeToday(value: '—', sub: filling > 0 ? w.computeTodayCounting : w.computeTodayNothingNew, rows: rows, at: newest);
  }
  final first = all.first.usage;
  final cost = computeCostWord(AiCost(real: real, equiv: equiv, unpriced: unpriced),
      currency: first.currency, perUsd: first.perUsd, words: w);
  return ComputeToday(
      value: computePair(work, busy),
      sub: [w.computeTodayTasks(tasks), ?cost].join(' · '),
      subParts: [w.computeTodayTasks(tasks), ?cost],
      rows: rows,
      counted: counted,
      at: newest,
      workMin: work,
      busyMin: busy);
}
