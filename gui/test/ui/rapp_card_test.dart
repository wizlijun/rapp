import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/command_fold.dart';
import 'package:rapp/ui/rapp_card.dart';
import 'package:rapp/ui/tokens.dart';

Widget _app(Widget c) => MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Scaffold(body: c));

TermRow _row(String cmd, {bool unknown = false, List<String> kinds = const ['rm']}) => TermRow(
    'd\nt', 'n', 'zsh', null, 1, 0, 100, false, false,
    ps: TermPs('blocked', app: 'rapp', kind: 'permission', msg: 'Host 要在 n 里删 x', seq: 9, ask: TermAsk('command', cmd, whole: true)),
    reply: true,
    card: TermCard('zsh-1', cwd: '/w', kinds: kinds, host: true, plain: true, unknown: unknown));

void main() {
  testWidgets('a line the serve could not see through opens its command', (tester) async {
    await tester.pumpWidget(_app(RappCardPanel(row: _row('rm -rf ../x; eval y', unknown: true), onAnswer: null)));
    expect(find.text('rm -rf ../x; eval y'), findsOneWidget);
    await tester.pumpWidget(_app(RappCardPanel(row: _row('rm -rf x'), onAnswer: null)));
    expect(find.text('rm -rf x'), findsNothing);
  });

  testWidgets('no command, no 看命令', (tester) async {
    await tester.pumpWidget(_app(RappCardPanel(row: _row(''), onAnswer: null)));
    expect(find.byType(CommandFold), findsNothing);
    expect(find.text('Host 要在 n 里删 x'), findsOneWidget);
  });
}
