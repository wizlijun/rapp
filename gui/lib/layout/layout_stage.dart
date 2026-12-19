// The stage while a layout is loaded (design §6.3–§6.6, D14/D16/D23): one cell per number, each with a thin title
// strip over its session's body. The focus cell has the accent frame; the others are dimmed, and their first press
// only moves the focus. Narrow, or zoomed, only the focus cell is drawn, over the whole stage. The grid's dividers drag
// (§6.8): live while held, stored when let go.
import 'dart:math' as math;

import 'package:flutter/gestures.dart' show DragStartBehavior;
import 'package:flutter/material.dart' hide Split;

import '../embed/geometry.dart' show contentSize;
import '../term/term_id.dart';
import '../term/term_layout.dart' show TermMetrics, gridScale;
import '../term/term_stage.dart' show termTextStyle;
import '../ui/controls.dart';
import '../ui/lamp.dart';
import '../ui/main_state.dart';
import '../ui/stage.dart' show ScreenLineBarOf, aboveStage, keyboardLift, stageOverlays;
import '../ui/tokens.dart';
import 'cell_body.dart';
import 'cell_menu.dart';
import 'layout_geometry.dart';
import 'layout_model.dart';
import 'session_picker.dart';
import '../l10n/words.dart';

class LayoutStage extends StatefulWidget {
  /// [onReopen] is 「重开」 on a cell whose terminal ended; null: the button shows, disabled.
  const LayoutStage(this.state, {super.key, this.onReopen, this.fullscreen = false});
  final MainState state;
  final void Function(int n)? onReopen;

  /// MainWindow's fullscreen, as [Stage] has it: the soft keyboard's lift over the stage depends on it.
  final bool fullscreen;

  @override
  State<LayoutStage> createState() => _LayoutStageState();
}

class _LayoutStageState extends State<LayoutStage> {
  /// The divider being dragged and where it is: drawn, not stored until it is let go.
  ({List<int> path, double ratio})? _drag;

  MainState get state => widget.state;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: state,
        builder: (context, _) {
          final l = state.loadedLayout;
          if (l == null) return const SizedBox.shrink();
          final drag = _drag;
          final root = drag == null ? l.root : l.setRatio(drag.path, drag.ratio, l.shapeAt).root;
          // Who is on the screen of the focus cell's desktop: a row above the grid, clear of the title strips.
          final bar = state.screenLineBar(state.recordFor(state.currentKey ?? ''));
          return aboveStage(bar, LayoutBuilder(builder: (context, c) {
            final size = c.biggest;
            final focus = state.focusCell;
            final one = state.layoutZoom || narrowStage(size);
            final rects = one ? {focus: Offset.zero & size} : cellRects(root, size);
            // The input dock, offline bar, lock banner and host notice stand over the whole stage, as on the single
            // stage, for the focus cell's session (currentKey); none of them changes a cell's size.
            final view = CellBody.resolve(context, state, state.currentKey, fullscreen: widget.fullscreen);
            final overlays = stageOverlays(context,
                state: state, rec: view.rec, rs: view.rs, term: view.term, picture: view.picture, full: view.full,
                keyboard: keyboardLift(MediaQuery.of(context), fullscreen: widget.fullscreen),
                screenLine: false);
            return Stack(children: [
              for (final cell in cellsOf(root))
                if (rects[cell.n] case final r?)
                  Positioned.fromRect(
                    key: ValueKey(cell.n),
                    // A stage smaller than the gaps gives negative sides.
                    rect: Rect.fromLTWH(r.left, r.top, math.max(0, r.width), math.max(0, r.height)),
                    child: _CellView(
                        state: state, cell: cell, focused: cell.n == focus, framed: !one, onReopen: widget.onReopen),
                  ),
              // Only the grid has dividers: one cell alone on the stage has none to drag.
              if (!one)
                for (final d in dividers(root, size))
                  Positioned.fromRect(
                    key: ValueKey(('divider', d.path.join('-'))),
                    rect: d.hit,
                    child: _DividerHandle(
                      divider: d,
                      ratio: _ratioAt(root, d.path),
                      onDrag: (r) => setState(() => _drag = (path: d.path, ratio: r)),
                      onDone: (r) {
                        state.setLayoutRatio(d.path, r);
                        setState(() => _drag = null);
                      },
                      onCancel: () => setState(() => _drag = null),
                    ),
                  ),
              // §6.5: zoomed, the layout in small in a corner, clear of the cell's title strip.
              if (state.layoutZoom && size.width >= 4 * _mapWidth && size.height >= 2 * _strip + _mapWidth)
                Positioned(
                  top: _strip + 6,
                  right: 6,
                  child: _ZoomMap(state: state, layout: l, stage: size),
                ),
              ...overlays,
            ]);
          }));
        },
      );
}

