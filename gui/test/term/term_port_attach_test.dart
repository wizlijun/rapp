import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_copy.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/term/attach_source.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/term/term_session_port.dart';

import 'term_session_port_test.dart' show Worker, line, pane, pumpUntil;

class FakePut implements FilePut {
  FakePut(this.device, this.term, this.file, this.again, this.onProgress);
  final String device, term, file;
  final bool again;
  final void Function(int sent, int size)? onProgress;
  final _done = Completer<String>();
  bool stopped = false;

  /// How it ends when it is stopped; null: not yet.
  String? onStop = 'broken off';

  String get name => file.split(RegExp(r'[/\\]')).last;
  void land() => _done.complete('/far/$name');
  void fail(String why) => _done.completeError(FileError(why));

  @override
  Future<String> get done => _done.future;
  @override
  void stop() {
    stopped = true;
    if (onStop case final why? when !_done.isCompleted) fail(why);
  }
}

class FakeFiles implements FilesApi {
  final puts = <FakePut>[];

  /// Each put lands at once.
  bool lands = false;

  @override
  Future<FileList?> list(String device, String term) async => null;
  @override
  FileGet get(String device, String addr, {int? askOver, bool refs = false, void Function(int got, int size)? onProgress}) => throw UnimplementedError();
@override
  FilePreviewGet preview(String device, String addr,
          {void Function(int pct, int ahead)? onMaking, void Function(int got, int size)? onProgress}) =>
      throw UnimplementedError();

  @override
  Future<({String app, String name})> openThere(String device, String addr) => throw UnimplementedError();

  @override
  Future<DirListing> listDir(String device, String addr) async => throw const FileError('unknown op');
  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) {
    puts.add(FakePut(device, term, file, again, onProgress));
    if (lands) puts.last.land();
    return puts.last;
  }
}

class FakeSource implements AttachSource {
  SessionCopy? copy;
  int reads = 0;

  /// What reading it fails with.
  Object? broken;
  List<String> picked = const [];
  final asked = <AttachKind>[];
  Completer<void>? gate;

  /// Reading the clipboard takes until this completes.
  Completer<void>? reading;

  /// Getting the files takes until this completes, and is told.
  Completer<void>? loading;

  /// What a pick fails with.
  Object? pickFails;
  @override
  bool givesCopies = false;

  @override
  Future<SessionCopy?> clipboard({void Function()? coming}) async {
    reads++;
    await reading?.future;
    if (loading case final l?) {
      await null;
      coming?.call();
      await l.future;
    }
    if (broken case final e?) throw e;
    return copy;
  }
  @override
  Future<List<String>> pick(AttachKind kind, {void Function()? coming}) async {
    asked.add(kind);
    await gate?.future;
    if (loading case final l?) {
      coming?.call();
      await l.future;
    }
    if (pickFails case final e?) throw e;
    return picked;
  }

  @override
  List<AttachKind> get kinds => const [AttachKind.files];
}

const key = '111/term:pty:a';

