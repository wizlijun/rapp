// The folder page: what is in a folder written on a terminal screen, one level (session-resources spec §19).
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/view/viewer_page.dart' show ViewerPage;
import 'package:rapp/phone/widgets.dart' show phoneWhen;
import 'package:rapp/term/files_api.dart';
import 'package:rapp/term/folder_page.dart';
import 'package:rapp/term/open_file.dart';
import 'package:rapp/ui/tokens.dart';

class _Get implements FileGet {
  final _done = Completer<GotFile>();
  @override
  Future<GotFile> get done => _done.future;
  void got(String path) => _done.complete(GotFile(path));
  void big(int size) => _done.completeError(FileTooBig(size));
  var stopped = false;
  @override
  void stop() {
    stopped = true;
    if (!_done.isCompleted) _done.completeError(const FileError('broken off'));
  }
}

class _Files implements FilesApi {
  /// The folders asked for, and how each is answered.
  final dirs = <String>[];
  Future<DirListing> Function(String addr) listing = (_) async => const DirListing('/', []);

  final got = <String>[];
  final gets = <_Get>[];
  final theres = <Completer<({String app, String name})>>[];

  @override
  Future<DirListing> listDir(String device, String addr) {
    dirs.add(addr);
    return listing(addr);
  }

  @override
  Future<FileList?> list(String device, String term) async => const FileList([], opens: true);

  @override
  FileGet get(String device, String addr, {int? askOver, bool refs = false, void Function(int got, int size)? onProgress}) {
    got.add(addr);
    gets.add(_Get());
    return gets.last;
  }

  @override
  FilePreviewGet preview(String device, String addr,
          {void Function(int pct, int ahead)? onMaking, void Function(int got, int size)? onProgress}) =>
      throw UnimplementedError();

  @override
  Future<({String app, String name})> openThere(String device, String addr) {
    theres.add(Completer());
    return theres.last.future;
  }

  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) =>
      throw UnimplementedError();
}

const _root = 'rapp://m1/term:pty:a';
const report = TermFile(addr: '$_root/w/out/report/', path: '/w/out/report/', dir: true, seen: ['out/report/']);
final base = DateTime(2026, 12, 8, 9, 5).millisecondsSinceEpoch;
DirEntry entry(String name, {bool dir = false, bool enter = false, int? size}) => DirEntry(
    name: name, path: '/w/out/report/$name', addr: '$_root/w/out/report/$name', dir: dir, enter: enter, size: size, mtime: base);
final rows = [entry('sub', dir: true, enter: true), entry('old', dir: true), entry('a.png', size: 2048)];

