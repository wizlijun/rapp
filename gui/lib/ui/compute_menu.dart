// 今日算力's menu (SF-261213-23): 刷新 on top, then every device of the sum, one row each (name, 工时 / 忙碌 as the
// block says them (SF-261213-27), tasks, when it was read; greyed when left out). It opens under the block, from its left edge to the right, like a dropdown;
// from its right edge to the left when the right has no room.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../ai_usage_model.dart';
import '../l10n/words.dart';
import 'ai_usage_card.dart' show openAiUsageDetail;
import 'compute_today.dart';
import 'main_state.dart';
import 'tokens.dart';

/// Where a menu opened from a block of the overview's first row goes: under the block from its left edge, opening
/// to the right, while that fits; else under it from its right edge, opening to the left; always on screen. Above the
/// block only when there is too little room below.
class BlockMenuLayout extends SingleChildLayoutDelegate {
  BlockMenuLayout(this.anchor, {this.minWidth = 0});

  /// The block, in the menu's coordinates.
  final Rect anchor;

  /// The narrowest the menu may be: with less room than this to the right of the block's left edge, it opens to the
  /// left (and may be as wide as the screen); with more, it gets that room at most.
  final double minWidth;
  static const margin = 8.0, gap = 4.0, minBelow = 160.0;

  double _below(double height) => height - anchor.bottom - gap - margin;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints constraints) {
    final below = _below(constraints.maxHeight), above = anchor.top - gap - margin;
    final h = below >= minBelow ? below : math.max(below, above);
    final right = constraints.maxWidth - margin - anchor.left;
    final w = math.max(0.0, right >= minWidth ? right : constraints.maxWidth - 2 * margin);
    // Not narrower than the block it hangs from.
    return BoxConstraints(minWidth: math.min(anchor.width, w), maxWidth: w, maxHeight: math.max(0, h));
  }

  @override
  Offset getPositionForChild(Size size, Size childSize) {
    var x = anchor.left;
    if (x + childSize.width > size.width - margin) x = anchor.right - childSize.width;
    x = x.clamp(margin, math.max(margin, size.width - margin - childSize.width)).toDouble();
    var y = anchor.bottom + gap;
    if (y + childSize.height > size.height - margin) {
      final above = anchor.top - gap - childSize.height;
      y = above >= margin ? above : math.max(margin, size.height - margin - childSize.height);
    }
    return Offset(x, y);
  }

  @override
  bool shouldRelayout(BlockMenuLayout old) => old.anchor != anchor || old.minWidth != minWidth;
}

class _BlockMenuRoute<T> extends PopupRoute<T> {
  _BlockMenuRoute({required this.anchor, required this.label, required this.builder, required this.minWidth});
  final Rect anchor;
  final double minWidth;
  final String label;
  final WidgetBuilder builder;

  @override
  Color? get barrierColor => null;

  @override
  bool get barrierDismissible => true;

  @override
  String? get barrierLabel => label;

  @override
  Duration get transitionDuration => Duration.zero;

  @override
  Widget buildPage(BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation) =>
      CustomSingleChildLayout(delegate: BlockMenuLayout(anchor, minWidth: minWidth), child: Builder(builder: builder));
}

/// Opens [builder]'s menu under [block] ([BlockMenuLayout], at least [minWidth] wide to open to the right); a tap
/// outside or Esc closes it.
Future<T?> showBlockMenu<T>(BuildContext block, WidgetBuilder builder, {double minWidth = 0}) {
  final nav = Navigator.of(block);
  final themes = InheritedTheme.capture(from: block, to: nav.context);
  final box = block.findRenderObject() as RenderBox;
  final navBox = nav.context.findRenderObject() as RenderBox;
  final topLeft = navBox.globalToLocal(box.localToGlobal(Offset.zero));
  return nav.push(_BlockMenuRoute<T>(
    anchor: topLeft & box.size,
    minWidth: minWidth,
    label: MaterialLocalizations.of(block).modalBarrierDismissLabel,
    builder: (c) => themes.wrap(CallbackShortcuts(
      bindings: {const SingleActivator(LogicalKeyboardKey.escape): () => Navigator.maybePop(c)},
      child: Focus(autofocus: true, child: builder(c)),
    )),
  ));
}

/// 今日算力 with several devices: its menu under [cell]; a device's row opens its AI 用量 detail. [ids]: a project's
/// devices (null: all).
Future<void> showComputeMenu(BuildContext cell, MainState state, {List<String>? ids}) async {
  final picked = await showBlockMenu<({String? id})>(
      cell, (c) => ComputeMenu(state: state, ids: ids, onPick: (id) => Navigator.pop(c, (id: id))),
      minWidth: ComputeMenu.minWidth);
  if (picked != null && cell.mounted) await openAiUsageDetail(cell, state, picked.id);
}

