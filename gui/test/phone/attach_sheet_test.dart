// The sheet of the phone's ＋ (session-resources spec §15): where an attachment comes from.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/phone/attach_sheet.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/term/attach_source.dart';
import 'package:rapp/ui/tokens.dart';

void main() {
  late List<AttachKind?> got;

  Future<void> show(WidgetTester tester,
      {List<AttachKind> kinds = AttachKind.values, bool tooOld = false, Size size = const Size(390, 844), double text = 1}) async {
    got = [];
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      builder: (context, child) =>
          MediaQuery(data: MediaQuery.of(context).copyWith(textScaler: TextScaler.linear(text)), child: child!),
      home: Builder(
        builder: (context) => TextButton(
          onPressed: () async => got.add(await showAttachSheet(context, kinds: kinds, tooOld: tooOld)),
          child: const Text('go'),
        ),
      ),
    ));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
  }

  Finder row(AttachKind k) => find.byKey(Key('attach-${k.name}'));

  testWidgets('照片, 拍照, 文件, in this order, each easy to hit; a tap gives the kind', (tester) async {
    for (final (label, kind) in [('照片', AttachKind.photos), ('拍照', AttachKind.camera), ('文件', AttachKind.files)]) {
      await show(tester);
      final rects = [for (final k in AttachKind.values) tester.getRect(row(k))];
      for (final r in rects) {
        expect(r.height, greaterThanOrEqualTo(phoneTap));
      }
      expect(rects[1].top - rects[0].bottom, greaterThanOrEqualTo(12));
      expect(rects[2].top - rects[1].bottom, greaterThanOrEqualTo(12));
      await tester.tap(find.text(label));
      await tester.pumpAndSettle();
      expect(got, [kind]);
      expect(row(kind), findsNothing);
    }
  });

  testWidgets('only the kinds there are; closed without a choice it gives null', (tester) async {
    await show(tester, kinds: const [AttachKind.photos, AttachKind.files]);
    expect(find.text('拍照'), findsNothing);
    await tester.tapAt(const Offset(200, 50));
    await tester.pumpAndSettle();
    expect(got, [null]);
  });

  testWidgets('a device too old for files: every row says so and does nothing', (tester) async {
    await show(tester, tooOld: true);
    expect(find.text('对方版本太旧'), findsNWidgets(3));
    await tester.tap(find.text('照片'));
    await tester.pumpAndSettle();
    expect(got, isEmpty);
    expect(row(AttachKind.photos), findsOneWidget);
  });

  for (final size in const [Size(320, 568), Size(568, 320)]) {
    testWidgets('large text at ${size.width.toInt()}x${size.height.toInt()}: nothing overflows, the last row can be reached',
        (tester) async {
      await show(tester, tooOld: true, size: size, text: 2.5);
      expect(tester.takeException(), isNull);
      await tester.ensureVisible(row(AttachKind.files));
      await tester.pumpAndSettle();
      expect(row(AttachKind.files).hitTestable(), findsOneWidget);
    });
  }
}
