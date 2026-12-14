import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/rule_snack.dart';
import 'package:rapp/ui/say_bar.dart';

void main() {
  late ScaffoldMessengerState messenger;
  Future<void> app(WidgetTester t) async {
    await t.pumpWidget(MaterialApp(home: Scaffold(body: Builder(builder: (c) {
      messenger = ScaffoldMessenger.of(c);
      return const SizedBox.expand();
    }))));
  }

  Future<void> goneAfter(WidgetTester t, Finder f, Duration stays, Duration more) async {
    await t.pump(stays);
    expect(f, findsOneWidget);
    await t.pump(more);
    await t.pumpAndSettle();
    expect(f, findsNothing);
  }

  testWidgets('words only: up 4 seconds as Flutter always had it, no ×', (t) async {
    await app(t);
    sayBar(messenger, '已加上 a');
    await t.pumpAndSettle();
    expect(find.byKey(const Key('say-close')), findsNothing);
    await goneAfter(t, find.text('已加上 a'), const Duration(seconds: 3), const Duration(seconds: 1));
  });

  testWidgets('words only with its own duration keeps it', (t) async {
    await app(t);
    sayBar(messenger, '正在借端口', duration: const Duration(seconds: 30));
    await t.pumpAndSettle();
    await goneAfter(t, find.text('正在借端口'), const Duration(seconds: 29), const Duration(seconds: 1));
  });

  testWidgets('a window rule: 撤销 and ×, gone after 10 seconds; 撤销 undoes and closes', (t) async {
    await app(t);
    var undone = 0;
    ruleSnack(messenger, '已隐藏，可在 app 配置里改', () => undone++);
    await t.pumpAndSettle();
    expect(find.text('撤销'), findsOneWidget);
    expect(find.byKey(const Key('say-close')), findsOneWidget);
    await goneAfter(t, find.text('已隐藏，可在 app 配置里改'), const Duration(seconds: 9), const Duration(seconds: 1));
    ruleSnack(messenger, '已隐藏，可在 app 配置里改', () => undone++);
    await t.pumpAndSettle();
    await t.tap(find.text('撤销'));
    await t.pumpAndSettle();
    expect(undone, 1);
    expect(find.text('已隐藏，可在 app 配置里改'), findsNothing);
  });

  testWidgets('kept: stays until ×', (t) async {
    await app(t);
    sayBar(messenger, 'https://s/x', keep: true);
    await t.pumpAndSettle();
    await t.pump(const Duration(minutes: 5));
    expect(find.text('https://s/x'), findsOneWidget);
    await t.tap(find.byTooltip('关闭'));
    await t.pumpAndSettle();
    expect(find.text('https://s/x'), findsNothing);
  });

  testWidgets('no messenger: nothing, no throw', (t) async {
    expect(sayBar(null, 'x'), isNull);
  });
}
