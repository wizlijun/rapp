// SF-261213-10: what Paper must not draw, checked on a pumped widget tree. Paper is for colour e-ink: nothing
// see-through, no shadow, no gradient, no frame or rule under 2 px, words only in black, the dark grey, the four
// colours or white, colour words bold, no text glow, nothing elevated.
//
// What it walks: every render object under the root (RenderDecoratedBox for decorations and borders,
// RenderPhysicalModel / RenderPhysicalShape for elevation, RenderOpacity / RenderAnimatedOpacity for opacity,
// RenderParagraph and RenderEditable for words), and the ColoredBox and Divider widgets. What it cannot see:
// what a CustomPainter draws on its own canvas (checked by reading the code instead).
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/tokens.dart';

String _hex(Color c) => '#${c.toARGB32().toRadixString(16).padLeft(8, '0').toUpperCase()}';

bool _seeThrough(Color c) => c.a > 0 && c.a < 1;

const _iconFonts = {'MaterialIcons', 'CupertinoIcons'};

/// Everything in the tree Paper does not allow, one line each with where it is; empty when it is all right.
List<String> paperAudit(WidgetTester tester) {
  final out = <String>[];
  String at(Object o) {
    final s = o.toString();
    return s.length > 90 ? '${s.substring(0, 90)}…' : s;
  }

  void words(TextStyle? s, String text, Object where, {bool icon = false}) {
    if (s == null || text.trim().isEmpty) return;
    final c = s.color;
    if (c != null && c.a > 0) {
      if (_seeThrough(c)) out.add('see-through words ${_hex(c)} "$text" in ${at(where)}');
      final solid = c.withValues(alpha: 1);
      if (!paperWords.contains(solid)) out.add('words in ${_hex(c)} (not a Paper colour) "$text" in ${at(where)}');
      final w = s.fontWeight ?? FontWeight.normal;
      if (!icon && paperColours.contains(solid) && w.value < 600) {
        out.add('colour words not bold (${w.value}) ${_hex(c)} "$text" in ${at(where)}');
      }
    }
    if ((s.shadows ?? const []).isNotEmpty) out.add('text shadow on "$text" in ${at(where)}');
    final bg = s.background?.color ?? s.backgroundColor;
    if (bg != null && _seeThrough(bg)) out.add('see-through text ground ${_hex(bg)} "$text"');
  }

  void span(InlineSpan sp, TextStyle? inherited, Object where) {
    if (sp is TextSpan) {
      final s = inherited?.merge(sp.style) ?? sp.style;
      final icon = _iconFonts.contains(s?.fontFamily);
      if (sp.text != null) words(s, sp.text!, where, icon: icon);
      for (final c in sp.children ?? const <InlineSpan>[]) {
        span(c, s, where);
      }
    }
  }

  void border(BoxBorder? b, Object where) {
    if (b is Border) {
      for (final (name, side) in [('top', b.top), ('right', b.right), ('bottom', b.bottom), ('left', b.left)]) {
        if (side.style == BorderStyle.none || side.color.a == 0 || side.width == 0) continue;
        if (_seeThrough(side.color)) out.add('see-through border ${_hex(side.color)} in ${at(where)}');
        if (side.width < 2) out.add('$name border ${side.width} px (< 2) in ${at(where)}');
      }
    } else if (b is BorderDirectional) {
      for (final side in [b.top, b.start, b.bottom, b.end]) {
        if (side.style == BorderStyle.none || side.color.a == 0 || side.width == 0) continue;
        if (_seeThrough(side.color)) out.add('see-through border ${_hex(side.color)} in ${at(where)}');
        if (side.width < 2) out.add('border ${side.width} px (< 2) in ${at(where)}');
      }
    }
  }

  void decoration(Decoration d, Object where) {
    if (d is BoxDecoration) {
      if (d.gradient != null) out.add('gradient in ${at(where)}');
      if ((d.boxShadow ?? const []).isNotEmpty) out.add('shadow in ${at(where)}');
      final c = d.color;
      if (c != null && _seeThrough(c)) out.add('see-through fill ${_hex(c)} in ${at(where)}');
      border(d.border, where);
    } else if (d is ShapeDecoration) {
      if (d.gradient != null) out.add('gradient in ${at(where)}');
      if ((d.shadows ?? const []).isNotEmpty) out.add('shadow in ${at(where)}');
      final c = d.color;
      if (c != null && _seeThrough(c)) out.add('see-through fill ${_hex(c)} in ${at(where)}');
      final s = d.shape;
      if (s is OutlinedBorder && s.side.style != BorderStyle.none && s.side.color.a > 0 && s.side.width > 0 && s.side.width < 2) {
        out.add('shape border ${s.side.width} px (< 2) in ${at(where)}');
      }
    }
  }

  void visit(RenderObject r) {
    if (r is RenderDecoratedBox) decoration(r.decoration, r);
    if (r is RenderPhysicalModel) {
      if (r.elevation > 0) out.add('elevation ${r.elevation} in ${at(r)}');
      if (_seeThrough(r.color)) out.add('see-through surface ${_hex(r.color)} in ${at(r)}');
    }
    if (r is RenderPhysicalShape) {
      if (r.elevation > 0) out.add('elevation ${r.elevation} in ${at(r)}');
      if (_seeThrough(r.color)) out.add('see-through surface ${_hex(r.color)} in ${at(r)}');
    }
    if (r is RenderOpacity && r.opacity > 0 && r.opacity < 1) out.add('opacity ${r.opacity} in ${at(r)}');
    if (r is RenderAnimatedOpacity) {
      final o = r.opacity.value;
      if (o > 0 && o < 1) out.add('opacity $o in ${at(r)}');
    }
    if (r is RenderParagraph) span(r.text, null, r);
    if (r is RenderEditable) {
      final t = r.text;
      if (t != null) span(t, null, r);
    }
    r.visitChildren(visit);
  }

  final root = tester.binding.rootElement?.renderObject;
  if (root != null) visit(root);

  for (final e in find.byType(ColoredBox).evaluate()) {
    final c = (e.widget as ColoredBox).color;
    if (_seeThrough(c)) out.add('see-through ColoredBox ${_hex(c)} under ${at(e.widget)}');
  }
  for (final e in find.byWidgetPredicate((w) => w is Divider || w is VerticalDivider).evaluate()) {
    final theme = DividerTheme.of(e);
    final w = e.widget;
    final thick = (w is Divider ? w.thickness : (w as VerticalDivider).thickness) ?? theme.thickness ?? 1;
    if (thick < 2) out.add('divider $thick px (< 2)');
  }
  // One line per kind of fault and place is enough.
  return out.toSet().toList();
}
