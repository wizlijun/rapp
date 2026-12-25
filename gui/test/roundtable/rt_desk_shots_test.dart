// Pictures of the round table as sketches 03, 04 and 05 have it (rt-desk, 12-25), for a person to look at: not a check,
// skipped unless asked for with
//   flutter test test/roundtable/rt_desk_shots_test.dart --dart-define=RAPP_SHOTS_DIR=<a directory>
// For each of idle (03), needs-you (04), hold (05), right (03 with the seat of honour on the right) and free (two seats
// dragged by hand, with 排整齐 on the bar), in matrix and paper, it writes:
// - canvas-<shot>-<theme>.json: what the canvas page is given ({images, scene, theme}), the seats laid out as
//   rust/canvas/src/derive/ring.rs lays one ring out, the bars filled in;
// - over-<shot>-<theme>.png: the app's own layer over a Pad's window (1194×834): the bar on top, the card of what a Host
//   asks and the layer of a hold where the app puts them; see-through where the canvas is (the 1194×786 under the bar).
// The harness in crew/rt-desk-shots/harness draws the canvas page in WebKit and lays over-*.png on it.
// Also narrow-<theme>.png: a narrow window's list (the text's colour for has news).
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_pane.dart' show canvasTheme;
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/replies.dart';
import 'package:rapp/phone/reply_card.dart';
import 'package:rapp/phone/reply_model.dart';
import 'package:rapp/roundtable/roundtable_next.dart';
import 'package:rapp/roundtable/roundtable_overlay.dart';
import 'package:rapp/roundtable/roundtable_page.dart';
import 'package:rapp/roundtable/roundtable_scene.dart';
import 'package:rapp/roundtable/rt_spots.dart';
import 'package:rapp/roundtable/rt_avatars.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../ui/paper_screens.dart' show loadShotFonts;
import 'fake_rt.dart';

const _dir = String.fromEnvironment('RAPP_SHOTS_DIR');
const _shot = Key('shot');

/// A Pad's window, and the canvas under the round table's bar.
const _window = Size(1194, 834), _bar = 48.0;
final _canvas = Size(_window.width, _window.height - _bar);

/// The Hosts of sketch 03 in the seats ring.rs gives them: 0 and 1 nearest the owner, 4 and 5 farthest.
List<Map<String, Object?>> _hosts(String shot) {
  final needs = shot == 'needs';
  return [
    {
      ...hostJson('mac1', 0, name: '小布', status: needs ? 'idle' : 'news', honor: true,
        last: {'at': 980, 'text': '理好了。另外想到：周报也能从这儿出，要不要试一版？', 'who': 'host'}),
      // Roles (东家 12-25): PM of two projects by their ids; 老布 is the gardener.
      'roles': [{'role': 'pm', 'project': _rappId}, {'role': 'pm', 'project': _wizId}],
    },
    {...hostJson('mac4', 1, name: '老布', status: needs ? 'needs_you' : 'working', lead: true, since: 700,
        ask: needs ? {'msg': '登录页的改动要合进 main 吗？', 'kind': 'permission', 'seq': 5} : null,
        last: {'at': 970, 'text': '结论：先修登录，再合并。风险低。', 'who': 'host'}), 'roles': [{'role': 'gardener'}]},
    hostJson('mac2', 2, name: '森·太一', status: needs ? 'needs_you' : 'working', since: 300,
        ask: needs ? {'msg': '发 0.15.240？', 'kind': 'permission', 'seq': 3} : null,
        last: {'at': 990, 'text': needs ? '门禁是绿的，可以发 0.15.240。' : '门禁在跑，还要 4 分钟。', 'who': 'host'}),
    hostJson('win1', 3, name: '小红B', status: 'news',
        last: {'at': 985, 'text': needs ? '周报写好了。发给谁，你定。' : '周报写到一半，四点前给你。', 'who': 'host'},
        fromHost: {'device': 'mac2', 'label': '森·太一', 'num': 'term:pty:mac2', 'at': 960}),
    hostJson('nas1', 4, name: '阿树', status: 'idle', last: {'at': 900, 'text': '记下一个新想法，你有空再看。', 'who': 'host'}),
    hostJson('mac3', 5, name: '阿远', status: 'offline', staleAt: 1000 - 2 * 3600, last: {'at': 100, 'text': '旧的一句', 'who': 'host'}),
  ];
}

