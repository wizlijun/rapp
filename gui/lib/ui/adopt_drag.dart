// 拖到 Host 卡片上交给 Host，拖回「终端」卡片收回 (adopt-term spec §2.2.1). A drag of its own, not [Draggable]: on a touch
// screen a long-press opens the card's menu (card-menu spec §2) and wins the gesture arena, so a [Draggable] there could not
// start after it. This one listens to the pointer itself:
// - a mouse (or pen with its button) drags once it has moved a finger's slop ([kTouchSlop]); a click stays a click;
// - a finger drags only once held past the long-press time ([kLongPressTimeout]) and then moved past the slop. Moved before
//   that, it is the list's scroll, as ever. Held and let go without moving, it is the menu: on such a card the long-press
//   buzzes and its menu opens on the lift ([CardHold]), since a menu opened while the finger is down (a route) cancels the
//   finger, and the drag with it.
// The drop targets are the same column's Host card ([AdoptDropTarget.host]) and its 「终端」 card ([AdoptDropTarget.back]).
import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../hub_client.dart' show TermRow;
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../term/term_id.dart' show termDisplayName;
import 'adopt_menu.dart' show canHandOver;
import 'card_menu.dart' show CardHold, CardHoldScope, closeCardMenu;
import 'main_state.dart';
import 'tokens.dart';

/// What is being dragged: text terminal [term] of [device], [adopted] already (it can only go back).
class AdoptDragData {
  const AdoptDragData(this.device, this.term, this.name, {required this.adopted});
  final String device, term, name;
  final bool adopted;
}

enum AdoptDropKind {
  /// The Host card: hand it over.
  host,

  /// The 「终端」 card: take it back.
  back,
}

class _Target {
  _Target(this.device, this.kind, this.key);
  final String device;
  final AdoptDropKind kind;
  final GlobalKey key;

  bool takes(AdoptDragData d) => d.device == device && (kind == AdoptDropKind.host ? !d.adopted : d.adopted);

  Rect? get rect {
    final box = key.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !box.attached || !box.hasSize) return null;
    return box.localToGlobal(Offset.zero) & box.size;
  }
}

/// The one drag going on (at most one: one pointer picks a card up), and where the drop targets are. [MainState.adoptDrag].
class AdoptDrag extends ChangeNotifier {
  AdoptDragData? _data;
  Offset? _at;
  final _targets = <_Target>[];

  /// What is dragged now; null while nothing is.
  AdoptDragData? get data => _data;

  /// Where the pointer is (global) while dragging.
  Offset? get at => _at;

  /// Whether [device]'s target of [kind] would take what is dragged now.
  bool lit(String device, AdoptDropKind kind) =>
      _targets.any((t) => t.device == device && t.kind == kind && _data != null && t.takes(_data!));

  /// Whether the pointer is over [device]'s target of [kind], and it would take what is dragged.
  bool over(String device, AdoptDropKind kind) {
    final t = _under();
    return t != null && t.device == device && t.kind == kind;
  }

  _Target? _under() {
    final d = _data, p = _at;
    if (d == null || p == null) return null;
    for (final t in _targets) {
      if (t.takes(d) && (t.rect?.contains(p) ?? false)) return t;
    }
    return null;
  }

  void _add(_Target t) => _targets.add(t);
  void _remove(_Target t) => _targets.remove(t);

  void start(AdoptDragData d, Offset at) {
    _data = d;
    _at = at;
    notifyListeners();
  }

  void move(Offset at) {
    if (_data == null) return;
    _at = at;
    notifyListeners();
  }

  /// Ends the drag; the target it was let go over, if one takes it.
  AdoptDropKind? end() {
    final t = _under();
    _data = null;
    _at = null;
    notifyListeners();
    return t?.kind;
  }
}

/// Whether text terminal [row] of [device] can be picked up now: one that may be handed over ([canHandOver]), or one handed
/// over already (to drag back). Not on a device that does not take it, nor while the device cannot be reached.
bool adoptDraggable(MainState state, String device, TermRow? row) {
  if (row == null || row.dead || row.hostAgent) return false;
  if (row.adopted) return state.termAdoptSupported(device) && state.hubUsable && !state.deviceOffline(device);
  return canHandOver(state, device, row);
}

