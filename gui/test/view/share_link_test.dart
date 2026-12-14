import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/services.dart' show LogicalKeyboardKey, PlatformException;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/files_api.dart' show FileError, oldService;
import 'package:rapp/term/link_api.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/share_link.dart';

class _Api implements LinkApi {
  final calls = <Map<String, Object>>[];

  /// When set, [link] waits for it.
  Completer<Linked>? wait;
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    calls.add(settings);
    return wait?.future ?? const Linked('https://s/x');
  }
}

void main() {
  late Directory dir;
  late ShareLinkDoc doc;
  late _Api api;
  final copied = <String>[], shared = <String>[];
  setUp(() {
    dir = Directory.systemTemp.createTempSync('share_link');
    doc = ShareLinkDoc(localDir: () => dir.path);
    api = _Api();
    copied.clear();
    shared.clear();
  });
  tearDown(() => dir.deleteSync(recursive: true));

  Future<void> open(WidgetTester t, String path, {bool withShare = false, bool copyFails = false, bool settle = true}) async {
    final target = ShareLinkTarget(api: api, doc: doc, device: 'd', path: path);
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(
        body: Builder(
          builder: (c) => TextButton(
            onPressed: () => shareAsLink(c, target,
                copy: (s) async => copyFails ? throw PlatformException(code: 'x') : copied.add(s),
                shareUrl: withShare ? (u) async => shared.add(u) : null),
            child: const Text('go'),
          ),
        ),
      ),
    ));
    await t.tap(find.text('go'));
    if (settle) await t.pumpAndSettle();
  }

  testWidgets('正在生成链接… stays while the link is made, then the result takes its place', (t) async {
    doc.set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.d30);
    api.wait = Completer();
    await open(t, '/a/b.md', settle: false);
    await t.pump();
    await t.pump(const Duration(minutes: 2));
    expect(find.text('正在生成链接…'), findsOneWidget);
    api.wait!.complete(const Linked('https://s/x'));
    await t.pumpAndSettle();
    expect(find.text('正在生成链接…'), findsNothing);
    expect(find.text('链接已复制，30 天后失效'), findsOneWidget);
  });

  testWidgets('when copying fails the link is shown, not 没有生成链接 or 已复制', (t) async {
    doc.set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.d30);
    await open(t, '/a/b.md', withShare: true, copyFails: true);
    expect(find.text('https://s/x'), findsOneWidget);
    expect(find.text('没有生成链接'), findsNothing);
    expect(find.textContaining('已复制'), findsNothing);
    await t.tap(find.text('分享'));
    await t.pump();
    expect(shared, ['https://s/x']);
  });

  group('the line after 分享外链 (SF-261213-34)', () {
    setUp(() => doc.set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.d30));
    final close = find.byKey(const Key('say-close'));
    final line = find.text('链接已复制，30 天后失效');

    testWidgets('has 分享 and ×; × takes it down at once', (t) async {
      await open(t, '/a/b.md', withShare: true);
      expect(line, findsOneWidget);
      expect(find.text('分享'), findsOneWidget);
      expect(close, findsOneWidget);
      expect(find.byTooltip('关闭'), findsOneWidget);
      await t.tap(close);
      await t.pumpAndSettle();
      expect(line, findsNothing);
    });

    testWidgets('left alone it goes after 10 seconds (still there at 9)', (t) async {
      await open(t, '/a/b.md', withShare: true);
      await t.pump(const Duration(seconds: 9));
      expect(line, findsOneWidget);
      await t.pump(const Duration(seconds: 1));
      await t.pumpAndSettle();
      expect(line, findsNothing);
    });

    testWidgets('a mouse over it holds it; moved off, 10 seconds from then', (t) async {
      await open(t, '/a/b.md', withShare: true);
      final mouse = await t.createGesture(kind: PointerDeviceKind.mouse);
      await mouse.addPointer(location: Offset.zero);
      addTearDown(mouse.removePointer);
      await mouse.moveTo(t.getCenter(line));
      await t.pump(const Duration(seconds: 15));
      expect(line, findsOneWidget);
      await mouse.moveTo(Offset.zero);
      await t.pump(const Duration(seconds: 9));
      expect(line, findsOneWidget);
      await t.pump(const Duration(seconds: 1));
      await t.pumpAndSettle();
      expect(line, findsNothing);
    });

    // Tab, as a keyboard would, until [target] (or what is in it) has the focus.
    Future<void> tabTo(WidgetTester t, Finder target) async {
      for (var i = 0; i < 20; i++) {
        await t.sendKeyEvent(LogicalKeyboardKey.tab);
        await t.pump();
        final at = FocusManager.instance.primaryFocus?.context;
        if (at != null && find.descendant(of: target, matching: find.byElementPredicate((e) => e == at)).evaluate().isNotEmpty) return;
        if (at != null && target.evaluate().contains(at)) return;
      }
      fail('Tab never reached $target');
    }

    for (final (what, at) in [
      ('分享', find.ancestor(of: find.text('分享'), matching: find.byType(TextButton))),
      ('×', find.byKey(const Key('say-close'))),
    ]) {
      testWidgets('keyboard focus on its $what holds it; focus gone, 10 seconds from then', (t) async {
        await open(t, '/a/b.md', withShare: true);
        await tabTo(t, at);
        await t.pump(const Duration(seconds: 15));
        expect(line, findsOneWidget);
        FocusManager.instance.primaryFocus?.unfocus();
        await t.pump();
        await t.pump(const Duration(seconds: 9));
        expect(line, findsOneWidget);
        await t.pump(const Duration(seconds: 1));
        await t.pumpAndSettle();
        expect(line, findsNothing);
      });
    }

    testWidgets('a finger on it holds it too', (t) async {
      await open(t, '/a/b.md', withShare: true);
      final finger = await t.startGesture(t.getCenter(line));
      await t.pump(const Duration(seconds: 15));
      expect(line, findsOneWidget);
      await finger.up();
      await t.pump(const Duration(seconds: 9));
      expect(line, findsOneWidget);
      await t.pump(const Duration(seconds: 1));
      await t.pumpAndSettle();
      expect(line, findsNothing);
    });

    testWidgets('the link shown when copying fails stays past 60 seconds; only × takes it down', (t) async {
      for (final withShare in [true, false]) {
        await open(t, '/a/b.md', withShare: withShare, copyFails: true);
        await t.pump(const Duration(seconds: 60));
        expect(find.text('https://s/x'), findsOneWidget);
        expect(find.text('分享'), withShare ? findsOneWidget : findsNothing);
        await t.tap(close);
        await t.pumpAndSettle();
        expect(find.text('https://s/x'), findsNothing);
      }
    });

    testWidgets('a line without a button keeps its 4 seconds and has no ×', (t) async {
      await open(t, '/a/b.pdf');
      final refused = find.text('这种文件还不能生成链接');
      expect(close, findsNothing);
      await t.pump(const Duration(seconds: 3));
      expect(refused, findsOneWidget);
      await t.pump(const Duration(seconds: 1));
      await t.pumpAndSettle();
      expect(refused, findsNothing);
    });
  });

  testWidgets('the first time asks for the settings, then copies the link and says until when', (t) async {
    await open(t, '/a/b.md');
    await t.enterText(find.byKey(const Key('share-link-base')), 'https://s.example');
    await t.enterText(find.byKey(const Key('share-link-key')), 'k');
    await t.tap(find.byKey(const Key('share-link-days-30')));
    await t.tap(find.byKey(const Key('share-link-save')));
    await t.pumpAndSettle();
    expect(copied, ['https://s/x']);
    expect(find.text('链接已复制，30 天后失效'), findsOneWidget);
    expect(api.calls.single, {'base': 'https://s.example', 'key': 'k', 'days': 30});
    await t.tap(find.text('go'));
    await t.pumpAndSettle();
    expect(find.byKey(const Key('share-link-save')), findsNothing);
    expect(api.calls.length, 2);
  });

  testWidgets('永久 only says it is copied; 分享 hands the link on', (t) async {
    doc.set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.never);
    await open(t, '/a/b.png', withShare: true);
    expect(find.text('链接已复制'), findsOneWidget);
    await t.tap(find.text('分享'));
    await t.pump();
    expect(shared, ['https://s/x']);
  });

  testWidgets('a pdf is refused at once and nobody is asked', (t) async {
    await open(t, '/a/b.pdf');
    expect(find.text('这种文件还不能生成链接'), findsOneWidget);
    expect(api.calls, isEmpty);
    expect(find.byKey(const Key('share-link-save')), findsNothing);
  });

  test("what the device says, in the app's words", () {
    expect(linkWords(const FileError('unknown op')), '对方的 rApp 要升级才能生成外链');
    expect(linkWords(const FileError('old version')), '对方的 rApp 要升级才能生成外链');
    expect(linkWords(const FileError('unsupported kind')), '这种文件还不能生成链接');
    expect(linkWords(const FileError(oldService)), '本机的 rApp 服务太旧，重启 rApp 再试');
    expect(linkWords(const LinkError('too big', name: 'a.png')), 'a.png 太大了：网页最多 25 MB，图片和视频最多 50 MB');
    expect(linkWords(const FileError('too big')), '这个文件太大了：网页最多 25 MB，图片和视频最多 50 MB');
    expect(linkWords(const LinkError('too big', name: '')), '这个文件太大了：网页最多 25 MB，图片和视频最多 50 MB');
    expect(linkWords(const FileError('bad key')), '分享外链的密钥不对，在中心服务设置里改');
    expect(linkWords(const FileError('not a worker')), '分享外链的服务地址不对，在中心服务设置里改');
    expect(linkWords(const FileError('no worker')), '连不上分享外链的服务');
    expect(linkWords(const FileError('worker failed')), '分享外链的服务出错了，等一会再试');
    expect(linkWords(const LinkError('bad settings')), '分享外链的设置不对，在中心服务设置里改');
    expect(linkWords(const FileError('not handed over')), '这个文件不在清单里了，等一下再点');
    expect(linkWords(const FileError('needs a person')), '这个文件不在清单里了，等一下再点');
    expect(linkWords(const FileError('gone')), '文件已经不在了');
    expect(linkWords(const FileError('denied')), '这个位置的文件不能取');
    expect(linkWords(const FileError('offline')), '连不上对方');
    expect(linkWords(const FileError('no session')), '那个终端已经结束');
    expect(linkWords(const FileError('zzz')), '没有生成链接');
    expect(copiedWords(ShareExpiry.d7), '链接已复制，7 天后失效');
    expect(copiedWords(ShareExpiry.never), '链接已复制');
    expect(linkable('/x/Y.PNG'), isTrue);
    expect(linkable('/x/.md'), isFalse);
  });

  testWidgets('the 分享 menu has both, or acts at once without a link', (t) async {
    var files = 0;
    final target = ShareLinkTarget(api: api, doc: doc, device: 'd', path: '/a.md');
    ShareLinkTarget? link;
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(
        body: Builder(builder: (c) => TextButton(onPressed: () => shareMenu(c, file: () async => files++, link: link), child: const Text('go'))),
      ),
    ));
    await t.tap(find.text('go'));
    await t.pumpAndSettle();
    expect(files, 1);
    link = target;
    await t.tap(find.text('go'));
    await t.pumpAndSettle();
    expect(find.byKey(const Key('share-file')), findsOneWidget);
    expect(find.byKey(const Key('share-link')), findsOneWidget);
    await t.tap(find.byKey(const Key('share-file')));
    await t.pumpAndSettle();
    expect(files, 2);
  });
}
