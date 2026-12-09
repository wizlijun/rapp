// Markdown and plain text as blocks (session-resources spec §16).
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/view/md_blocks.dart';

String words(List<MdRun> runs) => [for (final r in runs) r.picture == null ? r.text : '<${r.picture}>'].join();

/// A block with what it is in, as a line: `>` a quote, the marker of an item, `_` before an item's other blocks.
String line(MdBlock b) => [
      for (final l in b.leads)
        l.quote
            ? '>'
            : l.done != null
                ? '[${l.done! ? 'x' : ' '}]'
                : l.marker ?? '_',
      switch (b) {
        MdHeading(:final level, :final title) => 'h$level $title',
        MdPara(:final runs) => words(runs),
        MdCode(:final text) => 'code:$text',
        MdTable(:final rows) => 'table:${[for (final r in rows) r.map(words).join('|')].join('/')}',
        MdRule() => '---',
        MdPlain(:final text) => text,
      },
    ].join(' ');

List<String> lines(String text) => [for (final b in parseMarkdown(text)) line(b)];

List<MdRun> runs(String text) => (parseMarkdown(text).single as MdPara).runs;

List<MdBlock> _breaks(String text) => throw StateError('too much');

/// Never ends; the file named [path] grows as long as it goes on.
List<MdBlock> _endless(String path) {
  for (;;) {
    File(path).writeAsStringSync('x', mode: FileMode.append);
  }
}

