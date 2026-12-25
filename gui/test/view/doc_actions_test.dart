// The one bar of a document's page and its actions (reader-toolbar spec §3): the same on the Flutter viewer and the reader,
// and drawn as the main window's TopBar is.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/bar_icon.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/doc_actions.dart';

void main() {
  Future<void> pump(WidgetTester t, Widget child) => t.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(body: Column(children: [child])),
      ));

  testWidgets('it is as high as the top bar, on the app\'s ground, with its line below', (t) async {
    await pump(t, DocBar(title: 'a.md', onBack: () {}, items: const []));
    final bar = find.byKey(const Key('doc-bar'));
    expect(t.getSize(bar).height, topBarHeight);
    final box = t.widget<Container>(bar).decoration! as BoxDecoration;
    final tokens = tokensFor(RappTheme.matrix);
    expect(box.color, tokens.bg);
    expect((box.border! as Border).bottom.color, tokens.line);
    expect(find.text('a.md'), findsOneWidget);
  });

  testWidgets('every action has its icon, its words and its key, and the back one leads', (t) async {
    var tapped = <DocAction>[];
    await pump(t, DocBar(title: 'a.md', onBack: () => tapped.add(DocAction.back), items: [
      for (final a in DocAction.values)
        if (a != DocAction.back) DocBarItem(a, () => tapped.add(a)),
    ]));
    for (final a in DocAction.values) {
      final b = find.byKey(a.key);
      expect(b, findsOneWidget, reason: a.name);
      expect(find.descendant(of: b, matching: find.byIcon(a.icon)), findsOneWidget);
      expect(t.widget<IconButton>(b).tooltip, a.label);
      expect(t.getSize(b).height, greaterThanOrEqualTo(barIconTap), reason: 'the top bar\'s tap target');
      await t.tap(b);
    }
    expect(tapped, [DocAction.back, ...DocAction.values.where((a) => a != DocAction.back)]);
    expect(t.getTopLeft(find.byKey(DocAction.back.key)).dx, lessThan(t.getTopLeft(find.text('a.md')).dx));
  });

  testWidgets('one with nothing to do is grey', (t) async {
    await pump(t, DocBar(title: 'a.md', onBack: () {}, items: const [DocBarItem(DocAction.askCard, null)]));
    final b = t.widget<IconButton>(find.byKey(DocAction.askCard.key));
    expect(b.onPressed, isNull);
  });

  test('the words are the ones the app uses everywhere', () {
    expect({for (final a in DocAction.values) a: a.label}, {
      DocAction.back: '返回',
      DocAction.outline: '大纲',
      DocAction.card: '卡片',
      DocAction.askCard: '生成卡片',
      DocAction.original: '原图',
      DocAction.refresh: '刷新',
      DocAction.share: '分享',
      DocAction.notes: '批注',
      DocAction.more: '更多',
      DocAction.forward: '前进',
      DocAction.browser: '在浏览器打开',
      DocAction.outside: '用外部程序打开',
      DocAction.fit: '适合窗口',
      DocAction.look: '外观',
      DocAction.done: '完成',
    });
  });

  testWidgets('完成 stands at the right end, after every other action, and is there only when it can be done', (t) async {
    var done = 0;
    await pump(t, DocBar(title: 'a.md', onBack: () {}, onDone: () => done++, items: [
      DocBarItem(DocAction.outline, () {}),
      DocBarItem(DocAction.share, () {}),
    ]));
    final b = find.byKey(DocAction.done.key);
    expect(t.widget<IconButton>(b).tooltip, '完成');
    expect(t.getTopLeft(b).dx, greaterThan(t.getTopLeft(find.byKey(DocAction.share.key)).dx));
    await t.tap(b);
    expect(done, 1);
    await pump(t, DocBar(title: 'a.md', onBack: () {}, items: [DocBarItem(DocAction.share, () {})]));
    expect(find.byKey(DocAction.done.key), findsNothing);
  });

  testWidgets('title child replaces the title', (t) async {
    await pump(t, DocBar(title: '进度', titleChild: const Text('进度 ▾'), onBack: () {}, items: const []));
    expect(find.text('进度 ▾'), findsOneWidget);
    expect(find.text('进度'), findsNothing);
    await pump(t, DocBar(title: '进度', onBack: () {}, items: const []));
    expect(find.text('进度'), findsOneWidget);
  });

  test('适合窗口 has its icon and key', () {
    expect(DocAction.fit.icon, Icons.fit_screen_outlined);
    expect(DocAction.fit.key, const Key('doc-fit'));
  });

  testWidgets('its buttons are drawn as the top bar\'s', (t) async {
    await pump(t, DocBar(title: 'a.md', onBack: () {}, items: const []));
    final b = t.widget<IconButton>(find.byKey(DocAction.back.key));
    expect((b.icon as Icon).size, barIconSize);
    expect(b.constraints, const BoxConstraints(minWidth: barIconTap, minHeight: barIconTap));
  });
}
