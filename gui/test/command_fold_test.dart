import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/command_fold.dart';
import 'package:rapp/ui/tokens.dart';

Widget _app(Widget c) => MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Scaffold(body: c));

void main() {
  testWidgets('folded until 看命令 is tapped', (tester) async {
    await tester.pumpWidget(_app(const CommandFold(command: 'rm -rf x', more: ['目录：/w'])));
    expect(find.text('rm -rf x'), findsNothing);
    await tester.tap(find.text('看命令 ▾'));
    await tester.pump();
    expect(find.text('rm -rf x'), findsOneWidget);
    expect(find.text('目录：/w'), findsOneWidget);
  });
  testWidgets('a new question on the same row: an unreadable command opens the fold again', (tester) async {
    Widget f(String cmd, bool open) => _app(CommandFold(command: cmd, open: open));
    await tester.pumpWidget(f('ls', false));
    expect(find.text('ls'), findsNothing);
    await tester.pumpWidget(f('weird \$(x)', true));
    expect(find.text('weird \$(x)'), findsOneWidget);
  });
  testWidgets('the label is the caller\'s', (tester) async {
    await tester.pumpWidget(_app(const CommandFold(command: 'x', label: '看原文')));
    expect(find.text('看原文 ▾'), findsOneWidget);
    await tester.tap(find.text('看原文 ▾'));
    await tester.pump();
    expect(find.text('看原文 ▴'), findsOneWidget);
  });
  testWidgets('open shows the command at once', (tester) async {
    await tester.pumpWidget(_app(const CommandFold(command: 'foo', open: true)));
    expect(find.text('foo'), findsOneWidget);
  });
}