/// Around a text terminal's card in the overview: drags it as the file's head says. [row]: its listed row (none: [child]
/// as it is).
class AdoptDragSource extends StatefulWidget {
  const AdoptDragSource({super.key, required this.state, required this.device, required this.row, required this.child});
  final MainState state;
  final String device;
  final TermRow? row;
  final Widget child;

  @override
  State<AdoptDragSource> createState() => _AdoptDragSourceState();
}

class _AdoptDragSourceState extends State<AdoptDragSource> {
  int? _pointer;
  Offset _down = Offset.zero;

  /// A finger held past the long-press time ([kLongPressTimeout]) without moving off: it may drag now.
  bool _held = false;
  Timer? _hold;
  PointerDeviceKind _kind = PointerDeviceKind.mouse;
  bool _dragging = false;

  /// Tells the card's long-press to wait for the lift before its menu, and whether the press dragged ([CardHold]).
  final _card = CardHold();

  /// This pointer moved too soon (a scroll), or is not one to drag with: nothing more of it.
  bool _gaveUp = false;
  OverlayEntry? _feedback;

  AdoptDrag get _drag => widget.state.adoptDrag;

  bool get _mouse => _isMouse(_kind);

  void _onDown(PointerDownEvent e) {
    if (_pointer != null) return;
    final row = widget.row;
    if (!adoptDraggable(widget.state, widget.device, row)) return;
    // The main button only: a right-click is the menu.
    if (_isMouse(e.kind) && e.buttons != kPrimaryMouseButton) return;
    _pointer = e.pointer;
    _card.dragged = false;
    _down = e.position;
    _kind = e.kind;
    _gaveUp = false;
    _held = false;
    _hold?.cancel();
    if (!_mouse) _hold = Timer(kLongPressTimeout, () => _held = true);
  }

  static bool _isMouse(PointerDeviceKind k) => k == PointerDeviceKind.mouse;

  void _onMove(PointerMoveEvent e) {
    if (e.pointer != _pointer || _gaveUp) return;
    if (_dragging) {
      _drag.move(e.position);
      _feedback?.markNeedsBuild();
      return;
    }
    if ((e.position - _down).distance <= kTouchSlop) return;
    // A finger before the long-press time: the list scrolls.
    if (!_mouse && !_held) {
      _hold?.cancel();
      _gaveUp = true;
      return;
    }
    _start(e.position);
  }

  void _start(Offset at) {
    final row = widget.row!;
    // The long-press opened the card's menu: it goes, the card is picked up instead.
    if (!_mouse) closeCardMenu();
    _card.dragged = true;
    _dragging = true;
    _drag.start(AdoptDragData(widget.device, row.id, termDisplayName(row.shown, row.host), adopted: row.adopted), at);
    final overlay = Overlay.maybeOf(context, rootOverlay: true);
    if (overlay != null) {
      _feedback = OverlayEntry(builder: (_) => _Feedback(drag: _drag));
      overlay.insert(_feedback!);
    }
    setState(() {});
  }

  void _onUp(PointerUpEvent e) {
    if (e.pointer != _pointer) return;
    final was = _dragging;
    _reset();
    if (!was) return;
    final kind = _drag.end();
    final d = widget.row;
    if (kind == null || d == null) return;
    unawaited(widget.state.setTermAdopt(widget.device, d.id, on: kind == AdoptDropKind.host));
  }

  void _onCancel(PointerCancelEvent e) {
    if (e.pointer != _pointer) return;
    final was = _dragging;
    _reset();
    if (was) _drag.end();
  }

  void _reset() {
    _pointer = null;
    _gaveUp = false;
    _held = false;
    _hold?.cancel();
    _hold = null;
    _feedback?.remove();
    _feedback = null;
    if (_dragging) {
      _dragging = false;
      if (mounted) setState(() {});
    }
  }

  @override
  void dispose() {
    _hold?.cancel();
    _feedback?.remove();
    _feedback = null;
    if (_dragging) _drag.end();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    _card.deferMenu = adoptDraggable(widget.state, widget.device, widget.row);
    return Listener(
      onPointerDown: _onDown,
      onPointerMove: _onMove,
      onPointerUp: _onUp,
      onPointerCancel: _onCancel,
      child: CardHoldScope(
        hold: _card,
        child: _dragging ? Opacity(opacity: .4, child: widget.child) : widget.child,
      ),
    );
  }
}

/// What follows the pointer: the terminal's name on a small card.
class _Feedback extends StatelessWidget {
  const _Feedback({required this.drag});
  final AdoptDrag drag;

