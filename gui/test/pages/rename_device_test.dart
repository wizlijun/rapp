import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pages/rename_device.dart';
import 'package:rapp/ui/tokens.dart';

void main() {
  /// A page with one button that opens the 改名 box and keeps what it answers.
  Future<List<String?>> open(WidgetTester tester, String current) async {
    final got = <String?>[];
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Builder(
        builder: (context) => TextButton(
          onPressed: () async => got.add(await askDeviceName(context, current)),
          child: const Text('open'),
        ),
      ),
    ));
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    return got;
  }

  testWidgets('save answers the cleaned name; a bad one is told in the box', (tester) async {
    final got = await open(tester, '书房');
    await tester.enterText(find.byKey(const Key('name-field')), '  ');
    await tester.tap(find.text('保存'));
    await tester.pump();
    expect(find.text(nameRuleText), findsOneWidget);
    await tester.enterText(find.byKey(const Key('name-field')), ' 客厅 ');
    await tester.pump();
    expect(find.text(nameRuleText), findsNothing);
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(got, ['客厅']);
  });

  testWidgets('name-line: a name pasted with a line break in it is saved with a space', (tester) async {
    final got = await open(tester, '书房');
    await tester.enterText(find.byKey(const Key('name-field')), '客厅\u{2028}书房 ');
    expect(tester.widget<TextField>(find.byKey(const Key('name-field'))).controller!.text, '客厅 书房 ');
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(got, ['客厅 书房']);
  });

  testWidgets('cancel answers null', (tester) async {
    final got = await open(tester, '书房');
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();
    expect(got, [null]);
  });

  testWidgets('the field keeps a live controller while the box fades out', (tester) async {
    await open(tester, '书房');
    await tester.tap(find.text('保存'));
    // The pop, then a few frames of the fade: the field is still there and its controller must not be disposed.
    for (var i = 0; i < 4; i++) {
      await tester.pump(const Duration(milliseconds: 16));
      final field = find.byKey(const Key('name-field'));
      if (field.evaluate().isEmpty) break;
      final c = tester.widget<TextField>(field).controller!;
      expect(() => ChangeNotifier.debugAssertNotDisposed(c), returnsNormally, reason: 'frame $i');
    }
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('name-field')), findsNothing);
  });
}
