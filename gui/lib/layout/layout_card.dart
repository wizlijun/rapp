// A layout as the session dropdown lists it (design §6.10): the one session card frame ([SessionCard]) with the
// layout's own grid in small where the lamp goes, its title, and 「k 格 · 设备名…」 under it.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../ui/lamp.dart';
import '../ui/main_state.dart';
import '../ui/session_block.dart';
import '../ui/tokens.dart';
import 'layout_geometry.dart';
import 'layout_model.dart';

/// [l]'s title: the one the user gave, else the rule-made one (D22) for the [index]-th layout.
String layoutTitle(MainState state, Layout l, int index) => l.title.isNotEmpty
    ? l.title
    : autoName(l, dirOf: (r) => state.projectsOf(r.key).firstOrNull?.name ?? '', index: index);

/// 「k 格 · 设备名…」: the cell count, then the devices of its sessions in cell order, … after two.
String layoutSecondLine(MainState state, Layout l) {
  final cells = cellsOf(l.root);
  final devices = <String>[];
  for (final c in cells) {
    final d = c.ref == null ? null : state.deviceName(c.ref!.device);
    if (d != null && !devices.contains(d)) devices.add(d);
  }
  final names = devices.length > 2 ? '${devices.take(2).join('、')}…' : devices.join('、');
  return names.isEmpty ? '${cells.length} 格' : '${cells.length} 格 · $names';
}

class LayoutCard extends StatelessWidget {
  const LayoutCard({super.key, required this.state, required this.layout, required this.index, this.onTap});
  final MainState state;
  final Layout layout;

  /// Its place in the list, for the rule-made title.
  final int index;

  /// What a tap does besides loading it (the dropdown closes itself).
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final title = layoutTitle(state, layout, index);
    final second = layoutSecondLine(state, layout);
    return SessionCard(
      frameKey: Key('frame-layout-${layout.id}'),
      lamp: Lamp.idle,
      leading: _Thumb(layout),
      title: title,
      second: Text(second,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
      spoken: '布局 $title，$second',
      note: layout.note,
      selected: state.loadedLayout?.id == layout.id,
      onTap: () {
        state.loadLayout(layout.id);
        onTap?.call();
      },
    );
  }
}

/// The layout's grid in small: each cell where it is; a cell with a session is filled.
class _Thumb extends StatelessWidget {
  const _Thumb(this.layout);
  final Layout layout;

  static const size = Size(28, 20);

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final rects = cellRects(layout.root, size, gap: 2);
    return SizedBox.fromSize(
      key: Key('layout-thumb-${layout.id}'),
      size: size,
      child: Stack(children: [
        for (final c in cellsOf(layout.root))
          if (rects[c.n] case final r?)
            Positioned.fromRect(
              rect: Rect.fromLTWH(r.left, r.top, math.max(0, r.width), math.max(0, r.height)),
              child: DecoratedBox(
                key: Key('layout-thumb-${layout.id}-${c.n}'),
                decoration: BoxDecoration(
                  color: c.ref == null ? null : t.tint,
                  border: Border.all(color: t.muted),
                  borderRadius: BorderRadius.circular(2),
                ),
              ),
            ),
      ]),
    );
  }
}
