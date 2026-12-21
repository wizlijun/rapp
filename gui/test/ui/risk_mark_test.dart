// 外部风险 (external-risk spec §3.3): the rows say which terminal is marked and which Host is in its round; every card of
// a marked terminal carries the one warning mark; the card's menu marks it and takes the mark off (off asks first),
// sending the hub's risk_term; an old device is told apart.
import 'dart:io';

import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/ui/card_menu.dart' show cardMenuGroups;
import 'package:rapp/ui/card_detail.dart' show CardDetail;
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/host_card_menu.dart' show hostCardMenu;
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/local_terms.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/risk_mark.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import 'helpers.dart';

TermRow _row(String key, {bool risk = false, bool round = false, bool host = false}) =>
    TermRow('term:pty:$key', key, 'zsh', null, 1, 0, 1, false, false, risk: risk, externalRound: round, hostAgent: host);

void main() {
  group('rows', () {
    test('a row is marked, or in its round, only when the device says so', () {
      final list = termListFromJson({
        'id': 'd1',
        'terms': [
          {'id': 'term:pty:bot', 'name': 'bot', 'risk': true},
          {'id': 'term:pty:host', 'name': 'host', 'host_agent': true, 'external_round': true},
          {'id': 'term:pty:plain', 'name': 'plain'},
          {'id': 'term:pty:odd', 'name': 'odd', 'risk': 'yes', 'external_round': 1},
        ],
      }, 'd1');
      expect([for (final r in list.terms) r.risk], [true, false, false, false]);
      expect([for (final r in list.terms) r.externalRound], [false, true, false, false]);
    });
  });

  group('HubClient.riskTerm', () {
    late FakeTransport t;
    late HubClient hub;
    setUp(() {
      t = FakeTransport();
      hub = HubClient(t);
    });

    test('marks: sends risk_term off false, waits for term_risk, then asks for the list', () async {
      final f = hub.riskTerm('d1', 'term:pty:bot');
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'risk_term', 'id': 'd1', 'term': 'term:pty:bot', 'off': false, 'req': anything});
      t.emit({'event': 'term_risk', 'id': 'd1', 'term': 'term:pty:bot', 'risk': true, 'req': cmd['req']});
      await Future<void>.delayed(Duration.zero);
      expect(t.sent.last['cmd'], 'terms');
      t.emit({'event': 'terms', 'id': 'd1', 'terms': [], 'req': t.sent.last['req']});
      expect(await f, isTrue);
    });

    test('takes it off with off true', () async {
      final f = hub.riskTerm('d1', 'term:pty:bot', off: true);
      final cmd = t.sent.last;
      expect(cmd, {'cmd': 'risk_term', 'id': 'd1', 'term': 'term:pty:bot', 'off': true, 'req': anything});
      t.emit({'event': 'term_risk', 'id': 'd1', 'term': 'term:pty:bot', 'risk': false, 'req': cmd['req']});
      await Future<void>.delayed(Duration.zero);
      t.emit({'event': 'terms', 'id': 'd1', 'terms': [], 'req': t.sent.last['req']});
      expect(await f, isFalse);
    });

    test('a refusal is thrown with its words', () async {
      final f = hub.riskTerm('d1', 'term:pty:bot');
      t.emit({'event': 'error', 'req': t.sent.last['req'], 'error': 'unknown op'});
      await expectLater(f, throwsA(isA<HubException>().having((e) => e.message, 'message', 'unknown op')));
    });
  });

  group('the mark', () {
    testWidgets('only the marked terminal\'s card has 外部风险, said after its title, its frame in the warning colour', (tester) async {
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 260, child: LocalTerms(rows: [_row('bot', risk: true), _row('work')], onNew: () {}, onFront: null)),
      )));
      expect(find.byKey(RiskMark.cardKey), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('local-term-term:pty:bot')), matching: find.byKey(RiskMark.cardKey)),
          findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('local-term-term:pty:work')), matching: find.byKey(RiskMark.cardKey)),
          findsNothing);
      expect(find.text(RiskMark.word), findsOneWidget);
      expect(find.bySemanticsLabel(RegExp('^bot.*外部风险')), findsOneWidget);
      expect(find.bySemanticsLabel(RegExp('work.*外部风险')), findsNothing);
      final frame = tester.widget<Container>(find.byKey(const Key('local-term-term:pty:bot')));
      final border = (frame.decoration! as BoxDecoration).border! as Border;
      final t = tokensFor(RappTheme.matrix);
      expect(border.top.color, riskColors(t).fill);
      expect(border.top.width, greaterThanOrEqualTo(riskFrameWidth));
      expect(tester.takeException(), isNull);
    });

    testWidgets('the Host\'s card in its round says 在处理外部的话 in the same colours', (tester) async {
      final row = _row('host', round: true, host: true);
      await tester.pumpWidget(wrap(Builder(
        builder: (context) => SizedBox(
          width: 320,
          child: termRowCard(context, row,
              frameKey: const Key('host-card-d1'), host: const HostLook(deviceId: 'd1', name: '森·太一')),
        ),
      )));
      expect(find.byKey(RiskMark.roundKey), findsOneWidget);
      expect(find.text(RiskMark.roundWord), findsOneWidget);
      expect(find.byKey(RiskMark.cardKey), findsNothing);
      final mark = tester.widget<Container>(find.byKey(RiskMark.roundKey));
      expect((mark.decoration! as BoxDecoration).color, riskColors(tokensFor(RappTheme.matrix)).fill);
      expect(find.bySemanticsLabel(RegExp('^Host.*在处理外部的话')), findsOneWidget);
      expect(tester.takeException(), isNull);
    });

    testWidgets('the Host card not in its round has no mark', (tester) async {
      await tester.pumpWidget(wrap(Builder(
        builder: (context) => SizedBox(
          width: 320,
          child: termRowCard(context, _row('host', host: true), host: const HostLook(deviceId: 'd1', name: 'Host')),
        ),
      )));
      expect(find.byKey(RiskMark.roundKey), findsNothing);
      expect(find.byKey(RiskMark.cardKey), findsNothing);
    });

    for (final theme in RappTheme.values) {
      testWidgets('the mark, the bar and a phone card fit and read in ${themeLabel(theme)}', (tester) async {
        final t = tokensFor(theme);
        final c = riskColors(t);
        // The words stand out from the block, and the block from the page.
        double lum(Color x) => x.computeLuminance();
        double contrast(Color a, Color b) {
          final (hi, lo) = lum(a) > lum(b) ? (lum(a), lum(b)) : (lum(b), lum(a));
          return (hi + .05) / (lo + .05);
        }

        expect(contrast(c.fill, c.ink), greaterThan(3), reason: 'words on the block');
        expect(contrast(c.fill, t.bg), greaterThan(2.5), reason: 'block on the page');
        final lines = cardLines(title: '企业微信 bot（群里的人都能跟它说话）', kind: CardKind.cli, program: 'node', status: const CardPart('空闲'));
        await tester.pumpWidget(MaterialApp(
          theme: themeDataFor(theme),
          home: Scaffold(
            body: Align(
              alignment: Alignment.topLeft,
              child: SizedBox(
                width: 220,
                child: Column(children: [
                  for (final selected in [false, true])
                    SessionCard(
                      frameKey: Key('card-$selected'),
                      lamp: Lamp.idle,
                      title: lines.title,
                      second: CardSecondLine(lines),
                      spoken: lines.spoken,
                      selected: selected,
                      keep: true,
                      risk: RiskKind.card,
                    ),
                  const RiskBar(),
                  const RiskBar(kind: RiskKind.round),
                  PhoneCard(
                    item: const HomeItem(
                      kind: HomeKind.done,
                      id: 'term\nd1\nterm:pty:bot',
                      lamp: Lamp.idle,
                      what: '做完了',
                      program: 'node',
                      device: 'mac',
                      line: '回了群里一句',
                      since: 1,
                      button: HomeButton.gotIt,
                      sessionKey: 'd1/term:pty:bot',
                    ),
                    onOpen: null,
                    onButton: null,
                    risk: RiskKind.card,
                  ),
                ]),
              ),
            ),
          ),
        ));
        expect(find.byKey(RiskMark.cardKey), findsNWidgets(4));
        expect(find.byKey(RiskMark.roundKey), findsOneWidget);
        expect(find.byKey(const Key('risk-bar')), findsNWidgets(2));
        expect(tester.takeException(), isNull);
      });
    }

    testWidgets('a phone row of a marked terminal has the mark, and says it after its words', (tester) async {
      const item = HomeItem(
        kind: HomeKind.waiting,
        id: 'term\nd1\nterm:pty:bot',
        lamp: Lamp.waiting,
        what: '在问你',
        program: 'node',
        device: 'mac',
        line: '要不要回群里',
        since: 1,
        button: HomeButton.goLook,
        sessionKey: 'd1/term:pty:bot',
      );
      await tester.pumpWidget(wrap(SizedBox(width: 390, child: PhoneRow(item: item, onTap: () {}, risk: RiskKind.card))));
      expect(find.byKey(RiskMark.cardKey), findsOneWidget);
      expect(find.bySemanticsLabel(RegExp('^在问你.*外部风险')), findsOneWidget);
      expect(tester.takeException(), isNull);
    });
  });

  group('the menu', () {
    late FakeTransport t;
    late MainState s;
    late Directory tmp;
    late WidgetTester tt;
    final epoch = DateTime(2026, 12, 17, 9);

    /// m1's terminals and which are marked; [old]: m1's rApp does not know risk_term.
    var rows = <String>[];
    var marked = <String>{};
    var old = false;

    Future<void> flush() => Future<void>.delayed(Duration.zero);

    setUp(() {
      tmp = Directory.systemTemp.createTempSync('risk_mark_test');
      rows = ['term:pty:bot', 'term:pty:work'];
      marked = {};
      old = false;
    });
    tearDown(() {
      s.dispose();
      tmp.deleteSync(recursive: true);
    });

    Future<void> settle(WidgetTester tester) async {
      await tester.runAsync(() async {
        for (var i = 0; i < 10; i++) {
          await flush();
        }
      });
      await tester.pump();
    }

    Future<void> pumps(WidgetTester tester) async {
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
    }

    Map<String, dynamic> termsEvent(Object? req) => {
          'event': 'terms',
          'req': req,
          'id': 'm1',
          'terms': [
            for (final id in rows)
              {
                'id': id,
                'name': id.substring('term:pty:'.length),
                'command': 'zsh',
                'panes': 1,
                'attached': 0,
                'activity': 1,
                'shell': true,
                if (marked.contains(id)) 'risk': true,
              },
          ],
          'hosts': [
            {
              'host': null,
              'launchers': ['Terminal'],
            },
          ],
        };

    Future<void> boot(WidgetTester tester) async {
      tt = tester;
      tester.view.physicalSize = const Size(1194, 1400);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      t = FakeTransport();
      t.onSend = (m) {
        switch (m['cmd']) {
          case 'hosts':
            t.emit({
              'event': 'hosts',
              'req': m['req'],
              'hosts': [
                {'id': 'm1', 'name': 'mini'},
              ],
            });
          case 'apps':
            t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
          case 'terms':
            t.emit(termsEvent(m['req']));
          case 'risk_term':
            if (old) {
              t.emit({'event': 'error', 'req': m['req'], 'error': 'unknown op'});
            } else {
              if (m['off'] == true) {
                marked.remove(m['term']);
              } else {
                marked.add(m['term'] as String);
              }
              t.emit({'event': 'term_risk', 'req': m['req'], 'id': m['id'], 'term': m['term'], 'risk': m['off'] != true});
            }
        }
      };
      s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => epoch);
      await tester.runAsync(() async {
        for (var i = 0; i < 8; i++) {
          await flush();
        }
        await s.hub!.terms('m1');
      });
      await settle(tester);
      s.toggleOverview();
      await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 1400, child: Overview(state: s))));
      await tester.pump();
    }

    List<Map<String, dynamic>> riskCmds() => [for (final m in t.sent) if (m['cmd'] == 'risk_term') m];

    Future<void> openMenu(String term) async {
      await tt.tap(find.byKey(Key('block-m1/$term')), buttons: kSecondaryButton);
      await pumps(tt);
    }

    Future<void> pickRisk(String term, String label) async {
      await openMenu(term);
      expect(find.descendant(of: find.byKey(riskMenuKey), matching: find.text(label)), findsOneWidget);
      await tt.tap(find.byKey(riskMenuKey));
      await settle(tt);
      await pumps(tt);
    }

    testWidgets('on at once: 「标为外部风险」 sends risk_term and the card takes the mark', (tester) async {
      await boot(tester);
      expect(find.byKey(const Key('block-m1/term:pty:bot')), findsOneWidget);
      expect(find.byKey(RiskMark.cardKey), findsNothing);
      await pickRisk('term:pty:bot', '标为外部风险');
      expect(find.byKey(const Key('quit-dialog')), findsNothing, reason: 'marking asks nothing');
      expect(riskCmds(), [
        {'cmd': 'risk_term', 'id': 'm1', 'term': 'term:pty:bot', 'off': false, 'req': anything},
      ]);
      await settle(tester);
      await pumps(tester);
      expect(find.descendant(of: find.byKey(const Key('block-m1/term:pty:bot')), matching: find.byKey(RiskMark.cardKey)),
          findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('block-m1/term:pty:work')), matching: find.byKey(RiskMark.cardKey)),
          findsNothing);
      expect(s.hint, '已标为外部风险');
    });

    testWidgets('off asks first: 保留 sends nothing; 取消外部风险 takes it off', (tester) async {
      marked = {'term:pty:bot'};
      await boot(tester);
      expect(find.descendant(of: find.byKey(const Key('block-m1/term:pty:bot')), matching: find.byKey(RiskMark.cardKey)),
          findsOneWidget);
      await pickRisk('term:pty:bot', '取消外部风险');
      expect(find.byKey(const Key('quit-dialog')), findsOneWidget);
      expect(find.text(riskOffQuestion), findsOneWidget);
      await tester.tap(find.byKey(const Key('quit-cancel')));
      await settle(tester);
      await pumps(tester);
      expect(riskCmds(), isEmpty, reason: '保留: nothing sent');
      expect(marked, {'term:pty:bot'});

      await pickRisk('term:pty:bot', '取消外部风险');
      await tester.tap(find.byKey(const Key('quit-ok')));
      await settle(tester);
      await pumps(tester);
      expect(riskCmds(), [
        {'cmd': 'risk_term', 'id': 'm1', 'term': 'term:pty:bot', 'off': true, 'req': anything},
      ]);
      await settle(tester);
      await pumps(tester);
      expect(find.byKey(RiskMark.cardKey), findsNothing);
      expect(s.hint, '已取消外部风险');
    });

    testWidgets('an old device: it says to upgrade first, and the card stays as it was', (tester) async {
      old = true;
      await boot(tester);
      await pickRisk('term:pty:bot', '标为外部风险');
      expect(riskCmds(), hasLength(1));
      expect(s.hint, contains('版本太旧，先升级'));
      expect(find.byKey(RiskMark.cardKey), findsNothing);
    });

    testWidgets('the Host card offers only 取消外部风险, and only while its terminal is marked', (tester) async {
      await boot(tester);
      final detail = CardDetail(lines: cardLines(title: 'Host', kind: null));
      final bare = hostCardMenu(s, 'm1', detail: detail, risk: riskAction(s, 'm1', _row('host', host: true), offOnly: true));
      expect([for (final a in cardMenuGroups(bare).own) a.key], isNot(contains(riskMenuKey)));
      final menu = hostCardMenu(s, 'm1',
          detail: detail, risk: riskAction(s, 'm1', _row('host', host: true, risk: true), offOnly: true));
      final row = cardMenuGroups(menu).own.singleWhere((a) => a.key == riskMenuKey);
      expect(row.label, '取消外部风险');
    });
  });
}
