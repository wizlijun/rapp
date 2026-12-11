// MainState holds the files of each text terminal: when they are asked for, and who opens one.
import 'dart:async';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/composer_model.dart';
import 'package:rapp/embed/session_copy.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/term/link_api.dart';
import 'package:rapp/term/open_file.dart';
import 'package:rapp/term/term_files.dart';
import 'package:rapp/term/term_model.dart';
import 'package:rapp/term/term_select.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/view/beside.dart';
import 'package:rapp/view/show_copy.dart';

import '../fakes.dart';
import 'term_main_test.dart' show tp, windowsOf;
import 'term_model_test.dart' show scr;
import 'term_port_attach_test.dart' show FakePut, FakeSource;

const app = 'term:pty:work';

class _Get implements FileGet {
  final _done = Completer<GotFile>();
  bool stopped = false;
  @override
  Future<GotFile> get done => _done.future;
  void big() => _done.completeError(const FileTooBig(6 * 1024 * 1024));
  void got(String path) => _done.complete(GotFile(path));
  @override
  void stop() {
    if (stopped) return;
    stopped = true;
    _done.completeError(const FileError('broken off'));
  }
}

class _Files implements FilesApi, LinkApi {
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) =>
      throw UnimplementedError();

  final lists = <(String, String)>[];
  final gets = <_Get>[];
  final overs = <int?>[];
  final theres = <(String, String)>[];
  bool fails = false, opens = false;
  @override
  Future<FileList?> list(String device, String term) async {
    lists.add((device, term));
    if (fails) throw const FileError('offline');
    return FileList(const [TermFile(addr: 'a', path: '/w/docs/a.md', seen: ['docs/a.md'])], opens: opens);
  }

  @override
  FileGet get(String device, String addr, {int? askOver, bool refs = false, void Function(int got, int size)? onProgress}) {
    overs.add(askOver);
    gets.add(_Get());
    return gets.last;
  }


  /// Run before the device answers.
  void Function()? meanwhile;
