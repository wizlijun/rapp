// The reader in Dart (reader-toolbar spec §4.3; built-in browser spec §5.1, §6): a Flutter page with the app's bar over the
// web view, which Dart gives the document and the app's colours, and whose panels Dart opens. The card's logic is
// DocCompanions' (doc_companions_test.dart).
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:clock/clock.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/language.dart' show l10nDelegates;
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/link_api.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/beside.dart';
import 'package:rapp/view/copy_page.dart';
import 'package:rapp/view/doc_actions.dart';
import 'package:rapp/view/doc_switch.dart';
import 'package:rapp/view/live_doc.dart';
import 'package:rapp/view/reader.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/viewer_page.dart';
import 'package:rapp/view/web_page.dart';

import 'fake_desk.dart';

class _Channel extends Fake implements MobileChannel {
  final states = <(String, Map<String, Object?>)>[];
  final panels = <String?>[];
  final files = <String>[], shared = <String>[];
  final bus = StreamController<PageEvent>.broadcast(sync: true);

  @override
  Future<void> readerBeside(String id, String state) async => states.add((id, jsonDecode(state) as Map<String, Object?>));

  @override
  Future<void> readerPanel(String id, String? panel) async => panels.add(panel);

  final updates = <(String, Map<String, Object?>, Map<String, Object?>)>[];
  @override
  Future<void> readerUpdate(String id, String doc, String words) async =>
      updates.add((id, jsonDecode(doc) as Map<String, Object?>, jsonDecode(words) as Map<String, Object?>));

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
    // A phone's reader: 分享 is the share sheet's (on a computer it is 分享外链's: desk_reader_page_test.dart).
    final savedCaps = caps;
    caps = PlatformCaps.forOs('ios');
    addTearDown(() => caps = savedCaps);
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
      'raise': hex(tokens.float.first), 'link': hex(tokens.accent), 'warn': hex(tokens.warn), 'scheme': 'dark',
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

  group('a document that is followed', () {
    late _Live live;
    setUp(() => live = _Live());

    Future<File> openLive(WidgetTester t, String text, {String? stale, Beside? beside, bool followed = true}) async {
      final f = File('$dir/a.md')..writeAsStringSync(text);
      await open(t, ViewFile(
          path: f.path, source: '/w/docs/a.md', device: '111', deviceName: 'mini', staleLine: stale, beside: beside,
          live: followed ? live : null));
      return f;
    }

    Map<String, dynamic> now(File f, {bool fresh = true}) =>
        {'state': 'live', 'at': DateTime.now().millisecondsSinceEpoch, 'path': f.path, 'fresh': fresh, 'git': false};

    testWidgets('a file without live is as it was', (t) async {
      await openLive(t, '# a', stale: '这是 12月9日 10:00 取的', followed: false);
      expect(find.byKey(DocAction.refresh.key), findsNothing);
      expect(find.byKey(const Key('doc-live')), findsNothing);
      expect(find.text('这是 12月9日 10:00 取的'), findsOneWidget);
      expect(made.single.keys, unorderedEquals(['id', 'path', 'doc', 'theme']));
    });

    testWidgets('where the component is off there is 「刷新」 and nothing else is different', (t) async {
      await openLive(t, '# a', stale: '这是 12月9日 10:00 取的');
      live.bus.add({'state': 'still', 'why': 'off'});
      await t.pumpAndSettle();
      expect(find.byKey(const Key('doc-live')), findsNothing);
      expect(find.text('这是 12月9日 10:00 取的'), findsOneWidget);
      expect(made.single.keys, unorderedEquals(['id', 'path', 'doc', 'theme']));
      final refresh = find.byKey(DocAction.refresh.key);
      expect(t.getTopLeft(refresh).dx, lessThan(t.getTopLeft(find.byKey(DocAction.share.key)).dx));
      await t.tap(refresh);
      await t.pump();
      expect(live.refreshes, 1);
      expect(t.widget<IconButton>(refresh).onPressed, isNull, reason: 'grey until there is an answer');
      live.bus.add({'state': 'still', 'why': 'off', 'path': '$dir/a.md', 'fresh': false});
      await t.pumpAndSettle();
      expect(t.widget<IconButton>(refresh).onPressed, isNotNull);
      expect(find.text('这是 12月9日 10:00 取的'), findsNothing, reason: 'it was got just now');
    });

    testWidgets('a refresh that failed says from when the copy is', (t) async {
      await openLive(t, '# a');
      live.bus.add({'state': 'still', 'why': 'off'});
      await t.pump();
      expect(find.textContaining('取的'), findsNothing);
      await t.tap(find.byKey(DocAction.refresh.key));
      live.bus.add({'state': 'still', 'why': 'off'});
      await t.pumpAndSettle();
      expect(find.textContaining('取的'), findsOneWidget);
    });

    testWidgets('how it stands takes the place of the note about the copy', (t) async {
      final f = await openLive(t, '# a', stale: '这是 12月9日 10:00 取的');
      live.bus.add(now(f, fresh: false));
      await t.pumpAndSettle();
      expect(find.byKey(const Key('doc-live')), findsOneWidget);
      expect(find.textContaining('在 mini 上'), findsOneWidget);
      expect(find.text('这是 12月9日 10:00 取的'), findsNothing);
      expect(ch.updates, isEmpty, reason: 'the page shows it already');
    });

    testWidgets('a change goes to the page', (t) async {
      final f = await openLive(t, '# a\n旧');
      final view = t.element(find.byKey(const Key('web')));
      f.writeAsStringSync('# a\n新');
      live.bus.add(now(f));
      await t.pumpAndSettle();
      expect(find.byKey(const Key('doc-live')), findsOneWidget);
      expect(t.element(find.byKey(const Key('web'))), same(view), reason: 'the line above it does not make it anew');
      final (to, doc, words) = ch.updates.single;
      expect(to, id());
      expect(doc, {...docOf(made.single), 'text': '# a\n新'});
      expect(words, {
        'below': {'one': '下面改了 1 处', 'many': '下面改了 {n} 处'},
        'above': {'one': '上面改了 1 处', 'many': '上面改了 {n} 处'},
      });
      expect(made, hasLength(1), reason: 'the view is not made again');
    });

    testWidgets('a change before the view is there is not lost', (t) async {
      late VoidCallback up;
      readerView = (params, created) {
        made.add(params);
        up = created;
        return const SizedBox.expand();
      };
      final f = await openLive(t, '旧');
      f.writeAsStringSync('新');
      live.bus.add(now(f));
      await t.pump();
      expect(ch.updates, isEmpty);
      up();
      expect(ch.updates.single.$2['text'], '新');
    });

    testWidgets('the outline button comes with the second heading', (t) async {
      final f = await openLive(t, '# 一');
      expect(find.byKey(DocAction.outline.key), findsNothing);
      f.writeAsStringSync('# 一\n\n## 二');
      live.bus.add(now(f));
      await t.pumpAndSettle();
      expect(find.byKey(DocAction.outline.key), findsOneWidget);
    });

    testWidgets('its card and outline are said to be older', (t) async {
      final card = File('$dir/c.card.md')..writeAsStringSync('**结论**');
      final toc = File('$dir/t.toc.md')..writeAsStringSync('- [一](#一)');
      for (final x in [card, toc]) {
        x.setLastModifiedSync(DateTime.now().add(const Duration(hours: 1)));
      }
      final f = await openLive(t, '# x', beside: _Beside(card: card.path, toc: toc.path));
      for (final x in [card, toc]) {
        expect((ch.states.last.$2[x == card ? 'card' : 'toc'] as Map)['old'], false);
      }
      f.writeAsStringSync('# y');
      live.bus.add(now(f));
      await t.pumpAndSettle();
      expect((ch.states.last.$2['card'] as Map)['old'], true);
      expect((ch.states.last.$2['toc'] as Map)['old'], true);
    });

    testWidgets('a page that fails gives way and is not updated again', (t) async {
      final f = await openLive(t, '# a');
      ch.bus.add(ReaderFailed(id()));
      await t.pumpAndSettle();
      expect(find.byType(ViewerPage), findsOneWidget);
      expect(live.left, isTrue);
      live.bus.add(now(f));
      await t.pumpAndSettle();
      expect(ch.updates, isEmpty);
    });

    testWidgets('the one that takes over does not call a new copy an old one', (t) async {
      final f = await openLive(t, '# a', stale: '这是 1月1日 00:00 取的');
      f.writeAsStringSync('# b');
      live.bus.add(now(f));
      await t.pumpAndSettle();
      ch.bus.add(ReaderFailed(id()));
      await t.pumpAndSettle();
      expect(find.byType(ViewerPage), findsOneWidget);
      expect(find.text('这是 1月1日 00:00 取的'), findsNothing);
      expect(find.textContaining('取的'), findsOneWidget, reason: 'and it is not kept up to date any more');
    });

    testWidgets('leaving the page stops the watch', (t) async {
      await openLive(t, '# a');
      expect(live.left, isFalse);
      await t.tap(find.byKey(DocAction.back.key));
      await t.pumpAndSettle();
      expect(live.left, isTrue);
    });
  });

