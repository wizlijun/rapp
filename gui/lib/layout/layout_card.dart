// A layout as the session dropdown lists it (design §6.10): the one session card frame ([SessionCard]) with the
// layout's own grid in small where the lamp goes, its title, and 「k 格 · 设备名…」 under it. Its ⋯, a right-click and a
// long-press open the session cards' label menu (D11: 「改标题和备注…」, 「还原」 once it is named), with 「复制一份」
// and 「删除」 after. With projects, its 「#」 (after ⋯) ticks them, and a right-click opens that list over the menu.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../labels.dart';
import '../ui/controls.dart' show RappButton;
import '../ui/lamp.dart';
import '../ui/main_state.dart';
import '../ui/project_tags.dart';
import '../ui/scope.dart' show tagCount;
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
  const LayoutCard(
      {super.key, required this.state, required this.layout, required this.index, this.onTap, this.outside = false});
  final MainState state;
  final Layout layout;

  /// A card in 「其他」: a tap first takes the scope to the layout's first project (scope spec §4.3).
  final bool outside;

  /// Its place in the list, for the rule-made title.
  final int index;

  /// What a tap does besides loading it (the dropdown closes itself).
  final VoidCallback? onTap;

  /// The label menu: the session cards' own (D11), the layout's label in place of a session's.
  LabelEdit get _labels {
    final named = layout.title.isNotEmpty || layout.note.isNotEmpty;
    return LabelEdit(
      label: named ? SessionLabel(title: layout.title, note: layout.note) : null,
      defaultTitle: state.layoutAutoName(layout, index),
      save: (title, note) async => state.renameLayout(layout.id, title, note),
      reset: () async => state.renameLayout(layout.id, '', ''),
      say: state.say,
    );
  }

  /// 复制一份 and 删除, after the label's items.
  List<LabelMenuExtra> _extras(BuildContext context, String title) => [
        LabelMenuExtra(
          key: const Key('layout-copy'),
          label: '复制一份',
          onPick: () async => state.copyLayout(layout.id),
        ),
        LabelMenuExtra(
          key: const Key('layout-delete'),
          label: '删除',
          onPick: () async {
            final yes =
                await showDialog<bool>(context: context, builder: (_) => DeleteLayoutDialog(name: title)) == true;
            if (yes) state.deleteLayout(layout.id);
          },
        ),
      ];

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final title = state.layoutName(layout, index);
    final second = layoutSecondLine(state, layout);
    final labels = _labels, extras = _extras(context, title);
    // With projects: the 「#」 after ⋯, and a right-click opens its tick list with the label items under it.
    final tagged = state.projects.isNotEmpty;
    Future<void> tagList(BuildContext context, Offset at, {bool withLabels = false}) => showTagList(
          context,
          at,
          state: state,
          layoutId: layout.id,
          extras: withLabels ? labelMenuItems(labels, extras: extras) : const [],
          onExtra: withLabels ? (v) => onLabelPick(context, v, labels) : null,
        );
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
        outside ? state.openLayoutOutside(layout.id) : state.loadLayout(layout.id);
        onTap?.call();
      },
      // Right-click and long-press open the same menu as ⋯.
      labels: labels,
      menuExtras: extras,
      onMenu: tagged ? (c, at) => tagList(c, at, withLabels: true) : null,
      mark: tagged
          ? TagMark(
              count: tagCount(layout.projects, state.projects),
              markKey: Key('tag-layout-${layout.id}'),
              onTap: (at) => tagList(context, at),
            )
          : null,
      trailing: Semantics(
        button: true,
        label: '布局 $title 的菜单',
        child: GestureDetector(
          key: Key('layout-more-${layout.id}'),
          behavior: HitTestBehavior.opaque,
          onTapUp: (d) => showLabelMenu(context, d.globalPosition, labels, extras: extras),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 12),
            child: ExcludeSemantics(child: Text('⋯', style: TextStyle(color: t.muted))),
          ),
        ),
      ),
    );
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