  @override
  Widget build(BuildContext context) {
    final at = drag.at, d = drag.data;
    if (at == null || d == null) return const SizedBox.shrink();
    final t = RappTokens.of(context);
    return Positioned(
      left: at.dx + 8,
      top: at.dy + 8,
      child: IgnorePointer(
        child: Material(
          key: const Key('adopt-drag-feedback'),
          color: t.bg,
          elevation: 4,
          borderRadius: BorderRadius.circular(t.r),
          child: Container(
            constraints: const BoxConstraints(maxWidth: 240),
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(
              border: Border.all(color: t.accent),
              borderRadius: BorderRadius.circular(t.r),
            ),
            child: Text(
              d.name,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(color: t.text),
            ),
          ),
        ),
      ),
    );
  }
}

/// Where a dragged terminal of [device] can be let go: its Host card ([AdoptDropKind.host], 「放到这里交给 Host」) or its
/// 「终端」 card ([AdoptDropKind.back], 「放到这里收回」). While a card it takes is picked up it is outlined in the accent
/// colour with its words; under the pointer the words go solid. Keyed `adopt-drop-<device>` / `adopt-back-<device>`
/// (the words) while it is lit.
class AdoptDropTarget extends StatefulWidget {
  const AdoptDropTarget({
    super.key,
    required this.state,
    required this.device,
    required this.kind,
    required this.child,
  });
  final MainState state;
  final String device;
  final AdoptDropKind kind;
  final Widget child;

  /// Made outside a widget, in the app's language.
  static String get hostWords => lookupUiAL10n(currentLanguage.locale).adoptDragToHost;
  static String get backWords => lookupUiAL10n(currentLanguage.locale).adoptDragBack;

  @override
  State<AdoptDropTarget> createState() => _AdoptDropTargetState();
}

class _AdoptDropTargetState extends State<AdoptDropTarget> {
  final _key = GlobalKey();
  late _Target _target;
  late AdoptDrag _drag;

  @override
  void initState() {
    super.initState();
    _drag = widget.state.adoptDrag;
    _target = _Target(widget.device, widget.kind, _key);
    _drag._add(_target);
  }

  @override
  void didUpdateWidget(AdoptDropTarget old) {
    super.didUpdateWidget(old);
    if (old.device != widget.device || old.kind != widget.kind || !identical(old.state, widget.state)) {
      _drag._remove(_target);
      _drag = widget.state.adoptDrag;
      _target = _Target(widget.device, widget.kind, _key);
      _drag._add(_target);
    }
  }

  @override
  void dispose() {
    _drag._remove(_target);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _drag,
    child: KeyedSubtree(key: _key, child: widget.child),
    builder: (context, child) {
      // One shape lit or not: the card keeps its place in the tree (it holds a GlobalKey).
      final on = _drag.lit(widget.device, widget.kind);
      final t = RappTokens.of(context);
      final over = on && _drag.over(widget.device, widget.kind);
      final host = widget.kind == AdoptDropKind.host;
      final style = (Theme.of(context).textTheme.labelSmall ?? const TextStyle(fontSize: 11)).copyWith(
        color: over ? t.bg : t.accent,
        fontWeight: FontWeight.w600,
        height: 1.3,
      );
      return Stack(
        fit: StackFit.passthrough,
        clipBehavior: Clip.none,
        children: [
          // No hover hint pops up over a card something is dragged onto.
          TooltipVisibility(visible: !on, child: child!),
          if (on) ...[
            Positioned.fill(
              child: IgnorePointer(
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    color: over ? t.accent.withValues(alpha: .12) : null,
                    border: Border.all(color: t.accent, width: over ? 3 : 2),
                    borderRadius: BorderRadius.circular(t.r),
                  ),
                ),
              ),
            ),
            // Across the card's bottom edge, in the middle: clear of its 「⋯」 and of what it says.
            Positioned(
              left: 0,
              right: 0,
              bottom: -9,
              child: IgnorePointer(
                child: Center(
                  child: Container(
                    key: Key('${host ? 'adopt-drop' : 'adopt-back'}-${widget.device}'),
                    padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                    decoration: BoxDecoration(
                      color: over ? t.accent : t.bg,
                      border: Border.all(color: t.accent),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Text(host ? AdoptDropTarget.hostWords : AdoptDropTarget.backWords, style: style),
                  ),
                ),
              ),
            ),
          ],
        ],
      );
    },
  );
}
