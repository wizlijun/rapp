import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/card_reveal.dart';

import 'helpers.dart';

void main() {
  Future<ValueNotifier<String?>> show(WidgetTester tester, {bool still = false}) async {
    tester.view.physicalSize = const Size(400, 600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final revealing = ValueNotifier<String?>(null);
    addTearDown(revealing.dispose);
    await tester.pumpWidget(wrap(
      disableAnimations: still,
      SizedBox(
        width: 400,
        height: 600,
        child: SingleChildScrollView(
          child: Column(children: [
            for (var i = 0; i < 30; i++) SizedBox(height: 100, child: Text('row $i')),
            CardReveal(
              cardKey: 'far',
              revealing: revealing,
              child: const SizedBox(key: Key('far-card'), height: 80, child: Text('far')),
            ),
          ]),
        ),
      ),
    ));
    return revealing;
  }

  bool inView(WidgetTester tester) {
    final r = tester.getRect(find.byKey(const Key('far-card')));
    return r.top >= 0 && r.bottom <= 600;
  }

  Color edge(WidgetTester tester) {
    final c = tester.widget<AnimatedContainer>(find.descendant(of: find.byType(CardReveal), matching: find.byType(AnimatedContainer)));
    final d = c.foregroundDecoration! as BoxDecoration;
    return (d.border! as Border).top.color;
  }

  testWidgets('card_reveal_scrolls_and_clears', (tester) async {
    final revealing = await show(tester);
    expect(inView(tester), isFalse);
    // Someone else's key: nothing moves.
    revealing.value = 'other';
    await tester.pumpAndSettle();
    expect(inView(tester), isFalse);
    expect(revealing.value, 'other');

    revealing.value = 'far';
    await tester.pump();
    expect(revealing.value, isNull);
    // The scroll starts on the next frame and takes a quarter second.
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(inView(tester), isTrue);
    // Lit, then out again after about a second.
    expect(edge(tester).a, greaterThan(0));
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpAndSettle();
    expect(edge(tester).a, 0);
  });

  testWidgets('card_reveal_still_when_animations_off', (tester) async {
    final revealing = await show(tester, still: true);
    revealing.value = 'far';
    await tester.pump();
    await tester.pump();
    expect(inView(tester), isTrue);
    expect(revealing.value, isNull);
    for (var i = 0; i < 6; i++) {
      expect(edge(tester).a, 0, reason: 'no flash');
      await tester.pump(const Duration(milliseconds: 200));
    }
  });

  testWidgets('card_reveal_set_before_it_is_built', (tester) async {
    final revealing = ValueNotifier<String?>('far');
    addTearDown(revealing.dispose);
    tester.view.physicalSize = const Size(400, 600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    await tester.pumpWidget(wrap(SizedBox(
      width: 400,
      height: 600,
      child: SingleChildScrollView(
        child: Column(children: [
          for (var i = 0; i < 30; i++) SizedBox(height: 100, child: Text('row $i')),
          CardReveal(cardKey: 'far', revealing: revealing, child: const SizedBox(key: Key('far-card'), height: 80)),
        ]),
      ),
    )));
    await tester.pump();
    await tester.pumpAndSettle();
    expect(inView(tester), isTrue);
    expect(revealing.value, isNull);
  });
}
