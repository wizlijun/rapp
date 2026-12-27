// Pictures of the Hosts' avatars at the round table (rt-avatar, 12-25) for a person to look at: not a check, skipped
// unless asked for with
//   flutter test test/roundtable/rt_avatar_shots_test.dart --dart-define=RAPP_SHOTS_DIR=<a directory>
// It writes, per theme (matrix, paper):
// - canvas-<theme>.json: what the canvas page is given ({images, scene, theme}): rapp.patch({v: 1, seq: 0, images}) then
//   rapp.set(scene, {theme}). The seats as rtWithSeats puts them on, the avatars as RtAvatars draws them (two Hosts with a
//   picture of their own, the others their maze), every status once; laid out by hand on the template's one ring.
// - small-<theme>.png: the small avatars over the table (the row over a chat, the card of the one waiting, the narrow list).
// - chat-list-<theme>.png: the phone's chat list.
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
import 'package:rapp/chat/chat_source.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/chat_list_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/roundtable/roundtable_overlay.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';
import 'package:rapp/roundtable/rt_avatars.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../ui/paper_screens.dart' show loadShotFonts;
import 'fake_rt.dart';

const _dir = String.fromEnvironment('RAPP_SHOTS_DIR');
const _shot = Key('shot');

/// The Hosts at the table: every status once; mac2 and mac4 (and the offline mac5) with a picture of their own.
List<Map<String, Object?>> _hosts() => [
      hostJson('mac2', 0, name: '森·太一', status: 'needs_you', since: 900, honor: true,
          ask: {'msg': '要发 0.15.267 吗？', 'kind': 'permission', 'seq': 3}, last: {'at': 990, 'text': '要发 0.15.267 吗？', 'who': 'host'}),
      hostJson('win1', 1, name: '小红B', status: 'news', last: {'at': 980, 'text': '周报写好了，你看一眼。', 'who': 'host'}),
      hostJson('mac4', 2, name: '老布', status: 'working', lead: true, last: {'at': 970, 'text': '在改登录页。', 'who': 'host'}),
      hostJson('nas1', 3, name: '阿树', status: 'idle'),
      hostJson('mac3', 4, name: '阿远', status: 'offline', staleAt: 1000 - 3 * 3600, last: {'at': 100, 'text': '旧的一句', 'who': 'host'}),
      hostJson('mac5', 5, name: '小布', status: 'offline', staleAt: 1000 - 7200, last: {'at': 100, 'text': '下班了', 'who': 'host'}),
    ];

const _photos = {'mac2': 0, 'mac4': 1, 'mac5': 2};

/// A stand-in for a Host's own picture: a soft gradient with a figure, 320 px, as a PNG (big enough to be made smaller).
Future<Uint8List> _photo(int n) async {
  const px = 320.0;
  final rec = ui.PictureRecorder();
  final c = Canvas(rec);
  final hues = [(const Color(0xFFE8A87C), const Color(0xFF85586F)), (const Color(0xFF7FC8A9), const Color(0xFF3D5A80)), (const Color(0xFFF6D186), const Color(0xFFB85C38))][n];
  c.drawRect(const Rect.fromLTWH(0, 0, px, px),
      Paint()..shader = ui.Gradient.linear(Offset.zero, const Offset(px, px), [hues.$1, hues.$2]));
  final rng = math.Random(n + 7);
  for (var i = 0; i < 40; i++) {
    c.drawCircle(Offset(rng.nextDouble() * px, rng.nextDouble() * px), 4 + rng.nextDouble() * 18,
        Paint()..color = Colors.white.withValues(alpha: .08 + rng.nextDouble() * .12));
  }
  // Head and shoulders.
  final ink = Paint()..color = const Color(0xFF2B2D42).withValues(alpha: .85);
  c.drawCircle(const Offset(px / 2, px * .40), px * .17, ink);
  c.drawOval(Rect.fromCenter(center: const Offset(px / 2, px * .92), width: px * .70, height: px * .52), ink);
  final pic = rec.endRecording();
  final img = await pic.toImage(px.toInt(), px.toInt());
  final data = await img.toByteData(format: ui.ImageByteFormat.png);
  return data!.buffer.asUint8List();
}

