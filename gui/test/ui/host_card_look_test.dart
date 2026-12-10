// Host 卡片的样子 (host-card spec §4): the bar, the avatar in the lamp's place with the lamp in it, the title with the
// model, the 「⋯」; the text lines up with every other card's.
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/host_avatar.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart';

final _theme = themeDataFor(RappTheme.avatar, textSize: 15, platform: TargetPlatform.iOS);
final _tokens = _theme.extension<RappTokens>()!;
final _name = find.byKey(const Key('host-title-name'));
final _bar = find.byKey(const Key('host-card-bar'));

// The test font draws every glyph 1 em wide (15 here), so the titles need more room than with a real font.

Widget _app(Widget child, {double width = 220}) => MaterialApp(
      theme: _theme,
      home: Scaffold(body: Center(child: SizedBox(width: width, child: child))),
    );

SessionCard _card({
  HostLook? host,
  String title = 'claude · rapp',
  String second = '在干活',
  Lamp lamp = Lamp.active,
  Color? border,
  void Function(BuildContext, Offset)? onMenu,
  Key frame = const Key('f'),
}) =>
    SessionCard(
      frameKey: frame,
      lamp: lamp,
      title: title,
      second: Text(second, key: Key('second-$frame')),
      spoken: '$title，$second',
      border: border,
      host: host,
      onMenu: onMenu,
    );

const _tessa = HostLook(deviceId: 'd1', name: 'Tessa', model: 'GPT-5.2');

/// A 1×1 PNG.
final _png = base64Decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=');

