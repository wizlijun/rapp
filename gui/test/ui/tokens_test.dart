import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/term/term_palette.dart';
import 'package:rapp/ui/tokens.dart';

import 'platform_helpers.dart';

String _hex(Color c) => '#${c.toARGB32().toRadixString(16).padLeft(8, '0').substring(2).toUpperCase()}';

void main() {
  test('MATRIX token values match the design language table', () {
    final t = tokensFor(RappTheme.matrix);
    expect(t.bg, const Color(0xFF020A04));
    expect(t.panel, [const Color(0xFF041208)]);
    expect(t.line, const Color(0xFF176A33));
    expect(t.text, const Color(0xFF7DFF9E));
    expect(t.accent, const Color(0xFFF2FFF5));
    expect(t.accentInk, const Color(0xFF02240C));
    expect(t.tint, const Color.fromRGBO(125, 255, 158, .17));
    expect(t.r, 0);
    expect(t.monoBody, isTrue);
  });
  test('AVATAR panel and raise are vertical two-stop gradients', () {
    final t = tokensFor(RappTheme.avatar);
    expect(t.panel, [
      const Color.fromRGBO(255, 255, 255, .035),
      const Color.fromRGBO(255, 255, 255, .01),
    ]);
    expect(t.raise, [
      const Color.fromRGBO(150, 225, 255, .14),
      const Color.fromRGBO(150, 225, 255, .07),
    ]);
    expect(t.r, 4);
  });
  test('WESTWORLD values match the table', () {
    final w = tokensFor(RappTheme.westworld);
    expect(w.bg, const Color(0xFF070707));
    expect(w.text, const Color(0xFFF4F4F2));
    expect(w.accent, const Color(0xFFFF3B30));
    expect(w.r, 2);
  });
  // SF-261213-10: Ink is shown as Carbon; its saved value and every token stay; only Paper is new.
  test('Carbon (was Ink): every token as before Paper came', () {
    final w = tokensFor(RappTheme.westworld);
    expect(themeLabel(RappTheme.westworld), 'Carbon');
    expect(RappTheme.westworld.name, 'westworld');
    expect(w.bg, const Color(0xFF070707));
    expect(w.panel, [const Color(0xFF0E0E0E)]);
    expect(w.raise, [const Color(0xFF1A1A1A)]);
    expect(w.float, [const Color(0xFF0E0E0E)]);
    expect(w.line, const Color(0xFF3A3A3A));
    expect(w.text, const Color(0xFFF4F4F2));
    expect(w.muted, const Color(0xFFA3A3A0));
    expect(w.on, const Color(0xFFFFFFFF));
    expect(w.accent, const Color(0xFFFF3B30));
    expect(w.accentInk, const Color(0xFF1A0000));
    expect(w.tint, const Color.fromRGBO(255, 59, 48, .14));
    expect(w.warn, const Color(0xFFFF9F0A));
    expect(w.danger, const Color(0xFFFF453A));
    expect(w.r, 2);
    expect(w.glow, [BoxShadow(color: const Color(0xFFFFFFFF).withValues(alpha: .6), blurRadius: 8)]);
    expect(w.textGlow, isEmpty);
    expect(w.monoBody, isFalse);
    expect(w.labelSpacing, 0.12);
    expect(w.overviewArt, 'overview_westworld.png');
    // The new members change nothing here: no e-ink, 1 px lines, info and ok are the lamp colour, nothing faded.
    expect(w.eink, isFalse);
    expect(w.stroke, 1);
    expect([w.info, w.ok], [w.on, w.on]);
    expect(w.frame(), Border.all(color: w.line));
    expect(w.side(w.text), BorderSide(color: w.text));
    expect(w.fade(w.text, .5), w.text.withValues(alpha: .5));
    expect(w.shadows(w.glow), w.glow);
    expect([w.pickFill, w.pickInk], [w.tint, w.text]);
    expect(w.panelBox(), BoxDecoration(color: const Color(0xFF0E0E0E), borderRadius: BorderRadius.circular(2), border: Border.all(color: const Color(0xFF3A3A3A))));
  });

  test('Paper: the tokens, all opaque, no glow, 2 px lines', () {
    final p = tokensFor(RappTheme.paper);
    expect(themeLabel(RappTheme.paper), 'Paper');
    expect(RappTheme.paper.name, 'paper');
    expect(p.eink, isTrue);
    expect(p.stroke, 2);
    expect([p.bg, p.panel.single, p.raise.single, p.float.single, p.tint], List.filled(5, const Color(0xFFFFFFFF)));
    expect([p.text, p.line], [const Color(0xFF000000), const Color(0xFF000000)]);
    expect(p.muted, const Color(0xFF333333));
    expect([p.accent, p.danger, p.info, p.ok, p.on, p.warn], [paperRed, paperRed, paperBlue, paperGreen, paperGreen, paperOrange]);
    expect(p.accentInk, const Color(0xFFFFFFFF));
    expect(p.glow, isEmpty);
    expect(p.textGlow, isEmpty);
    expect(p.overviewArt, isNull); // SF-261213-12: no overview picture
    expect(p.overviewArtAsset, isNull);
    for (final c in [p.bg, p.line, p.text, p.muted, p.on, p.accent, p.accentInk, p.tint, p.warn, p.danger, p.info, p.ok, ...p.panel, ...p.raise, ...p.float]) {
      expect(c.a, 1.0, reason: _hex(c));
    }
    expect(p.panelBox().gradient, isNull);
    expect(p.panelBox().border, Border.all(color: p.line, width: 2));
    expect(p.fade(p.accent, .3), p.accent);
    expect(p.shadows(const [BoxShadow(blurRadius: 4)]), isEmpty);
    expect([p.pickFill, p.pickInk], [p.text, p.bg]);
  });

  // SF-261213-10 acceptance: every word colour on every ground it is drawn on. Colour words at least 6:1 (colour
  // e-ink washes colours out), black and the grey at least 4.5:1; white words on a solid block at least 6:1.
  test('Paper: contrast of every word colour on its ground', () {
    final p = tokensFor(RappTheme.paper);
    final grounds = {'bg': p.bg, 'panel': p.panel.single, 'raise': p.raise.single, 'float': p.float.single};
    final words = {'text': p.text, 'muted': p.muted, 'accent': p.accent, 'danger': p.danger, 'warn': p.warn, 'info': p.info, 'ok/on': p.ok};
    final rows = <String>[];
    for (final MapEntry(key: wn, value: w) in words.entries) {
      for (final MapEntry(key: gn, value: g) in grounds.entries) {
        final r = contrastRatio(w, g);
        final min = paperColours.contains(w) ? 6.0 : 4.5;
        rows.add('$wn ${_hex(w)} on $gn ${_hex(g)}: ${r.toStringAsFixed(2)}:1 (>= $min)');
        expect(r, greaterThanOrEqualTo(min), reason: rows.last);
      }
    }
    // White words on a solid block: the highlight (pickInk on pickFill), accentInk on accent, white on each colour.
    for (final (name, fg, bg) in [
      ('pickInk on pickFill', p.pickInk, p.pickFill),
      ('accentInk on accent', p.accentInk, p.accent),
      for (final c in paperColours) ('white on ${_hex(c)}', paperWhite, c),
    ]) {
      final r = contrastRatio(fg, bg);
      rows.add('$name: ${r.toStringAsFixed(2)}:1 (>= 6.0)');
      expect(r, greaterThanOrEqualTo(6.0), reason: rows.last);
    }
    // ignore: avoid_print
    print('Paper contrast\n${rows.join('\n')}');
  });

  test('Paper: the terminal palette is black, the grey and the four colours, each readable', () {
    final p = tokensFor(RappTheme.paper);
    final pal = termPaletteFor(RappTheme.paper, p);
    expect(pal.eink, isTrue);
    expect([pal.fg, pal.bg], [paperBlack, paperWhite]);
    expect(pal.base16.toSet(), {paperBlack, paperGrey, ...paperColours});
    for (var i = 0; i < 8; i++) {
      expect(pal.base16[i + 8], pal.base16[i], reason: 'bright $i is normal $i');
    }
    final rows = <String>[];
    for (var i = 0; i < 16; i++) {
      final c = pal.base16[i];
      final r = contrastRatio(c, pal.bg);
      rows.add('ansi $i ${_hex(c)}: ${r.toStringAsFixed(2)}:1');
      expect(r, greaterThanOrEqualTo(paperColours.contains(c) ? 6.0 : 4.5), reason: rows.last);
    }
    // The 256 table and truecolor as glyphs: darkened to 6:1 on the paper.
    for (var n = 16; n < 256; n++) {
      expect(contrastRatio(pal.glyph(pal.index(n)), pal.bg), greaterThanOrEqualTo(6.0), reason: 'index $n');
    }
    expect(contrastRatio(pal.glyph(const Color(0xFFFFFF00)), pal.bg), greaterThanOrEqualTo(6.0));
    // Black words on a dark ground turn white.
    expect(pal.onGround(paperBlack, paperBlue), paperWhite);
    expect(pal.onGround(paperBlack, paperWhite), paperBlack);
    // ignore: avoid_print
    print('Paper terminal\n${rows.join('\n')}');
    // The other themes' palettes are as they were: not e-ink, glyphs as given.
    for (final th in [RappTheme.avatar, RappTheme.matrix, RappTheme.westworld]) {
      final o = termPaletteFor(th, tokensFor(th));
      expect(o.eink, isFalse);
      expect(o.glyph(const Color(0xFFFFFF00)), const Color(0xFFFFFF00));
    }
  });

  test('Paper: themeData draws no shadow, no wash, no dimmed page, 2 px frames', () {
    final d = themeDataFor(RappTheme.paper, platform: TargetPlatform.macOS);
    final t = tokensFor(RappTheme.paper);
    expect(d.brightness, Brightness.light);
    expect(d.colorScheme.brightness, Brightness.light);
    expect(d.colorScheme.surfaceTint, Colors.transparent);
    for (final c in [d.colorScheme.surfaceContainerLowest, d.colorScheme.surfaceContainerLow, d.colorScheme.surfaceContainer,
        d.colorScheme.surfaceContainerHigh, d.colorScheme.surfaceContainerHighest]) {
      expect(c, t.bg);
    }
    expect([d.hoverColor, d.splashColor, d.highlightColor, d.focusColor, d.shadowColor], List.filled(5, Colors.transparent));
    expect(d.popupMenuTheme.elevation, 0);
    expect((d.popupMenuTheme.shape! as RoundedRectangleBorder).side.width, 2);
    expect(d.dialogTheme.elevation, 0);
    expect(d.dialogTheme.barrierColor, Colors.transparent);
    expect((d.dialogTheme.shape! as RoundedRectangleBorder).side, BorderSide(color: t.text, width: 2));
    expect(d.bottomSheetTheme.modalBarrierColor, Colors.transparent);
    expect(d.bottomSheetTheme.modalElevation, 0);
    expect(d.dividerTheme.thickness, 2);
    expect((d.inputDecorationTheme.enabledBorder! as OutlineInputBorder).borderSide.width, 2);
    expect(d.checkboxTheme.side!.width, 2);
    expect(d.switchTheme.trackOutlineWidth!.resolve({}), 2);
    // A choice that is on is a solid black block with white in it.
    expect(d.switchTheme.trackColor!.resolve({WidgetState.selected}), t.text);
    expect(d.checkboxTheme.fillColor!.resolve({WidgetState.selected}), t.text);
    expect(d.checkboxTheme.checkColor!.resolve({}), t.bg);
    expect(d.pageTransitionsTheme.builders[TargetPlatform.macOS].runtimeType.toString(), '_NoTransition');
    for (final s in [d.textTheme.bodyMedium, d.textTheme.titleMedium, d.textTheme.labelLarge]) {
      expect(s!.color, t.text);
      expect(s.shadows ?? const <Shadow>[], isEmpty);
    }
  });

  test('Paper asks for reduced motion and bold words; the other themes leave the screen as it is', () {
    const base = MediaQueryData();
    final p = paperMedia(base, RappTheme.paper);
    expect([p.disableAnimations, p.boldText], [true, true]);
    for (final th in [RappTheme.avatar, RappTheme.matrix, RappTheme.westworld]) {
      expect(paperMedia(base, th), base);
    }
  });

  testWidgets('BusyMark: the word 加载中 in Paper, the spinner elsewhere', (tester) async {
    for (final th in RappTheme.values) {
      await tester.pumpWidget(MaterialApp(theme: themeDataFor(th), home: const Scaffold(body: BusyMark(spinner: CircularProgressIndicator()))));
      await tester.pump(const Duration(seconds: 1)); // the theme change is animated
      expect(find.text(BusyMark.word), th == RappTheme.paper ? findsOneWidget : findsNothing, reason: '$th');
      expect(find.byType(CircularProgressIndicator), th == RappTheme.paper ? findsNothing : findsOneWidget, reason: '$th');
    }
  });

  test('every theme has an opaque bg, a lamp glow (not Paper), and sane flags', () {
    for (final th in RappTheme.values) {
      final t = tokensFor(th);
      expect(t.bg.a, 1.0, reason: '$th');
      expect(t.glow.isEmpty, th == RappTheme.paper, reason: '$th');
      expect(t.monoBody, th == RappTheme.matrix, reason: '$th');
      expect(
        t.textGlow.isNotEmpty,
        th == RappTheme.matrix,
        reason: '$th',
      );
      expect(
        t.labelSpacing,
        switch (th) {
          RappTheme.westworld || RappTheme.paper => 0.12,
          _ => 0.06,
        },
        reason: '$th',
      );
    }
  });
  test('themeDataFor puts the text glow on every text style', () {
    for (final th in RappTheme.values) {
      final d = themeDataFor(th);
      final glow = tokensFor(th).textGlow;
      final tt = d.textTheme;
      for (final s in [
        tt.bodyMedium, tt.bodySmall, tt.bodyLarge, tt.labelLarge,
        tt.labelMedium, tt.titleMedium, tt.titleLarge,
      ]) {
        expect(s!.shadows ?? const <Shadow>[], glow, reason: '$th');
      }
    }
  });
  test('themeDataFor gives every text style the one text size', () {
    for (final th in RappTheme.values) {
      final d = themeDataFor(th, textSize: 13);
      expect(d.extension<RappTokens>()!.textSize, 13, reason: '$th');
      final tt = d.textTheme;
      for (final s in [
        tt.displayLarge, tt.headlineSmall, tt.titleLarge, tt.titleMedium, tt.titleSmall,
        tt.bodyLarge, tt.bodyMedium, tt.bodySmall, tt.labelLarge, tt.labelMedium, tt.labelSmall,
      ]) {
        expect(s!.fontSize, 13, reason: '$th');
        expect(s.height, 1.4, reason: '$th');
      }
      // Switch and checkbox rows come out 48 tall on touch (40 with the mouse density), like the dropdowns and buttons.
      expect(d.listTileTheme.minTileHeight, 48, reason: '$th');
    }
    expect(themeDataFor(RappTheme.matrix).textTheme.bodySmall!.fontSize, 15);
  });
  test('dropdown order and labels', () {
    expect(themeOrder.map(themeLabel), [
      'Hologram',
      'Terminal',
      'Carbon',
      'Paper',
    ]);
  });
  test('themeDataFor carries the tokens and 48px buttons', () {
    final d = themeDataFor(RappTheme.westworld);
    expect(d.extension<RappTokens>()!.accent, const Color(0xFFFF3B30));
    expect(d.filledButtonTheme.style!.minimumSize!.resolve({})!.height, 48);
    expect(d.textButtonTheme.style!.minimumSize!.resolve({})!.height, 48);
    expect(d.colorScheme.surface, const Color(0xFF070707));
  });
  test('panelBox uses a gradient for two stops and a solid for one', () {
    final a = tokensFor(RappTheme.avatar).panelBox();
    expect(a.gradient, isA<LinearGradient>());
    final m = tokensFor(RappTheme.matrix).panelBox();
    expect(m.color, const Color(0xFF041208));
    expect(m.gradient, isNull);
    expect(m.borderRadius, BorderRadius.circular(0));
  });
  test('what floats over the remote picture is opaque in every theme', () {
    for (final th in RappTheme.values) {
      final t = tokensFor(th);
      expect(t.float, isNotEmpty, reason: '$th');
      for (final c in t.float) {
        expect(c.a, 1.0, reason: '$th $c');
      }
      expect(t.copyWith(text: Colors.white).float, t.float, reason: '$th');
    }
    // AVATAR's glass panel stays see-through on its own backdrop.
    expect(tokensFor(RappTheme.avatar).panel.first.a, lessThan(1.0));
  });

  test('controlHeightFor: 48 on touch platforms, 40 with a mouse', () {
    for (final p in [TargetPlatform.macOS, TargetPlatform.linux, TargetPlatform.windows]) {
      expect(controlHeightFor(p), 40, reason: '$p');
      expect(touchPlatform(p), isFalse, reason: '$p');
    }
    for (final p in [TargetPlatform.iOS, TargetPlatform.android]) {
      expect(controlHeightFor(p), 48, reason: '$p');
      expect(touchPlatform(p), isTrue, reason: '$p');
    }
  });

  test('themeDataFor sets density, tap target and platform from the platform', () {
    final mac = themeDataFor(RappTheme.values.first, platform: TargetPlatform.macOS);
    expect(mac.visualDensity, VisualDensity.compact);
    expect(mac.materialTapTargetSize, MaterialTapTargetSize.shrinkWrap);
    expect(mac.platform, TargetPlatform.macOS);
    final ios = themeDataFor(RappTheme.values.first, platform: TargetPlatform.iOS);
    expect(ios.visualDensity, VisualDensity.standard);
    expect(ios.materialTapTargetSize, MaterialTapTargetSize.padded);
    expect(ios.platform, TargetPlatform.iOS);
  });

  for (final (p, h) in [(TargetPlatform.macOS, 40.0), (TargetPlatform.iOS, 48.0)]) {
    testWidgets('a FilledButton is $h tall on $p', (tester) async {
      await onPlatform(p, () async {
        await tester.pumpWidget(MaterialApp(
          theme: themeDataFor(RappTheme.values.first, platform: p),
          home: Scaffold(body: Center(child: FilledButton(onPressed: () {}, child: const Text('x')))),
        ));
        expect(tester.getSize(find.byType(FilledButton)).height, h);
      });
    });
  }

  test('control sub-themes carry the token colours', () {
    for (final theme in RappTheme.values.where((th) => th != RappTheme.paper)) {
      final t = tokensFor(theme);
      final d = themeDataFor(theme, platform: TargetPlatform.macOS);
      const sel = {WidgetState.selected};
      expect(d.switchTheme.trackColor!.resolve(sel), t.accent);
      expect(d.checkboxTheme.fillColor!.resolve(sel), t.accent);
      final box = d.checkboxTheme.shape! as RoundedRectangleBorder;
      expect(box.borderRadius, BorderRadius.circular(t.r / 2));
      expect(d.popupMenuTheme.color, t.bg);
      final pop = d.popupMenuTheme.shape! as RoundedRectangleBorder;
      expect(pop.side.color, t.text);
      expect(pop.borderRadius, BorderRadius.circular(t.r));
      final i = d.inputDecorationTheme;
      expect(i.isDense, isTrue);
      expect(i.floatingLabelBehavior, FloatingLabelBehavior.always);
      final en = i.enabledBorder! as OutlineInputBorder;
      expect(en.borderSide.color, t.line);
      expect(en.borderRadius, BorderRadius.circular(t.r));
      expect((i.focusedBorder! as OutlineInputBorder).borderSide.color, t.text);
      expect(d.sliderTheme.activeTrackColor, t.accent);
      expect(d.sliderTheme.inactiveTrackColor, t.line);
      expect(d.sliderTheme.trackHeight, 3);
    }
  });

  test('control sub-themes carry the sizes and the rest of the colours', () {
    for (final theme in RappTheme.values.where((th) => th != RappTheme.paper)) {
      final t = tokensFor(theme);
      for (final (p, h, density, tap) in [
        (TargetPlatform.macOS, 40.0, VisualDensity.compact, MaterialTapTargetSize.shrinkWrap),
        (TargetPlatform.iOS, 48.0, VisualDensity.standard, MaterialTapTargetSize.padded),
      ]) {
        final d = themeDataFor(theme, textSize: 14, platform: p);
        expect(d.visualDensity, density, reason: '$theme $p');
        expect(d.materialTapTargetSize, tap, reason: '$theme $p');
        final i = d.inputDecorationTheme;
        // The minimum is the control height; the padding is what is left round a 14 x 1.4 line.
        expect(i.constraints, BoxConstraints(minHeight: h), reason: '$theme $p');
        expect(i.contentPadding, EdgeInsets.symmetric(horizontal: 12, vertical: (h - 14 * 1.4) / 2), reason: '$theme $p');
        expect(i.isDense, isTrue);
      }
      final d = themeDataFor(theme, platform: TargetPlatform.macOS);
      expect(d.switchTheme.thumbColor!.resolve({WidgetState.selected}), t.accentInk);
      expect(d.switchTheme.thumbColor!.resolve({}), t.muted);
      expect(d.switchTheme.trackColor!.resolve({}), t.line);
      expect(d.switchTheme.trackOutlineColor!.resolve({}), t.line);
      expect(d.checkboxTheme.fillColor!.resolve({}), Colors.transparent);
      expect(d.checkboxTheme.checkColor!.resolve({}), t.accentInk);
      expect(d.checkboxTheme.side, BorderSide(color: t.line));
      expect(d.popupMenuTheme.elevation, 8);
      expect(d.popupMenuTheme.shadowColor, Colors.black);
      final i = d.inputDecorationTheme;
      expect(i.border, isA<OutlineInputBorder>());
      expect((i.border! as OutlineInputBorder).borderSide.color, t.line);
      expect((i.errorBorder! as OutlineInputBorder).borderSide.color, d.colorScheme.error);
      expect((i.focusedErrorBorder! as OutlineInputBorder).borderSide.color, d.colorScheme.error);
      expect(i.errorStyle!.color, d.colorScheme.error);
      expect(d.sliderTheme.thumbColor, t.accent);
      expect(d.sliderTheme.overlayShape, SliderComponentShape.noOverlay);
    }
  });

  test('monospace fallback includes Cascadia Mono and Consolas before monospace without moving macOS/Linux entries', () {
    for (final theme in RappTheme.values) {
      final fb = tokensFor(theme).monoFallback;
      expect(fb.take(2), ['SF Mono', 'Menlo'], reason: '$theme');
      expect(fb, contains('Cascadia Mono'), reason: '$theme');
      expect(fb, contains('Consolas'), reason: '$theme');
      expect(fb.indexOf('Cascadia Mono'), lessThan(fb.indexOf('monospace')), reason: '$theme');
      expect(fb.indexOf('Consolas'), lessThan(fb.indexOf('monospace')), reason: '$theme');
    }
  });

  // Windows 600 tall or more (iPad, macOS, Android tablets) keep Material's dialog spacing; only short ones tighten.
  testWidgets('short-window dialog spacing changes only under 600 tall', (tester) async {
    Future<({EdgeInsets inset, EdgeInsets? actions})> at(Size size) async {
      late ({EdgeInsets inset, EdgeInsets? actions}) got;
      await tester.pumpWidget(MediaQuery(
        data: MediaQueryData(size: size),
        child: Builder(builder: (context) {
          got = (inset: shortWindowDialogInset(context), actions: shortWindowDialogActions(context));
          return const SizedBox();
        }),
      ));
      return got;
    }

    final tall = await at(const Size(1194, 834));
    expect(tall.inset, const EdgeInsets.symmetric(horizontal: 40, vertical: 24));
    expect(tall.actions, isNull);
    final edge = await at(const Size(960, 600));
    expect(edge.actions, isNull);
    final short = await at(const Size(780, 360));
    expect(short.inset, const EdgeInsets.symmetric(horizontal: 40, vertical: 4));
    expect(short.actions, const EdgeInsets.fromLTRB(24, 0, 24, 8));
  });
}
