// sf-marks: a card's marks stand together at the right end of its title's line, from the right: model, 接管, 常驻, 外部风险;
// the title takes the rest and is cut first.
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/keep_mark.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/local_terms.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/risk_mark.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/title_marks.dart';
import 'package:rapp/ui/tokens.dart';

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

/// [child] in the app's own languages where [lang] is given, else as [wrap] has it (Chinese). A new key a look: no theme
/// or language is still on its way from the last one.
Widget _app(AppLanguage? lang, RappTheme theme, Widget child) => lang == null
    ? wrap(child, theme: theme)
    : MaterialApp(
        key: ValueKey((lang, theme)),
        locale: lang.locale,
        supportedLocales: [for (final l in AppLanguage.values) l.locale],
        localizationsDelegates: l10nDelegates,
        theme: themeDataFor(theme),
        home: Scaffold(body: Center(child: child)),
      );

/// Whether [mark] is drawn at its own size: not shrunk with the row.
void _unscaled(WidgetTester tester, Finder mark) =>
    expect(tester.getRect(mark).width, closeTo(tester.getSize(mark).width, .01));

void main() {
  setUpAll(() async {
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    // The app's own font: the test font's Latin letters are as wide as a 汉字, a model's name nearly twice what it is.
    final font = File('assets/fonts/JetBrainsMonoNL-Regular.ttf').readAsBytes().then(ByteData.sublistView);
    await (FontLoader('JetBrains Mono')..addFont(font)).load();
  });
  final opus = AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high');

  Widget card({
    String title = '看日志',
    bool keep = false,
    bool adopted = false,
    RiskKind? risk,
    bool model = false,
    bool wraps = false,
    double width = 420,
    AppLanguage? lang,
    RappTheme theme = RappTheme.matrix,
  }) =>
      _app(lang, theme, SizedBox(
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
          card(title: _long, keep: true, adopted: true, risk: RiskKind.card, model: true, wraps: wraps, width: 140));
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

  group('compact', () {
    const em = 15.0;
    tearDown(() => currentLanguageForTest = null);
    final words = {
      AppLanguage.zh: ('外部风险', '常驻', '接管'),
      AppLanguage.en: ('External risk', 'Kept open', 'Taken over'),
      AppLanguage.ja: ('外部リスク', '常駐', '引き継ぎ'),
    };

    for (final MapEntry(key: lang, value: (risk, keep, adopt)) in words.entries) {
      for (final wraps in [false, true]) {
        final kind = '${lang.name}${wraps ? ', a title that wraps' : ''}';
        testWidgets('220 wide, 常驻 + 接管 + the model: the title keeps 4 characters ($kind)', (tester) async {
          currentLanguageForTest = lang;
          await tester.pumpWidget(card(title: _long, keep: true, adopted: true, model: true, wraps: wraps, width: 220, lang: lang));
          expect(tester.takeException(), isNull);
          expect(tester.getRect(find.text(_long)).width, greaterThanOrEqualTo(4 * em));
          expect(find.descendant(of: _keep, matching: find.byIcon(KeepMark.icon)), findsOneWidget);
          expect(find.descendant(of: _adopt, matching: find.byIcon(AdoptMark.icon)), findsOneWidget);
          expect(find.text(keep), findsNothing);
          expect(find.text(adopt), findsNothing);
          for (final f in [_keep, _adopt, _model]) {
            _unscaled(tester, f);
          }
        });

        testWidgets('256 wide, all four: not shrunk, the model as it is alone ($kind)', (tester) async {
          currentLanguageForTest = lang;
          await tester.pumpWidget(card(model: true, wraps: wraps, width: 256, lang: lang));
          final alone = tester.getRect(_model).size;
          await tester.pumpWidget(
              card(title: _long, keep: true, adopted: true, risk: RiskKind.card, model: true, wraps: wraps, width: 256, lang: lang));
          expect(tester.takeException(), isNull);
          expect(tester.getRect(find.text(_long)).width, greaterThanOrEqualTo(4 * em));
          expect(find.descendant(of: _risk, matching: find.byIcon(RiskMark.icon)), findsOneWidget);
          expect(find.text(risk), findsNothing);
          for (final f in [_risk, _keep, _adopt, _model]) {
            _unscaled(tester, f);
          }
          expect(tester.getRect(_model).size, alone);
          expect(_room(tester, _model), 8);
        });
      }

      testWidgets('a screen reader and the pointer still get the whole words (${lang.name})', (tester) async {
        currentLanguageForTest = lang;
        await tester.pumpWidget(card(keep: true, adopted: true, risk: RiskKind.card, model: true, width: 256, lang: lang));
        expect(find.text(keep), findsNothing, reason: 'compact');
        expect(find.bySemanticsLabel(RegExp('^看日志，空闲，$risk，$keep，$adopt，')), findsOneWidget);
        final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
        await mouse.addPointer(location: Offset.zero);
        addTearDown(mouse.removePointer);
        for (final (mark, word) in [(_risk, risk), (_keep, keep), (_adopt, adopt)]) {
          await mouse.moveTo(tester.getCenter(mark));
          await tester.pumpAndSettle(const Duration(seconds: 1));
          expect(find.text(word), findsOneWidget, reason: 'the hint');
          await mouse.moveTo(Offset.zero);
          await tester.pumpAndSettle(const Duration(seconds: 1));
          expect(find.text(word), findsNothing);
        }
        // Where the card has no label of its own, the marks say theirs.
        await tester.pumpWidget(_app(
            lang,
            RappTheme.matrix,
            const SizedBox(
                width: 150, child: TitleWithMarks(title: Text('x'), risk: RiskKind.card, keep: true, adopted: true))));
        for (final word in [risk, keep, adopt]) {
          expect(find.text(word), findsNothing);
          expect(find.bySemanticsLabel(word), findsOneWidget);
        }
      });
    }

    for (final theme in RappTheme.values) {
      testWidgets('they turn to signs right where the title would have less than 4 characters: ${themeLabel(theme)}', (tester) async {
        await tester.binding.setSurfaceSize(const Size(1600, 600));
        addTearDown(() => tester.binding.setSurfaceSize(null));
        for (final lang in AppLanguage.values) {
          currentLanguageForTest = lang;
          // The words where the title has 4 characters or more, by what is drawn; the signs at one pixel less.
          Future<void> at(double width) => tester.pumpWidget(_app(
              lang,
              theme,
              SizedBox(
                width: width,
                child: TitleWithMarks(
                    title: const Text(_long, maxLines: 1), risk: RiskKind.card, keep: true, adopted: true, model: modelMarkOf(opus)),
              )));
          await at(1500);
          expect(find.byIcon(KeepMark.icon), findsNothing);
          final size = DefaultTextStyle.of(tester.element(find.text(_long))).style.fontSize!;
          final edge = 1500 - (tester.getRect(find.text(_long)).width - 4 * size);
          await at(edge + .5);
          expect(find.byIcon(KeepMark.icon), findsNothing, reason: '$lang');
          expect(tester.getRect(find.text(_long)).width, closeTo(4 * size + .5, .01));
          await at(edge - .5);
          expect(find.byIcon(KeepMark.icon), findsOneWidget, reason: '$lang');
          expect(tester.takeException(), isNull);
        }
      });
    }

    testWidgets('the same frame, colour and height as with the word', (tester) async {
      Future<(BoxDecoration, double)> look(Widget mark) async {
        await tester.pumpWidget(wrap(mark));
        final box = tester.widget<Container>(find.byWidgetPredicate((w) => w is Container && w.decoration is BoxDecoration).first);
        return (box.decoration! as BoxDecoration, tester.getSize(find.byWidget(box)).height);
      }

      for (final build in <Widget Function(bool)>[
        (c) => KeepMark(compact: c),
        (c) => AdoptMark(compact: c),
        (c) => RiskMark(compact: c),
      ]) {
        final word = await look(build(false)), sign = await look(build(true));
        expect(sign.$1, word.$1);
        expect(sign.$2, closeTo(word.$2, 1));
      }
    });

    testWidgets('the model alone never changes', (tester) async {
      await tester.pumpWidget(card(title: _long, model: true));
      final size = tester.getRect(_model).size;
      await tester.pumpWidget(card(title: _long, model: true, width: 150));
      expect(tester.getRect(_model).size, size);
    });
  });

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
