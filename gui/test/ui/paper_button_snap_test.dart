// Paper switches a button's colours at once (SF-261213-20): when a button turns on, is pressed or a chip is
// picked, the first frame already has the final colours. Material fades a button's words over 200 ms; under Paper
// (colour e-ink, slow to refresh) the screen may stop on that first frame, a black block with dark grey words.
// The other themes keep Material's fade.
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/tokens.dart';

/// What a button draws, read off the render tree: its words (or icon) colour and the nearest fill under them.
({Color words, Color? fill}) _drawn(WidgetTester tester, Finder label) {
  final p = tester.renderObject<RenderParagraph>(
      find.descendant(of: label, matching: find.byType(RichText), matchRoot: true).first);
  final words = (p.text as TextSpan).style?.color ?? (p.text as TextSpan).children!.first.style!.color!;
  RenderObject? o = p.parent;
  while (o != null && o is! RenderPhysicalShape) {
    o = o.parent;
  }
  return (words: words, fill: (o as RenderPhysicalShape?)?.color);
}

typedef _Make = Widget Function(BuildContext context, VoidCallback? onPressed);

/// The buttons in the app, each in its off and on states. [label] finds what carries its words.
class _Kind {
  const _Kind(this.name, this.make, {this.label = '确定', this.icon});
  final String name;
  final _Make make;
  final String label;
  final IconData? icon;
  Finder get finder => icon != null ? find.byIcon(icon!) : find.text(label);
}

final _solid = <_Kind>[
  _Kind('RappButton.primary', (c, on) => RappButton.primary(label: '确定', onPressed: on)),
  _Kind('RappButton.accent', (c, on) => RappButton.accent(label: '确定', onPressed: on)),
  _Kind('FilledButton (theme)', (c, on) => FilledButton(onPressed: on, child: const Text('确定'))),
  // Host 设置「写入」: a FilledButton with its own colours.
  _Kind('FilledButton (own style)', (c, on) {
    final t = RappTokens.of(c);
    return FilledButton(
      onPressed: on,
      style: FilledButton.styleFrom(backgroundColor: t.accent, foregroundColor: t.accentInk),
      child: const Text('确定'),
    );
  }),
  _Kind('ConfirmButton armed', (c, on) => ConfirmButton(label: '确定', confirmLabel: '再点一次确认', onConfirmed: on),
      label: '再点一次确认'),
];

final _others = <_Kind>[
  _Kind('RappButton.secondary', (c, on) => RappButton.secondary(label: '确定', onPressed: on)),
  _Kind('RappButton.quiet', (c, on) => RappButton.quiet(label: '确定', onPressed: on)),
  _Kind('RappButton.danger', (c, on) => RappButton.danger(label: '确定', onPressed: on)),
  _Kind('TextButton', (c, on) => TextButton(onPressed: on, child: const Text('确定'))),
  _Kind('OutlinedButton', (c, on) => OutlinedButton(onPressed: on, child: const Text('确定'))),
  _Kind('IconButton', (c, on) => IconButton(onPressed: on, icon: const Icon(Icons.add)), icon: Icons.add),
];

/// [kind] turned off, settled, then turned on: the colours of the first frame after it turned on, and once settled.
Future<({({Color words, Color? fill}) first, ({Color words, Color? fill}) settled})> _turnOn(
    WidgetTester tester, RappTheme theme, _Kind kind) async {
  final on = ValueNotifier(true);
  addTearDown(on.dispose);
  await tester.pumpWidget(MaterialApp(
    debugShowCheckedModeBanner: false,
    theme: themeDataFor(theme, textSize: 13, platform: TargetPlatform.macOS),
    builder: (c, child) => paperScope(c, theme, child!),
    home: Scaffold(
      body: Center(
        child: ValueListenableBuilder(
          valueListenable: on,
          builder: (c, v, _) => kind.make(c, v ? () {} : null),
        ),
      ),
    ),
  ));
  await tester.pumpAndSettle();
  if (kind.name.startsWith('ConfirmButton')) {
    // Armed first (one tap), then off and on again.
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
  }
  on.value = false;
  await tester.pumpAndSettle();
  on.value = true;
  await tester.pump();
  final first = _drawn(tester, kind.finder);
  await tester.pumpAndSettle();
  final settled = _drawn(tester, kind.finder);
  // ConfirmButton disarms itself after 3 s: let that timer run out.
  await tester.pump(const Duration(seconds: 4));
  return (first: first, settled: settled);
}

void main() {
  group('Paper: the first frame after a button turns on has its final colours', () {
    for (final kind in [..._solid, ..._others]) {
      testWidgets(kind.name, (tester) async {
        final r = await _turnOn(tester, RappTheme.paper, kind);
        expect(r.first.words, r.settled.words, reason: 'words');
        expect(r.first.fill, r.settled.fill, reason: 'fill');
      });
    }
  });

  testWidgets('Paper: a pressed button has its final colours in the first frame', (tester) async {
    for (final kind in [..._solid.take(3), ..._others]) {
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.paper, textSize: 13, platform: TargetPlatform.macOS),
        builder: (c, child) => paperScope(c, RappTheme.paper, child!),
        home: Scaffold(body: Center(child: Builder(builder: (c) => kind.make(c, () {})))),
      ));
      await tester.pumpAndSettle();
      final g = await tester.startGesture(tester.getCenter(kind.finder));
      await tester.pump();
      final first = _drawn(tester, kind.finder);
      await tester.pumpAndSettle();
      final held = _drawn(tester, kind.finder);
      await g.up();
      await tester.pumpAndSettle();
      expect(first.words, held.words, reason: '${kind.name} words');
      expect(first.fill, held.fill, reason: '${kind.name} fill');
    }
  });

  testWidgets('Paper: a chip picked has its final fill in the first frame', (tester) async {
    final picked = ValueNotifier(false);
    addTearDown(picked.dispose);
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.paper, textSize: 13, platform: TargetPlatform.macOS),
      builder: (c, child) => paperScope(c, RappTheme.paper, child!),
      home: Scaffold(
        body: Center(
          child: ValueListenableBuilder(
            valueListenable: picked,
            builder: (c, v, _) => ChoiceChip(
              chipAnimationStyle: chipMotion(c),
              label: const Text('7 天'),
              selected: v,
              onSelected: (_) {},
            ),
          ),
        ),
      ),
    ));
    await tester.pumpAndSettle();
    Color? fill() => (tester.widget<Ink>(find.descendant(of: find.byType(ChoiceChip), matching: find.byType(Ink)))
            .decoration! as ShapeDecoration)
        .color;
    final off = fill();
    picked.value = true;
    await tester.pump();
    final first = fill();
    await tester.pumpAndSettle();
    expect(first, fill());
    expect(first, isNot(off), reason: 'picking changes the fill');
  });

  group('the other themes keep the fade: the first frame differs from the final words', () {
    for (final theme in themeOrder.where((t) => t != RappTheme.paper)) {
      for (final kind in [..._solid, ..._others.where((k) => k.icon == null)]) {
        testWidgets('${themeLabel(theme)}: ${kind.name}', (tester) async {
          final r = await _turnOn(tester, theme, kind);
          expect(r.first.words, isNot(r.settled.words));
        });
      }
    }
  });
}
