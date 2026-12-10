// The card and the outline of a document, the same for the Flutter viewer and the reader (reader-toolbar spec §3.3;
// session-resources spec §17).
import 'dart:io';

import 'package:fake_async/fake_async.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/view/beside.dart';
import 'package:rapp/view/doc_companions.dart';
import 'package:rapp/view/show_copy.dart';

class _Beside implements Beside {
  _Beside({this.card, this.toc, this.why});
  String? card, toc, why;
  var looks = 0, asks = 0;
  Object? lookFails, askFails;
  final fetchFails = <String, Object>{};

  @override
  Future<({TermFile? card, TermFile? toc})> look() async {
    looks++;
    if (lookFails case final e?) throw e;
    TermFile? file(String? path) => path == null ? null : TermFile(addr: path, path: path, own: true);
    return (card: file(card), toc: file(toc));
  }

  @override
  Future<String> fetch(TermFile f) async {
    if (fetchFails[f.path] case final e?) throw e;
    return f.path;
  }

  @override
  String? whyNotAsk() => why;

  @override
  Future<void> askForCard() async {
    asks++;
    if (askFails case final e?) throw e;
  }
}

void main() {
  late Directory tmp;
  late String dir;
  late List<String> told;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('companions');
    dir = tmp.resolveSymbolicLinksSync();
    told = [];
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  DocCompanions of(String name, {Beside? beside, bool markdown = true}) {
    File('$dir/$name').writeAsStringSync('# x');
    final f = ViewFile(path: '$dir/$name', source: '/w/docs/$name', device: '1', beside: beside);
    return DocCompanions(() => f, markdown: markdown, tell: told.add);
  }

  Future<void> settle() async {
    for (var i = 0; i < 20; i++) {
      await Future<void>.delayed(Duration.zero);
    }
  }

  test('a card that is there comes, and says when the document is newer', () async {
    Directory('$dir/files/cards/w/docs').createSync(recursive: true);
    final card = File('$dir/files/cards/w/docs/a.md.card.md')..writeAsStringSync('**结论**');
    card.setLastModifiedSync(DateTime(2020));
    final c = of('a.md', beside: _Beside(card: card.path));
    await c.look();
    expect(c.card, (text: '**结论**', old: true, lines: true));
    expect(c.canAsk, false);
  });

  test('a card that came stays even when the outline could not be got', () async {
    final card = File('$dir/c.card.md')..writeAsStringSync('卡');
    final b = _Beside(card: card.path, toc: '$dir/t.toc.md')..fetchFails['$dir/t.toc.md'] = const FileError('offline');
    final c = of('a.md', beside: b);
    await c.look();
    expect(c.card?.text, '卡');
    expect(c.toc, isNull);
  });

  test('an outline that is there comes', () async {
    final toc = File('$dir/t.toc.md')..writeAsStringSync('- [一](#一)');
    final c = of('a.md', beside: _Beside(toc: toc.path));
    await c.look();
    expect(c.toc?.text, '- [一](#一)');
  });

  test('no card: it can be asked for on Markdown only, and only when there is a session', () async {
    final md = of('a.md', beside: _Beside());
    await md.look();
    expect(md.canAsk, true);
    final text = of('b.txt', beside: _Beside(), markdown: false);
    await text.look();
    expect(text.canAsk, false);
    final alone = of('c.md');
    await alone.look();
    expect(alone.canAsk, false);
  });

  test('why it cannot be asked is told, and nothing is sent', () async {
    final b = _Beside(why: '它在等你回答，先去回答');
    final c = of('a.md', beside: b);
    await c.look();
    await c.ask();
    expect(told, ['它在等你回答，先去回答']);
    expect(b.asks, 0);
  });

  test('a refusal is told, and it can be tried again', () async {
    final b = _Beside()..askFails = const NotAsked('那个会话正忙，等一下再试');
    final c = of('a.md', beside: b);
    await c.look();
    await c.ask();
    expect(told, ['那个会话正忙，等一下再试']);
    expect(c.canAsk, true);
    expect(c.asking, false);
  });

  test('asked: it says so, a card is looked for every 5 seconds, and after 3 minutes no more', () {
    fakeAsync((async) {
      final b = _Beside();
      final c = of('a.md', beside: b);
      c.look();
      async.flushMicrotasks();
      c.ask();
      c.ask();
      async.flushMicrotasks();
      expect(b.asks, 1, reason: 'a second tap while asking is nothing');
      expect(c.said, '已经请它写了，写好会出现在这里');
      final looks = b.looks;
      async.elapse(const Duration(seconds: 5));
      expect(b.looks, looks + 1);
      async.elapse(const Duration(minutes: 3));
      expect(c.said, '还没有写好，可以去那个会话看看');
      final after = b.looks;
      async.elapse(const Duration(minutes: 1));
      expect(b.looks, after);
    });
  });

  test('the card that comes while waiting ends the waiting', () {
    fakeAsync((async) {
      final b = _Beside();
      final c = of('a.md', beside: b);
      c.look();
      async.flushMicrotasks();
      c.ask();
      async.flushMicrotasks();
      b.card = (File('$dir/c.card.md')..writeAsStringSync('卡')).path;
      async.elapse(const Duration(seconds: 5));
      expect(c.card?.text, '卡');
      final looks = b.looks;
      async.elapse(const Duration(minutes: 4));
      expect(b.looks, looks);
    });
  });

  test('the session ended while waiting: it says so', () {
    fakeAsync((async) {
      final b = _Beside();
      final c = of('a.md', beside: b);
      c.look();
      async.flushMicrotasks();
      c.ask();
      async.flushMicrotasks();
      b.lookFails = const FileError('no session');
      async.elapse(const Duration(seconds: 5));
      expect(c.said, '那个会话已经结束');
    });
  });

  test('disposed: nothing is looked for any more, nobody is told', () {
    fakeAsync((async) {
      final b = _Beside();
      final c = of('a.md', beside: b);
      var changes = 0;
      c.addListener(() => changes++);
      c.look();
      async.flushMicrotasks();
      c.ask();
      async.flushMicrotasks();
      c.dispose();
      final looks = b.looks, seen = changes;
      async.elapse(const Duration(minutes: 4));
      expect(b.looks, looks);
      expect(changes, seen);
    });
  });

  test('every change is told to who listens', () async {
    final c = of('a.md', beside: _Beside());
    var changes = 0;
    c.addListener(() => changes++);
    await c.look();
    expect(changes, greaterThan(0));
  });
}
