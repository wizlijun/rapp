// SF-261213-28: a terminal opened to stay (`rapp term open --keep`) carries 「常驻」 on its card; the others do not.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/keep_mark.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/local_terms.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart';

import 'helpers.dart';

TermRow _row(String key, {bool keep = false}) =>
    TermRow('term:pty:$key', key, 'zsh', null, 1, 0, 1, false, false, keep: keep);

void main() {
  test('a row says it stays only when the device says so', () {
    final list = termListFromJson({
      'id': 'd1',
      'terms': [
        {'id': 'term:pty:a', 'name': 'a', 'keep': true},
        {'id': 'term:pty:b', 'name': 'b'},
        {'id': 'term:pty:c', 'name': 'c', 'keep': 'yes'},
      ],
    }, 'd1');
    expect([for (final r in list.terms) r.keep], [true, false, false]);
  });

  testWidgets('the kept terminal\'s card has 常驻, the other none', (tester) async {
    await tester.pumpWidget(wrap(Align(
      alignment: Alignment.topLeft,
      child: SizedBox(width: 260, child: LocalTerms(rows: [_row('stay', keep: true), _row('work')], onNew: () {}, onFront: null)),
    )));
    expect(find.byKey(const Key('keep-mark')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('local-term-term:pty:stay')), matching: find.byKey(const Key('keep-mark'))),
        findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('local-term-term:pty:work')), matching: find.byKey(const Key('keep-mark'))),
        findsNothing);
    expect(find.text(KeepMark.word), findsOneWidget);
    expect(find.bySemanticsLabel(RegExp('stay.*常驻')), findsOneWidget);
    expect(find.bySemanticsLabel(RegExp('work.*常驻')), findsNothing);
    expect(tester.takeException(), isNull);
  });

  for (final theme in RappTheme.values) {
    testWidgets('常驻 beside a model mark fits a narrow card in ${themeLabel(theme)}, picked or not', (tester) async {
      final lines = cardLines(title: '一直开着看日志的终端', kind: CardKind.cli, program: 'claude', status: const CardPart('空闲'), where: 'rapp');
      Widget card(bool selected) => SessionCard(
            frameKey: Key('card-$selected'),
            lamp: Lamp.idle,
            title: lines.title,
            second: CardSecondLine(lines),
            spoken: lines.spoken,
            selected: selected,
            keep: true,
            model: modelMarkOf(const AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high')),
          );
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(theme),
        home: Scaffold(
          body: Align(
            alignment: Alignment.topLeft,
            child: SizedBox(width: 220, child: Column(children: [card(false), card(true)])),
          ),
        ),
      ));
      expect(find.byKey(const Key('keep-mark')), findsNWidgets(2));
      expect(find.byType(ModelMark), findsNWidgets(2));
      expect(tester.takeException(), isNull);
    });
  }
}
