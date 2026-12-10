import 'package:flutter/material.dart';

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
    this.onChanged,
  });
  final String label, en, word;

  /// 0..4
  final int index;

  /// The value is the owner's own, not one of the five stops: the word gets 「（自定）」.
  final bool custom;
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
    if (i != widget.index) widget.onChanged?.call(i);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final text = Theme.of(context).textTheme;
    final enabled = widget.onChanged != null;
    final shown = _drag ?? widget.index / 4;
    final word = widget.custom ? '${widget.word}（自定）' : widget.word;
    return Semantics(
      slider: true,
      value: widget.word,
      increasedValue: widget.word,
      decreasedValue: widget.word,
      onIncrease: enabled && widget.index < 4 ? () => widget.onChanged!(widget.index + 1) : null,
      onDecrease: enabled && widget.index > 0 ? () => widget.onChanged!(widget.index - 1) : null,
      excludeSemantics: true,
      child: SizedBox(
        height: 48,
        child: Row(children: [
          SizedBox(
            width: 140,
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
              return GestureDetector(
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
                child: CustomPaint(size: Size(w, 48), painter: _TrackPainter(t, shown, enabled)),
              );
            }),
          ),
          const SizedBox(width: 18),
          SizedBox(
            width: 110,
            child: Text(word, maxLines: 1, overflow: TextOverflow.ellipsis, textAlign: TextAlign.right, style: text.bodyLarge?.copyWith(color: t.on)),
          ),
        ]),
      ),
    );
  }
}

class _TrackPainter extends CustomPainter {
  const _TrackPainter(this.t, this.frac, this.enabled);
  final RappTokens t;
  final double frac;
  final bool enabled;

  @override
  void paint(Canvas c, Size s) {
    const inset = _StepSliderState._inset;
    final y = s.height / 2;
    final x0 = inset, x1 = s.width - inset;
    final x = x0 + (x1 - x0) * frac;
    final on = enabled ? t.on : t.muted;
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
  bool shouldRepaint(covariant _TrackPainter o) => o.t != t || o.frac != frac || o.enabled != enabled;
}