/// The ratio of the split at [path] (as [Layout.setRatio] takes it).
double _ratioAt(LayoutNode root, List<int> path) {
  var x = root;
  for (final p in path) {
    if (x is! Split) break;
    x = p == 0 ? x.a : x.b;
  }
  return x is Split ? x.ratio : .5;
}

/// A divider's touch strip: a drag moves it (each move to [onDrag], the last to [onDone], held to 0.1–0.9; a drag
/// the system takes away to [onCancel]); a double tap or double click puts it back in the middle.
class _DividerHandle extends StatefulWidget {
  const _DividerHandle(
      {required this.divider, required this.ratio, required this.onDrag, required this.onDone, required this.onCancel});
  final LayoutDivider divider;
  final double ratio;
  final ValueChanged<double> onDrag, onDone;
  final VoidCallback onCancel;

  @override
  State<_DividerHandle> createState() => _DividerHandleState();
}

class _DividerHandleState extends State<_DividerHandle> {
  double _from = .5, _moved = 0;

  bool get _row => widget.divider.dir == SplitDir.row;

  double get _ratio {
    final box = widget.divider.box;
    final length = _row ? box.width : box.height;
    return length <= 0 ? _from : (_from + _moved / length).clamp(.1, .9).toDouble();
  }

  void _start(DragStartDetails _) {
    _from = widget.ratio;
    _moved = 0;
  }

  void _update(DragUpdateDetails d) {
    _moved += d.primaryDelta ?? 0;
    widget.onDrag(_ratio);
  }

  void _end(DragEndDetails _) => widget.onDone(_ratio);

  @override
  Widget build(BuildContext context) {
    return MouseRegion(
      cursor: _row ? SystemMouseCursors.resizeColumn : SystemMouseCursors.resizeRow,
      child: GestureDetector(
        key: Key('divider-${widget.divider.path.isEmpty ? 'root' : widget.divider.path.join('-')}'),
        behavior: HitTestBehavior.opaque,
        dragStartBehavior: DragStartBehavior.down,
        onDoubleTap: () => widget.onDone(.5),
        onHorizontalDragStart: _row ? _start : null,
        onHorizontalDragUpdate: _row ? _update : null,
        onHorizontalDragEnd: _row ? _end : null,
        onHorizontalDragCancel: _row ? widget.onCancel : null,
        onVerticalDragStart: _row ? null : _start,
        onVerticalDragUpdate: _row ? null : _update,
        onVerticalDragEnd: _row ? null : _end,
        onVerticalDragCancel: _row ? null : widget.onCancel,
      ),
    );
  }
}

/// The title strip's height; a cell too small for it and some body shows the body alone.
const _strip = 24.0;

/// The zoom mini-map's width; its height follows the stage's shape.
const _mapWidth = 72.0;

