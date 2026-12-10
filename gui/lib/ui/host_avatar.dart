import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import 'tokens.dart';

/// The Host's picture in a circle; without one ([bytes] null, or not a picture) a maze drawn from its id
/// ([id] ?? [name]) in the theme's own colour: the same Host always draws the same maze.
class HostAvatar extends StatelessWidget {
  const HostAvatar({super.key, required this.name, this.id, this.bytes, required this.size});
  final String name;

  /// The Host's device id, when the caller knows it: the maze's seed.
  final String? id;
  final Uint8List? bytes;
  final double size;

  @override
  Widget build(BuildContext context) {
    final maze = CustomPaint(painter: MazePainter(RappTokens.of(context), name, id ?? name), size: Size.square(size));
    final b = bytes;
    return SizedBox.square(
      dimension: size,
      child: b == null
          ? maze
          : ClipOval(
              child: Image.memory(b, width: size, height: size, fit: BoxFit.cover, gaplessPlayback: true, errorBuilder: (_, _, _) => maze),
            ),
    );
  }
}

/// How many rings the maze has at [size] px.
int mazeRings(double size) => size >= 100 ? 5 : (size >= 40 ? 4 : 2);

/// FNV-1a 32 of the UTF-8 bytes.
int _fnv(String s) {
  var h = 0x811c9dc5;
  for (final b in utf8.encode(s)) {
    h = ((h ^ b) * 0x01000193) & 0xffffffff;
  }
  return h;
}

/// xorshift32 seeded by the id's hash: the same id always draws the same picture.
class _Rng {
  _Rng(String id) : _s = _fnv(id) == 0 ? 1 : _fnv(id);
  int _s;
  int next() {
    _s ^= (_s << 13) & 0xffffffff;
    _s ^= _s >> 17;
    _s ^= (_s << 5) & 0xffffffff;
    _s &= 0xffffffff;
    return _s;
  }

  int i(int n) => next() % n;
  double d() => next() / 0x100000000;
  bool b() => next() & 1 == 1;
}

/// The default avatar: concentric broken rings with walls between them and a dot in the middle.
class MazePainter extends CustomPainter {
  const MazePainter(this.t, this.name, this.id);
  final RappTokens t;
  final String name, id;

  /// What the maze is drawn from.
  String get seed => id;

  /// Ink is for e-ink screens: crisp, no halo.
  bool get glows => t.on != const Color(0xFFFFFFFF);
  Color a(double alpha) => t.on.withValues(alpha: alpha);

  Paint line(double w, Color c) => Paint()
    ..style = PaintingStyle.stroke
    ..strokeWidth = w
    ..color = c
    ..strokeCap = StrokeCap.round
    ..strokeJoin = StrokeJoin.round;
  Paint fill(Color c) => Paint()..color = c;

  /// Draws [draw] twice: a soft halo (not on Ink), then the crisp line.
  void lit(Canvas c, double size, Paint p, void Function(Paint) draw) {
    if (glows) {
      draw(Paint()
        ..style = p.style
        ..strokeWidth = p.strokeWidth
        ..strokeCap = p.strokeCap
        ..strokeJoin = p.strokeJoin
        ..color = p.color.withValues(alpha: p.color.a * .55)
        ..maskFilter = MaskFilter.blur(BlurStyle.normal, (size / 40).clamp(.8, 3.0)));
    }
    draw(p);
  }

  @override
  void paint(Canvas c, Size s) {
    final z = s.width, r = z / 2, o = s.center(Offset.zero);
    final rng = _Rng(id);
    final small = z < 30;
    final rings = mazeRings(z);
    final w = small ? 1.3 : (z / 64).clamp(1.0, 2.0);
    final outer = r - w / 2 - (small ? .3 : z * .02);
    final inner = small ? r * .42 : r * .28;
    final step = rings == 1 ? 0.0 : (outer - inner) / (rings - 1);
    final radii = [for (var i = 0; i < rings; i++) outer - i * step];
    final opens = <List<double>>[];
    for (var i = 0; i < rings; i++) {
      final n = i == 0 || small ? 1 : 1 + rng.i(2);
      final first = rng.d() * 2 * math.pi;
      opens.add([for (var k = 0; k < n; k++) first + k * (math.pi * (.7 + rng.d() * .6))]);
    }
    for (var i = 0; i < rings; i++) {
      final rr = radii[i];
      final gap = (small ? 3.4 : step * 1.3) / rr; // the opening, about one corridor wide
      final cuts = [...opens[i]]..sort();
      final rect = Rect.fromCircle(center: o, radius: rr);
      final col = i == 0 ? a(small ? .8 : .6) : a(.9);
      for (var k = 0; k < cuts.length; k++) {
        final from = cuts[k] + gap / 2;
        final to = (k + 1 < cuts.length ? cuts[k + 1] : cuts[0] + 2 * math.pi) - gap / 2;
        if (to > from) lit(c, z, line(w, col), (p) => c.drawArc(rect, from, to - from, false, p));
      }
      // walls to the next ring in, at their own angles
      if (!small && i + 1 < rings) {
        for (var k = 0, n = 2 + rng.i(2); k < n; k++) {
          final ang = rng.d() * 2 * math.pi;
          final d = Offset(math.cos(ang), math.sin(ang));
          lit(c, z, line(w, a(.9)), (p) => c.drawLine(o + d * radii[i + 1], o + d * rr, p));
        }
      }
    }
    lit(c, z, fill(t.on), (p) => c.drawCircle(o, small ? 1.8 : (z * .045).clamp(2.0, 6.0), p));
  }

  @override
  bool shouldRepaint(covariant MazePainter o) => o.t != t || o.name != name || o.id != id;
}
