// The 公共服务连不上 bar for a person to look at (spec 2026-12-18-rapp-service-down-banner): the overview on a Mac and
// an iPad, the phone's home, the bar shut, open, put away and back. Not part of the suite:
//   RAPP_SERVICE_SHOTS=<dir> flutter test test/ui/service_down_shots_test.dart
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/state/service_watch.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

Future<void> _flush() async {
  for (var i = 0; i < 4; i++) {
    await Future<void>.delayed(Duration.zero);
  }
}

void main() {
  final dir = Platform.environment['RAPP_SERVICE_SHOTS'];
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

  testWidgets('shots', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    final tmp = Directory.systemTemp.createTempSync('service_down_shots');
    addTearDown(() => tmp.deleteSync(recursive: true));
    var now = DateTime(2026, 12, 18, 14, 2, 10);
    final t = FakeTransport();
    final sync = FakeStateSync(tmp.path);
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': '书房 Mac'},
        {'id': 'm2', 'name': '公司 Mac'},
        {'id': 'm3', 'name': '家里 Mac'},
      ],
    });
    await tester.runAsync(_flush);
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync, clock: () => now);
    addTearDown(s.dispose);
    Future<void> emit(Map<String, dynamic> m) async {
      t.emit(m);
      await tester.runAsync(_flush);
    }

    s.setRelaySet(true);
    await emit({'event': 'access', 'relay': 'relay.example.com:22028', 'has_key': true, 'name': 'me'});
    await emit({'event': 'presence', 'id': 'm1', 'online': true});
    await emit({'event': 'path', 'id': 'm1', 'path': 'lan'});
    for (final id in ['m2', 'm3']) {
      await emit({'event': 'presence', 'id': id, 'online': false, 'error': 'relay unreachable: timed out'});
    }
    await emit({'event': 'net', 'level': 'ok', 'rtt_ms': 40, 'loss': 0});
    now = now.add(const Duration(minutes: 3, seconds: 31));
    await emit({'event': 'net', 'level': 'down', 'loss': 1, 'error': 'relay unreachable: timed out', 'retry_in_ms': 8000});
    now = now.add(const Duration(seconds: 32));
    s.serviceWatch.tick();

    final theme = themeDataFor(RappTheme.values.first, platform: TargetPlatform.macOS);
    Future<void> shot(String name, Size size, Widget child) async {
      await tester.binding.setSurfaceSize(size);
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      final key = GlobalKey();
      await tester.pumpWidget(MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: theme,
        home: Scaffold(
          body: RepaintBoundary(
            key: key,
            child: Builder(
              builder: (c) => ColoredBox(
                  color: RappTokens.of(c).bg, child: SizedBox(width: size.width, height: size.height, child: child)),
            ),
          ),
        ),
      ));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 300)));
      await tester.pump(const Duration(milliseconds: 600));
      expect(tester.takeException(), isNull, reason: name);
      final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      await tester.runAsync(() async {
        final image = await boundary.toImage(pixelRatio: 1);
        final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
        File('$dir/$name.png').writeAsBytesSync(bytes!.buffer.asUint8List());
      });
    }

    const mac = Size(1400, 900), ipad = Size(1194, 834), phone = Size(390, 844);
    Widget overview() => Overview(state: s);
    Widget home() => HomeScreen(state: s, nav: PhoneNav(s));

    await shot('1-mac-overview-relay-bar', mac, overview());
    s.serviceWatch.expand(PublicService.relay);
    await shot('2-mac-overview-relay-details', mac, overview());
    await shot('3-ipad-overview-relay-details', ipad, overview());
    await shot('4-phone-home-relay-details', phone, home());
    s.serviceWatch.expand(PublicService.relay, false);
    await shot('5-phone-home-relay-bar', phone, home());

    // The center service down too: two bars, one component.
    sync
      ..url = Uri.parse('http://10.0.0.5:8102')
      ..status = StateStatus.unreachable
      ..lastError = const SocketException('Connection refused', osError: OSError('Connection refused', 61))
      ..nextTry = now.add(const Duration(seconds: 16))
      ..notifyListeners();
    now = now.add(const Duration(seconds: 31));
    s.serviceWatch.tick();
    await shot('6-mac-overview-relay-and-center', mac, overview());

    // Put away: the small marks.
    s.serviceWatch.collapse(PublicService.relay);
    s.serviceWatch.collapse(PublicService.center);
    await shot('7-mac-overview-put-away-marks', mac, overview());
    await shot('8-phone-home-put-away-marks', phone, home());

    // Back: 「中继恢复了」.
    await emit({'event': 'net', 'level': 'ok', 'rtt_ms': 40, 'loss': 0});
    await emit({'event': 'presence', 'id': 'm2', 'online': true});
    await shot('9-mac-overview-relay-back', mac, overview());

    now = now.add(const Duration(minutes: 11));
    s.serviceWatch.tick();
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    await tester.binding.setSurfaceSize(null);
  });
}
