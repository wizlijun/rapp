// Layout geometry: cell rectangles and drag dividers (design §6). Pure Dart, no widgets.
import 'dart:ui';

import 'layout_model.dart';

/// A draggable divider. [path] is the 0=a / 1=b path from the root to the Split,
/// the same one `Layout.setRatio` takes. [span] is the visible gap strip;
/// [hit] is the touch target, 4 px each side of the divider's centre line. [box] is the whole split's rect: the
/// ratio is the centre line's place along it.
class LayoutDivider {
  const LayoutDivider(this.path, this.dir, this.hit, this.span, this.box);
  final List<int> path;
  final SplitDir dir;
  final Rect hit, span, box;
}

const _hitHalf = 4.0;

/// Rect of each cell number inside [size]. The divider centre sits at ratio * length.
Map<int, Rect> cellRects(LayoutNode root, Size size, {double gap = 4}) {
  final out = <int, Rect>{};
  _walk(root, Offset.zero & size, gap, const [], (n, r) => out[n] = r, null);
  return out;
}

List<LayoutDivider> dividers(LayoutNode root, Size size, {double gap = 4}) {
  final out = <LayoutDivider>[];
  _walk(root, Offset.zero & size, gap, const [], null, out.add);
  return out;
}

bool narrowStage(Size s) => s.width < 600 || s.height < 480;

void _walk(LayoutNode node, Rect r, double gap, List<int> path, void Function(int, Rect)? onCell,
    void Function(LayoutDivider)? onDivider) {
  switch (node) {
    case Cell():
      onCell?.call(node.n, r);
    case Split():
      final h = gap / 2;
      final Rect a, b, span, hit;
      if (node.dir == SplitDir.row) {
        final x = r.left + r.width * node.ratio;
        a = Rect.fromLTRB(r.left, r.top, x - h, r.bottom);
        b = Rect.fromLTRB(x + h, r.top, r.right, r.bottom);
        span = Rect.fromLTRB(x - h, r.top, x + h, r.bottom);
        hit = Rect.fromLTRB(x - _hitHalf, r.top, x + _hitHalf, r.bottom);
      } else {
        final y = r.top + r.height * node.ratio;
        a = Rect.fromLTRB(r.left, r.top, r.right, y - h);
        b = Rect.fromLTRB(r.left, y + h, r.right, r.bottom);
        span = Rect.fromLTRB(r.left, y - h, r.right, y + h);
        hit = Rect.fromLTRB(r.left, y - _hitHalf, r.right, y + _hitHalf);
      }
      onDivider?.call(LayoutDivider(path, node.dir, hit, span, r));
      _walk(node.a, a, gap, [...path, 0], onCell, onDivider);
      _walk(node.b, b, gap, [...path, 1], onCell, onDivider);
  }
}
