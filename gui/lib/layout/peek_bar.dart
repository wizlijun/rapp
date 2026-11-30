// The bar over a peek (design §6.5): 「临时查看 · <标题>」, 「放进格子 ▾」 to keep the session in a cell, and
// 「回到布局」. Esc also goes back (main_window's _esc, only when nobody else took the key).
import 'package:flutter/material.dart';

import '../ui/controls.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart';
import 'layout_model.dart';
import 'layout_stage.dart' show cellTitle;

class PeekBar extends StatelessWidget {
  const PeekBar(this.state, {super.key});
  final MainState state;

  /// The loaded layout's cells, each with its session's title or 空; the one picked takes the peek and the focus.
  Future<void> _place(BuildContext context) async {
    final l = state.loadedLayout;
    final key = state.peekKey;
    if (l == null || key == null) return;
    final box = context.findRenderObject() as RenderBox;
    final n = await showRappMenu<int>(
      context,
      position: menuAt(context, box.localToGlobal(box.size.bottomLeft(Offset.zero))),
      items: [
        for (final c in cellsOf(l.root))
          RappMenuItem(
            key: Key('peek-cell-${c.n}'),
            value: c.n,
            label: '放进第 ${c.n} 格 · ${c.ref == null ? '空' : cellTitle(state, c.ref!)}',
          ),
      ],
    );
    // The menu stays up while the peek can end elsewhere (a step, Esc, the session closing).
    if (n == null || state.peekKey != key) return;
    state.placeInCell(n, key);
    state.focusCellN(n);
  }

  /// A session not open (yet): its app's name, as a cell shows one ([cellTitle]); never the internal key.
  String _appName(String key) {
    final i = key.indexOf('/');
    return i < 0 ? key : state.appName(key.substring(0, i), key.substring(i + 1));
  }

  @override
  Widget build(BuildContext context) {
    final key = state.peekKey;
    if (key == null) return const SizedBox.shrink();
    final t = RappTokens.of(context);
    final title = state.entryFor(key)?.title ?? _appName(key);
    return Container(
      key: const Key('peek-bar'),
      height: 40,
      padding: const EdgeInsets.symmetric(horizontal: 8),
      decoration: BoxDecoration(border: Border(bottom: BorderSide(color: t.line))),
      child: Row(children: [
        Expanded(
          child: Text('临时查看 · $title',
              maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.text)),
        ),
        const SizedBox(width: 8),
        Builder(
          builder: (context) => RappButton.secondary(
            key: const Key('peek-place'),
            label: '放进格子 ▾',
            size: 32,
            onPressed: () => _place(context),
          ),
        ),
        const SizedBox(width: 8),
        RappButton.secondary(key: const Key('peek-back'), label: '回到布局', size: 32, onPressed: state.endPeek),
      ]),
    );
  }
}
