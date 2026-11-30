// A peek's layout actions (design §6.5), in the session's ⋯ menu under 布局: 「放进第 N 格 · <标题|空>」 keeps
// the session in a cell, 「回到布局」 ends the peek. Esc also goes back (main_window's _esc, only when nobody else
// took the key). There is no bar over a peek: the stage keeps its height.
import '../ui/main_state.dart';
import 'layout_model.dart';
import 'layout_stage.dart' show cellTitle;

/// The loaded layout's cells while [key] is the peek, each as (n, 「放进第 n 格 · 标题|空」); null when [key]
/// is not a peek (the menu then has no 布局 group).
List<(int, String)>? peekCells(MainState state, String key) {
  final l = state.loadedLayout;
  if (l == null || state.peekKey != key) return null;
  return [
    for (final c in cellsOf(l.root)) (c.n, '放进第 ${c.n} 格 · ${c.ref == null ? '空' : cellTitle(state, c.ref!)}'),
  ];
}

/// Puts the peek [key] in cell [n], which takes the focus. Nothing if the peek has moved on meanwhile.
void placePeek(MainState state, String key, int n) {
  if (state.peekKey != key) return;
  state.placeInCell(n, key);
  state.focusCellN(n);
}