MetricBoard _metrics() {
  Metric m(String who, String name, String abbr, double v, {MetricLevel level = MetricLevel.ok, bool stale = false}) =>
      Metric(who: who, name: name, abbr: abbr, value: v, level: level, at: 990, stale: stale);
  return MetricBoard(metrics: [
    for (final (d, ld, tk) in [('mac1', 70.0, 55.0), ('mac4', 80.0, 90.0), ('mac2', 20.0, 45.0), ('win1', 60.0, 8.0), ('nas1', 90.0, 75.0)]) ...[
      m(d, 'load', 'LD', ld),
      m(d, 'quota', 'TK', tk, level: tk < 10 ? MetricLevel.danger : MetricLevel.ok),
    ],
    m('mac3', 'load', 'LD', 95, stale: true),
    m('mac3', 'quota', 'TK', 100, stale: true),
    m('me', 'health', 'HP', 78),
    m('me', 'attention', 'AT', 40),
  ], pick: const {'me': ['health', 'attention']});
}

/// One ring as ring.rs lays it out in the template's 1480×1140 container: the middle at (740, 564), seats from the
/// table ONE, the owner 320 under the middle; the faint line from the sides that face each other.
Map<String, Object?> _scene(ChatBoard b) {
  const cx = 740, cy = 564;
  const one = [(375, 200), (468, -71), (208, -288)];
  (int, int) at(int slot) => (cx + (slot.isEven ? -1 : 1) * one[slot ~/ 2].$1, cy + one[slot ~/ 2].$2);
  Map<String, Object?> node(String key, int x, int y, int w, int h, {Map<String, Object?>? data}) => {
        'id': 'rt/k/$key',
        'type': 'text',
        'x': x,
        'y': y,
        'width': w,
        'height': h,
        'rapp': {'v': 1, 'role': 'card', 'frame': 'rt', 'key': key, 'data': ?data},
      };
  final seated = rtSeated(b);
  final ids = {for (final h in seated) h.device};
  return {
    'nodes': [
      {'id': 'rt', 'type': 'group', 'x': 0, 'y': 0, 'width': 1480, 'height': 1140, 'label': '圆桌',
        'rapp': {'v': 1, 'role': 'frame', 'template': 'roundtable', 'data': {'rings': 1}}},
      for (final h in seated)
        node(rtSeatKey(h.device), at(h.seat!).$1 - 110, at(h.seat!).$2 - 108, 220, 216,
            data: {'ring': {'spot': 'seat', 'slot': h.seat, 'ring': 0, 'side': h.seat!.isEven ? 'left' : 'right'}}),
      node(rtMeKey, cx - 110, cy + 320 - 108, 220, 216, data: {'ring': {'spot': 'head'}}),
      node(rtSummaryKey, cx - 200, cy - 30, 400, 60, data: {'ring': {'spot': 'middle'}}),
    ],
    'edges': [
      for (final h in seated)
        if (rtLineFrom(h, ids, 1000) case final from?)
          () {
            final a = at(b.hosts.firstWhere((x) => x.device == from).seat!), z = at(h.seat!);
            final dx = z.$1 - a.$1, dy = z.$2 - a.$2;
            final (fs, ts) = dx.abs() >= dy.abs()
                ? (dx >= 0 ? ('right', 'left') : ('left', 'right'))
                : (dy >= 0 ? ('bottom', 'top') : ('top', 'bottom'));
            return {
              'id': 'rt/l/line:$from:${h.device}',
              'fromNode': 'rt/k/${rtSeatKey(from)}',
              'toNode': 'rt/k/${rtSeatKey(h.device)}',
              'fromSide': fs,
              'toSide': ts,
              'toEnd': 'none',
              'rapp': {'v': 1, 'role': 'link', 'record': 'line:$from:${h.device}', 'rel': 'says'},
            };
          }(),
    ],
    'rapp': {'v': 1, 'kind': 'scene', 'from': 'roundtable.canvas', 'at': 1000, 'seq': 1},
  };
}