  // Live documents step 2 (spec §12): what can be done besides reading.
  group('a document that can be written in', () {
    late _Desk live;
    late _DeskChannel page;
    late File f;
    setUp(() {
      live = _Desk();
      ch = page = _DeskChannel();
    });

    /// Opens it, live at version r1, on a phone's screen [wide]; [more] is what its device says of it, if anything.
    Future<void> openDesk(WidgetTester t, {String text = '# 标题\n先换缓存。', DocMore? more = const DocMore(write: true, noteRev: 'n1'), Beside? beside, double wide = 390, Locale? locale}) async {
      t.view.physicalSize = Size(wide * 3, 844 * 3);
      t.view.devicePixelRatio = 3;
      addTearDown(t.view.reset);
      live.desk.answers.putIfAbsent('notes', () => {'items': <Object?>[]});
      f = File('$dir/a.md')..writeAsStringSync(text);
      final v = ViewFile(path: f.path, source: '/w/docs/a.md', device: '111', deviceName: 'mini', live: live, beside: beside);
      if (locale == null) {
        await open(t, v);
      } else {
        await t.pumpWidget(const SizedBox());
        await t.pumpWidget(MaterialApp(
          theme: themeDataFor(RappTheme.matrix),
          locale: locale,
          supportedLocales: const [Locale('en'), Locale('zh'), Locale('ja')],
          localizationsDelegates: l10nDelegates,
          home: Builder(builder: (c) => TextButton(onPressed: () => openView(c, v, channel: ch), child: const Text('open'))),
        ));
        await t.pumpAndSettle();
        await t.tap(find.text('open'));
        await t.pumpAndSettle();
      }
      live.bus.add({'state': 'live', 'at': DateTime.now().millisecondsSinceEpoch, 'path': f.path, 'fresh': false, 'git': false, 'rev': 'r1'});
      if (more != null) live.desk.bus.add(more);
      await t.pumpAndSettle();
    }

    Map<String, dynamic> picked({String quote = '先换缓存', String old = '先换缓存。', bool long = false}) => {
          'quote': quote, 'heading': '标题', 'before': 'b', 'after': 'a', //
          'para': {'old': old, 'before': 'pb\n\n', 'after': '\n\npa', if (long) 'long': true},
        };
    Future<void> pick(WidgetTester t, String act, Map<String, dynamic> p) async {
      page.bus.add(ReaderPicked(id(), act, p));
      await t.pumpAndSettle();
    }

    const place = {'quote': '先换缓存', 'heading': '标题', 'before': 'b', 'after': 'a'};
    final box = find.byKey(const Key('doc-write-text')), save = find.byKey(const Key('doc-write-save'));
    Finder line(String id) => find.byKey(Key('doc-line-$id'));

    testWidgets('without a desk it is as it was', (t) async {
      await openDesk(t, more: null);
      expect(find.byKey(DocAction.share.key), findsOneWidget);
      expect(find.byKey(DocAction.notes.key), findsNothing);
      expect(find.byKey(DocAction.more.key), findsNothing);
      expect(page.menus, isEmpty);
      expect(page.notes, isEmpty);
      expect(live.desk.reads, isEmpty);
      // One that can be read only, as in step 1, hears of none either.
      live.bus.add({'state': 'still', 'why': 'off'});
      await t.pumpAndSettle();
      expect(find.byKey(DocAction.notes.key), findsNothing);
    });

    testWidgets('read-only it has notes and versions but no menu', (t) async {
      await openDesk(t, more: const DocMore(why: 'off', noteRev: 'n1'));
      expect(page.menus, isEmpty);
      expect(find.byKey(DocAction.notes.key), findsOneWidget);
      expect(line('why'), findsNothing, reason: 'its device has writing off: as in step 1, nothing is said');
      await t.tap(find.byKey(DocAction.more.key));
      await t.pumpAndSettle();
      expect(find.byKey(const Key('doc-menu-versions')), findsOneWidget);
      expect(find.byKey(const Key('doc-menu-share')), findsOneWidget);
      expect(find.byKey(const Key('doc-menu-ask-card')), findsNothing);
    });

    testWidgets('the menu over a selection comes and goes with the right to write', (t) async {
      await openDesk(t);
      expect(page.menu, ['批注', '高亮', '改这一段']);
      expect([for (final i in page.menus.single) i.act], ['note', 'mark', 'edit']);
      live.desk.bus.add(const DocMore(write: true, noteRev: 'n1', waiting: 1));
      await t.pumpAndSettle();
      expect(page.menus, hasLength(1), reason: 'it is the same one');
      live.desk.bus.add(const DocMore(why: 'off', noteRev: 'n1'));
      await t.pumpAndSettle();
      expect(page.menu, isEmpty);
    });

    testWidgets('switched off on its device it is as it was, but for what is still here', (t) async {
      live.desk.answers['notes'] = {'items': [{'key': 'k', 'kind': 'note', 'quote': 'q', 'text': 't'}]};
      await openDesk(t, more: const DocMore(write: true, noteRev: 'n1', waiting: 2));
      // What the hub says first, each time.
      live.desk.bus.add(const DocMore(write: true, noteRev: 'n1', waiting: 2));
      live.bus.add({'state': 'still', 'why': 'off'});
      await t.pumpAndSettle();
      expect(page.menu, isEmpty);
      expect(page.notes.last.$1, isEmpty);
      expect(find.byKey(DocAction.notes.key), findsNothing);
      expect(find.byKey(DocAction.share.key), findsOneWidget);
      expect(find.text('mini 关了修改。你写的都留在手机上'), findsOneWidget);
      // One more is counted, and it is still off.
      live.desk.bus.add(const DocMore(waiting: 3));
      await t.pumpAndSettle();
      expect(find.byKey(DocAction.notes.key), findsNothing);
      live.bus.add({'state': 'still', 'why': 'login'});
      await t.pumpAndSettle();
      expect(find.text('已保存在手机上，3 处还没送出去'), findsOneWidget);
      live.desk.bus.add(const DocMore(write: true, noteRev: 'n1'));
      live.bus.add({'state': 'live', 'at': 1, 'path': f.path, 'fresh': false, 'git': false, 'rev': 'r1'});
      await t.pumpAndSettle();
      expect(page.menu, hasLength(3));
      await t.pump(const Duration(seconds: 5));
    });

    testWidgets('a note on what was picked', (t) async {
      await openDesk(t);
      await pick(t, 'note', picked());
      await t.enterText(box, '能不能再拆小');
      await t.tap(find.byKey(const Key('doc-note-ask')));
      await t.pump();
      await t.tap(save);
      await t.pumpAndSettle();
      expect(live.desk.act, {
        'kind': 'note', 'act': {'do': 'add', 'kind': 'question', ...place, 'text': '能不能再拆小'}, //
      });
      expect(live.desk.sent.single.$2, 'r1');
    });

    testWidgets('a paragraph anew', (t) async {
      await openDesk(t);
      await pick(t, 'edit', picked());
      expect(t.widget<TextField>(box).controller!.text, '先换缓存。');
      await t.enterText(box, '先换缓存，观察一天。');
      await t.pump();
      await t.tap(save);
      await t.pumpAndSettle();
      expect(live.desk.act, {
        'kind': 'edit', 'edit': {'heading': '标题', 'old': '先换缓存。', 'new': '先换缓存，观察一天。', 'before': 'pb\n\n', 'after': '\n\npa'}, //
      }, reason: 'with the line ends around it, by which the hub knows a whole paragraph');
    });

    testWidgets('an edit is on the version the paragraph was picked in, whatever comes meanwhile', (t) async {
      await openDesk(t);
      await pick(t, 'edit', picked());
      f.writeAsStringSync('# 标题\n别人写的。');
      live.bus.add({'state': 'live', 'at': DateTime.now().millisecondsSinceEpoch, 'path': f.path, 'fresh': true, 'git': false, 'rev': 'r2'});
      await t.pumpAndSettle();
      await t.enterText(box, '我写的。');
      await t.pump();
      await t.tap(save);
      await t.pumpAndSettle();
      expect(live.desk.sent.single.$2, 'r1');
    });

    testWidgets('what was being written is still there when the app closes the sheet', (t) async {
      await openDesk(t);
      await pick(t, 'edit', picked());
      await t.enterText(box, '写了一半');
      await t.pump();
      // As a phone does that is unfolded (phone/form.dart).
      Navigator.of(t.element(box)).popUntil((r) => r.isFirst);
      await t.pumpAndSettle();
      expect(box, findsNothing);
      await openDesk(t);
      expect(find.text('有一段还没写完，点开接着写'), findsOneWidget);
      // Its words are nowhere else: they can be got at whatever became of the document.
      for (final why in ['gone', 'ended', 'off']) {
        live.bus.add({'state': 'still', 'why': why});
        await t.pumpAndSettle();
        expect(line('draft'), findsOneWidget, reason: why);
      }
      live.bus.add({'state': 'live', 'at': 1, 'path': f.path, 'fresh': false, 'git': false, 'rev': 'r1'});
      await t.pumpAndSettle();
      await t.tap(line('draft'));
      await t.pumpAndSettle();
      expect(t.widget<TextField>(box).controller!.text, '写了一半');
      await t.tap(save);
      await t.pumpAndSettle();
      expect((live.desk.act['edit'] as Map)['new'], '写了一半');
      expect((live.desk.act['edit'] as Map)['old'], '先换缓存。');
      expect(line('draft'), findsNothing);
      // One that was given up is not kept.
      await pick(t, 'note', picked());
      await t.enterText(box, 'x');
      await t.tap(find.byKey(const Key('doc-write-cancel')));
      await t.pumpAndSettle();
      await t.tap(find.byKey(const Key('quit-ok')));
      await t.pumpAndSettle();
      expect(line('draft'), findsNothing);
    });

    testWidgets('opened offline, the notes come once its device is there', (t) async {
      await openDesk(t, more: null);
      live.desk.answers.remove('notes');
      live.desk.bus.add(const DocMore(write: true, noteRev: 'n1'));
      live.bus.add({'state': 'away', 'why': 'offline'});
      await t.pumpAndSettle();
      expect(page.notes, isEmpty);
      live.desk.answers['notes'] = {'items': [{'key': 'k', 'kind': 'note', 'quote': 'q', 'text': 't'}]};
      live.bus.add({'state': 'live', 'at': 1, 'path': f.path, 'fresh': false, 'git': false, 'rev': 'r1'});
      await t.pumpAndSettle();
      expect(page.notes.last.$1, hasLength(1));
    });

    testWidgets('one that both sides changed is not said to be saved, whichever is told first', (t) async {
      await openDesk(t);
      for (final events in const [
        [DocMore(write: true, waiting: 1), DocMore(write: true), DocMore(write: true, conflicts: 1)],
        [DocMore(write: true, conflicts: 1, waiting: 1), DocMore(write: true, conflicts: 2, waiting: 1), DocMore(write: true, conflicts: 2)],
      ]) {
        events.forEach(live.desk.bus.add);
        await t.pumpAndSettle();
        expect(line('conflicts'), findsOneWidget);
        expect(line('saved'), findsNothing);
      }
    });

    testWidgets('of a device with an older rApp it is said so', (t) async {
      await openDesk(t, more: const DocMore(waiting: 1));
      live.bus.add({'state': 'still', 'why': 'old'});
      await t.pumpAndSettle();
      expect(find.text('mini 的 rApp 要升级'), findsOneWidget);
      expect(find.text('mini 关了修改。你写的都留在手机上'), findsNothing);
    });

    testWidgets('a highlight is one tap', (t) async {
      await openDesk(t);
      await pick(t, 'mark', picked());
      expect(live.desk.act, {'kind': 'note', 'act': {'do': 'add', 'kind': 'mark', ...place}});
    });

    testWidgets('what cannot be done with it is said, and nothing is sent', (t) async {
      await openDesk(t);
      for (final (act, p, said) in [
        ('note', <String, dynamic>{}, '这里的字批注不了，选旁边的一句'),
        ('mark', picked(quote: 'a^b'), '这里不能高亮，可以写批注'),
        ('note', picked(quote: '字' * 1001), '一次最多选 1000 个字'),
        ('edit', picked(long: true), '这一段太长，不能在这里改'),
        ('edit', picked(old: '字' * 6000), '这一段太长，不能在这里改'),
      ]) {
        await pick(t, act, p);
        expect(find.text(said), findsOneWidget, reason: said);
        ScaffoldMessenger.of(t.element(find.byKey(const Key('web')))).clearSnackBars();
        await t.pumpAndSettle();
      }
      live.desk.refuses = 'queue_full';
      await pick(t, 'mark', picked());
      expect(find.text('没送出去的太多了，先连上网'), findsOneWidget);
      expect(box, findsNothing);
      expect(live.desk.sent, isEmpty);
    });

    testWidgets('what is not sent yet is on the page, and the document itself again after that', (t) async {
      await openDesk(t);
      final view = File('$dir/view.md')..writeAsStringSync('# 标题\n我改的。');
      live.desk.bus.add(DocMore(write: true, noteRev: 'n1', view: view.path, waiting: 1));
      await t.pumpAndSettle();
      expect(page.updates.single.$2['text'], '# 标题\n我改的。');
      expect(find.text('已保存在手机上，1 处还没送出去'), findsOneWidget);
      // The view stands above a fresh copy too, until the hub gives another.
      f.writeAsStringSync('# 标题\n先换缓存。\n\n新的一段');
      live.bus.add({'state': 'live', 'at': DateTime.now().millisecondsSinceEpoch, 'path': f.path, 'fresh': true, 'git': false, 'rev': 'r2'});
      await t.pumpAndSettle();
      expect(page.updates.last.$2['text'], '# 标题\n我改的。');
      view.deleteSync();
      live.desk.bus.add(const DocMore(write: true, noteRev: 'n1'));
      await t.pumpAndSettle();
      expect(page.updates.last.$2['text'], '# 标题\n先换缓存。\n\n新的一段');
      expect(find.text('已写进 mini'), findsOneWidget);
      await t.pump(const Duration(seconds: 5));
      expect(find.text('已写进 mini'), findsNothing);
    });

    testWidgets('its notes are on the page, and how many are open on the button', (t) async {
      live.desk.answers['notes'] = {'items': [
        {'key': 'k1', 'kind': 'question', 'quote': 'q', 'text': 't', 'status': 'open', 'state': 'ok'},
        {'key': 'k2', 'kind': 'question', 'quote': 'q', 'text': 't', 'status': 'answered', 'state': 'ok', 'answer': {'text': 'x'}},
      ]};
      await openDesk(t);
      expect([for (final n in page.notes.single.$1) (n! as Map)['key']], ['k1', 'k2']);
      expect(page.notes.single.$2, {'answered': '已回答', 'open': '等回答'});
      expect([for (final n in page.notes.single.$1) (n! as Map)['says']], ['等回答', '已回答']);
      expect(find.descendant(of: find.byKey(const Key('doc-bar')), matching: find.text('1')), findsOneWidget);
      live.desk.bus.add(const DocMore(write: true, noteRev: 'n2'));
      await t.pumpAndSettle();
      expect(live.desk.reads, ['notes', 'notes']);
      expect(page.notes, hasLength(1), reason: 'they are the same');
    });

    testWidgets('from the list to its place on the page', (t) async {
      live.desk.answers['notes'] = {'items': [{'key': 'k1', 'kind': 'note', 'quote': 'q', 'text': 'my note', 'state': 'ok'}]};
      await openDesk(t);
      for (final there in [true, false]) {
        page.there = there;
        await t.tap(find.byKey(DocAction.notes.key));
        await t.pumpAndSettle();
        await t.tap(find.byKey(const Key('doc-note-go-k1')));
        await t.pumpAndSettle();
        expect(find.text('这一页上找不到那句话'), there ? findsNothing : findsOneWidget);
      }
      expect(page.went, ['k1', 'k1']);
    });

    testWidgets('a note whose words are gone is put on others', (t) async {
      live.desk.answers['notes'] = {'items': [{'key': 'k1', 'kind': 'note', 'quote': 'q', 'text': 'my note', 'state': 'dangling'}]};
      await openDesk(t);
      Future<void> hang() async {
        await t.tap(find.byKey(DocAction.notes.key));
        await t.pumpAndSettle();
        await t.tap(find.byKey(const Key('doc-note-hang-k1')));
        await t.pumpAndSettle();
      }

      await hang();
      expect(find.text('选中这条批注说的那句话'), findsOneWidget);
      expect(page.menu, ['挂到这里']);
      await t.tap(find.byKey(const Key('doc-hang-cancel')));
      await t.pumpAndSettle();
      expect(page.menu, hasLength(3));
      await hang();
      await pick(t, 'note', picked());
      expect(live.desk.act, {'kind': 'note', 'act': {'do': 'hang', 'key': 'k1', ...place}});
      expect(find.byKey(const Key('doc-hang')), findsNothing);
      expect(page.menu, hasLength(3));
    });

    testWidgets('offline it still saves', (t) async {
      await openDesk(t);
      live.bus.add({'state': 'away', 'why': 'offline'});
      await t.pumpAndSettle();
      expect(page.menu, hasLength(3), reason: 'as its device said last');
      await pick(t, 'mark', picked());
      expect(live.desk.sent, hasLength(1));
    });

    testWidgets('it all fits on a narrow phone', (t) async {
      await openDesk(t, text: '# 一\n\n## 二', beside: _Beside(card: (File('$dir/c.md')..writeAsStringSync('x')).path), wide: 320);
      live.bus.add({'state': 'late'});
      await t.pumpAndSettle();
      expect(t.takeException(), isNull);
      for (final a in [DocAction.outline, DocAction.card, DocAction.notes, DocAction.more, DocAction.done]) {
        expect(find.byKey(a.key), findsOneWidget, reason: a.name);
      }
      await t.tap(find.byKey(DocAction.more.key));
      await t.pumpAndSettle();
      await t.tap(find.byKey(const Key('doc-menu-refresh')));
      await t.pump();
      expect(live.refreshes, 1);
      live.bus.add({'state': 'late'});
      await t.pumpAndSettle();
    });

    testWidgets('the lines lead to what they are about', (t) async {
      live.desk.answers['asks'] = {'conflicts': <Object?>[], 'covered': <Object?>[]};
      await openDesk(t, more: const DocMore(write: true, noteRev: 'n1', conflicts: 1, covered: 1, waiting: 1, stuck: 1));
      for (final (id, title) in [('conflicts', '选留哪一份'), ('covered', '选留哪一份'), ('stuck', '还没送出去的'), ('waiting', '还没送出去的')]) {
        await t.tap(line(id));
        await t.pumpAndSettle();
        expect(find.text(title), findsOneWidget, reason: id);
        await t.pageBack();
        await t.pumpAndSettle();
      }
      expect(t.getTopLeft(line('conflicts')).dy, lessThan(t.getTopLeft(line('waiting')).dy));
    });

    testWidgets('stuck changes are in sight also while the device does not follow the document', (t) async {
      await openDesk(t);
      live.desk.bus.add(const DocMore(write: true, stuck: 1));
      live.bus.add({'state': 'still', 'why': 'off'});
      await t.pumpAndSettle();
      expect(line('stuck'), findsOneWidget);
      expect(line('waiting'), findsNothing);
      await t.tap(line('stuck'));
      await t.pumpAndSettle();
      expect(find.text('还没送出去的'), findsOneWidget);
    });

    for (final why in ['ended', 'gone', 'too_big']) {
      testWidgets('nothing can be written where it would not get in ($why)', (t) async {
        await openDesk(t);
        expect(page.menu, isNotEmpty);
        live.bus.add({'state': 'still', 'why': why});
        await t.pumpAndSettle();
        expect(page.menu, isEmpty);
        // The document is there again.
        live.bus.add({'state': 'live', 'at': 1, 'path': f.path, 'fresh': false, 'git': false, 'rev': 'r1'});
        await t.pumpAndSettle();
        expect(page.menu, isNotEmpty);
      });
    }

    group('step 3: a section, or all of it, anew', () {
      const merges = DocMore(write: true, noteRev: 'n1', merge: true);
      Future<void> menu(WidgetTester t, String key) async {
        await t.tap(find.byKey(DocAction.more.key));
        await t.pumpAndSettle();
        await t.tap(find.byKey(Key(key)));
        await t.pumpAndSettle();
      }

      const section = {'heading': '标题', 'old': '# 标题\n先换缓存。', 'before': '', 'after': '\n\n## 二'};

      testWidgets('only a device that puts changes together has them in ⋯', (t) async {
        await openDesk(t);
        await t.tap(find.byKey(DocAction.more.key));
        await t.pumpAndSettle();
        expect(find.byKey(const Key('doc-menu-edit-section')), findsNothing);
        expect(find.byKey(const Key('doc-menu-edit-whole')), findsNothing);
        await t.tapAt(const Offset(5, 400));
        await t.pumpAndSettle();
        live.desk.bus.add(merges);
        await t.pumpAndSettle();
        await t.tap(find.byKey(DocAction.more.key));
        await t.pumpAndSettle();
        expect(find.text('改这一节'), findsOneWidget);
        expect(find.text('改整篇'), findsOneWidget);
        await t.tapAt(const Offset(5, 400));
        await t.pumpAndSettle();
        // Nor where it cannot be written.
        live.desk.bus.add(const DocMore(why: 'off', noteRev: 'n1', merge: true));
        await t.pumpAndSettle();
        await t.tap(find.byKey(DocAction.more.key));
        await t.pumpAndSettle();
        expect(find.byKey(const Key('doc-menu-edit-section')), findsNothing);
      });

      testWidgets('the menu over a selection stays as it was', (t) async {
        await openDesk(t, more: merges);
        expect(page.menu, ['批注', '高亮', '改这一段']);
      });

      testWidgets('all of it only when it fits without its notes', (t) async {
        // The old and the new go together: half of what an edit holds (doc_plain.dart).
        final big = '${'字' * (16 * 1024 ~/ 3 - 10)}{>>${'注' * 500}<<}';
        await openDesk(t, text: big, more: merges);
        await t.tap(find.byKey(DocAction.more.key));
        await t.pumpAndSettle();
        expect(find.byKey(const Key('doc-menu-edit-whole')), findsOneWidget, reason: 'the note is not counted');
        await t.tapAt(const Offset(5, 400));
        await t.pumpAndSettle();
        await openDesk(t, text: '字' * (16 * 1024 ~/ 3 + 1), more: merges);
        await t.tap(find.byKey(DocAction.more.key));
        await t.pumpAndSettle();
        expect(find.byKey(const Key('doc-menu-edit-whole')), findsNothing);
        expect(find.byKey(const Key('doc-menu-edit-section')), findsOneWidget);
      });

      testWidgets('a section: its source in the box, held while it is written, sent as an edit', (t) async {
        page.section = section;
        await openDesk(t, more: merges);
        await menu(t, 'doc-menu-edit-section');
        expect(page.sections, [false]);
        expect(find.text('改这一节'), findsOneWidget, reason: 'the sheet says what it is for');
        expect(t.widget<TextField>(box).controller!.text, '# 标题\n先换缓存。');
        const part = ('标题', '# 标题\n先换缓存。');
        held() => [for (final (p, off) in live.desk.holds) (p['heading'], p['old'], off)];
        expect(held(), [(part.$1, part.$2, false)]);
        await t.pump(const Duration(seconds: 10));
        await t.pump(const Duration(seconds: 10));
        expect(held(), [for (var i = 0; i < 3; i++) (part.$1, part.$2, false)], reason: 'said again every ten seconds');
        await t.enterText(box, '# 标题\n先换缓存，观察一天。');
        await t.pump();
        await t.tap(save);
        await t.pumpAndSettle();
        expect(live.desk.act, {
          'kind': 'edit', 'edit': {'heading': '标题', 'old': '# 标题\n先换缓存。', 'new': '# 标题\n先换缓存，观察一天。', 'before': '', 'after': '\n\n## 二'}, //
        });
        expect(live.desk.sent.single.$2, 'r1');
        expect(held().last, (part.$1, part.$2, true));
        await t.pump(const Duration(seconds: 30));
        expect(live.desk.holds, hasLength(4), reason: 'nothing is held any more');
      });

      testWidgets('all of it', (t) async {
        page.section = {'heading': '', 'old': '# 标题\n先换缓存。', 'before': '', 'after': ''};
        await openDesk(t, more: merges);
        await menu(t, 'doc-menu-edit-whole');
        expect(page.sections, [true]);
        expect(find.text('改整篇'), findsOneWidget);
        await t.enterText(box, '# 标题\n全改了。');
        await t.pump();
        await t.tap(save);
        await t.pumpAndSettle();
        expect(live.desk.act, {
          'kind': 'edit', 'edit': {'heading': '', 'old': '# 标题\n先换缓存。', 'new': '# 标题\n全改了。', 'before': '', 'after': ''}, //
        });
      });

      testWidgets('given up, or closed by the app, it is let go', (t) async {
        page.section = section;
        await openDesk(t, more: merges);
        await menu(t, 'doc-menu-edit-section');
        await t.tap(find.byKey(const Key('doc-write-cancel')));
        await t.pumpAndSettle();
        expect(live.desk.holds.map((h) => h.$2), [false, true]);
        await menu(t, 'doc-menu-edit-section');
        await t.enterText(box, '写了一半');
        await t.pump();
        Navigator.of(t.element(box)).popUntil((r) => r.isFirst);
        await t.pumpAndSettle();
        expect(live.desk.holds.map((h) => h.$2), [false, true, false, true]);
        expect(live.desk.sent, isEmpty);
      });

      testWidgets('leaving the page lets it go', (t) async {
        page.section = section;
        await openDesk(t, more: merges);
        await menu(t, 'doc-menu-edit-section');
        await t.pumpWidget(const SizedBox());
        await t.pumpAndSettle();
        expect(live.desk.holds.map((h) => h.$2), [false, true]);
      });

      testWidgets('a paragraph is held too, but only where its device knows of it', (t) async {
        await openDesk(t, more: merges);
        await pick(t, 'edit', picked());
        expect([for (final (p, off) in live.desk.holds) (p['heading'], p['old'], off)], [('标题', '先换缓存。', false)]);
        await t.tap(find.byKey(const Key('doc-write-cancel')));
        await t.pumpAndSettle();
        live.desk.holds.clear();
        live.desk.bus.add(const DocMore(write: true, noteRev: 'n1'));
        await t.pumpAndSettle();
        await pick(t, 'edit', picked());
        expect(live.desk.holds, isEmpty);
        await t.tap(find.byKey(const Key('doc-write-cancel')));
        await t.pumpAndSettle();
      });

      testWidgets('what cannot be written anew is said, and nothing is held', (t) async {
        await openDesk(t, more: merges);
        for (final (key, s, said) in [
          ('doc-menu-edit-whole', {'heading': '', 'old': '', 'before': '', 'after': '', 'long': true}, '太长了，不能整篇改，改一节吧'),
          ('doc-menu-edit-whole', {'heading': '', 'old': '字' * 6000, 'before': '', 'after': ''}, '太长了，不能整篇改，改一节吧'),
          ('doc-menu-edit-section', {'heading': 'h', 'old': '', 'before': '', 'after': '', 'long': true}, '这一节太长，不能在这里改'),
          ('doc-menu-edit-section', null, '这篇没有标题，没法按节改'),
          ('doc-menu-edit-whole', null, '现在改不了，过一会再试'),
        ]) {
          page.section = s;
          await menu(t, key);
          expect(find.text(said), findsOneWidget, reason: said);
          ScaffoldMessenger.of(t.element(find.byKey(const Key('web')))).clearSnackBars();
          await t.pumpAndSettle();
        }
        expect(box, findsNothing);
        expect(live.desk.holds, isEmpty);
      });

      testWidgets('two versions are compared on a reader page of their own, with the app\'s colours', (t) async {
        live.desk.answers['log'] = {'rows': [
          {'n': 3, 'rev': 'r3', 'at': 1, 'how': 'app', 'by': 'iPad'},
          {'n': 2, 'rev': 'r2', 'at': 1, 'how': 'app', 'by': 'iPad'},
        ]};
        final v = File('$dir/v2.md')..writeAsStringSync('# 标题\n旧的。');
        live.desk.answers['version'] = {'path': v.path};
        live.desk.answers['compare'] = {'parts': [{'do': 'same', 'b': 'x'}], 'sum': {'changed': 1}, 'who': <Object?>[]};
        await openDesk(t, more: merges);
        await menu(t, 'doc-menu-versions');
        await t.tap(find.byKey(const Key('doc-version-2')));
        await t.pumpAndSettle();
        await t.tap(find.byKey(const Key('doc-version-compare-now')));
        await t.pumpAndSettle();
        expect(live.desk.reads, contains('compare r2 '));
        final p = made.last;
        expect(p.keys, unorderedEquals(['id', 'path', 'compare', 'theme']), reason: 'no document: the page draws the two');
        expect(p['path'], f.path);
        expect(jsonDecode(p['compare']! as String), {'parts': [{'do': 'same', 'b': 'x'}], 'who': <Object?>[], 'words': {'unchanged': '没变的 {n} 段'}});
        expect(p['theme'], made.first['theme']);
        expect(find.text('改了 1 处'), findsOneWidget);
      });

      testWidgets('what was put back by itself is said, apart from what was written over, and leads to it', (t) async {
        live.desk.answers['asks'] = {'conflicts': <Object?>[], 'covered': <Object?>[]};
        await openDesk(t, more: const DocMore(write: true, noteRev: 'n1', merge: true, covered: 1, redone: 2));
        expect(find.text('你改的那句被盖掉了，要恢复吗？'), findsOneWidget);
        expect(find.descendant(of: line('redone'), matching: find.text('你改的那句被盖掉了，已经补回去了')), findsOneWidget);
        await t.tap(line('redone'));
        await t.pumpAndSettle();
        expect(find.text('选留哪一份'), findsOneWidget);
      });

      testWidgets('who else is writing, after what both changed and what was written over, until its time is past', (t) async {
        live.desk.answers['asks'] = {'conflicts': <Object?>[], 'covered': <Object?>[]};
        final now = clock.now().millisecondsSinceEpoch;
        await openDesk(t, more: DocMore(write: true, noteRev: 'n1', merge: true, conflicts: 1, covered: 1, waiting: 1, held: [
          (heading: '2. 上线步骤', by: 'iPad', until: now + 20000),
          (heading: '', by: 'Pixel', until: now + 40000),
          (heading: '3. 收尾', by: 'Old', until: now - 1),
          (heading: '3. 收尾', by: 'My phone', until: now + 40000),
        ]));
        expect(find.text('iPad 正在改「2. 上线步骤」'), findsOneWidget);
        expect(find.text('Pixel 正在改整篇'), findsOneWidget);
        expect(find.textContaining('Old'), findsNothing);
        expect(find.textContaining('My phone'), findsNothing, reason: 'this phone is not another one');
        final held = find.text('iPad 正在改「2. 上线步骤」');
        expect(t.getTopLeft(held).dy, greaterThan(t.getTopLeft(line('covered')).dy));
        expect(t.getTopLeft(held).dy, greaterThan(t.getTopLeft(line('conflicts')).dy));
        await t.pump(const Duration(seconds: 21));
        expect(find.text('iPad 正在改「2. 上线步骤」'), findsNothing);
        expect(find.text('Pixel 正在改整篇'), findsOneWidget);
        await t.pump(const Duration(seconds: 20));
        expect(find.text('Pixel 正在改整篇'), findsNothing);
      });
    });

    // The sentences of spec §12.4, whole.
    const said = {
      'en': [
        'Saved on this phone. 2 not sent yet.', 'Saved to mini', 'Editing is off on mini. Your changes stay here.', '2 could not be sent',
        '1 paragraph was changed on both sides. Tap to choose.', '2 paragraphs were changed on both sides. Tap to choose.',
        'Your edit was overwritten. Restore it?', 'This file is source material and is read-only', "This file can't be edited from here",
        'This file is set to read-only',
      ],
      'zh': [
        '已保存在手机上，2 处还没送出去', '已写进 mini', 'mini 关了修改。你写的都留在手机上', '有 2 处送不出去',
        '有 1 处两边都改了，点开选', '有 2 处两边都改了，点开选', '你改的那句被盖掉了，要恢复吗？', '这篇是原始资料，只能看', '这篇不能在这里改',
        '这篇设成了只读，不能改',
      ],
      'ja': [
        'このスマートフォンに保存しました。未送信 2 件', 'mini に保存しました', 'mini では編集がオフです。変更はこのスマートフォンに残ります', '2 件を送信できませんでした',
        '1 か所が両方で変更されました。タップして選んでください', '2 か所が両方で変更されました。タップして選んでください',
        'あなたの変更が上書きされました。元に戻しますか？', 'このファイルは元の資料なので、見るだけです', 'このファイルはここでは編集できません',
        'このファイルは読み取り専用に設定されています',
      ],
    };
    for (final MapEntry(key: lang, value: words) in said.entries) {
      testWidgets('each line of 12.4 ($lang)', (t) async {
        live.desk.answers['asks'] = <String, dynamic>{};
        await openDesk(t, locale: Locale(lang));
        for (final (i, more) in const [
          DocMore(write: true, waiting: 2),
          DocMore(write: true),
          DocMore(why: 'off', waiting: 2),
          DocMore(write: true, stuck: 2),
          DocMore(write: true, conflicts: 1),
          DocMore(write: true, conflicts: 2),
          DocMore(write: true, covered: 1),
          DocMore(why: 'vault'),
          DocMore(why: 'link'),
          DocMore(why: 'readonly'),
        ].indexed) {
          live.desk.bus.add(more);
          await t.pumpAndSettle();
          expect(find.text(words[i]), findsOneWidget, reason: words[i]);
        }
        await t.pump(const Duration(seconds: 5));
      });
    }
  });

