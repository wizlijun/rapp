import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/step_slider.dart';
import 'package:rapp/ui/tokens.dart';

Widget _app(Widget child) => MaterialApp(
  theme: themeDataFor(RappTheme.matrix),
  home: Scaffold(body: Center(child: SizedBox(width: 600, child: child))),
);

void main() {
  testWidgets('tap_jumps_to_nearest_stop', (tester) async {
    final got = <int>[];
    await tester.pumpWidget(_app(StepSlider(label: '积极', en: 'initiative', index: 0, word: '被动', onChanged: got.add)));
    final r = tester.getRect(find.byKey(const Key('step-track')));
    await tester.tapAt(Offset(r.left + r.width * 0.8, r.center.dy));
    expect(got, [3]);
  });

  testWidgets('drag_snaps_on_release', (tester) async {
    final got = <int>[];
    await tester.pumpWidget(_app(StepSlider(label: '积极', en: 'initiative', index: 0, word: '被动', onChanged: got.add)));
    final r = tester.getRect(find.byKey(const Key('step-track')));
    final g = await tester.startGesture(Offset(r.left + 8, r.center.dy));
    await g.moveTo(Offset(r.left + r.width * 0.55, r.center.dy));
    expect(got, isEmpty);
    await g.up();
    expect(got, [2]);
  });

  testWidgets('custom_word_marked', (tester) async {
    await tester.pumpWidget(_app(const StepSlider(label: '巡逻', en: 'patrol', index: 2, word: '20 分钟一轮', custom: true)));
    expect(find.text('20 分钟一轮（自定）'), findsOneWidget);
  });

  testWidgets('row_is_48_tall', (tester) async {
    await tester.pumpWidget(_app(const StepSlider(label: '巡逻', en: 'patrol', index: 2, word: '适中')));
    expect(tester.getSize(find.byType(StepSlider)).height, 48);
  });
}
