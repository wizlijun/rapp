import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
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
    tmp = Directory.systemTemp.createTempSync('needs_plain_test');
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

  TermRow row(String id, TermPs ps, {TermCard? card}) =>
      TermRow(id, id, 'zsh', null, 1, 0, 0, false, false, ps: ps, card: card, fg: 'codex');

  NeedItem need(String id) => st.needs.where((n) => n.kind == NeedKind.terminal && n.target == id).single;

  test('an agent asking to run a command keeps the command as it is', () {
    const cmd = 'rm -rf `pwd`/a/b/c';
    hub.termLists['111'] = TermList('111', terms: [
      row('x', TermPs('blocked', app: 'codex', kind: 'permission', seq: 1, since: 1, ask: TermAsk('command', cmd, whole: true), msg: cmd)),
    ]);
    final n = need('x');
    expect(n.text, contains(cmd));
    expect(n.raw, isNull);
  });

  test('a card of rapp keeps its text and has no original', () {
    hub.termLists['111'] = TermList('111', terms: [
      row('y', TermPs('blocked', app: 'rapp', kind: 'permission', seq: 1, since: 1, msg: '**Host** 要在 n 里删 x', ask: TermAsk('command', 'rm x', whole: true)),
          card: TermCard('zsh-1', cwd: '/w', kinds: const ['rm'], host: true, plain: true)),
    ]);
    final n = need('y');
    expect(n.text, '**Host** 要在 n 里删 x');
    expect(n.raw, isNull);
  });
}
