import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ai_usage_model.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/ai_usage_card.dart';
import 'package:rapp/ui/ai_usage_detail.dart';
import 'package:rapp/ui/ai_usage_settings.dart';
import 'package:rapp/ui/ai_usage_source.dart';
import 'package:rapp/ui/components_page.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tab_chip.dart';
import 'package:rapp/ui/tokens.dart';

import '../ai_usage_fixture.dart';
import '../fakes.dart';
import 'helpers.dart';

final now = aiTime(1796114000);

class FakeAi extends ChangeNotifier implements AiUsageSource {
  @override
  String deviceName = 'mini';
  @override
  AiUsage? usage = AiUsage.fromJson(aiSnapshot());
  @override
  bool offline = false;
  final asked = <String>[];
  List<AiTask> taskList = const [];
  Object? tasksError;
  AiDaily dailyReply = const AiDaily([]);
  bool linkReply = true;

  @override
  Future<AiUsage> refresh() async {
    asked.add('refresh');
    return usage!;
  }

  @override
  Future<List<AiTask>> tasks({required int since, int? until}) async {
    asked.add('tasks $since');
    if (tasksError != null) throw tasksError!;
    return taskList;
  }

  @override
  Future<AiDaily> daily(int days) async {
    asked.add('daily $days');
    return dailyReply;
  }

  @override
  Future<bool> link(String provider, bool on) async {
    asked.add('link $provider $on');
    return linkReply;
  }

  @override
  Future<AiUsage> clear() async {
    asked.add('clear');
    return usage!;
  }
}

class FakeComponents extends ChangeNotifier implements ComponentsSource {
  @override
  String deviceName = 'mini';
  @override
  String? get deviceId => null;
  @override
  List<ComponentItem>? items;
  @override
  bool old = false;
  @override
  bool offline = false;
  final sets = <(Map<String, dynamic>?, int?)>[];
  ComponentSet Function(Map<String, dynamic>? config, int? rev)? reply;

  @override
  Future<void> refresh() async {}

  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    sets.add((config, rev));
    return reply?.call(config, rev) ??
        ComponentSet(ComponentItem(id: component, name: 'AI 用量', on: true, configVersion: 1, rev: (rev ?? 0) + 1, config: config));
  }
}

ComponentItem aiItem({int rev = 3, Map<String, dynamic>? config}) =>
    ComponentItem(id: 'ai_usage', name: 'AI 用量', on: true, status: 'running', configVersion: 1, rev: rev, config: config ?? aiConfig());

String textOf(WidgetTester tester, String key) {
  final w = tester.widget(find.byKey(Key(key)));
  return w is Text ? (w.data ?? w.textSpan!.toPlainText()) : '';
}

