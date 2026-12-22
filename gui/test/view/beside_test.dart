// The card and the outline beside a document, and asking its session for a card (session-resources spec §7, §17).
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/view/beside.dart';

import '../fakes.dart';

class _Get implements FileGet {
  _Get(this.done);
  @override
  final Future<GotFile> done;
  @override
  void stop() {}
}

class _Files implements FilesApi {
  FileList? answer = const FileList([]);
  Object? fails;
  final gets = <(String, String, int?, bool)>[];
  Future<GotFile> Function() getting = () async => const GotFile('/c/x');

  @override
  Future<FileList?> list(String device, String term) async {
    expect((device, term), ('m1', 'term:pty:a'));
    if (fails case final e?) throw e;
    return answer;
  }

  @override
  FileGet get(String device, String addr, {int? askOver, bool refs = false, void Function(int got, int size)? onProgress}) {
    gets.add((device, addr, askOver, refs));
    return _Get(getting());
  }

@override
  FilePreviewGet preview(String device, String addr,
          {void Function(int pct, int ahead)? onMaking, void Function(int got, int size)? onProgress}) =>
      throw UnimplementedError();

  @override
  Future<({String app, String name})> openThere(String device, String addr) => throw UnimplementedError();

  @override
  Future<DirListing> listDir(String device, String addr) async => throw const FileError('unknown op');

  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) =>
      throw UnimplementedError();
}

TermFile _file(String path, {bool own = true}) => TermFile(addr: 'rapp://m1/term:pty:a/$path', path: path, how: 'said', own: own);

