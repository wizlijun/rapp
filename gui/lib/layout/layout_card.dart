// A layout as the session dropdown lists it (design §6.10): the one session card frame ([SessionCard]) with the
// layout's own grid in small where the lamp goes, its title, and 「k 格 · 设备名…」 under it. A tap loads it; its 「⋯」, a
// right-click and a long-press open the cards' one menu (card-menu spec §4): 「改标题和备注…」 first, 「复制一份」, 「还原」
// once it is named, 「详情…」, the projects part while there are projects, and 「删除…」 last in red (it asks first).
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../labels.dart';
import '../ui/card_detail.dart' show CardDetail;
import '../ui/card_lines.dart' show cardLines;
import '../ui/card_menu.dart';
import '../ui/controls.dart' show RappButton;
import '../ui/lamp.dart';
import '../ui/main_state.dart';
import '../ui/project_tags.dart' show ProjectTarget;
import '../ui/session_block.dart' show LabelEdit, SessionCard;
import '../ui/tokens.dart';
import 'layout_geometry.dart';
import 'layout_model.dart';
import '../ui/popup_motion.dart';
import '../l10n/words.dart';
import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';

/// 「k 格 · 设备名…」: the cell count, then the devices of its sessions in cell order, … after two.
String layoutSecondLine(MainState state, Layout l, {PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  final cells = cellsOf(l.root);
  final devices = <String>[];
  for (final c in cells) {
    final d = c.ref == null ? null : state.deviceName(c.ref!.device);
    if (d != null && !devices.contains(d)) devices.add(d);
  }
  final sep = w.layoutCardNameSeparator;
  final names = devices.length > 2 ? '${devices.take(2).join(sep)}…' : devices.join(sep);
  return names.isEmpty ? w.layoutCardCells(cells.length) : '${w.layoutCardCells(cells.length)} · $names';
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

  /// The card's menu: the label rows, 复制一份, 详情…, the projects part, and 删除… (asked first) last.
  CardMenu _menu(PhoneL10n w, String title, String second, LabelEdit labels) => CardMenu(
        detail: CardDetail(lines: cardLines(title: title, kind: null, others: [second]), note: layout.note),
        primary: labelEditAction(labels),
        actions: [
          CardMenuAction(
            key: const Key('layout-copy'),
            label: w.layoutCardDuplicate,
            onPick: (_, _) async => state.copyLayout(layout.id),
          ),
        ],
        destructive: [
          CardMenuAction(
            key: const Key('layout-delete'),
            label: w.layoutCardDelete,
            onPick: (c, _) async {
              final yes = await showDialog<bool>(context: c, animationStyle: popupMotion(c), builder: (_) => DeleteLayoutDialog(name: title)) == true;
              if (!yes) return;
              try {
                state.deleteLayout(layout.id);
              } catch (e) {
                state.say(w.layoutCardDeleteFailed('$e'));
              }
            },
          ),
        ],
        labels: labels,
        projects: state.projects.isNotEmpty ? ProjectTarget.layout(state, layout.id) : null,
      );

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final title = state.layoutName(layout, index);
    final w = context.phoneWords;
    final second = layoutSecondLine(state, layout, words: w);
    return SessionCard(
      frameKey: Key('frame-layout-${layout.id}'),
      lamp: Lamp.idle,
      leading: _Thumb(layout),
      title: title,
      second: Text(second,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
      spoken: w.layoutCardSpoken(title, second),
      note: layout.note,
      selected: state.loadedLayout?.id == layout.id,
      onTap: () {
        outside ? state.openLayoutOutside(layout.id) : state.loadLayout(layout.id);
        onTap?.call();
      },
      menu: _menu(w, title, second, _labels),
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
        title: Text(context.phoneWords.layoutCardDeleteTitle(widget.name)),
        content: Text(context.phoneWords.layoutCardDeleteBody),
        actions: [
          RappButton.quiet(
            key: const Key('layout-delete-cancel'),
            label: context.commonWords.cancel,
            focusNode: _cancel,
            onPressed: () => Navigator.pop(context, false),
          ),
          RappButton.danger(
            key: const Key('layout-delete-ok'),
            label: context.phoneWords.layoutCardDeleteOk,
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
                  // Paper: a filled cell is solid black (its tint paints nothing).
                  color: c.ref == null ? null : t.pickFill,
                  border: t.frame(t.muted),
                  borderRadius: BorderRadius.circular(2),
                ),
              ),
            ),
      ]),
    );
  }
}