void main() {
  group('detail', () {
    late FakeAi ai;
    final termed = <String>[];

    setUp(() {
      ai = FakeAi();
      termed.clear();
    });

    Future<void> show(WidgetTester tester) async {
      tester.view.physicalSize = const Size(900, 1400);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(wrap(SizedBox(
        width: 640,
        height: 1200,
        child: AiUsageDetail(source: ai, now: () => now, onSettings: () {}, onTerm: (t) => termed.add(t.term!)),
      )));
      await tester.pump();
    }

    testWidgets('概览: windows with bars and reset times, the forecast, the periods, the fee multiple and models', (tester) async {
      await show(tester);
      expect(find.text('mini · AI 用量'), findsOneWidget);
      expect(find.text('Claude Code · Max 20x'), findsNothing);
      expect(find.text('Claude · Max 20x'), findsOneWidget);
      expect(textOf(tester, 'ai-window-claude-5h'), '用了 62% · 2h14m 后恢复');
      expect(textOf(tester, 'ai-eta-claude-week'), '↑ 照现在的速度，本周窗口约 40 分钟后用完');
      // Codex read 16 minutes ago: fresh; agy not linked.
      expect(textOf(tester, 'ai-window-codex-5h'), startsWith('用了 18%'));
      expect(find.byKey(const Key('ai-unlinked-agy')), findsOneWidget);
      expect(find.text(r'≈$41.3'), findsOneWidget);
      expect(find.text(r'≈$1,050'), findsOneWidget);
      expect(find.text('6.2h'), findsOneWidget);
      expect(find.text('5.1M'), findsOneWidget);
      expect(textOf(tester, 'ai-fee'), r'月费 $200 · 约 5.3 倍');
      expect(textOf(tester, 'ai-models'), r'按模型：Claude opus $35.2 · sonnet $2.1 · Codex $4.0');
      await tester.tap(find.byKey(const Key('ai-refresh')));
      await tester.pump();
      expect(ai.asked, ['refresh']);
    });

    testWidgets('概览 shows 工时 and 忙碌, 工时 first, named as 今日算力 names them (SF-261213-27)', (tester) async {
      await show(tester);
      // Today 690 / 372 min, this week 2940 / 1710, this month 10800 / 6120 (the fixture).
      expect(find.text('工时'), findsOneWidget);
      expect(find.text('忙碌'), findsOneWidget);
      expect(find.text('忙碌时长'), findsNothing);
      for (final (work, busy) in [('11.5h', '6.2h'), ('49.0h', '28.5h'), ('180h', '102h')]) {
        expect(find.text(work), findsOneWidget, reason: work);
        expect(find.text(busy), findsOneWidget, reason: busy);
        expect(tester.getCenter(find.text(work)).dy, lessThan(tester.getCenter(find.text(busy)).dy), reason: '工时 first');
      }
      expect(tester.getCenter(find.text('工时')).dy, lessThan(tester.getCenter(find.text('忙碌')).dy));
    });

    testWidgets('概览 of an old reading says how old; offline shows no quota', (tester) async {
      final m = aiSnapshot();
      ((m['subscriptions'] as List)[1] as Map)['windows'] = [
        {'kind': '5h', 'used_pct': 18, 'resets_at': 1796124000, 'read_at': 1796114000 - 45 * 60, 'level': 'ok'},
      ];
      ai.usage = AiUsage.fromJson(m);
      await show(tester);
      expect(textOf(tester, 'ai-window-codex-5h'), endsWith('最后刷新 ${aiClock(aiTime(1796114000 - 45 * 60))}（45 分钟前）'));
      ai
        ..offline = true
        ..notifyListeners();
      await tester.pump();
      expect(find.byKey(const Key('ai-window-codex-5h')), findsNothing);
      expect(find.text('设备离线，额度不显示'), findsNWidgets(2));
    });

    testWidgets('概览 of agy: one row per model family, an unused one says so, an old reading said once', (tester) async {
      final m = aiSnapshot();
      final read = 1796114000 - 3 * 3600;
      ((m['subscriptions'] as List)[2] as Map)
        ..['plan'] = 'google-ai-ultra'
        ..['quota_link'] = true
        ..['read_at'] = read
        ..['windows'] = [
          {'kind': '5h', 'model': '3p', 'used_pct': 0, 'read_at': read, 'level': 'ok'},
          {'kind': 'week', 'model': '3p', 'used_pct': 0, 'read_at': read, 'level': 'ok'},
          {'kind': '5h', 'model': 'gemini', 'used_pct': 0, 'recovered': true, 'resets_at': read - 600, 'read_at': read, 'level': 'ok'},
          {'kind': 'week', 'model': 'gemini', 'used_pct': 6, 'resets_at': 1796114000 + 3600, 'read_at': read, 'level': 'ok'},
        ];
      ai.usage = AiUsage.fromJson(m);
      await show(tester);
      expect(textOf(tester, 'ai-window-agy-gemini'), '5 小时 已恢复 · 本周 用了 6%（${aiResetWord(ai.usage!.subs[2].windows[3], now)}）');
      expect(textOf(tester, 'ai-window-agy-3p'), '没用过');
      expect(find.text('第三方'), findsOneWidget);
      expect(textOf(tester, 'ai-sub-agy'), endsWith('最后刷新 ${aiClock(aiTime(read))}（3 小时前）'));
      expect(textOf(tester, 'ai-window-agy-gemini'), isNot(contains('最后刷新')));
    });

    testWidgets('概览 of Claude without a 5-hour reading still has the 5 小时 row (SF-261212-16)', (tester) async {
      final m = aiSnapshot();
      ((m['subscriptions'] as List)[0] as Map)
        ..['plan'] = 'claude-pro'
        ..['windows'] = [
          {'kind': 'week', 'used_pct': 41, 'resets_at': 1796400000, 'read_at': 1796113900, 'level': 'ok'},
        ];
      ai.usage = AiUsage.fromJson(m);
      await show(tester);
      expect(find.text('Claude · Pro'), findsOneWidget);
      expect(textOf(tester, 'ai-window-claude-5h'), '还没读到');
      expect(textOf(tester, 'ai-window-claude-week'), startsWith('用了 41%'));
      // Codex has no such row of its own: only Claude is known to count 5 hours.
      ((m['subscriptions'] as List)[1] as Map)['windows'] = [
        {'kind': 'week', 'used_pct': 18, 'resets_at': 1796400000, 'read_at': 1796113000, 'level': 'ok'},
      ];
      ai
        ..usage = AiUsage.fromJson(m)
        ..notifyListeners();
      await tester.pump();
      expect(find.byKey(const Key('ai-window-codex-5h')), findsNothing);
    });

    testWidgets('概览 says when the numbers were last refreshed, and that they stopped coming', (tester) async {
      await show(tester);
      expect(textOf(tester, 'ai-fresh'), '最后刷新 ${aiClock(now)}');
      ai.usage = AiUsage.fromJson(aiSnapshot(at: 1796114000 - 45 * 60));
      ai.notifyListeners();
      await tester.pump();
      expect(textOf(tester, 'ai-fresh'), '最后刷新 ${aiClock(aiTime(1796114000 - 45 * 60))}（45 分钟前），之后没有新数据');
    });

    testWidgets('the three tabs share one row, equally wide, the chosen one marked', (tester) async {
      await show(tester);
      final keys = [for (final k in ['overview', 'tasks', 'daily']) find.byKey(Key('ai-tab-$k'))];
      final rects = [for (final f in keys) tester.getRect(f)];
      expect(rects.map((r) => r.top).toSet(), hasLength(1));
      expect(rects.map((r) => r.width.round()).toSet(), hasLength(1));
      expect(rects[0].right, lessThan(rects[1].left));
      expect(tester.widget<TabChip>(keys[0]).selected, isTrue);
      await tester.tap(keys[2]);
      await tester.pumpAndSettle();
      expect(tester.widget<TabChip>(keys[2]).selected, isTrue);
      expect(tester.widget<TabChip>(keys[0]).selected, isFalse);
    });

    testWidgets('任务: asked for today, sorted, a tap opens it; a running one jumps to its terminal; agy has no cost', (tester) async {
      ai.taskList = [
        AiTask.fromJson({
          'id': 'a', 'provider': 'agy', 'title': '写测试', 'project': 'rapp', 'start': 1796100000, 'last': 1796103600,
          'work_min': 50, 'segments': [[1796100000, 1796103000]], 'tokens': {}, 'cost': null,
        })!,
        AiTask.fromJson({
          'id': 'c', 'provider': 'claude', 'title': '修 relay 断线重连', 'project': 'rapp', 'term': 'term:pty:k',
          'start': 1796100000, 'last': 1796110000, 'work_min': 144, 'segments': [[1796100000, 1796110000]],
          'tokens': {'input': 1000000, 'output': 800000}, 'cost': 14.6,
          'by_model': [{'provider': 'claude', 'model': 'claude-opus-5-5', 'tokens': {'input': 1000000, 'output': 800000}, 'usd': 14.6}],
          'subtasks': {'tokens': {'output': 300000}, 'usd': 2.0},
        })!,
      ];
      await show(tester);
      await tester.tap(find.byKey(const Key('ai-tab-tasks')));
      await tester.pumpAndSettle();
      expect(ai.asked, ['tasks ${aiUnix(DateTime(now.year, now.month, now.day))}']);
      // By cost: the Claude one first.
      expect(tester.getTopLeft(find.text('修 relay 断线重连')).dy, lessThan(tester.getTopLeft(find.text('写测试')).dy));
      expect(find.text(r'≈$14.6'), findsOneWidget);
      expect(find.text('—'), findsNWidgets(2)); // agy: no tokens, no cost
      await tester.tap(find.byKey(const Key('ai-sort-recent')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('ai-task-c')));
      await tester.pump();
      expect(find.byKey(const Key('ai-task-open-c')), findsOneWidget);
      expect(textOf(tester, 'ai-task-sub-c'), r'其中子任务 0.3M · ≈$2.0');
      await tester.tap(find.byKey(const Key('ai-task-term-c')));
      expect(termed, ['term:pty:k']);
      await tester.tap(find.byKey(const Key('ai-task-a')));
      await tester.pump();
      expect(find.text('token 读不到，只统计工时'), findsOneWidget);
      expect(find.byKey(const Key('ai-task-term-a')), findsNothing);
      await tester.tap(find.byKey(const Key('ai-range-all')));
      await tester.pumpAndSettle();
      expect(ai.asked.last, 'tasks ${aiUnix(DateTime(now.year, now.month, now.day).subtract(const Duration(days: 90)))}');
    });

    testWidgets('任务 refused by a device that does not trust this one: a short line', (tester) async {
      ai.tasksError = HubException('not supported');
      await show(tester);
      await tester.tap(find.byKey(const Key('ai-tab-tasks')));
      await tester.pumpAndSettle();
      expect(textOf(tester, 'ai-tasks-error'), '任务明细只给拿着同一把钥匙的设备看');
    });

    testWidgets('每天: the last 30 days with a table and a total; earlier months ask for more days', (tester) async {
      final today = aiSnapshot()['today'] as Map<String, dynamic>;
      final d = DateTime(now.year, now.month, now.day);
      String date(DateTime x) => '${x.year}-${x.month.toString().padLeft(2, '0')}-${x.day.toString().padLeft(2, '0')}';
      final prev = DateTime(d.year, d.month, d.day - 1);
      final lastMonth = DateTime(d.year, d.month - 1, 15);
      ai.dailyReply = AiDaily.fromJson({
        'days': [
          {...today, 'date': date(d)},
          {'date': date(prev), 'tasks': 12, 'busy_min': 534, 'work_min': 912, 'tokens': {'input': 9800000}, 'cost': {'equiv': 77.0}},
          {'date': date(lastMonth), 'tasks': 3, 'busy_min': 60, 'work_min': 60, 'tokens': {}, 'cost': {}},
        ],
        'currency': 'USD',
        'per_usd': 1,
      });
      await show(tester);
      await tester.tap(find.byKey(const Key('ai-tab-daily')));
      await tester.pumpAndSettle();
      expect(ai.asked, ['daily 30']);
      expect(textOf(tester, 'ai-daily-title'), '最近 30 天');
      expect(find.text(aiDayWord(d)), findsOneWidget);
      expect(find.text(aiDayWord(prev)), findsOneWidget);
      expect(find.text('30 天合计'), findsOneWidget);
      expect(find.text(r'≈$118.3'), findsOneWidget);
      await tester.tap(find.byKey(const Key('ai-daily-chart')));
      await tester.pump();
      expect(textOf(tester, 'ai-daily-picked'), isNot('点柱子看那天'));
      await tester.tap(find.byKey(const Key('ai-metric-work')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('ai-daily-older')));
      await tester.pumpAndSettle();
      final first = DateTime(d.year, d.month - 1, 1);
      expect(textOf(tester, 'ai-daily-title'), '${first.year} 年 ${first.month} 月');
      expect(ai.asked.last, 'daily ${d.difference(first).inDays + 1}');
      expect(find.text(aiDayWord(lastMonth)), findsOneWidget);
    });
  });

  group('settings', () {
    late FakeAi ai;
    late FakeComponents src;

    setUp(() {
      ai = FakeAi();
      src = FakeComponents()..items = [aiItem()];
    });

    Future<void> show(WidgetTester tester) async {
      tester.view.physicalSize = const Size(900, 1800);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: AiUsageSettingsPage(components: src, usage: ai, item: aiItem(), now: () => now),
      ));
      await tester.pump();
    }

    testWidgets('a row per CLI: found, last used, unsupported; plan, fee and quota', (tester) async {
      await show(tester);
      expect(find.text('mini · AI 用量'), findsOneWidget);
      expect(textOf(tester, 'ai-status-claude'), '找到了 · 最近使用 3 分钟前');
      expect(textOf(tester, 'ai-status-gemini'), '找到了 · 暂不支持统计');
      expect(textOf(tester, 'ai-status-opencode'), '没找到');
      expect(tester.widget<Checkbox>(find.byKey(const Key('ai-on-gemini'))).onChanged, isNull);
      expect(find.text('自动：Max 20x'), findsOneWidget);
      expect(find.text('自动：未知'), findsOneWidget); // agy
      expect(tester.widget<TextField>(find.byKey(const Key('ai-fee-claude'))).controller!.text, '200');
      expect(textOf(tester, 'ai-link-state-claude'), '已接入');
      expect(find.byKey(const Key('ai-unlink-claude')), findsOneWidget);
      expect(find.byKey(const Key('ai-link-agy')), findsOneWidget);
      expect(find.text('自动读取'), findsOneWidget); // codex
      expect(find.byKey(const Key('ai-no-tokens-agy')), findsOneWidget);
      // Nothing changed: 保存 sends nothing.
      await tester.tap(find.byKey(const Key('ai-save')));
      await tester.pump();
      expect(src.sets, isEmpty);
    });

    testWidgets('save sends the whole settings with the rev they were read at', (tester) async {
      await show(tester);
      await tester.tap(find.byKey(const Key('ai-plan-codex')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('ai-plan-codex-api')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('ai-fee-codex')), findsNothing, reason: 'API plans pay as they go');
      await tester.enterText(find.byKey(const Key('ai-fee-claude')), '180');
      await tester.tap(find.byKey(const Key('ai-on-agy')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('ai-currency')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('ai-currency-CNY')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('ai-save')));
      await tester.pumpAndSettle();
      final (config, rev) = src.sets.single;
      expect(rev, 3);
      final subs = {for (final s in config!['subscriptions'] as List) s['provider']: s};
      expect(subs['codex']['plan'], 'api');
      expect(subs['claude']['monthly_fee'], {'amount': 180, 'currency': 'USD'});
      expect(subs['agy']['on'], false);
      expect(subs['gemini'], {'provider': 'gemini', 'on': false});
      expect((config['version'], config['currency']), (1, 'CNY'));
      expect(textOf(tester, 'ai-settings-note'), '已保存');
    });

    testWidgets('stale: the newest settings come back and the person is told to redo', (tester) async {
      final newer = aiConfig()..['currency'] = 'JPY';
      src.reply = (c, r) => ComponentSet(aiItem(rev: 9, config: newer), stale: true);
      await show(tester);
      await tester.enterText(find.byKey(const Key('ai-fee-claude')), '100');
      await tester.pump();
      await tester.tap(find.byKey(const Key('ai-save')));
      await tester.pumpAndSettle();
      expect(textOf(tester, 'ai-settings-note'), '别的设备刚改过，已换成最新的设置，请再改一次');
      expect(find.text('日元'), findsOneWidget);
      expect(tester.widget<TextField>(find.byKey(const Key('ai-fee-claude'))).controller!.text, '200');
      // The next save goes with the new rev.
      await tester.enterText(find.byKey(const Key('ai-fee-claude')), '120');
      await tester.pump();
      src.reply = null;
      await tester.tap(find.byKey(const Key('ai-save')));
      await tester.pumpAndSettle();
      expect(src.sets.last.$2, 9);
    });

    testWidgets('a fee that is not a number is not sent', (tester) async {
      await show(tester);
      await tester.enterText(find.byKey(const Key('ai-fee-claude')), 'abc');
      await tester.pump();
      await tester.tap(find.byKey(const Key('ai-save')));
      await tester.pump();
      expect(src.sets, isEmpty);
      expect(textOf(tester, 'ai-settings-note'), '月费要填数字');
    });

    testWidgets('接入 asks first and says what changes; 还原 does not ask', (tester) async {
      await show(tester);
      await tester.tap(find.byKey(const Key('ai-link-agy')));
      await tester.pumpAndSettle();
      expect(find.text('接入 agy 额度'), findsOneWidget);
      expect(find.text(aiLinkText('agy')), findsOneWidget);
      await tester.tap(find.byKey(const Key('ai-confirm-cancel')));
      await tester.pumpAndSettle();
      expect(ai.asked, isEmpty);
      await tester.tap(find.byKey(const Key('ai-link-agy')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('ai-confirm-ok')));
      await tester.pumpAndSettle();
      expect(ai.asked, ['link agy true']);
      expect(textOf(tester, 'ai-settings-note'), '已接入 agy 额度');
      expect(textOf(tester, 'ai-link-state-agy'), '已接入');
      ai.linkReply = false;
      await tester.tap(find.byKey(const Key('ai-unlink-claude')));
      await tester.pumpAndSettle();
      expect(ai.asked.last, 'link claude false');
      expect(textOf(tester, 'ai-link-state-claude'), '未接入');
    });

    testWidgets('立即刷新, and 清除统计数据 after a confirmation', (tester) async {
      await show(tester);
      await tester.tap(find.byKey(const Key('ai-refresh-now')));
      await tester.pumpAndSettle();
      expect(textOf(tester, 'ai-settings-note'), '已刷新');
      await tester.tap(find.byKey(const Key('ai-clear')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('ai-confirm-ok')));
      await tester.pumpAndSettle();
      expect(ai.asked, ['refresh', 'clear']);
      expect(textOf(tester, 'ai-settings-note'), '统计数据已清除');
    });

    test('registered as the AI 用量 settings page', () {
      expect(componentSettingsPages['ai_usage'], same(aiUsageSettingsBuilder));
    });
  });

  group('with the app state', () {
    late Directory tmp;
    late FakeTransport t;
    late HubClient hub;
    late MainState s;
    var later = Duration.zero;
    Future<void> flush() => Future<void>.delayed(Duration.zero);

    Future<void> emit(WidgetTester tester, Map<String, dynamic> m) async {
      t.emit(m);
      await tester.runAsync(flush);
      await tester.pump();
    }

    Future<void> boot(WidgetTester tester, {List<String> online = const ['m1', 'm2', 'm3']}) async {
      tester.view.physicalSize = const Size(1194, 1400);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      tmp = Directory.systemTemp.createTempSync('ai_usage_test');
      addTearDown(() => tmp.deleteSync(recursive: true));
      t = FakeTransport();
      hub = HubClient(t);
      final hosts = [
        {'id': 'm1', 'name': 'mini'},
        {'id': 'm2', 'name': 'box'},
        {'id': 'm3', 'name': 'pi'},
      ];
      t.onSend = (m) {
        if (m['req'] is! int) return;
        if (m['cmd'] == 'hosts') {
          t.emit({'event': 'hosts', 'req': m['req'], 'hosts': hosts});
        } else if (m['cmd'] == 'apps' && online.contains(m['id'])) {
          t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
        } else {
          t.emit({'event': 'error', 'req': m['req'], 'error': 'test: ${m['cmd']}'});
        }
      };
      t.emit({'event': 'hosts', 'hosts': hosts});
      await tester.runAsync(flush);
      later = Duration.zero;
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => now.add(later));
      addTearDown(s.dispose);
      await tester.runAsync(() async {
        for (var i = 0; i < 8; i++) {
          await flush();
        }
      });
    }

    testWidgets('the column card: quota and today; offline keeps today with 截至; off takes the card away', (tester) async {
      await boot(tester);
      s.toggleOverview();
      await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 1200, child: Overview(state: s))));
      await tester.pump();
      expect(find.byKey(const Key('ai-card-m1')), findsNothing);
      await emit(tester, {'event': 'ai_usage', 'id': 'm1', ...aiSnapshot()});
      expect(find.descendant(of: find.byKey(const Key('column-m1')), matching: find.byKey(const Key('ai-card-m1'))), findsOneWidget);
      expect(textOf(tester, 'ai-quota-m1'), '额度 Claude 剩 38% · Codex 剩 82% · agy 未接入额度');
      expect(textOf(tester, 'ai-today-m1'), r'今天 7 个任务 · 工时 11.5h · 忙碌 6.2h · ≈$41.3');
      await emit(tester, {'event': 'ai_usage', 'id': 'm1', 'gone': true});
      expect(find.byKey(const Key('ai-quota-m1')), findsNothing);
      expect(textOf(tester, 'ai-today-m1'), startsWith('离线 · 截至 ${aiClock(now)} · 今天'), reason: 'offline first: a long line loses its end');
      expect(tester.widget<Text>(find.byKey(const Key('ai-today-m1'))).maxLines, 3, reason: 'no quota line: room for 工时 and 忙碌');
      await emit(tester, {'event': 'ai_usage', 'id': 'm1', ...aiSnapshot()});
      await emit(tester, {'event': 'ai_usage', 'id': 'm1', 'off': true});
      expect(find.byKey(const Key('ai-card-m1')), findsNothing);
      await emit(tester, {'event': 'ai_usage', 'id': 'm2', ...aiSnapshot(backfilling: true)});
      expect(textOf(tester, 'ai-today-m2'), '统计中…');
      // A tap opens the detail.
      await tester.tap(find.byKey(const Key('ai-card-m2')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('ai-detail')), findsOneWidget);
      expect(find.text('box · AI 用量'), findsOneWidget);
    });

    testWidgets('需要你: one row per account and window across devices, no button, ignored', (tester) async {
      await boot(tester);
      Map<String, dynamic> dev(List<Map<String, dynamic>> subs) => {...aiSnapshot(), 'subscriptions': subs};
      await emit(tester, {'event': 'ai_usage', 'id': 'm1', ...dev([aiSub('claude', 90, level: 'warn', account: 'acct', readAt: 1796113000)])});
      await emit(tester, {'event': 'ai_usage', 'id': 'm2', ...dev([aiSub('claude', 96, level: 'danger', account: 'acct')])});
      await emit(tester, {'event': 'ai_usage', 'id': 'm3', ...dev([aiSub('codex', 20, plan: 'chatgpt-plus')])});
      final rows = s.needs.where((n) => n.kind == NeedKind.aiUsage).toList();
      expect(rows.single.text, 'Claude 5 小时额度用了 96%，2 小时 14 分后恢复（mini、box 共用）');
      await tester.pumpWidget(wrap(SizedBox(
        width: 1000,
        height: 1400,
        child: Align(alignment: Alignment.topRight, child: SizedBox(height: 48, child: NeedsYouAnchor(state: s))),
      )));
      s.toggleCorner(Corner.needs);
      await tester.pump();
      final target = rows.single.target;
      // Codex has room on pi: the row does not send the person there.
      expect(find.descendant(of: find.byKey(Key('need-row-$target')), matching: find.byType(RappButton)), findsNothing);
      expect(find.textContaining('Codex'), findsNothing);
      await tester.tap(find.byKey(Key('need-ignore-$target')));
      await tester.pump();
      expect(s.needs.where((n) => n.kind == NeedKind.aiUsage), isEmpty);
      expect(s.quietNeeds.where((n) => n.kind == NeedKind.aiUsage), hasLength(1));
      expect(find.text('已忽略 1'), findsOneWidget);
      // An offline device's quota is out of date: not counted.
      await emit(tester, {'event': 'ai_usage', 'id': 'm3', 'gone': true});
      expect(s.aiDeviceUsages.map((d) => d.id), ['m1', 'm2']);
    });

    testWidgets('an ignored quota: a rise shows, time does not, a real end does', (tester) async {
      await boot(tester);
      Future<void> put(String level, double used) => emit(tester, {
            'event': 'ai_usage', 'id': 'm1', ...aiSnapshot(),
            'subscriptions': [aiSub('claude', used, level: level, account: 'acct')],
          });
      List<NeedItem> rows() => s.needs.where((n) => n.kind == NeedKind.aiUsage).toList();
      await put('warn', 90);
      s.ignoreNeed(rows().single);
      expect(rows(), isEmpty);
      await put('danger', 96);
      expect(rows(), hasLength(1));
      await put('warn', 90);
      later += const Duration(hours: 3);
      expect(rows(), isEmpty);
      // Fine for under a minute: the same situation.
      await put('ok', 10);
      expect(rows(), isEmpty);
      later += const Duration(seconds: 30);
      expect(rows(), isEmpty);
      await put('warn', 90);
      expect(rows(), isEmpty);
      // Fine for a minute: over. The next one is new.
      await put('ok', 10);
      expect(rows(), isEmpty);
      later += needSitEndAfter;
      expect(rows(), isEmpty);
      await tester.runAsync(flush);
      await put('warn', 90);
      expect(rows(), hasLength(1));
    });
  });

  group('card', () {
    late DateTime clock;

    Future<void> show(WidgetTester tester, Map<String, dynamic> snap) async {
      await tester.pumpWidget(wrap(SizedBox(
        width: 400,
        child: AiUsageCard(id: 'd', usage: AiUsage.fromJson(snap), now: () => clock, onTap: () {}),
      )));
    }

    double opacity(WidgetTester tester) => tester.widget<Opacity>(find.byKey(const Key('ai-card-body-d'))).opacity;
    Color? colourOf(WidgetTester tester, String part) {
      final quota = tester.widget<Text>(find.byKey(const Key('ai-quota-d')));
      final spans = (quota.textSpan! as TextSpan).children!.whereType<TextSpan>();
      return spans.firstWhere((s) => s.text == part).style?.color;
    }

    testWidgets('a quota read over 30 minutes ago is grey; the whole card once the device has said nothing that long',
        (tester) async {
      clock = now;
      final m = aiSnapshot();
      ((m['subscriptions'] as List)[1] as Map)['windows'] = [
        {'kind': '5h', 'used_pct': 18, 'resets_at': 1796124000, 'read_at': 1796114000 - 45 * 60, 'level': 'ok'},
      ];
      await show(tester, m);
      final t = RappTokens.of(tester.element(find.byKey(const Key('ai-quota-d'))));
      expect(textOf(tester, 'ai-quota-d'), '额度 Claude 剩 38% · Codex 剩 82% · agy 未接入额度');
      expect(opacity(tester), 1);
      expect(colourOf(tester, 'Codex 剩 82%'), t.muted);
      // Claude's 5-hour window was read 100 s ago: still coloured by its level (注意, from the forecast).
      expect(colourOf(tester, 'Claude 剩 38%'), t.warn);
      // 29 more minutes: Claude's reading goes grey on its own, without a new snapshot.
      clock = now.add(const Duration(minutes: 29));
      await tester.pump(const Duration(minutes: 29));
      expect(colourOf(tester, 'Claude 剩 38%'), t.muted);
      expect(opacity(tester), 1);
      clock = now.add(const Duration(minutes: 31));
      await tester.pump(const Duration(minutes: 2));
      expect(opacity(tester), 0.5);
      // A new snapshot brings it back.
      clock = now.add(const Duration(minutes: 32));
      await show(tester, aiSnapshot(at: 1796114000 + 32 * 60)
        ..['subscriptions'] = [aiSub('claude', 40, readAt: 1796114000 + 31 * 60)]);
      expect(opacity(tester), 1);
      expect(colourOf(tester, 'Claude 剩 60%'), t.text);
    });
  });
}
