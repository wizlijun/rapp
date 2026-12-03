// FoldFullscreen: the Duo folded (a window whose short side is under 600) leaves fullscreen, unfolded brings it back.
import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/phone/form.dart';
import 'package:rapp/ui/fullscreen.dart';

class _Fake implements FullscreenControl {
  bool on = false;
  final sets = <bool>[];
  final _c = StreamController<bool>.broadcast();

  @override
  Stream<bool> get changes => _c.stream;
  @override
  Future<bool> isFullScreen() async => on;
  @override
  Future<void> setFullScreen(bool v) async {
    sets.add(v);
    if (v == on) return;
    on = v;
    _c.add(v);
  }
}

const inner = Size(744, 1000), innerSide = Size(1000, 744), outer = Size(390, 844), outerSide = Size(844, 390);

/// What the form switch shows at a window size: the phone below the folded short side.
Future<void> shown(FoldFullscreen fs, Size s) => fs.formShown(s.shortestSide < foldedShortSide ? UiForm.phone : UiForm.pad);

void main() {
  late _Fake fake;
  late FoldFullscreen fs;
  setUp(() {
    fake = _Fake();
    fs = FoldFullscreen(fake);
  });

  test('unfolded at start with 启动时全屏: fullscreen', () async {
    await fs.start(want: true, size: inner);
    expect(fake.on, isTrue);
  });

  test('folded at start: not fullscreen, and unfolding turns it on', () async {
    await fs.start(want: true, size: outer);
    expect(fake.sets, isEmpty);
    await shown(fs, inner);
    expect(fake.on, isTrue);
  });

  test('without 启动时全屏 nothing turns it on', () async {
    await fs.start(want: false, size: outer);
    await shown(fs, inner);
    expect(fake.sets, isEmpty);
  });

  test('folding leaves fullscreen, unfolding comes back; rotating either screen changes nothing', () async {
    await fs.start(want: true, size: inner);
    await shown(fs, innerSide);
    expect(fake.sets, [true]);
    await shown(fs, outer);
    expect(fake.on, isFalse);
    await shown(fs, outerSide);
    expect(fake.sets, [true, false], reason: 'the outer screen held sideways is still folded');
    await shown(fs, inner);
    expect(fake.on, isTrue);
    expect(fake.sets, [true, false, true]);
  });

  test('not fullscreen when folded: unfolding leaves it off', () async {
    await fs.start(want: false, size: inner);
    await shown(fs, outer);
    await shown(fs, inner);
    expect(fake.sets, isEmpty);
  });

  test('turned off by hand: unfolding later keeps it off', () async {
    await fs.start(want: true, size: inner);
    await fs.setFullScreen(false);
    await shown(fs, outer);
    await shown(fs, inner);
    expect(fake.on, isFalse);
  });

  test('turned on by hand while folded stays on; folding again leaves it, unfolding brings it back', () async {
    await fs.start(want: false, size: outer);
    await fs.setFullScreen(true);
    await shown(fs, inner);
    expect(fake.on, isTrue);
    await shown(fs, outer);
    expect(fake.on, isFalse);
    await shown(fs, inner);
    expect(fake.on, isTrue);
  });

  test('a fold and unfold reported back to back end the way the last size says', () async {
    await fs.start(want: true, size: inner);
    unawaited(shown(fs, outer));
    await shown(fs, inner);
    expect(fake.on, isTrue);
    expect(fake.sets, [true, false, true]);
  });

  test('a manual pad on a short window goes fullscreen when wanted', () async {
    await fs.start(want: true, size: outerSide);
    expect(fake.sets, isEmpty);
    await fs.formShown(UiForm.pad);
    expect(fake.sets, [true]);
    await fs.formShown(UiForm.phone);
    expect(fake.sets, [true, false]);
  });

  test('the button inside a manual pad, then back to phone', () async {
    await fs.start(want: false, size: outerSide);
    await fs.formShown(UiForm.pad);
    await fs.setFullScreen(true);
    await fs.formShown(UiForm.phone);
    expect(fake.on, isFalse);
    await fs.formShown(UiForm.pad);
    expect(fake.on, isTrue);
  });

  test('the same form shown again does nothing', () async {
    await fs.start(want: true, size: inner);
    await fs.formShown(UiForm.pad);
    expect(fake.sets, [true]);
  });

  test('changes and isFullScreen are the wrapped control\'s', () async {
    final seen = <bool>[];
    final sub = fs.changes.listen(seen.add);
    await fs.start(want: true, size: inner);
    await shown(fs, outer);
    await Future<void>.delayed(Duration.zero);
    expect(seen, [true, false]);
    expect(await fs.isFullScreen(), isFalse);
    await sub.cancel();
  });

  // Phone fit-and-voice 7c: inside a phone session the status bar and home indicator hide; leaving brings them back.
  test('a phone session hides the bars, leaving it shows them', () async {
    await fs.start(want: false, size: outer);
    await shown(fs, outer);
    await fs.phoneSession(true);
    expect(fake.on, isTrue);
    await fs.phoneSession(false);
    expect(fake.on, isFalse);
    expect(fake.sets, [true, false]);
  });

  test('a phone session on the pad form changes nothing', () async {
    await fs.start(want: false, size: inner);
    await shown(fs, inner);
    await fs.phoneSession(true);
    expect(fake.sets, isEmpty);
  });

  test('unfolding out of a phone session goes back to what the pad wants', () async {
    await fs.start(want: false, size: outer);
    await shown(fs, outer);
    await fs.phoneSession(true);
    await shown(fs, inner);
    expect(fake.on, isFalse, reason: 'the pad without 启动时全屏 shows the bars');
    await shown(fs, outer);
    expect(fake.on, isTrue, reason: 'back in the phone form, still in the session');
  });

  test('unfolding out of a phone session with 启动时全屏 stays fullscreen', () async {
    await fs.start(want: true, size: outer);
    await shown(fs, outer);
    await fs.phoneSession(true);
    await shown(fs, inner);
    expect(fake.on, isTrue);
  });

  test('MobileFullscreen sends fullscreen over rapp/android', () async {
    TestWidgetsFlutterBinding.ensureInitialized();
    const channel = MethodChannel('test/android');
    final calls = <MethodCall>[];
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add(c);
      return null;
    });
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    final fs = MobileFullscreen(AndroidChannel(channel));
    await fs.setFullScreen(true);
    expect(calls.map((c) => [c.method, c.arguments]), [
      ['fullscreen', {'on': true}],
    ]);
    expect(await fs.isFullScreen(), isTrue);
  });

  test('MobileFullscreen leaves and comes back with the window', () async {
    TestWidgetsFlutterBinding.ensureInitialized();
    const channel = MethodChannel('rapp/android');
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    final calls = <List<Object?>>[]; // lists, not records: a record holding a Map never compares equal
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add([c.method, c.arguments]);
      return null;
    });
    addTearDown(() => m.setMockMethodCallHandler(channel, null));

    final fs = FoldFullscreen(MobileFullscreen(AndroidChannel(channel)));
    await fs.start(want: true, size: const Size(2560, 1600));
    expect(calls, [
      ['fullscreen', {'on': true}],
    ]);
    await shown(fs, const Size(500, 1600)); // split screen: short side under 600
    expect(calls.last, ['fullscreen', {'on': false}]);
    await shown(fs, const Size(2560, 1600));
    expect(calls.last, ['fullscreen', {'on': true}]);
    expect(calls, hasLength(3));
  });
}
