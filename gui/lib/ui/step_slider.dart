import 'package:flutter/material.dart';

import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import 'tokens.dart';

/// A flat 5-step slider row: name (and its English), the track, and the word for the current step.
/// Tap jumps to the nearest stop; a drag follows the finger and snaps, reporting once, on release.
class StepSlider extends StatefulWidget {
  const StepSlider({
    super.key,
    required this.label,
    required this.en,
    required this.index,
    required this.word,
    this.custom = false,
    this.unset = false,
    this.detail,
    this.height = 48,
    this.labelWidth = 140,
    this.wordWidth = 110,
    this.onChanged,
  });
  final String label, en, word;

  /// 0..4
  final int index;

  /// The value is the owner's own, not one of the five stops: the word gets 「（自定）」.
  final bool custom;

  /// Not set yet (the soul matrix's 未设): the knob sits faded on the middle stop and the word is 「未设」; any tap sets it.
  final bool unset;

  /// The whole sentence of this stop, floated up while the slider is held (and on hover); none: nothing floats.
  final String? detail;

  /// The row's height: 48 (the touch size) unless the page is short of room.
  final double height;

  /// The name's column and the word's: narrower on a phone, where the track would be left too short.
  final double labelWidth, wordWidth;
  final ValueChanged<int>? onChanged;

  @override
  State<StepSlider> createState() => _StepSliderState();
}

class _StepSliderState extends State<StepSlider> {
  static const _inset = 8.0;
  double? _drag; // 0..1 while dragging

  double _frac(double dx, double width) => ((dx - _inset) / (width - 2 * _inset)).clamp(0.0, 1.0);
  int _stop(double f) => (f * 4).round();

  void _set(int i) {
    if (i != widget.index || widget.unset) widget.onChanged?.call(i);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final text = Theme.of(context).textTheme;
    final enabled = widget.onChanged != null;
    final shown = _drag ?? widget.index / 4;
    final words = context.uiMWords;
    final word = widget.unset ? words.stepSliderUnset : (widget.custom ? words.stepSliderCustom(widget.word) : widget.word);
    final h = widget.height;
    return Semantics(
      slider: true,
      value: word,
      increasedValue: word,
      decreasedValue: word,
      // Unset, either way first sets the stop the knob sits on.
      onIncrease: enabled && (widget.unset || widget.index < 4) ? () => widget.onChanged!(widget.unset ? widget.index : widget.index + 1) : null,
      onDecrease: enabled && (widget.unset || widget.index > 0) ? () => widget.onChanged!(widget.unset ? widget.index : widget.index - 1) : null,
      excludeSemantics: true,
      child: SizedBox(
        height: h,
        child: Row(children: [
          SizedBox(
            width: widget.labelWidth,
            child: Column(mainAxisAlignment: MainAxisAlignment.center, crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(widget.label, maxLines: 1, overflow: TextOverflow.ellipsis, style: text.bodyLarge?.copyWith(color: t.text)),
              Text(
                widget.en,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(fontFamily: t.mono, fontFamilyFallback: t.monoFallback, fontSize: 12, color: t.muted),
              ),
            ]),
          ),
          Expanded(
            child: LayoutBuilder(builder: (context, box) {
              final w = box.maxWidth;
              final track = GestureDetector(
                key: const Key('step-track'),
                behavior: HitTestBehavior.opaque,
                onTapUp: enabled ? (d) => _set(_stop(_frac(d.localPosition.dx, w))) : null,
                onHorizontalDragStart: enabled ? (d) => setState(() => _drag = _frac(d.localPosition.dx, w)) : null,
                onHorizontalDragUpdate: enabled ? (d) => setState(() => _drag = _frac(d.localPosition.dx, w)) : null,
                onHorizontalDragEnd: enabled
                    ? (_) {
                        final i = _stop(_drag ?? shown);
                        setState(() => _drag = null);
                        _set(i);
                      }
                    : null,
                onHorizontalDragCancel: enabled ? () => setState(() => _drag = null) : null,
                child: CustomPaint(size: Size(w, h), painter: _TrackPainter(t, shown, enabled, faded: widget.unset && _drag == null)),
              );
              final detail = widget.detail;
              return detail == null
                  ? track
                  : Tooltip(message: detail, triggerMode: TooltipTriggerMode.longPress, preferBelow: false, child: track);
            }),
          ),
          const SizedBox(width: 18),
          SizedBox(
            width: widget.wordWidth,
            child: Text(word, maxLines: 1, overflow: TextOverflow.ellipsis, textAlign: TextAlign.right, style: text.bodyLarge?.copyWith(color: t.on)),
          ),
        ]),
      ),
    );
  }
}

/// What an unset slider says on the right.
String get unsetWord => uiMNow.stepSliderUnset;

class _TrackPainter extends CustomPainter {
  const _TrackPainter(this.t, this.frac, this.enabled, {this.faded = false});
  final RappTokens t;
  final double frac;
  final bool enabled;

  /// Not set: the knob and the filled part faded.
  final bool faded;

  @override
  void paint(Canvas c, Size s) {
    const inset = _StepSliderState._inset;
    final y = s.height / 2;
    final x0 = inset, x1 = s.width - inset;
    final x = x0 + (x1 - x0) * frac;
    final solid = enabled ? t.on : t.muted;
    // Paper draws nothing see-through: an unset knob is in the grey instead (the word says 未设).
    final on = faded ? (t.eink ? t.muted : solid.withValues(alpha: solid.a * .35)) : solid;
    c.drawLine(Offset(x0, y), Offset(x1, y), Paint()..color = t.line..strokeWidth = 8..strokeCap = StrokeCap.round);
    c.drawLine(Offset(x0, y), Offset(x, y), Paint()..color = on..strokeWidth = 8..strokeCap = StrokeCap.round);
    for (var i = 0; i < 5; i++) {
      final sx = x0 + (x1 - x0) * i / 4;
      c.drawCircle(Offset(sx, y), 4.5, Paint()..color = sx <= x + .5 ? on : t.line);
    }
    // knob: flat ring, outer diameter 28, stroke 5, centre in the background colour
    c.drawCircle(Offset(x, y), 14, Paint()..color = t.bg);
    c.drawCircle(Offset(x, y), 11.5, Paint()..color = on..style = PaintingStyle.stroke..strokeWidth = 5);
  }

  @override
  bool shouldRepaint(covariant _TrackPainter o) => o.t != t || o.frac != frac || o.enabled != enabled || o.faded != faded;
}
