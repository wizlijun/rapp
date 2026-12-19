// Shots of S2 (ui_m: gui/lib/ui/[m-z]) in English and Japanese, for the i18n acceptance check, and a glyph comparison:
// one line of Japanese drawn with the Japanese font fallback (fontFallbackFor(AppLanguage.ja, …)) and with the Chinese
// one, so 言, 続, 直 and 画 can be compared. Not part of the suite; skipped without RAPP_I18N_SHOTS:
//   RAPP_I18N_SHOTS=<dir> flutter test test/l10n/ui_m_shots_test.dart
// writes <dir>/side-panel-{en,ja}.png, <dir>/overview-{en,ja}.png and <dir>/glyphs-ja-vs-zh.png.
// Needs the macOS system fonts (Hiragino Sans, PingFang SC); where a font is missing its text draws as squares.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/ui_m/ui_m_words.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/side_panel.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

const _theme = RappTheme.westworld;
const _fonts = '/System/Library/Fonts';
const _pingFang = [
  '/System/Library/Fonts/PingFang.ttc',
  '/System/Library/AssetsV2/com_apple_MobileAsset_Font8/86ba2c91f017a3749571a82f2c6d890ac7ffb2fb.asset/AssetData/PingFang.ttc',
];

/// Face [index] of a TrueType collection as a font file of its own: a FontLoader takes a .ttc's first face only, and
/// PingFang.ttc starts with PingFang HK, STHeiti Medium.ttc with Heiti TC (traditional shapes), not the SC faces.
Uint8List _face(Uint8List ttc, int index) {
  final d = ByteData.sublistView(ttc);
  if (String.fromCharCodes(ttc.sublist(0, 4)) != 'ttcf') return ttc;
  final at = d.getUint32(12 + 4 * index);
  final n = d.getUint16(at + 4);
  final head = 12 + 16 * n;
  final tables = <(int, int, int, int)>[
    for (var i = 0; i < n; i++)
      (d.getUint32(at + 12 + 16 * i), d.getUint32(at + 16 + 16 * i), d.getUint32(at + 20 + 16 * i), d.getUint32(at + 24 + 16 * i)),
  ];
  var size = head;
  for (final t in tables) {
    size += (t.$4 + 3) & ~3;
  }
  final out = Uint8List(size);
  final o = ByteData.sublistView(out);
  out.setRange(0, 12, ttc, at);
  var pos = head;
  for (var i = 0; i < n; i++) {
    final t = tables[i];
    o
      ..setUint32(12 + 16 * i, t.$1)
      ..setUint32(16 + 16 * i, t.$2)
      ..setUint32(20 + 16 * i, pos)
      ..setUint32(24 + 16 * i, t.$4);
    out.setRange(pos, pos + t.$4, ttc, t.$3);
    pos += (t.$4 + 3) & ~3;
  }
  return out;
}

/// The faces actually loaded, printed for the check.
final _loaded = <String>[];

Future<void> _font(String family, List<(String, int)> files) async {
  final have = [for (final f in files) if (File(f.$1).existsSync()) f];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final (p, i) in have) {
    l.addFont(File(p).readAsBytes().then((b) => ByteData.sublistView(_face(b, i))));
    _loaded.add('$family <- ${p.split('/').last}#$i');
  }
  await l.load();
}