/// The zoomed layout in small (§6.5): each cell where it is, numbered; another cell whose session needs you lights
/// its number as the lamps do. A tap goes back to the grid.
class _ZoomMap extends StatelessWidget {
  const _ZoomMap({required this.state, required this.layout, required this.stage});
  final MainState state;
  final Layout layout;
  final Size stage;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final size = Size(_mapWidth, math.max(24.0, _mapWidth * stage.height / stage.width));
    final rects = cellRects(layout.root, size, gap: 2);
    final focus = state.focusCell;
    return Semantics(
      button: true,
      label: context.phoneWords.layoutStageBackToLayout,
      child: GestureDetector(
        key: const Key('zoom-map'),
        behavior: HitTestBehavior.opaque,
        onTap: state.toggleLayoutZoom,
        child: Container(
          width: size.width,
          height: size.height,
          decoration: BoxDecoration(color: t.fade(t.bg, .85), borderRadius: BorderRadius.circular(4)),
          child: ExcludeSemantics(
            child: Stack(children: [
              for (final cell in cellsOf(layout.root))
                if (rects[cell.n] case final r?)
                  Positioned.fromRect(
                    rect: Rect.fromLTWH(r.left, r.top, math.max(0, r.width), math.max(0, r.height)),
                    child: _mapCell(t, cell, focused: cell.n == focus),
                  ),
            ]),
          ),
        ),
      ),
    );
  }

  Widget _mapCell(RappTokens t, Cell cell, {required bool focused}) {
    final ref = cell.ref;
    final lamp = ref == null ? null : state.entryFor(ref.key)?.lamp;
    final needsYou = !focused && (lamp == Lamp.waiting || lamp == Lamp.disconnected);
    return Container(
      key: Key('zoom-map-cell-${cell.n}'),
      alignment: Alignment.center,
      decoration: BoxDecoration(
        // Paper: the focus cell is a solid black block with white words; a cell that needs you has a red frame.
        color: focused ? t.pickFill : null,
        border: t.frame(t.eink ? (focused ? t.text : (needsYou ? t.accent : t.line)) : (focused ? t.accent : t.line)),
        borderRadius: BorderRadius.circular(2),
      ),
      child: Text('${cell.n}',
          key: Key('zoom-map-${cell.n}'),
          style: TextStyle(
            fontSize: 11,
            height: 1,
            fontWeight: needsYou || focused ? FontWeight.w700 : FontWeight.w400,
            color: needsYou ? t.accent : (focused ? t.pickInk : t.muted),
          )),
    );
  }
}

/// What a cell's session is called: its open entry's title, else the name it was saved with.
String cellTitle(MainState state, CellRef ref) =>
    state.entryFor(ref.key)?.title ?? (ref.name.isNotEmpty ? ref.name : ref.bundle);

/// Below this scale a cell's picture is too small to read (D14: about 10 pt text).
const _smallScale = .7;

class _CellView extends StatelessWidget {
  const _CellView(
      {required this.state, required this.cell, required this.focused, required this.framed, this.onReopen});
  final MainState state;
  final Cell cell;
  final bool focused;

  /// Other cells are on show: the focus cell is framed. A cell alone on the stage is today's single stage.
  final bool framed;
  final void Function(int n)? onReopen;

  int get n => cell.n;

