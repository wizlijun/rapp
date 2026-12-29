// Pictures of 你的头像 (owner-face, 12-29) for a person to look at: not a check, skipped unless asked for with
//   flutter test test/roundtable/rt_owner_face_shots_test.dart --dart-define=RAPP_SHOTS_DIR=<a directory>
// It writes, per theme (matrix, paper):
// - settings-none-<theme>.png, settings-face-<theme>.png: the settings block with no picture (the first letter) and with
//   one; settings-face-en-<theme>.png the same in English;
// - canvas-face-<theme>.json, canvas-noface-<theme>.json: what the canvas page is given ({images, scene, theme}) for a
//   table whose owner has a picture, and one whose owner has none; a harness draws them in WebKit (crew/owner-face-shots);
// - owner-face.png: the picture as rApp keeps it (made by ownerFacePng from a 900×700 stand-in photo).
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart' show Uint8List;
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart' show canvasTheme;
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/l10n/root/root_l10n.dart';
import 'package:rapp/pages/owner_face_section.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';
import 'package:rapp/roundtable/rt_avatars.dart';
import 'package:rapp/state/owner_face_doc.dart';
import 'package:rapp/ui/tokens.dart';

import '../ui/paper_screens.dart' show loadShotFonts;
import 'fake_rt.dart';

const _dir = String.fromEnvironment('RAPP_SHOTS_DIR');
const _shot = Key('shot');

/// A stand-in photo of a person, [w]×[h], as a PNG: a gradient, some light, head and shoulders.
Future<Uint8List> _photo(double w, double h) async {
  final rec = ui.PictureRecorder();
  final c = Canvas(rec);
  c.drawRect(Rect.fromLTWH(0, 0, w, h),
      Paint()..shader = ui.Gradient.linear(Offset.zero, Offset(w, h), [const Color(0xFF9AD0EC), const Color(0xFF1F4E79)]));
  final rng = math.Random(3);
  for (var i = 0; i < 60; i++) {
    c.drawCircle(Offset(rng.nextDouble() * w, rng.nextDouble() * h), 6 + rng.nextDouble() * 30,
        Paint()..color = Colors.white.withValues(alpha: .05 + rng.nextDouble() * .12));
  }
  final skin = Paint()..color = const Color(0xFFF1C27D);
  final coat = Paint()..color = const Color(0xFF2B2D42);
  c.drawOval(Rect.fromCenter(center: Offset(w / 2, h * .98), width: h * .78, height: h * .56), coat);
  c.drawCircle(Offset(w / 2, h * .42), h * .19, skin);
  c.drawArc(Rect.fromCircle(center: Offset(w / 2, h * .38), radius: h * .2), math.pi, math.pi, true, Paint()..color = const Color(0xFF3B2416));
  final pic = rec.endRecording();
  final img = await pic.toImage(w.toInt(), h.toInt());
  final data = await img.toByteData(format: ui.ImageByteFormat.png);
  return data!.buffer.asUint8List();
}

List<Map<String, Object?>> _hosts() => [
      hostJson('mac2', 0, name: '森·太一', status: 'needs_you', honor: true,
          ask: {'msg': '要发 0.15.296 吗？', 'kind': 'permission', 'seq': 3}, last: {'at': 990, 'text': '要发 0.15.296 吗？', 'who': 'host'}),
      hostJson('win1', 1, name: '小红B', status: 'news', last: {'at': 980, 'text': '周报写好了，你看一眼。', 'who': 'host'}),
      hostJson('mac4', 2, name: '老布', status: 'working', lead: true, last: {'at': 970, 'text': '在改登录页。', 'who': 'host'}),
      hostJson('nas1', 3, name: '阿树', status: 'idle'),
    ];

