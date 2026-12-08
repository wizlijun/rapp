// MainState holds the files of each text terminal: when they are asked for, and who opens one.
import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/term/term_files.dart';
import 'package:rapp/term/term_model.dart';
import 'package:rapp/term/term_select.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import 'term_main_test.dart' show tp, windowsOf;
import 'term_model_test.dart' show scr;

const app = 'term:pty:work';

class _Get implements FileGet {
  final _done = Completer<GotFile>();
  bool stopped = false;
  @override
  Future<GotFile> get done => _done.future;
  @override
  void stop() {
    if (stopped) return;
    stopped = true;
    _done.completeError(const FileError('broken off'));
  }
}

class _Files implements FilesApi {
  final lists = <(String, String)>[];
  final gets = <_Get>[];
  bool fails = false;
  @override
  Future<FileList?> list(String device, String term) async {
    lists.add((device, term));
    if (fails) throw const FileError('offline');
    return const FileList([TermFile(addr: 'a', path: '/w/docs/a.md', seen: ['docs/a.md'])]);
  }

  @override
  FileGet get(String device, String addr, {int? askOver}) {
    gets.add(_Get());
    return gets.last;
  }
}

void main() {
  late FakeTransport t;
  late Directory tmp;
  late FakeTermSessionPort term;
  late _Files files;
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
    term = FakeTermSessionPort();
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

  test('a get goes on over a reconnect, and ends with the session', () async {
    await open(app);
    final o = s.fileOpenerOf(1)!, f = s.termFilesOf(1)!;
    unawaited(o.open(FileTarget(f.files.single, 'docs/a.md'), confirm: (_) async => true));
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
