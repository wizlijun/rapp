import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ai_usage_model.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../ai_usage_fixture.dart';
import '../fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late Directory tmp;
  late MainState st;
  var now = DateTime(2026, 12, 11, 9);

  Future<void> pump() => Future<void>.delayed(Duration.zero);
  int asks() => t.sent.where((m) => m['cmd'] == 'host_get').length;
  int lastReq() => t.sent.lastWhere((m) => m['cmd'] == 'host_get')['req'] as int;

  void host({int rev = 1}) {
    hub.components['111'] = [
      {'id': 'host', 'name': 'Host', 'on': false, 'supported': true, 'status': 'off', 'rev': rev},
    ];
  }

  setUp(() async {
    final saved = caps;
    addTearDown(() => caps = saved);
    caps = PlatformCaps.forOs('ios');
    tmp = Directory.systemTemp.createTempSync('host_presence_state');
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await pump();
    now = DateTime(2026, 12, 11, 9);
    st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => now);
    addTearDown(st.dispose);
  });

  tearDown(() => tmp.deleteSync(recursive: true));

  test('asks once, answers off, and asks again only for a new rev', () async {
    host();
    expect(st.hostPresenceOf('111'), isNull);
    expect(st.hostPresenceOf('111'), isNull);
    expect(asks(), 1);
    t.emit({'event': 'host_get', 'req': lastReq(), 'ok': true, 'config': {'version': 1}});
    await pump();
    expect(st.hostPresenceOf('111')!.kind, HostKind.off);
    expect(asks(), 1);
    host(rev: 2);
    expect(st.hostPresenceOf('111'), isNull);
    expect(asks(), 2);
  });

  test('a failed host_get is asked again after a minute, or at once for a new rev', () async {
    host();
    st.hostPresenceOf('111');
    t.emit({'event': 'error', 'req': lastReq(), 'error': 'boom'});
    await pump();
    for (var i = 0; i < 3; i++) {
      expect(st.hostPresenceOf('111'), isNull);
    }
    expect(asks(), 1);
    now = now.add(MainState.hostConfigRetry - const Duration(seconds: 1));
    st.hostPresenceOf('111');
    expect(asks(), 1, reason: 'not before the minute is up');
    now = now.add(const Duration(seconds: 1));
    expect(st.hostPresenceOf('111'), isNull);
    st.hostPresenceOf('111');
    expect(asks(), 2, reason: 'once, not on every look');
    t.emit({'event': 'host_get', 'req': lastReq(), 'ok': true, 'config': {'version': 1}});
    await pump();
    expect(st.hostPresenceOf('111')!.kind, HostKind.off);
    // A new rev asks at once, even within a minute of a failure.
    host(rev: 2);
    st.hostPresenceOf('111');
    expect(asks(), 3);
    t.emit({'event': 'error', 'req': lastReq(), 'error': 'boom'});
    await pump();
    host(rev: 3);
    st.hostPresenceOf('111');
    expect(asks(), 4);
  });

  test('an old service is not asked again', () async {
    host();
    st.hostPresenceOf('111');
    t.emit({'event': 'error', 'req': lastReq(), 'error': 'old version'});
    await pump();
    now = now.add(const Duration(minutes: 5));
    expect(st.hostPresenceOf('111')!.kind, HostKind.none);
    expect(asks(), 1);
  });

  test('old version counts by the configured dir', () async {
    host();
    st.hostPresenceOf('111');
    t.emit({'event': 'error', 'req': lastReq(), 'error': 'old version'});
    await pump();
    expect(st.hostPresenceOf('111')!.kind, HostKind.none);
  });

  group('the Host card model', () {
    int taskAsks() => t.sent.where((m) => m['cmd'] == 'ai_usage_tasks').length;
    int taskReq() => t.sent.lastWhere((m) => m['cmd'] == 'ai_usage_tasks')['req'] as int;
    Map<String, Object> task(String term, String model, int tokens) => {
          'id': 't-$term-$model',
          'term': term,
          'by_model': [
            {'provider': 'claude', 'model': model, 'tokens': {'input': tokens, 'output': 0}},
          ],
        };

    void on({String term = 'term:pty:h'}) {
      hub.components['111'] = [
        {'id': 'host', 'name': 'Host', 'on': true, 'supported': true, 'status': 'on', 'rev': 1},
      ];
      hub.termLists['111'] = TermList('111', terms: [
        TermRow(term, 'host', 'claude', null, 1, 0, 1, false, false, hostAgent: true),
      ]);
      hub.aiUsage['111'] = AiUsage.fromJson(aiSnapshot());
    }

    Future<void> answer(List<Object> tasks) async {
      t.emit({'event': 'ai_usage_tasks', 'req': taskReq(), 'tasks': tasks});
      await pump();
    }

    test('asks once, shows the model, and asks again only after 5 minutes', () async {
      on();
      expect(st.hostPresenceOf('111')!.kind, HostKind.on);
      expect(st.hostPresenceOf('111')!.model, isNull);
      expect(taskAsks(), 1);
      final since = t.sent.lastWhere((m) => m['cmd'] == 'ai_usage_tasks')['since'];
      expect(since, now.subtract(const Duration(days: 7)).millisecondsSinceEpoch ~/ 1000);
      await answer([task('term:pty:h', 'claude-opus-5-5', 900), task('term:pty:x', 'claude-haiku-5-5', 9000)]);
      for (var i = 0; i < 3; i++) {
        expect(st.hostPresenceOf('111')!.model, 'Opus 5.5');
      }
      expect(taskAsks(), 1);
      now = now.add(const Duration(minutes: 4, seconds: 59));
      st.hostPresenceOf('111');
      expect(taskAsks(), 1);
      now = now.add(const Duration(seconds: 1));
      expect(st.hostPresenceOf('111')!.model, 'Opus 5.5', reason: 'the last answer shows while asking again');
      expect(taskAsks(), 2);
      await answer([task('term:pty:h', 'claude-sonnet-5-5', 900)]);
      expect(st.hostPresenceOf('111')!.model, 'Sonnet 5.5');
    });

    test('a failure is kept until the window ends', () async {
      on();
      st.hostPresenceOf('111');
      t.emit({'event': 'error', 'req': taskReq(), 'error': 'not supported'});
      await pump();
      for (var i = 0; i < 3; i++) {
        expect(st.hostPresenceOf('111')!.model, isNull);
      }
      expect(taskAsks(), 1);
      now = now.add(const Duration(minutes: 5));
      st.hostPresenceOf('111');
      expect(taskAsks(), 2);
    });

    test('a new Host terminal asks at once', () async {
      on();
      st.hostPresenceOf('111');
      await answer([task('term:pty:h', 'claude-opus-5-5', 900)]);
      on(term: 'term:pty:h2');
      expect(st.hostPresenceOf('111')!.model, isNull, reason: 'the old terminal\'s model is not this one\'s');
      expect(taskAsks(), 2);
    });

    test('a device that went away forgets the model and asks again when back', () async {
      on();
      st.hostPresenceOf('111');
      await answer([task('term:pty:h', 'claude-opus-5-5', 900)]);
      expect(st.hostPresenceOf('111')!.model, 'Opus 5.5');
      t.emit({'event': 'hosts', 'hosts': <Object>[]});
      await pump();
      expect(st.hostPresenceOf('111'), isNull);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini'},
        ],
      });
      await pump();
      on();
      expect(st.hostPresenceOf('111')!.model, isNull, reason: 'not the answer from before it went away');
      expect(taskAsks(), 2);
    });

    test('no AI 用量 here: nothing is asked', () async {
      on();
      hub.aiUsage.remove('111');
      expect(st.hostPresenceOf('111')!.model, isNull);
      expect(taskAsks(), 0);
    });
  });
}