  void _wake() => state.focusCellN(n);

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return DecoratedBox(
      key: Key('cell-$n'),
      // In front, so the frame never changes the body's size (and with it the remote's).
      position: DecorationPosition.foreground,
      decoration: BoxDecoration(border: framed && focused ? Border.all(color: t.accent, width: 2) : null),
      child: LayoutBuilder(builder: (context, c) {
        final strip = c.maxWidth >= 80 && c.maxHeight >= 2 * _strip;
        final box = Size(c.maxWidth, math.max(0, c.maxHeight - (strip ? _strip : 0)));
        return Column(children: [
          if (strip) _TitleStrip(state: state, cell: cell, focused: focused, edit: framed, onWake: _wake),
          Expanded(child: _body(context, box)),
        ]);
      }),
    );
  }

  Widget _body(BuildContext context, Size box) {
    final ref = cell.ref;
    final Widget body;
    if (ref == null) {
      body = _gate(_Empty(onPlace: () => pickIntoCell(context, state, n)));
    } else if (state.entryFor(ref.key) == null && state.deviceOffline(ref.device)) {
      // Not open, and its device is away: it comes back with the device.
      body = _gate(_Note(context.phoneWords.layoutStageOffline(state.deviceName(ref.device))));
    } else if (_termEnded(state, ref)) {
      final reopen = onReopen;
      // Its first press out of focus only focuses the cell (D16): 「重开」 needs a second.
      body = _gate(_Ended(onReopen: reopen == null ? null : () => reopen(n)), absorb: true);
    } else {
      body = CellBody(state, ref.key, key: ValueKey(ref.key), focused: focused, onWake: _wake);
    }
    final scale = focused || ref == null ? null : _scaleOf(context, state, ref.key, box);
    return Stack(fit: StackFit.expand, children: [
      body,
      // Paper draws no see-through layer: the focus cell's frame and its number's black block tell it apart.
      if (!focused && !RappTokens.of(context).eink)
        Positioned.fill(
          key: Key('cell-dim-$n'),
          // Brightness 0.75 (D16); the press goes through to the body, which wakes the cell.
          child: IgnorePointer(child: ColoredBox(color: Colors.black.withValues(alpha: .25))),
        ),
      if (scale != null && scale < _smallScale)
        Positioned(
          top: 6,
          right: 6,
          child: _SmallBadge(onTap: () {
            state.focusCellN(n);
            state.toggleLayoutZoom();
          }),
        ),
    ]);
  }

  /// A body that is not a session's: a press on it, out of focus, also moves the focus here. [absorb]: that press
  /// does nothing else.
  Widget _gate(Widget child, {bool absorb = false}) => focused
      ? child
      : Listener(
          behavior: absorb ? HitTestBehavior.opaque : HitTestBehavior.translucent,
          onPointerDown: (_) => _wake(),
          child: absorb ? AbsorbPointer(child: child) : child);
}

/// A text terminal that is gone: not open here, and its device's list (once it came) has it dead or not at all.
/// An offline device's cell is not ended: it comes back with the device.
bool _termEnded(MainState s, CellRef ref) {
  if (!isTermApp(ref.bundle) || s.recordFor(ref.key) != null || s.deviceOffline(ref.device)) return false;
  final list = s.hub?.termLists[ref.device];
  if (list == null) return false;
  final row = list.terms.where((r) => r.id == ref.bundle).firstOrNull;
  return row == null || row.dead;
}

/// How much smaller than the remote [key] is drawn in a [box] (1 = its size); null when nothing is on show.
/// A picture: its window's content fitted in; a terminal: its grid at the 14 pt font fitted in.
double? _scaleOf(BuildContext context, MainState s, String key, Size box) {
  final rec = s.recordFor(key);
  final rs = rec == null ? null : s.remoteOfRecord(rec);
  if (rs == null || rs.detached || box.isEmpty) return null;
  final tp = s.termPort;
  if (tp != null && tp.owns(rs.sid)) {
    final m = tp.model(rs.sid);
    if (m == null || m.screen.isEmpty) return null;
    final base = TermMetrics.measure(termTextStyle(RappTokens.of(context)));
    return gridScale(w: box.width, h: box.height, gridW: m.cols * base.cellW, gridH: m.rows * base.cellH, up: true);
  }
  if (!rs.ready) return null;
  for (final w in rs.windows) {
    if (w.id != rs.currentWindow || !w.hasPicture) continue;
    final c = contentSize(w);
    if (c.width <= 0 || c.height <= 0) return null;
    return math.min(box.width / c.width, box.height / c.height);
  }
  return null;
}

class _TitleStrip extends StatelessWidget {
  const _TitleStrip(
      {required this.state, required this.cell, required this.focused, required this.edit, required this.onWake});
  final MainState state;
  final Cell cell;
  final bool focused;

  /// ⋯ has the split and merge items: the grid is on show.
  final bool edit;
  final VoidCallback onWake;

