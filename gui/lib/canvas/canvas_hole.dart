// The place the canvas web view takes on Windows and Linux (canvas plan D, DD1, DD2): the web view is a native child
// window over Flutter, so Flutter only keeps the place clear and says, after each frame, where it is and whether the
// web view may show. It may not while a menu, a dialog or a sheet is over it (its route is not on top), under the app
// lock or its countdown ([NativeCover]), in a subtree with tickers off, or once the hole is gone.
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

import '../ui/native_cover.dart';
import '../ui/tokens.dart';

/// Where the web view goes in the window, whether it shows, and the colour under the page ([bg], `#rrggbb`).
@immutable
class CanvasFrame {
  const CanvasFrame({
    required this.x,
    required this.y,
    required this.width,
    required this.height,
    required this.shown,
    required this.bg,
  });
  final int x, y, width, height;
  final bool shown;
  final String bg;

  Map<String, Object?> toJson() => {'x': x, 'y': y, 'width': width, 'height': height, 'shown': shown, 'bg': bg};

  @override
  bool operator ==(Object other) =>
      other is CanvasFrame &&
      other.x == x &&
      other.y == y &&
      other.width == width &&
      other.height == height &&
      other.shown == shown &&
      other.bg == bg;

  @override
  int get hashCode => Object.hash(x, y, width, height, shown, bg);

  @override
  String toString() => 'CanvasFrame($x, $y, ${width}x$height, shown: $shown, bg: $bg)';
}

/// [r] (logical pixels in the window) as the native side takes it: physical pixels on Windows ([physical]), logical
/// on Linux. The edges are rounded first and the size is their difference, so two places side by side never differ
/// by a pixel.
CanvasFrame holeFrame(Rect r, {required double dpr, required bool physical, required bool shown, required String bg}) {
  final k = physical ? dpr : 1.0;
  final left = (r.left * k).round(), top = (r.top * k).round();
  final right = (r.right * k).round(), bottom = (r.bottom * k).round();
  return CanvasFrame(x: left, y: top, width: right - left, height: bottom - top, shown: shown, bg: bg);
}

/// The web view may show: nothing is over it, and it has room.
bool holeShown({required bool routeCurrent, required bool tickerOn, required bool covered, required Size size}) =>
    routeCurrent && tickerOn && !covered && size.width >= 1 && size.height >= 1;

String _hex(Color c) => '#${(c.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0')}';

class CanvasHole extends StatefulWidget {
  const CanvasHole({super.key, required this.onFrame});

  /// Called after a frame when where the web view goes, or whether it shows, has changed.
  final ValueChanged<CanvasFrame> onFrame;

  @override
  State<CanvasHole> createState() => _CanvasHoleState();
}

class _CanvasHoleState extends State<CanvasHole> {
  CanvasFrame? _last;

  @override
  void initState() {
    super.initState();
    _next();
  }

  /// After the coming frame; it asks for no frame of its own.
  void _next() => WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        _report();
        _next();
      });

  void _report() {
    final box = context.findRenderObject();
    if (box is! RenderBox || !box.hasSize || !box.attached) return;
    final f = holeFrame(
      box.localToGlobal(Offset.zero) & box.size,
      dpr: View.of(context).devicePixelRatio,
      physical: defaultTargetPlatform == TargetPlatform.windows,
      shown: holeShown(
        routeCurrent: ModalRoute.of(context)?.isCurrent ?? true,
        tickerOn: TickerMode.valuesOf(context).enabled,
        covered: NativeCover.of(context),
        size: box.size,
      ),
      bg: _hex(RappTokens.of(context).bg),
    );
    if (f == _last) return;
    _last = f;
    widget.onFrame(f);
  }

  @override
  void dispose() {
    final last = _last;
    if (last != null && last.shown) {
      widget.onFrame(CanvasFrame(
          x: last.x, y: last.y, width: last.width, height: last.height, shown: false, bg: last.bg));
    }
    super.dispose();
  }

  @override
  /// Takes all the room it is given, as the platform views do on the other systems.
  Widget build(BuildContext context) => SizedBox.expand(child: ColoredBox(color: RappTokens.of(context).bg));
}
