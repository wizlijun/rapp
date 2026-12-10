// The files a session handed over, listed from its card (session-resources spec §14).
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/files_sheet.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/term/folder_page.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/viewer_page.dart';

import '../fakes.dart';

class _Gets implements FileGet {
  final _done = Completer<GotFile>();
  @override
  Future<GotFile> get done => _done.future;
  void got(String path) => _done.complete(GotFile(path));
  void big() => _done.completeError(const FileTooBig(6 * 1024 * 1024));
  void fail(String why) => _done.completeError(FileError(why));
  var stopped = false;
  @override
  void stop() => stopped = true;
}

class _Files implements FilesApi {
  Future<FileList?> Function() listing = () async => const FileList([]);
  var lists = 0;
  final got = <String>[];

  @override
  Future<FileList?> list(String device, String term) {
    lists++;
    return listing();
  }

  final gets = <_Gets>[];
  @override
  FileGet get(String device, String addr, {int? askOver, bool refs = false, void Function(int got, int size)? onProgress}) {
    got.add(addr);
    gets.add(_Gets());
    return gets.last;
  }

  /// Made in the test, not in setUp: its answers come in the test's own time.
  late var there = Completer<({String app, String name})>();
@override
  FilePreviewGet preview(String device, String addr,
          {void Function(int pct, int ahead)? onMaking, void Function(int got, int size)? onProgress}) =>
      throw UnimplementedError();

  @override
  Future<({String app, String name})> openThere(String device, String addr) => there.future;

  Future<DirListing> Function(String addr) dirListing = (_) async => throw const FileError('unknown op');
  final listed = <String>[];

  @override
  Future<DirListing> listDir(String device, String addr) {
    listed.add(addr);
    return dirListing(addr);
  }

  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) =>
      throw UnimplementedError();
}

TermFile _f(String name, String how, int at, {int? size = 2048, bool dir = false}) =>
    TermFile(addr: 'rapp://m1/term:pty:a/w/$name', path: '/w/$name', size: size, how: how, at: at, dir: dir);

