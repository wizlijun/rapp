// 交给 Host 的截图（接管规格 §4 第 3、4 段）：接管的卡片在 Host 下、标「接管」；卡片菜单「交给 Host」「从 Host 收回」、灰着带原因；
// Host 卡片菜单「接管终端…」和它的列表；没升级的设备「这台要先升级」；拖起来时 Host 卡片亮「放到这里交给 Host」。
// Not part of the suite: RAPP_ADOPT_SHOTS=<dir> flutter test test/ui/adopt_ui_shots_test.dart writes the PNGs there.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart' show kSecondaryButton, PointerDeviceKind;
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/adopt_menu.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

class _State extends MainState {
  _State({required super.hub, required super.data, required super.prefs, super.clock});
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

Map<String, dynamic> _t(String key, {String? by, String byDev = 'm1', bool host = false, bool risk = false, bool adopted = false, String? state}) => {
      'id': 'term:pty:$key',
      'name': key,
      'command': 'zsh',
      'panes': 1,
      'attached': 0,
      'activity': 1,
      'shell': true,
      'fg': host || state != null ? 'claude' : 'zsh',
      if (by != null) 'by': {'dev': byDev, 'term': 'term:pty:$by', 'name': by},
      if (host) 'host_agent': true,
      if (risk) 'risk': true,
      if (adopted) 'adopted': true,
      if (state != null) 'ps': {'state': state, 'app': 'claude', 'since': 1, 'seq': 1, 'msg': state == 'working' ? '在改登录页' : ''},
    };

void main() {
  final dir = Platform.environment['RAPP_ADOPT_SHOTS'];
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

  testWidgets('shots', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    final tmp = Directory.systemTemp.createTempSync('adopt_shots');
    addTearDown(() => tmp.deleteSync(recursive: true));
    const size = Size(760, 1000);
    await tester.binding.setSurfaceSize(size);
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    var supported = true;
    final rows = [
      _t('h', host: true, state: 'working'),
      _t('登录页改版', adopted: true, state: 'working'),
      _t('跑测试', by: 'h', state: 'working'),
      _t('看日志'),
      _t('机器人', risk: true),
      _t('别处开的', by: 'x', byDev: 'm2'),
    ];
    final t = FakeTransport();
    t.onSend = (msg) {
      switch (msg['cmd']) {
        case 'hosts':
          t.emit({
            'event': 'hosts',
            'req': msg['req'],
            'hosts': [
              {'id': 'm1', 'name': 'mini'},
            ],
          });
        case 'apps':
          t.emit({'event': 'apps', 'req': msg['req'], 'id': msg['id'], 'path': 'lan', 'apps': []});
        case 'terms':
          t.emit({
            'event': 'terms',
            'req': msg['req'],
            'id': 'm1',
            'terms': rows,
            'hosts': [
              {'host': null, 'launchers': ['Terminal'], if (supported) 'adopt': true},
            ],
          });
      }
    };
    final s = _State(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => DateTime(2026, 12, 18, 12));
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await Future<void>.delayed(Duration.zero);
      }
      s.prefs.termOpen['m1'] = 'text';
      await s.hub!.terms('m1');
    });
    s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    s.toggleOverview();
    final key = GlobalKey();
    await tester.pumpWidget(RepaintBoundary(
      key: key,
      child: MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: themeDataFor(RappTheme.matrix, platform: TargetPlatform.macOS),
        home: Scaffold(body: SizedBox(width: size.width, height: size.height, child: Overview(state: s))),
      ),
    ));
    await tester.pump(const Duration(milliseconds: 300));

    Future<void> shoot(String name) async {
      await tester.pump(const Duration(milliseconds: 300));
      expect(tester.takeException(), isNull, reason: name);
      final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      await tester.runAsync(() async {
        final image = await boundary.toImage(pixelRatio: 1);
        final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
        File('$dir/$name').writeAsBytesSync(bytes!.buffer.asUint8List());
      });
    }

    Future<void> menuOn(Finder f) async {
      await tester.tap(f, buttons: kSecondaryButton);
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
    }

    Future<void> close() async {
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      for (var i = 0; i < 5; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
    }

    Finder block(String k) => find.byKey(Key('block-m1/term:pty:$k'));
    await shoot('1-接管的卡片在Host下.png');
    await menuOn(block('看日志'));
    expect(find.byKey(adoptMenuKey), findsOneWidget);
    await shoot('2-菜单-交给Host.png');
    await close();
    await menuOn(block('登录页改版'));
    await shoot('3-菜单-从Host收回.png');
    await close();
    await menuOn(block('机器人'));
    await shoot('4-菜单-灰着-外部风险.png');
    await close();
    await menuOn(block('别处开的'));
    await shoot('5-菜单-灰着-别的电脑开的.png');
    await close();
    await menuOn(find.byKey(const Key('host-slot-m1')));
    await shoot('6-Host卡片菜单-接管终端.png');
    await tester.tap(find.byKey(hostAdoptMenuKey));
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    await shoot('7-接管终端列表.png');
    await tester.tap(find.byKey(const Key('adopt-picker-done')));
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    // Part 4: picked up with the mouse, the Host card says where it goes (only once dragging is in).
    final drag = find.byKey(const Key('adopt-drop-m1'));
    final from = tester.getCenter(block('看日志'));
    final g = await tester.startGesture(from, kind: PointerDeviceKind.mouse);
    await g.moveBy(const Offset(0, -30));
    await tester.pump();
    await g.moveBy(const Offset(0, -30));
    for (var i = 0; i < 3; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    if (drag.evaluate().isNotEmpty) await shoot('8-拖起来-Host卡片亮.png');
    final over = tester.getCenter(find.byKey(const Key('host-slot-m1')));
    await g.moveTo(over);
    for (var i = 0; i < 3; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    if (drag.evaluate().isNotEmpty) await shoot('9-拖到Host卡片上.png');
    await g.cancel();
    await tester.pump(const Duration(milliseconds: 300));
    // An old device: grey, 「这台要先升级」.
    supported = false;
    await tester.runAsync(() => s.hub!.terms('m1'));
    await tester.pump();
    await menuOn(block('看日志'));
    await shoot('10-没升级-这台要先升级.png');
    await close();
    await tester.pump(const Duration(seconds: 6));
  });
}
