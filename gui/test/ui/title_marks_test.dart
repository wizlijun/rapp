// sf-marks: a card's marks stand together at the right end of its title's line, from the right: model, 接管, 常驻, 外部风险;
// the title takes the rest and is cut first.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/local_terms.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/risk_mark.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/title_marks.dart';

import 'helpers.dart';

final _risk = find.byKey(RiskMark.cardKey);
final _keep = find.byKey(const Key('keep-mark'));
final _adopt = find.byKey(const Key('adopt-mark'));
final _model = find.byKey(const Key('model-mark'));
const _long = '一直开着看日志的终端，名字长得一行放不下，要先截掉标题，标记一个也不能少';

/// The room from [mark] to the card's frame, whose own width is not part of it (a marked card's is 2, the others' 1).
double _room(WidgetTester tester, Finder mark) {
  final f = find.byKey(const Key('f'));
  final border = (tester.widget<Container>(f).decoration! as BoxDecoration).border! as Border;
  return tester.getRect(f).right - border.right.width - tester.getRect(mark).right;
}

void main() {
  setUpAll(() => ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync()));
  final opus = AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high');

  Widget card({
    String title = '看日志',
    bool keep = false,
    bool adopted = false,
    RiskKind? risk,
    bool model = false,
    bool wraps = false,
    double width = 420,
  }) =>
      wrap(SizedBox(
        width: width,
        // As in a list: the card is as tall as it needs.
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          SessionCard(
            frameKey: const Key('f'),
            lamp: Lamp.idle,
            title: title,
            titleWrap: wraps,
            second: const Text('claude · 空闲'),
            spoken: '$title，空闲',
            menu: CardMenu(detail: CardDetail(lines: cardLines(title: 'x', kind: CardKind.cli))),
            keep: keep,
            adopted: adopted,
            risk: risk,
            model: model ? modelMarkOf(opus) : null,
          ),
        ]),
      ));

  for (final wraps in [false, true]) {
    final kind = wraps ? 'a card whose title wraps' : 'a card';
    testWidgets('$kind with all four: 外部风险, 常驻, 接管, model, the last where it is alone', (tester) async {
      await tester.pumpWidget(card(model: true, wraps: wraps));
      final alone = tester.getSize(_model);
      expect(_room(tester, _model), 8);
      await tester.pumpWidget(card(keep: true, adopted: true, risk: RiskKind.card, model: true, wraps: wraps));
      final title = tester.getRect(find.text('看日志'));
      final [risk, keep, adopt, model] = [for (final f in [_risk, _keep, _adopt, _model]) tester.getRect(f)];
      expect(title.right, lessThan(risk.left));
      expect(keep.left - risk.right, titleMarkGap);
      expect(adopt.left - keep.right, titleMarkGap);
      expect(model.left - adopt.right, modelMarkTitleGap);
      expect(model.size, alone);
      expect(_room(tester, _model), 8);
      for (final r in [risk, keep, adopt, model]) {
        expect(r.center.dy, closeTo(title.center.dy, 1.5));
      }
      expect(tester.takeException(), isNull);
    });

    testWidgets('$kind with one mark and no model: at the right end, not beside the title', (tester) async {
      for (final (f, w) in [
        (_keep, card(keep: true, wraps: wraps)),
        (_adopt, card(adopted: true, wraps: wraps)),
        (_risk, card(risk: RiskKind.card, wraps: wraps)),
      ]) {
        await tester.pumpWidget(w);
        expect(_room(tester, f), 8);
        expect(tester.getRect(f).left - tester.getRect(find.text('看日志')).left, greaterThan(200));
      }
    });
  }

  testWidgets('a long title is cut, the marks are whole', (tester) async {
    await tester.pumpWidget(card(keep: true, adopted: true, risk: RiskKind.card, model: true));
    final whole = [for (final f in [_risk, _keep, _adopt, _model]) tester.getRect(f)];
    await tester.pumpWidget(card(title: _long, keep: true, adopted: true, risk: RiskKind.card, model: true));
    expect([for (final f in [_risk, _keep, _adopt, _model]) tester.getRect(f)], whole);
    expect(tester.widget<Text>(find.text(_long)).overflow, TextOverflow.ellipsis);
    expect(whole.first.left - tester.getRect(find.text(_long)).right, greaterThanOrEqualTo(modelMarkTitleGap));
  });

  testWidgets('a title that wraps: the marks stay on its first line', (tester) async {
    await tester.pumpWidget(card(title: _long, keep: true, model: true, wraps: true));
    final title = tester.getRect(find.text(_long));
    expect(title.height, greaterThan(40), reason: 'it wrapped');
    for (final f in [_keep, _model]) {
      expect(tester.getRect(f).center.dy, lessThan(title.top + 14));
    }
  });

  for (final wraps in [false, true]) {
    testWidgets('marks wider than the card shrink together${wraps ? ', a wrapping title on one line' : ''}: in order, inside it',
        (tester) async {
      await tester.pumpWidget(
          card(title: _long, keep: true, adopted: true, risk: RiskKind.card, model: true, wraps: wraps, width: 220));
      expect(tester.takeException(), isNull);
      final all = [for (final f in [_risk, _keep, _adopt, _model]) tester.getRect(f)];
      expect(all.first.left, greaterThan(tester.getRect(find.byKey(const Key('f'))).left));
      for (var i = 1; i < all.length; i++) {
        expect(all[i].left, greaterThan(all[i - 1].right));
      }
      expect(_room(tester, _model), closeTo(8, .01));
      expect(tester.getRect(find.byKey(const Key('f'))).height, lessThan(80));
    });
  }

  testWidgets('a screen reader hears them in the order they stand, after the title', (tester) async {
    await tester.pumpWidget(card(keep: true, adopted: true, risk: RiskKind.card, model: true));
    expect(find.bySemanticsLabel(RegExp('^看日志，空闲，外部风险，常驻，接管，${RegExp.escape(modelMarkOf(opus)!.spoken)}')), findsOneWidget);
  });

  testWidgets('a 本机 row takes them from its terminal', (tester) async {
    final row = TermRow('term:pty:a', 'a', 'claude', null, 1, 0, 1, false, false,
        fg: 'claude', ai: opus, keep: true, adopted: true, risk: true);
    await tester.pumpWidget(wrap(SizedBox(width: 420, child: Builder(builder: (c) => termRowCard(c, row)))));
    final lefts = [for (final f in [_risk, _keep, _adopt, _model]) tester.getRect(f).left];
    expect(lefts, [...lefts]..sort());
  });

  group('phone', () {
    HomeItem item(String term) => HomeItem(
          kind: HomeKind.done,
          id: 'term\nA\nw',
          lamp: Lamp.idle,
          what: '做完了',
          program: 'claude',
          term: term,
          device: 'mini',
          line: '周报写好了',
          since: 1,
          button: HomeButton.gotIt,
          sessionKey: 'A/w',
        );
    for (final (name, build) in <(String, Widget Function(HomeItem, ModelMarkInfo?, RiskKind?))>[
      ('card', (i, m, r) => PhoneCard(item: i, onOpen: () {}, onButton: () {}, model: m, risk: r)),
      ('row', (i, m, r) => PhoneRow(item: i, onTap: () {}, model: m, risk: r)),
    ]) {
      testWidgets('a $name: 外部风险 then the model at the right end, whole beside a long title', (tester) async {
        Widget at(String term, {bool model = true, RiskKind? risk}) =>
            wrap(SizedBox(width: 360, child: build(item(term), model ? modelMarkOf(opus) : null, risk)));
        await tester.pumpWidget(at('w'));
        final alone = tester.getRect(_model);
        for (final term in ['w', _long]) {
          await tester.pumpWidget(at(term, risk: RiskKind.card));
          final risk = tester.getRect(_risk), model = tester.getRect(_model);
          expect(find.textContaining('做完了 · claude'), findsOneWidget);
          expect(tester.getRect(find.textContaining('做完了 · claude')).right, lessThan(risk.left));
          expect(model.left - risk.right, modelMarkTitleGap);
          expect((model.left, model.right), (alone.left, alone.right));
          // On the title's first line, also where it wraps.
          final title = tester.getRect(find.textContaining('做完了 · claude'));
          if (term == _long) expect(title.height, greaterThan(40), reason: 'it wrapped');
          for (final r in [risk, model]) {
            expect(r.center.dy, lessThan(title.top + 14));
          }
          expect(tester.takeException(), isNull);
        }
        await tester.pumpWidget(at('w', model: false, risk: RiskKind.card));
        expect(tester.getRect(_risk).right, alone.right);
      });
    }
  });
}
