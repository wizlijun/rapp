// SF-261213-13: the Host settings' band at the sizes the fix names, every Host settings tab and the phone's pages at
// phone widths, for a look before / after, and every line cut short there.
// Not part of the suite: RAPP_HEADER_SHOTS=<dir> flutter test test/ui/host_header_shots_test.dart writes the PNGs and
// cut.json (each single line whose text is wider than its box, by screen). Real fonts where the machine has them, as
// host_soul_shots_test.dart does.
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/demo/demo_hub.dart';
import 'package:rapp/demo/demo_mode.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/phone_shell.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/tokens.dart';

import 'host_settings_page_test.dart' show FakeLink, profile;
import '../fakes.dart';
import 'main_window_test.dart' show FakeFullscreen;

/// Presence by hand, as host_card_home_test.dart has it.
class _State extends MainState {
  _State({required super.hub, required super.data, required super.prefs, super.port});
  final presence = <String, HostPresence>{};

  @override
  HostPresence? hostPresenceOf(String deviceId) => presence[deviceId];
}

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

/// Every single line on screen whose text is wider than its box: what it says, where, how wide it wants to be.
List<Map<String, Object>> cutLines(WidgetTester tester) {
  final out = <Map<String, Object>>[];
  final screen = Offset.zero & tester.view.physicalSize / tester.view.devicePixelRatio;
  for (final e in find.byType(RichText).evaluate()) {
    final p = e.renderObject;
    if (p is! RenderParagraph || !p.hasSize || !p.attached) continue;
    final single = p.maxLines == 1 || !p.softWrap;
    if (!single) continue;
    final tp = TextPainter(text: p.text, textDirection: TextDirection.ltr, textScaler: p.textScaler)..layout();
    final want = tp.width;
    tp.dispose();
    if (want <= p.size.width + 0.5) continue;
    final r = MatrixUtils.transformRect(p.getTransformTo(null), Offset.zero & p.size);
    if (!r.overlaps(screen)) continue;
    out.add({
      'text': p.text.toPlainText(),
      'rect': [r.left.roundToDouble(), r.top.roundToDouble(), r.width.roundToDouble(), r.height.roundToDouble()],
      'want': want.roundToDouble(),
      'overflow': p.overflow.name,
    });
  }
  return out;
}

