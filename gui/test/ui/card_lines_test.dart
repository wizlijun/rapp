import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/lamp.dart';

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
}