/// Real fonts under the family names tokens.dart asks for: Hiragino Sans (Japanese shapes) and PingFang SC (simplified
/// Chinese shapes), plus what the other shots load (Inter, JetBrains Mono, the icons).
Future<void> _loadFonts() async {
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';
  final pingFang = _pingFang.firstWhere((p) => File(p).existsSync(), orElse: () => _pingFang.first);
  await _font('JetBrains Mono', [('assets/fonts/JetBrainsMonoNL-Regular.ttf', 0), ('assets/fonts/JetBrainsMonoNL-Bold.ttf', 0)]);
  await _font('Inter', [('$_fonts/SFNS.ttf', 0)]);
  // Hiragino Sans W3 / W6 are each file's first face.
  await _font('Hiragino Sans', [('$_fonts/ヒラギノ角ゴシック W3.ttc', 0), ('$_fonts/ヒラギノ角ゴシック W6.ttc', 0)]);
  // PingFang SC Regular is face 3, Medium face 7 (HK, MO, TC, SC for each weight).
  await _font('PingFang SC', [(pingFang, 3), (pingFang, 7)]);
  await _font('Hiragino Sans GB', [('$_fonts/Hiragino Sans GB.ttc', 0)]);
  for (final f in ['SF Mono', 'Menlo', 'monospace']) {
    await _font(f, [('$_fonts/Menlo.ttc', 0)]);
  }
  await _font('MaterialIcons', [('$flutterRoot/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf', 0)]);
}

// ---- devices and their terminals, as the hub says them (as paper_screens.dart) ----

int get _now => DateTime.now().millisecondsSinceEpoch ~/ 1000;

Map<String, Object?> _term(String id, String name, String fg, String state,
        {Map<String, Object?>? ai, String? kind, String msg = '', int ago = 120, bool unread = false}) =>
    {
      'id': 'term:pty:$id', 'name': name, 'title': name, 'command': fg, 'fg': fg, 'panes': 1, 'attached': 0,
      'activity': _now - ago, 'dead': false, 'unread': unread, 'shell': false, 'reply': true,
      'ps': {'state': state, 'kind': ?kind, 'msg': msg, 'since': _now - ago, 'seq': 1},
      'ai': ?ai,
    };

Map<String, Object?> _ai(String prog, String model, [String? effort]) => {'prog': prog, 'model': model, 'effort': ?effort};

typedef _Device = ({String id, String name, String os, int headroom, List<Map<String, Object?>> terms});

/// The user's own names (device names, terminal titles, what an agent asks) in [l]'s language, so whatever Chinese is
/// left in a shot is the app's.
List<_Device> _devices(AppLanguage l) {
  final ja = l == AppLanguage.ja;
  String w(String en, String jp) => ja ? jp : en;
  return [
    (id: '900000001', name: w('Studio Mac', 'スタジオの Mac'), os: 'macos', headroom: 34, terms: [
      _term('a1', w('Review the login change', '言語設定の画面を直す'), 'claude', 'working',
          ai: _ai('claude', 'claude-opus-5-5', 'high'), ago: 300),
      _term('a2', w('Website copy', 'サイトの文言'), 'agy', 'blocked',
          ai: _ai('agy', 'gemini-4-neon-high'), kind: 'permission',
          msg: w('Edit website/index.html?', 'website/index.html を変更しますか？'), ago: 60),
      _term('a3', w('Fix CI', 'CI を直す'), 'codex', 'working', ago: 900),
    ]),
    (id: '900000002', name: w('Home server', '自宅のサーバー'), os: 'linux', headroom: 72, terms: [
      _term('b1', w('Sync layer rewrite', '同期レイヤーの書き直しを続ける'), 'claude', 'working',
          ai: _ai('claude', 'claude-fable-5-2', 'max'), ago: 1500),
      _term('b2', w('API docs', 'API ドキュメント'), 'codex', 'idle', ai: _ai('codex', 'gpt-6.2-sol', 'medium'), ago: 2400),
      _term('b3', w('Bulk rename', '一括リネーム'), 'opencode', 'done',
          ai: _ai('opencode', 'deepseek/deepseek-v4.1-flash#low'), ago: 200, unread: true),
    ]),
    (id: '900000003', name: w('GPU box', 'GPU サーバー'), os: 'linux', headroom: 12, terms: [
      _term('c1', w('Training log', '学習ログ'), 'zsh', 'idle', ago: 3600),
      _term('c2', w('Tidy notes', 'メモの整理'), 'claude', 'blocked',
          ai: _ai('claude', 'claude-haiku-5-5', 'medium'), kind: 'question',
          msg: w('Merge first or release first?', '先にマージ？それとも先にリリース？'), ago: 30),
    ]),
  ];
}

