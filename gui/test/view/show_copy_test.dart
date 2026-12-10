// Who shows a copy on a phone or tablet (built-in browser spec §7.1, segment 1): Markdown and text the reader, pictures still
// the Flutter viewer, and the viewer also when the reader cannot be shown.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/reader.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/viewer_page.dart';

void main() {
  final binding = TestWidgetsFlutterBinding.ensureInitialized();
  late Directory tmp;
  late String dir;
  late List<String> calls;
  final saved = mobileChannel;
  PlatformException? refuse;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('show');
    dir = tmp.resolveSymbolicLinksSync();
    calls = [];
    refuse = null;
    const channel = MethodChannel('rapp/ios');
    final m = binding.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async {
      calls.add(c.method);
      if (c.method == 'openReader' && refuse != null) throw refuse!;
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
    expect(calls, ['openReader', 'openReader', 'openReader', 'openReader']);
    expect(find.byType(ViewerPage), findsNothing);
  });

  testWidgets('when the reader cannot be shown, the viewer shows it', (t) async {
    refuse = PlatformException(code: 'openReader');
    await open(t, 'a.md');
    expect(find.byType(ViewerPage), findsOneWidget);
  });

  testWidgets('a picture is still the viewer\'s', (t) async {
    File('$dir/p.png').writeAsBytesSync([0x89, 0x50, 0x4e, 0x47]);
    await open(t, 'p.png');
    expect(calls, isEmpty);
    expect(find.byType(ViewerPage), findsOneWidget);
  });
}