/// The menu itself; it follows [state] (刷新 turning, new numbers coming in).
class ComputeMenu extends StatelessWidget {
  const ComputeMenu({super.key, required this.state, this.ids, required this.onPick});
  final MainState state;
  final List<String>? ids;
  final void Function(String? id) onPick;

  /// As wide as [maxWidth] where there is room, not narrower than [minWidth].
  static const minWidth = 260.0, maxWidth = 340.0;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: state,
        builder: (context, _) {
          final t = RappTokens.of(context);
          final theme = Theme.of(context);
          final popup = theme.popupMenuTheme;
          final base = popup.labelTextStyle?.resolve(const {}) ?? theme.textTheme.labelLarge ?? const TextStyle();
          final small = base.copyWith(fontSize: (base.fontSize ?? 14) - 2, color: t.muted, fontWeight: FontWeight.normal);
          final now = state.now();
          final w = context.uiAWords;
          final c = computeToday(state.aiComputeInputs(ids: ids), now, words: w);
          final turning = state.aiTodayRefreshing;
          final failed = state.aiTodayFailed;
          final at = c.at;

          Widget row(ComputeRow r) {
            final colour = r.counted ? t.text : t.muted;
            final line = [
              w.computeMenuTasks(r.tasks),
              if (!r.offline) w.computeMenuUpdated(aiRefreshWord(r.at, now)),
              if (r.note.isNotEmpty) r.note,
            ].join(' · ');
            return InkWell(
              key: Key('compute-device-${r.id ?? 'local'}'),
              onTap: () => onPick(r.id),
              // Left out of the sum: the whole row dimmed.
              child: Opacity(
                opacity: r.counted ? 1 : 0.5,
                child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Row(children: [
                    Expanded(
                      child: Text(r.name,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: base.copyWith(color: colour, fontWeight: FontWeight.w600)),
                    ),
                    const SizedBox(width: 8),
                    // The two numbers are never cut; the name gives way.
                    Text(computePair(r.workMin, r.busyMin),
                        key: Key('compute-pair-${r.id ?? 'local'}'),
                        maxLines: 1,
                        softWrap: false,
                        style: base.copyWith(color: colour)),
                  ]),
                  const SizedBox(height: 2),
                  Text(line, key: Key('compute-line-${r.id ?? 'local'}'), style: small),
                ]),
                ),
              ),
            );
          }

          return LayoutBuilder(builder: (context, box) => Material(
            key: const Key('compute-menu'),
            color: popup.color ?? t.bg,
            shape: popup.shape,
            elevation: popup.elevation ?? 8,
            shadowColor: popup.shadowColor,
            clipBehavior: Clip.antiAlias,
            child: SizedBox(
              width: maxWidth.clamp(box.minWidth, box.maxWidth),
              child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                InkWell(
                  key: const Key('compute-refresh'),
                  onTap: turning ? null : () => unawaited(state.refreshAiToday(ids: ids)),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
                    child: Row(children: [
                      SizedBox.square(
                        dimension: 16,
                        child: turning
                            ? CircularProgressIndicator(key: const Key('compute-refreshing'), strokeWidth: 2, color: t.muted)
                            : Icon(Icons.refresh, size: 16, color: t.muted),
                      ),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Text(
                          turning ? w.computeMenuRefreshing : (at == null ? w.computeMenuRefresh : w.computeMenuRefreshAt(aiRefreshWord(at, now))),
                          key: const Key('compute-refresh-word'),
                          style: base.copyWith(color: t.text),
                        ),
                      ),
                    ]),
                  ),
                ),
                if (failed.isNotEmpty)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(12, 0, 12, 8),
                    child: Text(w.computeMenuFailed(failed.values.join(w.computeMenuListSep)),
                        key: const Key('compute-failed'), style: small.copyWith(color: t.danger)),
                  ),
                if (c.summed)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(12, 0, 12, 8),
                    child: Text(w.computeMenuSummed(c.counted),
                        key: const Key('compute-summed'), style: small),
                  ),
                Divider(height: 1, thickness: 1, color: t.line),
                // What the two numbers of every row are.
                Padding(
                  padding: const EdgeInsets.fromLTRB(12, 6, 12, 0),
                  child: Text(w.computeTodayHead, key: const Key('compute-head'), textAlign: TextAlign.end, style: small),
                ),
                Flexible(
                  child: SingleChildScrollView(
                    padding: const EdgeInsets.symmetric(vertical: 4),
                    child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [for (final r in c.rows) row(r)]),
                  ),
                ),
              ]),
            ),
          ));
        },
      );
}
