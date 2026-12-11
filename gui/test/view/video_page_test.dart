// The page of a video's preview on a phone or tablet (session-resources spec §18, 12–13).
import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/phone/widgets.dart' show phoneTap;
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/link_api.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/video_page.dart';
import 'package:rapp/view/viewer_page.dart';

/// Makes links and remembers whom it was asked for what.
class _Links implements LinkApi {
  final calls = <(String, String?, String)>[];
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    calls.add((device, term, path));
    return const Linked('https://s.example/x');
  }
}

/// Gets the original when the test says so.
class _Original implements Original {
  final notes = ValueNotifier<String?>(null);

  /// The size it has when the question is asked; null: no question.
  int? big;
  final asked = <int>[];
  var stops = 0, theres = 0, fetches = 0;
  Completer<String?>? coming;

  /// What [openThere] gives.
  String? thereSays;

  @override
  ValueListenable<String?> get note => notes;

  @override
  Future<String?> fetch({required Future<bool> Function(int size) confirm}) async {
    fetches++;
    if (big case final size?) {
      asked.add(size);
      if (!await confirm(size)) return null;
    }
    coming = Completer();
    return coming!.future;
  }

  @override
  void stop() {
    stops++;
    notes.value = null;
    if (!(coming?.isCompleted ?? true)) coming!.complete(null);
  }

  @override
  Future<String?> openThere() async {
    theres++;
    return thereSays;
  }
}

