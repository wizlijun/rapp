// 项目最低档提醒 (model tier spec §6): an AI terminal of a project on a tier below the project's least one is in
// 需要你 once per terminal and model·depth; nothing is held back.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart' show phoneHomeModel;
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';

void main() {
  final table = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
  final saved = ModelTable.current;
  late FakeTransport t;
  late HubClient hub;
  late Directory tmp;
  late MainState st;
  late Project p;

  Future<void> pump() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    ModelTable.current = table;
    addTearDown(() => ModelTable.current = saved);
    tmp = Directory.systemTemp.createTempSync('model_tier_need');
    addTearDown(() => tmp.deleteSync(recursive: true));
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await pump();
    // A device id, so the quiet store and the prefs have a folder.
    File('${tmp.path}/local/service.json')
      ..createSync(recursive: true)
      ..writeAsStringSync('{"id":"M1"}');
    st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    addTearDown(st.dispose);
    p = st.createProject('发版')!;
    p.members.add(Member(const AppRef('111', 'term:pty:1', 'build')));
    st.setProjectMinTier(p.id, Tier.strong);
  });

  /// Terminal 1 of device 111 runs [model] at [effort] (no AI CLI: null).
  void run(String? model, [String effort = 'high', String term = 'term:pty:1']) {
    hub.termLists['111'] = TermList('111', terms: [
      TermRow(term, 'build', 'claude', null, 1, 0, 0, false, false,
          ai: model == null ? null : AiRun(prog: 'claude', model: model, effort: effort)),
    ]);
  }

  List<NeedItem> rows() => st.needs.where((n) => n.kind == NeedKind.modelTier).toList();

  test('below the project\'s least tier: one row that says which model, which tier and what the project asks', () {
    run('claude-sonnet-5-5');
    final n = rows().single;
    expect((n.target, n.device, n.title), ('term:pty:1', '111', 'build'));
    expect(n.text, '“build” 在用 So·H（中档），项目「发版」要求至少强档');
    expect(st.tagsOfNeed(n), [p.id]);
    // On the phone too, a tap goes to the terminal.
    final card = phoneHomeModel(st, PhoneNav(st)).items.where((i) => i.need?.kind == NeedKind.modelTier).single;
    expect((card.device, card.sessionKey, card.line), ('mini', '111/term:pty:1', n.text));
  });

  test('at or above it: none; nothing set on the project: none', () {
    run('claude-opus-5-5');
    expect(rows(), isEmpty);
    run('claude-fable-5-2');
    expect(rows(), isEmpty);
    run('claude-haiku-5-5', 'medium');
    expect(rows(), hasLength(1));
    st.setProjectMinTier(p.id, null);
    expect(p.minTier, isNull);
    expect(rows(), isEmpty);
  });

  test('a terminal in no project with a least tier: none', () {
    run('claude-sonnet-5-5', 'high', 'term:pty:9');
    expect(rows(), isEmpty);
  });

  test('model not read or not in the table: none', () {
    run(null);
    expect(rows(), isEmpty);
    hub.termLists['111'] = TermList('111', terms: [
      TermRow('term:pty:1', 'build', 'claude', null, 1, 0, 0, false, false, ai: const AiRun(prog: 'claude')),
    ]);
    expect(rows(), isEmpty);
    run('llama-3');
    expect(rows(), isEmpty);
  });

  test('once: ✕ puts it aside; the same model again after the program restarts is not raised', () {
    run('claude-sonnet-5-5');
    st.ignoreNeed(rows().single);
    expect(rows(), isEmpty);
    expect(st.quietNeeds.where((n) => n.kind == NeedKind.modelTier), hasLength(1));
    // The program ends and starts again on the same model.
    run(null);
    expect(st.needs.where((n) => n.kind == NeedKind.modelTier), isEmpty);
    run('claude-sonnet-5-5');
    expect(rows(), isEmpty);
    expect(st.quietNeeds.where((n) => n.kind == NeedKind.modelTier), isEmpty);
  });

  test('once: looked at (a tap) is enough; another model on that terminal is a new row', () {
    run('claude-sonnet-5-5');
    st.goToNeed(rows().single);
    expect(rows(), isEmpty);
    run('claude-haiku-5-5', 'medium');
    final n = rows().single;
    expect(n.text, contains('Ha·M（轻档）'));
    // Back to the one already told: not again.
    run('claude-sonnet-5-5');
    expect(rows(), isEmpty);
  });

  test('told stays told for the next run of the app', () async {
    run('claude-sonnet-5-5');
    st.goToNeed(rows().single);
    await pump();
    final again = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs.load(st.data.prefsDir()!));
    addTearDown(again.dispose);
    expect(again.needs.where((n) => n.kind == NeedKind.modelTier), isEmpty);
  });

  test('the strictest of its projects counts', () {
    final q = st.createProject('日常')!;
    q.members.add(Member(const AppRef('111', 'term:pty:1', 'build')));
    st.setProjectMinTier(q.id, Tier.top);
    run('claude-opus-5-5');
    expect(rows().single.text, '“build” 在用 Op·H（强档），项目「日常」要求至少顶级档');
  });

  test('a Host-confirmed tier counts over the table\'s', () {
    hub.components['111'] = [
      {
        'id': 'host',
        'on': true,
        'status': 'running',
        'detail': {
          'models': [
            {'vendor': 'anthropic', 'model': 'claude-sonnet-5-5', 'effort': 'H', 'tier': 'strong'},
          ],
        },
      },
    ];
    run('claude-sonnet-5-5');
    expect(rows(), isEmpty);
  });
}
