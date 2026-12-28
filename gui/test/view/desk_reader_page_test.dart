// The reader page on a computer (SF-261228-01): macOS and Windows show Markdown in the same page as a phone (an AppKitView,
// or WebView2 over Flutter placed by readerFrame), told over `rapp/reader`; Windows without WebView2 and Linux keep the
// Flutter viewer, Windows saying what it would take. What the page itself draws is gui/pages' (and the Mac harness's).
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' show ViewFocusDirection, ViewFocusEvent, ViewFocusState;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_hole.dart';
import 'package:rapp/canvas/canvas_runtime.dart' show webView2Url;
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/link_api.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/desk_reader.dart';
import 'package:rapp/view/doc_actions.dart';
import 'package:rapp/view/reader.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/viewer_page.dart';
import 'package:rapp/view/web_page.dart';

class _Links implements LinkApi {
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  final binding = TestWidgetsFlutterBinding.ensureInitialized();
  late Directory tmp;
  late String dir;

  /// What went over `rapp/reader`, in order.
  late List<MethodCall> calls;
  final saved = (readerHere, readerDesk, readerView, readerNoWebView2, browserHere, caps, systemBrowser, systemApp);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('deskreader');
    dir = tmp.resolveSymbolicLinksSync();
    calls = [];
    binding.defaultBinaryMessenger.setMockMethodCallHandler(deskReaderMethods, (c) async {
      calls.add(c);
      return c.method == 'readerAvailable' ? true : null;
    });
    caps = PlatformCaps.forOs('macos');
    browserHere = false;
    readerNoWebView2 = false;
  });
  tearDown(() {
    binding.defaultBinaryMessenger.setMockMethodCallHandler(deskReaderMethods, null);
    readerHere = saved.$1;
    readerDesk = saved.$2;
    readerView = saved.$3;
    readerNoWebView2 = saved.$4;
    browserHere = saved.$5;
    caps = saved.$6;
    systemBrowser = saved.$7;
    systemApp = saved.$8;
    tmp.deleteSync(recursive: true);
  });

  String put(String name, [String text = '# 标题\n\n## 第二节\n\n```mermaid\nflowchart LR\n A --> B\n```\n']) {
    File('$dir/$name').writeAsStringSync(text);
    return '$dir/$name';
  }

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
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await t.pump(const Duration(milliseconds: 50));
    }
  }

  /// Lets what the pages still read from the disk come in (a read in the test's fake time waits for real time, and holds
  /// its file open meanwhile: on Windows the folder cannot be deleted then), and takes the pages down, so that nothing of
  /// [tmp] is open when tearDown deletes it.
  Future<void> leave(WidgetTester t) async {
    for (var i = 0; i < 3; i++) {
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await t.pump(const Duration(milliseconds: 50));
    }
    await t.pumpWidget(const SizedBox());
    await t.pumpAndSettle();
    await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
  }

  group('where the reader is', () {
    test('macOS has it in its view tree, Windows over it when WebView2 is there, Linux not', () {
      expect(deskReaderHost(TargetPlatform.macOS), DeskReaderHost.embedded);
      expect(deskReaderHost(TargetPlatform.windows, windows: true), DeskReaderHost.child);
      expect(deskReaderHost(TargetPlatform.windows), DeskReaderHost.none);
      expect(deskReaderHost(TargetPlatform.linux), DeskReaderHost.none);
      expect(deskReaderHost(TargetPlatform.iOS), DeskReaderHost.none, reason: 'a phone\'s is a platform view of its own');
    });

    test('Windows is asked whether WebView2 is there; no answer is no', () async {
      expect(await webView2There(), isTrue);
      expect(calls.single.method, 'readerAvailable');
      binding.defaultBinaryMessenger.setMockMethodCallHandler(deskReaderMethods, (c) async => false);
      expect(await webView2There(), isFalse);
      binding.defaultBinaryMessenger.setMockMethodCallHandler(deskReaderMethods, (c) async => throw PlatformException(code: 'x'));
      expect(await webView2There(), isFalse);
      binding.defaultBinaryMessenger.setMockMethodCallHandler(deskReaderMethods, null);
      expect(await webView2There(), isFalse, reason: 'no native side');
    });
  });

  void viewFocus(WidgetTester t, ViewFocusState state) => t.binding.handleViewFocusChanged(
      ViewFocusEvent(viewId: t.view.viewId, state: state, direction: ViewFocusDirection.undefined));

  group('Flutter\'s view without the keyboard (the page has it): nothing asks for the focus', () {
    testWidgets('KeepKeys leaves the focus parked, and takes it again when the view has the keyboard', (t) async {
      await t.pumpWidget(MaterialApp(home: KeepKeys(child: TextButton(onPressed: () {}, child: const Text('x')))));
      await t.pump();
      final root = FocusManager.instance.rootScope;
      expect(FocusManager.instance.primaryFocus, isNot(root));
      viewFocus(t, ViewFocusState.unfocused);
      await t.pump();
      await t.pump();
      expect(FocusManager.instance.primaryFocus, root, reason: 'a focus asked for now takes the keyboard from the page');
      viewFocus(t, ViewFocusState.focused);
      await t.pump();
      expect(FocusManager.instance.primaryFocus, isNot(root));
    });

    testWidgets('the reader on Windows: a click in the page asks for no focus, and Tab still goes into it', (t) async {
      readerHere = true;
      readerDesk = DeskReaderHost.child;
      readerView = saved.$3;
      await show(t, put('a.md'));
      final made = calls.where((c) => c.method == 'readerCreate').toList();
      expect(made, hasLength(1));
      final id = (made.single.arguments as Map)['id'] as String;
      Future<void> tell(String method, Map<String, Object?> args) => binding.defaultBinaryMessenger
          .handlePlatformMessage('rapp/reader', const StandardMethodCodec().encodeMethodCall(MethodCall(method, args)), (_) {});
      final root = FocusManager.instance.rootScope;

      // A click in the page: WebView2 takes the keyboard, Flutter's view loses it and parks its focus.
      viewFocus(t, ViewFocusState.unfocused);
      await t.pump();
      await tell('readerFocused', {'id': id});
      for (var i = 0; i < 3; i++) {
        await t.pump(const Duration(milliseconds: 50));
      }
      expect(FocusManager.instance.primaryFocus, root, reason: 'KeepKeys and the reader leave it parked');
      expect(calls.where((c) => c.method == 'readerFocus'), isEmpty);

      // Tab past the page's end: the native side gives Flutter's view the keyboard, and Flutter goes on from the reader.
      await tell('readerFocusOut', {'id': id, 'forward': true});
      viewFocus(t, ViewFocusState.focused);
      await t.pump();
      expect(FocusManager.instance.primaryFocus, isNot(root));
      await leave(t);
    });
  });

  group('the web view on a computer', () {
    testWidgets('Windows: made with the phone\'s parameters, placed after each frame, dropped with the page', (t) async {
      var created = 0;
      final params = {'id': 'r1', 'path': '$dir/a.md', 'doc': '{}', 'theme': '{}'};
      await t.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Padding(
          padding: const EdgeInsets.only(top: 40),
          child: DeskReaderView(params: params, created: () => created++, host: DeskReaderHost.child),
        ),
      ));
      await t.pump();
      await t.pump();
      expect(calls.first.method, 'readerCreate');
      expect(calls.first.arguments, params);
      expect(created, 1);
      final frame = calls.lastWhere((c) => c.method == 'readerFrame').arguments as Map;
      expect(frame['id'], 'r1');
      expect(frame['y'], greaterThanOrEqualTo(40));
      expect(frame['shown'], isTrue);
      await t.pumpWidget(const SizedBox());
      expect(calls.last.method, 'readerClose');
      expect(calls.last.arguments, {'id': 'r1'});
    });

    testWidgets('Windows: Tab goes into the page and out of it again; a click in it is the reader\'s focus', (t) async {
      final told = StreamController<PageEvent>.broadcast();
      addTearDown(told.close);
      final before = FocusNode(debugLabel: 'before'), after = FocusNode(debugLabel: 'after');
      addTearDown(before.dispose);
      addTearDown(after.dispose);
      final params = {'id': 'r3', 'path': '$dir/a.md', 'doc': '{}', 'theme': '{}'};
      await t.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Column(children: [
          TextButton(focusNode: before, onPressed: () {}, child: const Text('before')),
          Expanded(child: DeskReaderView(params: params, created: () {}, host: DeskReaderHost.child, events: told.stream)),
          TextButton(focusNode: after, onPressed: () {}, child: const Text('after')),
        ]),
      ));
      await t.pump();
      List<Object?> focusCalls() => [for (final c in calls) if (c.method == 'readerFocus') c.arguments];

      before.requestFocus();
      await t.pump();
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      expect(focusCalls(), [
        {'id': 'r3', 'back': false}
      ], reason: 'Tab from the bar: the page\'s first link');
      expect(before.hasFocus || after.hasFocus, isFalse);

      told.add(const ReaderFocusOut('r3', forward: true));
      await t.pump();
      expect(after.hasPrimaryFocus, isTrue, reason: 'Tab past the page\'s end: on to what follows it');

      await t.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
      await t.pump();
      expect(focusCalls().last, {'id': 'r3', 'back': true}, reason: 'Shift+Tab: the page\'s last link');

      told.add(const ReaderFocusOut('r3', forward: false));
      await t.pump();
      expect(before.hasPrimaryFocus, isTrue, reason: 'Shift+Tab before the page\'s start: back to what is before it');

      final asked = focusCalls().length;
      told.add(const ReaderFocused('r3'));
      await t.pump();
      expect(before.hasPrimaryFocus, isTrue, reason: 'a click in the page: only known, no focus is asked for');
      expect(focusCalls(), hasLength(asked), reason: 'the page has the keyboard already: it is not told again');
      told.add(const ReaderFocusOut('r3', forward: true));
      await t.pump();
      expect(after.hasPrimaryFocus, isTrue, reason: 'and Tab out of it goes on from the reader, not from where the focus was');

      // A click in the page, then one in Flutter (its view has the keyboard again): Tab goes into the page again.
      told.add(const ReaderFocused('r3'));
      await t.pump();
      t.binding.handleViewFocusChanged(
          ViewFocusEvent(viewId: t.view.viewId, state: ViewFocusState.focused, direction: ViewFocusDirection.undefined));
      before.requestFocus();
      await t.pump();
      final told0 = focusCalls().length;
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      expect(focusCalls(), hasLength(told0 + 1), reason: 'Tab into the page after Flutter had the keyboard back');
      told.add(const ReaderFocusOut('r3', forward: true));
      await t.pump();

      told.add(const ReaderFocused('other'));
      await t.pump();
      expect(after.hasPrimaryFocus, isTrue, reason: 'another page\'s');

      // As real Windows has it: the view loses the keyboard to the page (inactive), and comes back.
      final told1 = focusCalls().length;
      t.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
      await t.pump();
      told.add(const ReaderFocused('r3'));
      await t.pump();
      t.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      await t.pump();
      expect(focusCalls(), hasLength(told1), reason: 'no Tab, nothing told: the page stays where it is');
      told.add(const ReaderFocusOut('r3', forward: true));
      await t.pump();
      expect(after.hasPrimaryFocus, isTrue);
      final reader = Focus.of(t.element(find.byType(CanvasHole)));
      reader.requestFocus();
      await t.pump();
      expect(focusCalls(), hasLength(told1), reason: 'a focus that is not Tab\'s is not told');
      await t.pumpWidget(const SizedBox());
    });

    testWidgets('macOS: an AppKitView of the phone\'s type and parameters, closed with the page', (t) async {
      final params = {'id': 'r2', 'path': '$dir/a.md', 'doc': '{}', 'theme': '{}'};
      await t.pumpWidget(MaterialApp(home: DeskReaderView(params: params, created: () {}, host: DeskReaderHost.embedded)));
      final view = t.widget<AppKitView>(find.byType(AppKitView));
      expect(view.viewType, 'rapp/reader');
      expect(view.creationParams, params);
      expect(calls.where((c) => c.method == 'readerCreate'), isEmpty, reason: 'the platform view makes it');
      await t.pumpWidget(const SizedBox());
      expect(calls.last.method, 'readerClose');
    });
  });

  group('a document on a computer with the reader', () {
    late List<Map<String, Object?>> made;
    setUp(() {
      made = [];
      readerHere = true;
      readerDesk = DeskReaderHost.embedded;
      readerView = (params, created) {
        made.add(params);
        WidgetsBinding.instance.addPostFrameCallback((_) => created());
        return const SizedBox.expand(key: Key('web'));
      };
    });

    testWidgets('Markdown opens in the reader, which is told over rapp/reader', (t) async {
      await show(t, put('a.md'));
      expect(find.byType(ReaderPage), findsOneWidget);
      expect(find.byType(ViewerPage), findsNothing);
      final doc = jsonDecode(made.single['doc']! as String) as Map;
      expect(doc['text'], contains('```mermaid'), reason: 'the page draws the diagram itself');
      await t.tap(find.byKey(DocAction.outline.key));
      await t.pump();
      expect(calls.map((c) => c.method), containsAll(['readerBeside', 'readerPanel']));
      final panel = calls.lastWhere((c) => c.method == 'readerPanel').arguments as Map;
      expect(panel, {'id': made.single['id'], 'panel': 'outline'});
      await leave(t);
    });

    testWidgets('text is the reader\'s too', (t) async {
      await show(t, put('a.txt', 'plain text'));
      expect(find.byType(ReaderPage), findsOneWidget);
      expect((jsonDecode(made.single['doc']! as String) as Map)['kind'], 'text');
      await leave(t);
    });

    testWidgets('the page says it cannot be: the Flutter viewer takes its place', (t) async {
      await show(t, put('a.md'));
      final id = made.single['id']! as String;
      await binding.defaultBinaryMessenger.handlePlatformMessage(
          'rapp/reader', const StandardMethodCodec().encodeMethodCall(MethodCall('readerFailed', {'id': id})), (_) {});
      await t.pumpAndSettle();
      expect(find.byType(ViewerPage), findsOneWidget);
      expect(find.byType(ReaderPage), findsNothing);
      await leave(t);
    });

    testWidgets('a link the person clicks is the system browser\'s', (t) async {
      final opened = <String>[];
      systemBrowser = (url) async => opened.add(url);
      await show(t, put('a.md'));
      final id = made.single['id']! as String;
      await binding.defaultBinaryMessenger.handlePlatformMessage('rapp/reader',
          const StandardMethodCodec().encodeMethodCall(MethodCall('pageUrl', {'id': id, 'url': 'https://example.com/x'})), (_) {});
      await t.pumpAndSettle();
      expect(opened, ['https://example.com/x']);
      await leave(t);
    });

    testWidgets('the bar is a computer\'s: 用外部程序打开, and 分享 only for 分享外链', (t) async {
      final apps = <String>[];
      systemApp = (p) async {
        apps.add(p);
        return true;
      };
      final p = put('a.md');
      await show(t, p);
      expect(find.byKey(DocAction.share.key), findsNothing, reason: 'a computer has no share sheet');
      await t.tap(find.byKey(DocAction.outside.key));
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await t.pump();
      expect(apps, [p]);
      await t.pumpWidget(const SizedBox());
      await show(t, put('b.md'), link: ShareLinkTarget(api: _Links(), doc: ShareLinkDoc(localDir: () => dir), device: '1', path: '/w/b.md'));
      expect(find.byKey(DocAction.share.key), findsOneWidget);
      await leave(t);
    });

    testWidgets('a web page that is a file still goes to the system: the browser is the system\'s on a computer', (t) async {
      final apps = <String>[];
      systemApp = (p) async {
        apps.add(p);
        return true;
      };
      final p = put('a.html', '<p>x</p>');
      await show(t, p);
      expect(find.byType(ReaderPage), findsNothing);
      expect(made, isEmpty);
      expect(apps, [p]);
      await leave(t);
    });
  });

  group('Windows without WebView2', () {
    setUp(() {
      readerHere = false;
      readerDesk = DeskReaderHost.none;
      readerNoWebView2 = true;
    });

    testWidgets('Markdown is the Flutter viewer\'s, which says one sentence and where to get WebView2', (t) async {
      final opened = <String>[];
      systemBrowser = (url) async => opened.add(url);
      await show(t, put('a.md'));
      expect(find.byType(ViewerPage), findsOneWidget);
      expect(find.byKey(const Key('viewer-webview2')), findsOneWidget);
      expect(find.textContaining('WebView2'), findsWidgets);
      await t.tap(find.byKey(const Key('viewer-get-webview2')));
      await t.pump();
      expect(opened, [webView2Url]);
      expect(find.text('flowchart LR\n A --> B'), findsOneWidget, reason: 'the code, as before');
      await leave(t);
    });

    testWidgets('text says nothing of it: it loses nothing', (t) async {
      await show(t, put('a.txt', 'plain'));
      expect(find.byKey(const Key('viewer-webview2')), findsNothing);
      await leave(t);
    });

    testWidgets('Linux says nothing either', (t) async {
      readerNoWebView2 = false;
      await show(t, put('a.md'));
      expect(find.byType(ViewerPage), findsOneWidget);
      expect(find.byKey(const Key('viewer-webview2')), findsNothing);
      await leave(t);
    });
  });

  test('the page\'s colours say whether it is light or dark, for its diagrams', () {
    expect(pageTheme(tokensFor(RappTheme.matrix))['scheme'], 'dark');
    final light = RappTheme.values.where((r) => tokensFor(r).bg.computeLuminance() > 0.5);
    expect(light, isNotEmpty);
    for (final r in light) {
      expect(pageTheme(tokensFor(r))['scheme'], 'light', reason: '$r');
    }
  });

  test('the computer\'s reader shell is IosChannel over rapp/reader', () {
    expect(deskReaderChannel, isA<MobileChannel>());
    expect(deskReaderMethods.name, 'rapp/reader');
  });
}
