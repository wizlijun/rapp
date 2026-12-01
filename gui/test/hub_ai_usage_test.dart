import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';

import 'ai_usage_fixture.dart';
import 'fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    t = FakeTransport();
    hub = HubClient(t);
  });

  test('a pushed snapshot is kept; off drops it; gone keeps it marked offline; unsupported marks it old', () async {
    t.emit({'event': 'ai_usage', 'id': 'd1', ...aiSnapshot()});
    await flush();
    expect(hub.aiUsage['d1']!.today!.tasks, 7);
    expect(hub.aiUsageGone, isEmpty);
    t.emit({'event': 'ai_usage', 'id': 'd1', 'error': 'connection lost'});
    await flush();
    expect(hub.aiUsage['d1'], isNotNull, reason: 'an error keeps the last one');
    t.emit({'event': 'ai_usage', 'id': 'd1', 'gone': true});
    await flush();
    expect(hub.aiUsage['d1']!.today!.tasks, 7);
    expect(hub.aiUsageGone, {'d1'});
    t.emit({'event': 'ai_usage', 'id': 'd1', ...aiSnapshot()});
    await flush();
    expect(hub.aiUsageGone, isEmpty);
    t.emit({'event': 'ai_usage', 'id': 'd1', 'off': true});
    await flush();
    expect(hub.aiUsage['d1'], isNull);
    t.emit({'event': 'ai_usage', 'id': 'd2', 'unsupported': true});
    await flush();
    expect(hub.aiUsage['d2'], isNull);
    expect(hub.aiUsageOld, {'d2'});
    // gone for a device never heard keeps nothing.
    t.emit({'event': 'ai_usage', 'id': 'd3', 'gone': true});
    await flush();
    expect(hub.aiUsageGone, isEmpty);
  });

  test('a pushed line does not answer a pending refresh; the answer with its req does', () async {
    final f = hub.aiUsageRefresh('d1');
    final req = t.sent.last['req'];
    expect(t.sent.last, {'cmd': 'ai_usage_refresh', 'id': 'd1', 'req': req});
    t.emit({'event': 'ai_usage', 'id': 'd2', ...aiSnapshot(at: 1)});
    await flush();
    t.emit({'event': 'ai_usage', 'id': 'd1', 'req': req, ...aiSnapshot(at: 2)});
    expect((await f).at, 2);
    expect(hub.aiUsage['d1']!.at, 2);
    expect(hub.aiUsage['d2']!.at, 1);
  });

  test('tasks, daily, link and clear send their commands and read the answers', () async {
    final tasks = hub.aiUsageTasks('d1', since: 100, until: 200);
    expect(t.sent.last, {'cmd': 'ai_usage_tasks', 'id': 'd1', 'since': 100, 'until': 200, 'req': anything});
    t.emit({
      'event': 'ai_usage_tasks', 'id': 'd1', 'req': t.sent.last['req'],
      'tasks': [{'id': 'a', 'provider': 'agy', 'title': 't', 'cost': null, 'term': 'term:pty:x'}],
    });
    final list = await tasks;
    expect((list.single.provider, list.single.cost, list.single.term), ('agy', null, 'term:pty:x'));

    final daily = hub.aiUsageDaily('d1', 30);
    expect(t.sent.last, {'cmd': 'ai_usage_daily', 'id': 'd1', 'days': 30, 'req': anything});
    t.emit({'event': 'ai_usage_daily', 'id': 'd1', 'req': t.sent.last['req'], 'days': [aiSnapshot()['today']], 'currency': 'CNY', 'per_usd': 7.2});
    final d = await daily;
    expect((d.days.single.tasks, d.currency, d.perUsd), (7, 'CNY', 7.2));

    final link = hub.aiUsageLink('d1', 'claude', true);
    expect(t.sent.last, {'cmd': 'ai_usage_link', 'id': 'd1', 'provider': 'claude', 'on': true, 'req': anything});
    t.emit({'event': 'ai_usage_link', 'id': 'd1', 'req': t.sent.last['req'], 'quota_link': true});
    expect(await link, isTrue);

    final clear = hub.aiUsageClear('d1');
    expect(t.sent.last, {'cmd': 'ai_usage_clear', 'id': 'd1', 'req': anything});
    t.emit({'event': 'ai_usage', 'id': 'd1', 'req': t.sent.last['req'], ...aiSnapshot(at: 9)});
    expect((await clear).at, 9);
  });

  test('a refusal is thrown with its words', () async {
    final f = hub.aiUsageTasks('d1', since: 0);
    t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'not supported'});
    await expectLater(f, throwsA(isA<HubException>().having((e) => e.message, 'message', 'not supported')));
  });

  test('set_home forgets everything; the hub exiting keeps the last ones as offline', () async {
    t.emit({'event': 'ai_usage', 'id': 'd1', ...aiSnapshot()});
    t.emit({'event': 'home_set'});
    await flush();
    expect(hub.aiUsage, isEmpty);
    t.emit({'event': 'ai_usage', 'id': 'd1', ...aiSnapshot()});
    await flush();
    await t.die();
    await flush();
    expect(hub.aiUsageGone, {'d1'});
  });
}
