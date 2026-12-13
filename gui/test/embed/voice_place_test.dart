// SF-261213-19: the hold-to-talk panel and the Mac's voice column stay on screen wherever the control is — above it as
// before when there is room, else below it, the slide and the hint turned round.
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/composer_panel.dart';
import 'package:rapp/embed/flutter_editor.dart';
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/voice_button.dart';
import 'package:rapp/embed/voice_overlay.dart';
import 'package:rapp/embed/voice_ring.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import 'voice_button_test.dart' show FakeVoice;

const _long = '今天下午三点我们在三楼的会议室开会，讨论下一版的发布计划，请大家带上各自负责部分的进度和遇到的问题，'
    '会后我会把纪要发到群里，没来的同事记得看一下，有什么想补充的也可以直接在群里说。';

/// A screen: its size, the system's insets (status bar, home bar), the keyboard.
class _Screen {
  const _Screen(this.name, this.size, {this.top = 0, this.bottom = 0, this.keyboard = 0});
  final String name;
  final Size size;
  final double top, bottom, keyboard;

  /// What nothing covers.
  Rect get visible => Rect.fromLTRB(0, top, size.width, size.height - (keyboard > bottom ? keyboard : bottom));
}

const _phone = _Screen('手机竖屏 390×844', Size(390, 844), top: 47, bottom: 34);
const _padLand = _Screen('iPad 横屏 1194×834', Size(1194, 834), top: 24, bottom: 20);
const _padPort = _Screen('iPad 竖屏 834×1194', Size(834, 1194), top: 24, bottom: 20);
const _duo = _Screen('Duo 展开横屏 951×669', Size(951, 669), top: 24, bottom: 16);
const _phoneKb = _Screen('手机竖屏 + 键盘 300', Size(390, 844), top: 47, bottom: 34, keyboard: 300);
const _padKb = _Screen('iPad 横屏 + 键盘 300', Size(1194, 834), top: 24, bottom: 20, keyboard: 300);

void _screen(WidgetTester tester, _Screen s) {
  tester.view.physicalSize = s.size;
  tester.view.devicePixelRatio = 1;
  tester.view.padding = FakeViewPadding(top: s.top, bottom: s.bottom);
  tester.view.viewInsets = FakeViewPadding(bottom: s.keyboard);
  addTearDown(tester.view.reset);
}

void _inside(WidgetTester tester, Rect area, List<String> keys, String why) {
  for (final k in keys) {
    final f = find.byKey(Key(k));
    expect(f, findsOneWidget, reason: '$k shows ($why)');
    final r = tester.getRect(f);
    expect(r.left >= area.left - .01 && r.top >= area.top - .01 && r.right <= area.right + .01 && r.bottom <= area.bottom + .01,
        isTrue,
        reason: '$k $r lies in $area ($why)');
  }
}

