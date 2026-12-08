// The row of attachments over a text terminal's writing panel, the ＋ menu's rows for them, and what is said while some are held.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/attach_strip.dart';
import 'package:rapp/embed/composer_model.dart';
import 'package:rapp/embed/composer_panel.dart';
import 'package:rapp/embed/flutter_editor.dart';
import 'package:rapp/embed/input_dock.dart' show dockMove;
import 'package:rapp/embed/input_metrics.dart';
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/session_copy.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/voice_button.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/term/attach_source.dart';
import 'package:rapp/term/term_session_port.dart';
import 'package:rapp/ui/controls.dart' show RappButton;
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/stage.dart';

import '../fakes.dart';
import '../term/term_main_test.dart' show tp, windowsOf;
import '../term/term_port_attach_test.dart' show FakeFiles;
import '../ui/helpers.dart';
import 'voice_button_test.dart' show FakeVoice;

const app = 'term:pty:work';

/// A PNG, 8 wide and 4 high.
final _png = base64Decode('iVBORw0KGgoAAAANSUhEUgAAAAgAAAAECAIAAAA8r+mnAAAAEklEQVR4nGP4z8CAFWEXJUsCAFpeH+EeQoQoAAAAAElFTkSuQmCC');

class _Source implements AttachSource {
  List<String> picked = const [];

  /// They are on their way until it completes.
  Completer<void>? gate;
  final asked = <AttachKind>[];
  @override
  List<AttachKind> kinds = const [AttachKind.files];
  @override
  bool get givesCopies => false;
  @override
  Future<SessionCopy?> clipboard({void Function()? coming}) async => null;
  @override
  Future<List<String>> pick(AttachKind kind, {void Function()? coming}) async {
    asked.add(kind);
    if (gate case final g?) {
      coming?.call();
      await g.future;
    }
    return picked;
  }
}

