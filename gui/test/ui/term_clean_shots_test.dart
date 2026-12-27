// 「清理」 for a person to look at (term-clean spec §7): the list, the line with 撤销, and 「没有空终端」, on the
// desktop wall (本机's group button) and on the phone's 设备 page. Not part of the suite:
//   RAPP_TERM_CLEAN_SHOTS=<dir> flutter test test/ui/term_clean_shots_test.dart
// writes desktop-list.png, desktop-undo.png, desktop-none.png (1280×800) and phone-list.png, phone-undo.png,
// phone-none.png (390×844) there.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/devices_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import 'paper_screens.dart' show loadShotFonts;

/// 本机's service: its id, its terminal list, and its 清理 (`term_clean_app`) as [clean] answers it.
class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null);
  final clean = FakeClean();

  void put(String id, TermList terms) {
    status = ServiceStatus(id: id, name: 'Studio', sessions: const []);
    localTerms = terms;
    notifyListeners();
  }

  @override
  Future<CleanResult> termClean({bool dry = false, List<String> terms = const [], List<String> keys = const []}) async =>
      CleanResult.fromJson(clean.reply({'cmd': 'term_clean_app', if (dry) 'dry': true else ...{'terms': terms, 'keys': keys}})!);

  @override
  Future<CleanUndone> termCleanUndo(List<String> keys) async =>
      CleanUndone.fromJson(clean.reply({'cmd': 'term_clean_undo_app', 'keys': keys})!);
}

void main() {
  final dir = Platform.environment['RAPP_TERM_CLEAN_SHOTS'];
  final shot = GlobalKey(debugLabel: 'term-clean-shot');
  late Directory tmp;

  setUpAll(() async {
    if (dir == null) return;
    Directory(dir).createSync(recursive: true);
    await loadShotFonts();
  });
  setUp(() => tmp = Directory.systemTemp.createTempSync('term_clean_shots'));
  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  const names = {'me': 'Studio', 'd1': 'mini', 'd2': 'MacBook Air'};
  final rows = [
    {'id': 'term:pty:r1', 'name': 'claude · rapp', 'command': 'claude', 'activity': 1},
    {'id': 'term:pty:r2', 'name': 'zsh · ~/git/rapp', 'command': 'zsh', 'activity': 1},
  ];
  Map<String, dynamic> termsEvent(String id, [Object? req]) => {
        'event': 'terms',
        'req': ?req,
        'id': id,
        'path': 'lan',
        'terms': id == 'me' ? rows : [],
        'hosts': [
          {'host': null, 'launchers': ['Terminal'], 'clean': true},
        ],
      };

  Future<(FakeTransport, MainState, FakeClean)> boot(WidgetTester tester, List<String> devices, {ServiceMonitor? monitor}) async {
    final t = FakeTransport(), clean = FakeClean();
    t.onSend = (m) {
      if (clean.answer(t, m)) return;
      switch (m['cmd']) {
        case 'hosts':
          t.emit({'event': 'hosts', 'req': m['req'], 'hosts': [for (final d in devices) {'id': d, 'name': names[d]}]});
        case 'apps':
          t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
        case 'terms':
          t.emit(termsEvent(m['id'] as String, m['req']));
      }
    };
    final s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort(), monitor: monitor);
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      for (var i = 0; i < 6; i++) {
        await flush();
      }
    });
    t.emit({'event': 'hosts', 'hosts': [for (final d in devices) {'id': d, 'name': names[d]}]});
    for (final d in devices) {
      t.emit(termsEvent(d));
    }
    await tester.runAsync(flush);
    return (t, s, clean);
  }

  Future<void> size(WidgetTester tester, Size size) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.binding.setSurfaceSize(size);
    addTearDown(() => tester.binding.setSurfaceSize(null));
  }

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 600));
  }

  Future<void> save(WidgetTester tester, String name) async {
    expect(tester.takeException(), isNull);
    final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 1);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name.png').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  Widget app(Widget home, {TargetPlatform? platform}) => RepaintBoundary(
        key: shot,
        child: MaterialApp(
          key: UniqueKey(),
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(defaultTheme, platform: platform),
          home: Scaffold(body: SafeArea(child: home)),
        ),
      );

  void found(FakeClean clean) {
    clean.terms = [
      {'key': 'a', 'id': 'term:pty:a', 'name': 'zsh · ~/git/rapp', 'why': 'idle'},
      {'key': 'b', 'id': 'term:pty:b', 'name': 'claude · notes', 'why': 'done'},
    ];
    clean.saved = [
      {'key': 'c', 'name': 'zsh · ~/Downloads', 'why': 'saved'},
    ];
  }

  for (final state in ['list', 'undo', 'none']) {
    testWidgets('desktop: $state', skip: dir == null, (tester) async {
      await size(tester, const Size(1280, 800));
      final m = _Mon();
      addTearDown(m.dispose);
      final (_, s, _) = await boot(tester, ['d1', 'd2'], monitor: m);
      m.put('me', termListFromJson(termsEvent('me'), 'me'));
      // 本机's 清理 goes to its service, not the hub.
      final clean = m.clean;
      if (state != 'none') found(clean);
      if (state == 'undo') clean.busy = {'term:pty:b'};
      s.toggleOverview();
      await tester.pumpWidget(app(Overview(state: s, monitor: m)));
      await tester.pump();
      if (find.byKey(const Key('column-local-folded')).evaluate().isNotEmpty) {
        await tester.tap(find.byKey(const Key('column-local-folded')));
        await tester.pump();
      }
      await tester.tap(find.byKey(const Key('local-terms-clean')));
      await settle(tester);
      if (state == 'undo') {
        await tester.tap(find.byKey(const Key('clean-ok')));
        await settle(tester);
        expect(find.text('撤销'), findsOneWidget);
      }
      expect(find.byKey(const Key('clean-dialog')), state == 'list' ? findsOneWidget : findsNothing);
      if (state == 'none') expect(find.text('没有空终端'), findsOneWidget);
      expect(clean.asked, isNotEmpty);
      await save(tester, 'desktop-$state');
      await tester.pumpWidget(const SizedBox());
      await tester.pump(const Duration(seconds: 11));
    });

    testWidgets('phone: $state', skip: dir == null, (tester) async {
      final was = caps;
      caps = PlatformCaps.forOs('ios');
      addTearDown(() => caps = was);
      await size(tester, const Size(390, 844));
      final (_, s, clean) = await boot(tester, ['d1', 'd2']);
      if (state != 'none') found(clean);
      if (state == 'undo') clean.busy = {'term:pty:b'};
      final nav = PhoneNav(s);
      addTearDown(nav.dispose);
      await tester.pumpWidget(app(DeviceList(state: s, nav: nav), platform: TargetPlatform.iOS));
      await tester.runAsync(flush);
      await tester.pump();
      await tester.tap(find.byKey(const Key('phone-device-clean-d1')));
      await settle(tester);
      if (state == 'undo') {
        await tester.tap(find.byKey(const Key('clean-ok')));
        await settle(tester);
        expect(find.text('撤销'), findsOneWidget);
      }
      expect(find.byKey(const Key('clean-dialog')), state == 'list' ? findsOneWidget : findsNothing);
      if (state == 'none') expect(find.text('没有空终端'), findsOneWidget);
      await save(tester, 'phone-$state');
      await tester.pumpWidget(const SizedBox());
      await tester.pump(const Duration(seconds: 11));
    });
  }
}
