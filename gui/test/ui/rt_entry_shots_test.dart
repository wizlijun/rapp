// Pictures of the 圆桌 entry (rt-entry, 12-25) for a person to look at: not a check, skipped unless asked for with
//   flutter test test/ui/rt_entry_shots_test.dart --dart-define=RAPP_SHOTS_DIR=<a directory>
// 1. 需要你 open on a Mac with things waiting: 「圆桌 ›」 first, above a blocked terminal and an offline device.
// 2. 需要你 open in a project with nothing waiting: 「圆桌 ›」, then 没有需要你处理的事 (the button no longer hides).
// 3. The app in Paper, its 需要你 open (3a), and the round table opened from there (3): the table in Paper too (rt-theme).
// 4. The round table over a Hologram app: Hologram too.
// Real fonts (paper_screens.dart's loadShotFonts), so the text reads as in the app.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/roundtable/roundtable_page.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';
import 'paper_screens.dart' show loadShotFonts;

const _dir = String.fromEnvironment('RAPP_SHOTS_DIR');
const _shot = Key('shot');

void main() {
  final skip = _dir.isEmpty ? 'pictures only on request (RAPP_SHOTS_DIR)' : null;

  setUpAll(() async {
    if (_dir.isEmpty) return;
    Directory(_dir).createSync(recursive: true);
    await loadShotFonts();
  });

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  Future<void> shot(WidgetTester tester, String name) async {
    await tester.runAsync(() async {
      final b = tester.renderObject<RenderRepaintBoundary>(find.byKey(_shot));
      final img = await b.toImage(pixelRatio: 2);
      final data = await img.toByteData(format: ui.ImageByteFormat.png);
      File('$_dir/$name.png').writeAsBytesSync(data!.buffer.asUint8List());
    });
  }

  void size(WidgetTester tester, Size s) {
    tester.view.physicalSize = s;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
  }

  Future<void> pumps(WidgetTester tester, [int n = 6]) async {
    for (var i = 0; i < n; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
  }

  /// A Mac window's top: the app's bar with 需要你 at its right end, an empty page under it.
  Widget app(MainState s, RappTheme theme) => RepaintBoundary(
        key: _shot,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(theme, textSize: 13, platform: TargetPlatform.macOS),
          builder: (context, child) => paperScope(context, theme, child!),
          home: Builder(builder: (context) {
            final t = RappTokens.of(context);
            return Scaffold(
              backgroundColor: t.bg,
              body: Column(children: [
                Container(
                  height: 48,
                  padding: const EdgeInsets.only(left: 16, right: 8),
                  decoration: BoxDecoration(border: Border(bottom: t.side(t.line))),
                  child: Row(children: [
                    Text('rApp', style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
                    const Spacer(),
                    SizedBox(height: 48, child: NeedsYouAnchor(state: s)),
                  ]),
                ),
                const Expanded(child: SizedBox()),
              ]),
            );
          }),
        ),
      );

  Map<String, dynamic> termsEv(List<(String, bool)> ts) => {
        'event': 'terms', 'id': 'm1', 'hosts': [],
        'terms': [
          for (final (id, blocked) in ts)
            {'id': 'term:pty:$id', 'name': id, 'command': 'claude', 'activity': 1, if (blocked) 'ps': {'state': 'blocked', 'seq': 3}},
        ],
      };

  /// A computer's state with devices mini (macOS) and NAS, every request answered at once.
  Future<(FakeTransport, MainState)> state(WidgetTester tester) async {
    final tmp = Directory.systemTemp.createTempSync('rt_entry_shots');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final t = FakeTransport();
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'mini', 'os': 'macos'},
        {'id': 'm2', 'name': 'NAS', 'os': 'linux'},
      ],
    });
    await tester.runAsync(flush);
    final now = DateTime(2026, 12, 25, 10);
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => now);
    addTearDown(s.dispose);
    t.onSend = (m) {
      if (m['req'] is int) t.emit({'event': 'error', 'req': m['req'], 'error': 'test'});
    };
    return (t, s);
  }

  Future<void> emit(WidgetTester tester, FakeTransport t, Map<String, dynamic> m) async {
    t.emit(m);
    await tester.runAsync(flush);
    await tester.pump();
  }

  Future<void> onMac(Future<void> Function() body) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    try {
      await body();
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  }

  testWidgets('01 需要你 with things waiting', skip: skip != null, (tester) async {
    await onMac(() async {
      size(tester, const Size(900, 560));
      final (t, s) = await state(tester);
      await tester.pumpWidget(app(s, RappTheme.matrix));
      await emit(tester, t, termsEv([('build', true), ('notes', false)]));
      // NAS goes offline.
      await emit(tester, t, {'event': 'presence', 'id': 'm2', 'online': true});
      await emit(tester, t, {'event': 'presence', 'id': 'm2', 'online': false});
      s.toggleCorner(Corner.needs);
      await pumps(tester);
      expect(find.byKey(const Key('needs-roundtable')), findsOneWidget);
      expect(find.byKey(const Key('need-row-term:pty:build')), findsOneWidget);
      await shot(tester, '01-desktop-needs-open-with-items');
      s.closeCorner();
      await pumps(tester);
      await tester.pumpWidget(const SizedBox());
    });
  });

  testWidgets('02 需要你 in a project with nothing waiting', skip: skip != null, (tester) async {
    await onMac(() async {
      size(tester, const Size(900, 420));
      final (t, s) = await state(tester);
      await tester.pumpWidget(app(s, RappTheme.matrix));
      await emit(tester, t, termsEv([('notes', false)]));
      final p = s.createProject('发版')!;
      s.addMember(p.id, const AppRef('m1', 'term:pty:notes', 'notes'));
      s.switchProject(p.id);
      await pumps(tester);
      expect(find.byKey(const Key('needs-you')), findsOneWidget);
      s.toggleCorner(Corner.needs);
      await pumps(tester);
      expect(find.byKey(const Key('needs-roundtable')), findsOneWidget);
      expect(find.text('没有需要你处理的事'), findsOneWidget);
      await shot(tester, '02-desktop-needs-open-empty');
      s.closeCorner();
      await pumps(tester);
      await tester.pumpWidget(const SizedBox());
    });
  });

  testWidgets('03 the round table over a Paper app', skip: skip != null, (tester) async {
    await onMac(() async {
      size(tester, const Size(900, 560));
      final tmp = Directory.systemTemp.createTempSync('rt_entry_shots');
      addTearDown(() => tmp.deleteSync(recursive: true));
      // No hub and no service here: the table says it has nowhere to read from, under its own bar.
      final s = MainState(hub: null, data: DataDir(tmp.path), prefs: UiPrefs()..theme = RappTheme.paper);
      addTearDown(s.dispose);
      await tester.pumpWidget(app(s, s.prefs.theme));
      s.toggleCorner(Corner.needs);
      await pumps(tester);
      await shot(tester, '03a-paper-needs-open');
      await tester.tap(find.byKey(const Key('needs-roundtable')));
      await tester.pumpAndSettle();
      expect(find.byType(RoundtablePage), findsOneWidget);
      final inside = tester.element(find.byKey(const Key('rt-no-source')));
      expect(RappTokens.of(inside).bg, tokensFor(RappTheme.paper).bg);
      await pumps(tester);
      await shot(tester, '03-paper-roundtable');
      await tester.tap(find.byKey(const Key('rt-back')));
      await tester.pumpAndSettle();
      await tester.pumpWidget(const SizedBox());
    });
  });

  testWidgets('04 the round table over a Hologram app', skip: skip != null, (tester) async {
    await onMac(() async {
      size(tester, const Size(900, 560));
      final tmp = Directory.systemTemp.createTempSync('rt_entry_shots');
      addTearDown(() => tmp.deleteSync(recursive: true));
      final s = MainState(hub: null, data: DataDir(tmp.path), prefs: UiPrefs()..theme = RappTheme.avatar);
      addTearDown(s.dispose);
      await tester.pumpWidget(app(s, s.prefs.theme));
      s.toggleCorner(Corner.needs);
      await pumps(tester);
      await tester.tap(find.byKey(const Key('needs-roundtable')));
      await tester.pumpAndSettle();
      final inside = tester.element(find.byKey(const Key('rt-no-source')));
      expect(RappTokens.of(inside).bg, tokensFor(RappTheme.avatar).bg);
      await pumps(tester);
      await shot(tester, '04-hologram-roundtable');
      await tester.tap(find.byKey(const Key('rt-back')));
      await tester.pumpAndSettle();
      await tester.pumpWidget(const SizedBox());
    });
  });
}
