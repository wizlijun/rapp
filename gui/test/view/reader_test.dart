// The reader in Dart (reader-toolbar spec §4.3; built-in browser spec §5.1, §6): a Flutter page with the app's bar over the
// web view, which Dart gives the document and the app's colours, and whose panels Dart opens. The card's logic is
// DocCompanions' (doc_companions_test.dart).
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/link_api.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/beside.dart';
import 'package:rapp/view/copy_page.dart';
import 'package:rapp/view/doc_actions.dart';
import 'package:rapp/view/reader.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/viewer_page.dart';
import 'package:rapp/view/web_page.dart';

class _Channel extends Fake implements MobileChannel {
  final states = <(String, Map<String, Object?>)>[];
  final panels = <String?>[];
  final files = <String>[], shared = <String>[];
  final bus = StreamController<PageEvent>.broadcast(sync: true);

  @override
  Future<void> readerBeside(String id, String state) async => states.add((id, jsonDecode(state) as Map<String, Object?>));

  @override
  Future<void> readerPanel(String id, String? panel) async => panels.add(panel);

  @override
  Stream<PageEvent> get pageEvents => bus.stream;

  @override
  Future<void> openFile(String path) async => files.add(path);

  @override
  Future<void> share(String path) async => shared.add(path);
}

/// Makes links and remembers whom it was asked for what.
class _Links implements LinkApi {
  final calls = <(String, String?, String)>[];
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    calls.add((device, term, path));
    return const Linked('https://s.example/x');
  }
}

/// What is copied, from now on.
List<String> clipboard(WidgetTester t) {
  final copied = <String>[];
  t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
    if (c.method == 'Clipboard.setData') copied.add((c.arguments as Map)['text'] as String);
    return null;
  });
  addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
  return copied;
}

class _Beside implements Beside {
  _Beside({this.card, this.toc});
  String? card, toc;
  var asks = 0;

  @override
  Future<({TermFile? card, TermFile? toc})> look() async {
    TermFile? file(String? path) => path == null ? null : TermFile(addr: path, path: path, own: true);
    return (card: file(card), toc: file(toc));
  }

  @override
  Future<String> fetch(TermFile f) async => f.path;

  @override
  String? whyNotAsk() => null;

  @override
  Future<void> askForCard() async => asks++;
}

