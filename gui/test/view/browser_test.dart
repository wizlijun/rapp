// The one browser (built-in browser spec §16): its pages are one stack on the navigator they were opened on, at most 20, and
// 「完成」 closes them all at once.
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/view/browser.dart';

/// The pages whose State went.
final _gone = <int>[];

class _Page extends StatefulWidget {
  const _Page(this.n);
  final int n;

  @override
  State<_Page> createState() => _PageState();
}

class _PageState extends State<_Page> {
  @override
  void dispose() {
    _gone.add(widget.n);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(body: Text('page ${widget.n}'));
}

void main() {
  setUp(_gone.clear);

  Future<void> home(WidgetTester t) => t.pumpWidget(const MaterialApp(home: Scaffold(body: Text('home'))));
  BuildContext at(WidgetTester t, String words) => t.element(find.text(words, skipOffstage: false));
  BrowserStack stack(WidgetTester t) => BrowserStack.of(t.state<NavigatorState>(find.byType(Navigator)));

  /// Opens page [n] from what shows [from]; its Future is in [ended] once it ends.
  Future<void> open(WidgetTester t, int n, {required String from, List<int>? ended}) async {
    unawaited(openInBrowser(at(t, from), (_) => _Page(n)).then((_) => ended?.add(n)));
    await t.pumpAndSettle();
  }

  testWidgets('opening while it is open puts the page on top', (t) async {
    await home(t);
    await open(t, 1, from: 'home');
    await open(t, 2, from: 'page 1');
    expect(stack(t).depth, 2);
    expect(find.text('page 2'), findsOneWidget);
    expect(find.text('page 1'), findsNothing);
    t.state<NavigatorState>(find.byType(Navigator)).pop();
    await t.pumpAndSettle();
    expect(find.text('page 1'), findsOneWidget);
    expect(stack(t).depth, 1);
    expect(stack(t).open, isTrue);
  });

  testWidgets('it holds 20 pages and lets the bottom one go', (t) async {
    final ended = <int>[];
    await home(t);
    await open(t, 1, from: 'home', ended: ended);
    for (var n = 2; n <= browserCap + 1; n++) {
      await open(t, n, from: 'page ${n - 1}', ended: ended);
    }
    expect(stack(t).depth, browserCap);
    expect(_gone, [1]);
    expect(ended, [1], reason: 'whoever opened it is not left waiting');
    expect(find.text('page 21'), findsOneWidget);
    expect(find.text('page 2', skipOffstage: false), findsOneWidget);
    // Back all the way: the last one leaves for what was under, not for the page that went.
    for (var n = browserCap + 1; n > 1; n--) {
      t.state<NavigatorState>(find.byType(Navigator)).pop();
      await t.pumpAndSettle();
    }
    expect(find.text('home'), findsOneWidget);
    expect(stack(t).depth, 0);
  });

  testWidgets('done closes them all and leaves what was under', (t) async {
    final ended = <int>[];
    await home(t);
    await open(t, 1, from: 'home', ended: ended);
    await open(t, 2, from: 'page 1', ended: ended);
    await open(t, 3, from: 'page 2', ended: ended);
    closeBrowser(at(t, 'page 3'));
    await t.pumpAndSettle();
    expect(find.text('home'), findsOneWidget);
    expect(find.byType(_Page, skipOffstage: false), findsNothing);
    expect(stack(t).depth, 0);
    expect(stack(t).open, isFalse);
    expect(_gone, unorderedEquals([1, 2, 3]));
    expect(ended, unorderedEquals([1, 2, 3]));
  });

  testWidgets('done with nothing open does nothing', (t) async {
    await home(t);
    closeBrowser(at(t, 'home'));
    await t.pumpAndSettle();
    expect(find.text('home'), findsOneWidget);
  });

  testWidgets('the system back takes one page', (t) async {
    await home(t);
    await open(t, 1, from: 'home');
    await open(t, 2, from: 'page 1');
    await t.binding.handlePopRoute();
    await t.pumpAndSettle();
    expect(stack(t).depth, 1);
    expect(find.text('page 1'), findsOneWidget);
  });

  testWidgets('a page put in the place of another keeps its place and its count', (t) async {
    final ended = <int>[];
    await home(t);
    await open(t, 1, from: 'home', ended: ended);
    await open(t, 2, from: 'page 1', ended: ended);
    final below = ModalRoute.of(at(t, 'page 1'))!;
    stack(t).replace(below, (_) => const _Page(9));
    await t.pumpAndSettle();
    expect(stack(t).depth, 2);
    expect(ended, [1]);
    expect(find.text('page 2'), findsOneWidget);
    t.state<NavigatorState>(find.byType(Navigator)).pop();
    await t.pumpAndSettle();
    expect(find.text('page 9'), findsOneWidget);
    closeBrowser(at(t, 'page 9'));
    await t.pumpAndSettle();
    expect(find.text('home'), findsOneWidget);
    expect(stack(t).depth, 0);
  });
}
