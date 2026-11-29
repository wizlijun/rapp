import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/gestures.dart' show PointerDeviceKind;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/direct_keys.dart';
import 'package:rapp/embed/focus_gray.dart';
import 'package:rapp/embed/picture.dart';
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../ui/helpers.dart';

/// Records [focusPicture], which a state with no live session ignores.
class _RecState extends MainState {
  _RecState({required super.hub, required super.data, required super.prefs, super.port});
  final focused = <Object>[];
  @override
  void focusPicture(Object sid) {
    focused.add(sid);
    super.focusPicture(sid);
  }
}

void main() {
  test('lumaFilter is the 77/150/29 luma on all three rows', () {
    expect(lumaFilter, const ColorFilter.matrix(<double>[
      77 / 256, 150 / 256, 29 / 256, 0, 0, //
      77 / 256, 150 / 256, 29 / 256, 0, 0,
      77 / 256, 150 / 256, 29 / 256, 0, 0,
      0, 0, 0, 1, 0,
    ]));
  });

  test('the clipper keeps what is outside the rects, drops what is inside, overlaps included', () {
    final c = OutsideClipper(const [Rect.fromLTWH(10, 10, 40, 40), Rect.fromLTWH(30, 30, 40, 40)]);
    final p = c.getClip(const Size(100, 100));
    expect(p.contains(const Offset(5, 5)), isTrue);
    expect(p.contains(const Offset(90, 90)), isTrue);
    expect(p.contains(const Offset(20, 20)), isFalse);
    expect(p.contains(const Offset(60, 60)), isFalse);
    expect(p.contains(const Offset(40, 40)), isFalse); // the overlap stays colour
    expect(c.shouldReclip(OutsideClipper(const [Rect.fromLTWH(10, 10, 40, 40), Rect.fromLTWH(30, 30, 40, 40)])), isFalse);
    expect(c.shouldReclip(OutsideClipper(const [Rect.fromLTWH(10, 10, 40, 40)])), isTrue);
  });

  testWidgets('debug frames: one frame per rect, at the rect, in the given colour, only when asked', (t) async {
    const rects = [Rect.fromLTWH(10, 20, 100, 80), Rect.fromLTWH(150, 20, 60, 60)];
    Widget host(bool frames) => Directionality(
          textDirection: TextDirection.ltr,
          child: Center(
            child: SizedBox(width: 300, height: 200, child: focusGray(const Size(300, 200), rects, frameColor: const Color(0xFF123456), frames: frames)),
          ),
        );
    await t.pumpWidget(host(true));
    final f = find.byKey(const Key('focus-debug-frame'));
    expect(f, findsNWidgets(2));
    final origin = t.getTopLeft(find.byKey(const Key('focus-gray')));
    expect(t.getRect(f.first).shift(-origin), rects[0]);
    expect(t.getRect(f.last).shift(-origin), rects[1]);
    final box = t.widget<DecoratedBox>(f.first).decoration as BoxDecoration;
    expect((box.border! as Border).top.color, const Color(0xFF123456));
    await t.pumpWidget(host(false));
    expect(find.byKey(const Key('focus-debug-frame')), findsNothing);
    expect(find.byKey(const Key('focus-gray')), findsOneWidget);
  });

  test('debug frames are on in this build', () => expect(showFocusFrames, isTrue));

  group('on the Picture', () {
    late MainState es;
    late RemoteSession rs;
    late Directory tmp;

    setUp(() async {
      tmp = Directory.systemTemp.createTempSync('focus_gray_test');
      final t = FakeTransport();
      es = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
      rs = RemoteSession(1, 'Safari')..focusWanted = true;
    });
    tearDown(() {
      rs.dispose();
      es.dispose();
      tmp.deleteSync(recursive: true);
    });

    RemoteWindow win({ui.Image? image}) => RemoteWindow(
          id: 5,
          parent: 0,
          kind: WindowKind.normal,
          title: 'w',
          rect: const Rect.fromLTWH(0, 0, 400, 328), // content 400x300
          titleBar: 28,
          resizable: true,
          focused: true,
          texture: image == null ? 42 : null,
          image: image,
          source: image == null ? null : const Rect.fromLTWH(0, 0, 4, 3),
          visible: const Rect.fromLTWH(0, 0, 1, 1),
        );

    Future<void> show(WidgetTester tester, RemoteWindow w) async {
      await tester.pumpWidget(wrap(SizedBox(width: 800, height: 600, child: Picture(state: es, session: rs, window: w))));
      await tester.pump();
    }

    void focusEvent(int window, List<Rect> rects) => rs.apply(FocusRegionEvent(1, window, rects));

    testWidgets('a tap while direct keeps the catcher focused', (tester) async {
      rs.composer.open = true;
      rs.composer.fold(softKeyboard: true);
      final rec = _RecState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
      addTearDown(rec.dispose);
      await tester.pumpWidget(wrap(SizedBox(
        width: 800,
        height: 600,
        child: Stack(children: [
          Picture(state: rec, session: rs, window: win()),
          DirectKeys(state: rec, session: rs, port: FakeSessionPort(), keyboard: 300),
        ]),
      )));
      await tester.pump();
      expect(rs.composer.direct, isTrue);
      final catcher = Focus.of(tester.element(find.descendant(of: find.byType(DirectKeys), matching: find.byType(SizedBox))));
      expect(catcher.hasFocus, isTrue);
      final g = await tester.startGesture(const Offset(300, 300), kind: PointerDeviceKind.mouse);
      await g.up();
      await tester.pump();
      await tester.pump();
      expect(rec.focused, [rs.sid], reason: 'the remote still gets the focus');
      expect(catcher.hasFocus, isTrue);
      expect(rs.composer.direct, isTrue);
    });

    final gray = find.byKey(const Key('focus-gray'));

    testWidgets('the debug frame takes each theme\'s on colour', (tester) async {
      for (final theme in RappTheme.values) {
        await tester.pumpWidget(
          wrap(SizedBox(width: 800, height: 600, child: Picture(state: es, session: rs, window: win())), theme: theme),
        );
        await tester.pump(const Duration(seconds: 1)); // MaterialApp animates a theme change
        focusEvent(5, const [Rect.fromLTWH(0, 28, 200, 150)]);
        await tester.pump();
        final box = tester.widget<DecoratedBox>(find.byKey(const Key('focus-debug-frame'))).decoration as BoxDecoration;
        expect((box.border! as Border).top.color, tokensFor(theme).on, reason: theme.name);
      }
    });

    Future<void> checks(WidgetTester tester, RemoteWindow w) async {
      await show(tester, w);
      expect(gray, findsNothing);
      // A's rect (0,28)-(200,178) is the top-left quarter-ish of the content; the picture is 800x600.
      focusEvent(5, const [Rect.fromLTWH(0, 28, 200, 150)]);
      await tester.pump();
      expect(gray, findsOneWidget);
      expect(tester.getRect(gray), const Rect.fromLTWH(0, 0, 800, 600)); // over the picture
      final clip = tester.widget<ClipPath>(find.descendant(of: gray, matching: find.byType(ClipPath)));
      final p = clip.clipper!.getClip(const Size(800, 600));
      expect(p.contains(const Offset(100, 100)), isFalse); // inside the rect, local (0,0)-(400,300)
      expect(p.contains(const Offset(600, 500)), isTrue);
      expect(find.descendant(of: gray, matching: find.byType(BackdropFilter)), findsOneWidget);
      // Above the surface: the gray comes after it in the stack.
      final surface = w.image != null
          ? find.descendant(
              of: find.byType(Picture),
              matching: find.byWidgetPredicate((x) => x is CustomPaint && x.painter.runtimeType.toString() == '_FramePainter'))
          : find.descendant(of: find.byType(Picture), matching: find.byType(Texture));
      expect(surface, findsOneWidget);
      final all = tester.allWidgets.toList();
      expect(all.indexOf(tester.widget(gray)), greaterThan(all.indexOf(tester.widget(surface))));

      focusEvent(5, const []);
      await tester.pump();
      expect(gray, findsNothing);
      focusEvent(9, const [Rect.fromLTWH(0, 28, 200, 150)]);
      await tester.pump();
      expect(gray, findsNothing);
      focusEvent(0, const []);
      await tester.pump();
      expect(gray, findsNothing);
      focusEvent(5, const [Rect.fromLTWH(0, 28, 200, 150)]);
      await tester.pump();
      expect(gray, findsOneWidget);
      rs.clearFocus();
      await tester.pump();
      expect(gray, findsNothing);
    }

    testWidgets('texture window', (tester) async {
      await checks(tester, win());
    });

    testWidgets('image window', (tester) async {
      final img = await tester.runAsync(() async {
        final rec = ui.PictureRecorder();
        Canvas(rec).drawRect(const Rect.fromLTWH(0, 0, 4, 3), Paint());
        return rec.endRecording().toImage(4, 3);
      });
      await checks(tester, win(image: img));
    });
  });
}
