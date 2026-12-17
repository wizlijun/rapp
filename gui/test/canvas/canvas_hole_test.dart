// The place a Windows or Linux canvas web view takes (canvas plan D, Task 1): the frame it reports to the native side,
// and when the web view must hide (a menu, a dialog, the app lock, the hole gone).
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_hole.dart';
import 'package:rapp/ui/native_cover.dart';
import 'package:rapp/ui/tokens.dart';

void main() {
  test('frames are physical pixels on Windows and logical on Linux', () {
    const r = Rect.fromLTRB(10.3, 20.5, 310.5, 220.5);
    final p = holeFrame(r, dpr: 1.5, physical: true, shown: true, bg: '#000000');
    expect([p.x, p.y, p.width, p.height], [15, 31, 451, 300]);
    final l = holeFrame(r, dpr: 1.5, physical: false, shown: true, bg: '#000000');
    expect([l.x, l.y, l.width, l.height], [10, 21, 301, 200]);
    expect(p.toJson(), {'x': 15, 'y': 31, 'width': 451, 'height': 300, 'shown': true, 'bg': '#000000'});
    expect(holeFrame(r, dpr: 1.5, physical: true, shown: true, bg: '#000000'), p);
    expect(holeFrame(r, dpr: 1.5, physical: true, shown: false, bg: '#000000'), isNot(p));
  });

  test('holeShown needs all four', () {
    const size = Size(400, 300);
    expect(holeShown(routeCurrent: true, tickerOn: true, covered: false, size: size), isTrue);
    expect(holeShown(routeCurrent: false, tickerOn: true, covered: false, size: size), isFalse);
    expect(holeShown(routeCurrent: true, tickerOn: false, covered: false, size: size), isFalse);
    expect(holeShown(routeCurrent: true, tickerOn: true, covered: true, size: size), isFalse);
    expect(holeShown(routeCurrent: true, tickerOn: true, covered: false, size: const Size(0, 300)), isFalse);
    expect(holeShown(routeCurrent: true, tickerOn: true, covered: false, size: const Size(400, 0)), isFalse);
  });

  group('CanvasHole', () {
    late List<CanvasFrame> frames;
    setUp(() => frames = []);

    Widget app(Widget home, {bool covered = false}) => MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          home: NativeCover(covered: covered, child: home),
        );

    Widget hole() => Align(
          alignment: Alignment.topLeft,
          child: Padding(
            padding: const EdgeInsets.only(left: 40, top: 60),
            child: SizedBox(width: 400, height: 300, child: CanvasHole(onFrame: frames.add)),
          ),
        );

    testWidgets('the hole reports its place once', (t) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.windows;
      addTearDown(() => debugDefaultTargetPlatformOverride = null);
      t.view.devicePixelRatio = 2;
      addTearDown(t.view.reset);
      await t.pumpWidget(app(Scaffold(body: hole())));
      await t.pump();
      final f = frames.last;
      expect([f.x, f.y, f.width, f.height, f.shown], [80, 120, 800, 600, true]);
      expect(f.bg, matches(RegExp(r'^#[0-9a-f]{6}$')));
      await t.pump();
      await t.pump();
      expect(frames, hasLength(1));
      debugDefaultTargetPlatformOverride = null;
    });

    testWidgets('the hole hides while a menu or dialog is open', (t) async {
      await t.pumpWidget(app(Scaffold(body: hole())));
      await t.pump();
      expect(frames.last.shown, isTrue);
      final context = t.element(find.byType(CanvasHole));

      showMenu<int>(
        context: context,
        position: const RelativeRect.fromLTRB(10, 10, 10, 10),
        items: const [PopupMenuItem(value: 1, child: Text('一'))],
      );
      await t.pumpAndSettle();
      expect(frames.last.shown, isFalse);
      Navigator.of(context).pop();
      await t.pumpAndSettle();
      expect(frames.last.shown, isTrue);

      showDialog<void>(context: context, builder: (_) => const AlertDialog(content: Text('对话框')));
      await t.pumpAndSettle();
      expect(frames.last.shown, isFalse);
      Navigator.of(context).pop();
      await t.pumpAndSettle();
      expect(frames.last.shown, isTrue);
    });

    testWidgets('the hole hides under the app lock', (t) async {
      await t.pumpWidget(app(Scaffold(body: hole()), covered: true));
      await t.pump();
      expect(frames.last.shown, isFalse);
      await t.pumpWidget(app(Scaffold(body: hole())));
      await t.pump();
      expect(frames.last.shown, isTrue);
    });

    testWidgets('the hole goes away hidden', (t) async {
      await t.pumpWidget(app(Scaffold(body: hole())));
      await t.pump();
      final before = frames.last;
      expect(before.shown, isTrue);
      await t.pumpWidget(app(const Scaffold(body: SizedBox())));
      await t.pump();
      final last = frames.last;
      expect([last.x, last.y, last.width, last.height, last.shown], [before.x, before.y, before.width, before.height, false]);
    });
  });
}