void main() {
  late Directory tmp;
  late Worker w;
  late FakeFiles files;
  late FakeSource source;
  late TermSessionPort port;
  late List<SessionEvent> events;

  /// What the terminal answers a paste with; null: the link goes instead.
  late Map<String, Object?>? answer;

  String at(String name, [String text = 'x']) {
    final f = File('${tmp.path}/$name')..createSync(recursive: true);
    f.writeAsStringSync(text);
    return f.path;
  }

  Directory staged() => Directory('${tmp.path}/pasted');
  int copies() => staged().existsSync() ? staged().listSync(recursive: true).whereType<File>().length : 0;

  Future<void> start(Object sid, {bool here = false, String term = 'term:pty:a', String k = key}) async {
    port.bind(sid, key: k, device: '111', term: term, here: here);
    await port.start(StartArgs(sid, w.srv.port, 'tk', 'x', 0, 'x'));
    port.view(sid, 3, 80, 24);
    await pumpUntil(() => port.panes(sid).isNotEmpty);
  }

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('term_port_attach_test');
    answer = {'t': 'pasted', 'ok': true};
    w = await Worker.start(
        (s) => s.write(line({'t': 'panes', 'panes': [pane('%3', '@1', 'claude', active: true)]})), (s, l) {
      if (!l.contains('"text"') || !l.contains('"more":false')) return;
      final a = answer;
      a == null ? s.destroy() : s.write(line(a));
    });
    files = FakeFiles();
    source = FakeSource();
    port = TermSessionPort(source: source, pasted: () => staged().path)..files = files;
    events = [];
    port.events.listen(events.add);
  });
  tearDown(() async {
    port.dispose();
    await w.stop();
    tmp.deleteSync(recursive: true);
  });

  List<String> pastes() => [
        for (final l in w.got)
          if (l.contains('"text"')) (jsonDecode(l) as Map)['data'] as String,
      ];
  List<ComposerDone> dones() => [for (final e in events.whereType<ComposerStateEvent>()) ?e.done];
  List<String?> statuses() => [for (final e in events.whereType<TransferStatusEvent>()) e.status];
  Future<ComposerDone> over([int n = 1]) async {
    await pumpUntil(() => dones().length == n);
    return dones().last;
  }

  Future<int> image(Object sid) async {
    source.copy = SessionCopy('image', bytes: Uint8List.fromList([1, 2, 3]), uti: 'public.png');
    return (await port.composerPaste(sid)).blocks.single.n;
  }

  Future<List<int>> picked(Object sid, List<String> names) async {
    source.picked = [for (final n in names) at(n)];
    return [for (final b in (await port.composerAttach(sid)).blocks) b.n];
  }

  void send(Object sid, List<Object> parts) => port.composerSend(sid, [
        for (final p in parts) p is int ? {'block': p} : {'text': p},
      ]);

  group('the paste', () {
    test('has the path there in place of the attachment, with one blank on each side', () async {
      await start(1);
      files.lands = true;
      final n = await image(1);
      send(1, ['看', n, '改']);
      final d = await over();
      expect((d.sent, d.failure), (3, null));
      expect(pastes(), ['看 /far/image.png 改']);
      final p = files.puts.single;
      expect((p.device, p.term, p.name, p.again), ('111', 'term:pty:a', 'image.png', false));
    });

    test('has no blank beside whitespace or at its ends, and one between two', () async {
      await start(1);
      files.lands = true;
      final [a, b, c] = await picked(1, ['a.md', 'b c.md', 'd.md']);
      send(1, [a, b, ' 看\n', c]);
      await over();
      expect(pastes(), ["/far/a.md '/far/b c.md' 看\n/far/d.md"]);
    });

    test('is one with a long pasted text in it', () async {
      await start(1);
      files.lands = true;
      final long = 'l' * 900;
      source.copy = SessionCopy('text', text: long);
      final t = (await port.composerPaste(1)).blocks.single;
      expect((t.n, t.kind), (1, 'text'));
      final n = await image(1);
      expect(n, 2, reason: 'one row of numbers');
      send(1, [t.n, n]);
      await over();
      expect(pastes().join(), '$long /far/image.png');
    });

    test('goes out only after every put', () async {
      await start(1);
      final [a, b] = await picked(1, ['a.md', 'b.md']);
      send(1, ['x', a, b]);
      await pumpUntil(() => files.puts.length == 1);
      files.puts[0].land();
      await pumpUntil(() => files.puts.length == 2);
      await Future<void>.delayed(const Duration(milliseconds: 30));
      expect((pastes().length, dones().length), (0, 0));
      files.puts[1].land();
      await over();
      expect(pastes(), ['x /far/a.md /far/b.md']);
    });

    test('too long, or with nowhere to go, puts nothing', () async {
      await start(1);
      final n = await image(1);
      send(1, ['a' * (maxPaste + 1), n]);
      expect((await over()).failure, pasteTooLong);
      w.sockets.single.write(line({
        't': 'panes',
        'panes': [
          {...pane('%3', '@1', 'claude'), 'dead': true},
        ],
      }));
      await pumpUntil(() => port.pane(1, 3)!.dead);
      send(1, [n]);
      expect((await over(2)).failure, pasteFailed);
      expect((files.puts.length, pastes().length), (0, 0));
    });

    test('refused: the files are there already, a retry only pastes', () async {
      await start(1);
      files.lands = true;
      final n = await image(1);
      answer = {'t': 'pasted', 'ok': false, 'error': 'busy'};
      send(1, [n]);
      expect((await over()).failure, 'busy');
      answer = {'t': 'pasted', 'ok': true};
      send(1, [n]);
      expect((await over(2)).failure, isNull);
      expect((files.puts.length, pastes().length), (1, 2));
    });
  });

  group('a put that fails', () {
    test('leaves the terminal alone, and a retry puts only what is missing', () async {
      await start(1);
      final [a, b] = await picked(1, ['a.md', 'b.md']);
      send(1, [a, b]);
      await pumpUntil(() => files.puts.length == 1);
      files.puts[0].land();
      await pumpUntil(() => files.puts.length == 2);
      files.puts[1].fail('offline');
      final d = await over();
      expect((d.sent, d.failure), (0, '连不上对方'));
      expect((pastes().length, statuses().last), (0, null));
      files.lands = true;
      send(1, [a, b]);
      expect((await over(2)).failure, isNull);
      expect([for (final p in files.puts) p.name], ['a.md', 'b.md', 'b.md']);
      expect(pastes(), ['/far/a.md /far/b.md']);
    });

    test('may have landed all the same: from then on each put says again, whatever the last one ended as', () async {
      await start(1);
      final [a] = await picked(1, ['a.md']);
      for (final why in ['broken off', 'no answer', 'offline', 'busy']) {
        final n = files.puts.length + 1;
        send(1, [a]);
        await pumpUntil(() => files.puts.length == n);
        files.puts.last.fail(why);
        await over(n);
      }
      expect(dones()[1].failure, '对方没有回话，附件可能已经送到；重试不会重复送');
      files.lands = true;
      send(1, [a]);
      await over(5);
      expect([for (final p in files.puts) p.again], [false, true, true, true, true]);
      expect(pastes(), ['/far/a.md']);
      send(1, [...await picked(1, ['b.md']), a]);
      await over(6);
      expect((files.puts.length, files.puts.last.again), (6, false), reason: 'each attachment for itself');
    });

    test('is told in words', () async {
      await start(1);
      final n = await image(1);
      const old = '对方的 rApp 太旧，收不了附件，先升级';
      const words = {
        'unknown op': old,
        'old version': old,
        'unknown cmd': old,
        'old service': '本机的 rApp 服务太旧，重启 rApp 再试',
        'offline': '连不上对方',
        'denied': '这个位置的文件不能送',
        'no space': '对方空间不够',
        'no session': '那个终端已经结束',
        'broken off': '传到一半断了，重试会接着传',
        'no answer': '对方没有回话，附件可能已经送到；重试不会重复送',
        'service not running': '附件没有送到',
      };
      for (final (i, e) in words.entries.indexed) {
        send(1, [n]);
        await pumpUntil(() => files.puts.length == i + 1);
        files.puts.last.fail(e.key);
        expect((await over(i + 1)).failure, e.value, reason: e.key);
      }
      expect(pastes(), isEmpty);
    });
  });

  group('while it is on its way', () {
    test('the status has which of how many, the name and how far', () async {
      await start(1);
      final [a, b] = await picked(1, ['报价.pdf', 'b.md']);
      send(1, [a, b]);
      await pumpUntil(() => files.puts.length == 1);
      files.puts[0]
        ..onProgress!(0, 1000)
        ..onProgress!(404, 1000)
        ..onProgress!(405, 1000)
        ..land();
      await pumpUntil(() => files.puts.length == 2);
      files.puts[1].land(); // an older service here tells nothing on the way
      await over();
      expect(statuses(), ['正在送 1/2 报价.pdf', '正在送 1/2 报价.pdf 0%', '正在送 1/2 报价.pdf 40%', '正在送 2/2 b.md', null]);
    });

    test('a cancel stops it: no paste', () async {
      await start(1);
      final [a] = await picked(1, ['a.md']);
      send(1, [a]);
      await pumpUntil(() => files.puts.length == 1);
      port.cancelTransfer(1);
      final d = await over();
      expect((d.sent, d.failure, files.puts.single.stopped), (0, '已取消', true));
      files.puts.single.onProgress!(5, 10);
      await Future<void>.delayed(const Duration(milliseconds: 30));
      expect((pastes().length, dones().length, statuses().last), (0, 1, null));
      port.cancelTransfer(1); // nothing is on its way
      files.lands = true;
      send(1, [a]);
      await over(2);
      expect(files.puts.last.again, isTrue);
    });

    test('a cancelled one that lands after all is not put again', () async {
      await start(1);
      final [a] = await picked(1, ['a.md']);
      send(1, [a]);
      await pumpUntil(() => files.puts.length == 1);
      files.puts.single.onStop = null;
      port.cancelTransfer(1);
      await over();
      send(1, [a]);
      await Future<void>.delayed(const Duration(milliseconds: 30));
      expect((files.puts.length, pastes().length), (1, 0), reason: 'it waits for the end of the first');
      files.puts.single.land();
      await over(2);
      expect(files.puts.length, 1);
      expect(pastes(), ['/far/a.md']);
    });

    test('the session is lost: no paste, and it says so', () async {
      await start(1);
      final [a] = await picked(1, ['a.md']);
      send(1, [a]);
      await pumpUntil(() => files.puts.length == 1);
      w.sockets.single.destroy();
      final d = await over();
      expect((d.sent, d.failure, files.puts.single.stopped, statuses().last), (0, linkGone, true, null));
      await pumpUntil(() => events.whereType<DisconnectedEvent>().isNotEmpty);
      expect(events.indexWhere((e) => e is ComposerStateEvent && e.done != null),
          lessThan(events.indexWhere((e) => e is DisconnectedEvent)));
    });

    test('the terminal ends: it says that', () async {
      await start(1);
      send(1, await picked(1, ['a.md']));
      await pumpUntil(() => files.puts.length == 1);
      w.sockets.single.write(line({'t': 'error', 'error': 'session ended'}));
      expect((await over()).failure, '那个终端已经结束');
    });

    test('the hub lost the link first, or the session is closed: it ends', () async {
      await start(1);
      final [a] = await picked(1, ['a.md']);
      send(1, [a]);
      await pumpUntil(() => files.puts.length == 1);
      port.freeze(1, 'connection closed');
      expect((await over()).failure, linkGone);
      send(1, [a]);
      await pumpUntil(() => files.puts.length == 2);
      port.close(1);
      expect((await over(2)).failure, linkGone);
      expect((files.puts.last.stopped, pastes().length), (true, 0));
    });
  });

  group('another tab is looked at while it is on its way', () {
    void tabs(List<Map<String, Object?>> panes) => w.sockets.last.write(line({'t': 'panes', 'panes': panes}));
    final from = pane('%3', '@1', 'claude', active: true), other = pane('%4', '@2', 'zsh');
    List<(Object?, Object?)> into() => [
          for (final l in w.got)
            if (l.contains('"text"'))
              if (jsonDecode(l) case {'pane': final p, 'data': final d}) (p, d),
        ];

    /// a.md is being put, and the other tab is in view.
    Future<int> leave() async {
      await start(1);
      tabs([from, other]);
      await pumpUntil(() => port.panes(1).length == 2);
      final [a] = await picked(1, ['a.md']);
      send(1, ['看', a]);
      await pumpUntil(() => files.puts.length == 1);
      port.view(1, 4, 80, 24);
      return a;
    }

    test('the sentence goes into the one it was sent from', () async {
      await leave();
      files.puts[0].land();
      expect((await over()).failure, isNull);
      expect(into(), [('%3', '看 /far/a.md')]);
    });

    for (final (what, left) in [('is closed', [other]), ('has ended', [{...from, 'dead': true}, other])]) {
      test('that one $what: nothing is pasted anywhere; a retry goes into the one in view', () async {
        final a = await leave();
        tabs(left);
        final d = await over();
        expect((d.sent, d.failure), (0, '那个标签已经结束，没有贴进去'));
        expect(files.puts[0].stopped, isTrue, reason: 'nobody waits for it');
        expect((pastes().length, statuses().last), (0, null));
        files.lands = true;
        send(1, ['看', a]);
        expect((await over(2)).failure, isNull);
        expect(into(), [('%4', '看 /far/a.md')]);
      });
    }
  });

  group('on this device', () {
    test('nothing is put: a picked file by its own path, a pasted image by its copy, which stays', () async {
      await start(1, here: true);
      final [a, b] = await picked(1, ['a.md', 'b c.md']);
      final n = await image(1);
      File('${tmp.path}/b c.md').deleteSync();
      expect(copies(), 3);
      send(1, [a, b, n]);
      expect((await over()).failure, isNull);
      for (final x in [a, b, n]) {
        port.composerDropBlock(1, x); // as the composer does once it went
      }
      port.release(key);
      expect(files.puts, isEmpty);
      final q = Platform.isWindows ? '"' : "'";
      final m = RegExp('^(\\S+) $q(.+)$q (\\S+)\$').firstMatch(pastes().single)!;
      expect(m[1], '${tmp.path}/a.md');
      expect([m[2]!.split(RegExp(r'[/\\]')).last, m[3]!.split(RegExp(r'[/\\]')).last], ['b c.md', 'image.png']);
      expect([File(m[2]!).existsSync(), File(m[3]!).existsSync()], [true, true]);
      expect(copies(), 2, reason: 'the copy of a.md went');
    });

    test('a refused paste leaves no copy, unless an earlier one may have got in', () async {
      await start(1, here: true);
      answer = {'t': 'pasted', 'ok': false, 'error': 'busy'};
      final a = await image(1);
      send(1, [a]);
      expect((await over()).failure, 'busy');
      port.composerDropBlock(1, a);
      expect(copies(), 0);
      final b = await image(1);
      answer = null;
      send(1, [b]);
      expect((await over(2)).failure, linkGone);
      await start(2, here: true);
      final c = await image(2);
      answer = {'t': 'pasted', 'ok': false, 'error': 'busy'};
      send(2, [b, c]);
      expect((await over(3)).failure, 'busy');
      port
        ..composerDropBlock(2, b)
        ..composerDropBlock(2, c);
      expect(File(pastes()[1]).existsSync(), isTrue, reason: 'the terminal may have this path');
      expect(copies(), 1);
    });

    test('an image taken out before it was sent leaves no copy', () async {
      await start(1, here: true);
      port.composerDropBlock(1, await image(1));
      expect(copies(), 0);
    });
  });

  group('a reconnect', () {
    test('keeps the blocks, their numbers and what was put', () async {
      await start(1);
      final [a, b] = await picked(1, ['a.md', 'b.md']);
      send(1, [a, b]);
      await pumpUntil(() => files.puts.length == 1);
      files.puts[0].land();
      await pumpUntil(() => files.puts.length == 2);
      w.sockets.single.destroy();
      await over();
      await start(2);
      port.close(1);
      expect(copies(), 2);
      expect(await image(2), 3);
      files.lands = true;
      send(2, [a, b, 3]);
      expect((await over(2)).failure, isNull);
      expect([for (final p in files.puts) (p.name, p.again)],
          [('a.md', false), ('b.md', false), ('b.md', true), ('image.png', false)]);
      expect(pastes(), ['/far/a.md /far/b.md /far/image.png']);
    });

    test('keeps a long pasted text, of any terminal', () async {
      await start(1, term: 'term:tmux:w', k: '111/term:tmux:w');
      source.copy = SessionCopy('text', text: 'l' * 900);
      final n = (await port.composerPaste(1)).blocks.single.n;
      await start(2, term: 'term:tmux:w', k: '111/term:tmux:w');
      port.close(1);
      send(2, [n]);
      expect((await over()).failure, isNull);
      expect(pastes().join(), 'l' * 900);
    });

    test('release deletes the copies and ends what is on its way', () async {
      await start(1);
      final [a] = await picked(1, ['a.md']);
      await image(1);
      send(1, [a]);
      await pumpUntil(() => files.puts.length == 1);
      port.release(key);
      expect((files.puts.single.stopped, copies()), (true, 0));
      await over();
      expect(pastes(), isEmpty);
      port.release(key);
    });

    test('a pick that ends after the release leaves nothing', () async {
      await start(1);
      source
        ..gate = Completer()
        ..picked = [at('a.md')];
      final r = port.composerAttach(1);
      port.release(key);
      source.gate!.complete();
      expect((await r).blocks, isEmpty);
      expect(copies(), 0);
    });
  });

  group('the copies', () {
    String dirOf(BlockChip b) => File(b.path!).parent.parent.path;

    test('for another device are in a directory of their own', () async {
      await start(1);
      await start(2, here: true, k: 'here');
      source.picked = [at('a.md')];
      expect(dirOf((await port.composerAttach(1)).blocks.single), '${staged().path}${Platform.pathSeparator}sending');
      expect(dirOf((await port.composerAttach(2)).blocks.single), staged().path);
    });

    test('of those an earlier run left only that directory is emptied', () async {
      port.emptySending(); // nothing is there yet
      final kept = at('pasted/x/image.png');
      at('pasted/sending/y/a.md');
      at('pasted/sending/z/b.md');
      port.emptySending();
      expect((copies(), File(kept).existsSync()), (1, true));
      await start(1);
      expect(await picked(1, ['a.md']), [1]);
    });
  });

  group('adding', () {
    test('the chips say what they are', () async {
      await start(1);
      source.picked = [at('报价.pdf', 'four'), at('a.png')];
      final r = await port.composerAttach(1);
      expect([for (final b in r.blocks) (b.n, b.kind, b.label, b.name, b.bytes)],
          [(1, 'file', '[报价.pdf]', '报价.pdf', 4), (2, 'image', '[图片 #2]', 'a.png', 1)]);
      expect(File(r.blocks.first.path!).readAsStringSync(), 'four');
      expect((r.text, r.status), (null, null));
      port.composerDropBlock(1, 1);
      port.composerDropBlock(1, 2);
      expect(copies(), 0);
    });

    test('from the clipboard: an image, files, text, or nothing to paste', () async {
      await start(1);
      source.copy = SessionCopy('image', bytes: Uint8List.fromList([1]), uti: 'public.png');
      var r = await port.composerPaste(1);
      expect((r.blocks.single.kind, r.blocks.single.label), ('image', '[图片 #1]'));
      source.copy = SessionCopy('files', files: [at('a.md'), '${tmp.path}/none', at('b.md')]);
      r = await port.composerPaste(1);
      expect([for (final b in r.blocks) b.label], ['[a.md]', '[b.md]']);
      expect(r.status, '文件已经不在了：none');
      source.copy = const SessionCopy('text', text: 'hi');
      r = await port.composerPaste(1);
      expect((r.text, r.blocks.length), ('hi', 0));
      for (final c in [null, const SessionCopy('text', text: ''), SessionCopy('data', bytes: Uint8List(1))]) {
        source.copy = c;
        r = await port.composerPaste(1);
        expect((r.text, r.blocks.length, r.status), (null, 0, '剪贴板里没有能贴的东西'));
      }
    });

    test('by kind, dropped in, or cancelled', () async {
      await start(1);
      expect(port.attachKinds(1), [AttachKind.files]);
      source.picked = [at('a.jpg')];
      expect((await port.composerAttachKind(1, AttachKind.camera)).blocks.single.kind, 'image');
      source.picked = const [];
      final none = await port.composerAttach(1);
      expect((none.text, none.blocks.length, none.status), (null, 0, null));
      expect(source.asked, [AttachKind.camera, AttachKind.files]);
      Directory('${tmp.path}/d').createSync();
      final r = await port.addDropped(1, ['${tmp.path}/d', at('b.md')]);
      expect((r.blocks.single.label, r.status), ('[b.md]', '不支持文件夹：d'));
    });

    test('a pick that fails says so; one that fails in part adds the rest', () async {
      await start(1);
      source.pickFails = StateError('no');
      var r = await port.composerAttach(1);
      expect((r.blocks.length, r.status), (0, '没有加上，再试一次'));
      source.pickFails = PickedPartly([at('a.jpg'), '${tmp.path}/none'], '有 2 个没能加上');
      r = await port.composerAttach(1);
      expect((r.blocks.single.name, r.status), ('a.jpg', '文件已经不在了：none；有 2 个没能加上'));
    });

    test('of the files on the clipboard some could not be had: the rest are added, and it says so', () async {
      await start(1);
      source.broken = const PickedPartly([], '太大了，最多 256 MB');
      var r = await port.composerPaste(1);
      expect((r.blocks.length, r.status), (0, '太大了，最多 256 MB'));
      source
        ..givesCopies = true
        ..broken = PickedPartly([at('picked/1/a.pdf')], '有 2 个没能加上');
      r = await port.composerPaste(1);
      expect((r.blocks.single.name, r.status), ('a.pdf', '有 2 个没能加上'));
      expect(Directory('${tmp.path}/picked').listSync(), isEmpty);
    });

    test('a paste that cannot be taken leaves no copy; a file of the user stays', () async {
      await start(1);
      port.files = null;
      final own = at('a.md');
      source.copy = SessionCopy('files', files: [own]);
      expect((await port.composerPaste(1)).status, termNoText);
      expect(File(own).existsSync(), isTrue);
      source
        ..givesCopies = true
        ..copy = SessionCopy('files', files: [at('picked/1/a.md'), at('picked/2/b.md')]);
      expect((await port.composerPaste(1)).status, termNoText);
      expect(Directory('${tmp.path}/picked').listSync(), isEmpty);
    });

    test('a JPEG on the clipboard is one in the panel', () async {
      await start(1);
      source.copy = SessionCopy('image', bytes: Uint8List(1), uti: 'public.jpeg');
      final b = (await port.composerPaste(1)).blocks.single;
      expect((b.name, b.kind), ('image.jpg', 'image'));
    });

    test('what is told to be on its way and what comes of it have the same name, each request its own', () async {
      await start(1);
      source.picked = [at('a.md')];
      final results = [
        await port.composerAttach(1),
        await port.addDropped(1, [at('b.md')]),
        await port.pasteRead(1, Future.value((copy: SessionCopy('files', files: [at('c.md')]), why: null)), of: 'p'),
      ];
      final told = [for (final e in events) if (e is AttachComingEvent) e.of];
      expect(told.toSet(), {for (final r in results) r.of});
      expect(told.toSet().length, 3);
      expect(told, isNot(contains(null)));
    });

    test('it is told that files are on their way: not while the picker is up, nor for text or an image', () async {
      await start(1);
      List<Object> told() => [for (final e in events) if (e is AttachComingEvent) e.sid];
      source
        ..gate = Completer()
        ..loading = Completer()
        ..picked = [at('a.md')];
      final r = port.composerAttach(1);
      await pumpEventQueue();
      expect(told(), isEmpty);
      // The session was replaced while the picker was up.
      await start(2);
      port.close(1);
      source.gate!.complete();
      await pumpEventQueue();
      expect(told(), [2]);
      source.loading!.complete();
      expect((await r).blocks, hasLength(1));
      events.clear();

      source
        ..gate = null
        ..loading = null;
      await port.addDropped(2, [at('b.md')]);
      await pumpEventQueue();
      expect(told(), [2], reason: 'the copying itself may take long');
      events.clear();
      for (final c in [const SessionCopy('text', text: 'x'), SessionCopy('image', bytes: Uint8List(1))]) {
        source.copy = c;
        await port.composerPaste(2);
      }
      source.picked = const [];
      await port.composerAttach(2);
      await pumpEventQueue();
      expect(told(), isEmpty);
    });

    test('a paste that comes after the session was replaced is in the panel that went on', () async {
      await start(1);
      source
        ..loading = Completer()
        ..copy = SessionCopy('files', files: [at('a.md')]);
      final r = port.composerPaste(1);
      await start(2);
      port.close(1);
      source.loading!.complete();
      final n = (await r).blocks.single.n;
      files.lands = true;
      send(2, [n]);
      await over();
      expect(pastes(), ['/far/a.md']);
    });

    test('copies the source made are gone once they were added, refused ones too; a file of the user stays', () async {
      await start(1);
      final own = at('a.md');
      source.picked = [own];
      await port.composerAttach(1);
      expect(File(own).existsSync(), isTrue);

      source.givesCopies = true;
      bool left() => Directory('${tmp.path}/picked').listSync().isNotEmpty;
      Directory('${tmp.path}/picked/2/d').createSync(recursive: true);
      source.picked = [at('picked/1/a.md'), '${tmp.path}/picked/2/d'];
      final r = await port.composerAttach(1);
      expect((r.blocks.single.name, r.status, left()), ('a.md', '不支持文件夹：d', false));
      expect(File(r.blocks.single.path!).existsSync(), isTrue);

      source.pickFails = PickedPartly([at('picked/3/b.md')], 'x');
      expect((await port.composerAttach(1)).blocks, hasLength(1));
      expect(left(), isFalse);

      source.copy = SessionCopy('files', files: [at('picked/4/c.md')]);
      expect((await port.composerPaste(1)).blocks, hasLength(1));
      expect(left(), isFalse);

      source
        ..pickFails = null
        ..gate = Completer()
        ..picked = [at('picked/5/e.md')];
      final late = port.composerAttach(1);
      port.release(key);
      source.gate!.complete();
      expect((await late).blocks, isEmpty);
      expect(left(), isFalse);
    });

    test('to any text terminal, a tmux one too', () async {
      await start(1, term: 'term:tmux:w');
      files.lands = true;
      expect(port.attachKinds(1), [AttachKind.files]);
      final n = await image(1);
      final [a] = await picked(1, ['a.md']);
      final [b] = [for (final b in (await port.addDropped(1, [at('b.md')])).blocks) b.n];
      send(1, [n, a, b]);
      await over();
      expect(pastes(), ['/far/image.png /far/a.md /far/b.md']);
      expect({for (final p in files.puts) p.term}, {'term:tmux:w'});
    });

    test('an image over 256 MB on the clipboard: it says so; another failure does not', () async {
      await start(1);
      try {
        SessionCopy.fromMap({'kind': 'image', 'bytes': Uint8List(256 * 1024 * 1024 + 1)});
        fail('it fits');
      } catch (e) {
        source.broken = e;
      }
      expect((await port.composerPaste(1)).status, '太大了，最多 256 MB');
      source.broken = StateError('no');
      expect((await port.composerPaste(1)).status, attachFailed);
    });

    test('not where there is no source, or nobody to put it', () async {
      Future<void> refused(TermSessionPort port, Object sid) async {
        expect(port.attachKinds(sid), isEmpty);
        source.picked = [at('a.md')];
        expect((await port.composerAttach(sid)).status, termNoAttach);
        expect((await port.addDropped(sid, [at('a.md')])).status, termNoAttach);
        expect(copies(), 0);
      }

      await refused(port, 9); // not bound
      await start(2, k: 'other');
      port.files = null;
      await refused(port, 2);
      source.copy = SessionCopy('image', bytes: Uint8List(1));
      expect((await port.composerPaste(2)).status, termNoText);
      await start(3, here: true, k: 'here');
      expect(port.attachKinds(3), [AttachKind.files], reason: 'nothing is put there');
      final bare = TermSessionPort(pasted: () => staged().path)..files = files;
      addTearDown(bare.dispose);
      bare.bind(1, key: key, device: '111', term: 'term:pty:a', here: false);
      await refused(bare, 1);
    });
  });
}