/// The table laid out by hand on one ring (as rt_avatar_shots_test.dart), the owner at the bottom.
Map<String, Object?> _scene(ChatBoard b) {
  const cx = 740.0, cy = 520.0;
  const angles = [150.0, 30.0, 195.0, 345.0];
  Map<String, Object?> node(String key, double x, double y, double w, double h, {Map<String, Object?>? data}) => {
        'id': 'rt/k/$key',
        'type': 'text',
        'x': x.round(),
        'y': y.round(),
        'width': w.round(),
        'height': h.round(),
        'rapp': {'v': 1, 'role': 'card', 'frame': 'rt', 'key': key, 'data': ?data},
      };
  return {
    'nodes': [
      {'id': 'rt', 'type': 'group', 'x': 0, 'y': 0, 'width': 1480, 'height': 1140, 'label': '圆桌',
        'rapp': {'v': 1, 'role': 'frame', 'template': 'roundtable', 'data': {'rings': 1}}},
      for (final h in rtSeated(b))
        node(rtSeatKey(h.device), cx + 480 * math.cos(angles[h.seat!] * math.pi / 180) - 110,
            cy + 320 * math.sin(angles[h.seat!] * math.pi / 180) - 108, 220, 216,
            data: {'ring': {'side': h.seat!.isEven ? 'left' : 'right'}}),
      node(rtMeKey, cx - 110, cy + 320 + 40 - 108, 220, 216),
      node(rtSummaryKey, cx - 200, cy - 30, 400, 60),
    ],
    'edges': <Object?>[],
    'rapp': {'v': 1, 'kind': 'scene', 'from': 'roundtable.canvas', 'at': 1000, 'seq': 1},
  };
}

void main() {
  final skip = _dir.isEmpty ? 'pictures only on request (RAPP_SHOTS_DIR)' : null;
  final w = lookupChatL10n(const Locale('zh'));
  late Directory tmp;
  Uint8List? face;

  setUpAll(() async {
    if (_dir.isEmpty) return;
    Directory(_dir).createSync(recursive: true);
    await loadShotFonts();
  });
  setUp(() => tmp = Directory.systemTemp.createTempSync('owner_face_shots'));
  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> shot(WidgetTester tester, String name) async {
    await tester.runAsync(() async {
      final b = tester.renderObject<RenderRepaintBoundary>(find.byKey(_shot));
      final img = await b.toImage(pixelRatio: 2);
      final data = await img.toByteData(format: ui.ImageByteFormat.png);
      File('$_dir/$name.png').writeAsBytesSync(data!.buffer.asUint8List());
    });
  }

  Future<void> pumps(WidgetTester tester, [int n = 6]) async {
    for (var i = 0; i < n; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump(const Duration(milliseconds: 100));
    }
  }

  for (final theme in [RappTheme.matrix, RappTheme.paper]) {
    testWidgets('settings and canvas data in ${theme.name}', skip: skip != null, (tester) async {
      await tester.runAsync(() async {
        face ??= await ownerFacePng(await _photo(900, 700));
      });
      File('$_dir/owner-face.png').writeAsBytesSync(face!);
      final t = tokensFor(theme);
      final board = ChatBoard.fromJson({'hosts': _hosts(), 'honor': 'mac2', 'lead': 'mac4'});

      // The canvas: with the owner's picture, and without.
      final doc = OwnerFaceDoc(deviceDir: () => tmp.path)..set(face);
      final owner = rtOwnerPicture(doc)!;
      for (final (name, me) in [('face', owner), ('noface', null)]) {
        final scene = rtWithSeats(_scene(board),
            w: w, board: board, metrics: const MetricBoard(), call: '峻哥', now: DateTime.fromMillisecondsSinceEpoch(1000 * 1000), owner: me);
        File('$_dir/canvas-$name-${theme.name}.json').writeAsStringSync(jsonEncode({
          'images': {if (me != null) me.key: me.answer},
          'scene': scene,
          'theme': canvasTheme(t),
        }));
      }

      // The settings block: none, a picture, a picture in English.
      tester.view.physicalSize = const Size(460, 230);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final none = OwnerFaceDoc(deviceDir: () => '${tmp.path}/none');
      for (final (name, d, locale) in [('settings-none', none, 'zh'), ('settings-face', doc, 'zh'), ('settings-face-en', doc, 'en')]) {
        await tester.pumpWidget(RepaintBoundary(
          key: _shot,
          child: MaterialApp(
            debugShowCheckedModeBanner: false,
            locale: Locale(locale),
            localizationsDelegates: RootL10n.localizationsDelegates,
            supportedLocales: RootL10n.supportedLocales,
            theme: themeDataFor(theme, textSize: 13, platform: TargetPlatform.macOS),
            home: Builder(builder: (context) {
              final tk = RappTokens.of(context);
              return Scaffold(
                backgroundColor: tk.bg,
                body: Padding(
                  padding: const EdgeInsets.all(8),
                  child: OwnerFaceSection(doc: d, pick: () async => null, name: '峻哥'),
                ),
              );
            }),
          ),
        ));
        await pumps(tester);
        await shot(tester, '$name-${theme.name}');
      }
    });
  }
}
