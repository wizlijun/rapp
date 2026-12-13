import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/tokens.dart';

HomeItem item({
  HomeKind kind = HomeKind.waiting,
  String line = goLookLine,
  String? key = 'k',
  HomeButton button = HomeButton.goLook,
  String term = '',
  String? by,
}) =>
    HomeItem(
      kind: kind,
      id: 'x',
      lamp: kind == HomeKind.waiting ? Lamp.waiting : Lamp.idle,
      what: kind == HomeKind.waiting ? '在等确认' : '做完了',
      program: 'Claude',
      term: term,
      by: by,
      device: 'mac2',
      line: line,
      since: 1,
      button: button,
      sessionKey: key,
    );

Widget wrap(RappTheme th, Widget child, {Size size = const Size(390, 844), double scale = 1}) => MediaQuery(
      data: MediaQueryData(size: size, textScaler: TextScaler.linear(scale)),
      child: MaterialApp(
        theme: themeDataFor(th),
        home: Scaffold(body: SingleChildScrollView(child: child)),
      ),
    );

HomeItem message(DateTime at) => HomeItem(
      kind: HomeKind.message,
      id: 'msg\ne1',
      lamp: Lamp.idle,
      what: '消息',
      program: '',
      device: 'mac2',
      line: '都好',
      since: at.millisecondsSinceEpoch ~/ 1000,
      button: HomeButton.gotIt,
      eid: 'e1',
    );