  // Live documents step 3 (spec §11.1, §11.4, §12.3): another computer keeps it.
  group('another computer keeps it', () {
    late _Moving live;
    late File f;
    final opened = <(String, String)>[];
    setUp(() {
      live = _Moving();
      ch = _DeskChannel();
      opened.clear();
      openLiveDocAt = (c, device, addr) {
        opened.add((device, addr));
        return true;
      };
    });
    tearDown(() => openLiveDocAt = null);

    Future<void> openIt(WidgetTester t, {DocMore more = const DocMore(write: true, noteRev: 'n1', merge: true)}) async {
      t.view.physicalSize = const Size(390 * 3, 844 * 3);
      t.view.devicePixelRatio = 3;
      addTearDown(t.view.reset);
      live.desk.answers.putIfAbsent('notes', () => {'items': <Object?>[]});
      f = File('$dir/a.md')..writeAsStringSync('# 标题\n先换缓存。');
      await open(t, ViewFile(path: f.path, source: '/w/docs/a.md', device: '111', deviceName: 'mini', live: live));
      live.bus.add({'state': 'live', 'at': DateTime.now().millisecondsSinceEpoch, 'path': f.path, 'fresh': false, 'git': false, 'rev': 'r1'});
      live.desk.bus.add(more);
      await t.pumpAndSettle();
    }

    Finder useOther() => find.byKey(const Key('doc-use-other'));

    testWidgets('only while its computer is offline, and only one that puts changes together', (t) async {
      await openIt(t);
      expect(useOther(), findsNothing, reason: 'it is there');
      live.bus.add({'state': 'away', 'why': 'offline'});
      await t.pumpAndSettle();
      expect(useOther(), findsOneWidget);
      expect(find.text('换一台为主'), findsOneWidget);
      live.bus.add({'state': 'away', 'why': 'no_net'});
      await t.pumpAndSettle();
      expect(useOther(), findsNothing, reason: 'without a network no other one is there either');
      live.bus.add({'state': 'away', 'why': 'offline'});
      live.desk.bus.add(const DocMore(write: true, noteRev: 'n1'));
      await t.pumpAndSettle();
      expect(useOther(), findsNothing, reason: 'one of step 2');
      live.desk.bus.add(const DocMore(write: true, noteRev: 'n1', merge: true, moved: (device: '222', name: 'MacBook Air', at: 1)));
      await t.pumpAndSettle();
      expect(useOther(), findsNothing, reason: 'moved already');
      openLiveDocAt = null;
      live.desk.bus.add(const DocMore(write: true, noteRev: 'n2', merge: true));
      await t.pumpAndSettle();
      expect(useOther(), findsNothing, reason: 'nothing here could open another one');
    });

    testWidgets('switched to another, this page gives way to that one', (t) async {
      live.there = {
        'ok': true, 'home': {'vault': 'v'}, 'unsent': 0,
        'there': [{'id': '222', 'name': 'MacBook Air', 'path': '/e/a.md', 'at': 1}],
      };
      await openIt(t);
      live.bus.add({'state': 'away', 'why': 'offline'});
      await t.pumpAndSettle();
      await t.tap(useOther());
      await t.pumpAndSettle();
      await t.tap(find.byKey(const Key('doc-make-main-222')));
      await t.pumpAndSettle();
      expect(find.text('mini 上线后，它那里新改的不会自动过来，要等它同步。换吗？'), findsOneWidget);
      await t.tap(find.byKey(const Key('doc-switch-yes')));
      await t.pumpAndSettle();
      expect(live.switches, [('222', '/e/a.md')]);
      expect(opened, [('222', 'rapp://222/term:pty:none/e/a.md')]);
      expect(find.byType(ReaderPage), findsNothing);
      expect(live.left, isTrue);
    });

    testWidgets('a change that was put together with others is said so', (t) async {
      await openIt(t);
      live.desk.bus.add(const DocMore(write: true, noteRev: 'n1', merge: true, waiting: 1));
      await t.pumpAndSettle();
      live.desk.bus.add(DocMore.fromJson({'more': {'write': true, 'note_rev': 'n1', 'merge': true}, 'out': {'waiting': 0, 'stuck': 0, 'merged': true}}));
      await t.pumpAndSettle();
      expect(find.text('已写进 mini，和别人的改动合在一起了'), findsOneWidget);
      expect(find.text('已写进 mini'), findsNothing);
    });

    testWidgets('a page over it goes too when it is kept elsewhere now', (t) async {
      await openIt(t);
      final nav = Navigator.of(t.element(find.byType(ReaderPage)));
      unawaited(nav.push(MaterialPageRoute<void>(builder: (_) => const Scaffold(body: Text('over it')))));
      await t.pumpAndSettle();
      live.moving.add((id: '222', name: 'MacBook Air', addr: 'rapp://222/term:pty:none/e/a.md'));
      await t.pumpAndSettle();
      expect(find.text('over it'), findsNothing);
      expect(find.byType(ReaderPage), findsNothing);
      expect(opened, [('222', 'rapp://222/term:pty:none/e/a.md')]);
    });

    testWidgets('one that cannot be opened there is said, and this page stays', (t) async {
      openLiveDocAt = (c, device, addr) => false;
      await openIt(t);
      live.moving.add((id: '222', name: 'MacBook Air', addr: 'rapp://222/term:pty:none/e/a.md'));
      await t.pumpAndSettle();
      expect(find.byType(ReaderPage), findsOneWidget);
      expect(find.text('这篇现在以 MacBook Air 为主'), findsOneWidget);
    });

    testWidgets('opened where it was, it goes where it is now', (t) async {
      await openIt(t);
      live.moving.add((id: '222', name: 'MacBook Air', addr: 'rapp://222/term:pty:none/e/a.md'));
      await t.pumpAndSettle();
      expect(opened, [('222', 'rapp://222/term:pty:none/e/a.md')]);
      expect(find.byType(ReaderPage), findsNothing);
    });

    testWidgets('kept here since a switch: what is new there opens with a tap', (t) async {
      live.back = {'ok': true, 'name': 'mini', 'sum': {'changed': 1}, 'parts': [{'do': 'changed', 'heading': '标题', 'a': 'x', 'b': 'y'}]};
      await openIt(t, more: const DocMore(write: true, noteRev: 'n1', merge: true, switched: (id: '333', name: 'iMac', addr: 'rapp://333/k/a.md', at: 1, behind: 1)));
      expect(find.textContaining('为主（'), findsOneWidget);
      await t.tap(find.text('iMac 上还有 1 处是换走以后改的'));
      await t.pumpAndSettle();
      expect(find.byKey(const Key('doc-bring-0')), findsOneWidget);
    });
  });
}