void main() {
  late Directory tmp;
  late MainState s;
  late _Files api;
  late List<String> entered;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('files_sheet_test');
    api = _Files();
    entered = [];
  });
  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> show(WidgetTester tester) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    s = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort(), files: api);
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Builder(
        builder: (context) => TextButton(
          onPressed: () => showFilesSheet(context, state: s, device: 'm1', term: 'term:pty:a', enter: entered.add),
          child: const Text('go'),
        ),
      ),
    ));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
  }

  final base = DateTime(2026, 12, 8, 9, 5).millisecondsSinceEpoch;

  testWidgets('lists only what programs handed over, newest first, each with name, size and time', (tester) async {
    api.listing = () async => FileList([
          _f('old.md', 'said', base - 60000),
          _f('shot.png', 'screen', base),
          _f('new.md', 'said', base),
          _f('up.zip', 'put', base),
          _f('plain.txt', '', base),
        ]);
    await show(tester);
    expect(find.text('shot.png'), findsNothing);
    expect(find.text('up.zip'), findsNothing);
    expect(find.text('plain.txt'), findsNothing);
    expect(tester.getTopLeft(find.text('new.md')).dy, lessThan(tester.getTopLeft(find.text('old.md')).dy));
    expect(find.textContaining('2.0 KB'), findsNWidgets(2));
    expect(find.text('2.0 KB  ${phoneWhen(base ~/ 1000, DateTime.now())}'), findsOneWidget);
    expect(tester.getSize(find.byKey(Key('file-${_f('new.md', 'said', 0).addr}'))).height, greaterThanOrEqualTo(phoneTap));
  });

  testWidgets('a_folder_in_the_list_opens_the_folder_page', (tester) async {
    final out = _f('out', 'said', base, size: null, dir: true);
    api.listing = () async => FileList([out, _f('a.md', 'said', base - 1000)]);
    api.dirListing = (_) async => DirListing('/w/out', const []);
    await show(tester);
    expect(find.text('out'), findsOneWidget);
    expect(find.text('a.md'), findsOneWidget);
    expect(find.text('文件夹  ${phoneWhen(base ~/ 1000, DateTime.now())}'), findsOneWidget);
    expect(tester.getTopLeft(find.text('out')).dy, lessThan(tester.getTopLeft(find.text('a.md')).dy));
    await tester.tap(find.text('out'));
    await tester.pumpAndSettle();
    expect(find.byType(FolderPage), findsOneWidget);
    expect(api.listed, [out.addr]);
    expect(api.got, isEmpty);
  });

  testWidgets('在远端打开 from a folder page opened from the sheet leaves neither the page nor the sheet', (tester) async {
    api.listing = () async => FileList([_f('out', 'said', base, size: null, dir: true)], opens: true);
    api.dirListing = (_) async => DirListing('/w/out', [
          const DirEntry(name: 'm.mov', path: '/w/out/m.mov', addr: 'rapp://m1/term:pty:a/w/out/m.mov', size: 9),
        ]);
    await show(tester);
    await tester.tap(find.text('out'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('m.mov'));
    await tester.pump();
    api.gets.single.big();
    await tester.pumpAndSettle();
    await tester.tap(find.text('在远端打开'));
    await tester.pumpAndSettle();
    api.there.complete((app: 'com.x', name: 'X'));
    await tester.pumpAndSettle();
    expect(find.byType(FolderPage), findsNothing);
    expect(find.text('out'), findsNothing);
    expect(find.text('go'), findsOneWidget);
    expect(entered, ['m1/com.x']);
  });

  testWidgets('a tap on a row gets that file', (tester) async {
    api.listing = () async => FileList([_f('a.md', 'said', base)]);
    await show(tester);
    await tester.tap(find.text('a.md'));
    await tester.pump(const Duration(seconds: 1));
    expect(api.got, [_f('a.md', 'said', base).addr]);
  });

  testWidgets('the file is shown over the sheet, which is there again afterwards', (tester) async {
    final saved = caps;
    caps = PlatformCaps.forOs('ios');
    addTearDown(() => caps = saved);
    api.listing = () async => FileList([_f('a.md', 'said', base)]);
    await show(tester);
    await tester.tap(find.text('a.md'));
    await tester.pump();
    api.gets.single.got('${tmp.path}/a.md');
    await tester.pumpAndSettle();
    expect(find.byType(ViewerPage).hitTestable(), findsOneWidget);
    expect(tester.getSize(find.byType(ViewerPage)), const Size(390, 844));
    await tester.tap(find.byKey(const Key('doc-back')));
    await tester.pumpAndSettle();
    expect(find.byType(ViewerPage), findsNothing);
    expect(find.text('a.md').hitTestable(), findsOneWidget);
  });

  /// 「在远端打开」 was picked for a big file of the list.
  Future<void> openThere(WidgetTester tester) async {
    api.listing = () async => FileList([_f('a.mov', 'said', base)], opens: true);
    await show(tester);
    await tester.tap(find.text('a.mov'));
    await tester.pump();
    api.gets.single.big();
    await tester.pumpAndSettle();
    await tester.tap(find.text('在远端打开'));
    await tester.pumpAndSettle();
  }

  testWidgets('a big one opened on its device: the sheet says so, then goes, and the session is entered', (tester) async {
    await openThere(tester);
    expect((api.lists, api.got.length), (1, 1));
    expect(find.text('正在那台设备上打开…（点这里不等了）'), findsOneWidget);
    api.there.complete((app: 'com.x', name: 'X'));
    await tester.pumpAndSettle();
    expect(find.text('a.mov'), findsNothing);
    expect(entered, ['m1/com.x']);
    expect(s.currentKey, 'm1/com.x');
  });

  testWidgets('a tap on the line stops waiting; what went wrong stands there too', (tester) async {
    await openThere(tester);
    final note = find.byKey(const Key('files-note'));
    expect(tester.getSize(note).height, greaterThanOrEqualTo(phoneTap));
    await tester.tap(note);
    await tester.pumpAndSettle();
    expect(find.text('正在那台设备上打开…（点这里不等了）'), findsNothing);
    api.there.complete((app: 'com.x', name: 'X'));
    await tester.pumpAndSettle();
    expect(entered, isEmpty);
    expect(find.text('a.mov'), findsOneWidget);
    api.there = Completer();
    await tester.tap(find.text('a.mov'));
    await tester.pump();
    api.gets.last.big();
    await tester.pumpAndSettle();
    await tester.tap(find.text('在远端打开'));
    api.there.completeError(const FileError('no app'));
    await tester.pumpAndSettle();
    expect(find.text('那台设备上没有能打开它的应用'), findsOneWidget);
    await tester.pump(const Duration(seconds: 6));
  });

  testWidgets('closed while it waits for the device: nothing is opened or entered afterwards', (tester) async {
    await openThere(tester);
    await tester.tapAt(const Offset(195, 20));
    await tester.pump();
    // At once, not when the sheet has slid away.
    api.there.complete((app: 'com.x', name: 'X'));
    await tester.pumpAndSettle();
    expect(find.text('a.mov'), findsNothing);
    expect(entered, isEmpty);
    expect(s.currentKey, isNull);
    expect(s.fileOpenerFor('m1', 'term:pty:a')!.fetching, isFalse);
  });

  testWidgets('closed while a file is on its way: the get is stopped', (tester) async {
    api.listing = () async => FileList([_f('a.md', 'said', base)]);
    await show(tester);
    await tester.tap(find.text('a.md'));
    await tester.pump(const Duration(seconds: 1));
    await tester.tapAt(const Offset(195, 20));
    await tester.pumpAndSettle();
    expect(api.gets.single.stopped, isTrue);
  });

  testWidgets('the opener of a session that is gone is dropped, when nothing runs in it', (tester) async {
    final t = FakeTransport();
    s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort(), files: api);
    t.emit({'event': 'hosts', 'hosts': [{'id': 'm1', 'name': 'mini'}]});
    Map<String, Object?> row(String id) => {'id': 'term:pty:$id', 'name': id, 'command': 'zsh', 'activity': 1};
    Future<void> terms(List<String> ids) async {
      t.emit({'event': 'terms', 'id': 'm1', 'path': 'lan', 'terms': [for (final i in ids) row(i)], 'hosts': []});
      await tester.runAsync(() => Future<void>.delayed(Duration.zero));
    }
    await terms(['a', 'b']);
    final a = s.fileOpenerFor('m1', 'term:pty:a');
    expect(s.fileOpenerFor('m1', 'term:pty:b'), isNotNull);
    expect(identical(s.fileOpenerFor('m1', 'term:pty:a'), a), isTrue);
    await terms(['b']);
    expect(s.fileOpenerFor('m1', 'term:pty:b'), isNotNull);
    expect(identical(s.fileOpenerFor('m1', 'term:pty:a'), a), isFalse);
  });

  testWidgets('a get that fails says why, in the sheet', (tester) async {
    api.listing = () async => FileList([_f('a.md', 'said', base)]);
    await show(tester);
    await tester.tap(find.text('a.md'));
    await tester.pump();
    api.gets.single.fail('gone');
    await tester.pump();
    expect(find.text('文件已经不在了'), findsOneWidget);
    await tester.pump(const Duration(seconds: 6));
    expect(find.text('文件已经不在了'), findsNothing);
  });

  testWidgets('a slow get says it is on its way, and a tap on that cancels it', (tester) async {
    api.listing = () async => FileList([_f('a.md', 'said', base)]);
    await show(tester);
    await tester.tap(find.text('a.md'));
    await tester.pump(const Duration(seconds: 1));
    expect(find.textContaining('正在取'), findsOneWidget);
    await tester.tap(find.byKey(const Key('files-note')));
    await tester.pump();
    expect(api.gets.single.stopped, isTrue);
    expect(find.textContaining('正在取'), findsNothing);
  });

  testWidgets('files under the data root are not listed', (tester) async {
    api.listing = () async => FileList([
          _f('mine.md', 'said', base),
          const TermFile(addr: 'rapp://m1/t/own', path: '/data/own.md', how: 'said', at: 1, own: true),
        ]);
    await show(tester);
    expect(find.text('mine.md'), findsOneWidget);
    expect(find.text('own.md'), findsNothing);
  });

  testWidgets('an old device (no list) counts as failed; an empty list says so', (tester) async {
    api.listing = () async => null;
    await show(tester);
    expect(find.text('没有取到清单'), findsOneWidget);
    api.listing = () async => const FileList([]);
    await tester.tap(find.text('再试一次'));
    await tester.pumpAndSettle();
    expect(find.text('清单里没有文件了'), findsOneWidget);
  });

  testWidgets('a list that fails says so, and 再试一次 asks again', (tester) async {
    api.listing = () async => throw const FileError('offline');
    await show(tester);
    expect(find.text('没有取到清单'), findsOneWidget);
    api.listing = () async => FileList([_f('a.md', 'said', base)]);
    await tester.tap(find.text('再试一次'));
    await tester.pumpAndSettle();
    expect(api.lists, 2);
    expect(find.text('没有取到清单'), findsNothing);
    expect(find.text('a.md'), findsOneWidget);
  });
}
