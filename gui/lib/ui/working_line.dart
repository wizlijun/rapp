// 在干活的卡片 (card-working-line spec): a line flowing along the bottom of a card whose program is working. How it
// flows says how hard the device is pushed (余力 → [Strain]); how fast, how long it has been at it ([paceFor]).
import 'package:flutter/material.dart';

import '../hub_client.dart' show TermPs;
import 'tokens.dart';

/// How hard the device is pushed, from its 余力: 轻松 flows evenly, 使劲 lunges and catches its breath, 吃力 lunges
/// on a thicker line while the lamp pants.
enum Strain { easy, push, hard }

/// How far 余力 must clear a threshold before a device's strain changes, so a reading that hovers near it (every 5 s)
/// does not flip the line back and forth.
const strainBand = 5;

/// 余力 ≥ 50 轻松, 20–49 使劲, < 20 吃力; unknown counts as 使劲. With the strain it [was], 吃力 holds below 20 + [strainBand]
/// and 轻松 holds from 50 − [strainBand].
Strain strainFor(int? headroom, {Strain? was}) {
  if (headroom == null) return Strain.push;
  if (was == Strain.hard && headroom < 20 + strainBand) return Strain.hard;
  if (was == Strain.easy && headroom >= 50 - strainBand) return Strain.easy;
  return headroom >= 50 ? Strain.easy : (headroom >= 20 ? Strain.push : Strain.hard);
}

/// One trip of the line: the longer the program has worked ([since], Unix seconds; 0 unknown), the quicker.
Duration paceFor(int since, DateTime now) {
  final secs = since == 0 ? 0 : now.millisecondsSinceEpoch ~/ 1000 - since;
  if (secs >= 900) return const Duration(milliseconds: 1600);
  if (secs >= 120) return const Duration(milliseconds: 2200);
  return const Duration(milliseconds: 2800);
}

/// What a working card's line looks like.
@immutable
class WorkingLine {
  const WorkingLine({required this.strain, required this.pace, this.progress});
  final Strain strain;
  final Duration pace;

  /// 0–1 when the program says how far it is: a still fill that far; null: the line flows.
  final double? progress;

  @override
  bool operator ==(Object other) =>
      other is WorkingLine && other.strain == strain && other.pace == pace && other.progress == progress;

  @override
  int get hashCode => Object.hash(strain, pace, progress);

  @override
  String toString() => 'WorkingLine($strain, $pace, $progress)';
}

/// The line of a card whose program is [ps], or null when it is not working or the session is not [up].
WorkingLine? workingLineFor(TermPs? ps, {required bool up, Strain strain = Strain.push, required DateTime now}) {
  if (!up || ps == null || ps.state != 'working') return null;
  final p = ps.progress;
  return WorkingLine(
    strain: strain,
    pace: paceFor(ps.since, now),
    progress: p == null ? null : (p / 100).clamp(0.0, 1.0),
  );
}

double lineThickness(Strain s) => s == Strain.hard ? 3 : 2;

double _segWidth(Strain s) => switch (s) {
  Strain.easy => 0.30,
  Strain.push => 0.26,
  Strain.hard => 0.28,
};

double _opacity(Strain s) => switch (s) {
  Strain.easy => 0.55,
  Strain.push => 0.70,
  Strain.hard => 0.85,
};

const _stillOpacity = 0.35;

// A trip of three strokes: each lunges forward and falls back a little before the next.
const _lunge = Cubic(.2, .8, .3, 1);
const List<(double, double, Curve)> _strokeKeys = [
  (0, 0, _lunge),
  (0.22, 0.253, Curves.easeInOut),
  (0.30, 0.240, _lunge),
  (0.52, 0.502, Curves.easeInOut),
  (0.60, 0.484, _lunge),
  (0.82, 0.751, Curves.easeIn),
  (1, 1, Curves.linear),
];

/// How far along its path (0–1) a stroking segment is at [t] (0–1) of the trip.
double strokeAt(double t) {
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  for (var i = 0; i < _strokeKeys.length - 1; i++) {
    final (t0, p0, curve) = _strokeKeys[i];
    final (t1, p1, _) = _strokeKeys[i + 1];
    if (t <= t1) return p0 + (p1 - p0) * curve.transform((t - t0) / (t1 - t0));
  }
  return 1;
}

/// The line itself, as wide as its parent and [lineThickness] tall. It runs while it is on screen ([TickerMode]),
/// the program has no progress, and motion is not reduced; otherwise it stands still. While it runs, a new strain or
/// pace waits for the trip under way to end, so the segment never jumps.
class WorkingLineBar extends StatefulWidget {
  const WorkingLineBar(this.line, {super.key});
  final WorkingLine line;

  @override
  State<WorkingLineBar> createState() => WorkingLineBarState();
}

