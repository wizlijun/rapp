// SF-261213-10: the three old themes' tokens and ThemeData written out, to diff before Paper against after.
// Not part of the suite: RAPP_THEME_DUMP=<file> flutter test test/ui/theme_dump_test.dart
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/tokens.dart';

void main() {
  final out = Platform.environment['RAPP_THEME_DUMP'];
  test('dump', skip: out == null, () {
    final b = StringBuffer();
    for (final name in ['avatar', 'matrix', 'westworld']) {
      final th = RappTheme.values.firstWhere((t) => t.name == name);
      final t = tokensFor(th);
      b.writeln('== $name label=${themeLabel(th)}');
      b.writeln('bg=${t.bg} panel=${t.panel} raise=${t.raise} float=${t.float} line=${t.line} text=${t.text} muted=${t.muted}');
      b.writeln('on=${t.on} accent=${t.accent} accentInk=${t.accentInk} tint=${t.tint} warn=${t.warn} danger=${t.danger}');
      b.writeln('r=${t.r} glow=${t.glow} textGlow=${t.textGlow} font=${t.font} mono=${t.mono} monoBody=${t.monoBody} spacing=${t.labelSpacing} art=${t.overviewArt}');
      b.writeln('panelBox=${t.panelBox()} raiseBox=${t.raiseBox()} floatBox=${t.floatBox()}');
      for (final p in [TargetPlatform.macOS, TargetPlatform.iOS]) {
        b.writeln('-- themeData $p');
        b.writeln(themeDataFor(th, platform: p, textSize: 13).toDiagnosticsNode().toStringDeep(minLevel: DiagnosticLevel.fine));
      }
    }
    File(out!).writeAsStringSync(b.toString());
  });
}