/// Projects by their ids, as chat_ls gives them (uuids); the app shows them by these names.
const _rappId = '03a2e4b0-5f1c-4e21-9a77-1c0ffee00001', _wizId = '7b1d9c42-0e3a-4f55-8d10-1c0ffee00002';

void main() {
  final skip = _dir.isEmpty;
  final w = lookupChatL10n(const Locale('zh'));
  final now = DateTime.fromMillisecondsSinceEpoch(1000 * 1000);

  setUpAll(() async {
    if (_dir.isEmpty) return;
    Directory(_dir).createSync(recursive: true);
    await loadShotFonts();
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

  HostProfiles profilesOf() => HostProfiles((id, _) async => {'name': id, 'ledger': false, 'at': 1, 'today': <String, dynamic>{}});

  for (final theme in [RappTheme.matrix, RappTheme.paper]) {
    for (final name in ['idle', 'needs', 'hold', 'right', 'free']) {
      testWidgets('sketch $name in ${theme.name}', skip: skip, (tester) async {
        final t = tokensFor(theme);
        final board = ChatBoard.fromJson({'hosts': _hosts(name), 'honor': 'mac1', 'lead': 'mac4'});
        final pics = <String, RtPicture>{};
        await tester.runAsync(() async {
          for (final h in board.hosts) {
            final r = await rtDrawAvatar(t, h.name, h.device, null);
            pics[h.device] = (key: 'avatar:${h.device}:shot', answer: r.answer, photo: r.photo);
          }
        });
        // right: 上位在右手 (spec §5.1), the ring as the app mirrors it.
        // free: two seats put by hand (rt-desk 自由拖放), each where it was let go or the nearest free spot.
        final base = switch (name) {
          'right' => rtMirrored(_scene(board)),
          'free' => () {
              final s0 = _scene(board);
              final a = rtFreeSpot(s0, rtSeatKey('mac2'), 630, 90);
              final s1 = rtPlaced(s0, {'mac2': a});
              return rtPlaced(s1, {'mac2': a, 'win1': rtFreeSpot(s1, rtSeatKey('win1'), 1180, 880)});
            }(),
          _ => _scene(board),
        };
        final asking = name == 'needs' ? rtCardHost(board) : null;
        final held = name == 'hold' ? rtOnScreen(base, rtSeatKey('mac2'), _canvas) : null;

        // The app's layer first: the card's height as drawn says where it goes and what the page is told.
        tester.view.physicalSize = _window;
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.reset);
        final tmp = Directory.systemTemp.createTempSync('rt_desk_shots');
        addTearDown(() => tmp.deleteSync(recursive: true));
        final s = MainState(hub: null, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
        final replies = PhoneReplies(s);
        final profiles = profilesOf();
        addTearDown(() {
          replies.dispose();
          profiles.dispose();
          s.dispose();
        });
        final voice = FakeVoice()..heard = '发之前把更新说明也写了';
        Offset? spot;
        double cardH = 200;
        Widget layer() => RepaintBoundary(
              key: _shot,
              child: MaterialApp(
                debugShowCheckedModeBanner: false,
                color: Colors.transparent,
                theme: themeDataFor(theme, platform: TargetPlatform.iOS),
                builder: (context, child) => HostProfilesScope(profiles: profiles, child: paperScope(context, theme, child!)),
                home: Builder(builder: (context) {
                  final tk = RappTokens.of(context);
                  final card = asking == null
                      ? null
                      : RtAskCard(
                          key: const Key('card'),
                          host: asking,
                          attached: true,
                          onSeeAll: () {},
                          actions: (context) => ReplyActions(
                            item: HomeItem(
                                kind: HomeKind.waiting,
                                id: 'term\n${asking.device}\nt',
                                lamp: Lamp.waiting,
                                what: '',
                                program: 'claude',
                                device: asking.deviceName,
                                line: asking.ask!.msg,
                                since: 0,
                                button: HomeButton.goLook,
                                seq: asking.ask!.seq),
                            reply: CardReply(ReplyKind.approve,
                                target: ReplyTarget(asking.device, 't'), seq: asking.ask!.seq, allow: const ['y'], deny: const ['n']),
                            replies: replies,
                            words: (no: w.chatAskNo, yes: w.chatAskYes),
                          ),
                        );
                  return Material(
                    type: MaterialType.transparency,
                    child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                      ColoredBox(
                        color: tk.bg,
                        child: RtBar(
                          onBack: () {},
                          line: rtPresence(w, board),
                          // As the view has it: 排整齐 once a seat was put by hand, then the table's settings.
                          trailing: Row(mainAxisSize: MainAxisSize.min, children: [
                            if (name == 'free')
                              TextButton.icon(
                                  onPressed: () {},
                                  icon: const Icon(Icons.auto_awesome_mosaic_outlined, size: 18),
                                  label: Text(w.rtTidy)),
                            IconButton(onPressed: () {}, tooltip: w.rtSettings, icon: Icon(Icons.tune, color: tk.muted)),
                          ]),
                        ),
                      ),
                      Expanded(
                        child: Stack(children: [
                          if (card != null)
                            Positioned(left: spot?.dx ?? 16, top: spot?.dy ?? 16, width: rtCardWidth, child: card),
                          if (held != null)
                            Positioned(
                              left: held.left.clamp(rtCardEdge, _canvas.width - rtCardEdge - RtTalkLayer.width),
                              bottom: _canvas.height - held.top + rtCardGap,
                              child: RtTalkLayer(name: '森·太一', voice: voice),
                            ),
                        ]),
                      ),
                    ]),
                  );
                }),
              ),
            );
        if (asking != null) {
          await tester.pumpWidget(layer());
          await pumps(tester, 2);
          cardH = tester.getSize(find.byKey(const Key('card'))).height;
          spot = rtCardSpot(base, asking.device, _canvas, Size(rtCardWidth, cardH));
        }
        await tester.pumpWidget(layer());
        await pumps(tester);
        // The settle gate is open by now.
        await tester.pump(const Duration(milliseconds: 500));
        await shot(tester, 'over-$name-${theme.name}');

        final scene = rtWithSeats(base,
            w: w,
            board: board,
            metrics: _metrics(),
            call: '峻哥',
            now: now,
            holding: held == null ? null : 'mac2',
            card: asking == null || spot == null
                ? null
                : (device: asking.device, x: spot.dx.round(), y: spot.dy.round(), width: rtCardWidth.round(), height: cardH.round()),
            avatarOf: (h) => pics[h.device],
            projectName: (p) => {_rappId: 'rApp', _wizId: 'wiz'}[p]);
        File('$_dir/canvas-$name-${theme.name}.json').writeAsStringSync(jsonEncode({
          'images': {for (final p in pics.values) p.key: p.answer},
          'scene': scene,
          'theme': canvasTheme(t),
        }));
        await tester.pumpWidget(const SizedBox());
      });
    }

    testWidgets('a narrow list in ${theme.name}', skip: skip, (tester) async {
      tester.view.physicalSize = const Size(600, 640);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final profiles = profilesOf();
      addTearDown(profiles.dispose);
      final board = ChatBoard.fromJson({'hosts': _hosts('needs')});
      await tester.pumpWidget(RepaintBoundary(
        key: _shot,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(theme, platform: TargetPlatform.iOS),
          builder: (context, child) => HostProfilesScope(profiles: profiles, child: paperScope(context, theme, child!)),
          home: Builder(
            builder: (context) => Scaffold(
              backgroundColor: RappTokens.of(context).bg,
              body: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
                RtBar(onBack: () {}, line: rtPresence(w, board), trailing: RtSummaryButton(summary: rtSummary(w, board), onTap: () {})),
                Expanded(child: RtNarrowList(hosts: board.hosts, onOpen: (_) {})),
              ]),
            ),
          ),
        ),
      ));
      await pumps(tester);
      await shot(tester, 'narrow-${theme.name}');
      await tester.pumpWidget(const SizedBox());
    });
  }
}
