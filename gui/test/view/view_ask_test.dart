// `rapp view` in rApp's window (rapp-view spec §6): what the service hands over is shown the way a file of this computer is,
// the window comes forward only for what it shows itself, and what is not to be shown is refused.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/l10n/phone/phone_now.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/reader.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/view_ask.dart';
import 'package:rapp/view/viewer_page.dart';
import 'package:rapp/view/web_page.dart';

void main() {
  final binding = TestWidgetsFlutterBinding.ensureInitialized();
  late Directory tmp;
  late String dir;

  /// The paths the reader views were made for, the addresses the system's browser got, and how often the window came
  /// forward.
  late List<Object?> readers;
  late List<String> browsed;
  late int fronts;
  final saved = (readerHere, readerView, browserHere, caps, systemBrowser, mobileChannel);
  final nav = GlobalKey<NavigatorState>();

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('viewask');
    dir = tmp.resolveSymbolicLinksSync();
    readers = [];
    browsed = [];
    fronts = 0;
    caps = PlatformCaps.forOs('macos');
    browserHere = false;
    readerHere = true;
    readerView = (params, created) {
      readers.add(params['path']);
      return const SizedBox.expand();
    };
    systemBrowser = (url) async => browsed.add(url);
    const channel = MethodChannel('rapp/ios');
    binding.defaultBinaryMessenger.setMockMethodCallHandler(channel, (c) async => true);
    addTearDown(() => binding.defaultBinaryMessenger.setMockMethodCallHandler(channel, null));
    mobileChannel = IosChannel();
  });
  tearDown(() {
    readerHere = saved.$1;
    readerView = saved.$2;
    browserHere = saved.$3;
    caps = saved.$4;
    systemBrowser = saved.$5;
    mobileChannel = saved.$6;
    tmp.deleteSync(recursive: true);
  });

  String put(String name, [List<int>? bytes]) {
    final f = File('$dir/$name');
    bytes == null ? f.writeAsStringSync('# 标题\n\n正文') : f.writeAsBytesSync(bytes);
    return '$dir/$name';
  }

  /// rApp's window, its navigator [nav]'s.
  Future<void> window(WidgetTester t) => t.pumpWidget(MaterialApp(
        navigatorKey: nav,
        theme: themeDataFor(RappTheme.matrix),
        home: const Scaffold(body: Text('全景')),
      ));

  /// The service hands [ask] over: the answer, once what opens is up.
  Future<Map<String, Object?>> hand(WidgetTester t, Map<String, dynamic> ask,
      {bool locked = false, Future<String?> Function(ViewFile f)? outside}) async {
    final r = await t.runAsync(() => showAsked(nav.currentContext!, {'event': 'view', 'id': 1, ...ask},
        front: () async => fronts++, locked: locked, outside: outside));
    for (var i = 0; i < 10; i++) {
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
      await t.pump(const Duration(milliseconds: 50));
    }
    return r!;
  }

  testWidgets('Markdown opens in the reader, over what was there, and the window comes forward', (t) async {
    await window(t);
    final path = put('a.md');
    final r = await hand(t, {'kind': 'file', 'path': path});
    expect(r, {'ok': true, 'shown': 'reader'});
    expect(readers, [path]);
    expect(find.byType(ReaderPage), findsOneWidget);
    expect(fronts, 1);
  });

  testWidgets('without the reader (Linux, Windows without WebView2) the viewer shows it', (t) async {
    readerHere = false;
    await window(t);
    final r = await hand(t, {'kind': 'file', 'path': put('notes.txt')});
    expect(r, {'ok': true, 'shown': 'viewer'});
    expect(find.byType(ViewerPage), findsOneWidget);
    expect(readers, isEmpty);
  });

  testWidgets('a picture is the viewer\'s', (t) async {
    await window(t);
    final r = await hand(t, {'kind': 'file', 'path': put('p.png', [0x89, 0x50, 0x4e, 0x47])});
    expect(r, {'ok': true, 'shown': 'viewer'});
    expect(find.byType(ViewerPage), findsOneWidget);
    expect(fronts, 1);
  });

  testWidgets('while the app lock is up it opens behind it, and says so', (t) async {
    await window(t);
    final r = await hand(t, {'kind': 'file', 'path': put('a.md')}, locked: true);
    expect(r, {'ok': true, 'shown': 'reader', 'locked': true});
  });

  testWidgets('what the app has no page for goes to the system\'s app, and the window stays where it is', (t) async {
    await window(t);
    final out = <String>[];
    final path = put('a.pdf', [0x25, 0x50, 0x44, 0x46]);
    final r = await hand(t, {'kind': 'file', 'path': path}, outside: (f) async {
      out.add(f.path);
      return null;
    });
    expect(r, {'ok': true, 'shown': 'system'});
    expect(out, [path]);
    expect(fronts, 0);
    expect(find.byType(ReaderPage), findsNothing);
    // No app has it: its folder is shown instead.
    final r2 = await hand(t, {'kind': 'file', 'path': path}, outside: (f) async => phoneWordsNow.viewRevealed);
    expect(r2, {'ok': true, 'shown': 'folder'});
    final r3 = await hand(t, {'kind': 'file', 'path': path}, outside: (f) async => phoneWordsNow.viewNotOpened);
    expect(r3, {'ok': false, 'code': 'failed'});
  });

  testWidgets('a web address goes to the system\'s browser on a computer', (t) async {
    await window(t);
    final r = await hand(t, {'kind': 'url', 'url': 'https://example.com/a?b=1'});
    expect(r, {'ok': true, 'shown': 'system'});
    expect(browsed, ['https://example.com/a?b=1']);
    expect(fronts, 0);
  });

  testWidgets('what is not to be shown is refused, and nothing opens', (t) async {
    await window(t);
    final runs = put('x.command');
    for (final (ask, code) in [
      ({'kind': 'url', 'url': 'javascript:alert(1)'}, 'unsupported'),
      ({'kind': 'url', 'url': 'rapp-copy:abc'}, 'unsupported'),
      ({'kind': 'url', 'url': 42}, 'unsupported'),
      ({'kind': 'file', 'path': '$dir/none.md'}, 'not_found'),
      ({'kind': 'file'}, 'not_found'),
      ({'kind': 'file', 'path': runs}, 'unsupported'),
      ({'kind': 'other'}, 'unsupported'),
    ]) {
      expect(await hand(t, ask), {'ok': false, 'code': code}, reason: '$ask');
    }
    expect(browsed, isEmpty);
    expect(readers, isEmpty);
    expect(fronts, 0);
    expect(find.byType(ViewerPage), findsNothing);
  });

  test('where each kind of file is shown', () {
    final md = put('a.md'), txt = put('b.log'), png = put('c.png', [0x89, 0x50]), zip = put('d.zip', [0x50, 0x4b, 0, 0]);
    expect(shownFor(md), 'reader');
    expect(shownFor(txt), 'reader');
    expect(shownFor(png), 'viewer');
    expect(shownFor(zip), 'system');
    expect(shownFor(put('e.html')), 'system');
    expect(shownFor(put('f.sh')), isNull);
    readerHere = false;
    expect(shownFor(md), 'viewer');
  });
}