void main() {
  group('VoicePanel', () {
    const stage = Size(390, 844);
    const need = 144.0;

    test('room above: it grows up as before, whatever the room below', () {
      final p = VoicePanel(stage: stage, anchor: const Rect.fromLTWH(16, 700, 358, 64), right: true, need: need);
      final old = VoicePanel(stage: stage, anchor: const Rect.fromLTWH(16, 700, 358, 64), right: true);
      expect(p.below, isFalse);
      expect(p.send, old.send);
      expect(p.cancel, old.cancel);
      expect(p.edit, old.edit);
      expect(p.wordsEdge, old.top - VoicePanel.gap);
    });

    test('no room above: 取消 | 编辑 8 under the send bar, the words 8 under them; a slide down picks, up sends', () {
      final p = VoicePanel(
          stage: stage, anchor: const Rect.fromLTWH(16, 55, 358, 64), right: true, visible: const Rect.fromLTRB(0, 47, 390, 810), need: need);
      expect(p.below, isTrue);
      expect(p.cancel.top, p.send.bottom + VoicePanel.gap);
      expect(p.edit.top, p.send.bottom + VoicePanel.gap);
      expect(p.wordsEdge, p.cancel.bottom + VoicePanel.gap);
      expect(p.bubbleRoom, greaterThanOrEqualTo(need));
      expect(p.pick(p.probe(VoicePick.cancel)), VoicePick.cancel);
      expect(p.pick(p.probe(VoicePick.edit)), VoicePick.edit);
      expect(p.pick(p.thumb), VoicePick.send);
      // Up and out past the top: still send, never 取消 or 编辑.
      expect(p.pick(Offset(60, p.send.top - 40)), VoicePick.send);
      expect(p.pick(Offset(330, p.send.top - 40)), VoicePick.send);
      expect(p.pick(Offset(60, p.send.bottom + 2)), VoicePick.send);
      expect(p.pick(Offset(60, p.send.bottom + 6)), VoicePick.cancel);
    });

    test('room on neither side: the side with more, the words held to it (fewer lines)', () {
      final p = VoicePanel(stage: const Size(390, 300), anchor: const Rect.fromLTWH(16, 110, 358, 64), right: true, need: need);
      expect(p.below, isTrue, reason: 'below 126 − 72 = 54 > above 110 − 72 = 38');
      expect(p.bubbleRoom, 300 - 174 - 72);
      final line = voiceLineHeight(TextScaler.noScaling);
      expect(voiceBubbleLines(p.bubbleRoom, line), 1);
      expect(voiceBubbleLines(need, line), 4);
      expect(voiceBubbleHeight(line), closeTo(need, 1));
    });

    test('kept to the visible part sideways', () {
      final p = VoicePanel(
          stage: const Size(1194, 834), anchor: const Rect.fromLTWH(1100, 600, 56, 56), right: true,
          visible: const Rect.fromLTRB(0, 0, 1000, 834));
      expect(p.send.right, lessThanOrEqualTo(1000));
    });

    test('refit: the side stays while it has room; the keyboard taking it chooses again', () {
      final p = VoicePanel(stage: stage, anchor: const Rect.fromLTWH(16, 300, 358, 64), right: true, need: need);
      expect(p.below, isFalse);
      // A change that leaves room above: the same side.
      final q = p.refit(const Rect.fromLTRB(0, 47, 390, 600));
      expect(q.below, isFalse);
      expect(q.cancel, p.cancel);
      expect(identical(q.refit(const Rect.fromLTRB(0, 47, 390, 600)), q), isTrue);
      // Down below, the keyboard comes and takes the room: up again.
      final d = VoicePanel(stage: stage, anchor: const Rect.fromLTWH(16, 120, 358, 64), right: true, need: need,
          visible: const Rect.fromLTRB(0, 47, 390, 844));
      expect(d.below, isTrue);
      expect(d.refit(const Rect.fromLTRB(0, 47, 390, 844 - 300)).below, isTrue, reason: 'still room below');
      final e = VoicePanel(stage: stage, anchor: const Rect.fromLTWH(16, 300, 358, 64), right: true, need: need, below: true);
      expect(e.refit(const Rect.fromLTRB(0, 0, 390, 400)).below, isFalse);
    });
  });

  group('touch', () {
    late FakeVoice voice;
    late RemoteSession rs;
    late VoiceHold hold;
    late List<String> sent, edited;

    setUp(() {
      voice = FakeVoice();
      rs = RemoteSession(1, 'Safari');
      sent = [];
      edited = [];
      hold = VoiceHold(
        voice: voice,
        send: (t, _) {
          sent.add(t);
          return null;
        },
        edit: (t, _) => edited.add(t),
        composer: () => rs.composer,
      );
    });

    tearDown(() {
      hold.dispose();
      rs.dispose();
      voice.dispose();
    });

    // The stage at [stage] on the screen, the control at [button] in it, the overlay over all of it.
    Widget app(Rect stage, Rect button) => MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          home: Material(
            child: Stack(children: [
              Positioned.fromRect(
                rect: stage,
                child: Stack(children: [
                  Positioned.fromRect(
                    rect: button,
                    child: voiceHoldArea(hold, child: const ColoredBox(key: Key('the-control'), color: Color(0xFF00FF00))),
                  ),
                  Positioned.fill(child: VoiceOverlay(hold: hold, voice: voice)),
                ]),
              ),
            ]),
          ),
        );

    Future<TestGesture> pressAndSay(WidgetTester tester) async {
      final g = await tester.startGesture(tester.getCenter(find.byKey(const Key('the-control'))));
      await tester.pump();
      voice.partial(_long);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      return g;
    }

    Future<void> lift(WidgetTester tester, TestGesture g) async {
      await g.up();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
    }

    const panelKeys = ['voice-send', 'voice-cancel', 'voice-edit', 'voice-bubble'];

    void touchTest(String name, Future<void> Function(WidgetTester) body) => testWidgets(name, (tester) async {
          debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
          tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async => null);
          try {
            await body(tester);
          } finally {
            tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null);
            debugDefaultTargetPlatformOverride = null;
          }
        });

    // [s]'s stage: the whole screen, or for 上下拆格 the top half.
    for (final (s, half) in [
      (_phone, false), (_padLand, false), (_padPort, false), (_duo, false), (_padLand, true), (_phoneKb, false), (_padKb, false),
    ]) {
      final what = '${s.name}${half ? ' 上下拆格的上半格' : ''}';
      for (final (wide, right) in [(true, true), (false, true), (false, false)]) {
        final shape = wide ? '整行' : (right ? '右边方块' : '左边方块');
        Rect stageOf() => half ? Rect.fromLTWH(0, 0, s.size.width, s.size.height / 2) : Offset.zero & s.size;
        Rect buttonAt(Rect stage, double y) => wide
            ? Rect.fromLTWH(16, y, stage.width - 32, 64)
            : Rect.fromLTWH(right ? stage.width - 80 - 56 : 80, y, 56, 56);

        touchTest('$what，$shape：控件贴着顶部 → 面板整个在看得见的地方，长在下面', (tester) async {
          _screen(tester, s);
          final stage = stageOf();
          final top = s.top + 8; // just under the status bar, in the whole screen or its top half
          await tester.pumpWidget(app(stage, buttonAt(stage, top)));
          final g = await pressAndSay(tester);
          final area = s.visible.intersect(stage);
          _inside(tester, area, panelKeys, what);
          final send = tester.getRect(find.byKey(const Key('voice-send')));
          expect(tester.getRect(find.byKey(const Key('voice-cancel'))).top, send.bottom + VoicePanel.gap);
          expect(tester.getRect(find.byKey(const Key('voice-bubble'))).top,
              tester.getRect(find.byKey(const Key('voice-cancel'))).bottom + VoicePanel.gap);
          expect(find.text(voiceHintBelow), findsOneWidget);
          await lift(tester, g);
        });

        touchTest('$what，$shape：控件在底部 → 和改前一样长在上面', (tester) async {
          _screen(tester, s);
          final stage = stageOf();
          final bottom = half ? stage.bottom - 8 : s.visible.bottom - 8;
          final button = buttonAt(stage, bottom - (wide ? 64 : 56));
          await tester.pumpWidget(app(stage, button));
          final g = await pressAndSay(tester);
          _inside(tester, s.visible.intersect(stage), panelKeys, what);
          final old = VoicePanel(stage: stage.size, anchor: button, right: button.center.dx > stage.width / 2);
          expect(tester.getRect(find.byKey(const Key('voice-send'))), old.send.shift(stage.topLeft));
          expect(tester.getRect(find.byKey(const Key('voice-cancel'))), old.cancel.shift(stage.topLeft));
          expect(tester.getRect(find.byKey(const Key('voice-edit'))), old.edit.shift(stage.topLeft));
          expect(tester.getRect(find.byKey(const Key('voice-bubble'))).bottom, old.top - VoicePanel.gap + stage.top);
          expect(find.text('松手 发送'), findsOneWidget);
          await lift(tester, g);
        });
      }
    }

    touchTest('长在下面时：往下拖到「取消」「编辑」才算，往上拖还是发送', (tester) async {
      _screen(tester, _phone);
      await tester.pumpWidget(app(Offset.zero & _phone.size, const Rect.fromLTWH(16, 55, 358, 64)));
      final g = await pressAndSay(tester);
      Offset c(String k) => tester.getCenter(find.byKey(Key(k)));
      final cancel = c('voice-cancel'), edit = c('voice-edit'), send = tester.getRect(find.byKey(const Key('voice-send')));
      expect(cancel.dy, greaterThan(send.bottom));
      await g.moveTo(Offset(cancel.dx, send.top - 30)); // up, on 取消's side
      await tester.pump();
      expect(find.text(voiceHintBelow), findsOneWidget);
      await g.moveTo(Offset(edit.dx, 4)); // far up, on 编辑's side
      await tester.pump();
      expect(find.text(voiceHintBelow), findsOneWidget);
      await g.moveTo(cancel);
      await tester.pump();
      expect(find.text('松手 取消'), findsOneWidget);
      await g.moveTo(edit);
      await tester.pump();
      expect(find.text('松手 改一改再发'), findsOneWidget);
      voice.stopResult = _long;
      await lift(tester, g);
      expect(edited, [_long]);
      expect(sent, isEmpty);
    });

    touchTest('长在下面时，滑到「取消」松手什么都不发', (tester) async {
      _screen(tester, _phone);
      await tester.pumpWidget(app(Offset.zero & _phone.size, const Rect.fromLTWH(16, 55, 358, 64)));
      final g = await pressAndSay(tester);
      await g.moveTo(tester.getCenter(find.byKey(const Key('voice-cancel'))));
      await tester.pump();
      await lift(tester, g);
      expect(sent, isEmpty);
      expect(edited, isEmpty);
      expect(voice.cancelled, isTrue);
    });

    touchTest('说话过程中位置不动；键盘弹起占掉下面的地方才换到上面', (tester) async {
      _screen(tester, _phone);
      await tester.pumpWidget(app(Offset.zero & _phone.size, const Rect.fromLTWH(16, 300, 358, 64)));
      final g = await tester.startGesture(tester.getCenter(find.byKey(const Key('the-control'))));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      final cancel = tester.getRect(find.byKey(const Key('voice-cancel')));
      expect(cancel.bottom, lessThan(300), reason: 'room above at 300: up, as before');
      for (final n in [10, 40, 80, _long.length]) {
        voice.partial(_long.substring(0, n));
        await tester.pump();
        expect(tester.getRect(find.byKey(const Key('voice-cancel'))), cancel);
      }
      await lift(tester, g);

      // At 250 with the keyboard down: too little room above (250 − 47 − 72 < 4 lines), so below. The keyboard
      // comes up mid-hold to 324 and leaves no room there: up, the words held to what fits (3 lines).
      await tester.pumpWidget(app(Offset.zero & _phone.size, const Rect.fromLTWH(16, 250, 358, 64)));
      final h = await pressAndSay(tester);
      expect(tester.getRect(find.byKey(const Key('voice-cancel'))).top, 314 + VoicePanel.gap, reason: 'below');
      tester.view.viewInsets = const FakeViewPadding(bottom: 844 - 324);
      await tester.pump();
      expect(tester.getRect(find.byKey(const Key('voice-cancel'))).bottom, 250 - VoicePanel.gap,
          reason: 'the keyboard took the room below');
      _inside(tester, const Rect.fromLTRB(0, 47, 390, 324), panelKeys, 'keyboard up mid-hold');
      await lift(tester, h);
    });
  });

  group('desktop', () {
    late FakeTransport t;
    late HubClient hub;
    late FakeSessionPort port;
    late MainState es;
    late Directory tmp;
    late RemoteSession rs;
    late FakeVoice voice;

    setUp(() async {
      tmp = Directory.systemTemp.createTempSync('voice_place_test');
      t = FakeTransport();
      hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini'},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      port = FakeSessionPort();
      voice = FakeVoice();
      es = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port, voice: voice);
      rs = RemoteSession(1, 'Safari');
    });

    tearDown(() {
      rs.dispose();
      es.dispose();
      tmp.deleteSync(recursive: true);
    });

    Widget app(Rect stage) => MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          home: Scaffold(
            body: Stack(children: [
              Positioned.fromRect(
                rect: stage,
                child: Stack(children: composerLayer(state: es, session: rs, port: port, editor: FlutterEditor.new)),
              ),
            ]),
          ),
        );

    final hold = find.byKey(const Key('voice-hold'));
    const columnKeys = ['voice-bubble', 'voice-edit', 'voice-cancel', 'voice-line'];

    Future<TestGesture> press(WidgetTester tester) async {
      final g = await tester.startGesture(tester.getCenter(hold));
      await tester.pump();
      voice.partial(_long);
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      return g;
    }

    Future<void> lift(WidgetTester tester, TestGesture g) async {
      await g.up();
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 300));
      await tester.pump(const Duration(milliseconds: 300));
    }

    void desktopTest(String name, Future<void> Function(WidgetTester) body) {
      for (final platform in [TargetPlatform.macOS, TargetPlatform.windows]) {
        testWidgets('${platform.name}: $name', (tester) async {
          debugDefaultTargetPlatformOverride = platform;
          try {
            await body(tester);
          } finally {
            debugDefaultTargetPlatformOverride = null;
          }
        });
      }
    }

    const window = Size(1200, 900);
    final all = Offset.zero & window;
    for (final (name, stage) in [
      ('输入行在窗口顶部', const Rect.fromLTWH(100, 0, 1000, 90)),
      ('输入行在窗口左上角（左边缘）', const Rect.fromLTWH(0, 0, 360, 90)),
      ('输入行在窗口右上角（右边缘）', const Rect.fromLTWH(1200.0 - 360, 0, 360, 90)),
      ('窄窗口顶部', const Rect.fromLTWH(0, 0, 300, 90)),
    ]) {
      desktopTest('$name → 气泡、「编辑」「取消」、提示字都在窗口里，放在输入行下面', (tester) async {
        _screen(tester, const _Screen('mac', window));
        await tester.pumpWidget(app(stage));
        final row = tester.getRect(hold);
        final g = await press(tester);
        _inside(tester, all.deflate(8), columnKeys, name);
        final line = tester.getRect(find.byKey(const Key('voice-line')));
        expect(line.top, greaterThanOrEqualTo(row.bottom + 8 - .01), reason: 'under the row');
        expect(tester.getRect(find.byKey(const Key('voice-bubble'))).top,
            greaterThan(tester.getRect(find.byKey(const Key('voice-cancel'))).bottom), reason: 'the bubble farthest');
        expect(find.text(voiceHintBelow), findsOneWidget);
        await lift(tester, g);
      });
    }

    for (final (name, stage) in [
      ('输入行在窗口底部', const Rect.fromLTWH(100, 200, 1000, 700)),
      ('输入行在窗口左下角', const Rect.fromLTWH(0, 500, 360, 400)),
      ('输入行在窗口右下角', const Rect.fromLTWH(1200.0 - 360, 500, 360, 400)),
    ]) {
      desktopTest('$name → 和改前一样在输入行上方、右端对齐', (tester) async {
        _screen(tester, const _Screen('mac', window));
        await tester.pumpWidget(app(stage));
        final g = await press(tester);
        _inside(tester, all, columnKeys, name);
        final column = tester.getRect(find.byKey(const Key('voice-above')));
        // The row's top right: the column's bottom right stands 8 above it, as before.
        final row = tester.getRect(find.ancestor(of: hold, matching: find.byType(Row)).first);
        expect(column.bottom, row.top - 8);
        expect(column.right, row.right);
        expect(find.text('松手 发送'), findsOneWidget);
        await lift(tester, g);
      });
    }

    desktopTest('放在下面时：鼠标往下拖到「取消」才算，往上拖还是发送', (tester) async {
      _screen(tester, const _Screen('mac', window));
      await tester.pumpWidget(app(const Rect.fromLTWH(100, 0, 1000, 90)));
      final g = await press(tester);
      final cancel = tester.getCenter(find.byKey(const Key('voice-cancel')));
      await g.moveTo(Offset(cancel.dx, 2));
      await tester.pump();
      expect(find.text(voiceHintBelow), findsOneWidget);
      await g.moveTo(cancel);
      await tester.pump();
      expect(find.text('松手 取消'), findsOneWidget);
      await lift(tester, g);
      expect(voice.cancelled, isTrue);
    });
  });
}
