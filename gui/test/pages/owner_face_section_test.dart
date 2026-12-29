// 你的头像 in the settings (owner-face spec 2026-12-29 §3): the first letter of the name till a picture is picked, the
// picture once it is, 清掉 to take it away; a file that is no picture says so at the foot of the page.
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/root/root_l10n.dart';
import 'package:rapp/pages/owner_face_section.dart';
import 'package:rapp/state/owner_face_doc.dart';
import 'package:rapp/ui/tokens.dart';

/// A 1×1 PNG.
final png = Uint8List.fromList(const [
  0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, //
  0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41,
  0x54, 0x78, 0xda, 0x63, 0xfc, 0xcf, 0xc0, 0x50, 0x0f, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xa9, 0x8c, 0x21, 0x00, 0x00,
  0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
]);

void main() {
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('owner_face_row'));
  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> show(WidgetTester tester, OwnerFaceDoc d, {OwnerFacePick? pick, Future<Uint8List> Function(Uint8List)? make}) =>
      tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(
          body: SingleChildScrollView(
            child: OwnerFaceSection(doc: d, pick: pick, name: '峻哥', make: make ?? ownerFacePng),
          ),
        ),
      ));

  testWidgets('none yet: the first letter of the name and 选一张图; picked: the picture, 换一张 and 清掉', (tester) async {
    final d = OwnerFaceDoc(deviceDir: () => tmp.path);
    Uint8List? gave;
    await show(tester, d, pick: () async => Uint8List.fromList([9]), make: (raw) async {
      gave = raw;
      return png;
    });
    expect(find.text('你的头像'), findsOneWidget);
    expect(find.byKey(const Key('owner-face-initial')), findsOneWidget);
    expect(find.text('峻'), findsOneWidget);
    expect(find.text('选一张图'), findsOneWidget);
    expect(find.byKey(const Key('owner-face-clear')), findsNothing);
    expect(find.text('还没有。座位上显示你名字的第一个字。'), findsOneWidget);

    await tester.tap(find.byKey(const Key('owner-face-pick')));
    await tester.pumpAndSettle();
    expect(gave, [9], reason: 'the file made a picture');
    expect(d.bytes, png);
    expect(find.byType(Image), findsOneWidget);
    expect(find.byKey(const Key('owner-face-initial')), findsNothing);
    expect(find.text('换一张'), findsOneWidget);
    expect(find.text('圆桌上你的座位显示它，你的几台设备都一样。'), findsOneWidget);

    await tester.tap(find.byKey(const Key('owner-face-clear')));
    await tester.pumpAndSettle();
    expect(d.bytes, isNull);
    expect(find.byKey(const Key('owner-face-initial')), findsOneWidget);
    expect(find.byKey(const Key('owner-face-clear')), findsNothing);
  });

  testWidgets('nothing picked: nothing changes; no picture: said at the foot, the one before kept', (tester) async {
    final d = OwnerFaceDoc(deviceDir: () => tmp.path)..set(png);
    Uint8List? next;
    await show(tester, d, pick: () async => next, make: (raw) async => throw const FormatException('这不是图片'));
    await tester.tap(find.byKey(const Key('owner-face-pick')));
    await tester.pumpAndSettle();
    expect(d.bytes, png);
    expect(find.byType(SnackBar), findsNothing);
    next = Uint8List.fromList([1]);
    await tester.tap(find.byKey(const Key('owner-face-pick')));
    await tester.pumpAndSettle();
    expect(find.text('这张图用不了：这不是图片'), findsOneWidget);
    expect(d.bytes, png);
  });

  testWidgets('no way to pick a file here: 清掉 only', (tester) async {
    final d = OwnerFaceDoc(deviceDir: () => tmp.path)..set(png);
    await show(tester, d);
    expect(find.byKey(const Key('owner-face-pick')), findsNothing);
    expect(find.byKey(const Key('owner-face-clear')), findsOneWidget);
  });

  test('the words in English first, then Chinese and Japanese', () {
    final en = lookupRootL10n(const Locale('en')), zh = lookupRootL10n(const Locale('zh')), ja = lookupRootL10n(const Locale('ja'));
    expect([en.ownerFaceSection, zh.ownerFaceSection, ja.ownerFaceSection], ['Your picture', '你的头像', 'あなたの写真']);
    expect([en.ownerFacePick, en.ownerFaceChange, en.ownerFaceClear], ['Choose a picture', 'Change', 'Remove']);
    expect(en.ownerFaceFailed('x'), "Couldn't use this picture: x");
    expect(ja.ownerFaceFailed('x'), 'この画像は使えません：x');
  });
}
