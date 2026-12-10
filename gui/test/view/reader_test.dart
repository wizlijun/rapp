// The reader's side in Dart (built-in browser spec §5.1, §6): what the shell is given, and what its taps do. The card and the
// outline behave as on the Flutter viewer (session-resources spec §17).
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:fake_async/fake_async.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/view/beside.dart';
import 'package:rapp/view/reader.dart';
import 'package:rapp/view/show_copy.dart';

class _Channel extends Fake implements MobileChannel {
  final opened = <({String id, String path, String? note, Map<String, Object?> doc})>[];
  final states = <Map<String, Object?>>[];
  final told = <String>[];
  final files = <String>[];
  final bus = StreamController<ReaderEvent>.broadcast(sync: true);
  Object? openFails;

  String get id => opened.last.id;
  Map<String, Object?> get state => states.last;

  @override
  Future<void> openReader(String id, String path, {String? note, required String doc}) async {
    if (openFails case final e?) throw e;
    opened.add((id: id, path: path, note: note, doc: jsonDecode(doc) as Map<String, Object?>));
  }

  @override
  Future<void> readerBeside(String id, String state) async => states.add(jsonDecode(state) as Map<String, Object?>);

  @override
  Future<void> readerTell(String id, String text) async => told.add(text);

  @override
  Stream<ReaderEvent> get readerEvents => bus.stream;

  @override
  Future<void> openFile(String path) async => files.add(path);
}

class _Beside implements Beside {
  _Beside({this.card, this.toc, this.why});
  String? card, toc, why;
  var looks = 0, asks = 0;
  Object? lookFails, askFails;

  /// What goes wrong when one of them, by path, is got.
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
  late _Channel ch;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('reader');
    dir = tmp.resolveSymbolicLinksSync();
    ch = _Channel();
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  ViewFile doc(String name, String text, {String? stale, Beside? beside}) {
    File('$dir/$name').writeAsStringSync(text);
    return ViewFile(path: '$dir/$name', source: '/w/docs/$name', device: '111', staleLine: stale, beside: beside);
  }

  /// Lets the looks and gets that follow an open run.
  Future<void> settle() async {
    for (var i = 0; i < 20; i++) {
      await Future<void>.delayed(Duration.zero);
    }
  }

  test('the shell is given the document, read as the viewer read it', () async {
    File('$dir/a.md').writeAsBytesSync([0xEF, 0xBB, 0xBF, ...utf8.encode('# 标题\r\n正文\r'), 0xFF]);
    await openReader(ViewFile(path: '$dir/a.md', source: '/w/docs/a.md', device: '1', staleLine: '这是 12月9日 10:00 取的'),
        ViewKind.markdown, channel: ch);
    final o = ch.opened.single;
    expect(o.path, '$dir/a.md');
    expect(o.note, '这是 12月9日 10:00 取的');
    expect(o.doc, {'kind': 'markdown', 'name': 'a.md', 'ext': 'md', 'text': '# 标题\n正文\n\u{FFFD}', 'lines': false});
  });

  test('text is text, by the extension of its source', () async {
    await openReader(doc('b.RS', 'fn main() {}'), ViewKind.text, channel: ch);
    expect(ch.opened.single.doc['kind'], 'text');
    expect(ch.opened.single.doc['ext'], 'rs');
  });

  test('a card opened by itself keeps its lines', () async {
    final f = doc('x.card.md', '一\n二');
    await openReader(ViewFile(path: f.path, source: '/h/.rapp/files/cards/w/x.md.card.md', device: '1'), ViewKind.markdown, channel: ch);
    expect(ch.opened.single.doc['lines'], true);
  });

  test('a shell that cannot show it says so, and nothing is left listening', () async {
    ch.openFails = PlatformException(code: 'openReader');
    await expectLater(openReader(doc('a.md', 'x'), ViewKind.markdown, channel: ch), throwsA(isA<PlatformException>()));
    expect(ch.bus.hasListener, false);
  });

