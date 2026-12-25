// Pictures of the app's own page on a computer, for a person to look at (desk-reader): a Markdown file and a picture,
// opened as a Mac opens them (openView, which is ViewerPage's there), at 1280 × 800 on a Retina screen. Not part of the
// suite:
//   RAPP_DESK_SHOTS=<dir> flutter test test/view/desk_reader_shots_test.dart
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/reader.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/viewer_page.dart';

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

const _doc = '''# 设计说明

这份文档讲电脑上的阅读页：点开会话里的 Markdown 和图片，不再跳到别的程序，直接在 rApp 里看。

## 为什么要改

以前在电脑上点开一个文档，系统会挑一个程序打开它。有时是文本编辑器，有时是浏览器，每次都要来回切窗口。现在和手机上一样，文档就在 rApp 里打开，看完点右上角的完成就回来了。

## 能做什么

- 看标题、正文、列表和代码，排版和手机上一样
- 图片按窗口大小显示，可以放大看细节
- 想用别的程序改，点顶栏的「用外部程序打开」
- 有分享外链时，顶栏还有「分享」

## 怎么试

```sh
rapp term open ~/project
cat 设计说明.md
```

> 网页、PDF 和 Office 文件还是交给系统打开。

1. 在会话里点文件名
2. 看完点完成
3. 回到原来的会话
''';

/// A 1600 × 1000 picture: a gradient with a few shapes on it.
Future<Uint8List> _picture() async {
  const size = Size(1600, 1000);
  final rec = ui.PictureRecorder();
  final c = Canvas(rec);
  c.drawRect(
      Offset.zero & size,
      Paint()
        ..shader = ui.Gradient.linear(Offset.zero, Offset(size.width, size.height),
            [const Color(0xff1e3a8a), const Color(0xff7c3aed), const Color(0xfff97316)], [0, .55, 1]));
  c.drawCircle(const Offset(420, 380), 220, Paint()..color = const Color(0xccfacc15));
  c.drawRect(const Rect.fromLTWH(900, 200, 460, 300), Paint()..color = const Color(0xb310b981));
  final tri = Path()
    ..moveTo(700, 900)
    ..lineTo(1000, 560)
    ..lineTo(1300, 900)
    ..close();
  c.drawPath(tri, Paint()..color = const Color(0xccec4899));
  c.drawRect(Offset.zero & size, Paint()
    ..style = PaintingStyle.stroke
    ..strokeWidth = 24
    ..color = const Color(0xffffffff));
  final image = await rec.endRecording().toImage(size.width.toInt(), size.height.toInt());
  final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
  return bytes!.buffer.asUint8List();
}

void main() {
  final dir = Platform.environment['RAPP_DESK_SHOTS'];
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';

  setUpAll(() async {
    if (dir == null) return;
    await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
    await _font('Inter', ['/System/Library/Fonts/SFNS.ttf']);
    for (final (f, p) in [
      ('PingFang SC', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('Hiragino Sans GB', '/System/Library/Fonts/Hiragino Sans GB.ttc'),
      ('SF Mono', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('Menlo', '/System/Library/Fonts/STHeiti Medium.ttc'),
      ('monospace', '/System/Library/Fonts/Hiragino Sans GB.ttc'),
    ]) {
      await _font(f, [p]);
    }
    await _font('MaterialIcons', ['$flutterRoot/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf']);
  });

  testWidgets('shots', skip: dir == null, (tester) async {
    Directory(dir!).createSync(recursive: true);
    final tmp = Directory.systemTemp.createTempSync('desk_shots');
    final savedCaps = caps, savedReader = readerHere;
    caps = PlatformCaps.forOs('macos');
    readerHere = false;
    addTearDown(() {
      caps = savedCaps;
      readerHere = savedReader;
      tmp.deleteSync(recursive: true);
    });
    final md = File('${tmp.path}/设计说明.md')..writeAsStringSync(_doc);
    final pic = File('${tmp.path}/截图.png');
    final bytes = await tester.runAsync(_picture);
    pic.writeAsBytesSync(bytes!);

    const size = Size(1280, 800);
    tester.view.physicalSize = size * 2;
    tester.view.devicePixelRatio = 2;
    final data = themeDataFor(RappTheme.matrix, platform: TargetPlatform.macOS);

    for (final (name, path, source) in [
      ('desk-md', md.path, '/Users/demo/project/设计说明.md'),
      ('desk-image', pic.path, '/Users/demo/project/截图.png'),
    ]) {
      final key = GlobalKey();
      await tester.pumpWidget(RepaintBoundary(
        key: key,
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: data,
          home: Builder(
            builder: (c) => Scaffold(
              body: Center(
                child: TextButton(
                  onPressed: () => openView(c, ViewFile(path: path, source: source, device: 'm1', deviceName: 'mini')),
                  child: const Text('go'),
                ),
              ),
            ),
          ),
        ),
      ));
      await tester.tap(find.text('go'));
      for (var i = 0; i < 12; i++) {
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 100)));
        await tester.pump(const Duration(milliseconds: 100));
      }
      expect(find.byType(ViewerPage), findsOneWidget, reason: name);
      expect(tester.takeException(), isNull, reason: name);
      final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
      await tester.runAsync(() async {
        final image = await boundary.toImage(pixelRatio: 2);
        final png = await image.toByteData(format: ui.ImageByteFormat.png);
        File('$dir/$name.png').writeAsBytesSync(png!.buffer.asUint8List());
      });
      await tester.pumpWidget(const SizedBox());
      await tester.pump(const Duration(seconds: 1));
    }
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
  });
}