void main() {
  testWidgets('a card says how many files its session handed over, and a tap on that line asks for them', (tester) async {
    var asked = 0;
    HomeItem withFiles(int n) => HomeItem(
        kind: HomeKind.done, id: 'term\nm1\nterm:pty:a', lamp: Lamp.idle, what: '做完了', program: 'Claude', device: 'mac2', line: 'ok',
        since: 1, button: HomeButton.gotIt, sessionKey: 'k', files: n);
    await tester.pumpWidget(wrap(RappTheme.matrix, PhoneCard(item: withFiles(3), onOpen: null, onButton: () {}, onFiles: () => asked++)));
    expect(find.text('这个会话交出了 3 个文件'), findsOneWidget);
    expect(tester.getSize(find.byKey(const Key('card-files'))).height, greaterThanOrEqualTo(phoneTap));
    await tester.tap(find.text('这个会话交出了 3 个文件'));
    expect(asked, 1);
    await tester.pumpWidget(wrap(RappTheme.matrix, PhoneCard(item: withFiles(0), onOpen: null, onButton: () {}, onFiles: () {})));
    expect(find.textContaining('交出了'), findsNothing);
    // Nothing to tap: no line.
    await tester.pumpWidget(wrap(RappTheme.matrix, PhoneCard(item: withFiles(3), onOpen: null, onButton: () {})));
    expect(find.textContaining('交出了'), findsNothing);
  });

  testWidgets('the Host Agent terminal has the Host mark on its card and its row, and says so', (tester) async {
    final h = tester.ensureSemantics();
    HomeItem done({required bool host}) => HomeItem(
        kind: HomeKind.done, id: 'term\nm1\nterm:pty:a', lamp: Lamp.idle, what: '做完了', program: 'Claude', device: 'mac2', line: 'ok',
        since: 1, button: HomeButton.gotIt, sessionKey: 'k', hostAgent: host);
    await tester.pumpWidget(wrap(RappTheme.matrix, Column(children: [
      PhoneCard(item: done(host: true), onOpen: () {}, onButton: () {}),
      PhoneRow(item: done(host: true), onTap: () {}),
    ])));
    expect(find.text('Host'), findsNWidgets(2));
    expect(find.bySemanticsLabel(RegExp('^Host，做完了')), findsWidgets);
    await tester.pumpWidget(wrap(RappTheme.matrix, PhoneCard(item: done(host: false), onOpen: () {}, onButton: () {})));
    expect(find.text('Host'), findsNothing);
    expect(tester.takeException(), isNull);
    h.dispose();
  });

  test('phoneWhen: today the time, yesterday 昨天, earlier the date', () {
    final now = DateTime(2026, 3, 1, 0, 5);
    String when(DateTime d) => phoneWhen(d.millisecondsSinceEpoch ~/ 1000, now);
    expect(when(DateTime(2026, 3, 1, 0, 4)), '00:04');
    expect(when(DateTime(2026, 2, 28, 23, 59)), '昨天 23:59');
    expect(when(DateTime(2026, 2, 27, 8, 3)), '2月27日 08:03');
    expect(when(DateTime(2025, 12, 31, 8, 3)), '2025年12月31日 08:03');
  });

  testWidgets('a message says when it was sent, on the card and in the row; other things do not', (tester) async {
    final h = tester.ensureSemantics();
    final at = DateTime(2020, 12, 4, 23, 17);
    await tester.pumpWidget(wrap(RappTheme.values.first, Column(children: [
      PhoneCard(item: message(at), onOpen: null, onButton: () {}),
      PhoneRow(item: message(at), onTap: () {}),
      PhoneRow(item: item(), onTap: () {}),
    ])));
    expect(find.text('消息 · mac2 · 2020年12月4日 23:17'), findsNWidgets(2));
    expect(find.text('在等确认 · Claude · mac2'), findsOneWidget);
    // Nothing to open: the button's own label joins the card's.
    expect(tester.getSemantics(find.byType(PhoneCard)).label, startsWith('消息，mac2，2020年12月4日 23:17，都好'));
    h.dispose();
  });

  testWidgets('a terminal with a name says it, on the card and in the row', (tester) async {
    final h = tester.ensureSemantics();
    await tester.pumpWidget(wrap(RappTheme.values.first, Column(children: [
      PhoneCard(item: item(term: 'taichi-mori'), onOpen: () {}, onButton: () {}),
      PhoneRow(item: item(term: 'taichi-mori'), onTap: () {}),
    ])));
    expect(find.text('在等确认 · Claude · taichi-mori · mac2'), findsNWidgets(2));
    expect(find.bySemanticsLabel(RegExp('^在等确认，Claude，taichi-mori 在 mac2，$goLookLine')), findsNWidgets(2));
    expect(tester.takeException(), isNull);
    h.dispose();
  });

  testWidgets('who opened the terminal is the last line, on the card and in the row, and is spoken', (tester) async {
    final h = tester.ensureSemantics();
    await tester.pumpWidget(wrap(RappTheme.values.first, Column(children: [
      PhoneCard(item: item(line: '要删文件', by: '由 boss 开的'), onOpen: () {}, onButton: () {}),
      PhoneRow(item: item(line: '要删文件', by: '由 boss 开的'), onTap: () {}),
    ])));
    final words = find.text('由 boss 开的'), line = find.text('要删文件');
    expect(words, findsNWidgets(2));
    final muted = RappTokens.of(tester.element(words.first)).muted;
    for (var i = 0; i < 2; i++) {
      expect(tester.getTopLeft(words.at(i)).dy, greaterThanOrEqualTo(tester.getBottomLeft(line.at(i)).dy));
      expect(tester.widget<Text>(words.at(i)).style?.color, muted);
    }
    expect(find.bySemanticsLabel(RegExp('^在等确认，Claude 在 mac2，要删文件，由 boss 开的')), findsNWidgets(2));
    h.dispose();
  });

  testWidgets('a long name in those words wraps on a small phone at text x2', (tester) async {
    await tester.binding.setSurfaceSize(const Size(320, 568));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final words = '原来由 ${List.filled(8, 'night-build').join(' ')} 开的';
    await tester.pumpWidget(wrap(
        RappTheme.matrix,
        Column(children: [
          PhoneCard(item: item(by: words), onOpen: () {}, onButton: () {}),
          PhoneRow(item: item(by: words), onTap: () {}),
        ]),
        size: const Size(320, 568),
        scale: 2));
    expect(tester.takeException(), isNull);
    expect(find.text(words), findsNWidgets(2));
    for (final w in tester.widgetList<Text>(find.text(words))) {
      expect((w.maxLines, w.overflow), (null, null));
    }
  });

  testWidgets('a message without a time shows none', (tester) async {
    await tester.pumpWidget(wrap(RappTheme.values.first,
        PhoneRow(item: message(DateTime.fromMillisecondsSinceEpoch(0)), onTap: () {})));
    expect(find.text('消息 · mac2'), findsOneWidget);
  });

  for (final th in RappTheme.values) {
    group(th.name, () {
      testWidgets('buttons are tall enough', (tester) async {
        await tester.binding.setSurfaceSize(const Size(390, 844));
        addTearDown(() => tester.binding.setSurfaceSize(null));
        await tester.pumpWidget(wrap(th, Column(children: [
          PhoneButton(key: const Key('a'), label: '好', onPressed: () {}),
          PhoneButton(key: const Key('b'), label: '好', primary: true, onPressed: () {}),
        ])));
        expect(tester.getSize(find.byKey(const Key('a'))).height, 56);
        expect(tester.getSize(find.byKey(const Key('b'))).height, 64);
      });

      testWidgets('card with empty msg lays out', (tester) async {
        await tester.binding.setSurfaceSize(const Size(390, 844));
        addTearDown(() => tester.binding.setSurfaceSize(null));
        await tester.pumpWidget(wrap(th, PhoneCard(item: item(), onOpen: () {}, onButton: () {})));
        // Bull puts a bell before it (a rich text), so only "contains".
        expect(find.textContaining('在等确认 · Claude · mac2', findRichText: true), findsOneWidget);
        expect(find.text('它没说要做什么。点上面的字进去看。'), findsOneWidget);
        expect(find.text('进去看'), findsOneWidget);
        expect(find.text(''), findsNothing);
      });

      testWidgets('waiting card uses accent edge', (tester) async {
        await tester.binding.setSurfaceSize(const Size(390, 844));
        addTearDown(() => tester.binding.setSurfaceSize(null));
        await tester.pumpWidget(wrap(th, Column(children: [
          PhoneCard(key: const Key('w'), item: item(), onOpen: () {}, onButton: () {}),
          PhoneCard(
              key: const Key('d'),
              item: item(kind: HomeKind.done, line: '好了', button: HomeButton.gotIt),
              onOpen: () {},
              onButton: () {}),
        ])));
        final t = RappTokens.of(tester.element(find.byKey(const Key('w'))));
        BoxDecoration deco(String k) => tester
            .widget<DecoratedBox>(find.descendant(of: find.byKey(Key(k)), matching: find.byType(DecoratedBox)).first)
            .decoration as BoxDecoration;
        final w = deco('w');
        // The attention colour: the accent in every theme but Bull, whose accent is its red (SF-261213-11).
        expect((w.border as Border).top.color, t.attention);
        expect(w.color, t.tint);
        final d = deco('d');
        expect(d.color, t.panel.first);
        expect((d.border as Border).top.color, isNot(t.attention));
      });

      testWidgets('card reads as one sentence', (tester) async {
        await tester.binding.setSurfaceSize(const Size(390, 844));
        addTearDown(() => tester.binding.setSurfaceSize(null));
        final h = tester.ensureSemantics();
        await tester.pumpWidget(wrap(th, PhoneCard(item: item(line: '要删文件'), onOpen: () {}, onButton: () {})));
        expect(tester.getSemantics(find.byType(PhoneCard)).label, '在等确认，Claude 在 mac2，要删文件');
        h.dispose();
      });
    });
  }

  // 7e (2026-12-04): the pages use the whole width, landscape included; F4's centred 480 is gone.
  for (final size in const [Size(390, 844), Size(402, 874), Size(874, 402), Size(375, 667)]) {
    testWidgets('page fills the width at ${size.width.toInt()}x${size.height.toInt()}', (tester) async {
      await tester.binding.setSurfaceSize(size);
      addTearDown(() => tester.binding.setSurfaceSize(null));
      await tester.pumpWidget(MediaQuery(
        data: MediaQueryData(size: size),
        child: MaterialApp(
          theme: themeDataFor(RappTheme.avatar),
          home: const PhonePage(child: SizedBox.expand(key: Key('c'))),
        ),
      ));
      final r = tester.getRect(find.byKey(const Key('c')));
      expect(r.left, 0);
      expect(r.width, size.width);
    });
  }

  testWidgets('a float button is a 56 target with a 40 face', (tester) async {
    await tester.binding.setSurfaceSize(const Size(390, 844));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    var taps = 0;
    await tester.pumpWidget(wrap(RappTheme.matrix,
        Center(child: PhoneFloatButton(key: const Key('f'), label: '返回', onPressed: () => taps++))));
    expect(tester.getSize(find.byKey(const Key('f'))).height, 56);
    await tester.tap(find.text('返回'));
    expect(taps, 1);
  });

  testWidgets('matrix wraps not truncates', (tester) async {
    await tester.binding.setSurfaceSize(const Size(375, 667));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    final line = List.filled(40, '字').join();
    await tester.pumpWidget(wrap(RappTheme.matrix, PhoneCard(item: item(line: line), onOpen: () {}, onButton: () {}),
        size: const Size(375, 667), scale: 1.5));
    expect(tester.takeException(), isNull);
    final txt = tester.widget<Text>(find.text(line));
    expect(txt.overflow, isNot(TextOverflow.ellipsis));
    expect(tester.getSize(find.text(line)).height, greaterThan(30));
  });
}