void main() {
  testWidgets('text_aligns_with_plain_card', (tester) async {
    await tester.pumpWidget(_app(Column(mainAxisSize: MainAxisSize.min, children: [
      _card(),
      _card(host: _tessa, frame: const Key('h'), onMenu: (_, _) {}),
    ])));
    final plain = tester.getTopLeft(find.text('claude · rapp')).dx;
    expect(tester.getTopLeft(_name).dx, plain);
    // The second lines too.
    expect(tester.getTopLeft(find.byKey(const Key('second-[<\'h\'>]'))).dx,
        tester.getTopLeft(find.byKey(const Key('second-[<\'f\'>]'))).dx);
    // The avatar's centre is where the plain card's lamp's is.
    expect(tester.getCenter(find.byType(HostAvatar)).dx, tester.getCenter(find.byType(StatusLamp).first).dx);
    expect(tester.getCenter(find.byType(HostAvatar)).dx - tester.getTopLeft(find.byKey(const Key('h'))).dx, 17.5);
  });

  testWidgets('second_line_not_cut', (tester) async {
    // 240: the test font needs 183 for it, more than a plain card has at 220 (175).
    await tester.pumpWidget(_app(_card(host: _tessa, second: 'claude · 在干活', onMenu: (_, _) {}), width: 240));
    final second = find.byKey(const Key('second-[<\'f\'>]'));
    final p = TextPainter(
      text: TextSpan(text: 'claude · 在干活', style: DefaultTextStyle.of(tester.element(second)).style),
      textDirection: TextDirection.ltr,
      textScaler: MediaQuery.textScalerOf(tester.element(second)),
    )..layout();
    expect(tester.getSize(second).width, greaterThanOrEqualTo(p.width));
    p.dispose();
  });

  testWidgets('title_with_model', (tester) async {
    await tester.pumpWidget(_app(_card(host: _tessa), width: 300));
    expect(find.text('Tessa'), findsOneWidget);
    expect(find.text('(GPT-5.2)'), findsOneWidget);
    // One size smaller, muted.
    final name = tester.widget<Text>(_name).style!;
    final model = tester.widget<Text>(find.text('(GPT-5.2)')).style!;
    expect(model.fontSize, name.fontSize! - 2);
    expect(model.color, _tokens.muted);
    // The plain title is not there: the Host's name is.
    expect(find.text('claude · rapp'), findsNothing);

    await tester.pumpWidget(_app(_card(host: const HostLook(deviceId: 'd1', name: 'Tessa'))));
    expect(find.text('Tessa'), findsOneWidget);
    expect(find.textContaining('('), findsNothing);
  });

  testWidgets('long_name_cut_keeps_model', (tester) async {
    await tester.pumpWidget(
        _app(_card(host: const HostLook(deviceId: 'd1', name: 'Alexandria Whitmore', model: 'Opus 5.5'), onMenu: (_, _) {}),
            width: 320));
    final shown = tester.widget<Text>(_name).data!;
    expect(shown, endsWith('…'));
    expect(shown.length, lessThan('Alexandria Whitmore…'.length));
    expect(find.text('(Opus 5.5)'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('tiny_width_drops_model', (tester) async {
    await tester.pumpWidget(_app(
        _card(host: const HostLook(deviceId: 'd1', name: 'Alexandria Whitmore', model: 'Opus 5.5'), onMenu: (_, _) {}),
        width: 120));
    expect(find.textContaining('('), findsNothing);
    expect(_name, findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('waiting_bar_takes_warn', (tester) async {
    await tester.pumpWidget(_app(_card(host: _tessa, lamp: Lamp.waiting, border: _tokens.warn)));
    expect(tester.widget<Container>(_bar).color, _tokens.warn);
    expect(tester.getSize(_bar).width, 4);
    await tester.pumpWidget(_app(_card(host: _tessa)));
    expect(tester.widget<Container>(_bar).color, _tokens.on);
    // A plain card has no bar.
    await tester.pumpWidget(_app(_card()));
    expect(_bar, findsNothing);
  });

  testWidgets('menu_dot_opens', (tester) async {
    var opened = 0;
    await tester.pumpWidget(_app(_card(host: _tessa, onMenu: (_, _) => opened++)));
    final dot = find.byKey(const Key('host-card-menu-d1'));
    expect(tester.getSize(dot).width, greaterThanOrEqualTo(44));
    expect(tester.getSize(dot).height, greaterThanOrEqualTo(44));
    expect(find.descendant(of: find.byType(SessionCard), matching: find.byIcon(Icons.more_horiz)), findsOneWidget);
    await tester.tap(dot);
    await tester.pump();
    expect(opened, 1);
    // No menu: no 「⋯」.
    await tester.pumpWidget(_app(_card(host: _tessa)));
    expect(find.byKey(const Key('host-card-menu-d1')), findsNothing);
    expect(find.byIcon(Icons.more_horiz), findsNothing);
  });

  testWidgets('the second line\'s controls keep clear of the 「⋯」', (tester) async {
    await tester.pumpWidget(_app(SessionCard(
      frameKey: const Key('f'),
      lamp: Lamp.active,
      title: 't',
      second: const Text('在干活'),
      spoken: 't',
      host: _tessa,
      onMenu: (_, _) {},
      mark: const SizedBox(key: Key('mark'), width: 20, height: 20),
    ), width: 300));
    final strip = tester.getRect(find.byKey(const Key('host-card-menu-d1')));
    expect(tester.getRect(find.byKey(const Key('mark'))).right, lessThanOrEqualTo(strip.left));
  });

  testWidgets('the second line\'s right end is the card, not the 「⋯」', (tester) async {
    var tapped = 0, opened = 0;
    await tester.pumpWidget(_app(SessionCard(
      frameKey: const Key('f'),
      lamp: Lamp.active,
      title: 't',
      second: const Text('在干活'),
      spoken: 't',
      host: _tessa,
      onTap: () => tapped++,
      onMenu: (_, _) => opened++,
    )));
    final square = tester.getRect(find.byKey(const Key('host-card-menu-d1')));
    expect(square.size, const Size(44, 44));
    final card = tester.getRect(find.byKey(const Key('f')));
    // Below the square, where the full-height strip used to be.
    final at = Offset(card.right - 10, card.bottom - 4);
    expect(at.dy, greaterThan(square.bottom));
    await tester.tapAt(at);
    await tester.pump(const Duration(milliseconds: 500));
    expect((tapped, opened), (1, 0));
    // The 「⋯」 drawn is in the square, and the second line keeps a plain card's right padding.
    expect(square.contains(tester.getCenter(find.byIcon(Icons.more_horiz))), isTrue);
    final secondBox = tester.renderObject<RenderBox>(find.text('在干活'));
    expect(secondBox.constraints.maxWidth, card.width - 34 - 10 - 1);
  });

  testWidgets('a screen reader hears it is the Host', (tester) async {
    final h = tester.ensureSemantics();
    await tester.pumpWidget(_app(_card(host: _tessa)));
    expect(tester.getSemantics(find.byKey(const Key('f'))).label, startsWith('Host，'));
    h.dispose();
  });

  group('the lamp in the avatar', () {
    MazePainter maze(WidgetTester tester) => tester
        .widget<CustomPaint>(find.descendant(of: find.byType(HostAvatar), matching: find.byType(CustomPaint)).first)
        .painter! as MazePainter;

    testWidgets('maze: a 6 lamp in the middle, no dot of its own', (tester) async {
      await tester.pumpWidget(_app(_card(host: _tessa)));
      final lamp = tester.widget<StatusLamp>(find.descendant(of: find.byType(HostAvatar), matching: find.byType(StatusLamp)));
      expect(lamp.size, 6);
      expect(lamp.kind, Lamp.active);
      expect(maze(tester).dot, isFalse);
      expect(tester.getCenter(find.byType(StatusLamp)), tester.getCenter(find.byType(HostAvatar)));
    });

    testWidgets('maze: idle is a dim solid dot, not the ring', (tester) async {
      await tester.pumpWidget(_app(_card(host: _tessa, lamp: Lamp.idle)));
      expect(find.byType(StatusLamp), findsNothing);
      final dot = find.byKey(const Key('host-avatar-idle'));
      final box = tester.widget<Container>(dot).decoration! as BoxDecoration;
      expect(box.color, _tokens.on.withValues(alpha: .4));
      expect(box.shape, BoxShape.circle);
      expect(tester.getSize(dot).width, closeTo(4.8, .01));
    });

    testWidgets('picture: a 7 lamp at the bottom right, ringed in the card ground', (tester) async {
      await tester.pumpWidget(_app(_card(host: HostLook(deviceId: 'd1', name: 'Tessa', avatar: _png), lamp: Lamp.idle)));
      final lamp = tester.widget<StatusLamp>(find.byType(StatusLamp));
      expect(lamp.size, 7);
      expect(lamp.kind, Lamp.idle);
      final avatar = tester.getRect(find.byType(HostAvatar));
      final at = tester.getCenter(find.byType(StatusLamp));
      expect(at.dx, greaterThan(avatar.center.dx));
      expect(at.dy, greaterThan(avatar.center.dy));
      final ring = tester.widget<DecoratedBox>(find.byKey(const Key('host-avatar-lamp-ring'))).decoration as BoxDecoration;
      expect(ring.shape, BoxShape.circle);
      expect(ring.color, Color.alphaBlend(_tokens.panel.first, _tokens.bg));
    });

    testWidgets('without a lamp the avatar is as before', (tester) async {
      await tester.pumpWidget(_app(const HostAvatar(name: 'Tessa', id: 'd1', size: 22)));
      expect(maze(tester).dot, isTrue);
      expect(find.byType(StatusLamp), findsNothing);
    });
  });

  test('avatar_sizes_untouched', () {
    expect(mazeRings(22), 3);
    expect(mazeRings(20), 2);
    expect(mazeRings(56), 4);
    expect(mazeRings(128), 5);
  });
}