FakeTransport _hub(List<_Device> devices) {
  final t = FakeTransport();
  Map<String, Object?> terms(_Device d) => {
        'event': 'terms', 'id': d.id, 'path': 'lan', 'terms': d.terms,
        'hosts': [
          {
            'host': null,
            'launchers': ['Terminal'],
            'shells': [{'name': 'zsh', 'path': '/bin/zsh', 'default': true}],
          },
        ],
      };
  Map<String, Object?> load(_Device d) => {
        'event': 'load', 'id': d.id, 'at': _now, 'headroom': d.headroom, 'tightest': 'cpu', 'term': true,
        'items': {'cpu': {'busy': 100 - d.headroom}}, 'disks': const [], 'warnings': const [], 'history': const [],
      };
  _Device? of(Object? id) => devices.where((d) => d.id == id).firstOrNull;
  var sid = 0;
  t.onSend = (m) {
    final req = m['req'];
    void reply(Map<String, Object?> r) => t.emit({...r, 'req': ?req});
    final d = of(m['id']);
    switch (m['cmd']) {
      case 'hosts':
        reply({'event': 'hosts', 'hosts': [for (final d in devices) {'id': d.id, 'name': d.name, 'os': d.os}]});
        for (final d in devices) {
          t.emit({'event': 'presence', 'id': d.id, 'online': true});
          t.emit({'event': 'path', 'id': d.id, 'path': 'lan'});
          t.emit(terms(d));
          t.emit(load(d));
        }
      case 'apps' when d != null:
        reply({
          'event': 'apps', 'id': d.id, 'path': 'lan', 'apps': const [], 'os': d.os,
          'capabilities': {'graphical': false, 'applications': false},
        });
      case 'terms' when d != null:
        reply(terms(d));
      case 'load' when d != null:
        reply(load(d));
      case 'open':
        reply({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan'});
      default:
        if (req != null) reply({'event': 'error', 'error': 'not in this shot'});
    }
  };
  return t;
}

Future<void> _flush() async {
  for (var i = 0; i < 6; i++) {
    await Future<void>.delayed(Duration.zero);
  }
}

void main() {
  final dir = Platform.environment['RAPP_I18N_SHOTS'];
  final shot = GlobalKey(debugLabel: 'ui-m-shot');

  setUpAll(() async {
    if (dir == null) return;
    Directory(dir).createSync(recursive: true);
    await _loadFonts();
    debugPrint('fonts: ${_loaded.join('; ')}');
  });
  tearDown(() {
    uiMLanguageForTest = null;
    currentLanguageForTest = null;
  });

  Future<void> size(WidgetTester tester, Size s) async {
    await tester.binding.setSurfaceSize(s);
    tester.view.physicalSize = s;
    tester.view.devicePixelRatio = 1;
    addTearDown(() async {
      tester.view.resetPhysicalSize();
      tester.view.resetDevicePixelRatio();
      await tester.binding.setSurfaceSize(null);
    });
  }

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 2; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 200)));
      await tester.pump(const Duration(milliseconds: 600));
    }
  }

  Future<void> take(WidgetTester tester, String name) async {
    final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: 1);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  /// The state made in the real zone (the hub's events plan timers), with three devices on line.
  Future<MainState> withDevices(WidgetTester tester, AppLanguage l) async {
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    late MainState s;
    await tester.runAsync(() async {
      final tmp = Directory.systemTemp.createTempSync('ui_m_shots');
      Directory('${tmp.path}/local').createSync();
      File('${tmp.path}/local/service.json').writeAsStringSync('{"id":"dev1"}');
      s = MainState(
          hub: HubClient(_hub(_devices(l))), data: DataDir(tmp.path), prefs: UiPrefs()..theme = _theme, port: FakeSessionPort());
      addTearDown(() {
        s.dispose();
        try {
          tmp.deleteSync(recursive: true);
        } catch (_) {}
      });
      await _flush();
      await s.hub!.refreshHosts();
      for (var i = 0; i < 3; i++) {
        await _flush();
      }
    });
    return s;
  }

  Future<void> app(WidgetTester tester, AppLanguage l, Size s, Widget home) async {
    await size(tester, s);
    await tester.pumpWidget(RepaintBoundary(
      key: shot,
      child: MaterialApp(
        key: UniqueKey(),
        debugShowCheckedModeBanner: false,
        locale: l.locale,
        supportedLocales: supportedLocales,
        localizationsDelegates: l10nDelegates,
        theme: themeDataFor(_theme, textSize: 13, platform: TargetPlatform.macOS, language: l),
        home: home,
      ),
    ));
  }

  Future<void> on(Future<void> Function() body) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    try {
      await body();
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  }

  for (final l in [AppLanguage.en, AppLanguage.ja]) {
    testWidgets('side panel in ${l.name}', skip: dir == null, (tester) => on(() async {
          uiMLanguageForTest = l;
          currentLanguageForTest = l;
          final s = await withDevices(tester, l);
          await tester.runAsync(() async {
            for (final (d, a) in [('900000001', 'term:pty:a1'), ('900000001', 'term:pty:a2'), ('900000002', 'term:pty:b1')]) {
              s.openOrSwitch(d, a, a);
              await _flush();
            }
          });
          await app(tester, l, const Size(1000, 900), Scaffold(body: Builder(builder: (context) {
            final t = RappTokens.of(context);
            return Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              SidePanel(state: s, devicesTab: const SizedBox()),
              Expanded(child: ColoredBox(color: t.bg)),
            ]);
          })));
          await tester.pump();
          if (find.byKey(const Key('theme-dropdown')).evaluate().isEmpty) {
            await tester.tap(find.byKey(const Key('settings-fold')));
            await tester.pump();
          }
          await settle(tester);
          expect(tester.takeException(), isNull);
          await take(tester, 'side-panel-${l.name}.png');
          await tester.pumpWidget(const SizedBox());
        }));

    testWidgets('overview in ${l.name}', skip: dir == null, (tester) => on(() async {
          uiMLanguageForTest = l;
          currentLanguageForTest = l;
          final s = await withDevices(tester, l);
          s.overview = true;
          await app(tester, l, const Size(1700, 1000), Scaffold(body: SizedBox.expand(child: Overview(state: s))));
          await settle(tester);
          expect(tester.takeException(), isNull);
          await take(tester, 'overview-${l.name}.png');
          await tester.pumpWidget(const SizedBox());
        }));
  }

  testWidgets('glyphs: the Japanese fallback against the Chinese one', skip: dir == null, (tester) async {
    await size(tester, const Size(1500, 560));
    final base = themeDataFor(_theme, language: AppLanguage.zh).extension<RappTokens>()!.fontFallback;
    final ja = fontFallbackFor(AppLanguage.ja, base);
    final zh = fontFallbackFor(AppLanguage.zh, base);
    const line = '言 続 直 画 — 言語・続ける・直す・画面';
    Widget row(String label, List<String> fallback) => Padding(
          padding: const EdgeInsets.symmetric(vertical: 16),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            Text(label, style: const TextStyle(fontFamily: 'Inter', fontSize: 22, color: Color(0xFF555555))),
            Text(line,
                style: TextStyle(fontFamily: 'Inter', fontFamilyFallback: fallback, fontSize: 72, color: const Color(0xFF000000))),
          ]),
        );
    await tester.pumpWidget(RepaintBoundary(
      key: shot,
      child: Directionality(
        textDirection: TextDirection.ltr,
        child: Container(
          color: const Color(0xFFFFFFFF),
          padding: const EdgeInsets.all(32),
          alignment: Alignment.topLeft,
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            row('ja fallback: ${ja.join(', ')}', ja),
            row('zh fallback: ${zh.join(', ')}', zh),
          ]),
        ),
      ),
    ));
    await tester.pump();
    await take(tester, 'glyphs-ja-vs-zh.png');
    await tester.pumpWidget(const SizedBox());
  });
}
