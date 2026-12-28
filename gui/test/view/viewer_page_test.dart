// The app's own page for what came from another device (session-resources spec §16).
import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/phone/widgets.dart' show phoneTap;
import 'package:rapp/ui/bar_icon.dart' show barIconTap;
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/term/link_api.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/beside.dart';
import 'package:rapp/view/copy_page.dart';
import 'package:rapp/view/md_view.dart';
import 'package:rapp/view/reader.dart' show readerHere;
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/viewer_page.dart';
import 'package:rapp/view/web_page.dart';

class _Net extends HttpOverrides {
  var clients = 0;
  @override
  HttpClient createHttpClient(SecurityContext? context) {
    clients++;
    return super.createHttpClient(context);
  }
}

/// Makes links and remembers whom it was asked for what.
class _Links implements LinkApi {
  final calls = <(String, String?, String)>[];
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    calls.add((device, term, path));
    return const Linked('https://s.example/x');
  }
}

/// What is copied, from now on.
List<String> clipboard(WidgetTester t) {
  final copied = <String>[];
  t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
    if (c.method == 'Clipboard.setData') copied.add((c.arguments as Map)['text'] as String);
    return null;
  });
  addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
  return copied;
}

/// The path of a file on the list is the path of its copy here.
class _Beside implements Beside {
  _Beside({this.card, this.toc});
  String? card, toc;
  var looks = 0, asks = 0;
  final fetched = <String>[];

  /// Of each file, as the list has it.
  int? size;

  /// What goes wrong.
  Object? lookFails, fetchFails, askFails;
  String? why;

  /// Held back until it is completed.
  Completer<void>? lookHeld, askHeld;

  @override
  Future<({TermFile? card, TermFile? toc})> look() async {
    looks++;
    await lookHeld?.future;
    if (lookFails case final e?) throw e;
    TermFile? file(String? path) => path == null ? null : TermFile(addr: path, path: path, size: size, own: true);
    return (card: file(card), toc: file(toc));
  }

  @override
  Future<String> fetch(TermFile f) async {
    fetched.add(f.path);
    if (fetchFails case final e?) throw e;
    return f.path;
  }

  @override
  String? whyNotAsk() => why;

