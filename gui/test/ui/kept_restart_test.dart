// A kept terminal opened again by its device after it was taken away (kept-restart spec §7): its card's second line says so
// for a day; one the device stopped opening again (§5) has a row in 需要你 whose 「恢复」 opens it by hand.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/home_screen.dart' show phoneHomeModel;
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/ui/keep_mark.dart' show restartedWord;
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

void main() {
  test('the list carries restarted and stopped', () {
    final l = termListFromJson({
      'terms': [
        {'id': 'term:pty:1797526425T01', 'name': 'llm', 'command': 'zsh', 'keep': true, 'restarted': 1797526500},
        {'id': 'term:pty:1797526425T02', 'name': 'x', 'command': 'zsh'},
      ],
      'hosts': [
        {
          'host': null,
          'stopped': [
            {'id': 'term:pty:1797526425T03', 'name': 'rapp-llm 服务', 'at': 1797526600, 'n': 3},
            {'id': 7},
          ],
        },
      ],
    }, '111');
    expect([for (final r in l.terms) r.restarted], [1797526500, 0]);
    final s = l.own!.stopped.single;
    expect((s.id, s.name, s.at, s.n, s.key), ('term:pty:1797526425T03', 'rapp-llm 服务', 1797526600, 3, '1797526425T03'));
    // Kept when the device's apps are set.
    expect(l.withApps(['Terminal']).own!.stopped.single.id, s.id);
  });

  test('「自动重开」 with the time, for a day', () {
    final at = DateTime(2026, 12, 18, 8, 2);
    final secs = at.millisecondsSinceEpoch ~/ 1000;
    expect(restartedWord(0, at), isNull);
    expect(restartedWord(secs, at.add(const Duration(minutes: 5))), '自动重开 12-18 08:02');
    expect(restartedWord(secs, at.add(const Duration(hours: 23))), '自动重开 12-18 08:02');
    expect(restartedWord(secs, at.add(const Duration(hours: 25))), isNull);
  });

  group('需要你', () {
    late FakeTransport t;
    late HubClient hub;
    late MainState st;

    Future<void> pump() => Future<void>.delayed(Duration.zero);

    Future<void> boot() async {
      final tmp = Directory.systemTemp.createTempSync('kept_restart');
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
      File('${tmp.path}/local/service.json')
        ..createSync(recursive: true)
        ..writeAsStringSync('{"id":"M1"}');
      st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
      addTearDown(st.dispose);
    }

    void list(List<TermStopped> stopped) {
      hub.termLists['111'] = TermList('111', hosts: [TermHost(null, launchers: const ['Terminal'], stopped: stopped)]);
    }

    List<NeedItem> rows() => st.needs.where((n) => n.kind == NeedKind.keptStop).toList();

    const one = TermStopped('term:pty:1797526425T03', 'rapp-llm 服务', at: 1797526600, n: 3);

    test('a row while the device says it stopped; gone once it does not', () async {
      await boot();
      list(const []);
      expect(rows(), isEmpty);
      list(const [one]);
      final n = rows().single;
      expect((n.target, n.device, n.title, n.key), ('term:pty:1797526425T03', '111', 'rapp-llm 服务', 'kstop\n111\nterm:pty:1797526425T03'));
      expect(n.text, '「rapp-llm 服务」@ mini：10 分钟里断了 4 次，先不自动重开了。查一下原因，再点「恢复」');
      expect(st.tagsOfNeed(n), isNull, reason: 'no scope hides it');
      // The phone: a card that says so.
      final card = phoneHomeModel(st, PhoneNav(st)).items.where((i) => i.need?.kind == NeedKind.keptStop).single;
      expect((card.line, card.device, card.button, card.sessionKey), (n.text, 'mini', HomeButton.gotIt, null));
      list(const []);
      expect(rows(), isEmpty);
    });

    test('「恢复」 restores that one by its key', () async {
      await boot();
      list(const [one]);
      st.goToNeed(rows().single);
      await pump();
      final sent = t.sent.where((m) => '$m'.contains('1797526425T03')).toList();
      expect(sent, isNotEmpty, reason: '${t.sent}');
      expect('${sent.first}', contains('restore'));
    });
  });
}
