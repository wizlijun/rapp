// A copy page of the built-in browser (built-in browser spec §16): a web page got from another device, under the app's bar,
// a page of the one browser. Its links to addresses open web pages over it; 返回 goes back in it first; a page that cannot be
// leaves where it stands and the system opens the file.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/link_api.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/browser.dart';
import 'package:rapp/view/copy_page.dart';
import 'package:rapp/view/doc_actions.dart';
import 'package:rapp/view/reader.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/web_page.dart';

/// Makes links and remembers whom it was asked for what.
class _Links implements LinkApi {
  final calls = <(String, String?, String)>[];
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    calls.add((device, term, path));
    return const Linked('https://s.example/x');
  }
}

class _Channel extends Fake implements MobileChannel {
  final backs = <String>[], shared = <String>[], files = <String>[];
  final bus = StreamController<PageEvent>.broadcast(sync: true);

  /// There is an app to open a file with.
  var app = true;

  @override
  Stream<PageEvent> get pageEvents => bus.stream;

  @override
  Future<void> pageBack(String id) async => backs.add(id);

  @override
  Future<void> share(String path) async => shared.add(path);

  @override
  Future<void> openFile(String path) async {
    files.add(path);
    if (!app) throw PlatformException(code: 'no_app');
  }
}

void main() {
  late Directory tmp;
  late String dir;
  late _Channel ch;

  /// What each copy view was made with, in order.
  late List<Map<String, Object?>> made;

  /// What each web view was made with.
  late List<Map<String, Object?>> webs;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('copy');
    dir = tmp.resolveSymbolicLinksSync();
    ch = _Channel();
    made = [];
    webs = [];
    readerHere = true;
    browserHere = true;
    copyView = (params) {
      made.add(params);
      return const SizedBox.expand(key: Key('copy'));
    };
    webView = (params) {
      webs.add(params);
      return const SizedBox.expand(key: Key('web'));
    };
    systemBrowser = (_) async {};
    browserClock = DateTime.now;
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  ViewFile page({String? stale}) {
    File('$dir/a.html').writeAsStringSync('<p>x</p>');
    return ViewFile(path: '$dir/a.html', source: '/w/a.html', device: '1', staleLine: stale);
  }

  Future<void> open(WidgetTester t, ViewFile f) async {
    await t.pumpWidget(const SizedBox());
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(
        body: Builder(builder: (c) => TextButton(onPressed: () => openView(c, f, channel: ch), child: const Text('open'))),
      ),
    ));
    await t.tap(find.text('open'));
    await t.pumpAndSettle();
  }

  String id() => made.last['id']! as String;
  BrowserStack stack(WidgetTester t) => BrowserStack.of(t.state<NavigatorState>(find.byType(Navigator)));

  testWidgets('the copy is shown under the app\'s bar, with the note from when it is', (t) async {
    await open(t, page(stale: '这是 12月9日 10:00 取的'));
    expect(find.byType(CopyPage), findsOneWidget);
    expect(find.text('a.html'), findsOneWidget);
    expect(find.text('这是 12月9日 10:00 取的'), findsOneWidget);
    expect(made.single, {'id': isA<String>(), 'path': '$dir/a.html'});
    expect(t.getTopLeft(find.byKey(const Key('copy'))).dy, greaterThanOrEqualTo(t.getBottomLeft(find.byKey(const Key('doc-bar'))).dy));
  });

  testWidgets('分享 shares the copy', (t) async {
    await open(t, page());
    await t.tap(find.byKey(DocAction.share.key));
    expect(ch.shared, ['$dir/a.html']);
  });

  testWidgets('分享 offers 分享外链 for a page of a session', (t) async {
    final links = _Links();
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async => null);
    addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    final doc = ShareLinkDoc(localDir: () => dir)..set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.d30);
    final f = page();
    await open(t, ViewFile(path: f.path, source: f.source, device: '1', link: ShareLinkTarget(api: links, doc: doc, device: '1', path: f.source)));
    await t.tap(find.byKey(DocAction.share.key));
    await t.pumpAndSettle();
    await t.tap(find.byKey(const Key('share-link')));
    await t.pumpAndSettle();
    expect(links.calls, [('1', null, '/w/a.html')]);
    expect(ch.shared, isEmpty);
  });

  testWidgets('a tapped address opens a web page over it', (t) async {
    await open(t, page());
    ch.bus.add(PageUrl('other', 'https://other.test/'));
    ch.bus.add(PageUrl(id(), 'https://e.test/x'));
    await t.pumpAndSettle();
    expect(stack(t).depth, 2);
    expect(find.byType(WebPage), findsOneWidget);
    expect(find.text('e.test'), findsOneWidget);
    expect(webs.single['url'], 'https://e.test/x');
  });

  testWidgets('a loopback address of its device is not opened', (t) async {
    await open(t, page());
    ch.bus.add(PageUrl(id(), 'http://127.0.0.1:3000/'));
    await t.pumpAndSettle();
    expect(find.text(loopbackWords('')), findsOneWidget);
    expect(webs, isEmpty);
  });

  testWidgets('back goes back in the page first', (t) async {
    await open(t, page());
    ch.bus.add(WebState(id(), url: 'file:///b.html', canBack: true, canForward: false));
    await t.pump();
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(ch.backs, [id()]);
    expect(find.byType(CopyPage), findsOneWidget);
    expect(find.text('a.html'), findsOneWidget, reason: 'the title is the file\'s');
    ch.bus.add(WebState(id(), url: 'file:///a.html', canBack: false, canForward: true));
    await t.pump();
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(find.byType(CopyPage), findsNothing);
    expect(find.text('open'), findsOneWidget);
    expect(ch.backs, hasLength(1));
  });

  testWidgets('完成 closes the browser', (t) async {
    await open(t, page());
    ch.bus.add(PageUrl(id(), 'https://e.test/x'));
    await t.pumpAndSettle();
    await t.tap(find.byKey(DocAction.done.key));
    await t.pumpAndSettle();
    expect(find.byType(CopyPage, skipOffstage: false), findsNothing);
    expect(find.text('open'), findsOneWidget);
  });

  testWidgets('one that cannot be goes, and the system opens the file', (t) async {
    await open(t, page());
    ch.bus.add(PageFailed(id()));
    await t.pumpAndSettle();
    expect(find.byType(CopyPage), findsNothing);
    expect(ch.files, ['$dir/a.html']);
    expect(ch.shared, isEmpty);
  });

  testWidgets('a second word that it cannot be opens nothing more', (t) async {
    await open(t, page());
    ch.bus.add(PageFailed(id()));
    ch.bus.add(PageFailed(id()));
    await t.pumpAndSettle();
    expect(find.byType(CopyPage), findsNothing);
    expect(ch.files, ['$dir/a.html']);
  });

  testWidgets('with no app for it, it is shared', (t) async {
    ch.app = false;
    await open(t, page());
    ch.bus.add(PageFailed(id()));
    await t.pumpAndSettle();
    expect(find.byType(CopyPage), findsNothing);
    expect(ch.files, ['$dir/a.html']);
    expect(ch.shared, ['$dir/a.html']);
  });

  testWidgets('one below another that cannot be is made again where it stands; the system opens nothing', (t) async {
    await open(t, page());
    final below = id();
    ch.bus.add(PageUrl(below, 'https://top.test/'));
    await t.pumpAndSettle();
    ch.bus.add(PageFailed(below));
    ch.bus.add(PageFailed(below));
    await t.pumpAndSettle();
    expect(ch.files, isEmpty);
    expect(ch.shared, isEmpty);
    expect(made, hasLength(2), reason: 'made again once');
    expect(made.last['path'], '$dir/a.html');
    expect(made.last['id'], isNot(below));
    expect(find.text('top.test'), findsOneWidget, reason: 'the page on top is still the one shown');
    expect(stack(t).depth, 2);
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(find.byType(CopyPage), findsOneWidget);
    expect(find.text('a.html'), findsOneWidget);
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    expect(find.byType(CopyPage, skipOffstage: false), findsNothing);
    expect(find.text('open'), findsOneWidget);
  });

  testWidgets('a web page on top failing first with the copy below: only the web page goes to the system', (t) async {
    final went = <String>[];
    systemBrowser = (url) async => went.add(url);
    await open(t, page());
    final below = id();
    ch.bus.add(PageUrl(below, 'https://top.test/'));
    await t.pumpAndSettle();
    ch.bus.add(PageFailed(webs.single['id']! as String));
    ch.bus.add(PageFailed(below));
    await t.pumpAndSettle();
    expect(went, ['https://top.test/']);
    expect(ch.files, isEmpty);
    expect(made.map((p) => p['id']).toSet(), hasLength(2), reason: 'the copy made again');
    expect(stack(t).depth, 1);
    expect(find.byType(CopyPage), findsOneWidget);
  });

  testWidgets('copies on top of each other failing, top first or mixed: the system opens one file, once', (t) async {
    for (final topFirst in [true, false]) {
      ch.files.clear();
      made.clear();
      await open(t, page());
      final below = id();
      unawaited(openView(t.element(find.byType(CopyPage)), page(), channel: ch));
      await t.pumpAndSettle();
      expect(stack(t).depth, 2);
      final top = id();
      ch.bus.add(PageFailed(topFirst ? top : below));
      ch.bus.add(PageFailed(topFirst ? below : top));
      await t.pumpAndSettle();
      expect(ch.files, ['$dir/a.html'], reason: 'topFirst: $topFirst');
      expect(made.map((p) => p['id']).toSet(), hasLength(3), reason: 'topFirst: $topFirst');
      expect(stack(t).depth, 1);
      expect(find.byType(CopyPage), findsOneWidget);
    }
  });

  testWidgets('where a phone has no browser, its system opens it', (t) async {
    final saved = caps;
    caps = PlatformCaps.forOs('ios');
    addTearDown(() => caps = saved);
    readerHere = false;
    await open(t, page());
    expect(find.byType(CopyPage), findsNothing);
    expect(made, isEmpty);
    expect(ch.files, ['$dir/a.html']);
  });
}
