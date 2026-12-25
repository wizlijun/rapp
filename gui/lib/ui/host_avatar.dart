import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../host_profile_model.dart' show HostProfilesScope;
import 'lamp.dart';
import 'tokens.dart';
import 'working_line.dart' show PantingLamp, Strain, WorkingLine;

/// The avatar's size on a Host card (host-card spec §4) and in the device menu: its own maze ([MazePainter]).
const hostCardAvatarSize = 22.0;

/// The Host's picture in a circle; without one ([bytes] null, or not a picture) a maze drawn from its id
/// ([id] ?? [name]) in the theme's own colour: the same Host always draws the same maze.
///
/// With a [lamp] (the Host card) the card's status lamp goes into the avatar: a 6 one in the maze's middle, in place
/// of its own dot (空闲 there a dim solid dot, not the ring, which would read as one more ring of the maze); on a
/// picture a 7 one at the bottom right, ringed in the card's ground. With [working] at 吃力 it pants, as on any card.
class HostAvatar extends StatelessWidget {
  const HostAvatar({super.key, required this.name, this.id, this.bytes, required this.size, this.lamp, this.working});
  final String name;
  final Lamp? lamp;
  final WorkingLine? working;

  /// The Host's device id, when the caller knows it: the maze's seed.
  final String? id;
  final Uint8List? bytes;
  final double size;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final k = lamp;
    final maze = CustomPaint(painter: MazePainter(t, name, id ?? name, dot: k == null), size: Size.square(size));
    final b = bytes;
    if (k != null) {
      return SizedBox.square(
        dimension: size,
        child: b == null
            ? Stack(alignment: Alignment.center, children: [maze, _lamp(t, k, inMaze: true)])
            : Stack(clipBehavior: Clip.none, children: [
                _picture(b, maze),
                Positioned(
                  right: -3,
                  bottom: -3,
                  child: DecoratedBox(
                    key: const Key('host-avatar-lamp-ring'),
                    decoration: BoxDecoration(shape: BoxShape.circle, color: Color.alphaBlend(t.panel.first, t.bg)),
                    child: Padding(padding: const EdgeInsets.all(1.5), child: _lamp(t, k, inMaze: false)),
                  ),
                ),
              ]),
      );
    }
    return SizedBox.square(
      dimension: size,
      child: b == null ? maze : _picture(b, maze),
    );
  }

  Widget _picture(Uint8List b, Widget maze) =>
      ClipOval(child: Image.memory(b, width: size, height: size, fit: BoxFit.cover, gaplessPlayback: true, errorBuilder: (_, _, _) => maze));

  Widget _lamp(RappTokens t, Lamp k, {required bool inMaze}) {
    final lampSize = inMaze ? 6.0 : 7.0;
    Widget l = inMaze && k == Lamp.idle
        // As big as [StatusLamp]'s box, so it sits where the lamp would.
        ? SizedBox.square(
            dimension: lampSize * 1.3,
            child: Center(
              child: Container(
                key: const Key('host-avatar-idle'),
                width: lampSize * .8,
                height: lampSize * .8,
                decoration: BoxDecoration(shape: BoxShape.circle, color: t.eink ? t.muted : t.on.withValues(alpha: .4)),
              ),
            ),
          )
        : StatusLamp(k, size: lampSize);
    final w = working;
    if (w != null) l = PantingLamp(active: w.strain == Strain.hard, pace: w.pace, child: l);
    return l;
  }
}

/// [HostAvatar] of device [id]'s Host with its picture from [HostProfilesScope] (asked for, at most every 10 minutes,
/// when it shows): the round table's and the chat list's avatars, the same picture as on the Host card.
class ProfileHostAvatar extends StatelessWidget {
  const ProfileHostAvatar({super.key, required this.name, required this.id, required this.size});
  final String name, id;
  final double size;

  @override
  Widget build(BuildContext context) {
    final profiles = HostProfilesScope.maybeOf(context);
    profiles?.touch(id);
    return HostAvatar(name: name, id: id, bytes: profiles?.avatarOf(id), size: size);
  }
}

bool _cardSize(double size) => (size - hostCardAvatarSize).abs() < .5;

