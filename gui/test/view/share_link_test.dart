import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/files_api.dart' show FileError, oldService;
import 'package:rapp/term/link_api.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/share_link.dart';

class _Api implements LinkApi {
  final calls = <Map<String, Object>>[];
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    calls.add(settings);
    return const Linked('https://s/x');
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

  Future<void> open(WidgetTester t, String path, {bool withShare = false}) async {
    final target = ShareLinkTarget(api: api, doc: doc, device: 'd', path: path);
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(
        body: Builder(
          builder: (c) => TextButton(
            onPressed: () => shareAsLink(c, target,
                copy: (s) async => copied.add(s), shareUrl: withShare ? (u) async => shared.add(u) : null),
            child: const Text('go'),
          ),
        ),
      ),
    ));
    await t.tap(find.text('go'));
    await t.pumpAndSettle();
  }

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
    expect(linkWords(const FileError('bad key')), '分享外链的密钥不对，在中心服务设置里改');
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
