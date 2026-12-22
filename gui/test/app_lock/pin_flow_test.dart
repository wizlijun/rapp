import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/pin_input.dart';
import 'package:rapp/ui/tokens.dart';

/// The flow round the password field (flow-corner, 2026-12-23): on macOS the dash grew sharp stray copies and boxes
/// tens of pixels off the frame while it bent round a square corner.
void main() {
  const size = Size(650, 100);
  const len = 2 * (650 + 100);

  bool onFrame(Offset p) =>
      ((p.dx.abs() < 1e-3 || (p.dx - size.width).abs() < 1e-3) &&
          p.dy > -1e-3 &&
          p.dy < size.height + 1e-3) ||
      ((p.dy.abs() < 1e-3 || (p.dy - size.height).abs() < 1e-3) &&
          p.dx > -1e-3 &&
          p.dx < size.width + 1e-3);

  test(
    'square frame: the dash is one line on the frame at every moment, also round the start corner',
    () {
      for (var i = 0; i < 1000; i++) {
        final dash = flowDash(size, 0, i / 1000);
        final metrics = dash.computeMetrics().toList();
        expect(
          metrics,
          hasLength(1),
          reason: 'at ${i / 1000}: one piece, not two meeting at a corner',
        );
        final m = metrics.single;
        expect(m.length, closeTo(.14 * len, 1e-3), reason: 'at ${i / 1000}');
        for (var s = 0.0; s <= m.length; s += .5) {
          final p = m.getTangentForOffset(s)!.position;
          expect(
            onFrame(p),
            isTrue,
            reason: 'at ${i / 1000}, $s along: $p is off the frame',
          );
        }
      }
    },
  );

  test('round frame: the dash still follows the outline', () {
    final dash = flowDash(size, 12, .3);
    expect(
      dash.computeMetrics().fold<double>(0, (a, m) => a + m.length),
      closeTo(.14 * flowOutline(size, 12).computeMetrics().single.length, 1e-3),
    );
  });

  testWidgets(
    'the glow is drawn without a blur mask (the blur is what drew the strays)',
    (tester) async {
      await tester.pumpWidget(
        MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          home: Scaffold(
            body: PinInput(
              touch: false,
              prompt: 'x',
              onSubmit: (_) async => false,
            ),
          ),
        ),
      );
      // The dash across the top-right corner.
      await tester.pump(const Duration(milliseconds: 64));
      final flow = find.byWidgetPredicate(
        (w) => w is CustomPaint && '${w.painter.runtimeType}' == '_Flow',
      );
      expect(flow, findsOneWidget);
      // Every stroke, the halo's and the line's, without a mask filter; the white line last, on top.
      final pattern = paints;
      for (var w = 24.0; w >= 6; w -= 2) {
        pattern.path(strokeWidth: w, hasMaskFilter: false);
      }
      pattern.path(
        style: PaintingStyle.stroke,
        strokeWidth: 4,
        hasMaskFilter: false,
        color: tokensFor(RappTheme.matrix).accent,
      );
      expect(flow, pattern);
    },
  );
}