void main() {
  late _Files api;
  late FileOpener opener;
  late List<String> meant, opened, entered;

  setUp(() {
    api = _Files();
    meant = [];
    opened = [];
    entered = [];
    opener = FileOpener(
      api: api,
      device: 'm1',
      deviceName: 'mini',
      meant: (w) async {
        meant.add(w);
        return null;
      },
      list: () async => const FileList([], opens: true),
      askOver: () => 5 * 1024 * 1024,
      opens: () => true,
      openApp: (app, name) => null,
      tell: (_) {},
      os: 'macos',
      openLocal: (p) async {
        opened.add(p);
        return true;
      },
      reveal: (_) async => true,
      executable: (_) async => false,
    );
    api.listing = (addr) async => switch (addr) {
          '$_root/w/out/report/' => DirListing('/w/out/report', rows),
          _ => DirListing(addr, [entry('deep.md', size: 10)]),
        };
  });
  tearDown(() => opener.dispose());

  /// Opens [report]'s page from a page with 「go」 on it, the way a terminal does; on a phone when [phone].
  Future<void> show(WidgetTester tester, {bool phone = false, Size size = const Size(800, 600), double scale = 1}) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      builder: (context, c) => MediaQuery(data: MediaQuery.of(context).copyWith(textScaler: TextScaler.linear(scale)), child: c!),
      home: Scaffold(
        body: Builder(
          builder: (context) => TextButton(
            onPressed: () => openFolder(context, opener, report, phoneEnter: phone ? entered.add : null),
            child: const Text('go'),
          ),
        ),
      ),
    ));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
  }

  testWidgets('the top names the folder and its device; the rows come in the order given, a file with its size', (tester) async {
    api.listing = (_) async => DirListing('/w/out/report', rows, more: 3);
    await show(tester);
    expect(api.dirs, [report.addr]);
    expect(find.text('返回'), findsOneWidget);
    expect(find.text('report'), findsOneWidget);
    expect(find.text('mini'), findsOneWidget);
    final ys = [for (final n in ['sub', 'old', 'a.png']) tester.getTopLeft(find.text(n)).dy];
    expect(ys[0], lessThan(ys[1]));
    expect(ys[1], lessThan(ys[2]));
    final when = phoneWhen(base ~/ 1000, DateTime.now());
    expect(find.text('2.0 KB  $when'), findsOneWidget);
    expect(find.text(when), findsNWidgets(2), reason: 'a folder has its time only');
    expect(find.text('还有 3 项没列出'), findsOneWidget);
  });

  testWidgets('nothing more: no line about it; a negative count says nothing either', (tester) async {
    api.listing = (_) async => DirListing('/w/out/report', rows, more: -2);
    await show(tester);
    expect(find.textContaining('项没列出'), findsNothing);
  });

  testWidgets('an empty folder says so', (tester) async {
    api.listing = (_) async => const DirListing('/w/out/report', []);
    await show(tester);
    expect(find.text('这个文件夹是空的'), findsOneWidget);
  });

  testWidgets('a device too old to list says so, and 再试一次 asks again', (tester) async {
    api.listing = (_) async => throw const FileError('unknown op');
    await show(tester);
    expect(find.text('对方版本太旧'), findsOneWidget);
    api.listing = (_) async => DirListing('/w/out/report', rows);
    await tester.tap(find.text('再试一次'));
    await tester.pumpAndSettle();
    expect(api.dirs, [report.addr, report.addr]);
    expect(find.text('对方版本太旧'), findsNothing);
    expect(find.text('a.png'), findsOneWidget);
  });

  testWidgets('a folder that was never on the screen says so for a while, and nothing is asked', (tester) async {
    await show(tester);
    await tester.tap(find.text('old'));
    await tester.pump();
    expect(find.text('这个文件夹没在屏幕上出现过'), findsOneWidget);
    expect(api.dirs, [report.addr]);
    await tester.pump(const Duration(seconds: 6));
    expect(find.text('这个文件夹没在屏幕上出现过'), findsNothing);
  });

  testWidgets('a folder that was on the screen opens on a page of its own; 返回 goes back one level', (tester) async {
    await show(tester);
    await tester.tap(find.text('sub'));
    await tester.pumpAndSettle();
    expect(api.dirs, [report.addr, '$_root/w/out/report/sub']);
    expect(find.text('deep.md'), findsOneWidget);
    expect(find.text('sub').hitTestable(), findsOneWidget, reason: 'the page is named after it');
    await tester.tap(find.text('返回').hitTestable());
    await tester.pumpAndSettle();
    expect(find.text('report'), findsOneWidget);
    expect(find.text('a.png'), findsOneWidget);
    expect(find.text('deep.md'), findsNothing);
  });

  testWidgets('a file is got as one tapped in the terminal, without looking for it on the screen', (tester) async {
    await show(tester);
    await tester.tap(find.text('a.png'));
    await tester.pump(const Duration(seconds: 1));
    expect(api.got, ['$_root/w/out/report/a.png']);
    expect(find.textContaining('正在取 a.png'), findsOneWidget, reason: 'the opener says how far it is, at the bottom');
    api.gets.single.got('/c/a.png');
    await tester.pumpAndSettle();
    expect(find.byType(ViewerPage), findsOneWidget, reason: 'a computer shows a picture on the app\'s own page');
    expect(opened, isEmpty);
    expect(meant, isEmpty);
  });

  testWidgets('在远端打开 on a phone from a page deeper down leaves no folder page, then enters the session', (tester) async {
    await show(tester, phone: true, size: const Size(390, 844));
    await tester.tap(find.text('sub'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('deep.md'));
    await tester.pump();
    api.gets.single.big(6 * 1024 * 1024);
    await tester.pumpAndSettle();
    await tester.tap(find.text('在远端打开'));
    await tester.pumpAndSettle();
    api.theres.single.complete((app: 'com.x', name: 'X'));
    await tester.pumpAndSettle();
    expect(find.byType(FolderPage), findsNothing);
    expect(find.text('go'), findsOneWidget);
    expect(entered, ['m1/com.x']);
  });

  testWidgets('在远端打开 on a computer from a page deeper down leaves no folder page over the app\'s session', (tester) async {
    await show(tester);
    await tester.tap(find.text('sub'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('deep.md'));
    await tester.pump();
    api.gets.single.big(6 * 1024 * 1024);
    await tester.pumpAndSettle();
    await tester.tap(find.text('在远端打开'));
    await tester.pumpAndSettle();
    api.theres.single.complete((app: 'com.x', name: 'X'));
    await tester.pumpAndSettle();
    expect(find.byType(FolderPage), findsNothing);
    expect(find.text('go'), findsOneWidget);
    expect(entered, isEmpty, reason: 'nothing to enter on a computer: the app switched itself');
  });

  testWidgets('twice the text size on a narrow phone: everything fits', (tester) async {
    api.listing = (_) async => DirListing('/w/out/report', [
          ...rows,
          entry('a very long name of a file that goes on and on and on.png', size: 123456789),
        ], more: 1234);
    await show(tester, phone: true, size: const Size(320, 640), scale: 2);
    await tester.tap(find.text('old'));
    await tester.pump();
    expect(tester.takeException(), isNull);
    await tester.pump(const Duration(seconds: 6));
  });

  test('why a folder was not listed, in the app\'s words', () {
    for (final (why, words) in [
      ('unknown op', '对方版本太旧'),
      ('old version', '对方版本太旧'),
      (oldService, '本机的 rApp 服务太旧，重启 rApp 再试'),
      ('not handed over', '终端里已经找不到这个文件夹了，看不了'),
      ('needs a person', '这个文件夹不在清单里了'),
      ('gone', '文件夹已经不在了'),
      ('denied', '这个位置的文件夹不能看'),
      ('cannot read', '这个文件夹读不了'),
      ('offline', '连不上对方'),
      ('no session', '那个终端已经结束'),
      ('bad reply', '没有列出来'),
      (null, '没有列出来'),
    ]) {
      expect(dirWords(why), words, reason: why);
    }
  });
}
