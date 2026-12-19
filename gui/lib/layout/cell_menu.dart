// A cell's ⋯ menu (§6.8): 「换一个…」, 「左右切开」「上下切开」, 「合并到旁边」, 「清空这格」. An item that cannot be
// used is greyed, never hidden: both splits at [maxCells] cells, the merge with one cell or beside a split.
import 'package:flutter/material.dart';

import '../ui/controls.dart';
import '../ui/main_state.dart';
import 'layout_model.dart';
import 'session_picker.dart';
import '../l10n/words.dart';

/// Opens cell [n]'s menu at [at] (global) and does what is picked. Without [edit] (only the focus cell on the
/// stage: narrow or zoomed) the menu has 换一个 and 清空 alone.
Future<void> showCellMenu(BuildContext context, MainState state, int n, Offset at, {required bool edit}) async {
  final l = state.loadedLayout;
  final cell = l == null ? null : cellOf(l, n);
  if (l == null || cell == null) return;
  final full = cellsOf(l.root).length >= maxCells;
  final w = context.phoneWords;
  final pick = await showRappMenu<String>(
    context,
    position: menuAt(context, at),
    items: [
      RappMenuItem(key: const Key('cell-swap'), value: 'swap', label: w.layoutCellMenuSwap),
      if (edit) ...[
        RappMenuItem(key: const Key('cell-split-row'), value: 'row', label: w.layoutCellMenuSplitRow, enabled: !full),
        RappMenuItem(key: const Key('cell-split-col'), value: 'col', label: w.layoutCellMenuSplitColumn, enabled: !full),
        RappMenuItem(key: const Key('cell-merge'), value: 'merge', label: w.layoutCellMenuMerge, enabled: siblingOf(l.root, n) is Cell),
      ],
      RappMenuItem(key: const Key('cell-clear'), value: 'clear', label: w.layoutCellMenuClear, enabled: cell.ref != null),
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
