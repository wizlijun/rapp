// The files a session handed over, listed from its card (session-resources spec §14).
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/files_sheet.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

class _Gets implements FileGet {
  final _done = Completer<GotFile>();
  @override
  Future<GotFile> get done => _done.future;
  @override
  void stop() {}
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

  @override
  FileGet get(String device, String addr, {int? askOver}) {
    got.add(addr);
    return _Gets();
  }

  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) =>
      throw UnimplementedError();
}

TermFile _f(String name, String how, int at, {int? size = 2048}) =>
    TermFile(addr: 'rapp://m1/term:pty:a/w/$name', path: '/w/$name', size: size, how: how, at: at);

void main() {
  late Directory tmp;
  late MainState s;
  late _Files api;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('files_sheet_test');
    api = _Files();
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
          onPressed: () => showFilesSheet(context, state: s, device: 'm1', term: 'term:pty:a'),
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

  testWidgets('a tap on a row gets that file', (tester) async {
    api.listing = () async => FileList([_f('a.md', 'said', base)]);
    await show(tester);
    await tester.tap(find.text('a.md'));
    await tester.pump(const Duration(seconds: 1));
    expect(api.got, [_f('a.md', 'said', base).addr]);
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
