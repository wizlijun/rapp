// The canvas's boxes are see-through and their words readable, on every theme: the alphas are the ones in canvas.css,
// the colours the ones the app gives the page.
import 'dart:io';
import 'dart:math';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/ui/tokens.dart';

void main() {
  final css = File('pages/static/canvas.css').readAsStringSync();

  /// The last opacity a rule of exactly this selector (or a list with it) sets.
  double alpha(String selector) {
    double? found;
    for (final m in RegExp(r'^([^{}/\n]+)\{([^}]*)\}', multiLine: true).allMatches(css)) {
      if (!m[1]!.split(',').map((s) => s.trim()).contains(selector)) continue;
      final o = RegExp(r'opacity:\s*([\d.]+)').firstMatch(m[2]!);
      if (o != null) found = double.parse(o[1]!);
    }
    return found!;
  }

  double contrast(Color a, Color b) {
    final x = a.computeLuminance(), y = b.computeLuminance();
    return (max(x, y) + .05) / (min(x, y) + .05);
  }

  Color wash(Color c, double a, Color under) => Color.alphaBlend(c.withValues(alpha: a), under);

  test('no box on the canvas has a solid background', () {
    for (final s in ['.frame::before', '.card::before', '.card.live::before', '.tnode::before', '.fnode::before', '.lnode::before', '.lane.x::before']) {
      expect(alpha(s), inInclusiveRange(.05, .18), reason: s);
    }
    for (final s in ['.frame', '.card', '.card.live', '.card.live.blocked', '.tnode', '.lane.x']) {
      final rule = RegExp('^${RegExp.escape(s)} \\{([^}]*)\\}', multiLine: true).allMatches(css).map((m) => m[1]!).join();
      expect(rule, isNot(contains('background')), reason: s);
    }
  });

  test('what floats over the canvas (the zoom bar) is readable on its panel', () {
    Color hex(String s) => Color(0xFF000000 | int.parse(s.substring(1), radix: 16));
    for (final theme in RappTheme.values) {
      final c = canvasTheme(tokensFor(theme));
      for (final word in ['text', 'muted']) {
        expect(contrast(hex(c[word]!), hex(c['panel']!)), greaterThanOrEqualTo(4.5), reason: '${theme.name} $word');
      }
    }
  });

  for (final theme in RappTheme.values) {
    test('words are readable on every box: ${theme.name}', () {
      final t = tokensFor(theme);
      final frame = wash(t.on, alpha('.frame::before'), t.bg);
      final boxes = {
        'frame': frame,
        'note': wash(t.on, alpha('.tnode::before'), frame),
        'card': wash(t.on, alpha('.card::before'), frame),
        'live': wash(t.on, alpha('.card.live::before'), frame),
        'blocked': wash(t.attention, alpha('.card.live.blocked::before'), frame),
      };
      for (final b in boxes.entries) {
        expect(contrast(t.text, b.value), greaterThanOrEqualTo(4.5), reason: 'text on ${b.key}');
        expect(contrast(t.on, b.value), greaterThanOrEqualTo(4.5), reason: 'on on ${b.key}');
        expect(contrast(t.muted, b.value), greaterThanOrEqualTo(4.5), reason: 'muted on ${b.key}');
      }
      expect(contrast(t.attention, boxes['blocked']!), greaterThanOrEqualTo(4.5), reason: 'attention on blocked');
    });
  }
}
