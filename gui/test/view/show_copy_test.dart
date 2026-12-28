// Who shows a copy on a phone or tablet (built-in browser spec §7.1, segment 1, §16): Markdown and text the reader, pictures
// still the Flutter viewer, and the viewer also when the reader cannot be shown; a web page a copy page.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/copy_page.dart';
import 'package:rapp/view/reader.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/viewer_page.dart';
import 'package:rapp/view/web_page.dart' show browserHere;

void main() {
  final binding = TestWidgetsFlutterBinding.ensureInitialized();
  late Directory tmp;
  late String dir;
  late List<String> calls;
  /// The paths the reader views were made for.
  late List<Object?> readers;
  final saved = mobileChannel;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('show');
    dir = tmp.resolveSymbolicLinksSync();
    calls = [];
    readers = [];
    readerHere = true;
    readerView = (params, created) {
      readers.add(params['path']);
      return const SizedBox.expand();
    };
    copyView = (params) => const SizedBox.expand();
    const channel = MethodChannel('rapp/ios');
    final m = binding.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add(c.method);
      return true;
    });
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    mobileChannel = IosChannel();
  });
  tearDown(() {
    mobileChannel = saved;
    tmp.deleteSync(recursive: true);
  });

  Future<void> open(WidgetTester t, String name) async {
    if (!File('$dir/$name').existsSync()) File('$dir/$name').writeAsStringSync('# 正文');
    await t.pumpWidget(const SizedBox());
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Builder(
        builder: (c) => TextButton(
          onPressed: () => openView(c, ViewFile(path: '$dir/$name', source: '/w/$name', device: '1')),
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

  testWidgets('Markdown and text go to the reader', (t) async {
    for (final name in ['a.md', 'b.txt', 'c.rs', 'Makefile']) {
      await open(t, name);
    }
    expect(readers, [for (final n in ['a.md', 'b.txt', 'c.rs', 'Makefile']) '$dir/$n']);
    expect(find.byType(ReaderPage), findsOneWidget);
    expect(find.byType(ViewerPage), findsNothing);
  });

  testWidgets('when the reader cannot be shown, the viewer shows it', (t) async {
    readerHere = false;
    await open(t, 'a.md');
    expect(find.byType(ViewerPage), findsOneWidget);
  });

  testWidgets('a web page is the browser\'s: a copy page, never the platform\'s own', (t) async {
    final savedBrowser = browserHere;
    browserHere = true;
    addTearDown(() => browserHere = savedBrowser);
    File('$dir/a.html').writeAsStringSync('<p>x</p>');
    final viewed = <String>[];
    await showCopy(ViewFile(path: '$dir/a.html', source: '/w/a.html', device: '1'), view: (f) async => viewed.add(f.path));
    expect(viewed, ['$dir/a.html']);
    expect(calls, isEmpty);
    await open(t, 'a.html');
    expect(find.byType(CopyPage), findsOneWidget);
    expect(readers, isEmpty);
    expect(calls, isEmpty, reason: 'nothing goes to the platform');
  });

  testWidgets('a picture is still the viewer\'s', (t) async {
    File('$dir/p.png').writeAsBytesSync([0x89, 0x50, 0x4e, 0x47]);
    await open(t, 'p.png');
    expect(readers, isEmpty);
    expect(find.byType(ViewerPage), findsOneWidget);
  });
}
