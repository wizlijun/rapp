// Shots of the screens Paper is looked at on (SF-261213-10), each in Paper and in Carbon (RappTheme.westworld), for
// the owner to compare. Not part of the suite:
//   RAPP_PAPER_SHOTS=<dir> flutter test test/ui/paper_shots_test.dart
// writes <dir>/<screen>-paper.png and <dir>/<screen>-carbon.png. RAPP_PAPER_SHOTS_THEMES=carbon (or paper; a comma
// list) only those: carbon alone runs on the code from before Paper, for the "before" shots.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart' show SizedBox;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/tokens.dart';

import 'paper_screens.dart';

void main() {
  final dir = Platform.environment['RAPP_PAPER_SHOTS'];
  final only = Platform.environment['RAPP_PAPER_SHOTS_THEMES'];
  final wanted = only == null || only.trim().isEmpty
      ? const {'paper', 'carbon'}
      : {for (final w in only.split(',')) w.trim().toLowerCase()};

  // By name, so this file compiles where there is no Paper yet.
  final themes = <(String, RappTheme)>[
    if (wanted.contains('paper')) ('paper', RappTheme.values.firstWhere((t) => t.name == 'paper')),
    if (wanted.contains('carbon')) ('carbon', RappTheme.westworld),
  ];

  setUpAll(() async {
    if (dir != null) await loadShotFonts();
  });

  for (final screen in paperScreens()) {
    testWidgets('shot: ${screen.name}', skip: dir == null, (tester) async {
      Directory(dir!).createSync(recursive: true);
      for (final (word, theme) in themes) {
        await screen.pump(tester, theme);
        expect(tester.takeException(), isNull, reason: '${screen.name} $word');
        final boundary = paperShotKey.currentContext!.findRenderObject()! as RenderRepaintBoundary;
        await tester.runAsync(() async {
          final image = await boundary.toImage(pixelRatio: 1);
          final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
          File('$dir/${screen.name}-$word.png').writeAsBytesSync(bytes!.buffer.asUint8List());
        });
        await tester.pumpWidget(const SizedBox());
      }
    });
  }
}