  int get n => cell.n;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final ref = cell.ref;
    final e = ref == null ? null : state.entryFor(ref.key);
    final title = ref == null ? '' : cellTitle(state, ref);
    // The press wakes the cell at once: a gesture would wait out the double tap's timeout first.
    return Listener(
      onPointerDown: focused ? null : (_) => onWake(),
      child: SizedBox(
        height: _strip,
        child: Row(children: [
          Expanded(
            // The same double tap zooms the cell in and back out. Only the number and title take it, so ⋯ opens at
            // once.
            child: GestureDetector(
              key: const Key('cell-title'),
              behavior: HitTestBehavior.opaque,
              onDoubleTap: state.toggleLayoutZoom,
              child: Row(children: [
                const SizedBox(width: 8),
                if (t.eink && focused)
                  // Paper: the focus cell's number is a solid black block with white words.
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 5),
                    color: t.pickFill,
                    child: Text('$n', style: TextStyle(fontWeight: FontWeight.w700, color: t.pickInk)),
                  )
                else
                  Text('$n', style: TextStyle(fontWeight: FontWeight.w700, color: focused ? t.accent : t.text)),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(title,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(color: focused ? t.text : t.muted)),
                ),
              ]),
            ),
          ),
          if (e != null) ...[const SizedBox(width: 6), StatusLamp(e.lamp, size: 9)],
          Semantics(
            button: true,
            label: context.phoneWords.layoutStageCellMenu('$n'),
            child: GestureDetector(
              key: const Key('cell-more'),
              behavior: HitTestBehavior.opaque,
              onTapUp: (d) => showCellMenu(context, state, n, d.globalPosition, edit: edit),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 8),
                child: ExcludeSemantics(child: Text('⋯', style: TextStyle(color: t.muted))),
              ),
            ),
          ),
        ]),
      ),
    );
  }
}

/// An empty cell: 「＋ 放一个会话」 opens the picker.
class _Empty extends StatelessWidget {
  const _Empty({required this.onPlace});
  final VoidCallback onPlace;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Center(
      child: InkWell(
        key: const Key('cell-place'),
        onTap: onPlace,
        borderRadius: BorderRadius.circular(8),
        child: ShrinkToFit(wraps: false, Padding(
          padding: const EdgeInsets.all(16),
          child: Column(mainAxisSize: MainAxisSize.min, children: [
            Text('＋', style: TextStyle(fontSize: 28, color: t.muted)),
            const SizedBox(height: 4),
            Text(context.phoneWords.layoutStagePlace, style: TextStyle(color: t.text)),
          ]),
        )),
      ),
    );
  }
}

/// A line of text in the middle of a cell that has nothing to show.
class _Note extends StatelessWidget {
  const _Note(this.text);
  final String text;

  @override
  Widget build(BuildContext context) =>
      Center(child: ShrinkToFit(Text(text, textAlign: TextAlign.center, style: TextStyle(color: RappTokens.of(context).muted))));
}

/// A cell whose terminal ended: 「已结束 · 重开」.
class _Ended extends StatelessWidget {
  const _Ended({required this.onReopen});
  final VoidCallback? onReopen;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Center(
      child: ShrinkToFit(wraps: false, Row(mainAxisSize: MainAxisSize.min, children: [
        Text(context.phoneWords.layoutStageEnded, style: TextStyle(color: t.muted)),
        RappButton.secondary(key: const Key('cell-reopen'), label: context.phoneWords.layoutStageReopen, onPressed: onReopen),
      ])),
    );
  }
}

/// 「缩小了 · 点一下看清」 (D14): a tap focuses the cell and zooms it.
class _SmallBadge extends StatelessWidget {
  const _SmallBadge({required this.onTap});
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Material(
      color: t.fade(t.bg, .85),
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(6), side: t.side(t.line)),
      child: InkWell(
        key: const Key('cell-small'),
        onTap: onTap,
        borderRadius: BorderRadius.circular(6),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
          child: Text(context.phoneWords.layoutStageSmall, style: TextStyle(fontSize: 12, color: t.text)),
        ),
      ),
    );
  }
}
