import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart' show CardMenu, CardMoreGlyph;
import 'package:rapp/ui/controls.dart' show RappButton;
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/session_block.dart' show SessionCard, sessionBlockHeight, sessionBlockNoteHeight;
import 'package:rapp/ui/system_font.dart' show fallbackTextSize;
import 'package:rapp/ui/tokens.dart';

import 'helpers.dart';

TermPs _ps(String state, {String? kind, String? msg, int? progress}) =>
    TermPs(state, kind: kind, msg: msg, progress: progress, seq: 1);

void main() {
  group('cardLines', () {
    test('the order is fixed: program, status, terminal, the rest', () {
      final l = cardLines(
        title: '修复解析器的空行问题',
        kind: CardKind.cli,
        program: 'claude',
        status: const CardPart('在干活 42%'),
        where: 'rapp-3',
        others: ['MacBook', '在 iPad 上开着'],
      );
      expect(l.second, 'claude · 在干活 42% · rapp-3 · MacBook · 在 iPad 上开着');
    });

    test('a part the title already says is left out', () {
      // No label, no program title: the terminal's default name is its program.
      final cli = cardLines(title: 'claude', kind: CardKind.cli, program: 'claude', status: const CardPart('空闲'), where: 'claude');
      expect(cli.second, '空闲');
      // An app with no window title: its name is the title.
      final gui = cardLines(title: 'Safari', kind: CardKind.gui, program: 'Safari', status: const CardPart('活动'));
      expect(gui.second, '活动');
      // The terminal named as its program: said once.
      final same = cardLines(title: 'x', kind: CardKind.cli, program: 'zsh', where: 'zsh');
      expect(same.second, 'zsh');
    });

    test('empty parts and an empty message drop out', () {
      final l = cardLines(title: 't', kind: null, program: '', where: null, others: ['', 'mini'], message: '  ');
      expect(l.second, 'mini');
      expect(l.message, isNull);
    });

    test('the screen reader hears the title, the kind, the parts and the message', () {
      final l = cardLines(
        title: '改发版脚本',
        kind: CardKind.cli,
        program: 'codex',
        status: programPart(_ps('blocked', kind: 'permission', msg: '要执行 rm -rf build')),
        where: 'term-2',
        message: programMessage(_ps('blocked', kind: 'permission', msg: '要执行 rm -rf build')),
      );
      expect(l.spoken, '改发版脚本，命令行，codex，等确认，term-2，要执行 rm -rf build');
      expect(cardLines(title: 'a', kind: CardKind.gui).spoken, 'a，图形界面');
    });
  });

  test('firstTitle takes the first that is not blank', () {
    expect(firstTitle([null, '  ', 'GitHub - rapp'], 'Safari'), 'GitHub - rapp');
    expect(firstTitle(['我的标注', 'GitHub'], 'Safari'), '我的标注');
    expect(firstTitle([null, ''], 'Safari'), 'Safari');
  });

  test('programPart is short and coloured: what waits in the accent, an error red; never the message', () {
    expect(programPart(_ps('working', progress: 42)), const CardPart('在干活 42%'));
    expect(programPart(_ps('working')), const CardPart('在干活'));
    expect(programPart(_ps('blocked', kind: 'permission', msg: 'x')), const CardPart('等确认', CardTone.attention));
    expect(programPart(_ps('blocked', kind: 'question')), const CardPart('在提问', CardTone.attention));
    expect(programPart(_ps('blocked', kind: 'auth')), const CardPart('要登录', CardTone.attention));
    expect(programPart(_ps('blocked')), const CardPart('在等你', CardTone.attention));
    expect(programPart(_ps('error', msg: 'API Error')), const CardPart('出错', CardTone.fault));
    expect(programPart(_ps('done', msg: '做完了')), const CardPart('完成'));
    expect(programPart(_ps('idle')), const CardPart('空闲'));
    expect(programMessage(_ps('done', msg: ' 做完了 ')), '做完了');
    expect(programMessage(_ps('done')), isNull);
  });

  test('lampPart: the lamp word, 等你 in the accent', () {
    expect(lampPart(Lamp.active), const CardPart('活动'));
    expect(lampPart(Lamp.waiting), const CardPart('等你', CardTone.attention));
  });

  test('a program title loses the spinner in front of it', () {
    expect(stripTitleSpinner('✳ 修复解析器'), '修复解析器');
    expect(stripTitleSpinner('⠂ Fix tests'), 'Fix tests');
    expect(stripTitleSpinner('✶✻ build'), 'build');
    expect(stripTitleSpinner('~/git/rapp'), '~/git/rapp');
    expect(stripTitleSpinner('rapp · 2'), 'rapp · 2');
    expect(stripTitleSpinner('✳'), '');
    final r = TermRow('term:pty:a', 'a', 'claude', null, 1, 0, 1, false, false, title: '✳ ');
    expect(r.shown, 'a', reason: 'a title that is only a spinner falls back to the name');
  });

  testWidgets('the second line: the glyph, then the parts; the message in a tooltip; the tail last', (tester) async {
    final l = cardLines(
      title: 't',
      kind: CardKind.cli,
      program: 'claude',
      status: const CardPart('等确认', CardTone.attention),
      message: '要执行 rm',
    );
    await tester.pumpWidget(wrap(SizedBox(
      width: 400,
      child: CardSecondLine(l, tail: const [TextSpan(text: '1.0 KB/s')]),
    )));
    expect(find.byKey(const Key('card-kind-cli')), findsOneWidget);
    // CLI is the bare `>_` prompt, not a framed icon; the screen reader hears the kind word, not the glyph.
    expect(find.descendant(of: find.byKey(const Key('card-kind-cli')), matching: find.text('>_')), findsOneWidget);
    expect(find.byType(Icon), findsNothing);
    expect(find.bySemanticsLabel('>_'), findsNothing);
    expect(find.text('claude · 等确认 · 1.0 KB/s'), findsOneWidget);
    expect(find.byTooltip('要执行 rm'), findsOneWidget);
  });

  group('the detail', () {
    test('names each part, keeps what the line drops for repeating the title', () {
      final l = cardLines(
        title: 'claude',
        kind: CardKind.cli,
        program: 'claude',
        status: const CardPart('等确认', CardTone.attention),
        extraStatus: const [CardPart('推断')],
        where: 'rapp-3',
        others: ['MacBook'],
      );
      expect(l.second, '等确认 · 推断 · rapp-3 · MacBook');
      expect(l.facts, const [
        CardFact('程序', 'claude'),
        CardFact('状态', '等确认 · 推断', CardTone.attention),
        CardFact('终端', 'rapp-3'),
        CardFact(null, 'MacBook'),
      ]);
    });

    testWidgets('shows the title whole, the rows, the message, the note', (tester) async {
      final long = '修复解析器在遇到连续空行时把下一段吞掉的问题，并补上回归测试';
      final l = cardLines(
        title: long,
        kind: CardKind.cli,
        program: 'claude',
        status: const CardPart('等确认', CardTone.attention),
        where: 'rapp-3',
        message: '要执行 rm -rf build，允许吗？',
      );
      await tester.pumpWidget(wrap(SizedBox(
        width: 380,
        child: CardDetailView(CardDetail(lines: l, facts: const [CardFact('设备', 'MacBook')], note: '周五前')),
      )));
      expect(find.text(long), findsOneWidget);
      expect(find.text('命令行'), findsOneWidget);
      for (final w in ['程序', 'claude', '状态', '等确认', '终端', 'rapp-3', '设备', 'MacBook', '备注', '周五前']) {
        expect(find.text(w), findsOneWidget, reason: w);
      }
      expect(find.descendant(of: find.byKey(const Key('card-detail-message')), matching: find.text('要执行 rm -rf build，允许吗？')),
          findsOneWidget);
      // The title wraps: it is not cut to one line.
      expect(tester.widget<Text>(find.byKey(const Key('card-detail-title'))).maxLines, isNull);
    });

    testWidgets('detail_has_only_close', (tester) async {
      await tester.pumpWidget(wrap(Builder(
        builder: (c) => TextButton(
          key: const Key('open'),
          onPressed: () => showCardDetail(c, CardDetail(lines: cardLines(title: 't', kind: CardKind.gui, program: 'Safari')), at: Offset.zero),
          child: const Text('open'),
        ),
      )));
      await tester.tap(find.byKey(const Key('open')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('card-detail')), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('card-detail')), matching: find.byType(RappButton)), findsOneWidget);
      await tester.tap(find.byKey(const Key('card-detail-close')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('card-detail')), findsNothing);
    });
  });

  group('a card with the words for who opened it', () {
    Future<Rect> show(WidgetTester tester,
        {double size = fallbackTextSize, String note = '', String? by = '由 boss 开的', bool wraps = false, bool selected = false}) async {
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix, textSize: size),
        home: Scaffold(
          body: Center(
            child: SizedBox(
              width: 220,
              child: SessionCard(
                frameKey: const Key('f'),
                lamp: Lamp.active,
                title: 'kid',
                second: const Text('claude'),
                spoken: 'kid',
                note: note,
                by: by,
                titleWrap: wraps,
                selected: selected,
              ),
            ),
          ),
        ),
      ));
      expect(tester.takeException(), isNull);
      return tester.getRect(find.byKey(const Key('f')));
    }

    for (final note in ['', '周五前']) {
      final plain = note.isEmpty ? sessionBlockHeight : sessionBlockNoteHeight;
      final what = note.isEmpty ? 'no note' : 'a note';

      testWidgets('$what, text size 20: every line is whole, inside the card', (tester) async {
        final card = await show(tester, size: 20, note: note);
        for (final line in ['kid', 'claude', if (note.isNotEmpty) note, '由 boss 开的']) {
          final r = tester.getRect(find.text(line));
          expect((r.top >= card.top, r.bottom <= card.bottom), (true, true), reason: '$line: $r in $card');
          expect(r.height, greaterThanOrEqualTo(20), reason: line);
        }
      });

      testWidgets('$what, the usual size: a line taller, the text in the middle, selected or not', (tester) async {
        for (final selected in [false, true]) {
          final card = await show(tester, note: note, selected: selected);
          expect(card.height, plain + (fallbackTextSize * 1.4).ceilToDouble());
          final over = tester.getRect(find.text('kid')).top - card.top;
          final under = card.bottom - tester.getRect(find.text('由 boss 开的')).bottom;
          expect(over, moreOrLessEquals(under, epsilon: 1));
          expect((await show(tester, note: note, by: null, selected: selected)).height, plain);
        }
      });
    }

    // card-groups spec: the cards under a group's card are a level in (204, not 220), so the words may take a second
    // line where the title does not wrap; before, one.
    testWidgets('a long device and terminal name: wraps where the title does, else at most two lines', (tester) async {
      final by = '由 ${'工作室的电脑' * 4} 的 ${'night build ' * 4}开的';
      final one = await show(tester, wraps: true);
      final card = await show(tester, by: by, wraps: true);
      final words = find.text(by);
      expect(tester.renderObject<RenderParagraph>(words).didExceedMaxLines, isFalse);
      expect(tester.getRect(words).bottom, lessThanOrEqualTo(card.bottom));
      expect(card.height, greaterThan(one.height));
      await show(tester, by: by);
      expect(tester.widget<Text>(words).maxLines, 2);
    });
  });

  testWidgets('the title has the whole width: the controls sit on the second line', (tester) async {
    final long = '一个很长很长的标题，' * 6;
    await tester.pumpWidget(wrap(SizedBox(
      width: 320,
      child: SessionCard(
        frameKey: const Key('f'),
        lamp: Lamp.notOpened,
        title: long,
        second: const Text('claude · 没有打开'),
        spoken: 't',
        dashed: true,
        trailing: const Text('打开', key: Key('verb')),
        menu: CardMenu(detail: CardDetail(lines: cardLines(title: 't', kind: CardKind.gui))),
      ),
    )));
    final title = tester.getRect(find.text(long));
    final verb = tester.getRect(find.byKey(const Key('verb')));
    final more = tester.getRect(find.byKey(const Key('more-f')));
    expect(title.right, greaterThan(more.left), reason: 'the title runs over the controls\' column');
    expect(verb.top, greaterThanOrEqualTo(title.bottom), reason: 'the verb is under the title, on the second line');
    expect(tester.getRect(find.byType(CardMoreGlyph)).top, greaterThanOrEqualTo(title.bottom), reason: 'the 「⋯」 is on the second line');
  });
}
