// SF-261213-04 for the user: this machine's own terminals as `rapp term ls --json` lists them, each as its card, so a
// terminal whose row has no `ai` (started before its device read models) with an AI CLI in front reads ? next to the
// ones that carry a model. Not part of the suite:
//   RAPP_SF04_TERMS=<rapp term ls --json output> RAPP_SF04_SHOTS=<dir> flutter test test/ui/model_unknown_shots_test.dart
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/ui/local_terms.dart' show termRowCard;
import 'package:rapp/ui/session_block.dart' show HostLook;
import 'package:rapp/ui/tokens.dart';

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

void main() {
  final dir = Platform.environment['RAPP_SF04_SHOTS'];
  final terms = Platform.environment['RAPP_SF04_TERMS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';

  setUpAll(() async {
    if (dir == null) return;
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
    await _font('Inter', ['/System/Library/Fonts/SFNS.ttf']);
    for (final (f, p) in [
      ('PingFang SC', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('Hiragino Sans GB', '/System/Library/Fonts/Hiragino Sans GB.ttc'),
      ('SF Mono', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('Menlo', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('monospace', '/System/Library/Fonts/Hiragino Sans GB.ttc'),
    ]) {
      await _font(f, [p]);
    }
    await _font('MaterialIcons', ['$flutterRoot/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf']);
  });

  testWidgets('shots', skip: dir == null || terms == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    final raw = jsonDecode(File(terms!).readAsStringSync()) as Map<String, dynamic>;
    final rows = (raw['terms'] as List).cast<Map<String, dynamic>>();
    final list = termListFromJson(raw, '${raw['device'] ?? 'local'}');
    for (final theme in [RappTheme.matrix, RappTheme.westworld]) {
      final data = themeDataFor(theme, textSize: 15, platform: TargetPlatform.macOS);
      final t = data.extension<RappTokens>()!;
      final key = GlobalKey();
      await tester.binding.setSurfaceSize(const Size(560, 1800));
      await tester.pumpWidget(MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: data,
        home: Align(
          alignment: Alignment.topLeft,
          child: RepaintBoundary(
            key: key,
            child: Builder(builder: (context) {
              final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
              return DefaultTextStyle(
                style: Theme.of(context).textTheme.bodyMedium!,
                child: Container(
                  color: t.bg,
                  padding: const EdgeInsets.all(16),
                  width: 560,
                  child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                    for (final r in list.terms)
                      Padding(
                        padding: const EdgeInsets.only(bottom: 6),
                        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
                          SizedBox(
                            width: 200,
                            child: Text(
                              'fg ${r.fg ?? '-'}\n'
                              '${rows.firstWhere((x) => x['id'] == r.id)['ai'] == null ? '行里没有 ai' : '行里有 ai'}',
                              style: small,
                            ),
                          ),
                          SizedBox(
                            width: 300,
                            child: termRowCard(context, r,
                                host: r.hostAgent ? HostLook(deviceId: list.id, name: r.name) : null,
                                frameKey: Key('shot-${r.id}')),
                          ),
                        ]),
                      ),
                  ]),
                ),
              );
            }),
          ),
        ),
      ));
      await tester.pump(const Duration(milliseconds: 1200));
      expect(tester.takeException(), isNull);
      final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      await tester.runAsync(() async {
        final image = await boundary.toImage(pixelRatio: 2);
        final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
        File('$dir/local-terms-${theme.name}.png').writeAsBytesSync(bytes!.buffer.asUint8List());
      });
    }
  });
}
