import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/fold_more.dart';

import 'helpers.dart';

void main() {
  Future<void> show(WidgetTester tester, FoldMore fold) =>
      tester.pumpWidget(wrap(SizedBox(width: 300, child: SingleChildScrollView(child: fold))));

  testWidgets('还有 N 个: folded shows the row only; open shows what it held, then 收起 under it', (tester) async {
    var taps = 0;
    FoldMore fold(bool open) => FoldMore(
          foldKey: 'f',
          label: '还有 2 个',
          closeLabel: '收起',
          open: open,
          onToggle: () => taps++,
          children: const [Text('a'), Text('b')],
        );
    await show(tester, fold(false));
    expect(find.text('还有 2 个'), findsOneWidget);
    expect(find.text('a'), findsNothing);
    await tester.tap(find.byKey(const Key('f')));
    expect(taps, 1);
    await show(tester, fold(true));
    expect(find.text('还有 2 个'), findsNothing);
    expect(tester.getTopLeft(find.text('收起')).dy, greaterThan(tester.getTopLeft(find.text('b')).dy));
    expect(find.byType(Opacity), findsNothing);
  });

  testWidgets('其他 N: the row stays on top, what unfolds is dimmed; a dot while something in it waits', (tester) async {
    await show(
        tester,
        FoldMore(
          foldKey: 'o',
          label: '其他 1',
          open: true,
          dim: true,
          waiting: true,
          onToggle: () {},
          children: const [Text('x')],
        ));
    expect(tester.getTopLeft(find.text('其他 1')).dy, lessThan(tester.getTopLeft(find.text('x')).dy));
    expect(find.ancestor(of: find.text('x'), matching: find.byType(Opacity)), findsOneWidget);
    expect(find.byKey(const Key('o-dot')), findsOneWidget);
  });
}