  test('a card that is there goes to the page, and says when the document is newer', () async {
    Directory('$dir/files/cards/w/docs').createSync(recursive: true);
    final card = File('$dir/files/cards/w/docs/a.md.card.md')..writeAsStringSync('**结论**');
    card.setLastModifiedSync(DateTime(2020));
    await openReader(doc('a.md', '# x', beside: _Beside(card: card.path)), ViewKind.markdown, channel: ch);
    await settle();
    expect(ch.state['card'], {'text': '**结论**', 'old': true, 'lines': true});
    expect(ch.state['ask'], null);
  });

  test('a card that came is shown even when the outline could not be got', () async {
    final card = File('$dir/c.card.md')..writeAsStringSync('卡');
    final b = _Beside(card: card.path, toc: '$dir/t.toc.md')..fetchFails['$dir/t.toc.md'] = const FileError('offline');
    await openReader(doc('a.md', '# x', beside: b), ViewKind.markdown, channel: ch);
    await settle();
    expect(ch.states, isNotEmpty);
    expect((ch.state['card'] as Map)['text'], '卡');
  });

  test('an outline that is there goes to the page', () async {
    final toc = File('$dir/t.toc.md')..writeAsStringSync('- [一](#一)');
    await openReader(doc('a.md', '# 一', beside: _Beside(toc: toc.path)), ViewKind.markdown, channel: ch);
    await settle();
    expect((ch.state['toc'] as Map)['text'], '- [一](#一)');
  });

  test('no card: 「生成卡片」 on Markdown only, and only when a session can be asked', () async {
    await openReader(doc('a.md', '# x', beside: _Beside()), ViewKind.markdown, channel: ch);
    await settle();
    expect(ch.state['ask'], 'can');
    await openReader(doc('b.txt', 'x', beside: _Beside()), ViewKind.text, channel: ch);
    await settle();
    expect(ch.state['ask'], null);
    ch.states.clear();
    await openReader(doc('c.md', 'x'), ViewKind.markdown, channel: ch);
    await settle();
    expect(ch.states, isEmpty, reason: 'nobody to ask: nothing to say');
  });

  test('why it cannot be asked is told, and nothing is sent', () async {
    final b = _Beside(why: '它在等你回答，先去回答');
    await openReader(doc('a.md', 'x', beside: b), ViewKind.markdown, channel: ch);
    await settle();
    ch.bus.add(ReaderAsk(ch.id));
    await settle();
    expect(ch.told, ['它在等你回答，先去回答']);
    expect(b.asks, 0);
  });

  test('a refusal is told, and it can be tried again', () async {
    final b = _Beside()..askFails = const NotAsked('那个会话正忙，等一下再试');
    await openReader(doc('a.md', 'x', beside: b), ViewKind.markdown, channel: ch);
    await settle();
    ch.bus.add(ReaderAsk(ch.id));
    await settle();
    expect(ch.told, ['那个会话正忙，等一下再试']);
    expect(ch.state['ask'], 'can');
  });

  test('asked: the page says so, a card is looked for every 5 seconds, and after 3 minutes no more', () {
    fakeAsync((async) {
      final b = _Beside();
      openReader(doc('a.md', 'x', beside: b), ViewKind.markdown, channel: ch);
      async.flushMicrotasks();
      ch.bus.add(ReaderAsk(ch.id));
      ch.bus.add(ReaderAsk(ch.id));
      async.flushMicrotasks();
      expect(b.asks, 1, reason: 'a second tap while asking is nothing');
      expect(ch.state['said'], '已经请它写了，写好会出现在这里');
      final looks = b.looks;
      async.elapse(const Duration(seconds: 5));
      expect(b.looks, looks + 1);
      async.elapse(const Duration(minutes: 3));
      expect(ch.state['said'], '还没有写好，可以去那个会话看看');
      final after = b.looks;
      async.elapse(const Duration(minutes: 1));
      expect(b.looks, after);
    });
  });