/// The table laid out by hand on the template's one ring (an ellipse of 480×320 round the middle of a 1480×1140 container;
/// a seat 220×216): seats alternating left and right from the owner's end, the owner at the bottom, the summary in the
/// middle.
Map<String, Object?> _scene(ChatBoard b) {
  const cx = 740.0, cy = 520.0;
  const angles = [150.0, 30.0, 195.0, 345.0, 245.0, 295.0];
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
  final photos = <String, Uint8List>{};

  setUpAll(() async {
    if (_dir.isEmpty) return;
    Directory(_dir).createSync(recursive: true);
    await loadShotFonts();
  });

  HostProfiles profilesOf() => HostProfiles((id, _) async => {
        'name': id,
        'ledger': false,
        'at': 1,
        'today': <String, dynamic>{},
        'avatar': photos[id] == null ? null : {'tag': 'shot-$id', 'mime': 'image/png', 'data': base64.encode(photos[id]!)},
      });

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
    testWidgets('canvas data, small avatars and the chat list in ${theme.name}', skip: skip != null, (tester) async {
      await tester.runAsync(() async {
        for (final e in _photos.entries) {
          photos[e.key] = await _photo(e.value);
        }
      });
      final t = tokensFor(theme);
      final board = ChatBoard.fromJson({'hosts': _hosts(), 'honor': 'mac2', 'lead': 'mac4'});

      // The canvas: the avatars as the app draws them, the seats naming them.
      final pics = <String, RtPicture>{};
      await tester.runAsync(() async {
        for (final h in board.hosts) {
          final r = await rtDrawAvatar(t, h.name, h.device, photos[h.device]);
          pics[h.device] = (key: 'avatar:${h.device}:shot', answer: r.answer, photo: r.photo);
        }
      });
      final scene = rtWithSeats(_scene(board),
          w: w,
          board: board,
          metrics: const MetricBoard(),
          call: '峻哥',
          now: DateTime.fromMillisecondsSinceEpoch(1000 * 1000),
          avatarOf: (h) => pics[h.device]);
      File('$_dir/canvas-${theme.name}.json').writeAsStringSync(jsonEncode({
        'images': {for (final p in pics.values) p.key: p.answer},
        'scene': scene,
        'theme': canvasTheme(t),
        'sizes': {for (final e in pics.entries) e.key: base64Decode(e.value.answer['data'] as String).length},
      }));

      // The small avatars.
      tester.view.physicalSize = const Size(720, 760);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final profiles = profilesOf();
      addTearDown(profiles.dispose);
      final hosts = board.hosts;
      await tester.pumpWidget(RepaintBoundary(
        key: _shot,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(theme, textSize: 13, platform: TargetPlatform.macOS),
          builder: (context, child) => HostProfilesScope(profiles: profiles, child: paperScope(context, theme, child!)),
          home: Builder(builder: (context) {
            final tk = RappTokens.of(context);
            return Scaffold(
              backgroundColor: tk.bg,
              body: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                RtTopRow(covered: hosts, onPick: (_) {}, summary: rtSummary(w, board), onSummary: () {}),
                Padding(
                  padding: const EdgeInsets.all(12),
                  child: RtAskCard(host: hosts.first, actions: (_) => null, onSeeAll: () {}),
                ),
                Expanded(child: RtNarrowList(hosts: hosts, onOpen: (_) {})),
              ]),
            );
          }),
        ),
      ));
      await pumps(tester);
      await shot(tester, 'small-${theme.name}');

      // The phone's chat list.
      tester.view.physicalSize = const Size(390, 760);
      final tmp = Directory.systemTemp.createTempSync('rt_avatar_shots');
      addTearDown(() => tmp.deleteSync(recursive: true));
      final s = MainState(hub: null, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
      final nav = PhoneNav(s);
      addTearDown(() {
        nav.dispose();
        s.dispose();
      });
      await tester.pumpWidget(RepaintBoundary(
        key: _shot,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(theme),
          builder: (context, child) => HostProfilesScope(profiles: profiles, child: paperScope(context, theme, child!)),
          home: Scaffold(body: ChatListPage(state: s, nav: nav, source: _Source(_hosts()), refresh: const Duration(hours: 1))),
        ),
      ));
      await pumps(tester);
      await shot(tester, 'chat-list-${theme.name}');
      await tester.pumpWidget(const SizedBox());
    });
  }
}

class _Source implements ChatSource {
  _Source(this.hosts);
  final List<Map<String, Object?>> hosts;
  @override
  Future<ChatBoard> ls() async => ChatBoard.fromJson({'hosts': hosts});
  @override
  Future<ChatLog> log(String device, {int limit = 20, List<ChatSend> sent = const []}) async => ChatLog(device: device);
  @override
  Future<void> seen(String device) async {}
  @override
  Future<ChatSend> say(String? device, String text, {bool queue = false, String? trace}) async => ChatSend.notSent(text, 'x');
  @override
  Future<void> stop(String device) async {}
  @override
  Future<void> unsay(String device, int heldId) async {}
  @override
  Future<void> seat(List<String> order) async {}
  @override
  Future<int> first() async => 6;

  @override
  Future<void> setFirst(int n) async {}

  @override
  Future<void> honor(String device) async {}
}