  @override
  Future<void> askForCard() async {
    asks++;
    await askHeld?.future;
    if (askFails case final e?) throw e;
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
  late Directory tmp;

  /// The document's directory: `<tmp>/w/docs`, as `/w/docs` on its own device.
  late String dir;
  late List<(String, String)> calls;
  final savedCaps = caps, savedChannel = mobileChannel;

  setUp(() {
    tmp = Directory(Directory.systemTemp.createTempSync('viewer_test').resolveSymbolicLinksSync());
    dir = '${tmp.path}/w/docs'.replaceAll(r'\', '/');
    Directory('$dir/img').createSync(recursive: true);
    calls = [];
    const channel = MethodChannel('rapp/ios');
    final m = TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add((c.method, '${(c.arguments as Map).values.first}'.replaceAll(r'\', '/')));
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

  test('viewKindOf', () {
    void all(String names, ViewKind kind) {
      for (final n in names.split(' ')) {
        expect(viewKindOf('/w.d/a.$n', 10), kind, reason: n);
        expect(viewKindOf('/w.d/a.${n.toUpperCase()}', 10), kind, reason: n);
      }
    }

    all('md markdown', ViewKind.markdown);
    all('png jpg jpeg gif webp bmp', ViewKind.image);
    all('txt log json yaml yml toml csv rs dart swift kt py js ts go c h cpp java sh css xml ini conf diff patch', ViewKind.text);
    all('html htm', ViewKind.html);
    all('pdf heic svg docx zip mp4 xyz', ViewKind.system);
    for (final n in ['Makefile', 'LICENSE', '.gitignore']) {
      expect(viewKindOf('/w.d/$n', 10), ViewKind.text, reason: n);
    }
    const most = 2 * 1024 * 1024;
    for (final (name, kind) in [('a.md', ViewKind.markdown), ('a.txt', ViewKind.text), ('a', ViewKind.text)]) {
      expect(viewKindOf(name, most), kind);
      expect(viewKindOf(name, most + 1), ViewKind.system);
    }
    expect(viewKindOf('a.png', most + 1), ViewKind.image);
    expect(viewKindOf('a.html', most + 1), ViewKind.html);
  });

  test('previewKindOf: the lists of kind_of in rust/conn/src/res/preview.rs', () {
    expect(previewKindOf('/a/B.PNG'), PreviewKind.image);
    expect(previewKindOf(r'C:\a\c.heic'), PreviewKind.image);
    expect(previewKindOf('/a/v.MOV'), PreviewKind.video);
    for (final n in 'png jpg jpeg webp bmp heic'.split(' ')) {
      expect(previewKindOf('/a/x.$n'), PreviewKind.image, reason: n);
    }
    for (final n in 'mp4 mov m4v'.split(' ')) {
      expect(previewKindOf('/a/x.$n'), PreviewKind.video, reason: n);
    }
    for (final none in ['/a/x.gif', '/a/png', '/a/.mp4', '/a.png/x', '/a/x.txt', '']) {
      expect(previewKindOf(none), isNull, reason: none);
    }
  });

  /// Files are read and pictures decoded outside the test's own time.
  Future<void> settle(WidgetTester t) async {
    for (var i = 0, waits = 0; i < 16 && waits < 1000; waits++) {
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
      await t.pump(const Duration(milliseconds: 50));
      // Markdown is parsed in an isolate, which takes as long as it takes.
      if (find.text('正在打开…').evaluate().isEmpty) i++;
    }
  }

  Future<void> open(WidgetTester t, String name,
      {String? stale,
      Beside? beside,
      Size size = const Size(390, 844),
      double scale = 1,
      RappTheme theme = RappTheme.matrix,
      String? source,
      PreviewOf? preview,
      ShareLinkTarget? link}) async {
    t.view.physicalSize = size;
    t.view.devicePixelRatio = 1;
    addTearDown(t.view.reset);
    // Anew: the page of the last one is still there.
    await t.pumpWidget(const SizedBox());
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(theme),
      builder: (c, child) => MediaQuery(data: MediaQuery.of(c).copyWith(textScaler: TextScaler.linear(scale)), child: child!),
      home: Builder(
        builder: (c) => TextButton(
          onPressed: () => openViewer(
              c,
              ViewFile(
                  path: '$dir/$name',
                  source: source ?? '/w/docs/$name',
                  device: '111',
                  staleLine: stale,
                  beside: beside,
                  preview: preview,
                  link: link)),
          child: const Text('go'),
        ),
      ),
    ));
    await t.tap(find.text('go'));
    await settle(t);
  }

  Future<void> show(WidgetTester t, String markdown,
      {String? stale, Beside? beside, Size size = const Size(390, 844), double scale = 1, RappTheme theme = RappTheme.matrix}) {
    File('$dir/a.md').writeAsStringSync(markdown);
    return open(t, 'a.md', stale: stale, beside: beside, size: size, scale: scale, theme: theme);
  }

  Future<void> png(WidgetTester t, String path, {int width = 40, int height = 20}) => t.runAsync(() async {
        final r = ui.PictureRecorder();
        Canvas(r).drawRect(Rect.fromLTWH(0, 0, width / 2, height / 2), Paint());
        final image = await r.endRecording().toImage(width, height);
        File(path).writeAsBytesSync((await image.toByteData(format: ui.ImageByteFormat.png))!.buffer.asUint8List());
        image.dispose();
      });

  Finder has(String words) => find.descendant(of: find.byType(MdView), matching: find.textContaining(words, findRichText: true));
  TextStyle styleOf(WidgetTester t, String words) {
    final text = t.widgetList<RichText>(find.descendant(of: find.byType(MdView), matching: find.byType(RichText)));
    TextStyle? found;
    void look(InlineSpan s, TextStyle over) {
      final style = over.merge(s.style);
      if (s is! TextSpan) return;
      if ((s.text ?? '').contains(words)) found ??= style;
      for (final c in s.children ?? const <InlineSpan>[]) {
        look(c, style);
      }
    }

    for (final r in text) {
      look(r.text, const TextStyle());
    }
    return found!;
  }

  testWidgets('headings are bigger, and lists go in by level', (t) async {
    await show(t, '# One\n\n### Three\n\nwords\n\n- first\n  - second\n\n1. [x] third\n2. [ ] fourth');
    double size(String w) => styleOf(t, w).fontSize!;
    expect(size('One'), greaterThan(size('Three')));
    expect(size('Three'), greaterThan(size('words')));
    expect(styleOf(t, 'One').fontWeight, FontWeight.w700);
    double left(String w) => t.getTopLeft(has(w).first).dx;
    expect(left('first'), greaterThan(left('words')));
    expect(left('second'), greaterThan(left('first')));
    expect(find.text('•'), findsNWidgets(2));
    expect(find.byIcon(Icons.check_box), findsOneWidget);
    expect(find.byIcon(Icons.check_box_outline_blank), findsOneWidget);
    expect(t.takeException(), isNull);
  });

  testWidgets('a wide table and long code lines scroll sideways inside themselves', (t) async {
    String row(String c) => '|${[for (var i = 0; i < 30; i++) '$c$i'].join('|')}|';
    await show(t, '${row('head')}\n${'|-' * 30}|\n${row('cell')}\n\n```\ncode ${'x' * 300} end\n```\n\nafter', theme: RappTheme.avatar);
    expect(t.takeException(), isNull);
    final look = tokensFor(RappTheme.avatar);
    expect((styleOf(t, 'code').fontFamily, styleOf(t, 'after').fontFamily), (look.mono, look.font));
    for (final words in ['cell3', 'code']) {
      final across = find.ancestor(of: has(words).first, matching: find.byType(Scrollable)).first;
      expect(t.widget<Scrollable>(across).axis, Axis.horizontal);
      final before = t.getTopLeft(has(words).first).dx;
      await t.drag(across, const Offset(-200, 0), warnIfMissed: false);
      await t.pump();
      expect(t.getTopLeft(has(words).first).dx, lessThan(before - 100), reason: words);
    }
    expect(t.getTopLeft(has('after').first).dx, lessThan(40));
  });

  testWidgets('it holds in every theme, with big letters, on a small screen', (t) async {
    for (final theme in RappTheme.values) {
      await show(t, '# A long heading of many words\n\n- [ ] task\n  1. in\n\n> quote\n> - item\n\n|a|b|\n|-|-|\n|1|2|\n\n## B\n\n${'> ' * 30}deep',
          size: const Size(320, 480), scale: 3, stale: '连不上对方，这是 12月8日 13:20 取的', theme: theme);
      expect(t.takeException(), isNull);
      await t.drag(find.byType(MdView), const Offset(0, -2000));
      await t.pump();
      expect(t.takeException(), isNull);
      await t.tap(find.byTooltip('大纲'));
      await t.pumpAndSettle();
      expect(t.takeException(), isNull);
    }
  });

  group('pictures', () {
    testWidgets('one beside the document or below it is shown, no wider than the page', (t) async {
      await png(t, '$dir/img/a b.png');
      await png(t, '$dir/big.png', width: 2000, height: 1000);
      await show(t, '![](img/a%20b.png)\n\n![](./img/../big.png)\n\n<img src="img/a b.png">');
      final shown = find.byType(RawImage);
      expect(shown, findsNWidgets(3));
      expect(t.getSize(shown.at(0)), const Size(40, 20));
      final big = t.getSize(shown.at(1));
      expect((big.width <= 390, big.width > 300, (big.width / big.height).round()), (true, true, 2));
      expect(t.widget<RawImage>(shown.at(1)).image!.width, lessThanOrEqualTo(390), reason: 'decoded as wide as it is shown');
      expect(find.textContaining('缺图'), findsNothing);
    });

    testWidgets('one that is not here, outside, or on the web is missing, and nothing is asked for', (t) async {
      await png(t, '${tmp.path}/w/up.png');
      await png(t, '$dir/in.png');
      Link('$dir/out.png').createSync('${tmp.path}/w/up.png');
      Link('$dir/up').createSync('${tmp.path}/w');
      final net = _Net();
      final saved = HttpOverrides.current;
      HttpOverrides.global = net;
      addTearDown(() => HttpOverrides.global = saved);
      final refs = {
        'gone.png': 'gone.png',
        '../up.png': 'up.png',
        'img/../../up.png': 'up.png',
        '${tmp.path}/w/up.png': 'up.png',
        'file://${tmp.path}/w/docs/in.png': 'in.png',
        '%2E%2E/up.png': 'up.png',
        'out.png': 'out.png',
        'up/up.png': 'up.png',
        'https://example.com/i/net.png?x=1': 'net.png',
        '//example.com/two.png': 'two.png',
        'img': 'img',
      };
      for (final MapEntry(key: ref, value: name) in refs.entries) {
        await show(t, '![]($ref)');
        expect(find.text('缺图：$name'), findsOneWidget, reason: ref);
        expect(find.byType(RawImage), findsNothing, reason: ref);
      }
      await show(t, '![](in.png)');
      expect(find.byType(RawImage), findsOneWidget);
      expect(net.clients, 0);
    }, skip: Platform.isWindows);

    testWidgets('a very tall one is decoded smaller', (t) async {
      await png(t, '$dir/tall.png', width: 200, height: 12000);
      await show(t, '![](tall.png)');
      for (final page in [false, true]) {
        if (page) await open(t, 'tall.png');
        final image = t.widget<RawImage>(find.byType(RawImage)).image!;
        expect(image.height, inInclusiveRange(4000, 8192));
        expect(image.width / image.height, closeTo(200 / 12000, 0.001));
      }
    });

    testWidgets('one so tall that it would lose more than half its width is the system\'s, but stays in its document', (t) async {
      for (final (name, height) in [('fits.png', 16384), ('taller.png', 16385)]) {
        // Black, one bit for each pixel: the test's canvas makes none that high.
        List<int> part(String type, List<int> data) {
          final body = [...type.codeUnits, ...data];
          var crc = 0xFFFFFFFF;
          for (final b in body) {
            crc ^= b;
            for (var i = 0; i < 8; i++) {
              crc = crc.isOdd ? (crc >> 1) ^ 0xEDB88320 : crc >> 1;
            }
          }
          List<int> four(int n) => [n >> 24 & 255, n >> 16 & 255, n >> 8 & 255, n & 255];
          return [...four(data.length), ...body, ...four(crc ^ 0xFFFFFFFF)];
        }

        File('$dir/$name').writeAsBytesSync([
          0x89, ...'PNG\r\n\x1a\n'.codeUnits,
          ...part('IHDR', [0, 0, 0, 8, 0, 0, height >> 8, height & 255, 1, 0, 0, 0, 0]),
          ...part('IDAT', zlib.encode(List.filled(2 * height, 0))),
          ...part('IEND', []), //
        ]);
      }
      await show(t, '![](taller.png)\n\n[to fits](fits.png)\n\n[to taller](taller.png)');
      expect(find.byType(RawImage), findsOneWidget);
      Future<void> tap(String words) async {
        await t.scrollUntilVisible(has(words), 2000, scrollable: find.byType(Scrollable).first);
        await t.tapOnText(find.textRange.ofSubstring(words));
        await settle(t);
      }

      await tap('to taller');
      expect(calls, [('openFile', '$dir/taller.png')]);
      await tap('to fits');
      expect(calls, hasLength(1));
      expect(find.byType(InteractiveViewer), findsOneWidget);
    });

    testWidgets('one that cannot be decoded is missing', (t) async {
      File('$dir/bad.png').writeAsStringSync('no picture');
      await show(t, '![](bad.png)');
      expect(find.text('缺图：bad.png'), findsOneWidget);
      expect(t.takeException(), isNull);
    });

    testWidgets('a newer copy at the same place is shown, not the one from before', (t) async {
      await png(t, '$dir/p.png');
      await show(t, '![](p.png)');
      expect(t.getSize(find.byType(RawImage)), const Size(40, 20));
      await png(t, '$dir/p.png', width: 60, height: 60);
      await show(t, '![](p.png)');
      expect(t.getSize(find.byType(RawImage)), const Size(60, 60));
    });

    testWidgets('a picture by itself zooms', (t) async {
      await png(t, '$dir/p.png', width: 200, height: 100);
      await open(t, 'p.png');
      expect(find.text('p.png'), findsOneWidget);
      expect(find.byType(RawImage), findsOneWidget);
      expect(find.byTooltip('大纲'), findsNothing);
      double scale() => t.renderObject<RenderBox>(find.byType(RawImage)).getTransformTo(null).getMaxScaleOnAxis();
      expect(scale(), 1);
      final at = t.getCenter(find.byType(InteractiveViewer));
      final one = await t.startGesture(at - const Offset(20, 0)), two = await t.startGesture(at + const Offset(20, 0));
      for (var i = 0; i < 4; i++) {
        await one.moveBy(const Offset(-20, 0));
        await two.moveBy(const Offset(20, 0));
        await t.pump();
      }
      await one.up();
      await two.up();
      await t.pumpAndSettle();
      expect(scale(), greaterThan(1.5));
    });
  });

  group('a preview', () {
    const mb = 1024 * 1024, orig = 62 * mb ~/ 10, label = '预览图 · 原图 6.2 MB';
    late _Original original;
    final button = find.byKey(const Key('doc-original')), stop = find.byKey(const Key('viewer-original-stop'));
    final there = find.byKey(const Key('viewer-there'));
    setUp(() => original = _Original());

    PreviewOf previewOf({bool opens = false, int? size = orig}) =>
        PreviewOf(kind: PreviewKind.image, bytes: mb, orig: size, width: 40, height: 20, opens: opens, original: original);

    /// The preview of `/w/docs/a.png` is `a.png.jpg`, 40 × 20; the original is `a.png`, 80 × 80.
    Future<void> preview(WidgetTester t, {bool opens = false, int? size = orig, Size screen = const Size(390, 844), double scale = 1}) async {
      await png(t, '$dir/a.png.jpg');
      await png(t, '$dir/a.png', width: 80, height: 80);
      await open(t, 'a.png.jpg', source: '/w/docs/a.png', preview: previewOf(opens: opens, size: size), size: screen, scale: scale);
    }

    Size decoded(WidgetTester t) {
      final i = t.widget<RawImage>(find.byType(RawImage)).image!;
      return Size(i.width.toDouble(), i.height.toDouble());
    }

    testWidgets('says that it is one, with 「原图」 at the top', (t) async {
      await preview(t);
      expect(find.text('a.png'), findsOneWidget);
      expect(find.text(label), findsOneWidget);
      expect(button, findsOneWidget);
      expect(t.getTopLeft(button).dy, t.getTopLeft(find.byKey(const Key('doc-share'))).dy);
      expect(t.getSize(button).height, greaterThanOrEqualTo(barIconTap), reason: 'the top bar\'s tap target');
      expect(there, findsNothing);
      expect(decoded(t).aspectRatio, 2);
      await preview(t, opens: true, size: null);
      expect(find.text('预览图'), findsOneWidget);
      expect(t.getSize(there).height, greaterThanOrEqualTo(phoneTap));
    });

    testWidgets('「原图」 over the limit asks first, without 「在远端打开」', (t) async {
      original.big = orig;
      await preview(t, opens: true);
      await t.tap(button);
      await t.pumpAndSettle();
      expect(find.text('a.png 有 6.2 MB'), findsOneWidget);
      final dialog = find.byType(AlertDialog);
      for (final words in ['取消', '仍然下载']) {
        expect(find.descendant(of: dialog, matching: find.text(words)), findsOneWidget);
      }
      expect(find.descendant(of: dialog, matching: find.text('在远端打开')), findsNothing);
      await t.tap(find.text('取消'));
      await t.pumpAndSettle();
      expect(original.asked, [orig]);
      expect(original.coming, isNull);
      expect(find.text(label), findsOneWidget);
      await t.tap(button);
      await t.pumpAndSettle();
      await t.tap(find.text('仍然下载'));
      await t.pump();
      expect(original.coming, isNotNull);
    });

    testWidgets('while it comes the line says how far, with 「取消」', (t) async {
      await preview(t);
      await t.tap(button);
      await t.pump();
      original.notes.value = 'a.png 1.0 / 6.2 MB';
      await t.pump();
      expect(find.text('a.png 1.0 / 6.2 MB'), findsOneWidget);
      expect(find.text(label), findsNothing);
      expect(t.getSize(stop).height, greaterThanOrEqualTo(phoneTap));
      await t.tap(button);
      await t.pump();
      expect(original.fetches, 1, reason: 'one at a time');
      await t.tap(stop);
      await t.pump();
      expect(original.stops, 1);
      expect((find.text(label).evaluate().length, stop.evaluate().length), (1, 0));
      expect(decoded(t).aspectRatio, 2);
    });

    testWidgets('once it is here it is shown and shared, and the line and 「原图」 are gone', (t) async {
      await preview(t, opens: true);
      await t.tap(button);
      await t.pump();
      original.coming!.complete('$dir/a.png');
      await settle(t);
      expect(decoded(t).aspectRatio, 1);
      expect((button.evaluate().length, there.evaluate().length, find.text(label).evaluate().length), (0, 0, 0));
      await t.tap(find.byTooltip('分享'));
      await t.pump();
      expect(calls, [('share', '$dir/a.png')]);
    });

    testWidgets('one that is here from before says so', (t) async {
      await preview(t);
      await t.tap(button);
      await t.pump();
      original.notes.value = '连不上对方，这是 12月8日 13:20 取的';
      original.coming!.complete('$dir/a.png');
      await settle(t);
      expect(decoded(t).aspectRatio, 1);
      expect(find.text('连不上对方，这是 12月8日 13:20 取的'), findsOneWidget);
      expect(stop, findsNothing);
    });

    testWidgets('a failure leaves the preview and says why', (t) async {
      await preview(t);
      await t.tap(button);
      await t.pump();
      original.notes.value = '文件已经不在了';
      original.coming!.complete(null);
      await t.pump();
      await t.pump();
      expect(find.text('文件已经不在了'), findsOneWidget);
      expect((button.evaluate().length, find.text(label).evaluate().length), (1, 1));
      expect(decoded(t).aspectRatio, 2);
    });

    testWidgets('「在远端打开」 has its device open it, and leaves the page when the app went there', (t) async {
      await preview(t, opens: true);
      original.thereSays = '已在 mini 上用 预览 打开';
      await t.tap(there);
      await t.pumpAndSettle();
      expect((original.theres, find.text('已在 mini 上用 预览 打开').evaluate().length), (1, 1));
      expect(find.byType(ViewerPage), findsOneWidget);
      original.thereSays = '';
      await t.tap(there);
      await t.pumpAndSettle();
      expect(find.byType(ViewerPage), findsOneWidget);
      original.thereSays = null;
      await t.tap(there);
      await t.pumpAndSettle();
      expect(find.byType(ViewerPage), findsNothing);
    });

    testWidgets('leaving the page stops what is coming', (t) async {
      await preview(t);
      await t.tap(button);
      await t.pump();
      await t.tap(find.byKey(const Key('doc-back')));
      await t.pumpAndSettle();
      expect(original.stops, 1);
    });

    testWidgets('it fits on a small screen with big letters', (t) async {
      for (final opens in [false, true]) {
        await preview(t, opens: opens, screen: const Size(320, 480), scale: 2);
        expect(t.takeException(), isNull);
        await t.tap(button);
        await t.pump();
        original.notes.value = 'a.png 3.2 / 12 MB · 1.1 MB/s · 还要 8 秒';
        await t.pump();
        expect(t.takeException(), isNull);
        await t.tap(stop);
        await t.pump();
      }
    });

    testWidgets('a picture without one looks as before', (t) async {
      await png(t, '$dir/p.png');
      await open(t, 'p.png');
      expect((button.evaluate().length, there.evaluate().length), (0, 0));
      expect(find.textContaining('预览图'), findsNothing);
    });
  });

  group('links', () {
    testWidgets('a web address opens the browser', (t) async {
      await show(t, 'see [the site](https://example.com/x)');
      await t.tapOnText(find.textRange.ofSubstring('the site'));
      await settle(t);
      expect(calls, [('openUrl', 'https://example.com/x')]);
    });

    testWidgets('a web address opens a web page over it where there is the browser', (t) async {
      final (savedHere, savedView) = (browserHere, webView);
      addTearDown(() {
        browserHere = savedHere;
        webView = savedView;
      });
      browserHere = true;
      webView = (params) => const SizedBox.expand();
      await show(t, 'see [x](https://e.test/a)');
      await t.tapOnText(find.textRange.ofSubstring('x'));
      await settle(t);
      expect(find.byType(WebPage), findsOneWidget);
      expect(find.text('e.test'), findsOneWidget);
      expect(calls, isEmpty);
    });

    testWidgets('a copy that is there opens in the viewer, or where its kind opens', (t) async {
      File('$dir/img/b.md').writeAsStringSync('# The other one');
      File('$dir/c.pdf').writeAsStringSync('x');
      File('$dir/d.sh').writeAsStringSync('x');
      await show(t, '[to b](img/b.md#top)\n\n[to c](c.pdf)\n\n[to d](d.sh)\n\n[to e](gone.md)');
      Future<void> tap(String words) async {
        await t.tapOnText(find.textRange.ofSubstring(words));
        await settle(t);
      }

      await tap('to b');
      expect(has('The other one'), findsOneWidget);
      expect(find.text('b.md'), findsOneWidget);
      await t.tap(find.byKey(const Key('doc-back')));
      await settle(t);
      expect(has('The other one'), findsNothing);
      await tap('to c');
      expect(calls, [('openFile', '$dir/c.pdf')]);
      await tap('to d');
      expect(calls.last, ('share', '$dir/d.sh'), reason: 'what can run is not opened');
      await tap('to e');
      expect(find.text('这个文件没有取来'), findsOneWidget);
      expect(calls, hasLength(2));
    });

    testWidgets('a web page beside it opens a copy page over it', (t) async {
      final (savedHere, savedView) = (readerHere, copyView);
      addTearDown(() {
        readerHere = savedHere;
        copyView = savedView;
      });
      readerHere = true;
      final savedBrowser = browserHere;
      browserHere = true;
      addTearDown(() => browserHere = savedBrowser);
      copyView = (params) => const SizedBox.expand();
      File('$dir/b.html').writeAsStringSync('<p>b</p>');
      await show(t, '[to b](b.html)');
      await t.tapOnText(find.textRange.ofSubstring('to b'));
      await settle(t);
      expect(find.byType(CopyPage), findsOneWidget);
      expect(find.text('b.html'), findsOneWidget);
      expect(calls, isEmpty);
    });

    testWidgets('完成 closes every page it opened and leaves what was under', (t) async {
      File('$dir/img/b.md').writeAsStringSync('# The other one');
      await show(t, '[to b](img/b.md)');
      await t.tapOnText(find.textRange.ofSubstring('to b'));
      await settle(t);
      expect(has('The other one'), findsOneWidget);
      await t.tap(find.byKey(const Key('doc-done')));
      await settle(t);
      expect(find.text('go'), findsOneWidget);
      expect(find.byType(ViewerPage, skipOffstage: false), findsNothing);
    });

    testWidgets('one that leads out of the directory says that it cannot be opened here', (t) async {
      File('${tmp.path}/w/up.md').writeAsStringSync('x');
      for (final ref in ['../up.md', '/w/docs/a.md', r'..\up.md', 'img/../../up.md', '#nowhere']) {
        await show(t, '[there]($ref)');
        await t.tapOnText(find.textRange.ofSubstring('there'));
        await settle(t);
        expect(find.text('这里打不开这个链接'), findsOneWidget, reason: ref);
      }
      expect(calls, isEmpty);
    });

    testWidgets('one to a heading jumps there', (t) async {
      await show(t, '[go on](#第-2-节-1)\n\n[back](#Top)\n\n# Top\n\n${[for (var i = 0; i < 300; i++) '## 第 ${i % 100} 节\n\nword $i'].join('\n\n')}');
      final top = t.getTopLeft(find.byType(MdView)).dy;
      await t.tapOnText(find.textRange.ofSubstring('go on'));
      await t.pumpAndSettle();
      expect(t.getTopLeft(has('第 2 节').first).dy - top, inInclusiveRange(0, 30));
      expect(has('word 102'), findsWidgets);
      expect(calls, isEmpty);
    });
  });

  group('大纲', () {
    testWidgets('is there with two headings or more', (t) async {
      await show(t, '# One\n\nwords');
      expect(find.byTooltip('大纲'), findsNothing);
      await show(t, '# One\n\n## Two');
      expect(find.byTooltip('大纲'), findsOneWidget);
      expect(t.getSize(find.byKey(const Key('doc-outline'))).height, greaterThanOrEqualTo(barIconTap), reason: 'the top bar\'s tap target');
    });

    testWidgets('lists them by level, and a tap brings one to the top, in a long document too', (t) async {
      await show(t, [for (var i = 0; i < 1000; i++) '${i.isEven ? '#' : '##'} 第 $i 节\n\n正文 $i'].join('\n\n'));
      final page = find.byType(MdView);
      expect(has('正文').evaluate().length, lessThan(60), reason: 'only what is on the screen is built');
      final top = t.getTopLeft(page).dy;
      final list = find.byKey(const Key('viewer-outline-list'));
      Future<void> pick(int i) async {
        await t.tap(find.byTooltip('大纲'));
        await t.pumpAndSettle();
        final row = find.byKey(Key('outline-${i * 2}'));
        final position = t.state<ScrollableState>(find.descendant(of: list, matching: find.byType(Scrollable))).position;
        for (var tries = 0; row.hitTestable().evaluate().isEmpty && tries < 20; tries++) {
          position.jumpTo(i * position.maxScrollExtent / 999);
          await t.pump();
        }
        await t.tap(row);
        await t.pumpAndSettle();
        expect(list, findsNothing);
      }

      await t.tap(find.byTooltip('大纲'));
      await t.pumpAndSettle();
      double left(int i) => t.getTopLeft(find.descendant(of: list, matching: find.text('第 $i 节'))).dx;
      expect(left(1), greaterThan(left(0)));
      expect(left(2), left(0));
      expect(t.getSize(find.byKey(const Key('outline-0'))).height, greaterThanOrEqualTo(phoneTap));
      await t.tapAt(const Offset(195, 20));
      await t.pumpAndSettle();

      Finder heading(int i) => find.descendant(of: page, matching: find.text('第 $i 节', findRichText: true));
      for (final i in [700, 3, 999, 0, 500]) {
        await pick(i);
        expect(t.getTopLeft(heading(i).first).dy - top, inInclusiveRange(0, 30), reason: '$i');
      }
      // From a heading one can go on both ways.
      await t.drag(page, const Offset(0, 300));
      await t.pumpAndSettle();
      expect(heading(499).hitTestable(), findsWidgets);
      await pick(3);
      await t.drag(page, const Offset(0, 3000));
      await t.pumpAndSettle();
      expect(heading(0).hitTestable(), findsWidgets);
    });
  });

  group('卡片', () {
    final card = find.byKey(const Key('doc-card')), ask = find.byKey(const Key('doc-ask-card'));
    final sheet = find.byKey(const Key('viewer-companion'));
    Finder inSheet(String words) => find.descendant(of: sheet, matching: find.textContaining(words, findRichText: true));
    const changed = '文档后来改过';
    const waiting = '已经请它写了，写好会出现在这里', late = '还没有写好，可以去那个会话看看';

    /// A companion's copy, written [after] the document.
    String companion(String end, String text, {Duration after = const Duration(minutes: 1)}) {
      final f = File('${tmp.path}/files/cards/w/docs/a.md.$end')
        ..createSync(recursive: true)
        ..writeAsStringSync(text);
      f.setLastModifiedSync(DateTime.now().add(after));
      return f.path;
    }

    testWidgets('the text shows before anybody answers, and then the button', (t) async {
      final b = _Beside(card: companion('card.md', '结论'))..lookHeld = Completer();
      await show(t, 'words', beside: b);
      expect(has('words'), findsWidgets);
      expect([card, ask].expand((f) => f.evaluate()), isEmpty);
      b.lookHeld!.complete();
      await settle(t);
      expect(card, findsOneWidget);
      expect(ask, findsNothing);
      expect(t.getSize(card).height, greaterThanOrEqualTo(barIconTap), reason: 'the top bar\'s tap target');
      expect(t.getTopLeft(card).dy, t.getTopLeft(find.byKey(const Key('doc-share'))).dy, reason: 'in the bar, as on the reader');
    });

    testWidgets('a tap shows it as Markdown, each line on its own', (t) async {
      final b = _Beside(card: companion('card.md', '先换**缓存**\n· 两步分开上\n⚠ 没有试过\n→ 要你：定哪天停机'));
      await show(t, 'words', beside: b);
      await t.tap(card);
      await t.pumpAndSettle();
      expect(inSheet('先换缓存\n· 两步分开上\n⚠ 没有试过\n→ 要你：定哪天停机'), findsWidgets);
      expect(t.getSize(sheet).height, lessThan(300), reason: 'no higher than it needs');
      expect(find.text(changed), findsNothing);
      await t.tapAt(const Offset(195, 20));
      await t.pumpAndSettle();
      expect(sheet, findsNothing);
      expect((b.looks, b.fetched.length), (1, 1));
    });

    testWidgets('opened by itself it keeps its lines too; a project\'s own file of such a name is Markdown', (t) async {
      Directory('$dir/files/cards/t').createSync(recursive: true);
      for (final (name, words) in [
        ('files/cards/t/a.md.card.md', 'one\ntwo'),
        ('files/cards/t/a.md.toc.md', 'one two'),
        ('x.card.md', 'one two'),
      ]) {
        File('$dir/$name').writeAsStringSync('one\ntwo');
        await open(t, name);
        expect(has(words), findsWidgets, reason: name);
      }
    });

    testWidgets('one that is older than the document says so', (t) async {
      for (final (after, says) in [(const Duration(minutes: -1), true), (const Duration(minutes: 1), false)]) {
        await show(t, '# One\n\n## Two',
            beside: _Beside(card: companion('card.md', '结论', after: after), toc: companion('toc.md', '- 一', after: after)));
        for (final button in ['卡片', '大纲']) {
          await t.tap(find.byTooltip(button));
          await t.pumpAndSettle();
          expect(sheet, findsOneWidget);
          expect(find.text(changed), says ? findsOneWidget : findsNothing);
          await t.tapAt(const Offset(195, 20));
          await t.pumpAndSettle();
        }
      }
    });

    testWidgets('when nobody can be asked, or it does not come, nothing is said', (t) async {
      for (final b in [
        null,
        _Beside()..lookFails = const FileError('offline'),
        _Beside(card: companion('card.md', 'x'))..fetchFails = const FileError('offline'),
      ]) {
        await show(t, 'words', beside: b);
        expect([card, ask, find.byType(SnackBar)].expand((f) => f.evaluate()), isEmpty);
        expect(has('words'), findsWidgets);
        expect(t.takeException(), isNull);
      }
    });

    testWidgets('one that is gone or too big is as none', (t) async {
      for (final e in const [FileError('gone'), FileTooBig(6 << 20)]) {
        await show(t, '# One\n\n## Two', beside: _Beside(card: companion('card.md', 'x'), toc: companion('toc.md', 'x'))..fetchFails = e);
        expect(card, findsNothing);
        expect(ask, findsOneWidget);
        await t.tap(find.byTooltip('大纲'));
        await t.pumpAndSettle();
        expect(find.byKey(const Key('viewer-outline-list')), findsOneWidget);
      }
    });

    testWidgets('only Markdown can be given one', (t) async {
      File('$dir/a.txt').writeAsStringSync('words');
      await open(t, 'a.txt', beside: _Beside());
      expect(ask, findsNothing);
      await open(t, 'a.txt', beside: _Beside(card: companion('card.md', 'x')));
      expect(card, findsOneWidget);
    });

    testWidgets('a file that is not there is not asked about', (t) async {
      final b = _Beside();
      await open(t, 'gone.md', beside: b);
      expect(b.looks, 0);
      expect(ask, findsNothing);
    });

    testWidgets('「大纲」 shows the one that was written; a heading in it jumps in the document', (t) async {
      final toc = companion('toc.md', '- [第二节](#第-2-节) 说的是二\n- [没有](#没有)');
      await show(t, '# 第 1 节\n\n${'word\n\n' * 200}# 第 2 节\n\n${'word\n\n' * 200}', beside: _Beside(toc: toc));
      await t.tap(find.byTooltip('大纲'));
      await t.pumpAndSettle();
      expect(inSheet('说的是二'), findsWidgets);
      expect(find.byKey(const Key('viewer-outline-list')), findsNothing);
      await t.tapOnText(find.textRange.ofSubstring('第二节'));
      await t.pumpAndSettle();
      expect(sheet, findsNothing);
      expect(t.getTopLeft(has('第 2 节').first).dy - t.getTopLeft(find.byType(MdView)).dy, inInclusiveRange(0, 30));
      // It is there without any heading in the document, too.
      await show(t, 'words', beside: _Beside(toc: toc));
      await t.tap(find.byTooltip('大纲'));
      await t.pumpAndSettle();
      await t.tapOnText(find.textRange.ofSubstring('没有'));
      await t.pumpAndSettle();
      expect(find.text('这里打不开这个链接'), findsOneWidget);
    });

    testWidgets('「生成卡片」 asks once; the card appears by itself, and that is the end of looking', (t) async {
      final b = _Beside()..askHeld = Completer();
      await show(t, 'words', beside: b);
      expect(t.getSize(ask).height, greaterThanOrEqualTo(barIconTap), reason: 'the top bar\'s tap target');
      await t.tap(ask);
      await t.pump();
      await t.tap(ask);
      await t.pump();
      expect(b.asks, 1);
      expect(find.text(waiting), findsNothing);
      b.askHeld!.complete();
      await t.pump();
      expect(find.text(waiting), findsOneWidget);
      expect(ask, findsNothing);
      expect(b.looks, 1);
      await t.pump(const Duration(seconds: 5));
      expect(b.looks, 2);
      b.lookFails = const FileError('offline');
      await t.pump(const Duration(seconds: 5));
      expect((b.looks, find.text(waiting).evaluate().length), (3, 1));
      b
        ..lookFails = null
        ..card = companion('card.md', '结论');
      await t.pump(const Duration(seconds: 5));
      await settle(t);
      expect(card, findsOneWidget);
      expect(find.text(waiting), findsNothing);
      final looks = b.looks;
      await t.pump(const Duration(minutes: 4));
      expect(b.looks, looks);
      expect(find.text(late), findsNothing);
    });

    testWidgets('what does not come in 3 minutes is not waited for', (t) async {
      final b = _Beside();
      await show(t, 'words', beside: b);
      await t.tap(ask);
      await t.pump();
      for (var i = 0; i < 35; i++) {
        await t.pump(const Duration(seconds: 5));
      }
      expect(find.text(waiting), findsOneWidget);
      expect(b.looks, 36);
      await t.pump(const Duration(seconds: 5));
      expect(find.text(late), findsOneWidget);
      final looks = b.looks;
      await t.pump(const Duration(minutes: 1));
      expect(b.looks, looks);
    });

    testWidgets('the session ended: no card is waited for', (t) async {
      const over = '那个会话已经结束';
      final b = _Beside();
      await show(t, 'words', beside: b);
      await t.tap(ask);
      await t.pump();
      b.lookFails = const FileError('no session');
      await t.pump(const Duration(seconds: 5));
      await t.pump();
      expect(find.text(over), findsOneWidget);
      expect(find.text(waiting), findsNothing);
      await t.pump(const Duration(minutes: 4));
      expect((b.looks, find.text(over).evaluate().length), (2, 1));
      // Nobody waits: nothing is said.
      await show(t, 'words', beside: _Beside()..lookFails = const FileError('no session'));
      expect(find.text(over), findsNothing);
      expect(ask, findsNothing);
    });

    testWidgets('while it waits, an outline that did not come is got again only when it is another', (t) async {
      for (final e in const [FileError('gone'), FileTooBig(6 << 20)]) {
        final toc = companion('toc.md', '- 一');
        final b = _Beside(toc: toc)..fetchFails = e;
        await show(t, 'words', beside: b);
        await t.tap(ask);
        await t.pump();
        for (var i = 0; i < 3; i++) {
          await t.pump(const Duration(seconds: 5));
        }
        expect(b.looks, 4);
        expect(b.fetched, [toc]);
        b
          ..fetchFails = null
          ..size = 7;
        await t.pump(const Duration(seconds: 5));
        await settle(t);
        expect(b.fetched, [toc, toc]);
        expect(find.byTooltip('大纲'), findsOneWidget);
      }
    });

    testWidgets('while one look takes long, no other begins', (t) async {
      final b = _Beside();
      await show(t, 'words', beside: b);
      await t.tap(ask);
      await t.pump();
      b.lookHeld = Completer();
      for (var i = 0; i < 4; i++) {
        await t.pump(const Duration(seconds: 5));
      }
      expect(b.looks, 2);
      b.lookHeld!.complete();
      await t.pump();
      await t.pump(const Duration(seconds: 5));
      expect(b.looks, 3);
    });

    testWidgets('closing the page ends it', (t) async {
      final b = _Beside();
      await show(t, 'words', beside: b);
      await t.tap(ask);
      await t.pump();
      b.lookHeld = Completer();
      await t.pump(const Duration(seconds: 5));
      b.card = companion('card.md', 'x');
      await t.tap(find.byKey(const Key('doc-back')));
      await t.pumpAndSettle();
      b.lookHeld!.complete();
      await t.pump(const Duration(minutes: 1));
      expect((b.looks, b.fetched.length), (2, 0));
      // Closed before the session answered.
      final c = _Beside()..askHeld = Completer();
      await show(t, 'words', beside: c);
      await t.tap(ask);
      await t.pump();
      await t.tap(find.byKey(const Key('doc-back')));
      await t.pumpAndSettle();
      c.askHeld!.complete();
      await t.pump(const Duration(minutes: 1));
      expect(c.looks, 1);
      expect(t.takeException(), isNull);
    });

    testWidgets('why it cannot be asked is said, and it can be tried again', (t) async {
      final b = _Beside()..why = '它在等你回答，先去回答';
      await show(t, 'words', beside: b);
      await t.tap(ask);
      await t.pumpAndSettle();
      expect(find.text(b.why!), findsOneWidget);
      expect(b.asks, 0);
      await t.pump(const Duration(seconds: 5));
      await t.pumpAndSettle();
      b
        ..why = null
        ..askFails = const NotAsked('那个会话正忙，等一下再试');
      await t.tap(ask);
      await t.pumpAndSettle();
      expect(find.text('那个会话正忙，等一下再试'), findsOneWidget);
      expect(find.text(waiting), findsNothing);
      b.askFails = null;
      await t.tap(ask);
      await t.pump();
      expect(b.asks, 2);
      expect(find.text(waiting), findsOneWidget);
    });

    testWidgets('all of it fits on a small screen with big letters, in every theme', (t) async {
      for (final theme in RappTheme.values) {
        for (final b in [
          _Beside(),
          _Beside(card: companion('card.md', '结论' * 50, after: const Duration(minutes: -1)), toc: companion('toc.md', '- 一\n' * 300)),
        ]) {
          await show(t, 'words', beside: b, size: const Size(320, 480), scale: 3, theme: theme);
          expect(t.takeException(), isNull);
          await t.tap(b.card == null ? ask : card);
          await t.pumpAndSettle();
          expect(t.takeException(), isNull);
          if (b.card == null) continue;
          await t.tapAt(const Offset(160, 10));
          await t.pumpAndSettle();
          await t.tap(find.byTooltip('大纲'));
          await t.pumpAndSettle();
          expect(t.getSize(sheet).height, lessThan(480));
          expect(t.takeException(), isNull);
        }
      }
    });
  });

  testWidgets('a copy from before says so at the top', (t) async {
    const line = '连不上对方，这是 12月8日 13:20 取的';
    await show(t, 'words', stale: line);
    expect(find.text(line), findsOneWidget);
    expect(t.getTopLeft(find.text(line)).dy, lessThan(t.getTopLeft(has('words').first).dy));
    await show(t, 'words');
    expect(find.text(line), findsNothing);
  });

  testWidgets('what is no UTF-8, and CRLF, is shown all the same', (t) async {
    File('$dir/a.md').writeAsBytesSync([0xEF, 0xBB, 0xBF, ...'# good\r\n\r\nbe'.codeUnits, 0xFF, ...'fore\r\n'.codeUnits]);
    await open(t, 'a.md');
    expect(styleOf(t, 'good').fontWeight, FontWeight.w700);
    expect(has('be\u{FFFD}fore'), findsWidgets);
    File('$dir/a.log').writeAsBytesSync([...'one\r\ntw'.codeUnits, 0xFF, ...'o\r\n'.codeUnits]);
    await open(t, 'a.log', theme: RappTheme.avatar);
    expect(has('one\ntw\u{FFFD}o'), findsWidgets);
    expect(styleOf(t, 'one').fontFamily, tokensFor(RappTheme.avatar).mono);
  });

  testWidgets('a long document, and one endless line, are shown', (t) async {
    for (final (name, text) in [
      ('a.md', '# top\n\n${'word **bold** 中文 `code`\n\n' * 12000}'),
      ('a.md', '# top\n\n${'abc123' * 60000}'),
      ('a.json', '{"top":${'[1,2],' * 300000}'),
    ]) {
      File('$dir/$name').writeAsStringSync(text);
      await open(t, name);
      for (var i = 0; i < 400 && find.byType(MdView).evaluate().isEmpty; i++) {
        await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
        await t.pump();
      }
      expect(t.getTopLeft(has('top').first).dy, lessThan(100), reason: name);
      expect(t.takeException(), isNull);
    }
  });

  testWidgets('text can be selected; blocks are copied as lines', (t) async {
    String? copied;
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
      if (c.method == 'Clipboard.setData') copied = (c.arguments as Map)['text'] as String;
      return null;
    });
    addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await show(t, '# First\n\nsecond\n\n|a|b|\n|-|-|\n|1|2|');
    Future<void> press(String button) async {
      await t.longPressAt(t.getTopLeft(has('second').first) + const Offset(20, 8));
      await t.pumpAndSettle();
      await t.tap(find.text(button));
      await t.pumpAndSettle();
    }

    await press('Copy');
    expect(copied, 'second');
    await press('Select all');
    await t.tap(find.text('Copy'));
    await t.pumpAndSettle();
    expect(copied, 'First\nsecond\na\tb\n1\t2');
  });

  testWidgets('分享 shares the copy', (t) async {
    await show(t, 'words');
    expect(t.getSize(find.byKey(const Key('doc-share'))).height, greaterThanOrEqualTo(barIconTap), reason: 'the top bar\'s tap target');
    await t.tap(find.byTooltip('分享'));
    await t.pump();
    expect(calls, [('share', '$dir/a.md')]);
  });

  testWidgets('the DocBar 分享 offers 分享外链 for a file of a session', (t) async {
    final links = _Links(), copied = clipboard(t);
    final doc = ShareLinkDoc(localDir: () => dir)..set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.d30);
    File('$dir/a.md').writeAsStringSync('words');
    await open(t, 'a.md', link: ShareLinkTarget(api: links, doc: doc, device: '111', term: 't', path: '/w/docs/a.md'));
    await t.tap(find.byKey(const Key('doc-share')));
    await t.pumpAndSettle();
    expect(find.text('分享文件'), findsOneWidget);
    await t.tap(find.byKey(const Key('share-link')));
    await t.pumpAndSettle();
    expect(links.calls, [('111', 't', '/w/docs/a.md')]);
    expect(copied, ['https://s.example/x']);
    expect(find.text('链接已复制，30 天后失效'), findsOneWidget);
    expect(calls, isEmpty, reason: 'the file itself is not shared');
    await t.tap(find.byKey(const Key('doc-share')));
    await t.pumpAndSettle();
    await t.tap(find.byKey(const Key('share-file')));
    await t.pump();
    expect(calls, [('share', '$dir/a.md')]);
  });

  testWidgets('a file that is there but cannot be read does not say that it is gone', (t) async {
    File('$dir/a.md').writeAsStringSync('x');
    Process.runSync('chmod', ['000', '$dir/a.md']);
    await open(t, 'a.md');
    expect(find.text('没有打开'), findsOneWidget);
    expect(t.takeException(), isNull);
  }, skip: Platform.isWindows);

  testWidgets('a file that went meanwhile says so', (t) async {
    await open(t, 'gone.md');
    expect(find.text('文件已经不在了'), findsOneWidget);
    expect(t.takeException(), isNull);
    await t.tap(find.byKey(const Key('doc-back')));
    await t.pumpAndSettle();
    expect(find.text('go'), findsOneWidget);
  });
}
