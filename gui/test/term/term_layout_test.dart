import 'dart:typed_data';
import 'dart:ui';

import 'package:flutter/material.dart' show Colors;
import 'package:flutter/painting.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/term/sgr.dart';
import 'package:rapp/term/term_layout.dart';

Future<ByteData> render(int rune, {int w = 10, int h = 20}) async {
  final rec = PictureRecorder();
  final c = Canvas(rec);
  final ok = drawBoxChar(c, rune, Rect.fromLTWH(0, 0, w.toDouble(), h.toDouble()), Colors.white);
  expect(ok, isTrue);
  final img = await rec.endRecording().toImage(w, h);
  return (await img.toByteData())!;
}

bool lit(ByteData d, int x, int y, {int w = 10}) => d.getUint8((y * w + x) * 4 + 3) > 200;

void main() {
  test('a mixed row is laid out by column', () {
    final runs = layoutRow(parseRow('中文ab│x'));
    expect(runs.map((r) => (r.col, r.cols, r.text, r.kind)).toList(), [
      (0, 2, '中', GlyphKind.single),
      (2, 2, '文', GlyphKind.single),
      (4, 2, 'ab', GlyphKind.run),
      (6, 1, '│', GlyphKind.box),
      (7, 1, 'x', GlyphKind.run),
    ]);
  });
  test('a style change splits a run', () {
    expect(layoutRow(parseRow('ab\x1b[31mcd')).map((r) => r.text).toList(), ['ab', 'cd']);
  });
  test('metrics: width not rounded, height rounded up', () {
    final m = TermMetrics.measure(const TextStyle(fontSize: 13.3, fontFamily: 'Roboto'));
    expect(m.cellH, m.cellH.ceilToDouble());
    expect(m.cellW, greaterThan(0));
  });
  test('scaled metrics are exactly the base cells times z, at the font times z', () {
    // 13.3 is rounded up to a 14 high cell: measuring again at 13.3 x 2.5 would round up once more (34, not 35).
    final m = TermMetrics.measure(const TextStyle(fontSize: 13.3, fontFamily: 'Roboto'));
    expect(m.cellH, isNot(m.style.fontSize));
    final s = TermMetrics.scaled(m, 2.5);
    expect(s.cellW, m.cellW * 2.5);
    expect(s.cellH, m.cellH * 2.5);
    expect(s.style.fontSize, 13.3 * 2.5);
    expect(s.style.fontFamily, 'Roboto');
    expect(TermMetrics.measure(s.style).cellH, isNot(s.cellH));
  });
  test('gridScale fits the grid, up only when asked', () {
    expect(gridScale(w: 400, h: 200, gridW: 100, gridH: 100, up: true), 2);
    expect(gridScale(w: 400, h: 200, gridW: 100, gridH: 100, up: false), 1);
    expect(gridScale(w: 50, h: 200, gridW: 100, gridH: 100, up: false), 0.5);
    expect(gridScale(w: 0, h: 200, gridW: 100, gridH: 100, up: true), 1);
    expect(gridScale(w: 400, h: 0, gridW: 100, gridH: 100, up: true), 1);
    expect(gridScale(w: 400, h: 200, gridW: 0, gridH: 100, up: true), 1);
    expect(gridScale(w: 400, h: 200, gridW: 100, gridH: 0, up: true), 1);
  });
  testWidgets('box lines reach the cell edges', (t) async {
    await t.runAsync(() async {
      final h = await render(0x2500);
      expect(lit(h, 0, 10), isTrue);
      expect(lit(h, 9, 10), isTrue);
      expect(lit(h, 5, 0), isFalse);
      final v = await render(0x2502);
      expect(lit(v, 5, 0), isTrue);
      expect(lit(v, 5, 19), isTrue);
      expect(lit(v, 0, 10), isFalse);
      final corner = await render(0x250C);
      expect(lit(corner, 9, 10), isTrue);
      expect(lit(corner, 5, 19), isTrue);
      expect(lit(corner, 0, 10), isFalse);
      expect(lit(corner, 5, 0), isFalse);
      final dbl = await render(0x2550);
      expect(lit(dbl, 0, 9), isTrue);
      expect(lit(dbl, 9, 11), isTrue);
      expect(lit(dbl, 5, 10), isFalse);
    });
  });
  testWidgets('braille dots sit on a 2 x 4 grid', (t) async {
    await t.runAsync(() async {
      final one = await render(0x2801); // dot 1: top left
      expect(lit(one, 2, 2), isTrue);
      expect(lit(one, 7, 2), isFalse);
      expect(lit(one, 2, 17), isFalse);
      final all = await render(0x28FF);
      for (final (x, y) in [(2, 2), (7, 2), (2, 7), (7, 7), (2, 12), (7, 12), (2, 17), (7, 17)]) {
        expect(lit(all, x, y), isTrue, reason: '$x,$y');
      }
      expect(lit(all, 5, 10), isFalse);
      final blank = await render(0x2800);
      expect(lit(blank, 2, 2), isFalse);
    });
  });
  testWidgets('Powerline separators fill the cell edge to edge', (t) async {
    await t.runAsync(() async {
      final right = await render(0xE0B0);
      // The whole left edge, all but the antialiased tips.
      for (var y = 1; y <= 18; y++) {
        expect(lit(right, 0, y), isTrue, reason: '0,$y');
      }
      expect(lit(right, 8, 10), isTrue);
      expect(lit(right, 8, 2), isFalse);
      final left = await render(0xE0B2);
      expect(lit(left, 9, 1), isTrue);
      expect(lit(left, 9, 18), isTrue);
      expect(lit(left, 1, 10), isTrue);
      expect(lit(left, 1, 2), isFalse);
      final round = await render(0xE0B4);
      expect(lit(round, 2, 10), isTrue);
      expect(lit(round, 9, 1), isFalse);
      final lowerLeft = await render(0xE0B8);
      expect(lit(lowerLeft, 1, 18), isTrue);
      expect(lit(lowerLeft, 8, 2), isFalse);
    });
  });
  test('braille and Powerline separators are drawn, not set in the font', () {
    expect(layoutRow(parseRow('\u{E0B0}\u{E0A0}\u{2846}')).map((r) => r.kind).toList(),
        [GlyphKind.box, GlyphKind.single, GlyphKind.box]);
  });
  test('unknown box runes fall back to the font', () {
    expect(drawBoxChar(Canvas(PictureRecorder()), 0x2571, const Rect.fromLTWH(0, 0, 10, 20), Colors.white), isFalse);
  });
  test('every advertised rune is drawn', () {
    for (final r in [
      ...'─│┌┐└┘├┤┬┴┼━┃┏┓┗┛┣┫┳┻╋═║╔╗╚╝╠╣╦╩╬╭╮╯╰┄┆┈┊▀▄█▌▐░▒▓'.runes,
      for (var p = 0x2800; p <= 0x28FF; p++) p,
      for (var p = 0xE0B0; p <= 0xE0BF; p++) p,
    ]) {
      expect(drawBoxChar(Canvas(PictureRecorder()), r, const Rect.fromLTWH(0, 0, 10, 20), Colors.white), isTrue,
          reason: r.toRadixString(16));
    }
  });
}