class WorkingLineBarState extends State<WorkingLineBar> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: widget.line.pace)
    ..addStatusListener(_onStatus);
  var _still = false;

  // The look of the trip under way.
  late WorkingLine _trip = widget.line;

  void _onStatus(AnimationStatus s) {
    if (s != AnimationStatus.completed || !_runs) return;
    setState(() => _trip = widget.line);
    _c.duration = _trip.pace;
    _c.forward(from: 0);
  }

  bool get _runs => !_still && widget.line.progress == null;

  void _sync() {
    if (_runs && !_c.isAnimating) {
      _trip = widget.line;
      _c.duration = _trip.pace;
      _c.forward(from: 0);
    } else if (!_runs) {
      _trip = widget.line;
      if (_c.isAnimating) _c.stop();
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _still = MediaQuery.disableAnimationsOf(context);
    _sync();
  }

  @override
  void didUpdateWidget(WorkingLineBar oldWidget) {
    super.didUpdateWidget(oldWidget);
    _sync();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  /// Where the flowing segment's left end is, as a share of the width (negative: still coming in).
  @visibleForTesting
  double get segmentStart => _start(_trip.strain, _c.value);

  static double _start(Strain s, double t) {
    final w = _segWidth(s);
    final p = s == Strain.easy ? t : strokeAt(t);
    return -w + p * (1 + w);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final l = _trip;
    return RepaintBoundary(
      child: SizedBox(
        key: const Key('working-line'),
        height: lineThickness(l.strain),
        width: double.infinity,
        child: CustomPaint(
          painter: _LinePainter(
            anim: _c,
            color: t.on,
            strain: l.strain,
            progress: l.progress,
            still: _still,
            solid: t.eink,
          ),
        ),
      ),
    );
  }
}

class _LinePainter extends CustomPainter {
  _LinePainter({
    required this.anim,
    required this.color,
    required this.strain,
    this.progress,
    required this.still,
    this.solid = false,
  }) : super(repaint: anim);
  final Animation<double> anim;
  final Color color;
  final Strain strain;
  final double? progress;
  final bool still;

  /// Paper: the line is drawn in its colour itself, never see-through or fading out (no gradient).
  final bool solid;

  Color _at(double alpha) => solid ? color : color.withValues(alpha: alpha);

  @override
  void paint(Canvas canvas, Size size) {
    final p = progress;
    if (p != null) {
      canvas.drawRect(Offset.zero & Size(size.width * p, size.height),
          Paint()..color = _at(_opacity(strain)));
      return;
    }
    if (still) {
      canvas.drawRect(Offset.zero & size, Paint()..color = _at(_stillOpacity));
      return;
    }
    final left = WorkingLineBarState._start(strain, anim.value) * size.width;
    final rect = Rect.fromLTWH(left, 0, _segWidth(strain) * size.width, size.height);
    if (solid) {
      canvas.drawRect(rect, Paint()..color = color);
      return;
    }
    final c = color.withValues(alpha: _opacity(strain));
    final clear = color.withValues(alpha: 0);
    canvas.drawRect(
      rect,
      Paint()
        ..shader = LinearGradient(colors: [clear, c, c, clear], stops: const [0, .35, .65, 1]).createShader(rect),
    );
  }

  @override
  bool shouldRepaint(_LinePainter old) =>
      old.color != color || old.strain != strain || old.progress != progress || old.still != still || old.solid != solid || old.anim != anim;
}

/// The lamp of a working card. While [active] (吃力) it swells and settles, a breath every third of a trip ([pace]);
/// turned off, it finishes the breath under way and holds still. It stays in the tree either way, so the lamp inside
/// is never rebuilt when the strain changes. Still under reduced motion.
class PantingLamp extends StatefulWidget {
  const PantingLamp({super.key, this.active = true, required this.pace, required this.child});
  final bool active;
  final Duration pace;
  final Widget child;

  @override
  State<PantingLamp> createState() => _PantingLampState();
}

class _PantingLampState extends State<PantingLamp> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: widget.pace ~/ 3);
  var _still = false;
  var _panting = false;

  void _sync() {
    if (_still) {
      _panting = false;
      _c.stop();
    } else if (widget.active && !_panting) {
      _panting = true;
      if (_c.value >= 1) _c.value = 0;
      _c.repeat();
    } else if (!widget.active && _panting) {
      _panting = false;
      _c.animateTo(1); // the rest of this breath; 1 is at rest
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _still = MediaQuery.disableAnimationsOf(context);
    _sync();
  }

  @override
  void didUpdateWidget(PantingLamp oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.pace != widget.pace) {
      _c.duration = widget.pace ~/ 3;
      if (_panting) _c.repeat();
    }
    _sync();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  static double _scale(double v) {
    const peak = 0.4, grow = 0.22;
    final up = v < peak ? v / peak : 1 - (v - peak) / (1 - peak);
    return 1 + grow * Curves.easeInOut.transform(up);
  }

  @override
  Widget build(BuildContext context) {
    if (_still) return widget.child;
    return RepaintBoundary(
      child: AnimatedBuilder(
        animation: _c,
        builder: (context, child) => Transform.scale(scale: _scale(_c.value), child: child),
        child: widget.child,
      ),
    );
  }
}
