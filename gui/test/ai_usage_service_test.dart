import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/service_client.dart';

import 'ai_usage_fixture.dart';

/// A service with AI 用量: its components watch, its AI usage watch and the on-demand commands.
class AiFakeService {
  late ServerSocket server;
  final received = <Map<String, dynamic>>[];
  final _components = <Socket>[];
  final _ai = <Socket>[];
  final _all = <Socket>[];
  var aiOn = true;

  /// What `watch_ai_usage` answers when the component is on; null: `unknown cmd`.
  Map<String, dynamic>? snapshot = aiSnapshot();

  int get port => server.port;

  Future<void> start() async {
    server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    server.listen((s) {
      _all.add(s);
      var authed = false;
      s.cast<List<int>>().transform(utf8.decoder).transform(const LineSplitter()).listen((line) {
        final m = jsonDecode(line) as Map<String, dynamic>;
        if (!authed) {
          authed = true;
          return;
        }
        received.add(m);
        void say(Map<String, dynamic> v) => s.write('${jsonEncode(v)}\n');
        switch (m['cmd']) {
          case 'status':
            say({'ok': true, 'id': '999', 'name': 'bruce-mac'});
          case 'subscribe':
            say({'ok': true});
          case 'watch_components':
            _components.add(s);
            say(_list());
          case 'watch_ai_usage' when snapshot == null:
            say({'ok': false, 'error': 'unknown cmd'});
            s.destroy();
          case 'watch_ai_usage' when !aiOn:
            say({'ok': false, 'error': 'component_off'});
            s.destroy();
          case 'watch_ai_usage':
            _ai.add(s);
            say({'ok': true, ...snapshot!});
          case 'ai_usage_tasks':
            say({'ok': true, 'tasks': [{'id': 't1', 'provider': 'claude', 'title': 'x', 'cost': 1.5}]});
          case 'ai_usage_daily':
            say({'ok': true, 'days': [aiSnapshot()['today']], 'currency': 'USD', 'per_usd': 1});
          case 'ai_usage_refresh' || 'ai_usage_clear':
            say({'ok': true, ...aiSnapshot(at: 42)});
          case 'ai_usage_link':
            say({'ok': true, 'quota_link': m['on']});
          default:
            say({'ok': false, 'error': 'unknown cmd'});
        }
      }, onError: (_) {});
    });
  }

  Map<String, dynamic> _list() => {
        'ok': true,
        'components': [
          {'id': 'load', 'name': '系统资源', 'on': false, 'status': 'off'},
          {'id': 'ai_usage', 'name': 'AI 用量', 'on': aiOn, 'status': aiOn ? 'running' : 'off', 'config_version': 1, 'rev': 1},
        ],
      };

  /// Switches AI 用量: the components watch says so, and the AI usage watch ends with `component_off`.
  void switchAi(bool on) {
    aiOn = on;
    if (!on) {
      for (final s in _ai) {
        s.write('{"ok":false,"error":"component_off"}\n');
        s.destroy();
      }
      _ai.clear();
    }
    for (final s in _components) {
      s.write('${jsonEncode(_list())}\n');
    }
  }

  void push(Map<String, dynamic> snap) {
    for (final s in _ai) {
      s.write('${jsonEncode({'ok': true, ...snap})}\n');
    }
  }

  Future<void> stop() async {
    for (final s in _all) {
      s.destroy();
    }
    await server.close();
  }
}

Future<void> until(bool Function() cond, {Duration timeout = const Duration(seconds: 5)}) async {
  final end = DateTime.now().add(timeout);
  while (!cond()) {
    if (DateTime.now().isAfter(end)) throw TimeoutException('condition not met');
    await Future<void>.delayed(const Duration(milliseconds: 10));
  }
}

void main() {
  late AiFakeService svc;
  late ServiceMonitor m;

  setUp(() async {
    svc = AiFakeService();
    await svc.start();
    m = ServiceMonitor(readToken: () async => 'tok', port: svc.port, retry: const Duration(milliseconds: 50));
  });

  tearDown(() async {
    m.dispose();
    await svc.stop();
  });

  test('the watch opens once the components list says AI 用量 is on, and follows each snapshot', () async {
    m.start();
    await until(() => m.aiUsage != null);
    expect(m.aiUsage!.today!.tasks, 7);
    expect(svc.received.where((r) => r['cmd'] == 'watch_ai_usage').single, {'cmd': 'watch_ai_usage'});
    svc.push(aiSnapshot(at: 5));
    await until(() => m.aiUsage!.at == 5);
  });

  test('switched off: the snapshot goes; switched back on: the watch opens again', () async {
    m.start();
    await until(() => m.aiUsage != null);
    svc.switchAi(false);
    await until(() => m.aiUsage == null);
    svc.switchAi(true);
    await until(() => m.aiUsage != null);
    expect(svc.received.where((r) => r['cmd'] == 'watch_ai_usage').length, 2);
  });

  test('off from the start: never asked until it is on', () async {
    svc.aiOn = false;
    m.start();
    await until(() => m.components != null);
    await Future<void>.delayed(const Duration(milliseconds: 100));
    expect(svc.received.where((r) => r['cmd'] == 'watch_ai_usage'), isEmpty);
    expect(m.aiUsage, isNull);
  });

  test('an old service: aiUsageOld, not asked again', () async {
    svc.snapshot = null;
    m.start();
    await until(() => m.aiUsageOld);
    svc.switchAi(true);
    await Future<void>.delayed(const Duration(milliseconds: 100));
    expect(svc.received.where((r) => r['cmd'] == 'watch_ai_usage').length, 1);
  });

  test('on-demand commands', () async {
    m.start();
    await until(() => m.aiUsage != null);
    final tasks = await m.aiUsageTasks(since: 100);
    expect(tasks.single.cost, 1.5);
    expect(svc.received.lastWhere((r) => r['cmd'] == 'ai_usage_tasks'), {'cmd': 'ai_usage_tasks', 'since': 100});
    expect((await m.aiUsageDaily(30)).days.single.tasks, 7);
    expect(svc.received.lastWhere((r) => r['cmd'] == 'ai_usage_daily'), {'cmd': 'ai_usage_daily', 'days': 30});
    expect((await m.aiUsageRefresh()).at, 42);
    expect(m.aiUsage!.at, 42, reason: 'a refresh replaces the snapshot');
    expect(await m.aiUsageLink('claude', true), isTrue);
    expect(svc.received.lastWhere((r) => r['cmd'] == 'ai_usage_link'), {'cmd': 'ai_usage_link', 'provider': 'claude', 'on': true});
    expect((await m.aiUsageClear()).at, 42);
  });
}
