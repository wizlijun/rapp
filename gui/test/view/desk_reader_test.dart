// On a computer a document opens on the app's own page too (desk-reader, 东家 12-25): Markdown, text and pictures on the
// Flutter viewer, which has 「用外部程序打开」 for the system's app; what could run is only shown in its folder, and what the
// viewer cannot show goes to the system as before. A phone or tablet does as it did.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/link_api.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/doc_actions.dart';
import 'package:rapp/view/md_view.dart' show isTooHigh;
import 'package:rapp/view/reader.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/viewer_page.dart';

/// A grey PNG of [width] × [height].
Uint8List png(int width, int height) {
  int crc(List<int> bytes) {
    var c = 0xffffffff;
    for (final b in bytes) {
      c ^= b;
      for (var k = 0; k < 8; k++) {
        c = c & 1 != 0 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      }
    }
    return c ^ 0xffffffff;
  }

  List<int> be(int v) => [v >> 24 & 255, v >> 16 & 255, v >> 8 & 255, v & 255];
  List<int> chunk(String type, List<int> data) {
    final body = [...type.codeUnits, ...data];
    return [...be(data.length), ...body, ...be(crc(body))];
  }

  final rows = Uint8List((width + 1) * height);
  return Uint8List.fromList([
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, //
    ...chunk('IHDR', [...be(width), ...be(height), 8, 0, 0, 0, 0]),
    ...chunk('IDAT', ZLibCodec().encode(rows)),
    ...chunk('IEND', const []),
  ]);
}

class _Links implements LinkApi {
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  final binding = TestWidgetsFlutterBinding.ensureInitialized();
  late Directory tmp;
  late String dir;

