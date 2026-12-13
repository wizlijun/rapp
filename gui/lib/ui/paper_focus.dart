// Paper's keyboard focus (SF-261213-15). Material shows where the keyboard is with a see-through wash, and Paper
// turns every see-through wash off (themeDataFor: focusColor transparent), so nothing showed it. This draws one solid
// 3 px black frame round whatever has the keyboard focus, over everything (pages, dialogs, menus, sheets), for every
// focusable thing at once: buttons, rows, cards, dropdowns, inputs without a frame of their own.
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';

import 'tokens.dart';

/// Puts the frame round the focused thing once the focus got there by a key (Tab, the arrows, a key that opened a
/// dialog); a click or a touch takes it away, as the focus is then where the pointer is. Only under Paper ([paperScope]).
class PaperFocusRing extends StatefulWidget {
  const PaperFocusRing({super.key, required this.child});
  final Widget child;

  /// The frame's width and colour: solid black, never see-through.
  static const width = 3.0;
  static const colour = paperBlack;

  /// Between the thing and the frame, so the frame does not lie on the thing's own 2 px line.
  static const gap = 1.0;

  static const ringKey = Key('paper-focus-ring');

  @override
  State<PaperFocusRing> createState() => _PaperFocusRingState();
}

/// Whether [focused] (a focus node's context) shows its focus itself: an input whose frame turns 3 px when focused
/// (Paper's inputDecorationTheme). A frame round it as well would be two.
bool paperFocusDrawnBy(BuildContext focused) {
  if (focused.findAncestorWidgetOfExactType<EditableText>() == null) return false;
  final deco = focused.findAncestorWidgetOfExactType<InputDecorator>()?.decoration;
  final border = deco?.focusedBorder ?? deco?.border;
  if (border == null) return false;
  final side = border.borderSide;
  return side.style != BorderStyle.none && side.width >= PaperFocusRing.width && side.color.a == 1;
}

class _PaperFocusRingState extends State<PaperFocusRing> {
  static final _live = <_PaperFocusRingState>{};
  static bool _hooked = false;

  /// The frame, in this widget's coordinates; null: none shown.
  Rect? _rect;

  /// The last thing the person did was a key, not a pointer.
  bool _lastWasKey = false;

  /// The focus got where it is by a key.
  bool _byKey = false;
  bool _measuring = false;

  @override
  void initState() {
    super.initState();
    FocusManager.instance.addListener(_focusMoved);
    HardwareKeyboard.instance.addHandler(_key);
    GestureBinding.instance.pointerRouter.addGlobalRoute(_pointer);
    _live.add(this);
    // The focused thing moves (a scroll, a resize, a reflow) without the focus moving: look again after each frame
    // while the frame is up. Persistent callbacks cannot be taken off, so one serves every ring there is.
    if (!_hooked) {
      _hooked = true;
      SchedulerBinding.instance.addPersistentFrameCallback((_) {
        for (final s in _live) {
          if (s._byKey) s._measureAfterFrame();
        }
      });
    }
  }

  @override
  void dispose() {
    _live.remove(this);
    FocusManager.instance.removeListener(_focusMoved);
    HardwareKeyboard.instance.removeHandler(_key);
    GestureBinding.instance.pointerRouter.removeGlobalRoute(_pointer);
    super.dispose();
  }

  bool _key(KeyEvent e) {
    if (e is! KeyUpEvent) _lastWasKey = true;
    return false;
  }

  void _pointer(PointerEvent e) {
    if (e is! PointerDownEvent) return;
    _lastWasKey = false;
    if (_byKey) {
      _byKey = false;
      _measureAfterFrame(frame: true);
    }
  }

  void _focusMoved() {
    _byKey = _lastWasKey;
    _measureAfterFrame(frame: true);
  }

  /// Measures once the frame is laid out; [frame]: ask for one (outside a frame).
  void _measureAfterFrame({bool frame = false}) {
    if (_measuring) return;
    _measuring = true;
    SchedulerBinding.instance.addPostFrameCallback((_) {
      _measuring = false;
      if (!mounted) return;
      final r = _byKey ? _ringRect() : null;
      if (r != _rect) setState(() => _rect = r);
    });
    if (frame) SchedulerBinding.instance.ensureVisualUpdate();
  }

  Rect? _ringRect() {
    final node = FocusManager.instance.primaryFocus;
    if (node == null || node is FocusScopeNode) return null;
    final focused = node.context;
    if (focused == null || !focused.mounted || paperFocusDrawnBy(focused)) return null;
    final box = focused.findRenderObject();
    final me = context.findRenderObject();
    if (box is! RenderBox || me is! RenderBox || !box.attached || !box.hasSize || !me.hasSize) return null;
    final rect = MatrixUtils.transformRect(box.getTransformTo(me), Offset.zero & box.size);
    if (rect.isEmpty) return null;
    return rect.inflate(PaperFocusRing.gap + PaperFocusRing.width);
  }

  @override
  Widget build(BuildContext context) {
    final r = _rect;
    return Stack(
      fit: StackFit.passthrough,
      alignment: Alignment.topLeft,
      clipBehavior: Clip.none,
      children: [
        widget.child,
        if (r != null)
          Positioned.fromRect(
            rect: r,
            child: const IgnorePointer(
              child: DecoratedBox(
                key: PaperFocusRing.ringKey,
                decoration: BoxDecoration(
                  border: Border.fromBorderSide(BorderSide(color: PaperFocusRing.colour, width: PaperFocusRing.width)),
                ),
              ),
            ),
          ),
      ],
    );
  }
}
