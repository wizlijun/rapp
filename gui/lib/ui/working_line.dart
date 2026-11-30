// 在干活的卡片 (card-working-line spec): a line flowing along the bottom of a card whose program is working. How it
// flows says how hard the device is pushed (余力 → [Strain]); how fast, how long it has been at it ([paceFor]).
import 'package:flutter/material.dart';

import '../hub_client.dart' show TermPs;
import 'tokens.dart';

/// How hard the device is pushed, from its 余力: 轻松 flows evenly, 使劲 lunges and catches its breath, 吃力 lunges
/// on a thicker line while the lamp pants.
enum Strain { easy, push, hard }

/// 余力 ≥ 50 轻松, 20–49 使劲, < 20 吃力; unknown counts as 使劲.
Strain strainFor(int? headroom) => switch (headroom) {
  null => Strain.push,
  >= 50 => Strain.easy,
  >= 20 => Strain.push,
  _ => Strain.hard,
};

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
WorkingLine? workingLineFor(TermPs? ps, {required bool up, int? headroom, required DateTime now}) {
  if (!up || ps == null || ps.state != 'working') return null;
  final p = ps.progress;
  return WorkingLine(
    strain: strainFor(headroom),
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
/// the program has no progress, and motion is not reduced; otherwise it stands still.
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

  // A new pace waits for the trip under way to end, so the segment never jumps.
  void _onStatus(AnimationStatus s) {
    if (s != AnimationStatus.completed || !_runs) return;
    _c.duration = widget.line.pace;
    _c.forward(from: 0);
  }

  bool get _runs => !_still && widget.line.progress == null;

  void _sync() {
    if (_runs && !_c.isAnimating) {
      _c.duration = widget.line.pace;
      _c.forward(from: 0);
    } else if (!_runs && _c.isAnimating) {
      _c.stop();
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
  double get segmentStart => _start(widget.line.strain, _c.value);

  static double _start(Strain s, double t) {
    final w = _segWidth(s);
    final p = s == Strain.easy ? t : strokeAt(t);
    return -w + p * (1 + w);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final l = widget.line;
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
          ),
        ),
      ),
    );
  }
}

class _LinePainter extends CustomPainter {
  _LinePainter({required this.anim, required this.color, required this.strain, this.progress, required this.still})
      : super(repaint: anim);
  final Animation<double> anim;
  final Color color;
  final Strain strain;
  final double? progress;
  final bool still;

  @override
  void paint(Canvas canvas, Size size) {
    final p = progress;
    if (p != null) {
      canvas.drawRect(Offset.zero & Size(size.width * p, size.height),
          Paint()..color = color.withValues(alpha: _opacity(strain)));
      return;
    }
    if (still) {
      canvas.drawRect(Offset.zero & size, Paint()..color = color.withValues(alpha: _stillOpacity));
      return;
    }
    final left = WorkingLineBarState._start(strain, anim.value) * size.width;
    final rect = Rect.fromLTWH(left, 0, _segWidth(strain) * size.width, size.height);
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
      old.color != color || old.strain != strain || old.progress != progress || old.still != still || old.anim != anim;
}

/// The lamp of a 吃力 card: it swells and settles, a breath every third of a trip ([pace]). Still under reduced
/// motion.
class PantingLamp extends StatefulWidget {
  const PantingLamp({super.key, required this.pace, required this.child});
  final Duration pace;
  final Widget child;

  @override
  State<PantingLamp> createState() => _PantingLampState();
}

class _PantingLampState extends State<PantingLamp> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(vsync: this, duration: widget.pace ~/ 3);
  var _still = false;

  void _sync() {
    if (_still) {
      _c.stop();
    } else if (!_c.isAnimating) {
      _c.repeat();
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
      if (!_still) _c.repeat();
    }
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
