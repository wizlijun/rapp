import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pages/share_link_dialog.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/ui/tokens.dart';

void main() {
  late Directory dir;
  late ShareLinkDoc doc;
  bool? result;
  setUp(() {
    dir = Directory.systemTemp.createTempSync('share_link_dialog');
    doc = ShareLinkDoc(localDir: () => dir.path);
    result = null;
  });
  tearDown(() => dir.deleteSync(recursive: true));

  Future<void> open(WidgetTester t) async {
    await t.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Builder(
        builder: (c) => Scaffold(
          body: TextButton(onPressed: () async => result = await showShareLinkDialog(c, doc), child: const Text('open')),
        ),
      ),
    ));
    await t.tap(find.text('open'));
    await t.pumpAndSettle();
  }

  testWidgets('saves an address, a key and an expiry, after checking them', (t) async {
    await open(t);
    expect(find.text('分享外链'), findsOneWidget);
    await t.tap(find.byKey(const Key('share-link-save')));
    await t.pump();
    expect(find.text('要写 https:// 开头的地址'), findsOneWidget);
    expect(find.text('要填密钥'), findsOneWidget);

    await t.enterText(find.byKey(const Key('share-link-base')), 'http://x');
    await t.enterText(find.byKey(const Key('share-link-key')), 'k');
    await t.tap(find.byKey(const Key('share-link-save')));
    await t.pump();
    expect(find.text('要写 https:// 开头的地址'), findsOneWidget);
    expect(doc.ready, isFalse);

    await t.enterText(find.byKey(const Key('share-link-base')), 'https://s.example/');
    expect(t.widget<TextField>(find.byKey(const Key('share-link-key'))).obscureText, isTrue);
    await t.tap(find.byKey(const Key('share-link-days-0')));
    await t.pump();
    await t.tap(find.byKey(const Key('share-link-save')));
    await t.pumpAndSettle();
    expect(result, isTrue);
    expect(doc.base, 'https://s.example');
    expect(doc.key, 'k');
    expect(doc.expiry, ShareExpiry.never);
  });

  testWidgets('取消 keeps what was there', (t) async {
    doc.set(base: 'https://a.example', key: 'old', expiry: ShareExpiry.d7);
    await open(t);
    await t.enterText(find.byKey(const Key('share-link-base')), 'https://b.example');
    await t.tap(find.text('取消'));
    await t.pumpAndSettle();
    expect(result, isFalse);
    expect(doc.base, 'https://a.example');
    expect(doc.expiry, ShareExpiry.d7);
  });
}
