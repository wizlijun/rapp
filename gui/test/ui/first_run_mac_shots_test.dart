// Screenshots of the computer's first-run card on the overview (first-run spec 5.4) in all five themes, for the owner
// to look at. Not part of the suite:
//   RAPP_FIRST_RUN_SHOTS=<dir> flutter test test/ui/first_run_mac_shots_test.dart
// writes mac-avatar.png … mac-bull.png (step 1, with the code), mac-matrix-step3.png (the permissions) and
// mac-matrix-done.png (1280×800) there. The code is fakeConnect(), not a real device's.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/device_os.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../connect_qr_test.dart' show fakeConnect;
import '../fakes.dart';
import 'first_run_fakes.dart';
import 'paper_screens.dart' show loadShotFonts;

void main() {
  final dir = Platform.environment['RAPP_FIRST_RUN_SHOTS'];
  final shot = GlobalKey(debugLabel: 'first-run-mac-shot');
  late PlatformCaps was;
  late Directory tmp;

  setUpAll(() async {
    if (dir == null) return;
    Directory(dir).createSync(recursive: true);
    await loadShotFonts();
  });
  setUp(() {
    was = caps;
    caps = PlatformCaps.forOs('macos');
    tmp = Directory.systemTemp.createTempSync('first_run_mac_shots');
  });
  tearDown(() {
    caps = was;
    tmp.deleteSync(recursive: true);
  });

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  /// A device flying on the wall (to its card or out to its column).
  final flying = find.byWidgetPredicate(
      (w) => w.key is ValueKey<String> && (w.key! as ValueKey<String>).value.startsWith('flight-'));

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 4; i++) {
      await tester.runAsync(flush);
      await tester.pump();
    }
  }

  /// The overview of a new Mac in [theme], the card at its first step (the code up); [then] moves it on before the
  /// picture.
  Future<void> take(WidgetTester tester, RappTheme theme, String name,
      {Future<void> Function(FirstRunMon mon)? then, Key shows = const Key('first-run-qr')}) async {
    const size = Size(1280, 800);
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.binding.setSurfaceSize(size);
    addTearDown(() => tester.binding.setSurfaceSize(null));
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);

    final mon = FirstRunMon()
      ..connect = fakeConnect()
      ..setStatus(const ServiceStatus(id: 'me', name: '工作室 Mac'));
    final t = FakeTransport();
    final hub = HubClient(t);
    t.emit({'event': 'hosts', 'hosts': []});
    await tester.runAsync(flush);
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), monitor: mon, localOs: DeviceOs.macos);
    addTearDown(s.dispose);
    await tester.pumpWidget(RepaintBoundary(
      key: shot,
      child: MaterialApp(
        key: UniqueKey(),
        debugShowCheckedModeBanner: false,
        theme: themeDataFor(theme, platform: TargetPlatform.macOS),
        builder: (context, child) => paperScope(context, theme, child!),
        home: Scaffold(body: Overview(state: s, monitor: mon)),
      ),
    ));
    await settle(tester);
    if (then != null) {
      await then(mon);
      await settle(tester);
      // Someone connected in or a terminal opened: 本机's card flies out to its open column, hidden under an empty
      // frame until it lands. Wait for it (a few frames longer than deckFlight; the clock starts a frame late).
      for (var i = 0; i * 50 < deckFlight.inMilliseconds * 2 && flying.evaluate().isNotEmpty; i++) {
        await tester.pump(const Duration(milliseconds: 50));
      }
    }
    expect(find.byKey(const Key('first-run')), findsOneWidget);
    expect(find.byKey(shows), findsOneWidget);
    expect(tester.takeException(), isNull);
    // Nothing still flying on the wall: a column mid-flight is hidden under an empty frame.
    expect(flying, findsNothing);
    final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 1);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
    await tester.pumpWidget(const SizedBox());
  }

  const granted = ServiceStatus(id: 'me', name: '工作室 Mac', screenRecording: true, accessibility: true);

  for (final theme in RappTheme.values) {
    testWidgets('mac: first-run card in $theme', skip: dir == null, (tester) async {
      await take(tester, theme, 'mac-${theme.name}.png');
    });
  }

  /// Another device connected in two minutes ago (0 would read as connected since 1970), and a terminal it watches.
  void connected(FirstRunMon mon) {
    final since = DateTime.now().millisecondsSinceEpoch ~/ 1000 - 120;
    mon.set([ServiceSession(1, '10.0.0.5', 'term:pty:a', 'lan', since, id: 'phone1', name: 'iPhone')]);
    mon.setTerms(termListFromJson({
      'terms': [
        {'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'attached': 1},
      ],
    }, 'local'));
  }

  testWidgets('mac: step 3, the permissions', skip: dir == null, (tester) async {
    await take(tester, RappTheme.matrix, 'mac-matrix-step3.png',
        shows: const Key('first-run-perm-screenRecording'), then: (mon) async => connected(mon));
  });

  testWidgets('mac: done line', skip: dir == null, (tester) async {
    await take(tester, RappTheme.matrix, 'mac-matrix-done.png', shows: const Key('first-run-finished'), then: (mon) async {
      mon.setStatus(granted);
      connected(mon);
    });
  });
}