void main() {
  late FakeTransport t;
  late HubClient hub;
  late _Files files;
  late int ended;

  setUp(() {
    t = FakeTransport();
    hub = HubClient(t);
    files = _Files();
    ended = 0;
  });

  SessionBeside of(String source) =>
      SessionBeside(api: files, hub: hub, device: 'm1', term: 'term:pty:a', source: source, askOver: () => 7, ended: () => ended++);

  group('look', () {
    Future<(String?, String?)> look(String source, List<TermFile> items) async {
      files.answer = FileList(items);
      final (:card, :toc) = await of(source).look();
      return (card?.path, toc?.path);
    }

    test('knows a companion by the end of its path, when it is in the data of the device', () async {
      const card = '/d/rapp/files/cards/t/a.md.card.md', toc = '/d/rapp/files/cards/t/a.md.toc.md';
      expect(await look('/t/a.md', [_file('/t/a.md', own: false), _file(toc), _file(card)]), (card, toc));
      expect(await look('/t/a.md', [_file(card)]), (card, null));
      for (final other in ['/x/t/a.md', '/a.md', '/t/b.md', '/t/a', '/T/a.md']) {
        expect(await look(other, [_file(card), _file(toc)]), (null, null), reason: other);
      }
      expect(await look('/t/a.md', [_file(card, own: false), _file('/t/a.md.card.md')]), (null, null));
      expect(await look('/t/a.md', const []), (null, null));
    });

    test('so on Windows', () async {
      const card = r'C:\Users\x\rapp\files\cards\C\t\a.md.card.md';
      for (final (source, path) in [
        (r'C:\t\a.md', card),
        (r'\\?\C:\t\a.md', r'\\?\' + card),
        (r'C:\t\a.md', r'\\?\' + card),
      ]) {
        expect(await look(source, [_file(path)]), (path, null), reason: source);
      }
      expect(await look(r'D:\t\a.md', [_file(card)]), (null, null));
    });

    test('elsewhere a backslash is a letter of a name', () async {
      const card = r'/d/files/cards/t/a\b.md.card.md';
      expect(await look(r'/t/a\b.md', [_file(card)]), (card, null));
      expect(await look('/t/a/b.md', [_file(card)]), (null, null));
    });

    test('fails with the word of the device', () async {
      files.fails = HubException('no session');
      await expectLater(of('/t/a.md').look(), throwsA(isA<FileError>().having((e) => e.why, 'why', 'no session')));
    });

    test('fails when the device is too old to say what it has', () async {
      files.answer = null;
      await expectLater(of('/t/a.md').look(), throwsA(isA<FileError>()));
    });
  });

  test('a companion is no document that has one', () {
    expect(isCompanion('/d/files/cards/t/a.md.card.md'), isTrue);
    expect(isCompanion(r'C:\d\files\cards\C\t\a.md.toc.md'), isTrue);
    for (final p in ['/d/files/cards/t/a.md', '/d/myfiles/cards/a.toc.md', '/t/a.card.md', '/t/a.md']) {
      expect(isCompanion(p), isFalse, reason: p);
    }
  });

  test('neither a companion nor a document on a network share of Windows can have one', () {
    for (final p in ['/d/files/cards/t/a.md.card.md', r'\\?\UNC\server\share\a.md', r'\\server\share\a.md']) {
      expect(canHaveCompanions(p), isFalse, reason: p);
    }
    for (final p in ['/t/a.md', '/t/a.card.md', r'\\?\C:\t\a.md', r'C:\t\a.md', r'/t/\\a.md']) {
      expect(canHaveCompanions(p), isTrue, reason: p);
    }
  });

  test('fetch gets the copy as any other file, and tells that it came', () async {
    expect(await of('/t/a.md').fetch(_file('/d/x')), '/c/x');
    expect(files.gets, [('m1', 'rapp://m1/term:pty:a//d/x', 7, false)]);
    expect(ended, 1);
    files.getting = () async => throw const FileTooBig(8);
    await expectLater(of('/t/a.md').fetch(_file('/d/x')), throwsA(isA<FileTooBig>()));
    expect(ended, 2);
  });

  group('cardRequest', () {
    test('is one line, with the path quoted', () {
      String request(String p) => '请给 $p 写一张卡片：第一行写结论，全文不超过 100 字、6 行。写好后把卡片内容从标准输入传给这条命令：rapp res card $p';
      expect(cardRequest('/t/a b.md'), request("'/t/a b.md'"));
      expect(cardRequest(r"/t/it's $(x).md"), request(r"'/t/it'\''s $(x).md'"));
      expect(cardRequest(r'\\?\C:\t\a.md'), request(r"'C:\t\a.md'"));
    });

    test('a name with a control character is refused, and one that makes it too long', () {
      for (final c in [0, 9, 10, 13, 0x1b, 0x7f, 0x9b, 0x2028, 0x2029]) {
        expect(() => cardRequest('/t/a${String.fromCharCode(c)}b.md'), throwsFormatException, reason: '$c');
      }
      expect(() => cardRequest('/t/${'中' * 500}.md'), throwsFormatException);
      expect(cardRequest('/t/${'中' * 400}.md'), isNotEmpty);
    });
  });

  group('asking', () {
    const ps = {'state': 'idle', 'app': 'claude', 'seq': 4};

    /// The device's list of sessions, with ours in it as [row] says; null: without it.
    Future<void> list(Map<String, Object?>? row) async {
      t.emit({
        'event': 'terms',
        'id': 'm1',
        'terms': [
          {'id': 'term:pty:b', 'ps': ps, 'shell': false, 'reply': true},
          if (row != null) {'id': 'term:pty:a', ...row},
        ],
      });
      await pumpEventQueue();
    }

    test('whyNotAsk', () async {
      const tool = '那个会话里没有能写卡片的 AI 工具';
      final b = of('/t/a.md');
      expect(b.whyNotAsk(), '连不上对方', reason: 'nothing is known of its sessions');
      for (final (row, why) in <(Map<String, Object?>?, String?)>[
        ({'ps': ps, 'shell': false, 'reply': true}, null),
        ({'ps': {...ps, 'state': 'working'}, 'shell': false, 'reply': true}, null),
        ({'shell': false, 'reply': true}, tool),
        ({'ps': ps, 'shell': true, 'reply': true}, tool),
        ({'ps': ps, 'reply': true}, tool),
        ({'ps': ps, 'shell': false}, tool),
        ({'ps': {...ps, 'state': 'blocked'}, 'shell': false, 'reply': true}, '它在等你回答，先去回答'),
        ({'ps': ps, 'shell': false, 'reply': true, 'dead': true}, '那个会话已经结束'),
        (null, '那个会话已经结束'),
      ]) {
        await list(row);
        expect(b.whyNotAsk(), why, reason: '$row');
      }
      await list({'ps': ps, 'shell': false, 'reply': true});
      expect(of('/t/a\nb.md').whyNotAsk(), '这个文件名没法写进命令');
      t.emit({'event': 'terms', 'id': 'm1', 'error': 'offline'});
      await pumpEventQueue();
      expect(b.whyNotAsk(), '连不上对方');
    });

    /// Asks for a card of a device that says it has version [v].
    Future<({Future<void> done})> ask(String v) async {
      t.sent.clear();
      final done = of('/t/a.md').askForCard();
      done.ignore();
      expect(t.sent.single, {'cmd': 'apps', 'id': 'm1', 'req': anything});
      final req = t.sent.single['req'];
      t.sent.clear();
      t.emit({'event': 'apps', 'id': 'm1', 'apps': const [], 'version': v, 'req': req});
      await pumpEventQueue();
      return (done: done);
    }

    test('a device from before the command is told of, and nothing is sent to the session', () async {
      await list({'ps': ps, 'shell': false, 'reply': true});
      for (final v in ['0.15.147', '0.15.161']) {
        await expectLater((await ask(v)).done, throwsA(isA<NotAsked>().having((e) => e.words, 'words', '对方的 rApp 升级到 0.15.162 才能写卡片')));
        expect(t.sent, isEmpty, reason: v);
      }
    });

    test('askForCard sends once, for the state that was seen', () async {
      for (final v in ['0.15.162', '0.16.0', null]) {
        await list({'ps': ps, 'shell': false, 'reply': true});
        t.sent.clear();
        final done = of('/t/a.md').askForCard();
        final req = t.sent.single['req'];
        t.sent.clear();
        // It went on meanwhile.
        await list({'ps': {...ps, 'seq': 5}, 'shell': false, 'reply': true});
        t.emit(v == null ? {'event': 'error', 'req': req, 'error': 'offline'} : {'event': 'apps', 'id': 'm1', 'apps': const [], 'version': v, 'req': req});
        await pumpEventQueue();
        expect(t.sent, [
          {'cmd': 'reply_term', 'id': 'm1', 'term': 'term:pty:a', 'seq': 4, 'text': cardRequest('/t/a.md'), 'enter': true, 'req': anything},
        ], reason: '$v');
        t.emit({'event': 'term_replied', 'id': 'm1', 'term': 'term:pty:a', 'req': t.sent.single['req']});
        await done;
        expect(t.sent, hasLength(1));
      }
    });

    test('a refusal is said, and nothing is sent again', () async {
      await list({'ps': ps, 'shell': false, 'reply': true});
      for (final (error, words) in [
        ('changed', '那个会话正忙，等一下再试'),
        ('typed', '那个会话里有人打过字，去那里说吧'),
        ('timed out', '没成功，去那个会话看看'),
      ]) {
        final (:done) = await ask('0.15.162');
        t.emit({'event': 'error', 'req': t.sent.single['req'], 'error': error});
        await expectLater(done, throwsA(isA<NotAsked>().having((e) => e.words, 'words', words)));
        expect(t.sent, hasLength(1));
      }
    });
  });

  // Live documents step 2 (spec §9.6).
  group('notes', () {
    const ps = {'state': 'idle', 'app': 'claude', 'seq': 4};
    Future<void> list(Map<String, Object?> row) async {
      t.emit({'event': 'terms', 'id': 'm1', 'terms': [{'id': 'term:pty:a', ...row}]});
      await pumpEventQueue();
    }

    test('one line that says there are some, with the path quoted', () {
      expect(notesRequest('/t/a b.md', 3), "「a b.md」有 3 条新批注。运行 rapp doc notes '/t/a b.md' 看，改完用 rapp doc reply 回答。");
      expect(notesRequest(r"/t/it's $(x).md", 1), contains(r"rapp doc notes '/t/it'\''s $(x).md' 看"));
      expect(notesRequest(r'\\?\C:\t\a.md', 1), "「a.md」有 1 条新批注。运行 rapp doc notes 'C:\\t\\a.md' 看，改完用 rapp doc reply 回答。");
    });

    test('a name with a control character is refused, and one that makes it too long', () {
      for (final c in [0, 9, 10, 13, 0x1b, 0x7f, 0x9b, 0x2028, 0x2029]) {
        expect(() => notesRequest('/t/a${String.fromCharCode(c)}b.md', 1), throwsFormatException, reason: '$c');
      }
      expect(() => notesRequest('/t/${'中' * 1000}.md', 1), throwsFormatException);
      expect(of('/t/a\nb.md').handWords(1), isNull);
    });

    test('only an AI tool that is not waiting for an answer is told', () async {
      final b = of('/t/a.md');
      await list({'ps': ps, 'shell': true, 'reply': true});
      expect(b.whyNotHand(1), '那个会话里没有 AI 工具');
      await list({'ps': {...ps, 'state': 'blocked'}, 'shell': false, 'reply': true});
      expect(b.whyNotHand(1), '它在等你回答，先去回答');
      await list({'ps': ps, 'shell': false, 'reply': true});
      expect(b.whyNotHand(1), isNull);
    });

    test('told once, for the state that was seen; a refusal has its words', () async {
      await list({'ps': ps, 'shell': false, 'reply': true});
      t.sent.clear();
      final done = of('/t/a.md').handNotes(2);
      expect(t.sent.single, containsPair('seq', 4));
      expect(t.sent.single, containsPair('text', notesRequest('/t/a.md', 2)));
      final said = expectLater(done, throwsA(isA<NotAsked>().having((e) => e.words, 'words', '那个会话正忙，等一下再试')));
      t.emit({'event': 'error', 'req': t.sent.single['req'], 'error': 'changed'});
      await said;
    });
  });
}
