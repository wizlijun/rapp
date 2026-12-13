// 今日算力's sum (SF-261213-23): offline, out of date, another time zone, one session on two devices; 工时 then 忙碌
// (SF-261213-27).
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ai_usage_model.dart';
import 'package:rapp/ui/compute_today.dart';

void main() {
  // The viewer: 15:00 on 2026-12-13, in whatever zone the test runs in.
  final now = DateTime(2026, 12, 13, 15);
  final nowU = aiUnix(now);
  final a0 = aiUnix(DateTime(2026, 12, 13));
  final here = DateTime(2026, 12, 13).timeZoneOffset.inSeconds;

  AiUsage usage({required int at, String date = '2026-12-13', int? offset, int tasks = 0, int busy = 0, int work = 0, double? equiv,
          double? real, bool backfilling = false}) =>
      AiUsage(
        at: at,
        utcOffset: offset ?? here,
        backfilling: backfilling,
        today: AiPeriod(date: date, tasks: tasks, busyMin: busy, workMin: work, cost: AiCost(equiv: equiv, real: real)),
      );

  AiTask task(String id, int start, int secs, double cost, {String provider = 'claude'}) => AiTask(
      id: id,
      provider: provider,
      start: start,
      last: start + secs,
      segments: [(start, start + secs)],
      tokens: const AiTokens(output: 1000),
      cost: cost);

  ComputeInput dev(String? id, String name, AiUsage u, {bool offline = false, List<AiTask>? tasks}) =>
      (id: id, name: name, usage: u, offline: offline, tasks: tasks);

  test('five devices: offline counted, out of date left out, another zone and a shared session counted once', () {
    final all = [
      // This machine: 3 tasks, 2 h of busy time and 200 min of 工时, $10 (its own numbers; its tasks name what the
      // others may repeat).
      dev(null, 'Mac', usage(at: nowU - 60, tasks: 3, busy: 120, work: 200, equiv: 10), tasks: [
        task('claude:a', a0 + 3600, 1800, 4),
        task('claude:b', a0 + 7200, 3600, 5),
        task('claude:c', a0 + 36000, 1800, 1),
      ]),
      // Offline since 13:00 with today's numbers: counted, said so.
      dev('m1', 'mini', usage(at: nowU - 7200, tasks: 2, busy: 60, work: 90, equiv: 6), offline: true),
      // Online but its numbers are 45 minutes old: left out.
      dev('m2', 'air', usage(at: nowU - 45 * 60, tasks: 5, busy: 300, work: 400, equiv: 20)),
      // Nine hours behind, still on its 12-12: counted again from its tasks over this day.
      dev('m3', 'linux', usage(at: nowU - 30, date: '2026-12-12', offset: here - 9 * 3600, tasks: 4, busy: 500, work: 700, equiv: 50),
          tasks: [
            // 2 h before this midnight and 1 h after: a third of it (and of its $9) is today's.
            task('codex:x', a0 - 7200, 3 * 3600, 9, provider: 'codex'),
            task('claude:y', a0 + 18000, 2400, 2),
          ]),
      // Same zone, but it also read claude:b (a shared home): b is counted once, on the Mac.
      dev('m4', 'box', usage(at: nowU - 10, tasks: 2, busy: 90, work: 90, equiv: 8), tasks: [
        task('claude:b', a0 + 7200, 3600, 5),
        task('claude:z', a0 + 20000, 1800, 3),
      ]),
    ];
    final c = computeToday(all, now);
    final byId = {for (final r in c.rows) r.id: r};

    expect(byId[null]!.counted, isTrue);
    expect((byId[null]!.workMin, byId[null]!.busyMin, byId[null]!.tasks, byId[null]!.cost.equiv), (200, 120, 3, 10.0));

    expect(byId['m1']!.counted, isTrue);
    expect((byId['m1']!.workMin, byId['m1']!.busyMin, byId['m1']!.tasks, byId['m1']!.cost.equiv), (90, 60, 2, 6.0));
    expect(byId['m1']!.note, '离线 · ${aiClock(aiTime(nowU - 7200))} 的数');

    expect(byId['m2']!.counted, isFalse);
    expect(byId['m2']!.note, '超过 30 分钟没更新，没算');

    expect(byId['m3']!.counted, isTrue);
    expect((byId['m3']!.workMin, byId['m3']!.busyMin, byId['m3']!.tasks), (100, 100, 2));
    expect(byId['m3']!.cost.equiv, closeTo(5.0, 1e-9));
    expect(byId['m3']!.note, '它那边时区不同，按这里的今天重算');

    expect(byId['m4']!.counted, isTrue);
    expect((byId['m4']!.workMin, byId['m4']!.busyMin, byId['m4']!.tasks), (30, 30, 1));
    expect(byId['m4']!.cost.equiv, closeTo(3.0, 1e-9));
    expect(byId['m4']!.note, '1 个任务别的设备已算过');

    // The sum is the counted rows added up: 工时 200 + 90 + 100 + 30 min, 忙碌 120 + 60 + 100 + 30 min, 3 + 2 + 2 + 1
    // tasks, $10 + 6 + 5 + 3. The left-out device's numbers stay on its row.
    final counted = c.rows.where((r) => r.counted);
    expect(counted.fold(0, (n, r) => n + r.workMin), 420);
    expect(counted.fold(0, (n, r) => n + r.busyMin), 310);
    expect((byId['m2']!.workMin, byId['m2']!.busyMin), (400, 300));
    expect(counted.fold(0, (n, r) => n + r.tasks), 8);
    expect(counted.fold(0.0, (n, r) => n + r.cost.equiv!), closeTo(24, 1e-9));
    expect((c.value, c.sub), ('7.0h / 5.2h', '8 个任务 · ≈\$24.0'));
    expect(c.counted, 4);
    expect(c.summed, isTrue);
    expect(c.at, nowU - 10);
  });

  test('an offline device with another day\'s numbers is left out', () {
    final c = computeToday([
      dev(null, 'Mac', usage(at: nowU, tasks: 1, busy: 30, work: 30, equiv: 1)),
      dev('m1', 'mini', usage(at: nowU - 86400, date: '2026-12-12', tasks: 9, busy: 600, work: 900, equiv: 90), offline: true),
    ], now);
    expect((c.value, c.sub), ('0.5h / 0.5h', '1 个任务 · ≈\$1.0'));
    expect(c.rows[1].counted, isFalse);
    expect(c.rows[1].note, '离线 · 不是今天的数，没算');
  });

  test('another zone without its tasks: its own today when it is this date, else left out', () {
    final same = computeToday([dev('m3', 'linux', usage(at: nowU, offset: here + 3600, tasks: 2, busy: 60, work: 90, equiv: 4))], now);
    expect((same.value, same.rows.single.note), ('1.5h / 1.0h', '按它那边的今天算'));
    final other = computeToday([dev('m3', 'linux', usage(at: nowU, date: '2026-12-14', offset: here + 12 * 3600, tasks: 2, busy: 60))], now);
    expect((other.value, other.sub), ('—', '没有今天的新数'));
    expect(other.rows.single.note, '它那边是 12-14，没算');
  });

  test('a device from before utc_offset, with today\'s date, counts as this zone', () {
    final u = AiUsage(at: nowU, today: const AiPeriod(date: '2026-12-13', tasks: 1, busyMin: 6, workMin: 6, cost: AiCost(equiv: 0.5)));
    expect(computeToday([dev(null, 'Mac', u)], now).value, '0.1h / 0.1h');
  });

  test('still backfilling; nothing; paid cost is an estimate too', () {
    expect(computeToday([], now).value, '—');
    final f = computeToday([dev(null, 'Mac', usage(at: nowU, backfilling: true))], now);
    expect((f.value, f.sub), ('—', '统计中…'));
    final paid = computeToday([dev(null, 'Mac', usage(at: nowU, tasks: 1, busy: 60, real: 12))], now);
    expect(paid.sub, '1 个任务 · ≈\$12.0');
  });

  test('a backfilling device is left out of a sum the others make', () {
    final c = computeToday([
      dev(null, 'Mac', usage(at: nowU, tasks: 1, busy: 60, work: 60, equiv: 2)),
      dev('m1', 'mini', usage(at: nowU, backfilling: true)),
    ], now);
    expect((c.value, c.counted), ('1.0h / 1.0h', 1));
    expect(c.rows[1].note, '还在统计，没算');
  });

  test('工时 first, then 忙碌: tasks side by side add up in 工时 but cover the same 忙碌 time (SF-261213-27)', () {
    // One device: its own numbers, 5 h of 工时 in 2 h of 忙碌.
    final one = computeToday([dev(null, 'Mac', usage(at: nowU, tasks: 3, busy: 120, work: 300, equiv: 3))], now);
    expect((one.value, one.rows.single.workMin, one.rows.single.busyMin), ('5.0h / 2.0h', 300, 120));

    // Counted again from its tasks (another zone): two tasks over the same hour and one alone, today's part only.
    final zone = computeToday([
      dev('m3', 'linux', usage(at: nowU, date: '2026-12-12', offset: here - 9 * 3600, tasks: 3, busy: 1, work: 1),
          tasks: [
            task('claude:p', a0 + 3600, 3600, 1),
            task('claude:q', a0 + 3600, 3600, 1),
            // Half of it before this midnight: 30 min of it is today's.
            task('codex:r', a0 - 1800, 3600, 1, provider: 'codex'),
          ]),
    ], now);
    expect((zone.rows.single.workMin, zone.rows.single.busyMin), (150, 90));
    expect(zone.value, '2.5h / 1.5h');

    // Two devices, one offline: both times add up; a session the other already counted is in neither.
    final two = computeToday([
      dev(null, 'Mac', usage(at: nowU, tasks: 2, busy: 60, work: 120), tasks: [
        task('claude:p', a0 + 3600, 3600, 1),
        task('claude:q', a0 + 3600, 3600, 1),
      ]),
      dev('m1', 'mini', usage(at: nowU - 600, tasks: 1, busy: 50, work: 50), offline: true),
      dev('m4', 'box', usage(at: nowU, tasks: 2, busy: 120, work: 120), tasks: [
        task('claude:q', a0 + 3600, 3600, 1),
        task('claude:z', a0 + 20000, 3600, 1),
      ]),
    ], now);
    expect([for (final r in two.rows) (r.workMin, r.busyMin)], [(120, 60), (50, 50), (60, 60)]);
    expect(two.value, '3.8h / 2.8h');
  });
}