  test('the card that comes while waiting ends the waiting', () {
    fakeAsync((async) {
      final b = _Beside();
      openReader(doc('a.md', 'x', beside: b), ViewKind.markdown, channel: ch);
      async.flushMicrotasks();
      ch.bus.add(ReaderAsk(ch.id));
      async.flushMicrotasks();
      b.card = (File('$dir/c.card.md')..writeAsStringSync('卡')).path;
      async.elapse(const Duration(seconds: 5));
      expect((ch.state['card'] as Map)['text'], '卡');
      final looks = b.looks;
      async.elapse(const Duration(minutes: 4));
      expect(b.looks, looks);
    });
  });

  test('the session ended while waiting: the page says so', () {
    fakeAsync((async) {
      final b = _Beside();
      openReader(doc('a.md', 'x', beside: b), ViewKind.markdown, channel: ch);
      async.flushMicrotasks();
      ch.bus.add(ReaderAsk(ch.id));
      async.flushMicrotasks();
      b.lookFails = const FileError('no session');
      async.elapse(const Duration(seconds: 5));
      expect(ch.state['said'], '那个会话已经结束');
    });
  });

  test('closed: nothing is looked for any more', () {
    fakeAsync((async) {
      final b = _Beside();
      openReader(doc('a.md', 'x', beside: b), ViewKind.markdown, channel: ch);
      async.flushMicrotasks();
      ch.bus.add(ReaderAsk(ch.id));
      async.flushMicrotasks();
      ch.bus.add(ReaderClosed(ch.id));
      final looks = b.looks;
      async.elapse(const Duration(minutes: 4));
      expect(b.looks, looks);
      expect(ch.bus.hasListener, false);
    });
  });

  test('events of another reader are not this one\'s', () async {
    final b = _Beside();
    await openReader(doc('a.md', 'x', beside: b), ViewKind.markdown, channel: ch);
    await settle();
    ch.bus.add(ReaderAsk('someone else'));
    await settle();
    expect(b.asks, 0);
  });

  group('a tapped link to a file of the directory', () {
    test('one that is not here is said to be so', () async {
      await openReader(doc('a.md', 'x'), ViewKind.markdown, channel: ch);
      ch.bus.add(ReaderOpen(ch.id, 'gone.md'));
      await settle();
      expect(ch.told, ['这个文件没有取来']);
    });

    test('Markdown opens in another reader, with the path it has on its device', () async {
      Directory('$dir/sub').createSync();
      File('$dir/sub/图 b.md').writeAsStringSync('# b');
      await openReader(doc('a.md', 'x', stale: '这是 1月1日 00:00 取的'), ViewKind.markdown, channel: ch);
      ch.bus.add(ReaderOpen(ch.id, 'sub/%E5%9B%BE%20b.md'));
      await settle();
      expect(ch.opened, hasLength(2));
      expect(ch.opened.last.path, [dir, 'sub', '图 b.md'].join(Platform.pathSeparator));
      expect(ch.opened.last.doc['name'], '图 b.md');
      expect(ch.opened.last.note, startsWith('这是 '), reason: 'a copy from before says so');
    });

    test('a picture goes to the system preview this segment', () async {
      File('$dir/p.png').writeAsBytesSync([0x89, 0x50]);
      await openReader(doc('a.md', 'x'), ViewKind.markdown, channel: ch);
      ch.bus.add(ReaderOpen(ch.id, 'p.png'));
      await settle();
      expect(ch.files, [[dir, 'p.png'].join(Platform.pathSeparator)]);
    });

    test('one that a link leads out of the directory is not opened', () async {
      File('${tmp.parent.path}/out.md').writeAsStringSync('x');
      Link('$dir/out.md').createSync('../out.md');
      await openReader(doc('a.md', 'x'), ViewKind.markdown, channel: ch);
      ch.bus.add(ReaderOpen(ch.id, 'out.md'));
      await settle();
      expect(ch.opened, hasLength(1));
      expect(ch.told, ['这个文件没有取来']);
    });
  });
}
