import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/home_screen.dart' show phoneHomeModel;
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late Directory tmp;
  late DateTime now;
  late MainState st;

  Future<void> pump() => Future<void>.delayed(Duration.zero);

  MainState make() {
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => now);
    addTearDown(s.dispose);
    return s;
  }

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('host_suggest_test');
    t = FakeTransport();
    hub = HubClient(t);
    now = DateTime(2026, 12, 10, 10);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await pump();
    // A device id, so the quiet store has a folder to keep its file in.
    File('${tmp.path}/local/service.json')
      ..createSync(recursive: true)
      ..writeAsStringSync('{"id":"M1"}');
    st = make();
  });

  tearDown(() => tmp.deleteSync(recursive: true));

  TermRow row(int i, String state, {bool dead = false}) =>
      TermRow('term:pty:$i', '$i', 'claude', null, 1, 0, 0, dead, false, ps: TermPs(state, seq: 1));

  void put(int working, {int blocked = 0, int idle = 0}) {
    hub.termLists['111'] = TermList('111', terms: [
      for (var i = 0; i < working; i++) row(i, 'working'),
      for (var i = 0; i < blocked; i++) row(100 + i, 'blocked'),
      for (var i = 0; i < idle; i++) row(200 + i, 'idle'),
    ]);
  }

  void host({bool on = false, bool supported = true}) {
    hub.components['111'] = [
      {'id': 'host', 'name': 'Host', 'on': on, 'supported': supported, 'status': on ? 'running' : 'off'},
    ];
  }

  List<NeedItem> rows([MainState? s]) => (s ?? st).needs.where((n) => n.kind == NeedKind.hostSuggest).toList();

  void later(int seconds) => now = now.add(Duration(seconds: seconds));

  test('six_working_after_a_minute', () {
    host();
    put(6);
    expect(rows(), isEmpty);
    later(59);
    expect(rows(), isEmpty);
    later(1);
    final n = rows().single;
    expect((n.target, n.device, n.key, n.sit), ('hostsuggest\n111', '111', 'hostsuggest\n111', 'hostsuggest\n111'));
    expect(n.text, '这台 mini 上有 6 个终端在干活 · 让 Host 帮你盯着？');
    put(8);
    expect(rows().single.text, contains('8 个终端'));
  });

  test('five_or_blocked_or_idle_dont_count', () {
    host();
    put(5, blocked: 2, idle: 1);
    later(120);
    expect(rows(), isEmpty);
    // A dead one does not count either.
    hub.termLists['111'] = TermList('111', terms: [for (var i = 0; i < 5; i++) row(i, 'working'), row(9, 'working', dead: true)]);
    later(120);
    expect(rows(), isEmpty);
  });

  test('drop_resets_hold', () {
    host();
    put(6);
    expect(rows(), isEmpty);
    later(30);
    put(5);
    expect(rows(), isEmpty);
    put(6);
    expect(rows(), isEmpty);
    later(59);
    expect(rows(), isEmpty); // 89 s after the first rise, 59 after the second
    later(1);
    expect(rows(), hasLength(1));
  });

  test('host_on_or_unsupported_no_need', () {
    put(8);
    // No component list yet: nothing is known.
    expect(rows(), isEmpty);
    later(120);
    expect(rows(), isEmpty);
    host(on: true);
    expect(rows(), isEmpty);
    later(120);
    expect(rows(), isEmpty);
    host(supported: false);
    expect(rows(), isEmpty);
    later(120);
    expect(rows(), isEmpty);
    host();
    expect(rows(), isEmpty);
    later(60);
    expect(rows(), hasLength(1));
  });

  test('offline_device_no_need', () async {
    host();
    put(8);
    t.emit({'event': 'presence', 'id': '111', 'online': true});
    await pump();
    expect(rows(), isEmpty);
    later(120);
    expect(rows(), hasLength(1));
    t.emit({'event': 'presence', 'id': '111', 'online': false});
    await pump();
    expect(rows(), isEmpty);
  });

  test('no_thanks_is_permanent', () async {
    host();
    put(8);
    expect(rows(), isEmpty);
    later(61);
    st.ignoreNeed(rows().single);
    expect(rows(), isEmpty);
    put(10);
    later(3600);
    expect(rows(), isEmpty);
    put(2);
    later(3600);
    put(10);
    later(120);
    expect(rows(), isEmpty);
    // After a restart of the quiet store.
    final again = make();
    later(1);
    expect(rows(again), isEmpty);
    later(120);
    expect(rows(again), isEmpty);
    expect(again.quietNeeds.where((n) => n.kind == NeedKind.hostSuggest), hasLength(1));
  });

  test('phone_card_present', () {
    host();
    put(7);
    expect(rows(), isEmpty);
    expect(rows(), isEmpty);
    later(60);
    final items = phoneHomeModel(st, PhoneNav(st)).items.where((i) => i.need?.kind == NeedKind.hostSuggest).toList();
    final card = items.single;
    expect((card.button, card.device), (HomeButton.gotIt, 'mini'));
    expect(card.line, contains('7 个终端'));
    // 「知道了」 is 「不用」.
    st.ignoreNeed(card.need!, via: 'gotit');
    expect(phoneHomeModel(st, PhoneNav(st)).items.where((i) => i.need?.kind == NeedKind.hostSuggest), isEmpty);
  });
}
