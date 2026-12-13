// The Host settings' 灵魂矩阵 tab at the sizes SF-261213-09 names, for the owner and a look before / after: landscape
// in two columns (the sliders in one column on the left, the radar on the right), portrait in one column.
// Not part of the suite: RAPP_SOUL_SHOTS=<dir> flutter test test/ui/host_soul_shots_test.dart writes the PNGs and
// geom.json (each slider's, group's and the radar's rect, and how far each scrollable can scroll), to compare.
// Real fonts where the machine has them, as host_models_matrix_shots_test.dart does.
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/host_soul.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/step_slider.dart';
import 'package:rapp/ui/tokens.dart';

import 'host_settings_page_test.dart' show FakeLink, profile;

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
  final dir = Platform.environment['RAPP_SOUL_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';

  setUpAll(() async {
    if (dir == null) return;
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

  final shot = GlobalKey();

  testWidgets('host settings 灵魂矩阵 at eight sizes', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    final geom = <String, Object>{};
    for (final (name, size, safe, platform) in const [
      ('ipad-landscape-1194x834', Size(1194, 834), FakeViewPadding(top: 32, bottom: 20), TargetPlatform.iOS),
      ('mac-1280x800', Size(1280, 800), FakeViewPadding(), TargetPlatform.macOS),
      ('mac-1700x1000', Size(1700, 1000), FakeViewPadding(), TargetPlatform.macOS),
      ('ipadmini-landscape-1133x744', Size(1133, 744), FakeViewPadding(top: 32, bottom: 20), TargetPlatform.iOS),
      ('duo-landscape-951x669', Size(951, 669), FakeViewPadding(bottom: 34), TargetPlatform.android),
      ('ipad-portrait-834x1194', Size(834, 1194), FakeViewPadding(top: 32, bottom: 20), TargetPlatform.iOS),
      ('duo-portrait-669x951', Size(669, 951), FakeViewPadding(top: 34), TargetPlatform.android),
      ('phone-390x844', Size(390, 844), FakeViewPadding(top: 47, bottom: 34), TargetPlatform.iOS),
    ]) {
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      tester.view.padding = safe;
      tester.view.viewPadding = safe;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(RepaintBoundary(
        key: shot,
        child: MaterialApp(
          key: UniqueKey(),
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(RappTheme.matrix, textSize: platform == TargetPlatform.macOS ? 13 : 15, platform: platform),
          builder: (_, c) => HostProfilesScope(
            profiles: HostProfiles((id, tag) async => profile()),
            child: HostSettingsScope(link: FakeLink(), child: c!),
          ),
          home: const HostSettingsPage('dev1'),
        ),
      ));
      await tester.pump();
      await tester.pump();
      await tester.pump();
      await tester.tap(find.byKey(const Key('host-tab-$soulTab')));
      await tester.pump(const Duration(milliseconds: 400));
      expect(tester.takeException(), isNull, reason: name);
      List<double> r(Finder f) {
        final x = tester.getRect(f);
        return [x.left, x.top, x.width, x.height];
      }

      geom[name] = {
        'sliders': {for (final s in tester.widgetList<StepSlider>(find.byType(StepSlider))) '${s.key}': r(find.byKey(s.key!))},
        'groups': {for (final g in soulGroups) g.name: r(find.byKey(Key('soul-group-${g.name}')))},
        'radar': r(find.byKey(const Key('soul-radar'))),
        'scroll': [for (final s in tester.stateList<ScrollableState>(find.byType(Scrollable))) s.position.maxScrollExtent],
      };
      final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      await tester.runAsync(() async {
        final image = await boundary.toImage();
        final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
        File('$dir/$name.png').writeAsBytesSync(bytes!.buffer.asUint8List());
      });
    }
    File('$dir/geom.json').writeAsStringSync(const JsonEncoder.withIndent(' ').convert(geom));
    await tester.pumpWidget(const SizedBox());
  });
}