void main() {
  test('headings have a level and a title', () {
    expect(lines('# A **b** `c`\n\ntext\n\nUnder\n---\n\n### [l](x.md) ![p](p.png)'), ['h1 A b c', 'text', 'h2 Under', 'h3 l']);
  });

  test('lists are one block for each item, with what it is in', () {
    expect(lines('- a\n  - b\n    1. c\n    2. d\n- e'), ['• a', '_ • b', '_ _ 1. c', '_ _ 2. d', '• e']);
    expect(lines('9. a\n10. b'), ['9. a', '10. b']);
    expect(parseMarkdown('9. a\n10. b').first.leads.single.chars, 3);
    expect(lines('- [ ] a\n- [x] b\n- c'), ['[ ] a', '[x] b', '• c']);
    expect(lines('- [x] a\n\n- [ ] b'), ['[x] a', '[ ] b']);
    expect(lines('- a\n\n  more\n\n  ```\n  x\n  ```\n- > q'), ['• a', '_ more', '_ code:x', '• > q']);
    expect(lines('-\n- a'), ['• ', '• a']);
    expect([for (final b in parseMarkdown('- a\n  - b\n- c\n\nd')) b.joins], [true, true, false, false]);
    expect([for (final b in parseMarkdown('- a\n\n- b')) b.joins], [false, false]);
  });

  test('quotes, rules, code and tables', () {
    expect(lines('> a\n>\n> > b\n\n***'), ['> a', '> > b', '---']);
    expect(lines('```dart\na <b> &amp;\n\n  c\n```\n\n    d'), ['code:a <b> &amp;\n\n  c', 'code:d']);
    expect(lines('|a|b|\n|:-:|--|\n|1|**2**|\n|3|'), ['table:a|b/1|2/3|']);
    expect((parseMarkdown('|a|b|\n|:-:|--|\n|1|2|').single as MdTable).aligns, ['center', null]);
    expect(lines('|a|\n|-|'), ['table:a']);
  });

  test('the looks of words', () {
    final r = runs('a **b _c_** ~~d~~ `e*f*`');
    expect([for (final x in r) (x.text, x.bold, x.italic, x.strike, x.code)], [
      ('a ', false, false, false, false),
      ('b ', true, false, false, false),
      ('c', true, true, false, false),
      (' ', false, false, false, false),
      ('d', false, false, true, false),
      (' ', false, false, false, false),
      ('e*f*', false, false, false, true),
    ]);
  });

  test('a line of the source ends with a blank, but not between Chinese characters', () {
    expect(words(runs('one\ntwo')), 'one two');
    expect(words(runs('第一行\n第二行，\n第三行')), '第一行第二行，第三行');
    expect(words(runs('第一行\ntwo')), '第一行 two');
    expect(words(runs('one  \ntwo')), 'one\ntwo');
  });

  test('HTML is shown as it is written, but for pictures, line breaks and comments', () {
    expect(lines('a <b>c</b> d'), ['a <b>c</b> d']);
    expect(lines('<div align="center">\n  <IMG width="3" src="img/a.png" alt="A">\n</div>'), ['<div align="center">\n<img/a.png>\n</div>']);
    expect(lines("a<br>b<br/>c <img src='p.png'/> <img alt=x> <!-- no\n -->d"), ['a\nb\nc <p.png> <img alt=x> d']);
    expect(lines('<!-- one\n\ntwo -->\n\nx'), ['x']);
    expect(lines('<script>alert(1)</script>'), ['<script>alert(1)</script>']);
    // Not HTML at all.
    expect(lines(r'\<br> &lt;br&gt; `<br>`'), ['<br> <br> <br>']);
  });

  test('links lead to the web or to a file', () {
    List<String?> links(String text) => [for (final r in runs(text)) if (r.link != null) r.link];
    expect(links('[a](https://h/x) [b](sub/b.md#top) [c](HTTP://h/) <https://h/y>'), ['https://h/x', 'sub/b.md#top', 'HTTP://h/', 'https://h/y']);
    expect(links('[a](javascript:x) [b](mailto:a@b.c) [d](tel:1) [e]() [f](file:///etc/hosts)'), isEmpty);
    expect(links('[a](#top) [b](#第-1-节)').map((l) => Uri.decodeComponent(l!)), ['#top', '#第-1-节']);
    expect(links('看https://h.com/x，然后 (https://h.com/y). `https://h.com/z`'), ['https://h.com/x', 'https://h.com/y']);
    expect(links('https://h.com/x或者https://h.com/y—z'), ['https://h.com/x', 'https://h.com/y']);
    final r = runs('[![p](p.png)](https://h/)').single;
    expect((r.picture, r.text, r.link), ('p.png', 'p', 'https://h/'));
  });

  test('headings are called as GitHub does', () {
    Map<String, int> names(String text) => headingNames(parseMarkdown(text));
    expect(names('# Hello, World!\n\ntext\n\n## 第 1 节：开始（上）\n\n### a_b `c.d` - **E**'), {'hello-world': 0, '第-1-节开始上': 2, 'a_b-cd---e': 3});
    expect(names('# a\n\n# A\n\n# a-1\n\n# a\n\n# ![](p.png)'), {'a': 0, 'a-1': 1, 'a-1-1': 2, 'a-2': 3});
  });

  test('in a card each line of the source is one', () {
    List<String> card(String text) => [for (final b in parseCard(text)) line(b)];
    expect(card('结论\n· 一 https://h.com/x\n  ⚠ **二\n三**\n\n- a\n  b'), ['结论\n· 一 https://h.com/x\n⚠ 二\n三', '• a\nb']);
    expect(lines('结论\n· 一'), ['结论 · 一']);
  });

  test('parsed apart from the app: what breaks or never ends is shown as it is written', () async {
    expect(line((await parseApart('# a')).single), 'h1 a');
    expect([for (final b in await parseApart('# a\nb', parse: _breaks)) line(b)], ['# a\nb']);
    final dir = Directory.systemTemp.createTempSync('md_blocks_test');
    addTearDown(() async {
      for (var i = 0; i < 10; i++) {
        try {
          if (dir.existsSync()) dir.deleteSync(recursive: true);
          break;
        } on FileSystemException {
          await Future<void>.delayed(const Duration(milliseconds: 50));
        }
      }
    });
    final path = '${dir.path}/grows';
    expect(line((await parseApart(path, parse: _endless, limit: const Duration(seconds: 1))).single), path);
    await Future<void>.delayed(const Duration(milliseconds: 200));
    final size = File(path).lengthSync();
    expect(size, greaterThan(0));
    await Future<void>.delayed(const Duration(milliseconds: 300));
    expect(File(path).lengthSync(), size, reason: 'it has been stopped');
  });

  test('CRLF', () {
    expect(lines('# a\r\n\r\n- b\r\n- c\r\n'), ['h1 a', '• b', '• c']);
  });

  test('no block is long, and nothing is lost', () {
    const long = 60000;
    final para = parseMarkdown('字' * long);
    expect(para.length, greaterThan(10));
    expect(para.map((b) => words((b as MdPara).runs)).join(), '字' * long);
    expect([for (final b in para) b.joins], [for (var i = 1; i < para.length; i++) true, false]);

    final code = [for (var i = 0; i < 1000; i++) 'line $i'].join('\n');
    final parts = parseMarkdown('```\n$code\n```');
    expect(parts.length, greaterThan(5));
    expect(parts.map((b) => (b as MdCode).text).join('\n'), code);

    final table = parseMarkdown('|n|\n|-|\n${[for (var i = 0; i < 100; i++) '|$i|\n'].join()}').cast<MdTable>();
    expect(table, hasLength(3));
    expect([for (final t in table) words(t.rows.first.single)], ['n', 'n', 'n']);
    expect([for (final t in table) for (final r in t.rows.skip(1)) words(r.single)], [for (var i = 0; i < 100; i++) '$i']);

    // A cell that is too long for one: nothing of it is left out.
    final cell = 'word ' * 1500;
    final parted = parseMarkdown('|a|b|\n|-|-|\n|${cell}end|x<br>y ![pic](p.png)|').cast<MdCode>();
    expect(parted.map((b) => b.text).join().replaceAll('\n', ''), 'a | b${cell}end | x y pic');

    // Wider than anyone can read: its words, in lines.
    expect(parseMarkdown('${'|a' * 200}|\n${'|-' * 200}|\n${'|1' * 200}|').first, isA<MdCode>());
  });

  test('plain text', () {
    final text = [for (var i = 0; i < 1000; i++) i % 7 == 0 ? '' : '  line $i'].join('\n');
    final blocks = parsePlain(text).cast<MdPlain>();
    expect(blocks.length, greaterThan(5));
    expect(blocks.map((b) => b.text).join('\n'), text);
    // One line without an end, with characters that are two units long.
    final line = 'a${'😀' * 10000}';
    final cut = parsePlain(line).cast<MdPlain>();
    expect(cut.map((b) => b.text).join(), line);
    expect(cut.every((b) => b.text.runes.every((r) => r < 0xD800 || r > 0xDFFF)), isTrue);
    expect((parsePlain('').single as MdPlain).text, '');
  });
}
