import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/other_fold.dart';

import 'helpers.dart';

Widget _fold({int count = 3, bool waiting = false, String? label, Object token = 0}) => wrap(OtherFold(
      count: count,
      waiting: waiting,
      label: label,
      resetToken: token,
      children: const [Text('child-a')],
    ));

void main() {
  testWidgets('count 0 builds nothing', (t) async {
    await t.pumpWidget(_fold(count: 0));
    expect(find.byKey(const Key('other-fold')), findsNothing);
  });

  testWidgets('tap expands under 0.6 opacity, tap again folds', (t) async {
    await t.pumpWidget(_fold());
    expect(find.text('其他 3'), findsOneWidget);
    expect(find.text('child-a'), findsNothing);
    await t.tap(find.byKey(const Key('other-fold')));
    await t.pump();
    expect(find.text('child-a'), findsOneWidget);
    final o = t.widget<Opacity>(find.ancestor(of: find.text('child-a'), matching: find.byType(Opacity)).first);
    expect(o.opacity, 0.6);
    await t.tap(find.byKey(const Key('other-fold')));
    await t.pump();
    expect(find.text('child-a'), findsNothing);
  });

  testWidgets('waiting shows a dot', (t) async {
    await t.pumpWidget(_fold(waiting: true));
    expect(find.byKey(const Key('other-fold-dot')), findsOneWidget);
    await t.pumpWidget(_fold());
    expect(find.byKey(const Key('other-fold-dot')), findsNothing);
  });

  testWidgets('new resetToken folds, same token keeps open', (t) async {
    await t.pumpWidget(_fold());
    await t.tap(find.byKey(const Key('other-fold')));
    await t.pump();
    await t.pumpWidget(_fold());
    expect(find.text('child-a'), findsOneWidget);
    await t.pumpWidget(_fold(token: 1));
    expect(find.text('child-a'), findsNothing);
  });

  testWidgets('custom label', (t) async {
    await t.pumpWidget(_fold(count: 1, label: '其他 1 个项目'));
    expect(find.text('其他 1 个项目'), findsOneWidget);
  });
}