void main() {
  late Directory tmp;
  late _Source source;
  late FakeFiles files;
  late FakeSessionPort port;
  late FakeTermSessionPort term;
  late MainState s;

  const desktops = {TargetPlatform.macOS, TargetPlatform.linux, TargetPlatform.windows};
  const touch = {TargetPlatform.iOS, TargetPlatform.android};

  Future<void> flush() async {
    for (var i = 0; i < 6; i++) {
      await Future<void>.delayed(Duration.zero);
    }
  }

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('attach_strip_test');
    final t = FakeTransport();
    var sid = 0;
    t.onSend = (m) {
      if (m['cmd'] != 'open') return;
      t.emit({
        'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
        'port': 5001, 'token': 'tk', 'req': m['req'],
      });
    };
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await flush();
    source = _Source();
    files = FakeFiles()..lands = true;
    port = FakeSessionPort();
    term = FakeTermSessionPort(source: source, pasted: () => '${tmp.path}/pasted');
    s = MainState(
        hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(phraseStrip: false), port: port, termPort: term,
        voice: FakeVoice(), files: files);
  });
  tearDown(() {
    s.dispose();
    term.dispose();
    tmp.deleteSync(recursive: true);
    lastHardwareKey = null;
  });

  String at(String name, [List<int> bytes = const [1]]) => (File('${tmp.path}/$name')..writeAsBytesSync(bytes)).path;
  BlockChip image(int n, String path, {String name = 'image.png'}) =>
      BlockChip(n, '[图片 #$n]', kind: 'image', bytes: 1, name: name, path: path);
  BlockChip doc(int n, String name) => BlockChip(n, '[$name]', kind: 'file', bytes: 1, name: name, path: '/p/$name');

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() async {
      await flush();
      await Future<void>.delayed(const Duration(milliseconds: 20)); // the files are real
      await flush();
    });
    await tester.pump();
    await tester.pump();
  }

  /// Files and pictures are read for real: until [f] is there.
  Future<void> until(WidgetTester tester, Finder f, [int n = 1]) async {
    for (var i = 0; i < 100 && f.evaluate().length != n; i++) {
      await settle(tester);
    }
    expect(f, findsNWidgets(n));
  }

  RemoteSession rs() => s.currentRemote!;
  ComposerModel m() => rs().composer;

  /// The terminal on the stage, its writing panel open.
  Future<void> open(WidgetTester tester, {bool panel = true, double dpr = 1}) async {
    tester.view.physicalSize = const Size(1200, 900) * dpr;
    tester.view.devicePixelRatio = dpr;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(wrap(SizedBox(width: 1100, height: 800, child: Stage(state: s, composerEditor: FlutterEditor.new))));
    final panes = [tp(3, 'claude', active: true)];
    term.paneLists[1] = panes;
    await tester.runAsync(() async {
      s.openOrSwitch('111', app, 'work');
      await flush();
    });
    term.play(const ReadyEvent(1, 'work'));
    term.play(windowsOf(1, panes));
    term.play(const TrafficEvent(1, 0, 1));
    await settle(tester);
    if (!panel) return;
    m().open = true;
    await tester.pump();
    await tester.pump(dockMove);
    await tester.pump();
  }

  final fieldFinder = find.byKey(const Key('composer-field'));
  TextEditingController field(WidgetTester tester) => tester.widget<TextField>(fieldFinder).controller!;
  Finder off(String name) => find.bySemanticsLabel('去掉 $name');
  Finder inRow(Finder f) => find.descendant(of: find.byType(AttachStrip), matching: f);
  List<Object?> pasted() => [for (final c in term.calls) if (c.$1 == 'paste') c.$2['data']];

  Future<void> undo(WidgetTester tester) async {
    final mac = {TargetPlatform.macOS, TargetPlatform.iOS}.contains(defaultTargetPlatform);
    final mod = mac ? LogicalKeyboardKey.metaLeft : LogicalKeyboardKey.controlLeft;
    await tester.sendKeyDownEvent(mod);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyZ);
    await tester.sendKeyUpEvent(mod);
    await tester.pump();
  }

  group('cutMiddle', () {
    String cut(String name, int most) => cutMiddle(name, (s) => s.characters.length <= most);

    test('a name that fits stays; else its middle goes and the extension stays whole', () {
      expect(cut('report.pdf', 10), 'report.pdf');
      final s = cut('quarterly report of the team 2026.pdf', 16);
      expect(s.characters.length, 16);
      expect(s, startsWith('quarter'));
      expect(s, endsWith('.pdf'));
      expect('…'.allMatches(s).length, 1);
    });

    test('whole characters, no extension, no room at all', () {
      expect(cut('🇨🇳🇨🇳🇨🇳🇨🇳🇨🇳🇨🇳🇨🇳.md', 6), allOf(startsWith('🇨🇳'), contains('…'), endsWith('.md')));
      expect(cut('averylongnamewithoutanydot', 9).characters.length, 9);
      expect(cut('.averylonghiddenfilename', 9).characters.length, 9);
      expect(cut('name.txt', 0), '…');
    });
  });

  test('the icon is by the type', () {
    expect(attachIcon('a.PDF'), Icons.picture_as_pdf_outlined);
    expect(attachIcon('a.tar.gz'), Icons.folder_zip_outlined);
    expect(attachIcon('a.heic'), Icons.image_outlined);
    expect(attachIcon('Makefile'), Icons.insert_drive_file_outlined);
    expect(attachIcon('a.bin'), Icons.insert_drive_file_outlined);
  });

  testWidgets('the row stands above the box: an image as a thumbnail decoded at its size, a file as its icon and name',
      (tester) async {
    await open(tester, dpr: 2);
    expect(find.byType(AttachStrip), findsNothing);
    const long = 'a very long name of a report that nobody would ever want to read in full 2026.pdf';
    m().apply(PasteResult(blocks: [image(1, at('p.png', _png)), doc(2, 'notes.pdf'), doc(3, long)]));
    await tester.pump();
    final strip = tester.getRect(find.byType(AttachStrip));
    final box = tester.getRect(find.byKey(const Key('composer-box')));
    expect(strip.bottom, lessThanOrEqualTo(box.top));
    expect((strip.left, strip.right), (box.left, box.right));

    await until(tester, find.byWidgetPredicate((w) => w is RawImage && w.image != null));
    final thumb = inRow(find.byType(Image));
    expect(tester.getSize(thumb), const Size(96, 48));
    final provider = tester.widget<Image>(thumb).image as ResizeImage;
    expect((provider.width, provider.height), (null, 96), reason: '48 at two pixels a point');
    expect((provider.imageProvider as FileImage).file.path, '${tmp.path}/p.png');

    expect(inRow(find.text('notes.pdf')), findsOneWidget);
    expect(inRow(find.byIcon(Icons.picture_as_pdf_outlined)), findsNWidgets(2));
    final cut = tester.widgetList<Text>(inRow(find.byType(Text))).map((t) => t.data!).firstWhere((t) => t.contains('…'));
    expect(cut, allOf(startsWith('a ve'), endsWith('.pdf')));
    expect(find.bySemanticsLabel(long), findsOneWidget, reason: 'read out in full');
    expect(off(long), findsOneWidget);
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  testWidgets('a broken image falls back to the icon', (tester) async {
    await open(tester);
    m().apply(PasteResult(blocks: [image(1, at('p.png', utf8.encode('no image'))), image(2, '/p/gone.jpg', name: 'gone.jpg')]));
    await until(tester, inRow(find.byIcon(Icons.image_outlined)), 2);
    expect(tester.takeException(), isNull);
  });

  testWidgets('an app session has no row', (tester) async {
    final safari = RemoteSession(9, 'Safari');
    addTearDown(safari.dispose);
    safari.composer.open = true;
    await tester.pumpWidget(wrap(SizedBox(
        width: 720,
        child: ComposerPanel(state: s, session: safari, port: port, maxHeight: 300, editor: FlutterEditor.new))));
    await tester.pump();
    final before = tester.getSize(find.byKey(const Key('composer-panel')));
    safari.composer.apply(const PasteResult(blocks: [BlockChip(1, '[图片 #1]', kind: 'image', bytes: 1)]));
    await tester.pump();
    expect(find.byType(AttachStrip), findsNothing);
    expect(tester.getSize(find.byKey(const Key('composer-panel'))), before);
    await tester.pump(const Duration(seconds: 2));
  });

  testWidgets('✕ is 48 on a touch platform; the row scrolls sideways and does not move the panel', (tester) async {
    await open(tester);
    m().apply(PasteResult(blocks: [for (var i = 1; i <= 12; i++) doc(i, 'n$i.txt')]));
    await tester.pump();
    expect(tester.getSize(off('n1.txt')), const Size(48, 48));
    final panel = tester.getRect(find.byKey(const Key('composer-panel')));
    expect(inRow(find.text('n12.txt')).hitTestable(), findsNothing);
    await tester.drag(find.byType(AttachStrip), const Offset(-4000, 30));
    await tester.pumpAndSettle();
    expect(inRow(find.text('n12.txt')).hitTestable(), findsOneWidget);
    expect(tester.getRect(find.byKey(const Key('composer-panel'))), panel);
  }, variant: const TargetPlatformVariant(touch));

  testWidgets('a mouse drags the row too', (tester) async {
    await open(tester);
    m().apply(PasteResult(blocks: [for (var i = 1; i <= 12; i++) doc(i, 'n$i.txt')]));
    await tester.pump();
    await tester.drag(find.byType(AttachStrip), const Offset(-4000, 0), kind: PointerDeviceKind.mouse);
    await tester.pumpAndSettle();
    expect(inRow(find.text('n12.txt')).hitTestable(), findsOneWidget);
  }, variant: const TargetPlatformVariant(desktops));

  testWidgets('✕ takes the mark out; the text, the caret and the focus stay; one undo brings both back', (tester) async {
    await open(tester);
    m().insert('看');
    m().apply(PasteResult(blocks: [doc(1, 'a.txt')]));
    m().insert('和');
    m().apply(PasteResult(blocks: [doc(2, 'b.txt')]));
    m().insert('的区别');
    await tester.pump(const Duration(seconds: 1));
    final full = field(tester).text;
    field(tester).selection = const TextSelection.collapsed(offset: 4); // behind b.txt's mark
    await tester.pump();
    await tester.tap(off('a.txt'));
    await tester.pump();
    expect(off('a.txt'), findsNothing);
    expect(off('b.txt'), findsOneWidget);
    expect(m().draftText, '看和的区别');
    expect(field(tester).text, full.replaceRange(1, 2, ''));
    expect(field(tester).selection, const TextSelection.collapsed(offset: 3));
    expect(tester.widget<TextField>(fieldFinder).focusNode!.hasFocus, isTrue);
    await undo(tester);
    await tester.pump(const Duration(milliseconds: 300));
    expect(field(tester).text, full);
    expect(m().attachments.map((b) => b.name), ['a.txt', 'b.txt']);
    expect(off('a.txt'), findsOneWidget);
    await tester.pump(const Duration(seconds: 2));
  }, variant: TargetPlatformVariant.all(excluding: {TargetPlatform.fuchsia}));

  testWidgets('a chip deleted in the text leaves the row within 0.3 s, also while typing goes on; an undo brings it back',
      (tester) async {
    await open(tester);
    m().apply(PasteResult(blocks: [doc(1, 'a.txt')]));
    await tester.pump(const Duration(seconds: 2));
    expect(off('a.txt'), findsOneWidget);
    final full = field(tester).text;
    await tester.showKeyboard(fieldFinder);
    tester.testTextInput.updateEditingValue(const TextEditingValue(selection: TextSelection.collapsed(offset: 0)));
    for (var i = 0; i < 3; i++) {
      await tester.pump(const Duration(milliseconds: 100));
      m().insert('x');
    }
    await tester.pump();
    expect(off('a.txt'), findsNothing);
    field(tester).text = full; // what an undo does
    await tester.pump(const Duration(milliseconds: 300));
    await tester.pump();
    expect(off('a.txt'), findsOneWidget);
    await tester.pump(const Duration(seconds: 2));
  });

  testWidgets('发送 while a pick is on its way: all of it goes when it is in, into the tab of the press', (tester) async {
    await open(tester);
    await tester.enterText(fieldFinder, '看');
    source
      ..picked = [at('a.txt')]
      ..gate = Completer();
    term.inView = '%3';
    unawaited(m().applyPending(term.composerAttachKind(1, AttachKind.files)));
    await settle(tester);
    await tester.tap(find.byKey(const Key('composer-send')));
    await tester.pump();
    expect((pasted().length, field(tester).text), (0, '看'));
    expect(find.text('正在准备附件…'), findsOneWidget);
    await tester.tap(find.byKey(const Key('composer-send')));
    term.inView = '%4';
    source.gate!.complete();
    for (var i = 0; i < 20 && pasted().isEmpty; i++) {
      await settle(tester);
    }
    expect([for (final c in term.calls) if (c.$1 == 'paste') (c.$2['data'], c.$2['pane'])], [('看 /far/a.txt', '%3')]);
    await tester.pump(const Duration(seconds: 2));
  }, variant: TargetPlatformVariant.all(excluding: {TargetPlatform.fuchsia, TargetPlatform.macOS}));

  testWidgets('a file picked in ＋ is sent alone, not a bare Return; what did not go comes back into the row', (tester) async {
    await open(tester);
    source.picked = [at('a b.txt')];
    await tester.tap(find.byKey(const Key('composer-plus')));
    await tester.pump();
    await tester.tap(find.text('附件…'));
    await until(tester, off('a b.txt'));
    expect(find.byKey(const Key('composer-plus-menu')), findsNothing);
    expect(source.asked, [AttachKind.files]);

    files.lands = false;
    term.calls.clear();
    await tester.tap(find.byKey(const Key('composer-send')));
    await settle(tester);
    expect(find.byType(AttachStrip), findsNothing);
    files.puts.single.fail('offline');
    await settle(tester);
    expect(find.text('连不上对方'), findsOneWidget);
    expect(pasted(), isEmpty);
    await tester.tap(find.text('放回输入框'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(off('a b.txt'), findsOneWidget);

    files.lands = true;
    await tester.tap(find.byKey(const Key('composer-send')));
    await settle(tester);
    expect(pasted(), ["'/far/a b.txt'"]);
    expect(find.byType(AttachStrip), findsNothing);
    await tester.pump(const Duration(seconds: 2));
  }, variant: const TargetPlatformVariant(desktops));

  group('＋ in a terminal', () {
    Future<void> menu(WidgetTester tester) async {
      await tester.tap(find.byKey(const Key('composer-plus')));
      await tester.pump();
    }

    void probe(String id, Map<String, dynamic>? caps) =>
        s.probes[id] = DeviceProbe(Lamp.active, '在线', apps: AppList(id, 'lan', const [], capabilities: caps));

    testWidgets('one row per kind on a touch platform', (tester) async {
      source.kinds = AttachKind.values;
      await open(tester);
      for (final (label, kind) in [('照片', AttachKind.photos), ('拍照', AttachKind.camera), ('文件', AttachKind.files)]) {
        await menu(tester);
        expect(find.text('附件…'), findsNothing);
        await tester.tap(find.text(label));
        await settle(tester);
        expect(source.asked.last, kind);
        expect(find.byKey(const Key('composer-plus-menu')), findsNothing);
      }
      await tester.pump(const Duration(seconds: 6));
    }, variant: const TargetPlatformVariant(touch));

    testWidgets('greyed when the device is known to take none, also when that is learned with the menu open', (tester) async {
      await open(tester);
      await menu(tester);
      expect(find.text('对方版本太旧'), findsNothing, reason: 'not known: pressable');
      probe('111', {'terminal': true});
      s.setQuickAutoHide(!s.quickAutoHide); // any change of the state
      await tester.pump();
      expect(find.text('对方版本太旧'), findsOneWidget);
      await tester.tap(find.text('附件…'));
      await settle(tester);
      expect(source.asked, isEmpty);
      probe('111', {'terminal': true, 'res': true});
      s.setQuickAutoHide(!s.quickAutoHide);
      await tester.pump();
      expect(find.text('对方版本太旧'), findsNothing);
      await tester.tap(find.text('附件…'));
      await settle(tester);
      expect(source.asked, [AttachKind.files]);
    }, variant: const TargetPlatformVariant(desktops));

    testWidgets('a device whose capabilities are not told is not too old', (tester) async {
      probe('111', null);
      await open(tester);
      await menu(tester);
      expect(find.text('也可以直接粘贴'), findsOneWidget);
    }, variant: const TargetPlatformVariant(desktops));

    testWidgets('this very device needs no capability', (tester) async {
      File('${s.data.localDir}/service.json')
        ..createSync(recursive: true)
        ..writeAsStringSync('{"id":"111"}');
      probe('111', {'terminal': true});
      await open(tester);
      await menu(tester);
      expect(find.text('对方版本太旧'), findsNothing);
      await tester.tap(find.text('附件…'));
      await settle(tester);
      expect(source.asked, [AttachKind.files]);
    }, variant: const TargetPlatformVariant(desktops));

    testWidgets('nowhere to take them from: greyed as before', (tester) async {
      source.kinds = const [];
      await open(tester);
      await menu(tester);
      expect(find.text(termNoAttach), findsOneWidget);
    });
  });

  group('said with attachments held', () {
    testWidgets('the words go into the panel behind what is there, and nothing is sent', (tester) async {
      await open(tester, panel: false);
      m().draft = '看';
      m().apply(PasteResult(blocks: [doc(1, 'a.txt')]));
      term.calls.clear();
      const heard = VoiceOrigin(ai: VoiceAi(app: 'dictation', original: '嗯这个', result: '这个'));
      expect(sendVoice(state: s, session: rs(), port: term, text: ' 这个 ', voice: heard), voiceWithAttachments);
      expect(pasted(), isEmpty);
      expect(m().draftText, '看\n这个');
      expect(m().pendingAi, heard.ai);
      expect(m().open, isTrue);
      await tester.pump(dockMove);
      await tester.pump(dockMove);
      // With the panel open, the tidy card's send.
      expect(s.tidyOf(1).send(1, '再看看', const VoiceOrigin()), voiceWithAttachments);
      await settle(tester);
      expect(pasted(), isEmpty);
      expect(field(tester).text, endsWith('\n这个\n再看看'));
      expect(m().holdsAttachments, isTrue);
      await tester.pump(const Duration(seconds: 2));
    }, variant: TargetPlatformVariant.all(excluding: {TargetPlatform.fuchsia}));

    testWidgets('without one they are sent, as before; also after ✕', (tester) async {
      await open(tester);
      expect(sendVoice(state: s, session: rs(), port: term, text: '一'), isNull);
      await settle(tester);
      await tester.pump(dockMove);
      m().open = true; // the send closed it
      m().apply(PasteResult(blocks: [doc(1, 'a.txt')]));
      await tester.pump();
      await tester.pump(dockMove);
      await tester.tap(off('a.txt'));
      expect(sendVoice(state: s, session: rs(), port: term, text: '二'), isNull);
      await settle(tester);
      expect(pasted(), ['一', '二']);
      await tester.pump(const Duration(seconds: 2));
    });

    testWidgets('an app session sends them, whatever it holds', (tester) async {
      final safari = RemoteSession(9, 'Safari');
      addTearDown(safari.dispose);
      safari.composer.apply(const PasteResult(blocks: [BlockChip(1, '[图片 #1]', kind: 'image', bytes: 1)]));
      expect(sendVoice(state: s, session: safari, port: port, text: '话'), isNull);
      expect(port.calls.where((c) => c.$1 == 'composer_send').length, 1);
    });
  });

  group('while the input method is composing', () {
    const others = {TargetPlatform.iOS, TargetPlatform.android, TargetPlatform.linux, TargetPlatform.windows};

    /// The field's text as the input method has it now: [text], its last [composing] characters not committed.
    Future<void> type(WidgetTester tester, String text, [int composing = 0]) async {
      tester.testTextInput.updateEditingValue(TextEditingValue(
          text: text,
          selection: TextSelection.collapsed(offset: text.length),
          composing: composing == 0 ? TextRange.empty : TextRange(start: text.length - composing, end: text.length)));
      await tester.pump();
    }

    Future<String> holding(WidgetTester tester) async {
      m().apply(PasteResult(blocks: [doc(1, 'a.txt')]));
      await tester.pump(const Duration(seconds: 2));
      return field(tester).text;
    }

    testWidgets('one that comes stays in the row and holds what is said back; after the commit all of it is in the text',
        (tester) async {
      await open(tester);
      await type(tester, '看ni', 2);
      m().apply(PasteResult(blocks: [doc(1, 'a.txt')]));
      await tester.pump(const Duration(seconds: 2));
      await type(tester, '看nih', 3);
      for (var i = 0; i < 8; i++) {
        await tester.pump(const Duration(milliseconds: 300));
        expect(off('a.txt'), findsOneWidget);
      }
      expect(m().draft.length, 5);
      term.calls.clear();
      expect(sendVoice(state: s, session: rs(), port: term, text: '话'), voiceWithAttachments);
      await settle(tester);
      expect(pasted(), isEmpty);
      await type(tester, '看nihao', 5); // what is typed on after it stays too
      await tester.pump(const Duration(seconds: 2));
      expect(off('a.txt'), findsOneWidget);
      await type(tester, '看你好');
      await tester.pump(const Duration(seconds: 2));
      final mark = field(tester).text[3];
      expect(field(tester).text, '看你好$mark\n话');
      expect(m().draftText, '看你好\n话');
      expect(m().holdsAttachments, isTrue);
    }, variant: const TargetPlatformVariant(others));

    testWidgets('✕ right after a key: it does not come back, and what is said is sent', (tester) async {
      await open(tester);
      final mark = await holding(tester);
      await type(tester, '$mark看ni', 2);
      await tester.tap(off('a.txt'));
      for (var i = 0; i < 8; i++) {
        await tester.pump(const Duration(milliseconds: 300));
        expect(find.byType(AttachStrip), findsNothing);
      }
      expect(m().draft, '看ni');
      term.calls.clear();
      expect(sendVoice(state: s, session: rs(), port: term, text: '话'), isNull);
      await settle(tester);
      expect(pasted(), ['话']);
      await tester.pump(const Duration(seconds: 2));
    }, variant: const TargetPlatformVariant(others));

    testWidgets('✕, then typing on in the same composition: it does not come back', (tester) async {
      await open(tester);
      final mark = await holding(tester);
      await type(tester, '$mark看ni', 2);
      await tester.pump(const Duration(seconds: 2));
      await tester.tap(off('a.txt'));
      await tester.pump();
      for (final pinyin in ['nih', 'niha', 'nihao']) {
        await type(tester, '$mark看$pinyin', pinyin.length);
        await tester.pump(const Duration(milliseconds: 300));
        expect(find.byType(AttachStrip), findsNothing);
      }
      await tester.pump(const Duration(seconds: 2));
      expect(find.byType(AttachStrip), findsNothing);
      await type(tester, '$mark看你好');
      expect(field(tester).text, '看你好');
      await tester.pump(const Duration(seconds: 2));
      expect(find.byType(AttachStrip), findsNothing);
    }, variant: const TargetPlatformVariant(others));

    for (final fold in [false, true]) {
      testWidgets('one that comes while a send waits for the commit is there for the next${fold ? ', also with the panel folded' : ''}',
          (tester) async {
        await open(tester);
        await type(tester, 'ni', 2);
        // Not a tap: on a computer that takes the focus, and the composition ends as typed.
        tester.widget<RappButton>(find.byKey(const Key('composer-send'))).onPressed!();
        await tester.pump();
        expect(m().taking, isTrue);
        source.picked = [at('b.txt')];
        await tester.runAsync(() => m().applyPending(term.composerAttachKind(1, AttachKind.files)));
        await tester.pump();
        await type(tester, 'nih', 3);
        await tester.pump(const Duration(seconds: 2));
        if (fold) m().open = false;
        await type(tester, '你');
        await settle(tester);
        await tester.pump(const Duration(seconds: 2));
        expect(pasted(), ['你']);
        m().open = true;
        await tester.pump();
        await tester.pump(dockMove);
        await settle(tester);
        expect(m().attachments.map((b) => b.name), ['b.txt']);
        expect(File(m().attachments.single.path!).existsSync(), isTrue);
        expect(m().draft, field(tester).text);
        await tester.tap(find.byKey(const Key('composer-send')));
        await settle(tester);
        await tester.pump(const Duration(seconds: 2));
        expect(pasted(), ['你', '/far/b.txt']);
      }, variant: const TargetPlatformVariant({TargetPlatform.iOS, TargetPlatform.linux, TargetPlatform.windows}));
    }

    testWidgets('the panel goes away or the session is swapped: the one that came is kept, the one taken off is not',
        (tester) async {
      await open(tester);
      await holding(tester);
      await type(tester, '${field(tester).text}看ni', 2);
      m().apply(PasteResult(blocks: [doc(2, 'b.txt')]));
      m().removeBlock(1);
      final next = ComposerModel()..adoptFrom(m(), keepBlocks: true);
      addTearDown(next.dispose);
      expect(next.attachments.map((b) => b.name), ['b.txt']);
      await tester.pump();
      expect(next.attachments.map((b) => b.name), ['b.txt']);
      expect(next.draftText, '看ni');

      await tester.pumpWidget(const SizedBox());
      await tester.pump();
      expect(m().attachments.map((b) => b.name), ['b.txt']);
      expect(m().blocks.map((b) => b.name), ['b.txt']);
      expect(m().draftText, '看ni');
    }, variant: const TargetPlatformVariant(others));
  });

  group('said while one is still being copied in', () {
    testWidgets('the words wait in the panel, also after a reconnect; nothing came of it: the next are sent', (tester) async {
      await open(tester);
      final picked = Completer<PasteResult>();
      final copied = m().applyPending(picked.future);
      expect(m().holdsAttachments, isFalse);
      expect(sendVoice(state: s, session: rs(), port: term, text: '看这个'), voiceWithAttachments);
      final next = ComposerModel()..adoptFrom(m(), keepBlocks: true);
      addTearDown(next.dispose);
      expect(next.bringing, isTrue);
      picked.complete(PasteResult(blocks: [doc(1, 'a.txt')]));
      await copied;
      await tester.pump();
      expect((m().bringing, next.bringing), (false, false));
      expect(pasted(), isEmpty);
      expect(off('a.txt'), findsOneWidget);
      expect(field(tester).text, startsWith('看这个'));
      await tester.pump(const Duration(seconds: 2));

      await tester.tap(off('a.txt'));
      final none = Completer<PasteResult>();
      final ended = m().applyPending(none.future);
      expect(m().bringing, isTrue);
      none.complete(const PasteResult());
      await ended;
      expect(sendVoice(state: s, session: rs(), port: term, text: '二'), isNull);
      await settle(tester);
      expect(pasted(), ['二']);
      await tester.pump(const Duration(seconds: 2));
    });

    testWidgets('an app session sends them', (tester) async {
      final safari = RemoteSession(9, 'Safari');
      addTearDown(safari.dispose);
      final picked = Completer<PasteResult>();
      final copied = safari.composer.applyPending(picked.future);
      expect(sendVoice(state: s, session: safari, port: port, text: '话'), isNull);
      picked.complete(const PasteResult());
      await copied;
    });
  });

  testWidgets('Backspace and the undo key: the row follows the text', (tester) async {
    await open(tester);
    m().insert('看');
    m().apply(PasteResult(blocks: [doc(1, 'a.txt'), doc(2, 'b.txt')]));
    await tester.pump(const Duration(seconds: 2));
    final full = field(tester).text;
    await tester.sendKeyEvent(LogicalKeyboardKey.backspace);
    await tester.pump(const Duration(milliseconds: 300));
    expect(field(tester).text, full.substring(0, 2));
    expect((off('a.txt').evaluate().length, off('b.txt').evaluate().length), (1, 0));
    await tester.pump(const Duration(seconds: 2));
    await undo(tester);
    await tester.pump(const Duration(milliseconds: 300));
    expect(field(tester).text, full);
    expect((off('a.txt').evaluate().length, off('b.txt').evaluate().length), (1, 1));
    await tester.pump(const Duration(seconds: 2));
  }, variant: const TargetPlatformVariant(desktops));

  testWidgets('two ✕, two undos: the last one off is back first', (tester) async {
    await open(tester);
    m().apply(PasteResult(text: '看', blocks: [doc(1, 'a.txt'), doc(2, 'b.txt')]));
    await tester.pump(const Duration(seconds: 2));
    final full = field(tester).text;
    for (final name in ['a.txt', 'b.txt']) {
      await tester.tap(off(name));
      await tester.pump(const Duration(seconds: 1));
    }
    expect(field(tester).text, '看');
    await undo(tester);
    await tester.pump(const Duration(milliseconds: 300));
    expect(m().attachments.map((b) => b.name), ['b.txt']);
    await undo(tester);
    await tester.pump(const Duration(milliseconds: 300));
    expect(m().attachments.map((b) => b.name), ['a.txt', 'b.txt']);
    expect(field(tester).text, full);
    await tester.pump(const Duration(seconds: 2));
  }, variant: const TargetPlatformVariant(desktops));

  group('little room', () {
    for (final phone in [true, false]) {
      for (final zoom in [0, composerZoomMax]) {
        for (final lines in [1, 30]) {
          testWidgets('${phone ? 'phone' : 'pad'} 320 wide, keyboard up, zoom $zoom, $lines lines: no overflow', (tester) async {
            tester.view.physicalSize = const Size(320, 568);
            tester.view.devicePixelRatio = 1;
            addTearDown(tester.view.reset);
            s.setComposerZoom(zoom);
            final r = RemoteSession(7, 'work');
            addTearDown(r.dispose);
            r.composer.draft = List.filled(lines, '一行').join('\n');
            r.composer.apply(PasteResult(blocks: [
              image(1, at('p.png', _png)),
              doc(2, '一个名字很长很长很长很长很长很长很长很长很长很长的文件.docx'),
              doc(3, 'b.txt'),
            ]));
            r.composer.open = true;
            const keyboard = 260.0;
            // The phone shell's: its sizes, its own buttons, no 快捷区.
            final layer = Stack(
                children: composerLayer(
                    state: s, session: r, port: term, keyboard: keyboard, editor: FlutterEditor.new, quick: false,
                    phoneStack: (_, _, _) => const SizedBox.shrink()));
            await tester.pumpWidget(wrap(
                SizedBox(key: const Key('host'), width: 320, height: 492, child: phone ? InputMetrics.phone.wrap(layer) : layer)));
            await tester.pump();
            await tester.pump(dockMove);
            Rect rect(String key) => tester.getRect(find.byKey(Key(key)));
            void boxFits() {
              expect(tester.takeException(), isNull);
              expect(rect('composer-box').bottom, lessThanOrEqualTo(rect('host').bottom - keyboard));
              expect(find.byKey(const Key('composer-send')).hitTestable(), findsOneWidget);
            }

            boxFits();
            expect(tester.getRect(find.byType(AttachStrip)).top, greaterThanOrEqualTo(rect('host').top));
            r.composer.note('太大了，最多 256 MB');
            await tester.pump();
            boxFits();
            await tester.pump(const Duration(seconds: 6));
            boxFits();
            expect(find.byType(AttachStrip), findsOneWidget);
          }, variant: const TargetPlatformVariant(touch));
        }
      }
    }

    testWidgets('the row goes when the box would not fit with it; the editor stays the same one', (tester) async {
      final r = RemoteSession(7, 'work');
      addTearDown(r.dispose);
      r.composer.open = true;
      Widget at(double height) => wrap(SizedBox(
          width: 500,
          height: height,
          child: Align(
              alignment: Alignment.bottomCenter,
              child: ComposerPanel(state: s, session: r, port: term, maxHeight: 200, editor: FlutterEditor.new))));
      await tester.pumpWidget(at(300));
      await tester.pump();
      final state = tester.state(fieldFinder);
      r.composer.apply(PasteResult(blocks: [doc(1, 'a.txt')]));
      await tester.pump();
      expect(find.byType(AttachStrip), findsOneWidget);
      expect(tester.state(fieldFinder), same(state));
      await tester.pumpWidget(at(80));
      await tester.pump();
      expect(find.byType(AttachStrip), findsNothing);
      expect(tester.takeException(), isNull);
      expect(tester.state(fieldFinder), same(state));
      await tester.pump(const Duration(seconds: 2));
    });
  });
}
