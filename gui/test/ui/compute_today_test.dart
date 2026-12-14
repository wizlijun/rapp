// 今日算力's sum (SF-261213-23): offline, out of date, another time zone, one session on two devices. Both of its
// numbers, 工时 / 忙碌 (SF-261213-27).
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ai_usage_model.dart';
import 'package:rapp/ui/compute_today.dart';

void main() {
  // The viewer: 15:00 on 2026-12-13, in whatever zone the test runs in.
  final now = DateTime(2026, 12, 13, 15);
  final nowU = aiUnix(now);
  final a0 = aiUnix(DateTime(2026, 12, 13));
  final here = DateTime(2026, 12, 13).timeZoneOffset.inSeconds;

  AiUsage usage({required int at, String date = '2026-12-13', int? offset, int tasks = 0, int busy = 0, int? work,
          double? equiv, double? real, bool backfilling = false}) =>
      AiUsage(
        at: at,
        utcOffset: offset ?? here,
        backfilling: backfilling,
        today: AiPeriod(
            date: date, tasks: tasks, busyMin: busy, workMin: work ?? busy, cost: AiCost(equiv: equiv, real: real)),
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
      // This machine: 3 tasks, 2 h of busy time, $10 (its own numbers; its tasks name what the others may repeat).
      dev(null, 'Mac', usage(at: nowU - 60, tasks: 3, busy: 120, work: 150, equiv: 10), tasks: [
        task('claude:a', a0 + 3600, 1800, 4),
        task('claude:b', a0 + 7200, 3600, 5),
        task('claude:c', a0 + 36000, 1800, 1),
      ]),
      // Offline since 13:00 with today's numbers: counted, said so.
      dev('m1', 'mini', usage(at: nowU - 7200, tasks: 2, busy: 60, work: 90, equiv: 6), offline: true),
      // Online but its numbers are 45 minutes old: left out.
      dev('m2', 'air', usage(at: nowU - 45 * 60, tasks: 5, busy: 300, work: 400, equiv: 20)),
      // Nine hours behind, still on its 12-12: counted again from its tasks over this day.
      dev('m3', 'linux', usage(at: nowU - 30, date: '2026-12-12', offset: here - 9 * 3600, tasks: 4, busy: 500, equiv: 50),
          tasks: [
            // 2 h before this midnight and 1 h after: a third of it (and of its $9) is today's.
            task('codex:x', a0 - 7200, 3 * 3600, 9, provider: 'codex'),
            task('claude:y', a0 + 18000, 2400, 2),
          ]),
      // Same zone, but it also read claude:b (a shared home): b is counted once, on the Mac.
      dev('m4', 'box', usage(at: nowU - 10, tasks: 2, busy: 90, equiv: 8), tasks: [
        task('claude:b', a0 + 7200, 3600, 5),
        task('claude:z', a0 + 20000, 1800, 3),
      ]),
    ];
    final c = computeToday(all, now);
    final byId = {for (final r in c.rows) r.id: r};

    expect(byId[null]!.counted, isTrue);
    expect((byId[null]!.busyMin, byId[null]!.tasks, byId[null]!.cost.equiv), (120, 3, 10.0));

    expect(byId['m1']!.counted, isTrue);
    expect((byId['m1']!.busyMin, byId['m1']!.tasks, byId['m1']!.cost.equiv), (60, 2, 6.0));
    expect(byId['m1']!.note, '离线 · ${aiClock(aiTime(nowU - 7200))} 的数');

    expect(byId['m2']!.counted, isFalse);
    expect(byId['m2']!.note, '超过 30 分钟没更新，没算');

    expect(byId['m3']!.counted, isTrue);
    expect((byId['m3']!.busyMin, byId['m3']!.tasks), (100, 2));
    expect(byId['m3']!.cost.equiv, closeTo(5.0, 1e-9));
    expect(byId['m3']!.note, '它那边时区不同，按这里的今天重算');

    expect(byId['m4']!.counted, isTrue);
    expect((byId['m4']!.busyMin, byId['m4']!.tasks), (30, 1));
    expect(byId['m4']!.cost.equiv, closeTo(3.0, 1e-9));
    expect(byId['m4']!.note, '1 个任务别的设备已算过');

    // The sum is the counted rows added up: 120 + 60 + 100 + 30 min, 3 + 2 + 2 + 1 tasks, $10 + 6 + 5 + 3.
    final counted = c.rows.where((r) => r.counted);
    expect(counted.fold(0, (n, r) => n + r.busyMin), 310);
    expect(counted.fold(0, (n, r) => n + r.tasks), 8);
    expect(counted.fold(0.0, (n, r) => n + r.cost.equiv!), closeTo(24, 1e-9));
    // 工时: 150 + 90 + 100 (60 + 40 min of linux's tasks today) + 30 = 370 min.
    expect([for (final r in counted) r.workMin], [150, 90, 100, 30]);
    expect(byId['m2']!.workMin, 400, reason: 'left out, shown with its own numbers');
    expect((c.workMin, c.busyMin), (370, 310));
    expect((c.value, c.sub), ('6.2/5.2h', '8 个任务 · ≈\$24.0'));
    expect(c.counted, 4);
    expect(c.summed, isTrue);
    expect(c.at, nowU - 10);
  });

  test('an offline device with another day\'s numbers is left out', () {
    final c = computeToday([
      dev(null, 'Mac', usage(at: nowU, tasks: 1, busy: 30, equiv: 1)),
      dev('m1', 'mini', usage(at: nowU - 86400, date: '2026-12-12', tasks: 9, busy: 600, equiv: 90), offline: true),
    ], now);
    expect((c.value, c.sub), ('0.5/0.5h', '1 个任务 · ≈\$1.0'));
    expect(c.rows[1].counted, isFalse);
    expect(c.rows[1].note, '离线 · 不是今天的数，没算');
  });

  test('another zone without its tasks: its own today when it is this date, else left out', () {
    final same = computeToday([dev('m3', 'linux', usage(at: nowU, offset: here + 3600, tasks: 2, busy: 60, equiv: 4))], now);
    expect((same.value, same.rows.single.note), ('1.0/1.0h', '按它那边的今天算'));
    final other = computeToday([dev('m3', 'linux', usage(at: nowU, date: '2026-12-14', offset: here + 12 * 3600, tasks: 2, busy: 60))], now);
    expect((other.value, other.sub), ('—', '没有今天的新数'));
    expect(other.rows.single.note, '它那边是 12-14，没算');
  });

  test('a device from before utc_offset, with today\'s date, counts as this zone', () {
    final u = AiUsage(at: nowU, today: const AiPeriod(date: '2026-12-13', tasks: 1, busyMin: 6, cost: AiCost(equiv: 0.5)));
    expect(computeToday([dev(null, 'Mac', u)], now).value, '0.0/0.1h');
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
      dev(null, 'Mac', usage(at: nowU, tasks: 1, busy: 60, equiv: 2)),
      dev('m1', 'mini', usage(at: nowU, backfilling: true)),
    ], now);
    expect((c.value, c.counted), ('1.0/1.0h', 1));
    expect(c.rows[1].note, '还在统计，没算');
  });

  test('工时 / 忙碌 of one device: 工时 first, longer than 忙碌 when tasks ran side by side', () {
    final c = computeToday([dev(null, 'Mac', usage(at: nowU, tasks: 7, busy: 372, work: 744, equiv: 41.3))], now);
    expect((c.workMin, c.busyMin), (744, 372));
    expect(c.value, '12.4/6.2h');
    expect(c.subParts, ['7 个任务', r'≈$41.3']);
  });

  test('工时 / 忙碌 of several devices: 工时 added up, 忙碌 as before, a shared session once in both', () {
    final c = computeToday([
      // Two tasks side by side, 10:00–11:00 and 10:30–11:30: 工时 120 min, 忙碌 90 min.
      dev(null, 'Mac', usage(at: nowU - 60, tasks: 2, busy: 90, work: 120, equiv: 4), tasks: [
        task('claude:a', a0 + 10 * 3600, 3600, 2),
        task('claude:b', a0 + 10 * 3600 + 1800, 3600, 2),
      ]),
      // It read claude:b too (10:30–11:30), and did claude:z alone (14:00–14:30): only z counts here, 30 / 30.
      dev('m4', 'box', usage(at: nowU - 10, tasks: 2, busy: 90, work: 90, equiv: 3), tasks: [
        task('claude:b', a0 + 10 * 3600 + 1800, 3600, 2),
        task('claude:z', a0 + 14 * 3600, 1800, 1),
      ]),
      // Offline since 13:00 with today's numbers: its last 工时 90 and 忙碌 50 count.
      dev('m1', 'mini', usage(at: nowU - 7200, tasks: 3, busy: 50, work: 90, equiv: 2), offline: true),
      // 45 minutes old: neither number counts.
      dev('m2', 'air', usage(at: nowU - 45 * 60, tasks: 9, busy: 300, work: 600, equiv: 9)),
    ], now);
    final byId = {for (final r in c.rows) r.id: r};
    expect((byId[null]!.workMin, byId[null]!.busyMin), (120, 90));
    expect((byId['m4']!.workMin, byId['m4']!.busyMin, byId['m4']!.tasks), (30, 30, 1));
    expect((byId['m1']!.workMin, byId['m1']!.busyMin, byId['m1']!.counted), (90, 50, true));
    expect((byId['m2']!.workMin, byId['m2']!.busyMin, byId['m2']!.counted), (600, 300, false));
    // By hand: 工时 120 + 30 + 90 = 240 min = 4.0h; 忙碌 90 + 30 + 50 = 170 min = 2.8h.
    expect((c.workMin, c.busyMin), (240, 170));
    expect(c.value, '4.0/2.8h');
    expect(c.counted, 3);
  });

  // SF-261213-32: 「12.4/6.2h」, the unit once at the end, both numbers said one way.
  test('the pair: 工时/忙碌 with the unit once at the end, no spaces', () {
    expect(computePair(744, 372), '12.4/6.2h');
    expect(computePair(744, 372), isNot(contains(' ')));
    expect('h'.allMatches(computePair(744, 372)), hasLength(1));
  });

  test('the pair under an hour: tenths of an hour, as aiHours says them', () {
    expect(computePair(30, 12), '0.5/0.2h');
    expect(computePair(45, 3), '0.8/0.1h');
    expect(aiHours(30), '0.5h', reason: 'the same tenths the rest of the app says');
  });

  test('the pair with one large and one small: both whole hours once one reaches 100', () {
    expect(computePair(7200, 600), '120/10h');
    expect(computePair(6000, 30), '100/1h');
    // Below 100 both keep their tenth, however far apart.
    expect(computePair(5994, 6), '99.9/0.1h');
  });

  test('the pair at 0', () {
    expect(computePair(0, 0), '0.0/0.0h');
    expect(computePair(90, 0), '1.5/0.0h');
  });

  test('the widest the block is sized for, and the words the menu heads its rows with', () {
    expect(computeWidest, '99.0/99.0h');
    expect(computeWords, '工时 / 忙碌');
  });
}
