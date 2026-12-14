// The one card menu (card-menu spec §2–§3): what goes in it and in which order, the fixed preview, closing before an
// action runs, the phone's bottom sheet, and the one gesture wrapper every card wears (tap, 「⋯」, long-press,
// right-click, the screen reader's menu action, the keyboard).
import 'dart:ui' show Tristate;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart' show CustomSemanticsAction, SemanticsAction;
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart' show TermRow;
import 'package:rapp/labels.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/controls.dart' show RappButton;
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/local_terms.dart' show termRowCard;
import 'package:rapp/ui/session_block.dart' show LabelDialog, LabelEdit, SessionCard;
import 'package:rapp/ui/tokens.dart';

import 'helpers.dart';

void main() {
  void size(WidgetTester tester, double width) {
    tester.view.physicalSize = Size(width, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
  }

  LabelEdit labels({SessionLabel? label = const SessionLabel(title: 'x'), bool offline = false}) => LabelEdit(
        label: label,
        defaultTitle: 'claude',
        save: (_, _) async {},
        reset: () async {},
        say: (_) {},
        offline: offline,
      );

  CardDetail detail({String title = 'claude', String second = 'Claude Code', String note = ''}) => CardDetail(
        lines: CardLines(title: title, kind: CardKind.cli, parts: [CardPart(second)]),
        note: note,
      );

  CardMenuAction act(String key, {Future<void> Function(BuildContext, Offset)? onPick}) =>
      CardMenuAction(key: Key(key), label: key, onPick: onPick ?? (_, _) async {});

  List<String> keys(List<CardMenuAction> as) => [for (final a in as) (a.key as ValueKey<String>).value];

  /// A 56-tall card wearing [CardGestures], 300 wide, its frame keyed 'frame-c'.
  Widget card({CardMenu? menu, VoidCallback? onTap, double height = 56}) => CardGestures(
        label: 'card',
        onTap: onTap,
        menu: menu,
        moreKey: moreKeyOf(const Key('frame-c')),
        child: SizedBox(
          key: const Key('frame-c'),
          width: 300,
          height: height,
          child: const Text('the card'),
        ),
      );

  test('groups_in_order', () {
    final g = cardMenuGroups(CardMenu(
      primary: act('A'),
      actions: [act('B')],
      labels: labels(),
      detail: detail(),
      destructive: [act('D')],
    ));
    expect(keys(g.first), ['A']);
    expect(keys(g.own), ['B']);
    expect(keys(g.notes), ['label-edit', 'label-reset', 'menu-detail']);
    expect(keys(g.danger), ['D']);
  });

  test('primary_not_repeated', () {
    final e = labels(), d = detail();
    expect(keys(cardMenuGroups(CardMenu(primary: labelEditAction(e), labels: e, detail: d)).notes),
        ['label-reset', 'menu-detail']);
    expect(keys(cardMenuGroups(CardMenu(primary: detailAction(d), labels: e, detail: d)).notes),
        ['label-edit', 'label-reset']);
    expect(keys(cardMenuGroups(CardMenu(labels: e, detail: d, offerDetail: false)).notes), ['label-edit', 'label-reset']);
    expect(cardMenuGroups(CardMenu(detail: d)).first, isEmpty);
    expect(keys(labelActions(labels(label: null))), ['label-edit']);
    expect(labelActions(null), isEmpty);
    expect(openAction('打开', () {}).key, const Key('menu-open'));
  });

  testWidgets('a_tap_and_a_picked_row_tell_on_card_action', (tester) async {
    size(tester, 1000);
    var acted = 0, tapped = 0, picked = 0;
    onCardAction = () => acted++;
    addTearDown(() => onCardAction = null);
    await tester.pumpWidget(wrap(card(
      onTap: () => tapped++,
      menu: CardMenu(primary: act('A', onPick: (_, _) async => picked++)),
    )));
    await tester.tap(find.text('the card'));
    await tester.pump();
    expect((tapped, acted), (1, 1));
    await tester.longPress(find.text('the card'));
    await tester.pumpAndSettle();
    expect(acted, 1, reason: 'opening the menu is not yet acting');
    await tester.tap(find.text('A'));
    await tester.pumpAndSettle();
    expect((picked, acted), (1, 2));
    await tester.longPress(find.text('the card'));
    await tester.pumpAndSettle();
    await tester.tapAt(const Offset(990, 790)); // outside: closed without a pick
    await tester.pumpAndSettle();
    expect(acted, 2);
    onCardAction = () => throw StateError('x');
    await tester.tap(find.text('the card'));
    await tester.pump();
    expect(tapped, 2, reason: 'a failing listener never keeps the card from opening');
  });

  testWidgets('rows_order_and_danger_last_red', (tester) async {
    size(tester, 1000);
    await tester.pumpWidget(wrap(card(
        menu: CardMenu(
      primary: act('A'),
      actions: [act('B')],
      labels: labels(),
      detail: detail(),
      destructive: [act('D')],
    ))));
    await tester.longPress(find.text('the card'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsOneWidget);
    final rows = [find.text('A'), find.text('B'), find.text('改标题和备注…'), find.text('还原'), find.text('详情…'), find.text('D')];
    final ys = [for (final r in rows) tester.getTopLeft(r).dy];
    for (var i = 1; i < ys.length; i++) {
      expect(ys[i], greaterThan(ys[i - 1]), reason: 'row $i');
    }
    final t = RappTokens.of(tester.element(find.byKey(const Key('card-menu'))));
    Text text(String s) => tester.widget<Text>(find.text(s));
    expect(text('D').style?.color, t.danger);
    expect(text('B').style?.color, isNot(t.danger));
    expect(text('A').style?.fontWeight, text('B').style?.fontWeight);
    expect(find.textContaining('长按'), findsNothing);
  });

  testWidgets('offline_rows_grey_with_caption', (tester) async {
    size(tester, 1000);
    await tester.pumpWidget(wrap(card(menu: CardMenu(labels: labels(offline: true), detail: detail()))));
    await tester.longPress(find.text('the card'));
    await tester.pumpAndSettle();
    expect(find.text('设备离线，连上后再改'), findsOneWidget);
    await tester.tap(find.byKey(const Key('label-edit')));
    await tester.pumpAndSettle();
    expect(find.byType(LabelDialog), findsNothing);
    await tester.tap(find.byKey(const Key('label-reset')));
    await tester.pumpAndSettle();
    // Neither row did anything: the menu is still open.
    expect(find.byKey(const Key('card-menu')), findsOneWidget);
  });

  testWidgets('preview_fixed_lines', (tester) async {
    size(tester, 1000);
    final long = 'x' * 300;
    await tester.pumpWidget(wrap(card(menu: CardMenu(detail: detail(title: long, second: long, note: long)))));
    await tester.longPress(find.text('the card'));
    await tester.pumpAndSettle();
    final preview = find.byKey(const Key('card-menu-preview'));
    expect(preview, findsOneWidget);
    for (final (k, n) in [('card-menu-preview-title', 2), ('card-menu-preview-second', 2), ('card-menu-preview-note', 1)]) {
      final w = tester.widget<Text>(find.byKey(Key(k)));
      expect(w.maxLines, n, reason: k);
      expect(w.overflow, TextOverflow.ellipsis, reason: k);
    }
    expect(find.ancestor(of: preview, matching: find.byType(Scrollable)), findsNothing);
    expect(find.descendant(of: preview, matching: find.byType(Scrollable)), findsNothing);
  });

  testWidgets('detail_opens_full_detail', (tester) async {
    size(tester, 1000);
    await tester.pumpWidget(wrap(card(menu: CardMenu(detail: detail()))));
    await tester.longPress(find.text('the card'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('menu-detail')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsNothing);
    expect(find.byKey(const Key('card-detail')), findsOneWidget);
    expect(tester.widget<Text>(find.byKey(const Key('card-detail-title'))).maxLines, isNull);
  });

  testWidgets('action_closes_then_runs', (tester) async {
    size(tester, 1000);
    Offset? got;
    var menuThen = -1;
    await tester.pumpWidget(wrap(card(
        menu: CardMenu(actions: [
      act('B', onPick: (c, at) async {
        menuThen = find.byKey(const Key('card-menu')).evaluate().length;
        got = at;
      }),
    ]))));
    final at = tester.getCenter(find.text('the card'));
    await tester.longPressAt(at);
    await tester.pumpAndSettle();
    await tester.tap(find.text('B'));
    await tester.pumpAndSettle();
    expect(menuThen, 0);
    expect(got, at);
  });

  testWidgets('card_gone_action_still_runs', (tester) async {
    size(tester, 1000);
    final shown = ValueNotifier(true);
    addTearDown(shown.dispose);
    await tester.pumpWidget(wrap(ValueListenableBuilder<bool>(
      valueListenable: shown,
      builder: (_, on, _) => on ? card(menu: CardMenu(labels: labels())) : const SizedBox(),
    )));
    await tester.longPress(find.text('the card'));
    await tester.pumpAndSettle();
    shown.value = false;
    await tester.pump();
    expect(find.text('the card'), findsNothing);
    await tester.tap(find.byKey(const Key('label-edit')));
    await tester.pumpAndSettle();
    expect(find.byType(LabelDialog), findsOneWidget);
  });

  testWidgets('narrow_is_bottom_sheet', (tester) async {
    size(tester, 400);
    await tester.pumpWidget(wrap(card(menu: CardMenu(detail: detail()))));
    await tester.longPress(find.text('the card'));
    await tester.pumpAndSettle();
    expect(find.byType(BottomSheet), findsOneWidget);
    expect(find.byKey(const Key('card-menu')), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsNothing);

    size(tester, 1000);
    await tester.pumpAndSettle();
    await tester.longPress(find.text('the card'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsOneWidget);
    expect(find.byType(BottomSheet), findsNothing);
  });

  testWidgets('gestures', (tester) async {
    size(tester, 1000);
    var taps = 0;
    final menu = CardMenu(detail: detail(), actions: [act('B')]);
    await tester.pumpWidget(wrap(card(menu: menu, onTap: () => taps++)));
    final frame = find.byKey(const Key('frame-c'));

    await tester.tap(frame);
    await tester.pumpAndSettle();
    expect(taps, 1);
    expect(find.byKey(const Key('card-menu')), findsNothing);

    await tester.tap(frame, buttons: kSecondaryButton);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsOneWidget);
    expect(find.byKey(const Key('card-menu-preview')), findsNothing);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsNothing);

    await tester.longPress(frame);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu-preview')), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();

    final more = find.byKey(const Key('more-c'));
    final r = tester.getRect(more), f = tester.getRect(frame);
    expect(r.size, const Size(44, 44));
    expect(r.bottomRight, f.bottomRight);
    await tester.tap(more);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsOneWidget);
    expect(taps, 1);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();

    await tester.pumpWidget(wrap(card(menu: menu, onTap: () {}, height: 30)));
    expect(tester.getSize(more), const Size(44, 30));

    // No menu: no 「⋯」, and a long-press or a right-click does nothing.
    await tester.pumpWidget(wrap(card(onTap: () {})));
    expect(more, findsNothing);
    await tester.longPress(frame);
    await tester.pumpAndSettle();
    await tester.tap(frame, buttons: kSecondaryButton);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsNothing);
  });

  testWidgets('long_press_buzzes_on_touch', (tester) async {
    size(tester, 1000);
    final calls = <MethodCall>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      calls.add(call);
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await tester.pumpWidget(wrap(card(menu: CardMenu(detail: detail()))));
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    try {
      await tester.longPress(find.text('the card'));
      await tester.pumpAndSettle();
      expect(calls.where((c) => c.method == 'HapticFeedback.vibrate'), isEmpty, reason: 'not on a desktop');
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();

      debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
      await tester.longPress(find.text('the card'));
      await tester.pumpAndSettle();
      expect(calls.where((c) => c.method == 'HapticFeedback.vibrate'), hasLength(1));
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });

  testWidgets('no_inkwell_without_tap', (tester) async {
    size(tester, 1000);
    await tester.pumpWidget(wrap(card(menu: CardMenu(detail: detail()))));
    expect(find.byType(InkWell), findsNothing);
    await tester.pumpWidget(wrap(card(menu: CardMenu(detail: detail()), onTap: () {})));
    expect(find.byType(InkWell), findsOneWidget);
  });

  testWidgets('semantics', (tester) async {
    size(tester, 1000);
    final handle = tester.ensureSemantics();
    await tester.pumpWidget(wrap(card(menu: CardMenu(detail: detail()), onTap: () {})));
    final node = tester.getSemantics(find.bySemanticsLabel('card'));
    final data = node.getSemanticsData();
    expect([for (final id in data.customSemanticsActionIds ?? <int>[]) CustomSemanticsAction.getAction(id)?.label],
        contains('菜单'));
    expect(data.hasAction(SemanticsAction.longPress), isTrue);
    expect(data.flagsCollection.isButton, isTrue);
    expect(data.flagsCollection.isSelected, Tristate.isFalse);
    node.owner!.performAction(node.id, SemanticsAction.longPress);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsOneWidget);
    handle.dispose();
  });

  testWidgets('keyboard', (tester) async {
    size(tester, 1000);
    var picked = 0;
    await tester.pumpWidget(wrap(card(
        menu: CardMenu(primary: act('A'), actions: [
      act('B', onPick: (_, _) async => picked++),
    ]))));
    final frame = find.byKey(const Key('frame-c'));
    await tester.tap(frame, buttons: kSecondaryButton);
    await tester.pumpAndSettle();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(picked, 1);
    expect(find.byKey(const Key('card-menu')), findsNothing);

    await tester.tap(frame, buttons: kSecondaryButton);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsNothing);
    expect(picked, 1);
  });

  group('a SessionCard with a menu', () {
    /// A 320-wide card keyed 'f'.
    Widget session({CardMenu? menu, Widget? middle, Widget? trailing, VoidCallback? onTap}) => SizedBox(
          width: 320,
          child: SessionCard(
            frameKey: const Key('f'),
            lamp: Lamp.active,
            title: 'a title',
            second: const Text('second'),
            spoken: 'a title',
            menu: menu,
            middle: middle,
            trailing: trailing,
            onTap: onTap,
          ),
        );

    testWidgets('title_width_unchanged_by_menu', (tester) async {
      size(tester, 1000);
      double titleWidth() => tester.renderObject<RenderBox>(find.text('a title')).constraints.maxWidth;
      await tester.pumpWidget(wrap(session()));
      final plain = titleWidth();
      expect(find.byIcon(Icons.more_horiz), findsNothing);
      await tester.pumpWidget(wrap(session(menu: CardMenu(detail: detail()))));
      expect(titleWidth(), plain);
      final more = tester.getRect(find.byKey(moreKeyOf(const Key('f'))));
      expect(more.size, const Size(44, 44));
      expect(more.bottomRight, tester.getRect(find.byKey(const Key('f'))).bottomRight);
      final glyph = tester.getCenter(find.byIcon(Icons.more_horiz));
      expect(more.contains(glyph), isTrue);
      expect(glyph.dy, greaterThan(tester.getRect(find.text('a title')).bottom));
    });

    testWidgets('inner_controls_keep_their_gestures', (tester) async {
      size(tester, 1000);
      var cuts = 0, taps = 0;
      await tester.pumpWidget(wrap(session(
        menu: CardMenu(detail: detail()),
        onTap: () => taps++,
        middle: const Tooltip(message: 'x', triggerMode: TooltipTriggerMode.longPress, child: Text('不锁屏')),
        trailing: RappButton.quiet(label: '断开', onPressed: () => cuts++),
      )));
      // 不锁屏's long-press shows its words, not the card's menu.
      await tester.longPress(find.text('不锁屏'));
      await tester.pump(const Duration(milliseconds: 200));
      expect(find.text('x'), findsOneWidget);
      expect(find.byKey(const Key('card-menu')), findsNothing);
      await tester.pumpAndSettle(const Duration(seconds: 2));
      // A button that only takes taps: a long-press on it opens nothing and does nothing.
      await tester.longPress(find.text('断开'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('card-menu')), findsNothing);
      expect((cuts, taps), (0, 0));
      // A tap on it is its own, not the card's.
      await tester.tap(find.text('断开'));
      await tester.pumpAndSettle();
      expect((cuts, taps), (1, 0));
      // Plain words beside them still open the menu.
      await tester.longPress(find.text('second'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('card-menu')), findsOneWidget);
    });
  });

  group('the 「⋯」 touch area follows the drawn 「⋯」', () {
    /// The glyph's middle is in the 「⋯」 area keyed off [frame]; a tap there opens the menu and does not go in.
    Future<void> glyphOpensMenu(WidgetTester tester, Key frame, int Function() taps) async {
      final glyph = tester.getCenter(find.byIcon(Icons.more_horiz));
      final area = tester.getRect(find.byKey(moreKeyOf(frame)));
      expect(area.size, const Size(44, 44));
      expect(area.contains(glyph), isTrue, reason: 'glyph $glyph, area $area');
      expect(tester.getRect(find.byKey(frame)).contains(area.topLeft), isTrue);
      expect(area.bottom, lessThanOrEqualTo(tester.getRect(find.byKey(frame)).bottom));
      await tester.tapAt(glyph);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('card-menu')), findsOneWidget);
      expect(taps(), 0);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
    }

    testWidgets('plain_card', (tester) async {
      size(tester, 1000);
      var taps = 0;
      await tester.pumpWidget(wrap(SizedBox(
        width: 240,
        child: SessionCard(
          frameKey: const Key('f'),
          lamp: Lamp.active,
          title: 'a title',
          second: const Text('second'),
          spoken: 'a title',
          menu: CardMenu(detail: detail()),
          onTap: () => taps++,
        ),
      )));
      await glyphOpensMenu(tester, const Key('f'), () => taps);
      // A tap on the title still goes in.
      await tester.tap(find.text('a title'));
      expect(taps, 1);
    });

    testWidgets('note_and_by_lines_below', (tester) async {
      size(tester, 1000);
      var taps = 0;
      await tester.pumpWidget(wrap(SizedBox(
        width: 240,
        child: SessionCard(
          frameKey: const Key('f'),
          lamp: Lamp.active,
          title: 'a title',
          second: const Text('second'),
          spoken: 'a title',
          note: 'a note under it',
          by: '由 mini 上的 zsh 打开',
          menu: CardMenu(detail: detail()),
          onTap: () => taps++,
        ),
      )));
      final glyph = tester.getCenter(find.byIcon(Icons.more_horiz));
      expect(glyph.dy, lessThan(tester.getRect(find.text('a note under it')).top));
      await glyphOpensMenu(tester, const Key('f'), () => taps);
    });

    testWidgets('term_row_card_wrapping_with_long_by', (tester) async {
      size(tester, 1000);
      var taps = 0;
      const by = '由另一台设备上的一个名字很长很长的终端打开，它又是由更早的一个终端打开的，那个终端也已经不在了';
      await tester.pumpWidget(wrap(SizedBox(
        width: 240,
        child: Builder(
          builder: (c) => termRowCard(
            c,
            const TermRow('term:pty:a', 'zsh', 'zsh', null, 1, 0, 0, false, false),
            by: by,
            onTap: () => taps++,
          ),
        ),
      )));
      final byBox = tester.getRect(find.text(by));
      expect(byBox.height, greaterThan(30), reason: 'the 由… line wraps onto 2 or more lines');
      final glyph = tester.getCenter(find.byIcon(Icons.more_horiz));
      expect(glyph.dy, lessThan(byBox.top));
      await glyphOpensMenu(tester, const Key('local-term-term:pty:a'), () => taps);
    });
  });

  test('more_key_of', () {
    expect(moreKeyOf(const Key('frame-block-m1/a')), const Key('more-block-m1/a'));
    expect(moreKeyOf(const Key('host-card-m1')), const Key('more-host-card-m1'));
  });
}