@override
  FilePreviewGet preview(String device, String addr,
          {void Function(int pct, int ahead)? onMaking, void Function(int got, int size)? onProgress}) =>
      throw UnimplementedError();

  @override
  Future<({String app, String name})> openThere(String device, String addr) async {
    theres.add((device, addr));
    meanwhile?.call();
    return (app: 'com.x', name: 'X');
  }

  @override
  Future<DirListing> listDir(String device, String addr) async => throw const FileError('unknown op');

  final puts = <FakePut>[];
  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) {
    puts.add(FakePut(device, term, file, again, onProgress)..land());
    return puts.last;
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized(); // a send asks for the keyboard
  late FakeTransport t;
  late Directory tmp;
  late FakeTermSessionPort term;
  late _Files files;
  late FakeSource source;
  late MainState s;
  var sid = 0;

  Future<void> flush() async {
    for (var i = 0; i < 6; i++) {
      await Future<void>.delayed(Duration.zero);
    }
  }

  TermModel model() => TermModel()
    ..expect('%3')
    ..apply(scr(['see docs/a.md'], pane: '%3'));

  Future<void> open(String id) async {
    final panes = [tp(3, 'claude', active: true)];
    term.paneLists[sid + 1] = panes;
    term.models[sid + 1] = model();
    s.openOrSwitch('111', id, 'work');
    await flush();
    term.play(windowsOf(sid, panes));
    await flush();
  }

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('term_files_state_test');
    sid = 0;
    t = FakeTransport();
    t.onSend = (m) {
      if (m['cmd'] != 'open') return;
      t.emit({
        'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
        'port': 5001, 'token': 'tk', 'req': m['req'],
      });
    };
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await flush();
    source = FakeSource();
    term = FakeTermSessionPort(source: source, pasted: () => '${tmp.path}/pasted');
    files = _Files();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort(), termPort: term, files: files);
  });
  tearDown(() {
    s.dispose();
    term.dispose();
    tmp.deleteSync(recursive: true);
  });

  test('a text terminal on the stage is asked for its files, by its device and its own id', () async {
    await open(app);
    expect(files.lists, [('111', app)]);
    expect(s.termFilesOf(1)!.files.single.path, '/w/docs/a.md');
  });

  test('only while it can be seen', () async {
    await open(app);
    final f = s.termFilesOf(1)!;
    expect(f.active, isTrue);
    s.toggleOverview();
    expect(f.active, isFalse);
    s.toggleOverview();
    expect(f.active, isTrue);
    s.mainVisible = false;
    expect(f.active, isFalse);
    s.mainVisible = true;
    expect(f.active, isTrue);
    term.play(const DisconnectedEvent(1, 'connection closed'));
    await flush();
    expect(f.active, isFalse);
    expect(f.files, isNotEmpty, reason: 'the frozen picture keeps its links');
  });

  test('on a phone while it is in the session: the reading view over the stage reads it too', () async {
    await open(app);
    final f = s.termFilesOf(1)!;
    s.setPhone(form: true, inSession: true);
    expect(f.active, isTrue);
    s.setPhone(form: true);
    expect(f.active, isFalse);
    s.setPhone(form: true, inSession: true);
    expect(f.active, isTrue);
  });

  test('not while another session is on the stage', () async {
    await open(app);
    await open('term:pty:other');
    expect((s.termFilesOf(1)!.active, s.termFilesOf(2)!.active), (false, true));
  });

  test('not in the background, from its first moment', () async {
    await open(app);
    final f = s.termFilesOf(1)!;
    final begun = Completer<void>();
    final away = s.enterBackground(begin: () => begun.future);
    expect(f.active, isFalse);
    // Back before anything was closed.
    await s.enterForeground();
    expect(f.active, isTrue);
    begun.complete();
    await away;
    expect(f.active, isTrue);
  });

  test('other sessions have none', () async {
    await open('term:tmux:work');
    expect((s.termFilesOf(1), s.fileOpenerOf(1)), (null, null));
    expect(files.lists, isEmpty);
  });

  test('an opener knows the terminal id its device lists the session by', () async {
    await open(app);
    expect((s.fileOpenerOf(1)!.term, s.fileOpenerFor('111', app)!.term), (app, app));
  });

  test('an opener makes links on its device, in its session', () async {
    await open(app);
    for (final o in [s.fileOpenerOf(1)!, s.fileOpenerFor('111', app)!]) {
      final link = o.linkOf!('/w/docs/a.md')!;
      expect((link.device, link.term, link.path), ('111', app, '/w/docs/a.md'));
      expect(link.doc, same(s.shareLinkDoc));
    }
  });

  test('a get goes on over a reconnect, and ends with the session', () async {
    await open(app);
    final o = s.fileOpenerOf(1)!, f = s.termFilesOf(1)!;
    unawaited(o.open(FileTarget(f.files.single, 'docs/a.md'),
        view: (_) async => true, confirm: (_, {required there}) async => BigFile.download));
    await flush();
    term.play(const DisconnectedEvent(1, 'connection closed'));
    await flush();
    term.paneLists[2] = term.paneLists[1]!;
    term.models[2] = model();
    s.reconnectCurrent();
    await flush();
    term.play(windowsOf(2, term.paneLists[2]!));
    await flush();
    expect(s.currentRecord!.sid, 2);
    expect((s.termFilesOf(1), s.termFilesOf(2)!.active), (null, true));
    expect(s.fileOpenerOf(2), same(o));
    expect(files.gets.single.stopped, isFalse);
    s.endSession('111/$app');
    await flush();
    term.play(const ClosedEvent(2, 'closed'));
    t.emit({'event': 'closed', 'sid': 2});
    await flush();
    expect(s.entryFor('111/$app'), isNull);
    expect((s.termFilesOf(2), s.fileOpenerOf(2)), (null, null));
    expect(files.gets.single.stopped, isTrue);
  });

  test('whoever shows what is kept here hears of the end of each get', () async {
    await open(app);
    for (final (i, o) in [s.fileOpenerOf(1)!, s.fileOpenerFor('111', app)!].indexed) {
      final before = s.copies.value;
      unawaited(o.open(FileTarget(s.termFilesOf(1)!.files.single, 'docs/a.md'),
          view: (_) async => true, confirm: (_, {required there}) async => BigFile.cancel));
      await flush();
      expect(s.copies.value, before);
      // A part is kept too when it is broken off.
      i == 0 ? files.gets.last.big() : o.stop();
      await flush();
      expect(s.copies.value, before + 1);
    }
  });

  /// Taps the file on the screen, which turns out big; whether 「在远端打开」 was offered, which is the answer then.
  Future<bool> tapBig(FileOpener o, {int sid = 1}) async {
    bool? offered;
    final done = o.open(FileTarget(s.termFilesOf(sid)!.files.single, 'docs/a.md'), view: (_) async => true, confirm: (_, {required there}) async {
      offered = there;
      return there ? BigFile.there : BigFile.cancel;
    });
    await flush();
    files.gets.last.big();
    await done;
    await flush();
    return offered!;
  }

  test('a big file is opened on its device, and the app there becomes the session', () async {
    files.opens = true;
    await open(app);
    final asked = files.lists.length;
    expect(await tapBig(s.fileOpenerOf(1)!), isTrue);
    expect(files.lists.length, asked, reason: 'the list had said that it can');
    expect(files.theres, [('111', 'a')]);
    expect(files.gets, hasLength(1));
    expect((s.currentKey, s.entryFor('111/com.x')?.appName), ('111/com.x', 'X'));
    expect(t.sent.where((m) => m['cmd'] == 'open').last['app'], 'com.x');
  });

  test('the person is elsewhere when the device answers: they stay there and are told', () async {
    files.opens = true;
    await open('term:pty:other');
    await open(app);
    final o = s.fileOpenerOf(2)!;
    for (final (what, leave) in [
      ('another session', () => s.select('111/term:pty:other')),
      ('the overview', () => s.toggleOverview()),
      ('the home page of the phone', () => s.setPhone(form: true)),
    ]) {
      s.select('111/$app');
      if (s.overview) s.toggleOverview();
      s.hint = '';
      files.meanwhile = leave;
      await tapBig(o, sid: 2);
      expect(s.hint, '已在 mini 上用 X 打开', reason: what);
      expect(s.entryFor('111/com.x'), isNull, reason: what);
      expect(s.currentKey, what == 'another session' ? '111/term:pty:other' : '111/$app', reason: what);
      expect(s.overview, what == 'the overview');
    }
  });

  test('a file that comes when it can no longer be shown is spoken of on the hint line', () async {
    final saved = caps;
    caps = PlatformCaps.forOs('ios');
    addTearDown(() => caps = saved);
    await open(app);
    for (final o in [s.fileOpenerOf(1)!, s.fileOpenerFor('111', app)!]) {
      s.hint = '';
      final done = o.open(FileTarget(s.termFilesOf(1)!.files.single, 'docs/a.md'),
          view: (_) async => false, confirm: (_, {required there}) async => BigFile.cancel);
      await flush();
      files.gets.last.got('/c/a.md');
      await done;
      expect(s.hint, 'a.md 取到了，再点一次就打开');
    }
  });

  test('so is one from a list of a session; that list is enough to know', () async {
    files.opens = true;
    await open(app);
    final o = s.fileOpenerFor('111', app)!;
    await o.list();
    final asked = files.lists.length;
    expect(await tapBig(o), isTrue);
    expect((files.lists.length, s.currentKey), (asked, '111/com.x'));
  });

  test('the page of a file can look for its card in the session, where it can have one', () async {
    final saved = caps;
    caps = PlatformCaps.forOs('ios');
    addTearDown(() => caps = saved);
    await open(app);
    for (final o in [s.fileOpenerOf(1)!, s.fileOpenerFor('111', app)!]) {
      Future<Beside?> besideOf(String path) async {
        final shown = <ViewFile>[];
        // Nothing newer is known of this writing.
        final done = o.open(FileTarget(TermFile(addr: 'x', path: path), 'nowhere'),
            view: (f) async {
              shown.add(f);
              return true;
            },
            confirm: (_, {required there}) async => BigFile.cancel);
        await flush();
        files.gets.last.got('/c/a.md');
        await done;
        return shown.single.beside;
      }

      final b = await besideOf('/w/docs/a.md') as SessionBeside;
      expect((b.device, b.term, b.source, b.askOver()), ('111', app, '/w/docs/a.md', 5 * 1024 * 1024));
      final before = s.copies.value;
      final got = b.fetch(const TermFile(addr: 'card', path: '/d/files/cards/w/docs/a.md.card.md'));
      files.gets.last.got('/c/card');
      expect((await got, s.copies.value), ('/c/card', before + 1));
      expect(await besideOf('/d/files/cards/w/docs/a.md.card.md'), isNull);
      expect(await besideOf(r'\\?\UNC\server\share\a.md'), isNull);
    }
  });

  test('a session on this very computer never offers it', () async {
    File('${tmp.path}/local/service.json')
      ..createSync(recursive: true)
      ..writeAsStringSync('{"id":"111"}');
    files.opens = true;
    await open(app);
    expect(await tapBig(s.fileOpenerOf(1)!), isFalse);
    expect(await tapBig(s.fileOpenerFor('111', app)!), isFalse);
    expect(files.theres, isEmpty);
  });

  test('the size it asks over is the one set at the tap', () async {
    await open(app);
    await tapBig(s.fileOpenerOf(1)!);
    s.setAskOverMb(20);
    await tapBig(s.fileOpenerOf(1)!);
    await tapBig(s.fileOpenerFor('111', app)!);
    expect(files.overs, [for (final mb in [5, 20, 20]) mb * 1024 * 1024]);
  });

  group('attachments', () {
    int copies() => Directory('${tmp.path}/pasted').listSync(recursive: true).whereType<File>().length;
    List<Object?> pastes() => [for (final c in term.calls) if (c.$1 == 'paste') c.$2['data']];

    Future<void> pasteImage(Object sid) async {
      source.copy = SessionCopy('image', bytes: Uint8List(1));
      await s.remote[sid]!.composer.applyPending(term.composerPaste(sid));
    }

    Future<void> submit(Object sid) async {
      final c = await s.remote[sid]!.composer.submit();
      term.composerSend(sid, (c as SubmitPieces).pieces);
      await flush();
    }

    test('stay in the writing panel over a reconnect, are put on the device of the record, and go with it', () async {
      await open(app);
      await pasteImage(1);
      term.pasteReply = 'busy';
      await submit(1);
      s.remote[1]!.composer.draft = '看';
      await pasteImage(1);
      expect((files.puts.length, s.remote[1]!.composer.failed.single.failure), (1, 'busy'));
      term.play(const DisconnectedEvent(1, 'connection closed'));
      await flush();
      term.paneLists[2] = term.paneLists[1]!;
      term.models[2] = model();
      s.reconnectCurrent();
      await flush();
      term.play(windowsOf(2, term.paneLists[2]!));
      await flush();
      final c = s.remote[2]!.composer;
      expect((s.remote[1], c.blocks.single.label, c.failed.single.blocks.single.label), (null, '[图片 #2]', '[图片 #1]'));
      term.pasteReply = null;
      term.composerSend(2, c.retry(c.failed.single)!);
      await flush();
      expect(files.puts.length, 1, reason: 'it is there already');
      expect(copies(), 1, reason: 'sent: its copy went');
      await submit(2);
      expect(pastes(), ['/far/image.png', '/far/image.png', '看 /far/image.png']);
      expect([for (final p in files.puts) (p.device, p.term)], [('111', app), ('111', app)]);
      expect(copies(), 0);
      await pasteImage(2);
      expect(copies(), 1);
      s.endSession('111/$app');
      await flush();
      term.play(const ClosedEvent(2, 'closed'));
      t.emit({'event': 'closed', 'sid': 2});
      await flush();
      expect(copies(), 0);
    });

    test('are not put when the terminal is on this device', () async {
      File('${tmp.path}/local/service.json')
        ..createSync(recursive: true)
        ..writeAsStringSync('{"id":"111"}');
      await open(app);
      await pasteImage(1);
      await submit(1);
      expect(files.puts, isEmpty);
      expect(File(pastes().single! as String).existsSync(), isTrue);
    });
  });

  test('after a reconnect it is asked at once, whatever failed before', () async {
    files.fails = true;
    await open(app);
    expect((files.lists.length, s.termFilesOf(1)!.files.length), (1, 0));
    term.play(const DisconnectedEvent(1, 'connection closed'));
    await flush();
    files.fails = false;
    term.paneLists[2] = term.paneLists[1]!;
    term.models[2] = model();
    s.reconnectCurrent();
    await flush();
    term.play(windowsOf(2, term.paneLists[2]!));
    await flush();
    expect((files.lists.length, s.termFilesOf(2)!.files.length), (2, 1));
  });

  test('a computer asks its service, a phone its hub', () {
    final saved = caps;
    addTearDown(() => caps = saved);
    final hub = HubClient(FakeTransport());
    final monitor = ServiceMonitor(readToken: () async => null);
    for (final (os, kind) in [('macos', isA<ServiceFiles>()), ('windows', isA<ServiceFiles>()), ('ios', isA<HubFiles>()), ('android', isA<HubFiles>())]) {
      caps = PlatformCaps.forOs(os);
      expect(filesApiFor(hub: hub, monitor: caps.hasService ? monitor : null), kind, reason: os);
    }
    expect(filesApiFor(hub: null, monitor: null), isNull);
    caps = PlatformCaps.forOs('macos');
    expect(filesApiFor(hub: hub, monitor: null), isNull);
  });
}
