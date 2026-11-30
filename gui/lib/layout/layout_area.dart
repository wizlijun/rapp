// The layout area at the top of the session dropdown (design §6.10, D4): a card per layout in the panes order
// (wrapping when narrow), then 「新建布局 ▾」 with the five presets and, while a layout is loaded, 「不用布局」. With
// no layout only the small 「新建布局 ▾」 shows. Every pick changes the stage, so the dropdown closes.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../ui/controls.dart';
import '../ui/main_state.dart';
import '../ui/session_row.dart' show SessionGroupTitle;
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

  /// The layouts in the user's order; any the order misses go last.
  List<Layout> get _layouts {
    final byId = {for (final l in state.panes.layouts) l.id: l};
    final out = [for (final id in state.panes.order) ?byId.remove(id)];
    return [...out, ...byId.values];
  }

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
    final layouts = _layouts;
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
              SizedBox(
                key: Key('layout-${l.id}'),
                width: w,
                child: LayoutCard(state: state, layout: l, index: i, onTap: state.closeCorner),
              ),
          ]);
        }),
        const SizedBox(height: 6),
        actions,
      ],
    );
  }
}
