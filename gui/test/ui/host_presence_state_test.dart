import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late Directory tmp;
  late MainState st;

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
    st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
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

  test('a failed host_get is not asked again until the rev changes', () async {
    host();
    st.hostPresenceOf('111');
    t.emit({'event': 'error', 'req': lastReq(), 'error': 'boom'});
    await pump();
    for (var i = 0; i < 3; i++) {
      expect(st.hostPresenceOf('111'), isNull);
    }
    expect(asks(), 1);
    host(rev: 2);
    st.hostPresenceOf('111');
    expect(asks(), 2);
  });

  test('old version counts by the configured dir', () async {
    host();
    st.hostPresenceOf('111');
    t.emit({'event': 'error', 'req': lastReq(), 'error': 'old version'});
    await pump();
    expect(st.hostPresenceOf('111')!.kind, HostKind.none);
  });
}
