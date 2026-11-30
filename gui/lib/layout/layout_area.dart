// The layout area at the top of the session dropdown (design §6.10, D4): a card per layout in the panes order
// (wrapping when narrow), then 「新建布局 ▾」 with the five presets and, while a layout is loaded, 「不用布局」. With
// no layout only the small 「新建布局 ▾」 shows. Every pick changes the stage, so the dropdown closes. With a mouse a
// card dragged onto another takes its place in the order. Not with a finger yet: its long-press is the card's menu
// and its plain drag scrolls the list.
import 'dart:math' as math;

import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../ui/controls.dart';
import '../ui/main_state.dart';
import '../ui/session_row.dart' show SessionGroupTitle;
import '../ui/tokens.dart';
import 'layout_card.dart';
import 'layout_model.dart';

/// The presets' names in the menu (D5), in its order.
const presetNames = {
  LayoutPreset.one: '一格',
  LayoutPreset.leftRight: '左右',
  LayoutPreset.topBottom: '上下',
  LayoutPreset.quad: '田字',
  LayoutPreset.leftOneRightTwo: '左一右二',
};

/// A card's width in the row; a narrower dropdown gives each card the whole row.
const _cardWidth = 240.0;

class LayoutArea extends StatelessWidget {
  const LayoutArea(this.state, {super.key});
  final MainState state;

  Future<void> _new(BuildContext context) async {
    final box = context.findRenderObject() as RenderBox;
    final p = await showRappMenu<LayoutPreset>(
      context,
      position: menuAt(context, box.localToGlobal(box.size.bottomLeft(Offset.zero))),
      items: [
        for (final MapEntry(key: p, value: name) in presetNames.entries)
          RappMenuItem(key: Key('layout-preset-${p.name}'), value: p, label: name),
      ],
    );
    if (p == null) return;
    state.newLayout(p);
    state.closeCorner();
  }

  void _off() {
    state.unloadLayout();
    state.closeCorner();
  }

  @override
  Widget build(BuildContext context) {
    final layouts = state.layoutsInOrder;
    final actions = Wrap(spacing: 8, runSpacing: 6, children: [
      Builder(
        builder: (context) => RappButton.secondary(
          key: const Key('layout-new'),
          label: '新建布局 ▾',
          size: 32,
          onPressed: () => _new(context),
        ),
      ),
      if (state.loadedLayout != null)
        RappButton.secondary(key: const Key('layout-off'), label: '不用布局', size: 32, onPressed: _off),
    ]);
    if (layouts.isEmpty) {
      return Padding(
          key: const Key('layout-area'),
          padding: const EdgeInsets.only(top: 6),
          child: Align(alignment: Alignment.centerLeft, child: actions));
    }
    return Column(
      key: const Key('layout-area'),
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const SessionGroupTitle('布局'),
        LayoutBuilder(builder: (context, c) {
          final w = math.min(_cardWidth, c.maxWidth);
          return Wrap(spacing: 6, runSpacing: 6, children: [
            for (final (i, l) in layouts.indexed)
              _Movable(
                key: Key('layout-${l.id}'),
                state: state,
                id: l.id,
                index: i,
                width: w,
                card: LayoutCard(state: state, layout: l, index: i, onTap: state.closeCorner),
              ),
          ]);
        }),
        const SizedBox(height: 6),
        actions,
      ],
    );
  }
}

/// A card in the area that can be dragged onto another one, and dropped on.
class _Movable extends StatelessWidget {
  const _Movable({
    super.key,
    required this.state,
    required this.id,
    required this.index,
    required this.width,
    required this.card,
  });
  final MainState state;
  final String id;
  final int index;
  final double width;
  final Widget card;

  static bool get _touch => switch (defaultTargetPlatform) {
        TargetPlatform.iOS || TargetPlatform.android => true,
        _ => false,
      };

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final feedback = Material(
      type: MaterialType.transparency,
      child: Opacity(opacity: .85, child: SizedBox(width: width, child: card)),
    );
    final lifted = Opacity(opacity: .4, child: card);
    final drag = _touch ? card : _SlopDraggable(data: id, feedback: feedback, childWhenDragging: lifted, child: card);
    return SizedBox(
      width: width,
      child: DragTarget<String>(
        onWillAcceptWithDetails: (d) => d.data != id,
        onAcceptWithDetails: (d) => state.moveLayout(d.data, index),
        builder: (context, over, _) => over.isEmpty
            ? drag
            : DecoratedBox(
                position: DecorationPosition.foreground,
                decoration: BoxDecoration(
                  border: Border.all(color: t.accent, width: 2),
                  borderRadius: BorderRadius.circular(t.r),
                ),
                child: drag,
              ),
      ),
    );
  }
}

/// A [Draggable] that starts only once the pointer has moved [kTouchSlop], as a finger's drag does: a mouse's own
/// slop is 1 px, and a trackpad click that jitters would drag instead of tapping the card or its ⋯.
class _SlopDraggable extends Draggable<String> {
  const _SlopDraggable({required super.data, required super.feedback, super.childWhenDragging, required super.child});

  @override
  MultiDragGestureRecognizer createRecognizer(GestureMultiDragStartCallback onStart) =>
      _SlopDragRecognizer(allowedButtonsFilter: allowedButtonsFilter)..onStart = onStart;
}

class _SlopDragRecognizer extends MultiDragGestureRecognizer {
  _SlopDragRecognizer({super.allowedButtonsFilter}) : super(debugOwner: null);

  @override
  MultiDragPointerState createNewPointerState(PointerDownEvent event) =>
      _SlopPointerState(event.position, event.kind, gestureSettings);

  @override
  String get debugDescription => 'multidrag after the touch slop';
}

class _SlopPointerState extends MultiDragPointerState {
  _SlopPointerState(super.initialPosition, super.kind, super.gestureSettings);

  @override
  void checkForResolutionAfterMove() {
    if (pendingDelta!.distance > kTouchSlop) resolve(GestureDisposition.accepted);
  }

  @override
  void accepted(GestureMultiDragStartCallback starter) => starter(initialPosition);
}
