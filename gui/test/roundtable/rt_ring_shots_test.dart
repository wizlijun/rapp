// Pictures of the round table with 6, 7, 13 and 20 Hosts (rt-ring, 12-25), for a person to look at: not a check, skipped
// unless asked for with
//   flutter test test/roundtable/rt_ring_shots_test.dart --dart-define=RAPP_SHOTS_DIR=<a directory> \
//     --dart-define=RAPP_RING_SCENES=<where rust/canvas wrote scene-<n>.json>
// (cd rust && RAPP_RING_SCENES=<dir> cargo test -p rapp-canvas ring_shot_scenes). The scenes are the real derivation's
// (rust/canvas/src/derive/ring.rs, the default source, the first ring of 6); the seats get rapp.seat as the app gives it.
// For each count, in matrix and paper, it writes canvas-ring<n>-<theme>.json (what the canvas page is given) and
// over-ring<n>-<theme>.png (the app's bar over a Pad's window, see-through below it); crew/rt-ring-shots/harness/run.sh
// draws the page in WebKit and lays the bar on it.
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart' show canvasTheme;
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/roundtable/roundtable_page.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';
import 'package:rapp/roundtable/rt_avatars.dart';
import 'package:rapp/ui/tokens.dart';

import '../ui/paper_screens.dart' show loadShotFonts;
import 'fake_rt.dart';

const _dir = String.fromEnvironment('RAPP_SHOTS_DIR');
const _scenes = String.fromEnvironment('RAPP_RING_SCENES');
const _shot = Key('shot');

/// A Pad's window.
const _window = Size(1194, 834);

const _names = ['小布', '森·太一', '老布', '高桥·健二', '阿树', '阿远', '小红B', '阿青', '大橙', '小绿', '阿紫', '老金', '阿银',
  '小白', '阿黑', '小蓝', '阿灰', '老棕', '阿粉', '小黄'];

/// n Hosts in seats 0…n−1 (devices d0…): every state once in the first ring and again behind it; one behind on a device
/// this one never connected to. Started one day after another, so the rows behind are in that order.
List<Map<String, Object?>> _hosts(int n) => [
      for (var i = 0; i < n; i++)
        {
          ...switch (i % 6) {
            0 => hostJson('d$i', i, name: _names[i], status: 'news', honor: i == 0,
                last: {'at': 980, 'text': '周报写好了，要不要发给大家，你定。', 'who': 'host'}),
            1 => hostJson('d$i', i, name: _names[i], status: 'needs_you', since: 700, lead: i == 1,
                ask: {'msg': '登录页的改动要合进 main 吗？', 'kind': 'permission', 'seq': 5}),
            2 => hostJson('d$i', i, name: _names[i], status: 'working', since: 300, last: {'at': 990, 'text': '门禁在跑，还要 4 分钟。', 'who': 'host'}),
            3 => hostJson('d$i', i, name: _names[i], status: 'idle', last: {'at': 900, 'text': '收到，待命。', 'who': 'host'},
                fromHost: {'device': 'd2', 'label': _names[2], 'num': 'term:pty:d2', 'at': 990}),
            4 => hostJson('d$i', i, name: _names[i], status: 'offline', staleAt: 1000 - 2 * 3600, last: {'at': 100, 'text': '旧的一句', 'who': 'host'}),
            _ => hostJson('d$i', i, name: _names[i], status: 'idle', last: {'at': 900, 'text': '记下一个新想法。', 'who': 'host'}),
          },
          'joined': '2026-12-${(i + 1).toString().padLeft(2, '0')}',
          if (i == 9) ...{'status': 'offline', 'error': 'unknown device', 'device_name': 'NAS'},
        },
    ];

void main() {
  final skip = _dir.isEmpty || _scenes.isEmpty;
  final w = lookupChatL10n(const Locale('zh'));
  final now = DateTime.fromMillisecondsSinceEpoch(1000 * 1000);

  setUpAll(() async {
    if (skip) return;
    Directory(_dir).createSync(recursive: true);
    await loadShotFonts();
  });

  for (final theme in [RappTheme.matrix, RappTheme.paper]) {
    for (final n in [6, 7, 13, 20]) {
      testWidgets('$n Hosts in ${theme.name}', skip: skip, (tester) async {
        final t = tokensFor(theme);
        final board = ChatBoard.fromJson({'hosts': _hosts(n), 'honor': 'd0', 'lead': 'd1', 'first': 6});
        final derived = (jsonDecode(File('$_scenes/scene-$n.json').readAsStringSync()) as Map).cast<String, Object?>();
        final pics = <String, RtPicture>{};
        await tester.runAsync(() async {
          for (final h in board.hosts) {
            final r = await rtDrawAvatar(t, h.name, h.device, null);
            pics[h.device] = (key: 'avatar:${h.device}:shot', answer: r.answer, photo: r.photo);
          }
        });
        tester.view.physicalSize = _window;
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.reset);
        await tester.pumpWidget(RepaintBoundary(
          key: _shot,
          child: MaterialApp(
            debugShowCheckedModeBanner: false,
            color: Colors.transparent,
            theme: themeDataFor(theme, platform: TargetPlatform.iOS),
            builder: (context, child) => paperScope(context, theme, child!),
            home: Builder(builder: (context) {
              final tk = RappTokens.of(context);
              return Material(
                type: MaterialType.transparency,
                child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                  ColoredBox(color: tk.bg, child: RtBar(onBack: () {}, line: rtPresence(w, board))),
                  const Expanded(child: SizedBox()),
                ]),
              );
            }),
          ),
        ));
        await tester.pump(const Duration(milliseconds: 500));
        await tester.runAsync(() async {
          final b = tester.renderObject<RenderRepaintBoundary>(find.byKey(_shot));
          final img = await b.toImage(pixelRatio: 2);
          final data = await img.toByteData(format: ui.ImageByteFormat.png);
          File('$_dir/over-ring$n-${theme.name}.png').writeAsBytesSync(data!.buffer.asUint8List());
        });
        final metrics = MetricBoard(metrics: [
          for (final h in board.hosts) ...[
            Metric(who: h.device, name: 'load', abbr: 'LD', value: 60, level: MetricLevel.ok, at: 990, stale: false),
            Metric(who: h.device, name: 'quota', abbr: 'TK', value: 40, level: MetricLevel.ok, at: 990, stale: false),
          ],
        ]);
        final scene = rtWithSeats(derived, w: w, board: board, metrics: metrics, call: '峻哥', now: now, avatarOf: (h) => pics[h.device]);
        File('$_dir/canvas-ring$n-${theme.name}.json').writeAsStringSync(jsonEncode({
          'images': {for (final p in pics.values) p.key: p.answer},
          'scene': scene,
          'theme': canvasTheme(t),
        }));
        await tester.pumpWidget(const SizedBox());
      });
    }
  }
}
