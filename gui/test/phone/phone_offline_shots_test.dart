// 手机断网第 1 期 for a person to look at (phone-offline spec): the phone's home with no network (中文、English、日本語),
// the line that says a catch-up stopped short, and a chat whose line did not go still in the input after it opens again.
// Not part of the suite:
//   RAPP_OFFLINE_SHOTS=<dir> flutter test test/phone/phone_offline_shots_test.dart
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_drafts.dart';
import 'package:rapp/chat/chat_page.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../chat/chat_page_test.dart' show FakeSource, host;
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

const _phone = Size(390, 844);
const _ratio = 2.0;

void main() {
  final dir = Platform.environment['RAPP_OFFLINE_SHOTS'];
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

  final theme = themeDataFor(RappTheme.values.first, platform: TargetPlatform.iOS);

  Widget app(Widget child, Locale locale, GlobalKey key) => MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: theme,
        locale: locale,
        supportedLocales: supportedLocales,
        localizationsDelegates: l10nDelegates,
        home: RepaintBoundary(
          key: key,
          child: Builder(
            builder: (c) => ColoredBox(color: RappTokens.of(c).bg, child: Scaffold(body: child)),
          ),
        ),
      );

  void phone(WidgetTester tester) {
    tester.view.physicalSize = _phone * _ratio;
    tester.view.devicePixelRatio = _ratio;
    addTearDown(tester.view.reset);
  }

  Future<void> save(WidgetTester tester, GlobalKey key, String name) async {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 300)));
    await tester.pump(const Duration(milliseconds: 600));
    expect(tester.takeException(), isNull, reason: name);
    final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: _ratio);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name.png').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  /// A phone's MainState with two devices from the hub and no sessions.
  Future<(MainState, PhoneNav, FakeTransport)> home(WidgetTester tester, Directory tmp, {FakeStateSync? sync}) async {
    final t = FakeTransport();
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': '书房 Mac'},
        {'id': 'm2', 'name': '公司 Mac'},
      ],
    });
    await tester.runAsync(_flush);
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync);
    final nav = PhoneNav(s);
    addTearDown(() {
      nav.dispose();
      s.dispose();
    });
    return (s, nav, t);
  }

  testWidgets('home with no network', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    phone(tester);
    final tmp = Directory.systemTemp.createTempSync('phone_offline_shots');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final (s, nav, _) = await home(tester, tmp);
    s.openNetSettings = () {};
    s.setNoNetwork(true);
    for (final l in ['zh', 'en', 'ja']) {
      final key = GlobalKey();
      await tester.pumpWidget(app(HomeScreen(state: s, nav: nav), Locale(l), key));
      await save(tester, key, 'home-no-network-$l');
    }
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('home: earlier messages not caught up', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    phone(tester);
    final tmp = Directory.systemTemp.createTempSync('phone_offline_shots');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final sync = FakeStateSync(tmp.path)..status = StateStatus.connected;
    final (s, nav, _) = await home(tester, tmp, sync: sync);
    final key = GlobalKey();
    await tester.pumpWidget(app(HomeScreen(state: s, nav: nav), const Locale('zh'), key));
    sync.rows = [
      {'t': 'emit', 'level': 'info', 'eid': 'e1', 'id': 'm1', 'text': '构建跑完了，3 个测试没过。', 'at': 1798516000},
      {'t': 'emit', 'level': 'info', 'eid': 'e2', 'id': 'm2', 'text': '日报写好了，放在 notes/1229.md。', 'at': 1798516600},
      {'t': 'emit', 'level': 'info', 'eid': 'e3', 'id': 'm1', 'text': '备份做完了。', 'at': 1798517200},
    ];
    sync.earlier = true;
    sync.push();
    await tester.pump();
    await save(tester, key, 'home-earlier-zh');
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('chat: a line that did not go is in the input when the chat opens again', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    phone(tester);
    final drafts = ChatDrafts();
    final src = FakeSource(host: host('idle'))..answer = (_) => {'ok': false, 'result': 'failed', 'error': 'offline'};
    Widget page(Key k) => ChatPage(key: k, source: src, device: 'mac2', drafts: drafts, refresh: const Duration(hours: 1));
    await tester.pumpWidget(app(page(const Key('first')), const Locale('zh'), GlobalKey()));
    await tester.pump();
    await tester.pump();
    await tester.enterText(find.byKey(const Key('chat-input')), '把昨天的日志整理一下，发我看看');
    await tester.pump();
    await tester.tap(find.byKey(const Key('chat-say')));
    await tester.pump();
    await tester.pump();
    expect(src.said, ['把昨天的日志整理一下，发我看看']);
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 5));
    final key = GlobalKey();
    await tester.pumpWidget(app(page(const Key('again')), const Locale('zh'), key));
    await tester.pump();
    await tester.pump();
    final input = tester.widget<TextField>(find.byKey(const Key('chat-input'))).controller!.text;
    expect(input, '把昨天的日志整理一下，发我看看');
    await save(tester, key, 'chat-kept-zh');
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 5));
  });
}