void main() {
  final dir = Platform.environment['RAPP_HEADER_SHOTS'];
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
  final cut = <String, Object>{};

  Future<void> save(WidgetTester tester, String name) async {
    cut[name] = cutLines(tester);
    final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage();
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name.png').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  void at(WidgetTester tester, Size size, FakeViewPadding safe) {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    tester.view.padding = safe;
    tester.view.viewPadding = safe;
    addTearDown(tester.view.reset);
  }

  const phones = [
    ('phone-390x844', Size(390, 844), FakeViewPadding(top: 47, bottom: 34)),
    ('phone-375x667', Size(375, 667), FakeViewPadding(top: 20)),
  ];

  testWidgets('host settings: the band at six sizes, every tab at phone widths', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    Future<void> host(Size size, FakeViewPadding safe, TargetPlatform platform) async {
      at(tester, size, safe);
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
      expect(tester.takeException(), isNull);
    }

    for (final (name, size, safe, platform) in const [
      ('duo-landscape-951x669', Size(951, 669), FakeViewPadding(bottom: 34), TargetPlatform.android),
      ('ipad-landscape-1194x834', Size(1194, 834), FakeViewPadding(top: 32, bottom: 20), TargetPlatform.iOS),
      ('mac-1280x800', Size(1280, 800), FakeViewPadding(), TargetPlatform.macOS),
      ('mac-1700x1000', Size(1700, 1000), FakeViewPadding(), TargetPlatform.macOS),
      ('ipad-portrait-834x1194', Size(834, 1194), FakeViewPadding(top: 32, bottom: 20), TargetPlatform.iOS),
      ('phone-390x844', Size(390, 844), FakeViewPadding(top: 47, bottom: 34), TargetPlatform.iOS),
    ]) {
      await host(size, safe, platform);
      await save(tester, 'host-$name');
    }
    for (final (name, size, safe) in phones) {
      for (final t in ['档案', soulTab, modelsTab, '巡检', '岗位']) {
        await host(size, safe, TargetPlatform.iOS);
        await tester.tap(find.byKey(Key('host-tab-$t')));
        await tester.pump(const Duration(milliseconds: 400));
        expect(tester.takeException(), isNull, reason: '$name $t');
        await save(tester, 'host-tab-$t-$name');
      }
    }
    await tester.pumpWidget(const SizedBox());
  });

  for (final (name, size, safe) in phones) {
    testWidgets('phone pages at $name', skip: dir == null, (tester) async {
      Directory(dir!).createSync(recursive: true);
      at(tester, size, safe);
      final tmp = Directory.systemTemp.createTempSync('header_shots');
      addTearDown(() => tmp.deleteSync(recursive: true));
      late Demo demo;
      await tester.runAsync(() async {
        demo = Demo.start(tmp: tmp, transport: DemoHub(every: const Duration(days: 1)));
        for (var i = 0; i < 300 && demo.state.hub!.termLists.length < 2; i++) {
          await Future<void>.delayed(const Duration(milliseconds: 10));
        }
      });
      final nav = PhoneNav(demo.state);
      await tester.pumpWidget(RepaintBoundary(
        key: shot,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(RappTheme.matrix, textSize: 15, platform: TargetPlatform.iOS),
          home: phoneFormSwitch(
              state: demo.state, nav: nav, data: demo.state.data,
              pad: (_) => MainWindow(state: demo.state, monitor: null, control: null, fullscreen: FakeFullscreen())),
        ),
      ));
      await tester.pump(const Duration(seconds: 1));
      expect(tester.takeException(), isNull);
      await save(tester, 'phone-home-$name');
      for (final v in [PhoneView.devices, PhoneView.settings, PhoneView.assistant, PhoneView.files]) {
        nav.open(v);
        await tester.pump(const Duration(milliseconds: 600));
        expect(tester.takeException(), isNull, reason: v.name);
        await save(tester, 'phone-${v.name}-$name');
      }
      await tester.pumpWidget(const SizedBox());
      nav.replies.dispose();
      nav.dispose();
      await tester.runAsync(demo.stop);
      await tester.pump(const Duration(seconds: 5));
    });
  }

  for (final (name, size, safe) in phones) {
    testWidgets('phone home with Host cards at $name', skip: dir == null, (tester) async {
      Directory(dir!).createSync(recursive: true);
      at(tester, size, safe);
      final tmp = Directory.systemTemp.createTempSync('header_shots_host');
      addTearDown(() => tmp.deleteSync(recursive: true));
      final t = FakeTransport();
      final hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': 'mb', 'name': '工作室 Mac mini'},
          {'id': 'ma', 'name': '家里的 MacBook Pro'},
        ],
      });
      await tester.runAsync(() => Future<void>.delayed(Duration.zero));
      final s = _State(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
      TermRow row(String id, String state, {String? kind, bool host = false, String msg = ''}) => TermRow(id, id, 'claude', null, 1, 0, 1, false, false,
          hostAgent: host, ps: TermPs(state, kind: kind, msg: msg, since: 10, seq: 1));
      for (final id in ['mb', 'ma']) {
        hub.components[id] = [
          {'id': 'host', 'name': 'Host', 'on': true, 'supported': true, 'status': 'on'},
        ];
        hub.termLists[id] = TermList(id, terms: [
          row('term:pty:h$id', id == 'ma' ? 'blocked' : 'working', kind: id == 'ma' ? 'permission' : null, host: true,
              msg: id == 'ma' ? '要不要把 release 分支合进 main 并推到远端？' : ''),
          if (id == 'ma') ...[
            row('term:pty:c1', 'working', msg: '正在跑全量测试'),
            row('term:pty:c2', 'done', msg: '报告写好了'),
          ],
        ]);
        s.presence[id] = HostPresence(HostKind.on, id == 'ma' ? '森太一' : 'Taichi Mori', termId: 'term:pty:h$id');
      }
      final nav = PhoneNav(s);
      await tester.pumpWidget(RepaintBoundary(
        key: shot,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(RappTheme.matrix, textSize: 15, platform: TargetPlatform.iOS),
          home: Scaffold(body: HomeScreen(state: s, nav: nav)),
        ),
      ));
      s.notifyListeners();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 600));
      expect(tester.takeException(), isNull);
      await save(tester, 'phone-home-host-$name');
      await tester.pumpWidget(const SizedBox());
      nav.dispose();
      s.dispose();
    });
  }

  tearDownAll(() {
    if (dir == null) return;
    File('$dir/cut.json').writeAsStringSync(const JsonEncoder.withIndent(' ').convert(cut));
  });
}