/// How many rings the maze has at [size] px.
int mazeRings(double size) => _cardSize(size) ? 3 : (size >= 100 ? 5 : (size >= 40 ? 4 : 2));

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
  const MazePainter(this.t, this.name, this.id, {this.dot = true});
  final RappTokens t;
  final String name, id;

  /// The dot in the middle; false where the Host card's lamp takes its place.
  final bool dot;

  /// What the maze is drawn from.
  String get seed => id;

  /// The black-and-white theme (its [RappTokens.on] is white), Paper and a theme without glow (Bull) draw crisp
  /// lines, no halo.
  bool get glows => !t.eink && t.on != const Color(0xFFFFFFFF) && t.glow.isNotEmpty;

  /// [t.on] at [alpha]; solid in Paper.
  Color a(double alpha) => t.fade(t.on, alpha);

  /// A line [w] wide, never under [RappTokens.stroke] in Paper.
  double wide(double w) => t.eink ? math.max(t.stroke, w) : w;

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
    if (_cardSize(s.width)) return _paintCard(c, s);
    final z = s.width, r = z / 2, o = s.center(Offset.zero);
    final rng = _Rng(id);
    final small = z < 30;
    final rings = mazeRings(z);
    final w = wide(small ? 1.3 : (z / 64).clamp(1.0, 2.0));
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
    if (dot) lit(c, z, fill(t.on), (p) => c.drawCircle(o, small ? 1.8 : (z * .045).clamp(2.0, 6.0), p));
  }

  /// The [hostCardAvatarSize] maze (host-card spec §4): three thin rings, one opening each (the outer one's from the
  /// id, the middle one's across from it, the inner one's to a side), two short walls between the outer two rings and
  /// one between the inner two, away from the openings; the middle left clear (radius about 4.6) for the card's lamp.
  ///
  /// In Paper the lines are 2 wide and three rings do not fit apart in 22 px: the outer and the inner ring only, with
  /// one wall between them.
  void _paintCard(Canvas c, Size s) {
    final w = wide(1.0);
    const opening = 3.4; // along the ring
    final z = s.width, r = z / 2, o = s.center(Offset.zero);
    final rng = _Rng(id);
    final radii = [r - w / 2 - .2, r * .71, r * .48];
    double apart(double a, double b) {
      final d = (a - b) % (2 * math.pi);
      return math.min(d, 2 * math.pi - d);
    }

    final a0 = rng.d() * 2 * math.pi;
    final opens = [
      a0,
      a0 + math.pi + (rng.d() - .5) * .6,
      a0 + (rng.b() ? 1 : -1) * (math.pi / 2 + (rng.d() - .5) * .4),
    ];
    for (final i in t.eink ? const [0, 2] : const [0, 1, 2]) {
      final rr = radii[i];
      final gap = opening / rr;
      final col = i == 0 ? a(.75) : a(.95);
      lit(c, z, line(w, col), (p) => c.drawArc(Rect.fromCircle(center: o, radius: rr), opens[i] + gap / 2, 2 * math.pi - gap, false, p));
    }
    // A wall at [from], moved on until it is clear of the openings of the rings it joins.
    double wallAt(double from, List<double> avoid) {
      var ang = from;
      for (var k = 0; k < 12 && avoid.any((g) => apart(ang, g) < .7); k++) {
        ang += .5;
      }
      return ang;
    }

    // (angle, outer ring, inner ring)
    final walls = t.eink
        ? <(double, int, int)>[(wallAt(a0 + 1.0 + rng.d() * .5, [opens[0], opens[2]]), 0, 2)]
        : <(double, int, int)>[
            (wallAt(a0 + 1.0 + rng.d() * .5, [opens[0], opens[1]]), 0, 1),
            (wallAt(a0 - 1.9 - rng.d() * .5, [opens[0], opens[1]]), 0, 1),
            (wallAt(opens[1] + 1.4 + rng.d() * .5, [opens[1], opens[2]]), 1, 2),
          ];
    for (final (ang, out, inn) in walls) {
      final d = Offset(math.cos(ang), math.sin(ang));
      lit(c, z, line(w, a(.95)), (p) => c.drawLine(o + d * radii[inn], o + d * radii[out], p));
    }
    if (dot) lit(c, z, fill(t.on), (p) => c.drawCircle(o, 1.6, p));
  }

  @override
  bool shouldRepaint(covariant MazePainter o) => o.t != t || o.name != name || o.id != id || o.dot != dot;
}
