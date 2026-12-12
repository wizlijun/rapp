// An AI CLI not started for want of a model the plan can use (model tier spec §3): the terminal's row carries `need`,
// and 需要你 has a row for it until the next command runs there.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/home_screen.dart' show phoneHomeModel;
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

const why = '这台电脑的 codex 用不了默认模型 GPT-6.2 Sol（套餐或版本不支持）。写明模型再开，比如：codex -m gpt-6-luna';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late Directory tmp;
  late MainState st;

  Future<void> pump() => Future<void>.delayed(Duration.zero);

  Future<void> boot({FakeStateSync? sync}) async {
    tmp = Directory.systemTemp.createTempSync('model_stop_need');
    addTearDown(() => tmp.deleteSync(recursive: true));
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
        {'id': '222', 'name': 'box'},
      ],
    });
    await pump();
    File('${tmp.path}/local/service.json')
      ..createSync(recursive: true)
      ..writeAsStringSync('{"id":"M1"}');
    st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync);
    addTearDown(st.dispose);
  }

  void list(String? need) {
    hub.termLists['111'] = TermList('111', terms: [
      TermRow('term:pty:1', 'build', 'zsh', null, 1, 0, 0, false, false, need: need),
    ]);
  }

  List<NeedItem> rows() => st.needs.where((n) => n.kind == NeedKind.modelStop).toList();

  test('a row while the terminal says why; gone once it does not', () async {
    await boot();
    list(null);
    expect(rows(), isEmpty);
    list(why);
    final n = rows().single;
    expect((n.target, n.device, n.title, n.key), ('term:pty:1', '111', 'build', 'stop\n111\nterm:pty:1'));
    expect(n.text, 'build @ mini：$why');
    list(null);
    expect(rows(), isEmpty);
  });

  test('a tap goes to that terminal', () async {
    await boot();
    list(why);
    final n = rows().single;
    expect(st.tagsOfNeed(n), isEmpty);
    st.goToNeed(n);
    await pump();
    expect(t.sent.any((m) => '$m'.contains('term:pty:1')), isTrue, reason: '${t.sent}');
    // The phone: a card that goes there too.
    final card = phoneHomeModel(st, PhoneNav(st)).items.where((i) => i.need?.kind == NeedKind.modelStop).single;
    expect((card.sessionKey, card.line, card.device, card.button), ('111/term:pty:1', n.text, 'mini', HomeButton.gotIt));
  });

  test('✕ puts this time aside; another reason comes back', () async {
    await boot();
    list(why);
    st.ignoreNeed(rows().single);
    expect(rows(), isEmpty);
    expect(st.quietNeeds.where((n) => n.kind == NeedKind.modelStop), hasLength(1));
    list('这台电脑的 codex 用不了默认模型 GPT-6.2 Sol（套餐或版本不支持）。写明模型再开，比如：codex -m gpt-luna');
    expect(rows(), hasLength(1));
  });

  // A shell that waits is no session to the center service: only a device whose list is read here has the row, and the
  // phone makes no card of any kind from the service's rows for it.
  test('a device not read here: no row, and no card from the center service\'s rows', () async {
    final sync = FakeStateSync(Directory.systemTemp.createTempSync('model_stop_sync').path)
      ..ids['G'] = '222'
      ..status = StateStatus.connected
      ..sessionList = [
        // As an older device's outbox made it: a state made up for a row with only `need`.
        ('222', {'session': 'term:pty:7', 'name': 'deploy', 'state': 'idle', 'need': why}),
      ];
    await boot(sync: sync);
    expect(rows(), isEmpty);
    final items = phoneHomeModel(st, PhoneNav(st)).items;
    expect(items.where((i) => i.sessionKey == '222/term:pty:7'), isEmpty, reason: '${items.map((i) => i.what)}');
    // Read here once its list comes: then it has the row.
    hub.termLists['222'] = TermList('222', terms: [
      TermRow('term:pty:7', 'deploy', 'zsh', null, 1, 0, 0, false, false, need: why),
    ]);
    expect(rows().single.text, 'deploy @ box：$why');
  });
}
