import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/term/sgr.dart';
import 'package:rapp/term/term_select.dart';

LineAt at(Map<int, String> rows) =>
    (y) => rows[y] == null ? null : parseRow(rows[y]!);

String what(TermTarget t) => switch (t) {
  UrlTarget() => t.url,
  FileTarget() => t.file.path,
};

TermFile file(String path, List<String> seen) =>
    TermFile(addr: 'rapp://1/t$path', path: path, seen: seen);

/// What of [text] can be opened: the text itself, and where it goes.
List<(String, String)> found(String text, List<TermFile> files) => [
  for (final t in targetsIn(text, files: files))
    (text.substring(t.start, t.end), what(t.target)),
];

void main() {
  test(
    'a wrapped long command copies as one line, trailing spaces trimmed',
    () {
      final rows = {-1: 'cargo build --rel', 0: 'ease   ', 1: 'done  '};
      final s = select(const TermPoint(-1, 0), const TermPoint(1, 5), at(rows));
      expect(
        selectionText(s, at(rows), (y) => y == -1),
        'cargo build --release\ndone',
      );
    },
  );
  test('wide characters count by their first column', () {
    final rows = {0: '中文ab'};
    expect(
      selectionText(
        select(const TermPoint(0, 1), const TermPoint(0, 4), at(rows)),
        at(rows),
        (_) => false,
      ),
      '中文a',
    );
  });
  test('a block selection takes the same columns of every row', () {
    final rows = {0: '0123', 1: 'abcd'};
    final s = select(
      const TermPoint(0, 1),
      const TermPoint(1, 2),
      at(rows),
      block: true,
    );
    expect(selectionText(s, at(rows), (_) => true), '12\nbc');
  });
  test('the selection follows a shift and drops when its text changed', () {
    final before = {0: 'keep', 1: 'x'};
    final s = select(const TermPoint(0, 0), const TermPoint(0, 3), at(before));
    expect(shifted(s, 1, at({-1: 'keep'}))?.anchor.y, -1);
    expect(shifted(s, 1, at({-1: 'other'})), isNull);
  });
  test('select puts the earlier point first', () {
    final s = select(const TermPoint(1, 2), const TermPoint(0, 5), at({}));
    expect((s.anchor.y, s.anchor.x, s.head.y, s.head.x), (0, 5, 1, 2));
  });
  test('paths and urls are one word', () {
    final l = parseRow('see /usr/local/bin/tmux now');
    expect(wordAt(l, 8), (4, 23));
  });
  test('a url across a wrap is one link, trailing dot dropped', () {
    final rows = {0: 'go https://example.com/a', 1: 'b/c. ok'};
    final links = linksIn(0, 1, at(rows), (y) => y == 0);
    expect(links.map((l) => (l.y, l.x0, l.x1, what(l.target))).toList(), [
      (0, 3, 24, 'https://example.com/ab/c'),
      (1, 0, 3, 'https://example.com/ab/c'),
    ]);
  });
  test('an unpaired closing paren is dropped, a paired one kept', () {
    final rows = {0: '(see https://a.io/x) https://a.io/f(1)'};
    final links = linksIn(0, 0, at(rows), (_) => false);
    expect(links.map((l) => what(l.target)).toList(), [
      'https://a.io/x',
      'https://a.io/f(1)',
    ]);
  });
  test('a url ends where Chinese or any other non-ASCII text begins', () {
    for (final (text, url) in [
      (' https://github.com/notifications，或者访问各仓库的', 'https://github.com/notifications'),
      ('打开https://a.io/x。然后', 'https://a.io/x'),
      ('https://a.io/x中文', 'https://a.io/x'),
      ('（https://a.io/x）', 'https://a.io/x'),
      ('“https://a.io/x”', 'https://a.io/x'),
      ('「https://a.io/x」、', 'https://a.io/x'),
      ('https://a.io/x—y', 'https://a.io/x'),
      ('https://a.io/x…', 'https://a.io/x'),
      ('https://a.io/x\u{3000}下一个', 'https://a.io/x'),
      ('https://a.io/x👍', 'https://a.io/x'),
      ('see [https://a.io/x]', 'https://a.io/x'),
      ('https://a.io/w/A_(b)?q=1&r=[2]#%E4%B8%AD', 'https://a.io/w/A_(b)?q=1&r=[2]#%E4%B8%AD'),
      ('https://a.io/x.，', 'https://a.io/x'),
    ]) {
      expect(found(text, const []), [(url, url)], reason: text);
    }
  });
  test('a file is found where its writing stands alone', () {
    final f = [
      file('/w/a/b.md', ['a/b.md']),
    ];
    const yes = ('a/b.md', '/w/a/b.md');
    for (final t in [
      'a/b.md',
      'see a/b.md.',
      'a/b.md:12',
      'a/b.md:12:5',
      '(a/b.md)',
      'Update(a/b.md)',
      '写到a/b.md了',
      'a/b.md, x',
    ]) {
      expect(found(t, f), [yes], reason: t);
    }
    for (final t in [
      'x/a/b.md',
      '/a/b.md',
      './a/b.md',
      '~a/b.md',
      r'\a/b.md',
      '-a/b.md',
      'xa/b.md',
      'a/b.md.bak',
      'a/b.md/c',
      'a/b.mdx',
      'a/b.md-1',
      'a/b.md_',
    ]) {
      expect(found(t, f), isEmpty, reason: t);
    }
    expect(found('xa/b.md a/b.md a/b.md', f), [yes, yes]);
    expect(found('a/b.md', const []), isEmpty);
  });
  test('of two writings where one holds the other the longer counts', () {
    final f = [
      file('/w/b.md', ['docs/b.md']),
      file('/w/my docs/b.md', ['my docs/b.md']),
    ];
    expect(found("open 'my docs/b.md' or docs/b.md", f), [
      ('my docs/b.md', '/w/my docs/b.md'),
      ('docs/b.md', '/w/b.md'),
    ]);
  });
  test('every kind of writing is found', () {
    for (final s in [
      '/x',
      '~/.zshrc',
      './run',
      'docs/说明.md',
      '文档/a说明.md',
      'a/-x.md',
      r'C:\a b\c.md',
      r'src\a.rs',
      'my docs/a b.md',
    ]) {
      final f = [
        file('/w', [s]),
      ];
      expect(found('看 $s:3 and/or', f), [(s, '/w')], reason: s);
    }
  });
  test('a file says how it was written there', () {
    final f = [
      file('/w/a/b.md', ['a/b.md', './a/b.md']),
    ];
    expect(
      [
        for (final t in targetsIn('./a/b.md a/b.md', files: f))
          (t.target as FileTarget).written,
      ],
      ['./a/b.md', 'a/b.md'],
    );
  });
  test('a relative path in full-width brackets: the line is the path alone, the file its absolute one (SF-261213-30)', () {
    const p = 'stat/2026-12-13-writing-structure-report.md';
    final f = [
      file('/r/$p', [p]),
    ];
    for (final text in ['（$p）', '报告写好了（$p）。']) {
      final t = targetsIn(text, files: f).single;
      expect((t.start, t.end), (text.indexOf(p), text.indexOf(p) + p.length), reason: text);
      expect(text.substring(t.start, t.end), p);
      expect(((t.target as FileTarget).file.path, (t.target as FileTarget).written), ('/r/$p', p));
    }
    const dir = TermFile(addr: 'rapp://1/t/r/stat', path: '/r/stat', seen: ['stat/'], dir: true);
    final d = targetsIn('目录（stat/）', files: [dir]).single;
    expect((d.start, d.end, (d.target as FileTarget).file.path), (3, 8, '/r/stat'));
  });
  test('a folder is found where it is written', () {
    const f = TermFile(addr: 'rapp://1/t/w/docs', path: '/w/docs', seen: ['docs/'], dir: true);
    final t = targetsIn('see docs/ now', files: [f]);
    expect([for (final x in t) (x.start, x.end)], [(4, 9)]);
    expect((t.single.target as FileTarget).file.dir, isTrue);
  });
  test('a url comes before a file in it', () {
    final f = [
      file('/a/b.md', ['/a/b.md']),
    ];
    expect(found('/a/b.md https://x.io:/a/b.md', f), [
      ('/a/b.md', '/a/b.md'),
      ('https://x.io:/a/b.md', 'https://x.io:/a/b.md'),
    ]);
  });
  test('a file across a wrap is marked on both rows', () {
    final rows = {0: '看 docs/lo', 1: 'ng.md ok'};
    final f = [
      file('/w/docs/long.md', ['docs/long.md']),
    ];
    final links = linksIn(0, 1, at(rows), (y) => y == 0, files: f);
    expect(links.map((l) => (l.y, l.x0, l.x1, what(l.target))).toList(), [
      (0, 3, 10, '/w/docs/long.md'),
      (1, 0, 5, '/w/docs/long.md'),
    ]);
    // Not wrapped by the terminal: still one word broken by the program, as the device joined it.
    expect(linksIn(0, 1, at(rows), (_) => false, files: f).map((l) => (l.y, l.x0, l.x1)).toList(), [
      (0, 3, 10),
      (1, 0, 5),
    ]);
  });
  test('a file a program broke and indented is marked on every row', () {
    final rows = {0: '  - 图在 /w/proj/out/im', 1: '    ages/a.png，看看', 2: ''};
    final f = [
      file('/w/proj/out/images/a.png', ['/w/proj/out/images/a.png']),
      file('/w/proj/out', ['/w/proj/out/im']),
    ];
    expect(linksIn(0, 2, at(rows), (_) => false, files: f).map((l) => (l.y, l.x0, l.x1, what(l.target))).toList(), [
      (0, 9, 23, '/w/proj/out/images/a.png'),
      (1, 4, 14, '/w/proj/out/images/a.png'),
    ]);
    // Over three rows behind a tree's line, the start above the view.
    final three = {0: '  ⎿  /a/bbbb', 1: '     cccc', 2: '     d.md done'};
    final g = [
      file('/a/bbbbccccd.md', ['/a/bbbbccccd.md']),
    ];
    expect(linksIn(1, 2, at(three), (_) => false, files: g).map((l) => (l.y, l.x0, l.x1)).toList(), [
      (1, 5, 9),
      (2, 5, 9),
    ]);
    // A row that was the whole word goes on into the next: the shorter join still counts.
    final boxed = {0: '│ docs/lo │', 1: '│ ng.md   │', 2: 'x y'};
    final h = [
      file('/w/docs/long.md', ['docs/long.md']),
    ];
    expect(linksIn(0, 2, at(boxed), (_) => false, files: h).map((l) => (l.y, l.x0, l.x1)).toList(), [
      (0, 2, 9),
      (1, 2, 7),
    ]);
    // Words that are no known file are not joined.
    expect(linksIn(0, 1, at({0: 'see a/b', 1: 'c.md'}), (_) => false, files: g), isEmpty);
  });
  test('a url a program broke at the edge is one link; one that fit is not joined', () {
    // A 30-column screen; the program wraps at 28 and indents by 2.
    final rows = {
      0: '⏺ see https://github.com/acme',
      1: '  /proj/pull/12345，好了',
      2: '  done',
    };
    final pad = {for (final e in rows.entries) e.key: e.value.padRight(30)};
    final links = linksIn(0, 2, at(pad), (_) => false);
    expect(links.map((l) => (l.y, l.x0, l.x1, what(l.target))).toList(), [
      (0, 6, 29, 'https://github.com/acme/proj/pull/12345'),
      (1, 2, 18, 'https://github.com/acme/proj/pull/12345'),
    ]);
    // Short of the edge: the row ended for real, the next word is its own.
    final short = {0: '⏺ see https://a.io/x'.padRight(30), 1: '  /etc is a folder'.padRight(30), 2: 'x' * 29};
    expect(linksIn(0, 1, at(short), (_) => false).map((l) => what(l.target)).toList(), ['https://a.io/x']);
    // At the edge but the two words would fit a row: not one word.
    final fits = {0: 'abcdefghijklmnopq https://a.io'.padRight(30), 1: '  /b more'.padRight(30)};
    expect(linksIn(0, 1, at(fits), (_) => false).map((l) => what(l.target)).toList(), ['https://a.io']);
  });
  test('broken words are joined as the device joins them', () {
    expect(brokenWords(['│ docs/lo │', '│ ng.md   │', 'x y']).map((w) => (w.text, w.first)).toList(), [
      ('docs/long.md', 7),
      ('docs/long.mdx', 7),
      ('ng.mdx', 5),
    ]);
  });
  test('triple click takes the whole wrapped line', () {
    final rows = {0: 'aaaa', 1: 'bbbb', 2: 'cc'};
    final r = lineAtPoint(1, (y) => y == 0, at(rows));
    expect((r.$1.y, r.$1.x, r.$2.y, r.$2.x), (0, 0, 1, 3));
  });
  test(
    'selected characters exclude newlines',
    () => expect(selectedChars('中文\nab'), 4),
  );
}
