import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart' show TermPs;
import 'package:rapp/ui/working_line.dart';

import 'helpers.dart';

void main() {
  test('strain follows 余力', () {
    expect(strainFor(null), Strain.push);
    expect(strainFor(100), Strain.easy);
    expect(strainFor(50), Strain.easy);
    expect(strainFor(49), Strain.push);
    expect(strainFor(20), Strain.push);
    expect(strainFor(19), Strain.hard);
    expect(strainFor(0), Strain.hard);
  });

  test('a strain holds until 余力 clears the threshold by 5', () {
    expect(strainFor(22, was: Strain.hard), Strain.hard);
    expect(strainFor(24, was: Strain.hard), Strain.hard);
    expect(strainFor(25, was: Strain.hard), Strain.push);
    expect(strainFor(46, was: Strain.easy), Strain.easy);
    expect(strainFor(44, was: Strain.easy), Strain.push);
    expect(strainFor(19, was: Strain.push), Strain.hard);
    expect(strainFor(50, was: Strain.push), Strain.easy);
    expect(strainFor(null, was: Strain.hard), Strain.push);
  });

  test('pace follows how long it has worked', () {
    final now = DateTime.utc(2026, 11, 30, 12);
    final s = now.millisecondsSinceEpoch ~/ 1000;
    Duration ms(int v) => Duration(milliseconds: v);
    expect(paceFor(0, now), ms(2800));
    expect(paceFor(s - 60, now), ms(2800));
    expect(paceFor(s - 119, now), ms(2800));
    expect(paceFor(s - 120, now), ms(2200));
    expect(paceFor(s - 899, now), ms(2200));
    expect(paceFor(s - 900, now), ms(1600));
    expect(paceFor(s - 5000, now), ms(1600));
    expect(paceFor(s + 30, now), ms(2800));
  });

  test('workingLineFor: only a working program on an up session', () {
    final now = DateTime.utc(2026, 11, 30, 12);
    expect(
      workingLineFor(const TermPs('working', progress: 40), up: true, strain: Strain.hard, now: now),
      const WorkingLine(strain: Strain.hard, pace: Duration(milliseconds: 2800), progress: 0.4),
    );
    expect(workingLineFor(const TermPs('working'), up: false, now: now), isNull);
    expect(workingLineFor(const TermPs('idle'), up: true, now: now), isNull);
    expect(workingLineFor(null, up: true, now: now), isNull);
    expect(workingLineFor(const TermPs('working', progress: 150), up: true, now: now)!.progress, 1.0);
    expect(workingLineFor(const TermPs('working', progress: -5), up: true, now: now)!.progress, 0.0);
    expect(workingLineFor(const TermPs('working'), up: true, now: now)!.progress, isNull);
  });

  test('the stroke curve lunges and falls back', () {
    expect(strokeAt(0), 0);
    expect(strokeAt(1), 1);
    expect(strokeAt(0.22), closeTo(0.253, 0.005));
    expect(strokeAt(0.30), closeTo(0.240, 0.005));
    var last = strokeAt(0.30);
    for (var t = 0.31; t <= 0.52; t += 0.01) {
      final p = strokeAt(t);
      expect(p, greaterThanOrEqualTo(last));
      last = p;
    }
  });

  Widget bar(WorkingLine l, {bool still = false}) =>
      wrap(SizedBox(width: 200, child: WorkingLineBar(l)), disableAnimations: still);
  const hard = WorkingLine(strain: Strain.hard, pace: Duration(milliseconds: 2800));
  const easy = WorkingLine(strain: Strain.easy, pace: Duration(milliseconds: 2800));

  testWidgets('thickness by strain', (tester) async {
    await tester.pumpWidget(bar(hard));
    expect(tester.getSize(find.byKey(const Key('working-line'))).height, 3);
    await tester.pumpWidget(const SizedBox());
    await tester.pumpWidget(bar(easy));
    expect(tester.getSize(find.byKey(const Key('working-line'))).height, 2);
    expect(find.ancestor(of: find.byKey(const Key('working-line')), matching: find.byType(RepaintBoundary)),
        findsWidgets);
  });

  testWidgets('a new strain waits for the next trip', (tester) async {
    await tester.pumpWidget(bar(hard));
    await tester.pump(const Duration(milliseconds: 500));
    await tester.pumpWidget(bar(easy));
    await tester.pump(const Duration(milliseconds: 16));
    expect(tester.getSize(find.byKey(const Key('working-line'))).height, 3);
    await tester.pump(const Duration(milliseconds: 2400));
    await tester.pump(const Duration(milliseconds: 16));
    expect(tester.getSize(find.byKey(const Key('working-line'))).height, 2);
  });

  testWidgets('reduced motion: nothing runs', (tester) async {
    await tester.pumpWidget(bar(hard, still: true));
    await tester.pump();
    expect(tester.binding.hasScheduledFrame, isFalse);
  });

  testWidgets('known progress: nothing runs', (tester) async {
    await tester.pumpWidget(bar(const WorkingLine(strain: Strain.push, pace: Duration(seconds: 2), progress: 1.0)));
    await tester.pump();
    expect(tester.binding.hasScheduledFrame, isFalse);
  });

  testWidgets('off screen (TickerMode off): nothing runs', (tester) async {
    await tester.pumpWidget(wrap(TickerMode(enabled: false, child: SizedBox(width: 200, child: WorkingLineBar(easy)))));
    await tester.pump();
    expect(tester.binding.hasScheduledFrame, isFalse);
  });

  testWidgets('a new pace waits for the next trip', (tester) async {
    await tester.pumpWidget(bar(easy));
    await tester.pump(const Duration(milliseconds: 1400));
    final state = tester.state<WorkingLineBarState>(find.byType(WorkingLineBar));
    final before = state.segmentStart;
    await tester.pumpWidget(bar(const WorkingLine(strain: Strain.easy, pace: Duration(milliseconds: 1600))));
    await tester.pump(const Duration(milliseconds: 16));
    expect((state.segmentStart - before).abs(), lessThan(0.02));
    // The rest of this trip at the old pace, then a new trip at 1.6 s: near its end after 1.5 s (at 2.8 s it would
    // be half way), and started again 0.2 s later.
    await tester.pump(const Duration(milliseconds: 1400));
    await tester.pump(const Duration(milliseconds: 1500));
    expect(state.segmentStart, greaterThan(0.8));
    await tester.pump(const Duration(milliseconds: 200));
    expect(state.segmentStart, lessThan(0.1));
  });

  testWidgets('the lamp pants a third of a trip', (tester) async {
    await tester.pumpWidget(wrap(const PantingLamp(pace: Duration(milliseconds: 2400), child: SizedBox.square(dimension: 10))));
    await tester.pump(const Duration(milliseconds: 320));
    final tr = tester.widget<Transform>(find.descendant(of: find.byType(PantingLamp), matching: find.byType(Transform)));
    expect(tr.transform.getMaxScaleOnAxis(), closeTo(1.22, 0.01));
  });

  double scaleOf(WidgetTester tester) => tester
      .widget<Transform>(find.descendant(of: find.byType(PantingLamp), matching: find.byType(Transform)))
      .transform
      .getMaxScaleOnAxis();

  testWidgets('an inactive lamp holds still, and stopping finishes the breath', (tester) async {
    Widget lamp(bool active) => wrap(PantingLamp(
        active: active, pace: const Duration(milliseconds: 2400), child: const SizedBox.square(dimension: 10)));
    await tester.pumpWidget(lamp(false));
    await tester.pump();
    expect(scaleOf(tester), 1);
    expect(tester.binding.hasScheduledFrame, isFalse, reason: 'inactive from the start');
    await tester.pumpWidget(lamp(true));
    await tester.pump(const Duration(milliseconds: 320));
    expect(scaleOf(tester), closeTo(1.22, 0.01));
    await tester.pumpWidget(lamp(false));
    await tester.pump(const Duration(milliseconds: 16));
    expect(scaleOf(tester), greaterThan(1.1));
    await tester.pump(const Duration(milliseconds: 600));
    expect(scaleOf(tester), 1);
    await tester.pump(const Duration(milliseconds: 400)); // and it does not breathe again
    expect(scaleOf(tester), 1);
  });

  testWidgets('the lamp does not pant under reduced motion', (tester) async {
    await tester.pumpWidget(wrap(
      const PantingLamp(pace: Duration(milliseconds: 2400), child: SizedBox.square(dimension: 10)),
      disableAnimations: true,
    ));
    await tester.pump();
    expect(find.descendant(of: find.byType(PantingLamp), matching: find.byType(Transform)), findsNothing);
    expect(tester.binding.hasScheduledFrame, isFalse);
  });
}
