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

  test('the Host card asks no tasks for its model: the mark comes from its terminal row (model-tier spec §4)', () {
    hub.components['111'] = [
      {'id': 'host', 'name': 'Host', 'on': true, 'supported': true, 'status': 'on', 'rev': 1},
    ];
    hub.termLists['111'] = TermList('111', terms: [
      const TermRow('term:pty:h', 'host', 'claude', null, 1, 0, 1, false, false, hostAgent: true),
    ]);
    hub.aiUsage['111'] = AiUsage.fromJson(aiSnapshot());
    expect(st.hostPresenceOf('111')!.kind, HostKind.on);
    expect(t.sent.where((m) => m['cmd'] == 'ai_usage_tasks'), isEmpty);
  });
}
