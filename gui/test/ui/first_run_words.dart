// The words of the first-run cards: none of the in-house names a new user would not know.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/phone/widgets.dart' show PhoneButton;

/// Words a first-run card never shows.
const jargon = ['项目', 'Host', '中继', 'key', '接入点', '被控端', '控制端'];

/// All the words under [within]: Text (plain or rich), RichText, PhoneButton labels and Semantics labels.
String wordsUnder(WidgetTester tester, Finder within) {
  final all = StringBuffer();
  for (final w in tester.widgetList(find.descendant(of: within, matching: find.byWidgetPredicate((_) => true)))) {
    switch (w) {
      case Text(:final data?):
        all.writeln(data);
      case Text(:final textSpan?):
        all.writeln(textSpan.toPlainText());
      case RichText(:final text):
        all.writeln(text.toPlainText());
      case PhoneButton(:final label):
        all.writeln(label);
      case Semantics(:final properties) when properties.label != null:
        all.writeln(properties.label);
    }
  }
  return all.toString();
}

/// None of [jargon] under [within].
void expectNoJargon(WidgetTester tester, Finder within) {
  expect(within, findsOneWidget);
  final all = wordsUnder(tester, within);
  expect(all, isNotEmpty);
  for (final w in jargon) {
    expect(all, isNot(contains(w)), reason: w);
  }
}