  /// What went to the phone's system, by method.
  late List<String> calls;
  late List<String> viewed, opened, shown, edited;
  var app = true;
  final savedChannel = mobileChannel;
  final savedCaps = caps;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('desk');
    dir = tmp.resolveSymbolicLinksSync();
    calls = [];
    viewed = [];
    opened = [];
    shown = [];
    edited = [];
    app = true;
    readerHere = false;
    const channel = MethodChannel('rapp/ios');
    final m = binding.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add(c.method);
      return true;
    });
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    mobileChannel = IosChannel();
    caps = PlatformCaps.forOs('macos');
    final (a, r, e) = (systemApp, showInFolder, textEditor);
    systemApp = (p) async {
      opened.add(p);
      return app;
    };
    showInFolder = (p) async {
      shown.add(p);
      return true;
    };
    textEditor = (p) async {
      edited.add(p);
      return true;
    };
    addTearDown(() {
      systemApp = a;
      showInFolder = r;
      textEditor = e;
    });
  });
  tearDown(() {
    mobileChannel = savedChannel;
    caps = savedCaps;
    readerHere = Platform.isIOS || Platform.isAndroid;
    tmp.deleteSync(recursive: true);
  });

  String put(String name, [List<int>? bytes]) {
    final f = File('$dir/$name');
    bytes == null ? f.writeAsStringSync('# 标题\n\n正文\n') : f.writeAsBytesSync(bytes);
    return f.path;
  }

  Future<String?> open(String path) => openCopy(ViewFile(path: path, source: '/w/${nameOf(path)}', device: '1'),
      view: (f) async => viewed.add(f.path), executable: (_) async => false);

  group('on a computer', () {
    test('Markdown, text and pictures go to the app\'s own page, not to the system', () async {
      final paths = [put('a.md'), put('b.txt'), put('c.rs'), put('NOTES'), put('p.png', png(10, 10))];
      for (final p in paths) {
        expect(await open(p), isNull, reason: p);
      }
      expect(viewed, paths);
      expect([opened, shown, edited, calls], [isEmpty, isEmpty, isEmpty, isEmpty]);
    });

    test('a web page goes to the system\'s browser: a computer has no web view of the app\'s', () async {
      final p = put('a.html', '<p>x</p>'.codeUnits);
      expect(await open(p), isNull);
      expect([viewed, opened], [isEmpty, [p]]);
    });

    test('PDF, Office and video go to the system as before', () async {
      final paths = [put('a.pdf', [1, 2]), put('b.docx', [1, 2]), put('c.mp4', [1, 2])];
      for (final p in paths) {
        expect(await open(p), isNull, reason: p);
      }
      expect([viewed, opened], [isEmpty, paths]);
    });

    test('what could run is only shown in its folder', () async {
      final p = put('go.sh', 'echo hi'.codeUnits);
      expect(await open(p), '这个文件能运行，没有直接打开');
      expect([viewed, opened, shown], [isEmpty, isEmpty, [p]]);
    });

    testWidgets('a picture too high for a phone\'s page is the page\'s on a computer, whose screen is large', (t) async {
      final p = put('long.png', png(1, 20000));
      expect(await t.runAsync(() => isTooHigh(p)), isTrue);
      expect(await t.runAsync(() => open(p)), isNull);
      expect([viewed, opened], [[p], isEmpty]);
    });
  });

  group('on a phone, as before', () {
    setUp(() => caps = PlatformCaps.forOs('ios'));

    test('Markdown is the app\'s page, PDF the system\'s, what could run shared', () async {
      final (md, pdf, sh) = (put('a.md'), put('a.pdf', [1, 2]), put('go.sh', 'echo'.codeUnits));
      for (final p in [md, pdf, sh]) {
        expect(await open(p), isNull, reason: p);
      }
      expect(viewed, [md]);
      expect(calls, ['openFile', 'share']);
      expect([opened, shown], [isEmpty, isEmpty]);
    });
  });

  group('the page on a computer', () {
    Future<void> show(WidgetTester t, String path, {ShareLinkTarget? link}) async {
      await t.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Builder(
          builder: (c) => TextButton(
            onPressed: () => openView(c, ViewFile(path: path, source: '/w/${nameOf(path)}', device: '1', link: link)),
            child: const Text('go'),
          ),
        ),
      ));
      await t.tap(find.text('go'));
      for (var i = 0; i < 10; i++) {
        await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
        await t.pump(const Duration(milliseconds: 50));
      }
    }

    testWidgets('「用外部程序打开」 has the system\'s app open it', (t) async {
      final p = put('a.md');
      await show(t, p);
      expect(find.byType(ViewerPage), findsOneWidget);
      expect(find.byTooltip('用外部程序打开'), findsOneWidget);
      await t.tap(find.byKey(DocAction.outside.key));
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await t.pump();
      expect([opened, edited, shown], [[p], isEmpty, isEmpty]);
    });

    testWidgets('with no app for it, text goes to the text editor', (t) async {
      app = false;
      final p = put('a.md');
      await show(t, p);
      await t.tap(find.byKey(DocAction.outside.key));
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await t.pump();
      expect([opened, edited, shown], [[p], [p], isEmpty]);
    });

    testWidgets('with no app for a picture, it is shown in its folder, and the person is told', (t) async {
      app = false;
      final p = put('p.png', png(10, 10));
      await show(t, p);
      await t.tap(find.byKey(DocAction.outside.key));
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await t.pump();
      expect([opened, edited, shown], [[p], isEmpty, [p]]);
      expect(find.text('这个格式打不开，已在文件夹里显示，可以另存到别处'), findsOneWidget);
    });

    testWidgets('分享 is there only for 分享外链: a computer has no share sheet', (t) async {
      await show(t, put('a.md'));
      expect(find.byKey(DocAction.share.key), findsNothing);
      await t.pumpWidget(const SizedBox());
      await show(t, put('b.md'), link: ShareLinkTarget(api: _Links(), doc: ShareLinkDoc(localDir: () => dir), device: '1', path: '/w/b.md'));
      await t.tap(find.byKey(DocAction.share.key));
      await t.pumpAndSettle();
      expect(find.text('分享文件'), findsNothing, reason: 'straight to the link');
      expect(calls, isEmpty);
    });

    testWidgets('a web page asked of the page goes to the system\'s browser', (t) async {
      final p = put('a.html', '<p>x</p>'.codeUnits);
      await show(t, p);
      expect(find.byType(ViewerPage), findsNothing);
      expect([opened, calls], [[p], isEmpty]);
    });

    testWidgets('a phone\'s page has no 「用外部程序打开」', (t) async {
      caps = PlatformCaps.forOs('ios');
      await show(t, put('a.md'));
      expect(find.byType(ViewerPage), findsOneWidget);
      expect(find.byKey(DocAction.share.key), findsOneWidget);
      expect(find.byTooltip('用外部程序打开'), findsNothing);
    });
  });

  group('how wide the words are on a wide window', () {
    const para = '这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。这是一段很长的正文，用来看宽窗口里一行有多宽。';

    Future<void> wide(WidgetTester t, String path) async {
      t.view.physicalSize = const Size(1280, 800);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      await t.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Builder(
          builder: (c) => TextButton(
            onPressed: () => openView(c, ViewFile(path: path, source: '/w/${nameOf(path)}', device: '1')),
            child: const Text('go'),
          ),
        ),
      ));
      await t.tap(find.text('go'));
      for (var i = 0; i < 10; i++) {
        await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
        await t.pump(const Duration(milliseconds: 50));
      }
    }

    Rect words(WidgetTester t) => t.getRect(find.textContaining('一行有多宽', findRichText: true).first);

    testWidgets('a computer keeps Markdown to a column of about 760 in the middle', (t) async {
      File('$dir/a.md').writeAsStringSync('# 标题\n\n$para\n');
      await wide(t, '$dir/a.md');
      final r = words(t);
      expect(r.width, lessThanOrEqualTo(deskMeasure));
      expect(r.width, greaterThan(deskMeasure - 80), reason: 'a long paragraph fills the column');
      expect(r.center.dx, closeTo(640, 2));
    });

    testWidgets('the margins beside the column scroll it too', (t) async {
      File('$dir/a.md').writeAsStringSync('# 标题\n\n${'$para\n\n' * 30}');
      await wide(t, '$dir/a.md');
      final before = words(t).top;
      await t.dragFrom(const Offset(40, 600), const Offset(0, -300));
      await t.pumpAndSettle();
      expect(words(t).top, lessThan(before - 50));
    });

    testWidgets('a phone or tablet keeps its width', (t) async {
      caps = PlatformCaps.forOs('ios');
      File('$dir/a.md').writeAsStringSync('# 标题\n\n$para\n');
      await wide(t, '$dir/a.md');
      expect(words(t).width, greaterThan(1000));
    });

    testWidgets('text that is not Markdown (code, logs) keeps the whole width', (t) async {
      File('$dir/a.txt').writeAsStringSync('$para\n');
      await wide(t, '$dir/a.txt');
      expect(words(t).width, greaterThan(1000));
    });

    testWidgets('a picture is not held to the column', (t) async {
      await wide(t, put('p.png', png(1600, 1000)));
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 200)));
      await t.pump();
      expect(t.getSize(find.byType(Image)).width, greaterThan(1000));
    });
  });
}
