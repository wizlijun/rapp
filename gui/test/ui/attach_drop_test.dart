// Files dropped on the Mac's window: the terminal under them takes them as attachments, and nothing else does. And what is
// pasted on a terminal itself.
import 'dart:async';
import 'dart:io';

import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/app_profile.dart';
import 'package:rapp/embed/attach_strip.dart';
import 'package:rapp/embed/composer_model.dart' show attachComing;
import 'package:rapp/embed/session_copy.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/term/attach_source.dart' show PickedPartly;
import 'package:rapp/term/attach_source_mac.dart';
import 'package:rapp/term/attach_store.dart' show attachTooBig;
import 'package:rapp/term/term_session_port.dart' show termNoText;
import 'package:rapp/term/term_stage.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import '../term/term_main_test.dart' show tp, windowsOf;
import '../term/term_port_attach_test.dart' show FakeFiles, FakeSource;
import 'helpers.dart';
import 'main_window_test.dart' show FakeFullscreen;

const _hint = '松手加为附件';

void main() {
  late FakeTransport t;
  late Directory tmp;
  late FakeSessionPort port;
  late FakeTermSessionPort term;
  late FakeSource source;
  late MainState s;
  var sid = 0;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('attach_drop_test');
    sid = 0;
    t = FakeTransport();
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await flush();
    t.onSend = (m) {
      if (m['cmd'] != 'open') return;
      t.emit({
        'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
        'port': 5001, 'token': 'tk', 'req': m['req'],
      });
    };
    port = FakeSessionPort();
    term = FakeTermSessionPort(source: source = FakeSource(), pasted: () => '${tmp.path}/pasted');
    s = MainState(
        hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port, termPort: term, files: FakeFiles());
    FileDrops().listen();
  });
  tearDown(() {
    s.dispose();
    term.dispose();
    tmp.deleteSync(recursive: true);
  });

  /// A test on a desktop: Linux/Windows, whose editor is Flutter's own.
  void testDrop(String name, Future<void> Function(WidgetTester tester) body) => testWidgets(name, (tester) async {
        tester.view.physicalSize = const Size(1194, 834);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.reset);
        await body(tester);
        await tester.pumpWidget(const SizedBox());
        await tester.pump(const Duration(seconds: 6)); // the saves and the notes run out
      }, variant: TargetPlatformVariant(const {TargetPlatform.linux, TargetPlatform.windows}));

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 3; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pump(const Duration(milliseconds: 100));
    }
  }

  Future<void> show(WidgetTester tester) async {
    await tester.pumpWidget(wrap(
      MainWindow(
          state: s,
          monitor: ServiceMonitor(readToken: () async => null),
          control: null,
          fullscreen: FakeFullscreen()),
      disableAnimations: true,
    ));
    await settle(tester);
  }

  Future<int> open(WidgetTester tester, String app) async {
    final isTerm = app.startsWith('term:');
    final panes = [tp(3, 'claude', active: true)];
    if (isTerm) term.paneLists[sid + 1] = panes;
    await tester.runAsync(() async {
      s.openOrSwitch('111', app, app);
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    if (isTerm) {
      term.play(windowsOf(sid, panes));
      term.play(TrafficEvent(sid, 0, 1));
    } else {
      port.emit(ReadyEvent(sid, app));
      port.emit(WindowsEvent(sid, [
        RemoteWindow(
          id: 5, parent: 0, kind: WindowKind.normal, title: 'w', rect: const Rect.fromLTWH(0, 0, 800, 600), titleBar: 28,
          resizable: true, focused: true, texture: 42, visible: const Rect.fromLTWH(0, 0, 1, 1),
        ),
      ]));
    }
    await settle(tester);
    return sid;
  }

  /// What native sends, and the answer.
  Future<Object?> native(WidgetTester tester, String method, [Object? args]) async {
    Object? answer;
    await tester.binding.defaultBinaryMessenger.handlePlatformMessage(
      'rapp/attach',
      const StandardMethodCodec().encodeMethodCall(MethodCall(method, args)),
      (data) => answer = data == null ? null : const StandardMethodCodec().decodeEnvelope(data),
    );
    await tester.pump();
    return answer;
  }

  Future<Object?> drag(WidgetTester tester, Offset at) => native(tester, 'drag', {'x': at.dx, 'y': at.dy});

  /// Each step of a copy is real work, and goes on with the next pump.
  Future<void> work(WidgetTester tester) async {
    for (var i = 0; i < 30; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 2)));
      await tester.pump();
    }
  }

  /// Drops a new file of that name.
  Future<Object?> drop(WidgetTester tester, Offset at, String name) async {
    final f = File('${tmp.path}/$name')..writeAsStringSync('x');
    final r = await native(tester, 'drop', {
      'x': at.dx,
      'y': at.dy,
      'paths': [f.path],
    });
    await work(tester);
    return r;
  }

  String held(int sid) => [for (final b in s.remote[sid]!.composer.attachments) b.name].join(' ');
  Finder stage(int sid) => find.byWidgetPredicate((w) => w is TermStage && w.session.sid == sid);
  Finder hintOn(int sid) => find.descendant(of: stage(sid), matching: find.text(_hint));

  testDrop('on a terminal: it takes the file, and its writing panel opens with the caret', (tester) async {
    await show(tester);
    await open(tester, 'term:pty:a');
    expect(s.remote[1]!.composer.open, isFalse);
    expect(await drop(tester, tester.getCenter(stage(1)), 'a.md'), isTrue);
    expect((s.remote[1]!.composer.open, held(1)), (true, 'a.md'));
    expect(find.byType(AttachStrip), findsOneWidget);
    expect(s.remote[1]!.composer.editorFocused, isTrue);
  });

  testDrop('on the writing panel and on the row above it: the same terminal', (tester) async {
    await show(tester);
    await open(tester, 'term:pty:a');
    await drop(tester, tester.getCenter(stage(1)), 'a.md');
    final field = find.byKey(const Key('composer-field'));
    final text = tester.widget<TextField>(field).controller!;
    text.text = '${text.text}看';
    expect(await drag(tester, tester.getCenter(field)), isTrue);
    expect(hintOn(1), findsOneWidget);
    expect(await drop(tester, tester.getCenter(field), 'b.md'), isTrue);
    expect(await drop(tester, tester.getCenter(find.byType(AttachStrip)), 'c.md'), isTrue);
    expect(held(1).split(' '), unorderedEquals(['a.md', 'b.md', 'c.md']));
    expect(text.text, isNot(contains(tmp.path)));
  });

  testDrop('in a layout: the terminal under the files, also when another cell has the keys', (tester) async {
    await show(tester);
    await open(tester, 'term:pty:a');
    await open(tester, 'term:pty:b');
    s.select('111/term:pty:a');
    s.newLayout(LayoutPreset.leftRight);
    s.placeInCell(2, '111/term:pty:b');
    s.focusCellN(1);
    await settle(tester);
    final (a, b) = (tester.getCenter(stage(1)), tester.getCenter(stage(2)));

    expect(await drag(tester, b), isTrue);
    expect((hintOn(1).evaluate().length, hintOn(2).evaluate().length), (0, 1));
    expect(await drag(tester, a), isTrue);
    expect((hintOn(1).evaluate().length, hintOn(2).evaluate().length), (1, 0));
    expect(s.focusCell, 1, reason: 'files held over a cell do not move the keys');

    expect(await drop(tester, b, 'b.md'), isTrue);
    expect((held(1), held(2)), ('', 'b.md'));
    expect((s.focusCell, s.remote[1]!.composer.open, s.remote[2]!.composer.open), (2, false, true));
    expect(s.remote[2]!.composer.editorFocused, isTrue);
    expect(find.text(_hint), findsNothing);
  });

  testDrop('the hint goes when the files leave the window, or the terminal', (tester) async {
    await show(tester);
    await open(tester, 'term:pty:a');
    final at = tester.getCenter(stage(1));
    await drag(tester, at);
    expect(find.text(_hint), findsOneWidget);
    await native(tester, 'drag_end');
    expect(find.text(_hint), findsNothing);
    await drag(tester, at);
    expect(await drag(tester, const Offset(600, 2)), isFalse); // the top bar
    expect(find.text(_hint), findsNothing);
  });

  testDrop('an app session, the overview and what lies over a terminal take none', (tester) async {
    await show(tester);
    await open(tester, 'term:pty:a');
    final at = tester.getCenter(stage(1));
    Future<void> refused(String why) async {
      expect(await drag(tester, at), isFalse, reason: why);
      expect(find.text(_hint), findsNothing, reason: why);
      expect(await drop(tester, at, 'a.md'), isFalse, reason: why);
      expect(held(1), isEmpty, reason: why);
    }

    s.showPanel(PanelTab.devices);
    await settle(tester);
    await refused('the side panel is over it');
    s.closePanel();
    s.toggleOverview();
    await settle(tester);
    await refused('the overview');
    s.toggleOverview();
    await open(tester, 'com.apple.Safari');
    s.remote[2]!.composer.open = true;
    await settle(tester);
    await refused('an app session');
    expect(await drop(tester, tester.getCenter(find.byKey(const Key('composer-field'))), 'a.md'), isFalse);
    expect(s.remote[2]!.composer.blocks, isEmpty);
  });

  testDrop('a frozen terminal takes none', (tester) async {
    await show(tester);
    await open(tester, 'term:pty:a');
    final at = tester.getCenter(stage(1));
    await drag(tester, at);
    term.play(const DisconnectedEvent(1, 'connection closed'));
    await settle(tester);
    expect(stage(1), findsOneWidget);
    expect(find.text(_hint), findsNothing);
    expect(await drag(tester, at), isFalse);
    expect(await drop(tester, at, 'a.md'), isFalse);
    expect((s.remote[1]!.composer.open, held(1)), (false, ''));
  });

  group('a paste on the terminal itself', () {
    List<Object?> pastes() => [for (final c in term.calls) if (c.$1 == 'paste') c.$2['data']];
    String editor(WidgetTester tester) =>
        tester.widget<TextField>(find.byKey(const Key('composer-field'))).controller!.text;

    Future<void> paste(WidgetTester tester, SessionCopy? copy) async {
      source.copy = copy;
      // With the caret in Flutter's editor the first click only takes it out of there.
      for (var i = 0; i < 2; i++) {
        await tester.tapAt(tester.getTopLeft(find.byKey(const Key('term-grid'))) + const Offset(40, 40),
            kind: PointerDeviceKind.mouse);
        await tester.pump(const Duration(seconds: 1));
      }
      const mods = [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.shiftLeft];
      for (final m in mods) {
        await tester.sendKeyDownEvent(m);
      }
      await tester.sendKeyEvent(LogicalKeyboardKey.keyV);
      for (final m in mods.reversed) {
        await tester.sendKeyUpEvent(m);
      }
      await work(tester);
    }

    testDrop('an image and files: the writing panel opens with them and the caret', (tester) async {
      await show(tester);
      await open(tester, 'term:pty:a');
      await paste(tester, SessionCopy('image', bytes: Uint8List(1), uti: 'public.png'));
      final c = s.remote[1]!.composer;
      expect((c.open, c.editorFocused, c.attachments.length, source.reads), (true, true, 1, 1));
      expect(find.byType(AttachStrip), findsOneWidget);
      // Into the open one too, after what is there.
      final f = File('${tmp.path}/b.md')..writeAsStringSync('x');
      await paste(tester, SessionCopy('files', files: [f.path]));
      expect((c.attachments.map((b) => b.name).last, c.attachments.length, source.reads), ('b.md', 2, 2));
      expect(c.editorFocused, isTrue);
      expect(pastes(), isEmpty);
    });

    testDrop('text: one line goes in, several open the panel; read once', (tester) async {
      await show(tester);
      await open(tester, 'term:pty:a');
      final c = s.remote[1]!.composer;
      await paste(tester, const SessionCopy('text', text: 'ls'));
      expect((pastes().single, c.open, source.reads), ('ls', false, 1));
      await paste(tester, const SessionCopy('text', text: 'a\nb'));
      expect((pastes().length, c.open, c.editorFocused, source.reads), (1, true, true, 2));
      expect(editor(tester), 'a\nb');
      await paste(tester, const SessionCopy('text', text: '\nc'));
      expect((editor(tester), source.reads), ('a\nb\nc', 3));
    });

    String copyOf(String name) =>
        (File('${tmp.path}/picked/$name/$name.pdf')..createSync(recursive: true)).path;
    bool left() => Directory('${tmp.path}/picked').listSync().isNotEmpty;

    testDrop('files that could not be had: said on the terminal when there is none, else in the panel', (tester) async {
      await show(tester);
      await open(tester, 'term:pty:a');
      final c = s.remote[1]!.composer;
      source
        ..givesCopies = true
        ..broken = const PickedPartly([], attachTooBig);
      await paste(tester, null);
      expect((find.text(attachTooBig).evaluate().length, c.open), (1, false));
      source.broken = PickedPartly([copyOf('a')], '有 2 个没能加上');
      await paste(tester, null);
      expect((c.open, c.attachments.single.name, c.status, left()), (true, 'a.pdf', '有 2 个没能加上', false));
    });

    testDrop('copies that the terminal does not take are deleted', (tester) async {
      await show(tester);
      await open(tester, 'term:pty:a');
      source.givesCopies = true;
      s.remote[1]!.setProfile(const ResolvedProfile(name: 'term', composer: false));
      await paste(tester, SessionCopy('files', files: [copyOf('a')]));
      expect((find.text(termNoText).evaluate().length, left()), (1, false));
      s.remote[1]!.setProfile(const ResolvedProfile(name: 'term'));
      // The link goes while the clipboard is read.
      source
        ..reading = Completer()
        ..copy = SessionCopy('files', files: [copyOf('b')]);
      final rs = s.remote[1]!, r = s.termPaste(rs);
      term.play(const DisconnectedEvent(1, 'connection closed'));
      await work(tester);
      source.reading!.complete();
      await work(tester);
      await r;
      expect((s.sendBlocked(1), rs.composer.blocks.length, left()), (true, 0, false));
    });

    testDrop('what cannot be taken as an attachment is pasted as the text that came with it', (tester) async {
      await show(tester);
      await open(tester, 'term:pty:a');
      String? text;
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform,
          (call) async => call.method == 'Clipboard.getData' && text != null ? {'text': text} : null);
      addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
      final rs = s.remote[1]!, c = rs.composer;
      final image = SessionCopy('image', bytes: Uint8List(1));
      source.givesCopies = true;

      // No panel: one line or several, straight in.
      rs.setProfile(const ResolvedProfile(name: 'term', composer: false));
      text = 'https://a.b/c.png';
      await paste(tester, image);
      text = 'a.pdf\rb.pdf';
      await paste(tester, SessionCopy('files', files: [copyOf('a'), copyOf('b')]));
      expect(pastes(), ['https://a.b/c.png', 'a.pdf\rb.pdf']);
      expect((c.open, left(), find.text(termNoText).evaluate().length), (false, false, 0));
      source.broken = CopyTooBig();
      await paste(tester, image);
      source.broken = null;
      expect(pastes().length, 3);

      // Nobody to put it: several lines go into the panel.
      rs.setProfile(const ResolvedProfile(name: 'term'));
      term.files = null;
      text = 'x.png';
      await paste(tester, image);
      expect((pastes().last, pastes().length, c.open), ('x.png', 4, false));
      text = 'a\nb';
      await paste(tester, image);
      expect((pastes().length, c.open, editor(tester), c.blocks.length), (4, true, 'a\nb', 0));
    });

    testDrop('files that take long open the panel at once, which says so after half a second', (tester) async {
      await show(tester);
      await open(tester, 'term:pty:a');
      final c = s.remote[1]!.composer;
      source.loading = Completer();
      await paste(tester, SessionCopy('files', files: [copyOf('a')]));
      expect((c.open, find.text(attachComing).evaluate().length), (true, 0));
      await tester.pump(const Duration(milliseconds: 500));
      expect(find.text(attachComing), findsOneWidget);
      source.loading!.complete();
      await work(tester);
      expect((find.text(attachComing).evaluate().length, c.attachments.single.name), (0, 'a.pdf'));
    });

    testDrop('what cannot be taken is said on the terminal, and no panel opens', (tester) async {
      await show(tester);
      await open(tester, 'term:pty:a');
      final c = s.remote[1]!.composer;
      final image = SessionCopy('image', bytes: Uint8List(1));
      source.broken = CopyTooBig();
      await paste(tester, image);
      expect((find.text(attachTooBig).evaluate().length, c.open), (1, false));
      source.broken = null;
      s.remote[1]!.setProfile(const ResolvedProfile(name: 'term', composer: false)); // no panel to put it in
      await paste(tester, image);
      expect((find.text(termNoText).evaluate().length, c.open), (1, false));
      s.remote[1]!.setProfile(const ResolvedProfile(name: 'term'));
      term.files = null; // nobody to put it
      await tester.pump(const Duration(seconds: 6));
      await paste(tester, image);
      expect((find.text(termNoText).evaluate().length, c.open, c.blocks.length), (1, false, 0));
      await tester.pump(const Duration(seconds: 6));
      await paste(tester, null);
      expect((find.text(termNoText).evaluate().length, c.open), (0, false), reason: 'nothing there: nothing happens');
    });
  });

  // The Mac's editor is a native view and is handed the drag itself: in a terminal it passes files on.
  testWidgets('the native editor is told to pass files on in a terminal, not in an app session', (tester) async {
    tester.view.physicalSize = const Size(1194, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final messenger = tester.binding.defaultBinaryMessenger;
    final passes = <Object?>[];
    messenger.setMockMethodCallHandler(SystemChannels.platform_views, (call) async {
      if (call.method != 'create') return null;
      final args = call.arguments as Map;
      final params = const StandardMessageCodec().decodeMessage(ByteData.sublistView(args['params'] as Uint8List)) as Map;
      passes.add(params['passFiles']);
      final channel = MethodChannel('rapp/composer/editor-${params['editorId']}');
      messenger.setMockMethodCallHandler(channel, (call) async => call.method == 'read' ? '' : null);
      await messenger.handlePlatformMessage(
          channel.name, const StandardMethodCodec().encodeMethodCall(const MethodCall('ready')), (_) {});
      return null;
    });
    addTearDown(() => messenger.setMockMethodCallHandler(SystemChannels.platform_views, null));
    await show(tester);
    for (final app in ['term:pty:a', 'com.apple.Safari']) {
      final sid = await open(tester, app);
      s.remote[sid]!.composer.open = true;
      await settle(tester);
    }
    expect(passes, [true, null]);
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 6));
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));
}
