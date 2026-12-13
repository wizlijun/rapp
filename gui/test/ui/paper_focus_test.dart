// SF-261213-15: in Paper the keyboard focus is a solid 3 px black frame (an input's own 3 px frame counts); the other
// themes are left as they were: no frame, nothing in between.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/paper_focus.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart';

const _row = Key('focus-row');
const _card = Key('focus-card');
const _button = Key('focus-button');
const _field = Key('focus-field');

Future<void> _page(WidgetTester tester, RappTheme theme) async {
  await tester.binding.setSurfaceSize(const Size(800, 700));
  addTearDown(() => tester.binding.setSurfaceSize(null));
  await tester.pumpWidget(MaterialApp(
    theme: themeDataFor(theme, textSize: 13, platform: TargetPlatform.macOS),
    builder: (context, child) => paperScope(context, theme, child!),
    home: Scaffold(
      body: Padding(
        padding: const EdgeInsets.all(24),
        child: SizedBox(
          width: 360,
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            // A row of the side panel's 全局设置 (side_panel.dart builds them with RappSwitchRow).
            RappSwitchRow(key: _row, label: '不锁屏', value: false, onChanged: (_) {}),
            const SizedBox(height: 16),
            SessionCard(
              key: _card,
              frameKey: const Key('focus-card-frame'),
              lamp: Lamp.idle,
              title: '官网文案',
              second: const Text('空闲'),
              spoken: '官网文案',
              onTap: () {},
            ),
            const SizedBox(height: 16),
            Align(alignment: Alignment.centerLeft, child: RappButton.primary(key: _button, label: '重新上岗', onPressed: () {})),
            const SizedBox(height: 16),
            const TextField(key: _field, decoration: InputDecoration(labelText: '名字')),
          ]),
        ),
      ),
    ),
  ));
  await tester.pump();
}

Future<void> _tab(WidgetTester tester) async {
  await tester.sendKeyEvent(LogicalKeyboardKey.tab);
  await tester.pump();
  await tester.pump();
}

BuildContext get _focused => FocusManager.instance.primaryFocus!.context!;

bool _inside(Key key) {
  var found = false;
  _focused.visitAncestorElements((e) {
    if (e.widget.key == key) found = true;
    return !found;
  });
  return found;
}

String _which() => _inside(_row)
    ? 'row'
    : _inside(_card)
        ? 'card'
        : _inside(_button)
            ? 'button'
            : _inside(_field)
                ? 'field'
                : 'other';

Rect _focusedRect() {
  // With its transform: the switch in a row is drawn at 0.73.
  final box = _focused.findRenderObject()! as RenderBox;
  return MatrixUtils.transformRect(box.getTransformTo(null), Offset.zero & box.size);
}

void main() {
  testWidgets('Paper: Tab through a side-panel row, a card, a button and an input; each shows a solid black focus mark',
      (tester) async {
    await _page(tester, RappTheme.paper);
    final seen = <String>{};
    for (var i = 0; i < 8 && !seen.contains('field'); i++) {
      await _tab(tester);
      final which = _which();
      seen.add(which);
      if (which == 'field') {
        // The input marks its own focus: Paper's 3 px black frame. No second frame round it.
        final deco = tester.widget<InputDecorator>(find.descendant(of: find.byKey(_field), matching: find.byType(InputDecorator)));
        expect(deco.isFocused, isTrue);
        final side = deco.decoration.focusedBorder!.borderSide;
        expect(side.width, 3);
        expect(side.color, paperBlack);
        expect(side.color.a, 1.0);
        expect(find.byKey(PaperFocusRing.ringKey), findsNothing);
        // ignore: avoid_print
        print('Tab $i: field: own frame ${side.width} px ${_hex(side.color)}');
        continue;
      }
      final ring = find.byKey(PaperFocusRing.ringKey);
      expect(ring, findsOneWidget, reason: 'Tab $i on $which');
      final border = (tester.widget<DecoratedBox>(ring).decoration as BoxDecoration).border! as Border;
      for (final s in [border.top, border.right, border.bottom, border.left]) {
        expect(s.width, 3);
        expect(s.color, paperBlack);
        expect(s.color.a, 1.0);
      }
      final want = _focusedRect().inflate(PaperFocusRing.gap + PaperFocusRing.width);
      expect(tester.getRect(ring), want, reason: 'the frame is round the focused $which');
      // ignore: avoid_print
      print('Tab $i: $which: frame ${border.top.width} px ${_hex(border.top.color)} at ${tester.getRect(ring)}');
    }
    expect(seen, containsAll(['row', 'card', 'button', 'field']));
  });

  testWidgets('Paper: a click puts the frame away; the next Tab brings it back', (tester) async {
    await _page(tester, RappTheme.paper);
    await _tab(tester);
    expect(find.byKey(PaperFocusRing.ringKey), findsOneWidget);
    await tester.tapAt(const Offset(700, 650));
    await tester.pump();
    await tester.pump();
    expect(find.byKey(PaperFocusRing.ringKey), findsNothing);
    await _tab(tester);
    expect(find.byKey(PaperFocusRing.ringKey), findsOneWidget);
  });

  testWidgets('Paper: the frame follows the focused card when the page scrolls', (tester) async {
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.paper, textSize: 13, platform: TargetPlatform.macOS),
      builder: (context, child) => paperScope(context, RappTheme.paper, child!),
      home: Scaffold(
        body: ListView(children: [
          for (var i = 0; i < 30; i++)
            SizedBox(height: 60, child: InkWell(key: Key('r$i'), onTap: () {}, child: Text('第 $i 行'))),
        ]),
      ),
    ));
    await _tab(tester);
    await _tab(tester);
    final at = tester.getRect(find.byKey(PaperFocusRing.ringKey));
    Scrollable.of(_focused).position.jumpTo(Scrollable.of(_focused).position.pixels + 30);
    await tester.pump();
    await tester.pump();
    final moved = tester.getRect(find.byKey(PaperFocusRing.ringKey));
    expect(moved.top, at.top - 30);
    expect(moved.size, at.size);
  });

  for (final theme in RappTheme.values.where((t) => t != RappTheme.paper)) {
    testWidgets('${themeLabel(theme)}: the focus looks as before: no frame, the app is not wrapped', (tester) async {
      await _page(tester, theme);
      expect(find.byType(PaperFocusRing), findsNothing);
      for (var i = 0; i < 4; i++) {
        await _tab(tester);
        expect(find.byKey(PaperFocusRing.ringKey), findsNothing);
      }
      // Material's own focus wash, as before (Paper is the only theme that turns it off).
      final th = themeDataFor(theme, platform: TargetPlatform.macOS);
      expect(th.focusColor, ThemeData(brightness: Brightness.dark).focusColor);
      expect(th.textSelectionTheme, const TextSelectionThemeData());
    });
  }
}

String _hex(Color c) => '#${(c.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0').toUpperCase()} alpha ${c.a}';
