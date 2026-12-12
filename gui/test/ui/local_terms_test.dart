// 本机列「终端」卡片 (overview-local-terms spec §3.1–§3.2).
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/local_terms.dart';

import 'helpers.dart';

TermRow _row(String key, {int attached = 0, String? name, TermBy? by, bool hostAgent = false}) =>
    TermRow('term:pty:$key', name ?? key, 'zsh', null, 1, attached, 1, false, false, by: by, hostAgent: hostAgent);

void main() {
  Future<void> show(WidgetTester tester, List<TermRow> rows,
      {VoidCallback? onNew, void Function(String)? onFront, void Function(String)? onReset, double width = 220}) async {
    await tester.pumpWidget(wrap(Align(
      alignment: Alignment.topLeft,
      child: SizedBox(width: width, child: LocalTerms(rows: rows, onNew: onNew, onFront: onFront, onReset: onReset)),
    )));
  }

  testWidgets('a row\'s menu has 复位窗口 where this machine can do it', (tester) async {
    final reset = <String>[];
    await show(tester, [_row('a')], onNew: () {}, onReset: reset.add, width: 320);
    await tester.tap(find.byKey(const Key('more-local-term-term:pty:a')));
    await tester.pumpAndSettle();
    expect(find.text('复位窗口'), findsOneWidget);
    await tester.tap(find.byKey(const Key('menu-term-reset')));
    await tester.pumpAndSettle();
    expect(reset, ['term:pty:a']);
    await show(tester, [_row('a')], onNew: () {}, width: 320);
    await tester.tap(find.byKey(const Key('more-local-term-term:pty:a')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('menu-term-reset')), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('lists each terminal with its name and who is watching', (tester) async {
    await show(tester, [_row('a', name: 'zsh · ~/git/rapp'), _row('b', name: 'claude · rapp', attached: 2)], onNew: () {});
    expect(find.byKey(const Key('local-terms')), findsOneWidget);
    expect(find.text('终端'), findsOneWidget);
    expect(find.text('zsh · ~/git/rapp'), findsOneWidget);
    expect(find.text('claude · rapp'), findsOneWidget);
    expect(find.text('活动 · 2 个在看'), findsOneWidget);
    expect(find.textContaining('个在看'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('a Host Agent terminal left here has no Host mark (the Host card is the overview\'s slot)', (tester) async {
    await show(tester, [_row('a', name: 'taichi', hostAgent: true), _row('b', name: 'zsh')], onNew: () {});
    expect(find.text('Host'), findsNothing);
    expect(find.byKey(const Key('host-badge')), findsNothing);
    expect(find.text('taichi'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('a card of rapp shows what is asked, and its buttons answer it', (tester) async {
    final answered = <String>[];
    final row = TermRow('term:pty:a', 'sh', 'zsh', null, 1, 0, 1, false, true,
        ps: const TermPs('blocked', app: 'rapp', kind: 'permission', msg: 'host 要在 sh 里运行', seq: 4,
            ask: TermAsk('command', 'touch x', whole: true)),
        card: const TermCard('host', cwd: '/w', kinds: ['touch']));
    await tester.pumpWidget(wrap(Align(
      alignment: Alignment.topLeft,
      child: SizedBox(
          width: 320,
          child: LocalTerms(rows: [row], onNew: () {}, onFront: null, onAnswer: (r, keys) => answered.add('${r.id} ${keys.join()}'))),
    )));
    expect(find.text('touch x'), findsOneWidget);
    expect(find.text('种类：touch'), findsOneWidget);
    await tester.tap(find.byKey(const Key('rapp-allow-term:pty:a')));
    await tester.tap(find.byKey(const Key('rapp-deny-term:pty:a')));
    expect(answered, ['term:pty:a Rapp-Allow-Once', 'term:pty:a Rapp-Deny']);
    expect(tester.takeException(), isNull);
  });

  testWidgets('an empty list says why to open here', (tester) async {
    await show(tester, const [], onNew: () {});
    expect(find.text('用 rapp 开的终端，其他设备也能打开'), findsOneWidget);
    expect(find.text('新建'), findsOneWidget);
  });

  testWidgets('tapping a row fronts it; tapping 新建 opens one', (tester) async {
    final fronted = <String>[];
    var news = 0;
    await show(tester, [_row('a')], onNew: () => news++, onFront: fronted.add);
    await tester.tap(find.byKey(const Key('local-term-term:pty:a')));
    await tester.tap(find.byKey(const Key('local-terms-new')));
    await tester.pump();
    expect(fronted, ['term:pty:a']);
    expect(news, 1);
  });

  testWidgets('with no onFront the rows are not buttons', (tester) async {
    await show(tester, [_row('a')], onNew: () {});
    await tester.tap(find.byKey(const Key('local-term-term:pty:a')));
    await tester.pump();
    expect(find.descendant(of: find.byKey(const Key('local-term-term:pty:a')), matching: find.byType(InkWell)), findsNothing);
    expect(
        find.ancestor(of: find.byKey(const Key('local-term-term:pty:a')), matching: find.byType(InkWell)), findsNothing);
  });

  testWidgets('a long name wraps', (tester) async {
    final long = 'claude · ${'很长的项目名字' * 6}';
    await show(tester, [_row('a', name: long)], onNew: () {}, width: 120);
    expect(tester.takeException(), isNull);
    final t = tester.widget<Text>(find.text(long));
    expect(t.softWrap, isNot(false));
    expect(t.maxLines, isNull);
    expect(t.overflow, isNot(TextOverflow.ellipsis));
    expect(tester.getSize(find.text(long)).height, greaterThan(40));
  });

  testWidgets('新建 is disabled while it waits', (tester) async {
    await show(tester, const [], onNew: null);
    expect(tester.widget<RappButton>(find.byKey(const Key('local-terms-new'))).onPressed, isNull);
  });

  group('opened by a command', () {
    const boss = TermBy('L1', 'term:pty:boss', 'boss');
    Finder card(String key) => find.byKey(Key('local-term-term:pty:$key'));

    Future<void> showBy(WidgetTester tester, List<TermRow> rows,
        {List<TermRow> folded = const [], String? device = 'L1', bool? Function(TermBy)? parentLives}) async {
      await tester.pumpWidget(wrap(Align(
        alignment: Alignment.topLeft,
        child: SizedBox(
          width: 220,
          child: LocalTerms(
            rows: rows,
            folded: folded,
            moreOpen: true,
            onNew: () {},
            onFront: null,
            device: device,
            parentLives: parentLives,
            deviceName: (id) => 'name-$id',
          ),
        ),
      )));
    }

    testWidgets('a terminal is right under the one that opened it, 16 further in, with no words', (tester) async {
      await showBy(tester, [_row('kid', by: boss), _row('x'), _row('boss')]);
      final x = tester.getRect(card('x')), b = tester.getRect(card('boss')), k = tester.getRect(card('kid'));
      expect(b.top, greaterThan(x.bottom));
      expect(k.top, moreOrLessEquals(b.bottom + 8));
      expect((b.left, k.left, k.right), (x.left, b.left + 16, b.right));
      expect(find.textContaining(RegExp('由 .+ 开的')), findsNothing);
      expect(tester.takeException(), isNull);
    });

    testWidgets('its parent under 还有 N 个: not further in, and the words, spoken too', (tester) async {
      await showBy(tester, [_row('x'), _row('kid', by: boss)], folded: [_row('boss')]);
      expect(tester.getTopLeft(card('kid')).dx, tester.getTopLeft(card('x')).dx);
      expect(tester.getTopLeft(card('boss')).dy, greaterThan(tester.getTopLeft(card('kid')).dy));
      expect(find.descendant(of: card('kid'), matching: find.text('由 boss 开的')), findsOneWidget);
      expect(find.bySemanticsLabel(RegExp('^kid，.*由 boss 开的')), findsOneWidget);
    });

    testWidgets('a parent that is gone, and one on another device', (tester) async {
      await showBy(tester, [_row('kid', by: boss), _row('far', by: const TermBy('M2', 'term:pty:boss', 'boss')), _row('boss')],
          parentLives: (_) => false);
      expect(find.descendant(of: card('kid'), matching: find.text('原来由 boss 开的')), findsOneWidget);
      // Same terminal id as one here, but of another device.
      expect(find.descendant(of: card('far'), matching: find.text('原来由 name-M2 的 boss 开的')), findsOneWidget);
      expect({for (final k in ['kid', 'far', 'boss']) tester.getTopLeft(card(k)).dx}, hasLength(1));
    });

    testWidgets('the words are whole at 220 beside program, status and name; a card without them is as tall as before',
        (tester) async {
      const kid = TermRow('term:pty:kid', 'terminal 8', 'zsh', null, 1, 0, 1, false, false,
          fg: 'claude', title: 'Task 8', ps: TermPs('working', progress: 42), by: boss);
      for (final (lives, word) in [(true, '由 boss 开的'), (false, '原来由 boss 开的')]) {
        await showBy(tester, [kid, _row('x')], folded: [_row('boss')], parentLives: (_) => lives);
        expect(find.text('claude · 在干活 42% · terminal 8'), findsOneWidget);
        expect(tester.renderObject<RenderParagraph>(find.text(word)).didExceedMaxLines, isFalse, reason: word);
        expect(tester.getBottomLeft(find.text(word)).dy, lessThan(tester.getBottomLeft(card('kid')).dy));
        // 56 and the border.
        expect(tester.getSize(card('x')).height, 58);
        expect(tester.getSize(card('kid')).height, greaterThan(58));
        expect(tester.takeException(), isNull);
      }
    });

    testWidgets('a long device and terminal name in the words wrap, as the title does', (tester) async {
      const by = TermBy('mac-studio-in-the-back-room', 'term:pty:boss', 'night build of the release branch');
      await showBy(tester, [_row('far', by: by), _row('x')]);
      final words = find.text('由 name-mac-studio-in-the-back-room 的 night build of the release branch 开的');
      expect(tester.renderObject<RenderParagraph>(words).didExceedMaxLines, isFalse);
      final text = tester.getRect(words), c = tester.getRect(card('far'));
      expect(text.height, greaterThan(2 * tester.getSize(find.descendant(of: card('x'), matching: find.text('x')).first).height));
      expect((text.bottom <= c.bottom, text.right <= c.right), (true, true));
      expect(tester.getSize(card('x')).height, 58);
      expect(tester.takeException(), isNull);
    });

    testWidgets('no by, or no id of this machine yet: the list as it was', (tester) async {
      Future<List<Rect>> rects(List<TermRow> rows, {String? device}) async {
        await showBy(tester, rows, device: device);
        return [for (final k in ['a', 'b', 'boss']) tester.getRect(card(k))];
      }

      final plain = await rects([_row('a'), _row('b'), _row('boss')]);
      expect(await rects([_row('a'), _row('b'), _row('boss')], device: 'L1'), plain);
      expect(await rects([_row('a', by: boss), _row('b'), _row('boss')]), plain);
      expect(find.textContaining(RegExp('由 .+ 开的')), findsNothing);
    });
  });
}
