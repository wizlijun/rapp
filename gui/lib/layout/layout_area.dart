// The layout area at the top of the session dropdown (design §6.10, D4): the 「布局」 title with 「新建布局 ▾」 (the
// five presets, and 「不用布局」 while a layout is loaded) right-aligned on its line, then a card per layout in the
// panes order (wrapping when narrow). With no layout a dashed 「新建布局 ▾」 tile stands where the cards go. Every pick changes the stage, so the dropdown closes. With a mouse a
// card dragged onto another takes its place in the order. Not with a finger yet: its long-press is the card's menu
// and its plain drag scrolls the list.

import 'package:flutter/foundation.dart' show defaultTargetPlatform;
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../ui/controls.dart';
import '../ui/main_state.dart';
import '../ui/session_row.dart' show SessionGroupTitle;
import '../ui/tokens.dart';
import 'layout_card.dart';
import 'layout_model.dart';
import '../l10n/phone/phone_l10n.dart';
import '../l10n/words.dart';

/// The presets' names in the menu (D5), in its order.
Map<LayoutPreset, String> presetNames(PhoneL10n w) => {
      LayoutPreset.one: w.layoutAreaPresetOne,
      LayoutPreset.leftRight: w.layoutAreaPresetLeftRight,
      LayoutPreset.topBottom: w.layoutAreaPresetTopBottom,
      LayoutPreset.quad: w.layoutAreaPresetQuad,
      LayoutPreset.leftOneRightTwo: w.layoutAreaPresetLeftOneRightTwo,
    };


const _unloadLayout = Object();

class LayoutArea extends StatelessWidget {
  const LayoutArea(this.state, {super.key});
  final MainState state;

  Future<void> _new(BuildContext context) async {
    final box = context.findRenderObject() as RenderBox;
    final w = context.phoneWords;
    final pick = await showRappMenu<Object>(
      context,
      position: menuAt(context, box.localToGlobal(box.size.bottomLeft(Offset.zero))),
      items: [
        for (final MapEntry(key: p, value: name) in presetNames(w).entries)
          RappMenuItem(key: Key('layout-preset-${p.name}'), value: p, label: name),
        if (state.loadedLayout != null) ...[
          const RappMenuItem.divider(),
          RappMenuItem(key: const Key('layout-off'), value: _unloadLayout, label: w.layoutAreaNoLayout),
        ],
      ],
    );
    if (pick == null) return;
    if (pick is LayoutPreset) {
      state.newLayout(pick);
    } else if (identical(pick, _unloadLayout)) {
      state.unloadLayout();
    }
    state.closeCorner();
  }

  @override
  Widget build(BuildContext context) {
    // The scope's layouts only (the rest fold into the list's 「其他」); each keeps its place in the whole order, which
    // its rule-made name and a drag go by.
    final order = state.layoutsInOrder;
    final layouts = state.scopedLayouts;
    final newButton = Builder(
      builder: (context) => _TitleAction(key: const Key('layout-new'), label: context.phoneWords.layoutAreaNewMenu, onTap: () => _new(context)),
    );
    return Column(
      key: const Key('layout-area'),
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        // The action rides on the title's own line, right-aligned, so it costs no height (user 2026-11-30).
        Row(children: [
          Expanded(child: SessionGroupTitle(context.phoneWords.layoutAreaTitle)),
          if (layouts.isNotEmpty) newButton,
        ]),
        // As wide as the session cards under it: the whole row, one card per row, 6 apart like them (user 2026-11-30).
        LayoutBuilder(builder: (context, c) {
          final w = c.maxWidth;
          if (layouts.isEmpty) {
            // No layout yet: 新建布局 stands where the first card will be.
            return Builder(
              builder: (context) => _NewTile(key: const Key('layout-new'), width: w, onTap: () => _new(context)),
            );
          }
          return Wrap(runSpacing: 6, children: [
            for (final l in layouts)
              if (order.indexOf(l) case final i)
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
      ],
    );
  }
}

/// A small text action on the group title's line: as tall as the title, the theme's corner on hover and press.
class _TitleAction extends StatelessWidget {
  const _TitleAction({super.key, required this.label, required this.onTap});
  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Semantics(
      button: true,
      label: label,
      excludeSemantics: true,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(t.r),
        child: Padding(
          // The title sits 10 down and 6 up: 4 more on top puts the label on the title's own line.
          padding: const EdgeInsets.fromLTRB(8, 10, 8, 6),
          child: Text(label, maxLines: 1, style: TextStyle(color: t.accent)),
        ),
      ),
    );
  }
}

/// With no layout yet, 「＋ 新建布局 ▾」 in a dashed tile a card wide, where the first card will stand.
class _NewTile extends StatelessWidget {
  const _NewTile({super.key, required this.width, required this.onTap});
  final double width;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final tile = InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(t.r),
      child: Row(mainAxisAlignment: MainAxisAlignment.center, children: [
        Icon(Icons.add, size: 18, color: t.muted),
        const SizedBox(width: 6),
        Text(context.phoneWords.layoutAreaNewMenu, style: TextStyle(color: t.muted)),
      ]),
    );
    return Semantics(
      button: true,
      label: context.phoneWords.layoutAreaNew,
      excludeSemantics: true,
      child: SizedBox(
        width: width,
        height: 44,
        // Paper: DashedOutline's 1 px dashes are lost on e-ink; a solid frame [RappTokens.stroke] wide instead.
        child: t.eink
            ? DecoratedBox(
                position: DecorationPosition.foreground,
                decoration: BoxDecoration(border: t.frame(t.line), borderRadius: BorderRadius.circular(t.r)),
                child: tile,
              )
            : CustomPaint(foregroundPainter: DashedOutline(t.line, t.r), child: tile),
      ),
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
      child: t.eink ? SizedBox(width: width, child: card) : Opacity(opacity: .85, child: SizedBox(width: width, child: card)),
    );
    // Paper draws nothing faded: the card's place while it is dragged is an empty frame.
    final lifted = t.eink
        ? DecoratedBox(
            position: DecorationPosition.foreground,
            decoration: BoxDecoration(color: t.bg, border: t.frame(t.muted), borderRadius: BorderRadius.circular(t.r)),
            child: card,
          )
        : Opacity(opacity: .4, child: card);
    final drag = _touch ? card : SlopDraggable(data: id, feedback: feedback, childWhenDragging: lifted, child: card);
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
class SlopDraggable<T extends Object> extends Draggable<T> {
  const SlopDraggable(
      {super.key, required super.data, required super.feedback, super.childWhenDragging, super.onDragStarted, super.onDragEnd, required super.child});

  @override
  MultiDragGestureRecognizer createRecognizer(GestureMultiDragStartCallback onStart) =>
      SlopDragRecognizer(allowedButtonsFilter: allowedButtonsFilter)..onStart = onStart;
}

class SlopDragRecognizer extends MultiDragGestureRecognizer {
  SlopDragRecognizer({super.allowedButtonsFilter}) : super(debugOwner: null);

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