/// One that can be written in.
class _Desk extends _Live implements DeskSource {
  @override
  final FakeDesk desk = FakeDesk();
}

class _DeskChannel extends _Channel {
  final menus = <List<({String act, String label})>>[];
  final notes = <(List<Object?>, Map<String, Object?>)>[];
  final went = <String>[];
  var there = true;

  List<String> get menu => [for (final i in menus.last) i.label];

  @override
  Future<void> readerMenu(String id, List<({String act, String label})> items) async => menus.add(items);
  @override
  Future<void> readerNotes(String id, String list, String words) async =>
      notes.add((jsonDecode(list) as List, jsonDecode(words) as Map<String, Object?>));
  @override
  Future<bool> readerGoTo(String id, String key) async {
    went.add(key);
    return there;
  }

  /// What [readerSection] gives, and whether all of it was asked for, each time.
  Map<String, dynamic>? section;
  final sections = <bool>[];
  @override
  Future<Map<String, dynamic>?> readerSection(String id, {bool whole = false}) async {
    sections.add(whole);
    return section;
  }
}

/// A document's device, as the test has it.
class _Live implements LiveSource {
  final bus = StreamController<Map<String, dynamic>>.broadcast(sync: true);
  var refreshes = 0;
  @override
  var on = true;
  bool get left => !bus.hasListener;
  @override
  Stream<Map<String, dynamic>> open() => bus.stream;
  @override
  void refresh() => refreshes++;
}


/// One that can be moved to another computer (live documents step 3 spec §11).
class _Moving extends _Desk implements DocMover {
  Map<String, dynamic>? there, back;
  final switches = <(String, String)>[];
  final moving = StreamController<DocTarget>.broadcast(sync: true);
  @override
  Future<Map<String, dynamic>> where() async => there ?? (throw Exception('offline'));
  @override
  Future<DocTarget> switchTo(String id, String path) async {
    switches.add((id, path));
    return (id: id, name: '', addr: 'rapp://$id/term:pty:none/e/a.md');
  }

  @override
  Future<Map<String, dynamic>> behind() async => back ?? (throw Exception('offline'));
  @override
  Stream<DocTarget> get moves => moving.stream;
}
