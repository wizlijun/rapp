import 'dart:async';
import 'dart:io';

import 'package:fake_async/fake_async.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/term/open_file.dart';
import 'package:rapp/term/term_files.dart';
import 'package:rapp/term/term_select.dart';

import '../ui/helpers.dart';

class FakeGet implements FileGet {
  final _done = Completer<GotFile>();
  bool stopped = false;

  @override
  Future<GotFile> get done => _done.future;

  @override
  void stop() {
    stopped = true;
    if (!_done.isCompleted) fail('broken off');
  }

  void got(GotFile f) => _done.complete(f);
  void fail(String why) => _done.completeError(FileError(why));
  void big(int size) => _done.completeError(FileTooBig(size));
}

class FakeFiles implements FilesApi {
  final gets = <FakeGet>[];
  final asked = <(String, String)>[];
  final overs = <int?>[];

  @override
  Future<FileList?> list(String device, String term) async => const FileList([]);

  @override
  FileGet get(String device, String addr, {int? askOver}) {
    asked.add((device, addr));
    overs.add(askOver);
    gets.add(FakeGet());
    return gets.last;
  }

  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) =>
      throw UnimplementedError();
}

TermFile file(String name, {int? size = 10}) =>
    TermFile(addr: 'rapp://111/t/w/$name', path: '/w/$name', size: size, seen: [name]);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late FakeFiles api;
  late List<String> opened, shown;
  late List<TermFile> confirms;
  late bool yes, opens, listFails;

  /// What a writing means now, when a tap asks.
  late Future<TermFile?> Function(String written) meant;
  late List<TermFile>? listed;
  Completer<FileList?>? listHeld;
  Completer<bool>? openHeld;
  late int lists;
  late FileOpener o;
  final savedCaps = caps, savedChannel = mobileChannel;

  FileOpener make({String os = 'macos', Future<bool> Function(String)? executable}) => FileOpener(
        api: api,
        device: '111',
        meant: (w) => meant(w),
        list: () async {
          lists++;
          if (listFails) throw StateError('offline');
          final l = listed;
          return listHeld?.future ?? (l == null ? null : FileList(l));
        },
        os: os,
        openLocal: (p) async {
          opened.add(p);
          return openHeld?.future ?? opens;
        },
        reveal: (p) async {
          shown.add(p);
          return true;
        },
        executable: executable,
      );

  setUp(() {
    caps = PlatformCaps.forOs('macos');
    api = FakeFiles();
    opened = [];
    shown = [];
    confirms = [];
    yes = opens = true;
    listFails = false;
    listHeld = null;
    openHeld = null;
    meant = (_) async => null;
    listed = const [];
    lists = 0;
    o = make(executable: (_) async => false);
  });
  tearDown(() {
    caps = savedCaps;
    mobileChannel = savedChannel;
  });

  Future<void> tap(TermFile f) => o.open(FileTarget(f, f.seen.first), confirm: (f) async {
        confirms.add(f);
        return yes;
      });

  test('a small file is got and opened, with nothing said', () => fakeAsync((a) {
        tap(file('a.md'));
        a.flushMicrotasks();
        expect(api.asked, [('111', 'rapp://111/t/w/a.md')]);
        api.gets.single.got(const GotFile('/c/a.md'));
        a.elapse(const Duration(seconds: 1));
        expect(opened, ['/c/a.md']);
        expect(confirms, isEmpty);
        expect(o.note.value, isNull);
      }));

  test('a big file is asked about first', () => fakeAsync((a) {
        yes = false;
        // Whatever the list said: the size is what the device tells when the get begins.
        for (final size in [null, 10, askOver + 1]) {
          tap(file('a.mov', size: size));
          a.flushMicrotasks();
          api.gets.last.big(askOver + 7);
          a.flushMicrotasks();
          expect((confirms.last.path, confirms.last.size), ('/w/a.mov', askOver + 7));
          expect((o.fetching, o.note.value), (false, null));
        }
        expect(confirms, hasLength(3));
        expect(api.overs, [askOver, askOver, askOver]);
        yes = true;
        tap(file('a.mov'));
        a.flushMicrotasks();
        api.gets.last.big(askOver + 7);
        a.flushMicrotasks();
        expect((confirms.length, api.overs.length, api.overs.last), (4, 5, null));
        api.gets.last.got(const GotFile('/c/a.mov'));
        a.flushMicrotasks();
        expect(opened, ['/c/a.mov']);
        // One whose bytes are here, or few, just comes.
        tap(file('b.mov', size: askOver + 1));
        a.flushMicrotasks();
        api.gets.last.got(const GotFile('/c/b.mov'));
        a.flushMicrotasks();
        expect((confirms.length, opened.length), (4, 2));
      }));

  test('while the question is open nothing is said, and after it the get can be slow again', () => fakeAsync((a) {
        final answer = Completer<bool>();
        o.open(FileTarget(file('a.mov'), 'a.mov'), confirm: (_) => answer.future);
        a.elapse(const Duration(seconds: 1));
        expect(o.note.value, '正在取 a.mov…（点这里取消）');
        api.gets.last.big(askOver + 1);
        a.elapse(const Duration(seconds: 1));
        expect((o.note.value, o.fetching), (null, true));
        answer.complete(true);
        a.elapse(const Duration(seconds: 1));
        expect((api.gets.length, o.note.value), (2, '正在取 a.mov…（点这里取消）'));
        o.stop();
        a.flushMicrotasks();
        expect((api.gets.last.stopped, o.fetching, o.note.value), (true, false, null));
      }));

  testWidgets('the question names the file and its size', (t) async {
    late BuildContext context;
    await t.pumpWidget(wrap(Builder(builder: (c) {
      context = c;
      return const SizedBox();
    })));
    final f = FileTarget(file('a.mov'), 'a.mov');
    openTarget(context, f, o);
    await t.pump();
    api.gets.last.big(12 * 1024 * 1024);
    await t.pumpAndSettle();
    expect(find.text('a.mov 有 12 MB'), findsOneWidget);
    await t.tap(find.text('取消'));
    await t.pumpAndSettle();
    expect((api.gets.length, o.fetching), (1, false));
    openTarget(context, f, o);
    await t.pump();
    api.gets.last.big(12 * 1024 * 1024);
    await t.pumpAndSettle();
    await t.tap(find.text('下载并打开'));
    await t.pumpAndSettle();
    expect(api.gets, hasLength(3));
    api.gets.last.got(const GotFile('/c/a.mov'));
    await t.pumpAndSettle();
    expect(opened, ['/c/a.mov']);
    // Nobody to get it.
    openTarget(context, f, null);
    await t.pumpAndSettle();
    expect(api.gets, hasLength(3));
  });

  test('a_tap_takes_the_file_the_writing_means_now', () => fakeAsync((a) {
        final asked = <String>[];
        meant = (w) async {
          asked.add(w);
          return const TermFile(addr: 'other', path: '/v/a.md', size: 3);
        };
        tap(file('a.md'));
        a.flushMicrotasks();
        expect(asked, ['a.md']);
        expect(api.asked, [('111', 'other')]);
      }));

  test('a_tap_without_an_answer_uses_what_is_known', () => fakeAsync((a) {
        tap(file('a.md'));
        a.flushMicrotasks();
        expect(api.asked, [('111', 'rapp://111/t/w/a.md')]);
      }));

  test('stopped while it is asked what the writing means, or for the list: free at once', () => fakeAsync((a) {
        meant = (_) => Completer<TermFile?>().future;
        tap(file('a.md'));
        a.flushMicrotasks();
        o.stop();
        a.flushMicrotasks();
        expect((o.fetching, api.gets.length), (false, 0));
        meant = (_) async => null;
        listHeld = Completer();
        tap(file('a.md'));
        a.flushMicrotasks();
        api.gets.last.fail('not handed over');
        a.elapse(const Duration(seconds: 1));
        expect((lists, o.fetching), (1, true));
        o.stop();
        a.flushMicrotasks();
        expect((o.fetching, o.note.value), (false, null));
        tap(file('b.md'));
        a.flushMicrotasks();
        expect(api.gets, hasLength(2));
        // The late list is nobody's.
        listHeld!.complete(FileList([file('a.md')]));
        a.flushMicrotasks();
        expect(api.gets, hasLength(2));
        expect(api.asked.last.$2, endsWith('b.md'));
      }));

  test('a late word of an earlier open does not cover a newer note', () => fakeAsync((a) {
        openHeld = Completer();
        tap(file('a.xyz'));
        a.flushMicrotasks();
        api.gets.last.got(const GotFile('/c/a.xyz'));
        a.flushMicrotasks();
        expect(opened, ['/c/a.xyz']);
        tap(file('b.md'));
        a.flushMicrotasks();
        api.gets.last.fail('gone');
        a.flushMicrotasks();
        openHeld!.complete(false);
        a.flushMicrotasks();
        expect(o.note.value, '文件已经不在了');
      }));

  test('a_second_tap_while_fetching_is_ignored', () => fakeAsync((a) {
        tap(file('a.md'));
        tap(file('a.md'));
        tap(file('b.md'));
        a.flushMicrotasks();
        expect(api.gets, hasLength(1));
        api.gets.single.got(const GotFile('/c/a.md'));
        a.flushMicrotasks();
        tap(file('b.md'));
        a.flushMicrotasks();
        expect(api.gets, hasLength(2));
      }));

  test('after 300 ms it says that it is getting it', () => fakeAsync((a) {
        tap(file('a.md'));
        a.elapse(const Duration(milliseconds: 299));
        expect((o.note.value, o.fetching), (null, true));
        a.elapse(const Duration(milliseconds: 1));
        expect(o.note.value, '正在取 a.md…（点这里取消）');
        a.elapse(const Duration(minutes: 1));
        expect(o.note.value, '正在取 a.md…（点这里取消）');
        api.gets.single.got(const GotFile('/c/a.md'));
        a.flushMicrotasks();
        expect((o.note.value, o.fetching), (null, false));
      }));

  test('stopped by hand: nothing is said and nothing opens', () => fakeAsync((a) {
        tap(file('a.md'));
        a.elapse(const Duration(seconds: 1));
        o.stop();
        expect(o.note.value, isNull);
        a.elapse(const Duration(seconds: 1));
        expect((api.gets.single.stopped, o.note.value, o.fetching), (true, null, false));
        expect(opened, isEmpty);
      }));

  test('what went wrong is said, and goes after a while', () => fakeAsync((a) {
        const words = {
          'needs a person': '这个文件不在清单里了，等一下再点',
          'gone': '文件已经不在了',
          'denied': '这个位置的文件不能取',
          'no space': '本机空间不够',
          'changed': '文件正在被改写，等一下再点',
          'broken off': '传到一半断了，再点一次会接着传',
          'offline': '连不上对方',
          'no session': '那个终端已经结束',
          'busy': '没有取到',
        };
        for (final MapEntry(:key, :value) in words.entries) {
          tap(file('a.md'));
          a.flushMicrotasks();
          api.gets.last.fail(key);
          a.flushMicrotasks();
          expect(o.note.value, value, reason: key);
          a.elapse(const Duration(seconds: 10));
          expect(o.note.value, isNull);
        }
        expect(lists, 0);
      }));

  test('not handed over: the list is asked for again, and the file once more', () => fakeAsync((a) {
        listed = [file('a.md')];
        tap(file('a.md'));
        a.flushMicrotasks();
        api.gets.last.fail('not handed over');
        a.flushMicrotasks();
        expect((lists, api.gets.length, o.note.value), (1, 2, null));
        api.gets.last.got(const GotFile('/c/a.md'));
        a.flushMicrotasks();
        expect(opened, ['/c/a.md']);
        // Only once.
        tap(file('a.md'));
        a.flushMicrotasks();
        api.gets.last.fail('not handed over');
        a.flushMicrotasks();
        api.gets.last.fail('not handed over');
        a.flushMicrotasks();
        expect((lists, api.gets.length, o.note.value), (2, 4, '这个文件不在清单里了，等一下再点'));
        // Not in the list, or no list.
        for (final (l, fails) in [(<TermFile>[], false), (null, false), ([file('a.md')], true)]) {
          listed = l;
          listFails = fails;
          tap(file('a.md'));
          a.flushMicrotasks();
          api.gets.last.fail('not handed over');
          a.flushMicrotasks();
          expect(o.note.value, '这个文件不在清单里了，等一下再点');
        }
        expect(api.gets, hasLength(7));
      }));

  test('a copy from before is opened and says when it is from', () => fakeAsync((a) {
        tap(file('a.md'));
        a.flushMicrotasks();
        final at = DateTime(2026, 12, 8, 13, 20).millisecondsSinceEpoch;
        api.gets.last.got(GotFile('/c/a.md', stale: true, why: 'offline', at: at));
        a.flushMicrotasks();
        expect(opened, ['/c/a.md']);
        expect(o.note.value, '连不上对方，这是 12月8日 13:20 取的');
        tap(file('a.md'));
        a.flushMicrotasks();
        api.gets.last.got(const GotFile('/c/a.md', stale: true, why: 'gone'));
        a.flushMicrotasks();
        expect(o.note.value, '文件已经不在了，这是以前取的');
      }));

  test('runnable', () {
    const all = 'command tool sh bash zsh fish csh ksh app pkg mpkg dmg jar apk exe msi bat cmd com scr ps1 vbs vbe wsf '
        'wsh hta lnk url reg cpl pif desktop appimage run deb rpm scpt scptd applescript workflow terminal webloc '
        'inetloc fileloc action prefpane mobileconfig '
        'pl iso sparseimage sparsebundle afploc ftploc vncloc jnlp webarchive application appref-ms msix msixbundle appx '
        'appxbundle appinstaller msp sct wsc scf settingcontent-ms library-ms search-ms diagcab rdp xll pyc osascript ipa '
        'xpi crx vsix img cdr vhd vhdx';
    for (final e in all.split(' ')) {
      for (final os in ['macos', 'linux', 'windows', 'ios', 'android']) {
        expect(runnable('/w/a.$e', os), isTrue, reason: '$e on $os');
      }
      expect(runnable('/w/A.${e.toUpperCase()}', 'macos'), isTrue);
    }
    // An editor opens these elsewhere.
    for (final e in 'js jse py pyw pyz rb php lua msc chm'.split(' ')) {
      for (final (os, runs) in [('windows', true), ('macos', false), ('linux', false), ('ios', false), ('android', false)]) {
        expect(runnable('/w/a.$e', os), runs, reason: '$e on $os');
      }
    }
    for (final p in ['/w/a.md', '/w/a', '/w/x.sh/a.md', '/w/x.app/a', '/w/a.sh.txt']) {
      expect(runnable(p, 'macos'), isFalse, reason: p);
      expect(runnable(p, 'macos', executable: true), isTrue, reason: p);
    }
    // Windows drops these at the end of a name.
    expect(runnable(r'C:\w\a.exe. ', 'windows'), isTrue);
  });

  test('what can run is shown in its folder, not opened', () async {
    for (final name in ['a.command', 'A.EXE', 'a.desktop']) {
      final f = tap(file(name));
      await Future<void>.delayed(Duration.zero);
      api.gets.last.got(GotFile('/c/$name'));
      await f;
      expect(shown.last, '/c/$name');
      expect(o.note.value, '这个文件能运行，没有直接打开');
    }
    expect(opened, isEmpty);
    o.dispose();
  });

  test('a file of this computer that may be run is not opened either', () async {
    final dir = Directory.systemTemp.createTempSync('open_file_test');
    addTearDown(() => dir.deleteSync(recursive: true));
    final p = '${dir.path}/tool-x';
    File(p).writeAsStringSync('x');
    o = make();
    for (final (mode, into) in [('644', () => opened), ('755', () => shown)]) {
      Process.runSync('chmod', [mode, p]);
      final f = tap(file('tool-x'));
      await Future<void>.delayed(Duration.zero);
      api.gets.last.got(GotFile(p));
      await f;
      expect(into(), [p], reason: mode);
    }
    o.dispose();
  }, skip: Platform.isWindows);

  test('no app for it is said', () async {
    opens = false;
    final f = tap(file('a.xyz'));
    await Future<void>.delayed(Duration.zero);
    api.gets.last.got(const GotFile('/c/a.xyz'));
    await f;
    expect(o.note.value, '没有能打开它的应用');
    o.dispose();
  });

  test('dispose ends the get', () async {
    final f = tap(file('a.md'));
    await Future<void>.delayed(Duration.zero);
    o.dispose();
    await f;
    expect(api.gets.single.stopped, isTrue);
    expect(opened, isEmpty);
  });

  group('android', () {
    const channel = MethodChannel('rapp/android');
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    late List<(String, String)> calls;
    late bool app;

    setUp(() {
      caps = PlatformCaps.forOs('android');
      mobileChannel = AndroidChannel(channel);
      calls = [];
      app = true;
      m.setMockMethodCallHandler(channel, (c) async {
        calls.add((c.method, '${(c.arguments as Map)['path']}'));
        if (c.method == 'openFile' && !app) throw PlatformException(code: 'no_app');
        return null;
      });
      o = make(os: 'android');
    });
    tearDown(() {
      m.setMockMethodCallHandler(channel, null);
      o.dispose();
    });

    Future<void> get(String name) async {
      final f = tap(file(name));
      await Future<void>.delayed(Duration.zero);
      api.gets.last.got(GotFile('/c/$name'));
      await f;
    }

    test('opens with an app, and shares when there is none', () async {
      await get('a.md');
      expect(calls, [('openFile', '/c/a.md')]);
      calls.clear();
      app = false;
      await get('a.md');
      expect(calls, [('openFile', '/c/a.md'), ('share', '/c/a.md')]);
      expect(opened, isEmpty);
      expect(o.note.value, isNull);
    });

    test('what can run is shared', () async {
      await get('a.apk');
      expect(calls, [('share', '/c/a.apk')]);
      expect(shown, isEmpty);
    });
  });
}