void main() {
  late Directory tmp;
  late String dir;
  late _Channel ch;

  /// What each reader view was made with, in order.
  late List<Map<String, Object?>> made;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('reader');
    dir = tmp.resolveSymbolicLinksSync();
    ch = _Channel();
    made = [];
    readerHere = true;
    readerView = (params, created) {
      made.add(params);
      WidgetsBinding.instance.addPostFrameCallback((_) => created());
      return const SizedBox.expand(key: Key('web'));
    };
    copyView = (params) => const SizedBox.expand(key: Key('copy'));
    browserHere = true;
    webView = (params) => const SizedBox.expand(key: Key('a web page'));
    systemBrowser = (_) async => fail('not for the system browser');
  });
  tearDown(() async {
    for (var i = 0; i < 10; i++) {
      try {
        if (tmp.existsSync()) tmp.deleteSync(recursive: true);
        break;
      } on FileSystemException {
        await Future<void>.delayed(const Duration(milliseconds: 50));
      }
    }
  });

  ViewFile doc(String name, String text, {String? stale, Beside? beside}) {
    File('$dir/$name').writeAsStringSync(text);
    return ViewFile(path: '$dir/$name', source: '/w/docs/$name', device: '111', staleLine: stale, beside: beside);
  }

  Future<void> open(WidgetTester t, ViewFile f) async {
    await t.pumpWidget(const SizedBox());
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Builder(builder: (c) => TextButton(onPressed: () => openView(c, f, channel: ch), child: const Text('open'))),
    ));
    await t.tap(find.text('open'));
    await t.pumpAndSettle();
  }

  Map<String, Object?> docOf(Map<String, Object?> params) => jsonDecode(params['doc']! as String) as Map<String, Object?>;
  String id() => made.last['id']! as String;

  testWidgets('the view is given the document, read as the viewer read it, under the app\'s bar', (t) async {
    File('$dir/a.md').writeAsBytesSync([0xEF, 0xBB, 0xBF, ...utf8.encode('# 标题\r\n正文\r'), 0xFF]);
    await open(t, ViewFile(path: '$dir/a.md', source: '/w/docs/a.md', device: '1', staleLine: '这是 12月9日 10:00 取的'));
    expect(made.single['path'], '$dir/a.md');
    expect(docOf(made.single), {'kind': 'markdown', 'name': 'a.md', 'ext': 'md', 'text': '# 标题\n正文\n\u{FFFD}', 'lines': false});
    expect(find.byKey(const Key('doc-bar')), findsOneWidget);
    expect(find.text('a.md'), findsOneWidget);
    expect(find.text('这是 12月9日 10:00 取的'), findsOneWidget, reason: 'the note stands under the bar');
    expect(t.getTopLeft(find.byKey(const Key('web'))).dy, greaterThanOrEqualTo(t.getBottomLeft(find.byKey(const Key('doc-bar'))).dy));
  });

  testWidgets('the page takes the app\'s colours', (t) async {
    await open(t, doc('a.md', 'x'));
    final theme = jsonDecode(made.single['theme']! as String) as Map<String, Object?>;
    final tokens = tokensFor(RappTheme.matrix);
    String hex(Color c) => '#${(c.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0')}';
    expect(theme, {
      'bg': hex(tokens.bg), 'text': hex(tokens.text), 'muted': hex(tokens.muted), 'line': hex(tokens.line),
      'raise': hex(tokens.float.first), 'link': hex(tokens.accent), 'warn': hex(tokens.warn),
    });
  });

  testWidgets('text is text, by the extension of its source; a card keeps its lines', (t) async {
    await open(t, doc('b.RS', 'fn main() {}'));
    expect(docOf(made.last)['kind'], 'text');
    expect(docOf(made.last)['ext'], 'rs');
    Directory('$dir/files/cards/w').createSync(recursive: true);
    final f = doc('files/cards/w/x.md.card.md', '一\n二');
    await open(t, ViewFile(path: f.path, source: '/h/.rapp/files/cards/w/x.md.card.md', device: '1'));
    expect(docOf(made.last)['lines'], true);
  });

  testWidgets('where there is no reader, the Flutter viewer shows it', (t) async {
    readerHere = false;
    await open(t, doc('a.md', '# x'));
    expect(made, isEmpty);
    expect(find.byType(ViewerPage), findsOneWidget);
  });

  testWidgets('大纲 is there with two headings or a .toc.md, and opens the page\'s panel', (t) async {
    await open(t, doc('one.md', '# 只有一个\n\n```\n# 代码里的\n```'));
    expect(find.byKey(DocAction.outline.key), findsNothing);
    await open(t, doc('two.md', '# 一\n\n## 二'));
    await t.tap(find.byKey(DocAction.outline.key));
    expect(ch.panels, ['outline']);
    final toc = File('$dir/t.toc.md')..writeAsStringSync('- [一](#一)');
    await open(t, doc('toc.md', 'x', beside: _Beside(toc: toc.path)));
    expect(find.byKey(DocAction.outline.key), findsOneWidget);
    expect((ch.states.last.$2['toc'] as Map)['text'], '- [一](#一)');
  });

  testWidgets('a card that is there goes to the page, and 卡片 opens it', (t) async {
    final card = File('$dir/c.card.md')..writeAsStringSync('**结论**');
    await open(t, doc('a.md', '# x', beside: _Beside(card: card.path)));
    expect(ch.states.last.$1, id());
    expect((ch.states.last.$2['card'] as Map)['text'], '**结论**');
    expect(ch.states.last.$2.keys, unorderedEquals(['card', 'toc']), reason: 'the page draws no button');
    expect(find.byKey(DocAction.askCard.key), findsNothing);
    await t.tap(find.byKey(DocAction.card.key));
    expect(ch.panels, ['card']);
  });

  testWidgets('生成卡片 is the app\'s button, and says what came of it', (t) async {
    final b = _Beside();
    await open(t, doc('a.md', '# x', beside: b));
    await t.tap(find.byKey(DocAction.askCard.key));
    await t.pump();
    expect(b.asks, 1);
    expect(find.byKey(DocAction.askCard.key), findsNothing);
    expect(find.text('已经请它写了，写好会出现在这里'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a reader that cannot be gives way to the Flutter viewer', (t) async {
    await open(t, doc('a.md', '# x'));
    ch.bus.add(ReaderFailed(id()));
    await t.pumpAndSettle();
    expect(find.byType(ViewerPage), findsOneWidget);
    expect(find.byType(ReaderPage), findsNothing);
  });

  testWidgets('one below another that cannot be gives way where it stands; the one on top stays', (t) async {
    File('$dir/b.md').writeAsStringSync('# b');
    await open(t, doc('a.md', '# a'));
    final below = id();
    ch.bus.add(ReaderOpen(below, 'b.md'));
    await t.pumpAndSettle();
    ch.bus.add(ReaderFailed(below));
    await t.pumpAndSettle();
    expect(find.text('b.md'), findsOneWidget, reason: 'the reader on top is still the one shown');
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(find.byType(ViewerPage), findsOneWidget);
    expect(find.byType(ReaderPage), findsNothing);
  });

  testWidgets('返回 leaves it, 分享 shares the copy', (t) async {
    await open(t, doc('a.md', '# x'));
    await t.tap(find.byKey(DocAction.share.key));
    expect(ch.shared, ['$dir/a.md']);
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(find.byType(ReaderPage), findsNothing);
  });

  testWidgets('a followed link keeps 分享外链, with the path the file has on its device', (t) async {
    final links = _Links(), copied = clipboard(t);
    final doc = ShareLinkDoc(localDir: () => dir)..set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.d7);
    File('$dir/a.md').writeAsStringSync('# a');
    File('$dir/b.md').writeAsStringSync('# b');
    final link = ShareLinkTarget(api: links, doc: doc, device: '111', term: 't', path: '/w/docs/a.md');
    await open(t, ViewFile(path: '$dir/a.md', source: '/w/docs/a.md', device: '111', link: link));
    ch.bus.add(ReaderOpen(id(), 'b.md'));
    await t.pumpAndSettle();
    await t.tap(find.byKey(DocAction.share.key));
    await t.pumpAndSettle();
    await t.tap(find.byKey(const Key('share-link')));
    await t.pumpAndSettle();
    expect(links.calls, [('111', 't', '/w/docs/b.md')]);
    expect(copied, ['https://s.example/x']);
    expect(ch.shared, isEmpty);
    expect(find.text('链接已复制，7 天后失效'), findsOneWidget);
  });

  testWidgets('完成 closes every page it opened and leaves what was under', (t) async {
    File('$dir/b.md').writeAsStringSync('# b');
    await open(t, doc('a.md', '# a'));
    ch.bus.add(ReaderOpen(id(), 'b.md'));
    await t.pumpAndSettle();
    expect(find.byKey(DocAction.done.key), findsOneWidget);
    await t.tap(find.byKey(DocAction.done.key));
    await t.pumpAndSettle();
    expect(find.text('open'), findsOneWidget);
    expect(find.byType(ReaderPage, skipOffstage: false), findsNothing);
  });

  group('a tapped address', () {
    testWidgets('opens a web page over it', (t) async {
      await open(t, doc('a.md', 'x'));
      ch.bus.add(PageUrl(id(), 'https://e.test/a'));
      await t.pumpAndSettle();
      expect(find.byType(WebPage), findsOneWidget);
      expect(find.text('e.test'), findsOneWidget);
    });

    testWidgets('one that is its device\'s own is said to be there, and not opened', (t) async {
      File('$dir/a.md').writeAsStringSync('x');
      await open(t, ViewFile(path: '$dir/a.md', source: '/w/docs/a.md', device: '111', deviceName: 'mac-mini'));
      ch.bus.add(PageUrl(id(), 'http://localhost:3000'));
      await t.pumpAndSettle();
      expect(find.text('这个地址在 mac-mini 上，这里打不开'), findsOneWidget);
      expect(find.byType(WebPage), findsNothing);
    });
  });

  group('a tapped link to a file of the directory', () {
    testWidgets('one that is not here is said to be so', (t) async {
      await open(t, doc('a.md', 'x'));
      ch.bus.add(ReaderOpen(id(), 'gone.md'));
      await t.pump();
      expect(find.text('这个文件没有取来'), findsOneWidget);
    });

    testWidgets('Markdown opens another reader over it, with the path it has on its device', (t) async {
      Directory('$dir/sub').createSync();
      File('$dir/sub/图 b.md').writeAsStringSync('# b');
      await open(t, doc('a.md', 'x', stale: '这是 1月1日 00:00 取的'));
      ch.bus.add(ReaderOpen(id(), 'sub/%E5%9B%BE%20b.md'));
      await t.pumpAndSettle();
      expect(made, hasLength(2));
      expect(made.last['path'], [dir, 'sub', '图 b.md'].join(Platform.pathSeparator));
      expect(docOf(made.last)['name'], '图 b.md');
      expect(find.byType(ReaderPage), findsNWidgets(1), reason: 'the one below is off stage');
      expect(find.text('图 b.md'), findsOneWidget);
    });

    testWidgets('a picture opens on the viewer\'s page over it, not in the system preview', (t) async {
      File('$dir/p.png').writeAsBytesSync([0x89, 0x50]);
      await open(t, doc('a.md', 'x'));
      // Whether it is too high to show is read from the picture: real time.
      await t.runAsync(() async {
        ch.bus.add(ReaderOpen(id(), 'p.png'));
        for (var i = 0; i < 50 && find.byType(ViewerPage).evaluate().isEmpty; i++) {
          await Future<void>.delayed(const Duration(milliseconds: 20));
          await t.pump();
        }
      });
      await t.pump();
      expect(find.byType(ViewerPage), findsOneWidget);
      expect(ch.files, isEmpty);
    });

    testWidgets('a web page opens a copy page over it', (t) async {
      File('$dir/b.html').writeAsStringSync('<p>b</p>');
      await open(t, doc('a.md', 'x'));
      ch.bus.add(ReaderOpen(id(), 'b.html'));
      await t.pumpAndSettle();
      expect(find.byType(CopyPage), findsOneWidget);
      expect(find.text('b.html'), findsOneWidget);
      expect(ch.files, isEmpty);
    });

    testWidgets('one that a link leads out of the directory is not opened', (t) async {
      File('${tmp.parent.path}/out-${tmp.uri.pathSegments.where((s) => s.isNotEmpty).last}.md').writeAsStringSync('x');
      Link('$dir/out.md').createSync('../out-${tmp.uri.pathSegments.where((s) => s.isNotEmpty).last}.md');
      await open(t, doc('a.md', 'x'));
      ch.bus.add(ReaderOpen(id(), 'out.md'));
      await t.pumpAndSettle();
      expect(made, hasLength(1));
      expect(find.text('这个文件没有取来'), findsOneWidget);
    });

    testWidgets('events of another reader are not this one\'s', (t) async {
      File('$dir/b.md').writeAsStringSync('# b');
      await open(t, doc('a.md', 'x'));
      ch.bus.add(const ReaderOpen('someone else', 'b.md'));
      await t.pumpAndSettle();
      expect(made, hasLength(1));
    });
  });
}
