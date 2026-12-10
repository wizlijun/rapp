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

  testWidgets('track_draws_to_spec', (tester) async {
    await tester.pumpWidget(_app(StepSlider(label: '巡逻', en: 'patrol', index: 2, word: '适中', onChanged: (_) {})));
    final cp = tester.widgetList<CustomPaint>(find.descendant(of: find.byType(StepSlider), matching: find.byType(CustomPaint))).firstWhere((w) => w.painter != null);
    final rec = _Rec();
    cp.painter!.paint(rec, const Size(400, 48));
    final tokens = RappTokens.of(tester.element(find.byType(StepSlider)));
    // track: 8 thick, the filled part in the theme colour
    expect(rec.lines.map((l) => l.paint.strokeWidth), everyElement(8));
    expect(rec.lines.last.paint.color.toARGB32(), tokens.on.toARGB32());
    // 5 notch dots of radius 4.5
    expect(rec.circles.where((c) => c.r == 4.5).length, 5);
    // knob: flat ring, outer diameter 28, stroke 5, centre in the background colour, no blur
    final ring = rec.circles.singleWhere((c) => c.paint.style == PaintingStyle.stroke);
    expect(ring.paint.strokeWidth, 5);
    expect(ring.r + 2.5, 14);
    expect(ring.paint.color.toARGB32(), tokens.on.toARGB32());
    final centre = rec.circles.singleWhere((c) => c.r == 14 && c.paint.style == PaintingStyle.fill);
    expect(centre.paint.color.toARGB32(), tokens.bg.toARGB32());
    expect(rec.circles.every((c) => c.paint.maskFilter == null), isTrue);
  });

  testWidgets('label_and_word_use_body_size', (tester) async {
    await tester.pumpWidget(_app(const StepSlider(label: '巡逻', en: 'patrol', index: 2, word: '适中')));
    final body = Theme.of(tester.element(find.byType(StepSlider))).textTheme.bodyLarge!.fontSize;
    expect(tester.widget<Text>(find.text('巡逻')).style!.fontSize, body);
    expect(tester.widget<Text>(find.text('适中')).style!.fontSize, body);
    expect(tester.widget<Text>(find.text('patrol')).style!.fontSize, 12);
  });
}

class _Line {
  _Line(this.paint);
  final Paint paint;
}

class _Circle {
  _Circle(this.r, this.paint);
  final double r;
  final Paint paint;
}

class _Rec implements Canvas {
  final lines = <_Line>[];
  final circles = <_Circle>[];
  @override
  void drawLine(Offset p1, Offset p2, Paint paint) => lines.add(_Line(_copy(paint)));
  @override
  void drawCircle(Offset c, double radius, Paint paint) => circles.add(_Circle(radius, _copy(paint)));
  Paint _copy(Paint p) => Paint()
    ..color = p.color
    ..strokeWidth = p.strokeWidth
    ..style = p.style
    ..maskFilter = p.maskFilter;
  @override
  dynamic noSuchMethod(Invocation i) => null;
}
