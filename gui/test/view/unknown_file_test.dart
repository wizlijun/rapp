// What happens to a file whose name says nothing to rApp (SF-261212-08): plain text is read in the app, pictures and
// sound go on as before, anything else is offered to be saved. Never nothing.
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/system_open.dart';
import 'package:rapp/term/link_api.dart';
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

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('unknown');
    dir = tmp.resolveSymbolicLinksSync();
    calls = [];
    readerHere = true;
    readerView = (params, created) => const SizedBox.expand();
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

  String put(String name, List<int> bytes) {
    File('$dir/$name').writeAsBytesSync(bytes);
    return '$dir/$name';
  }

  final chinese = utf8.encode('中文内容\nsecond line\n');
  const gbk = [0xd6, 0xd0, 0xce, 0xc4, 0x0a];
  const binary = [0x50, 0x4b, 0x03, 0x04, 0x00, 0x00, 0x14, 0x00];

  group('what a file is shown as', () {
    test('plain text, whatever its name', () {
      for (final name in ['README', 'notes.xyz', 'build.gradle', 'a.TXT']) {
        expect(shownKindOf(put(name, chinese)), ViewKind.text, reason: name);
      }
      expect(shownKindOf(put('a.md', chinese)), ViewKind.markdown);
    });

    test('a character cut at the end of what is looked at is still text; a file that ends in half of one is not', () {
      expect(shownKindOf(put('long.xyz', utf8.encode('${'a' * 8190}中文'))), ViewKind.text);
      expect(shownKindOf(put('half.xyz', utf8.encode('中').sublist(0, 2))), ViewKind.save);
    });

    test('an empty file is text', () {
      expect(shownKindOf(put('empty.xyz', [])), ViewKind.text);
      expect(shownKindOf(put('EMPTY', [])), ViewKind.text);
    });

    test('a NUL, or what is no UTF-8, is to be saved', () {
      for (final (name, bytes) in [('a.xyz', binary), ('tool', binary), ('a.zip', binary), ('g.xyz', gbk), ('GBK', gbk)]) {
        expect(shownKindOf(put(name, bytes)), ViewKind.save, reason: name);
      }
    });

    test('unknown text too big for the app is to be saved', () {
      expect(shownKindOf(put('big.xyz', List.filled(2 * 1024 * 1024 + 1, 0x61))), ViewKind.save);
      expect(shownKindOf(put('big.log', List.filled(2 * 1024 * 1024 + 1, 0x61))), ViewKind.system);
    });

    test('what worked before goes on: pictures, sound, documents of the system, known text that is not UTF-8', () {
      expect(shownKindOf(put('p.png', binary)), ViewKind.image);
      for (final name in ['s.mp3', 's.m4a', 's.wav', 's.FLAC', 'v.mp4', 'd.pdf', 'd.docx', 'd.rtf', 'p.heic']) {
        expect(shownKindOf(put(name, binary)), ViewKind.system, reason: name);
      }
      // Plain ASCII inside, and still the system's.
      expect(shownKindOf(put('ascii.pdf', utf8.encode('%PDF-1.4'))), ViewKind.system);
      expect(shownKindOf(put('gbk.txt', gbk)), ViewKind.text);
      expect(shownKindOf(put('utf16.txt', binary)), ViewKind.system);
    });
  });

  group('on a phone or tablet', () {
    Future<List<String>> show(String path) async {
      final viewed = <String>[];
      await showCopy(ViewFile(path: path, source: path, device: '1'), view: (f) async => viewed.add(f.path));
      return viewed;
    }

    test('text and what is to be saved get a page of the app; sound goes to the system', () async {
      for (final p in [put('notes.xyz', chinese), put('a.xyz', binary), put('g', gbk)]) {
        expect(await show(p), [p], reason: p);
      }
      expect(calls, isEmpty);
      expect(await show(put('s.mp3', binary)), isEmpty);
      expect(calls, ['openFile']);
    });

    Future<void> open(WidgetTester t, String path, {ShareLinkTarget? link}) async {
      await t.pumpWidget(const SizedBox());
      await t.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Builder(
          builder: (c) => TextButton(
            onPressed: () => openView(c, ViewFile(path: path, source: path, device: '1', link: link)),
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

    testWidgets('text of an unknown name is read in the reader', (t) async {
      await open(t, put('notes.xyz', chinese));
      expect(find.byType(ReaderPage), findsOneWidget);
    });

    testWidgets('what cannot be shown says so and can be saved', (t) async {
      await open(t, put('a.xyz', binary));
      expect(find.byType(ReaderPage), findsNothing);
      expect(find.byType(ViewerPage), findsOneWidget);
      expect(find.text('这个格式打不开'), findsOneWidget);
      await t.tap(find.text('另存为文件'));
      await t.pump();
      expect(calls, ['share']);
    });

    testWidgets('另存为文件 goes straight to the file, also when the file could be shared as a link', (t) async {
      final doc = ShareLinkDoc(localDir: () => dir)..set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.d30);
      await open(t, put('a.xyz', binary), link: ShareLinkTarget(api: _NoLinks(), doc: doc, device: '1', path: '/w/a.xyz'));
      await t.tap(find.text('另存为文件'));
      await t.pump();
      expect(find.text('分享外链'), findsNothing);
      expect(calls, ['share']);
    });

    testWidgets('a file that cannot be read says that it was not opened', (t) async {
      final p = put('locked.xyz', chinese);
      Process.runSync('chmod', ['000', p]);
      addTearDown(() => Process.runSync('chmod', ['644', p]));
      await open(t, p);
      expect(find.text('没有打开'), findsOneWidget);
    }, skip: Platform.isWindows);

    testWidgets('a file that is gone says so', (t) async {
      await open(t, '$dir/gone.xyz');
      expect(find.text('文件已经不在了'), findsOneWidget);
    });
  });

  group('on a computer', () {
    late List<String> opened, edited, shown;
    var app = false;

    setUp(() {
      opened = [];
      edited = [];
      shown = [];
      app = false;
      final saved = textEditor;
      textEditor = (p) async {
        edited.add(p);
        return true;
      };
      addTearDown(() => textEditor = saved);
    });

    Future<String?> outside(String path, {String os = 'macos'}) => openOutside(path, os: os, openLocal: (p) async {
          opened.add(p);
          return app;
        }, reveal: (p) async {
          shown.add(p);
          return true;
        });

    Future<String?> open(String path, {String os = 'macos'}) =>
        openCopy(ViewFile(path: path, source: path, device: '1'), view: (_) async {}, os: os, openLocal: (p) async {
          opened.add(p);
          return app;
        }, reveal: (p) async {
          shown.add(p);
          return true;
        }, executable: (_) async => false);

    const told = '这个格式打不开，已在文件夹里显示，可以另存到别处';

    test('plain text, whatever its name, is read on the app\'s page (desk-reader)', () async {
      app = true;
      for (final p in [put('notes.xyz', chinese), put('NOTES', chinese), put('e.xyz', [])]) {
        expect(await open(p), isNull, reason: p);
      }
      expect([opened, edited, shown], [isEmpty, isEmpty, isEmpty]);
    });

    test('what the system has an app for is opened by it, as before', () async {
      app = true;
      final p = put('a.xyz', binary);
      expect(await open(p), isNull);
      expect([opened, edited, shown], [[p], isEmpty, isEmpty]);
    });

    test('plain text with no app goes to the text editor from 「用外部程序打开」', () async {
      for (final p in [put('notes.xyz', chinese), put('NOTES', chinese), put('e.xyz', [])]) {
        expect(await outside(p), isNull, reason: p);
      }
      expect(edited.length, 3);
      expect(shown, isEmpty);
    });

    test('anything else with no app is shown in its folder, to be saved', () async {
      for (final p in [put('a.xyz', binary), put('g.xyz', gbk), put('s.mp3', binary)]) {
        expect(await open(p), told, reason: p);
      }
      expect(await outside('$dir/gone.xyz'), told);
      expect(edited, isEmpty);
      expect(shown.length, 4);
    });

    test('the text editor is the Mac\'s own, whatever the name', () async {
      final ran = <String>[];
      expect(
          await openInTextEditor('/w/a.xyz', runProcess: (exe, args) async {
            ran.addAll([exe, ...args]);
            return ProcessResult(0, 0, '', '');
          }),
          isTrue);
      expect(ran, ['open', '-t', '/w/a.xyz']);
    });

    test('Windows opens plain text with no app in Notepad', () async {
      final p = put('notes.xyz', chinese);
      expect(await outside(p, os: 'windows'), isNull);
      expect([edited, shown], [[p], isEmpty]);
      final started = <String>[];
      expect(
          await openInTextEditor(r'C:\w\a.xyz', os: 'windows', startProcess: (exe, args, {mode = ProcessStartMode.normal}) async {
            started.addAll([exe, ...args]);
            return _FakeProcess();
          }),
          isTrue);
      expect(started, ['notepad.exe', r'C:\w\a.xyz']);
    });

    test('Linux has no text editor to name: the folder', () async {
      final p = put('notes.xyz', chinese);
      expect(await outside(p, os: 'linux'), told);
      expect([edited, shown], [isEmpty, [p]]);
    });
  });
}

class _NoLinks implements LinkApi {
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _FakeProcess implements Process {
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}
