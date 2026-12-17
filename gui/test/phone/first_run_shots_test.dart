// Screenshots of the phone's 还没有设备 card (first-run spec 5.1) in all five themes, for the owner to look at. Not part
// of the suite:
//   RAPP_FIRST_RUN_SHOTS=<dir> flutter test test/phone/first_run_shots_test.dart
// writes phone-avatar.png … phone-bull.png (390×844) there.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../ui/paper_screens.dart' show loadShotFonts;

void main() {
  final dir = Platform.environment['RAPP_FIRST_RUN_SHOTS'];
  final shot = GlobalKey(debugLabel: 'first-run-shot');
  late PlatformCaps was;
  late Directory tmp;

  setUpAll(() async {
    if (dir == null) return;
    Directory(dir).createSync(recursive: true);
    await loadShotFonts();
  });
  setUp(() {
    was = caps;
    caps = PlatformCaps.forOs('ios');
    tmp = Directory.systemTemp.createTempSync('first_run_shots');
  });
  tearDown(() {
    caps = was;
    tmp.deleteSync(recursive: true);
  });

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  for (final theme in RappTheme.values) {
    testWidgets('phone: 还没有设备 in $theme', skip: dir == null, (tester) async {
      const size = Size(390, 844);
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.binding.setSurfaceSize(size);
      addTearDown(() => tester.binding.setSurfaceSize(null));

      final t = FakeTransport();
      final hub = HubClient(t);
      t.emit({'event': 'hosts', 'hosts': []});
      await tester.runAsync(flush);
      final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
      final nav = PhoneNav(s);
      addTearDown(() {
        nav.dispose();
        s.dispose();
      });
      s.openDemo = () {};
      await tester.pumpWidget(RepaintBoundary(
        key: shot,
        child: MaterialApp(
          key: UniqueKey(),
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(theme, platform: TargetPlatform.iOS),
          builder: (context, child) => paperScope(context, theme, child!),
          home: Scaffold(body: SafeArea(child: HomeScreen(state: s, nav: nav))),
        ),
      ));
      for (var i = 0; i < 4; i++) {
        await tester.runAsync(flush);
        await tester.pump();
      }
      expect(find.byKey(const Key('lan-start')), findsOneWidget);
      expect(tester.takeException(), isNull);
      final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      await tester.runAsync(() async {
        final image = await boundary.toImage(pixelRatio: 1);
        final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
        File('$dir/phone-${theme.name}.png').writeAsBytesSync(bytes!.buffer.asUint8List());
      });
      await tester.pumpWidget(const SizedBox());
    });
  }
}
