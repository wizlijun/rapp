// A layout as the session dropdown lists it (design §6.10): the one session card frame ([SessionCard]) with the
// layout's own grid in small where the lamp goes, its title, and 「k 格 · 设备名…」 under it. Its ⋯ (and a
// right-click) has 「改标题和备注…」 through the session cards' own [LabelDialog] (D11), 「还原」 once it is named,
// 「复制一份」 and 「删除」.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../labels.dart';
import '../ui/controls.dart';
import '../ui/lamp.dart';
import '../ui/main_state.dart';
import '../ui/session_block.dart';
import '../ui/tokens.dart';
import 'layout_geometry.dart';
import 'layout_model.dart';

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
    final title = state.layoutName(layout, index);
    final second = layoutSecondLine(state, layout);
    final card = SessionCard(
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
      trailing: Semantics(
        button: true,
        label: '布局 $title 的菜单',
        child: GestureDetector(
          key: Key('layout-more-${layout.id}'),
          behavior: HitTestBehavior.opaque,
          onTapUp: (d) => showLayoutMenu(context, state, layout, index, d.globalPosition),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 12),
            child: ExcludeSemantics(child: Text('⋯', style: TextStyle(color: t.muted))),
          ),
        ),
      ),
    );
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onSecondaryTapUp: (d) => showLayoutMenu(context, state, layout, index, d.globalPosition),
      child: card,
    );
  }
}

/// Opens layout [l]'s menu at [at] (global) and does what is picked; [index] is its place in the order.
Future<void> showLayoutMenu(BuildContext context, MainState state, Layout l, int index, Offset at) async {
  final named = l.title.isNotEmpty || l.note.isNotEmpty;
  final pick = await showRappMenu<String>(
    context,
    position: menuAt(context, at),
    items: [
      // The keys and words of the session cards' label menu (D11).
      const RappMenuItem(key: Key('label-edit'), value: 'edit', label: '改标题和备注…'),
      if (named) const RappMenuItem(key: Key('label-reset'), value: 'reset', label: '还原'),
      const RappMenuItem(key: Key('layout-copy'), value: 'copy', label: '复制一份'),
      const RappMenuItem(key: Key('layout-delete'), value: 'delete', label: '删除'),
    ],
  );
  if (!context.mounted) return;
  switch (pick) {
    case 'edit':
      final edit = LabelEdit(
        label: named ? SessionLabel(title: l.title, note: l.note) : null,
        defaultTitle: state.layoutAutoName(l, index),
        save: (title, note) async => state.renameLayout(l.id, title, note),
        reset: () async => state.renameLayout(l.id, '', ''),
        say: state.say,
      );
      await showDialog<void>(context: context, builder: (_) => LabelDialog(edit: edit));
    case 'reset':
      state.renameLayout(l.id, '', '');
      state.say('已还原，标题回到 ${state.layoutAutoName(l, index)}');
    case 'copy':
      state.copyLayout(l.id);
    case 'delete':
      final name = state.layoutName(l, index);
      final yes = await showDialog<bool>(context: context, builder: (_) => DeleteLayoutDialog(name: name)) == true;
      if (yes) state.deleteLayout(l.id);
  }
}

/// 「删除布局「<名字>」？」: its sessions stay open. The focus starts on 取消, so Return keeps the layout.
class DeleteLayoutDialog extends StatefulWidget {
  const DeleteLayoutDialog({super.key, required this.name});
  final String name;

  @override
  State<DeleteLayoutDialog> createState() => _DeleteLayoutDialogState();
}

class _DeleteLayoutDialogState extends State<DeleteLayoutDialog> {
  final _cancel = FocusNode(debugLabel: 'layout-delete-cancel');

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _cancel.requestFocus();
    });
  }

  @override
  void dispose() {
    _cancel.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text('删除布局「${widget.name}」？'),
        content: const Text('里面的会话不会关掉'),
        actions: [
          RappButton.quiet(
            key: const Key('layout-delete-cancel'),
            label: '取消',
            focusNode: _cancel,
            onPressed: () => Navigator.pop(context, false),
          ),
          RappButton.danger(
            key: const Key('layout-delete-ok'),
            label: '删除',
            onPressed: () => Navigator.pop(context, true),
          ),
        ],
      );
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