void main() {
  const mb = 1024 * 1024, orig = 340 * mb, label = '预览视频 · 720p · 12 MB（原视频 340 MB）';
  late Directory tmp;
  late String dir;
  late List<(String, String)> calls;
  late _Original original;

  /// What the system does with a file it is asked to open.
  PlatformException? refuses;
  final savedCaps = caps, savedChannel = mobileChannel;
  final play = find.byKey(const Key('video-play')), getOriginal = find.byKey(const Key('video-original'));
  final there = find.byKey(const Key('video-there')), stop = find.byKey(const Key('video-original-stop'));
  final share = find.byKey(const Key('video-share'));

  setUp(() {
    tmp = Directory(Directory.systemTemp.createTempSync('video_test').resolveSymbolicLinksSync());
    dir = tmp.path.replaceAll(r'\', '/');
    calls = [];
    refuses = null;
    original = _Original();
    const channel = MethodChannel('rapp/ios');
    final m = TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add((c.method, '${(c.arguments as Map).values.first}'.replaceAll(r'\', '/')));
      if (refuses case final e?) throw e;
      return true;
    });
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    caps = PlatformCaps.forOs('ios');
    mobileChannel = IosChannel();
  });
  tearDown(() {
    caps = savedCaps;
    mobileChannel = savedChannel;
    tmp.deleteSync(recursive: true);
  });

  PreviewOf previewOf({bool opens = false, int? size = orig, int? width = 1280, int? height = 720}) => PreviewOf(
      kind: PreviewKind.video, bytes: 12 * mb, orig: size, width: width, height: height, opens: opens, original: original);

  /// The preview of `/w/a.mov` is `<tmp>/a.mov.mp4`; [below] is under the page, as the session would be.
  Future<void> open(WidgetTester t,
      {bool opens = false,
      int? size = orig,
      int? width = 1280,
      int? height = 720,
      String? stale,
      Size screen = const Size(390, 844),
      double scale = 1,
      Widget? below,
      ShareLinkTarget? link}) async {
    t.view.physicalSize = screen;
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    File('$dir/a.mov.mp4').writeAsStringSync('mp4');
    await t.pumpWidget(const SizedBox());
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      builder: (c, child) => MediaQuery(data: MediaQuery.of(c).copyWith(textScaler: TextScaler.linear(scale)), child: child!),
      home: Builder(
        builder: (c) => Column(children: [
          TextButton(
            onPressed: () => openViewer(
                c,
                ViewFile(
                    path: '$dir/a.mov.mp4',
                    source: '/w/a.mov',
                    device: '111',
                    staleLine: stale,
                    preview: previewOf(opens: opens, size: size, width: width, height: height),
                    link: link)),
            child: const Text('go'),
          ),
          ?below,
        ]),
      ),
    ));
    await t.tap(find.text('go'));
    await t.pumpAndSettle();
  }

  Future<void> tap(WidgetTester t, Finder f) async {
    await t.tap(f);
    await t.pumpAndSettle();
  }

  testWidgets('a video preview opens on its own page, which says what it is', (t) async {
    await open(t);
    expect(find.byType(VideoPreviewPage), findsOneWidget);
    expect(find.byType(ViewerPage), findsNothing);
    expect(find.text('a.mov'), findsOneWidget);
    expect(find.text(label), findsOneWidget);
    expect((play.evaluate().length, getOriginal.evaluate().length, there.evaluate().length), (1, 1, 0));
    expect(find.descendant(of: play, matching: find.text('播放')), findsOneWidget);
    expect(find.descendant(of: getOriginal, matching: find.text('原视频')), findsOneWidget);
    expect(t.getTopLeft(share).dy, t.getTopLeft(find.byKey(const Key('video-back'))).dy, reason: '「分享」 is in the top row');
    for (final b in [play, getOriginal, share, find.byKey(const Key('video-back'))]) {
      expect(t.getSize(b).height, greaterThanOrEqualTo(phoneTap));
    }
    await open(t, opens: true, width: 720, height: 1280, stale: '连不上对方，这是 12月8日 13:20 取的');
    expect(find.text(label), findsOneWidget, reason: 'the shorter side, upright too');
    expect(find.text('连不上对方，这是 12月8日 13:20 取的'), findsOneWidget);
    expect(find.descendant(of: there, matching: find.text('在远端打开')), findsOneWidget);
    expect(t.getSize(there).height, greaterThanOrEqualTo(phoneTap));
  });

  testWidgets('「完成」 in the top row closes it and leaves what was under', (t) async {
    await open(t);
    final done = find.byKey(const Key('video-done'));
    expect(t.getTopLeft(done).dy, t.getTopLeft(find.byKey(const Key('video-back'))).dy);
    expect(t.getTopLeft(done).dx, greaterThan(t.getTopLeft(share).dx), reason: 'at the right end');
    expect(t.getSize(done).height, greaterThanOrEqualTo(phoneTap));
    await tap(t, done);
    expect(find.text('go'), findsOneWidget);
    expect(find.byType(VideoPreviewPage, skipOffstage: false), findsNothing);
  });

  testWidgets('what is not known is left out', (t) async {
    await open(t, width: null);
    expect(find.text('预览视频 · 12 MB（原视频 340 MB）'), findsOneWidget);
    await open(t, width: 0, height: 0);
    expect(find.text('预览视频 · 12 MB（原视频 340 MB）'), findsOneWidget);
    await open(t, size: null);
    expect(find.text('预览视频 · 720p · 12 MB'), findsOneWidget);
  });

  testWidgets('「分享」 offers 分享外链 under the button, for the video on its device', (t) async {
    final links = _Links();
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async => null);
    addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    final doc = ShareLinkDoc(localDir: () => dir)..set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.d30);
    await open(t, link: ShareLinkTarget(api: links, doc: doc, device: '111', term: 't', path: '/w/a.mov'));
    await tap(t, share);
    final item = find.byKey(const Key('share-link'));
    final (menu, button) = (t.getRect(item), t.getRect(share));
    expect((menu.top >= button.bottom, menu.left < button.right, menu.right > button.left), (true, true, true),
        reason: 'under the button');
    await tap(t, item);
    expect(links.calls, [('111', 't', '/w/a.mov')]);
    expect(calls, isEmpty, reason: 'the preview itself is not shared');
    expect(find.text('链接已复制，30 天后失效'), findsOneWidget);
  });

  testWidgets('「播放」 plays the preview; 「分享」 shares it', (t) async {
    await open(t);
    await tap(t, play);
    expect(calls, [('openFile', '$dir/a.mov.mp4')]);
    await tap(t, share);
    expect(calls.last, ('share', '$dir/a.mov.mp4'));
  });

  testWidgets('it plays with what it is given', (t) async {
    final played = <String>[];
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: VideoPreviewPage(
        ViewFile(path: '$dir/a.mov.mp4', source: '/w/a.mov', device: '111', preview: previewOf()),
        play: (path) async => played.add(path),
      ),
    ));
    await tap(t, play);
    expect(played, ['$dir/a.mov.mp4']);
    expect(calls, isEmpty);
  });

  testWidgets('a phone that cannot play it says so', (t) async {
    await open(t);
    refuses = PlatformException(code: 'no_app');
    await tap(t, play);
    expect(find.text('没有能播放它的应用'), findsOneWidget);
    expect(t.takeException(), isNull);
  });

  testWidgets('「原视频」 over the limit asks first, without 「在远端打开」', (t) async {
    original.big = orig;
    await open(t, opens: true);
    await tap(t, getOriginal);
    expect(find.text('a.mov 有 340 MB'), findsOneWidget);
    final dialog = find.byType(AlertDialog);
    for (final words in ['取消', '仍然下载']) {
      expect(find.descendant(of: dialog, matching: find.text(words)), findsOneWidget);
    }
    expect(find.descendant(of: dialog, matching: find.text('在远端打开')), findsNothing);
    await tap(t, find.text('取消'));
    expect(original.asked, [orig]);
    expect(original.coming, isNull);
    expect(find.text(label), findsOneWidget);
    await tap(t, getOriginal);
    await t.tap(find.text('仍然下载'));
    await t.pump();
    expect(original.coming, isNotNull);
  });

  testWidgets('while it comes the line says how far, with 「取消」', (t) async {
    await open(t);
    await t.tap(getOriginal);
    await t.pump();
    original.notes.value = 'a.mov 30 / 340 MB · 5.0 MB/s · 还要 1 分钟';
    await t.pump();
    expect(find.text('a.mov 30 / 340 MB · 5.0 MB/s · 还要 1 分钟'), findsOneWidget);
    expect(t.getSize(stop).height, greaterThanOrEqualTo(phoneTap));
    await t.tap(getOriginal);
    await t.pump();
    expect(original.fetches, 1, reason: 'one at a time');
    await t.tap(stop);
    await t.pump();
    expect(original.stops, 1);
    expect((stop.evaluate().length, getOriginal.evaluate().length), (0, 1));
    expect(calls, isEmpty);
  });

  testWidgets('once it is here it plays, and then 「播放」 plays it and 「原视频」 is gone', (t) async {
    await open(t, opens: true);
    await t.tap(getOriginal);
    await t.pump();
    original.notes.value = 'a.mov 300 / 340 MB';
    await t.pump();
    original.notes.value = null;
    original.coming!.complete('$dir/a.mov');
    await t.pumpAndSettle();
    expect(calls, [('openFile', '$dir/a.mov')]);
    expect(find.text('原视频取到了'), findsOneWidget);
    expect((getOriginal.evaluate().length, there.evaluate().length, stop.evaluate().length), (0, 0, 0));
    await tap(t, play);
    expect(calls.last, ('openFile', '$dir/a.mov'));
    await tap(t, share);
    expect(calls.last, ('share', '$dir/a.mov'));
  });

  testWidgets('one that is here from before says so', (t) async {
    await open(t);
    await t.tap(getOriginal);
    await t.pump();
    original.notes.value = '连不上对方，这是 12月8日 13:20 取的';
    original.coming!.complete('$dir/a.mov');
    await t.pumpAndSettle();
    expect(find.text('原视频取到了'), findsOneWidget);
    expect(find.text('连不上对方，这是 12月8日 13:20 取的'), findsOneWidget);
    expect(calls, [('openFile', '$dir/a.mov')]);
  });

  testWidgets('a failure leaves the preview and says why', (t) async {
    await open(t);
    await t.tap(getOriginal);
    await t.pump();
    original.notes.value = '文件已经不在了';
    original.coming!.complete(null);
    await t.pump();
    await t.pump();
    expect(find.text('文件已经不在了'), findsOneWidget);
    expect((getOriginal.evaluate().length, find.text(label).evaluate().length), (1, 1));
    await tap(t, play);
    expect(calls, [('openFile', '$dir/a.mov.mp4')]);
  });

  testWidgets('「在远端打开」 has its device open it, and leaves the page when the app went there', (t) async {
    await open(t, opens: true);
    original.thereSays = '已在 mini 上用 QuickTime Player 打开';
    await tap(t, there);
    expect((original.theres, find.text('已在 mini 上用 QuickTime Player 打开').evaluate().length), (1, 1));
    expect(find.byType(VideoPreviewPage), findsOneWidget);
    original.thereSays = '';
    await tap(t, there);
    expect(find.byType(VideoPreviewPage), findsOneWidget);
    original.thereSays = null;
    await tap(t, there);
    expect(find.byType(VideoPreviewPage), findsNothing);
  });

  testWidgets('leaving the page stops what is coming', (t) async {
    await open(t);
    await t.tap(getOriginal);
    await t.pump();
    await tap(t, find.byKey(const Key('video-back')));
    expect(find.byType(VideoPreviewPage), findsNothing);
    expect(original.stops, 1);
  });

  testWidgets('it fits on a small screen with big letters', (t) async {
    for (final opens in [false, true]) {
      await open(t, opens: opens, screen: const Size(320, 480), scale: 2, stale: '连不上对方，这是 12月8日 13:20 取的');
      expect(t.takeException(), isNull);
      for (final b in [play, getOriginal, share]) {
        expect(t.getSize(b).height, greaterThanOrEqualTo(phoneTap));
      }
      await t.tap(getOriginal);
      await t.pump();
      original.notes.value = 'a.mov 3.2 / 340 MB · 1.1 MB/s · 还要 5 分钟';
      await t.pump();
      expect(t.takeException(), isNull);
      original.notes.value = null;
      original.coming!.complete('$dir/a.mov');
      await t.pumpAndSettle();
      expect(t.takeException(), isNull);
    }
  });

  testWidgets('keys typed while it is up do not reach the session', (t) async {
    final session = FocusNode(debugLabel: 'session');
    addTearDown(session.dispose);
    final typed = <LogicalKeyboardKey>[];
    await open(t,
        below: Focus(
          focusNode: session,
          onKeyEvent: (_, e) {
            typed.add(e.logicalKey);
            return KeyEventResult.handled;
          },
          child: const SizedBox(width: 10, height: 10),
        ));
    // A terminal that connects again asks for them.
    session.requestFocus();
    await t.pump();
    await t.sendKeyEvent(LogicalKeyboardKey.keyA);
    await t.pump();
    expect(typed, isEmpty);
  });
}
