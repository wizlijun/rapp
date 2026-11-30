// A cell's ⋯ menu (§6.8): 「换一个…」, 「左右切开」「上下切开」, 「和旁边合并」, 「清空这一格」. An item that cannot be
// used is greyed, never hidden: both splits at [maxCells] cells, the merge with one cell or beside a split.
import 'package:flutter/material.dart';

import '../ui/controls.dart';
import '../ui/main_state.dart';
import 'layout_model.dart';
import 'session_picker.dart';

/// Opens cell [n]'s menu at [at] (global) and does what is picked. Without [edit] (only the focus cell on the
/// stage: narrow or zoomed) the menu has 换一个 and 清空 alone.
Future<void> showCellMenu(BuildContext context, MainState state, int n, Offset at, {required bool edit}) async {
  final l = state.loadedLayout;
  final cell = l == null ? null : cellOf(l, n);
  if (l == null || cell == null) return;
  final full = cellsOf(l.root).length >= maxCells;
  final pick = await showRappMenu<String>(
    context,
    position: menuAt(context, at),
    items: [
      const RappMenuItem(key: Key('cell-swap'), value: 'swap', label: '换一个…'),
      if (edit) ...[
        RappMenuItem(key: const Key('cell-split-row'), value: 'row', label: '左右切开', enabled: !full),
        RappMenuItem(key: const Key('cell-split-col'), value: 'col', label: '上下切开', enabled: !full),
        RappMenuItem(key: const Key('cell-merge'), value: 'merge', label: '和旁边合并', enabled: siblingOf(l.root, n) is Cell),
      ],
      RappMenuItem(key: const Key('cell-clear'), value: 'clear', label: '清空这一格', enabled: cell.ref != null),
    ],
  );
  switch (pick) {
    case 'swap':
      if (context.mounted) await pickIntoCell(context, state, n);
    case 'row':
      state.splitCell(n, SplitDir.row);
    case 'col':
      state.splitCell(n, SplitDir.column);
    case 'merge':
      state.mergeCell(n);
    case 'clear':
      state.clearCell(n);
  }
}
