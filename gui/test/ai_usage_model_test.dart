import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ai_usage_model.dart';

import 'ai_usage_fixture.dart';

void main() {
  final now = aiTime(1796114000);
  AiUsage snap([Map<String, dynamic>? m]) => AiUsage.fromJson(m ?? aiSnapshot());

  group('parsing', () {
    test('reads the spec example', () {
      final u = snap();
      expect((u.at, u.backfilling, u.currency, u.perUsd, u.pricedAt), (1796114000, false, 'USD', 1.0, '2026-12-01'));
      expect([for (final s in u.subs) s.provider], ['claude', 'codex', 'agy']);
      final c = u.subs.first;
      expect((c.plan, c.planSource, c.level, c.account, c.quotaLink, c.monthlyFee!.amount), ('claude-max-20x', 'auto', AiLevel.warn, '9f2c', true, 200.0));
      expect(c.windows.map((w) => (w.kind, w.usedPct, w.etaMin)), [('5h', 62.0, null), ('week', 41.0, 40)]);
      expect(c.tightest!.kind, '5h');
      expect(c.worst, AiLevel.warn);
      expect(u.subs[1].quotaLink, isNull);
      expect(u.subs[2].quotaLink, isFalse);
      expect((u.today!.tasks, u.today!.busyMin, u.today!.tokens.main, u.today!.tokens.cacheRead), (7, 372, 5100000, 9000000));
      expect(u.today!.cost.equiv, 41.3);
      expect(u.today!.byProvider['claude']!.usd, 37.3);
      expect(u.month!.feeUsd, 200);
      expect(u.detected.map((d) => (d.provider, d.found, d.supported)).last, ('opencode', false, false));
      expect(u.config!['currency'], 'USD');
      expect(u.configDetected, isTrue);
    });

    test('junk and missing fields fall back', () {
      final u = AiUsage.fromJson({'subscriptions': [{'name': 'no provider'}, 'x', {'provider': 'codex', 'windows': [{'used_pct': 3}]}]});
      expect(u.subs.single.provider, 'codex');
      expect(u.subs.single.windows, isEmpty);
      expect((u.currency, u.perUsd, u.today), ('USD', 1.0, null));
    });

    test('a recovered window says 已恢复 and counts as unused', () {
      final w = AiWindow.fromJson({'kind': '5h', 'used_pct': 0, 'resets_at': 1796110000, 'recovered': true, 'level': 'ok'})!;
      expect((w.used, w.left, w.over), (0.0, 100, false));
      expect(aiResetWord(w, now), '已恢复');
    });

    test('tasks and daily rows', () {
      final t = AiTask.fromJson({
        'id': 'c:1', 'provider': 'claude', 'title': '修 relay', 'project': 'rapp', 'cwd': '/x', 'start': 10, 'last': 70,
        'work_min': 1, 'segments': [[10, 70], 'junk'], 'tokens': {'input': 5, 'output': 7}, 'cost': 1.5,
        'by_model': [{'provider': 'claude', 'model': 'claude-opus-5-5', 'tokens': {'input': 5}, 'usd': 1.5}],
        'subtasks': {'tokens': {'output': 2}, 'usd': null},
      })!;
      expect((t.title, t.tokens.main, t.cost, t.subTokens!.output, t.subUsd), ('修 relay', 12, 1.5, 2, null));
      expect(t.segments, [(10, 70)]);
      final d = AiDaily.fromJson({
        'days': [aiSnapshot()['today'], {'date': '2026-11-30', 'tasks': 12, 'cost': {'real': 3.0, 'equiv': 2.0}}],
        'currency': 'CNY', 'per_usd': 7.2,
      });
      expect((d.days.length, d.currency, d.perUsd), (2, 'CNY', 7.2));
      final sum = AiPeriod.sum(d.days);
      expect((sum.tasks, sum.cost.real, sum.cost.equiv), (19, 3.0, 43.3));
    });
  });

  group('words', () {
    test('numbers, hours, tokens and money', () {
      expect([aiHours(372), aiHours(1710), aiHours(6120), aiHours(0)], ['6.2h', '28.5h', '102h', '0.0h']);
      expect([aiTokenWord(5100000), aiTokenWord(131000000), aiTokenWord(900000), aiTokenWord(12000), aiTokenWord(7)],
          ['5.1M', '131M', '0.9M', '12K', '7']);
      expect(aiMoney(41.3, equiv: true), r'≈$41.3');
      expect(aiMoney(1050, equiv: true), r'≈$1,050');
      expect(aiMoney(12), r'$12.0');
      expect(aiMoney(10, currency: 'CNY', perUsd: 7.2), '约¥72.0');
      expect(aiMoney(10, currency: 'JPY', perUsd: 150, equiv: true), '≈JP¥1,500');
      expect(aiCostWord(const AiCost(real: 12, equiv: 41.3)), r'实付 $12.0 · 折算 ≈$41.3');
      expect(aiCostWord(const AiCost()), isNull);
    });

    test('plans, models and windows', () {
      expect([aiPlanName('claude-max-20x'), aiPlanName('chatgpt-plus'), aiPlanName('google-ai-pro'), aiPlanName('api'), aiPlanName('none'), aiPlanName('unknown')],
          ['Max 20x', 'Plus', 'Google AI Pro', 'API 按量', '只统计 token', '未知']);
      expect([
        aiModelShort('claude-opus-5-5'),
        aiModelShort('gemini-3-pro', cap: true),
        aiModelShort('gpt-5-codex'),
        aiModelShort('gemini-4-carbon-high'),
        aiModelShort('Gemini 4 Carbon (High)'),
        aiModelShort('gemini-4-hydrogen-tiered-high'),
        aiModelShort('gemini-3-5-flash-lite-medium'),
      ], ['opus', 'Pro', 'codex', 'carbon', 'Carbon', 'hydrogen', 'flash lite']);
      expect([aiWindowName('5h'), aiWindowName('week'), aiWindowName('24h'), aiWindowName('30d')], ['5 小时', '本周', '24 小时', '30 天']);
    });

    test('reset times: relative within 12 hours, else the day and time', () {
      final u = snap();
      expect(aiResetWord(u.subs.first.windows.first, now), '2h14m 后恢复');
      expect(aiResetSentence(u.subs.first.windows.first, now), '2 小时 14 分后恢复');
      final week = u.subs.first.windows.last;
      final t = aiTime(week.resetsAt!);
      expect(aiResetWord(week, now), '${aiWeekday(t)} ${aiClock(t)} 恢复');
      expect(aiResetWord(const AiWindow(kind: '5h', resetsAt: 1796114000 + 3 * 3600), now), '3h 后恢复');
    });

    test('a reading older than 30 minutes says how old', () {
      expect(aiStaleWord(1796114000 - 29 * 60, now), isNull);
      expect(aiStaleWord(1796114000 - 45 * 60, now), '45 分钟前');
      expect(aiStaleWord(1796114000 - 3 * 3600, now), '3 小时前');
      expect(aiAgoWord(1796113800, now), '3 分钟前');
    });

    test('out of date after 30 minutes: when it turns, and when it was refreshed', () {
      expect(aiIsStale(1796114000 - 30 * 60, now), isFalse);
      expect(aiIsStale(1796114000 - 30 * 60 - 1, now), isTrue);
      expect(aiIsStale(null, now), isFalse);
      expect(aiIsStale(0, now), isFalse);
      expect(aiStaleAt(1796114000 - 10 * 60, now), aiTime(1796114000 + 20 * 60 + 1));
      expect(aiStaleAt(1796114000 - 31 * 60, now), isNull);
      final t = aiTime(1796114000 - 45 * 60);
      expect(aiRefreshWord(1796114000 - 45 * 60, t.add(const Duration(minutes: 45))), aiClock(t));
      expect(aiRefreshWord(1796114000, now.add(const Duration(days: 1))), '昨天 ${aiClock(now)}');
      final two = now.add(const Duration(days: 3));
      expect(aiRefreshWord(1796114000, two), startsWith('${now.month.toString().padLeft(2, '0')}-${now.day.toString().padLeft(2, '0')} '));
    });

    test('fee multiple and the models line', () {
      final u = snap();
      expect(aiFeeWord(u), r'月费 $200 · 约 5.3 倍');
      expect(aiModelsLine(u.today!), r'按模型：Claude opus $35.2 · sonnet $2.1 · Codex $4.0');
    });
  });

  group('card lines', () {
    test('quota: what is left of each subscription, the tightest window, coloured by the worst level', () {
      final q = aiQuotaLine(snap())!;
      expect(q.text, '额度 Claude 剩 38% · Codex 剩 82% · agy 未接入额度');
      expect(q.level, AiLevel.warn);
      expect(q.parts.map((p) => p.stale), everyElement(isFalse));
    });

    test('quota: a reading over 30 minutes old is marked and does not colour the line', () {
      final later = now.add(const Duration(minutes: 31));
      final q = aiQuotaLine(snap(), now: later)!;
      expect(q.text, '额度 Claude 剩 38% · Codex 剩 82% · agy 未接入额度');
      expect([for (final p in q.parts) p.stale], [true, true, false]);
      expect(q.level, AiLevel.ok);
    });

    test('api and none have no quota; no quota at all: no line', () {
      final m = aiSnapshot();
      m['subscriptions'] = [aiSub('claude', 10, plan: 'api'), aiSub('codex', 10, plan: 'none')];
      expect(aiQuotaLine(snap(m)), isNull);
    });

    test('agy per model: the tightest model', () {
      final m = aiSnapshot();
      m['subscriptions'] = [
        {
          'provider': 'agy', 'plan': 'google-ai-pro', 'quota_link': true, 'level': 'warn',
          'windows': [
            {'kind': '5h', 'model': 'gemini-3-flash', 'used_pct': 10, 'level': 'ok'},
            {'kind': '5h', 'model': 'gemini-3-pro', 'used_pct': 80, 'level': 'warn'},
          ],
        },
      ];
      expect(aiQuotaLine(snap(m))!.text, '额度 agy 剩 20%（Pro）');
      expect([aiQuotaModel('gemini'), aiQuotaModel('3p'), aiQuotaModel('gemini-3-pro')], ['Gemini', '第三方', 'Pro']);
    });

    test('today, backfilling and offline', () {
      expect(aiTodayLine(snap()), r'今天 7 个任务 · 工时 11.5h · 忙碌 6.2h · ≈$41.3');
      expect(aiTodayLine(snap(aiSnapshot(backfilling: true))), '统计中…');
      final at = DateTime(2026, 12, 1, 18, 20);
      expect(aiTodayLine(snap(aiSnapshot(at: aiUnix(at))), offline: true), r'离线 · 截至 18:20 · 今天 7 个任务 · 工时 11.5h · 忙碌 6.2h · ≈$41.3');
    });
  });

  group('需要你', () {
    test('one row per window over the line; the forecast alone is 注意', () {
      final needs = aiQuotaNeeds([(id: 'm1', name: 'mini', usage: snap())], now);
      expect(needs.single.text, 'Claude 本周额度用了 41%，照现在的速度约 40 分钟后用完（mini）');
      expect(needs.single.level, AiLevel.warn);
      expect(needs.single.devices, ['m1']);
    });

    test('one account on two devices is one row, read from the newest, said as shared', () {
      AiUsage dev(double used, String level, int readAt) =>
          snap({...aiSnapshot(), 'subscriptions': [aiSub('claude', used, level: level, account: 'acct', readAt: readAt)]});
      final needs = aiQuotaNeeds([
        (id: 'm1', name: 'MacBook', usage: dev(90, 'warn', 1796113000)),
        (id: 'm2', name: 'omarchy', usage: dev(96, 'danger', 1796113900)),
      ], now);
      expect(needs.single.text, 'Claude 5 小时额度用了 96%，2 小时 14 分后恢复（MacBook、omarchy 共用）');
      expect(needs.single.level, AiLevel.danger);
      expect(needs.single.devices, ['m1', 'm2']);
      // The newest reading is back under the line: no row, even if an older one is over.
      expect(aiQuotaNeeds([
        (id: 'm1', name: 'MacBook', usage: dev(96, 'danger', 1796113000)),
        (id: 'm2', name: 'omarchy', usage: dev(20, 'ok', 1796113900)),
      ], now), isEmpty);
    });

    test('without an account: the same provider, plan and reset time are one window; another reset is another', () {
      AiUsage dev(int resets) => snap({...aiSnapshot(), 'subscriptions': [aiSub('codex', 85, level: 'warn', resetsAt: resets, plan: 'chatgpt-plus')]});
      expect(aiQuotaNeeds([(id: 'a', name: 'A', usage: dev(1796122000)), (id: 'b', name: 'B', usage: dev(1796122000))], now).length, 1);
      expect(aiQuotaNeeds([(id: 'a', name: 'A', usage: dev(1796122000)), (id: 'b', name: 'B', usage: dev(1796125000))], now).length, 2);
    });
  });

  test('a task says the model it used last', () {
    expect(AiTask.fromJson({'id': 'a', 'model': 'claude-sonnet-5-5'})!.model, 'claude-sonnet-5-5');
    expect(AiTask.fromJson({'id': 'a'})!.model, isNull);
  });
}
