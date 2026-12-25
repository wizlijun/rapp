import 'dart:async';
import 'dart:io';

import 'package:fake_async/fake_async.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/phone/widgets.dart' show phoneTap;
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/folder_page.dart';
import 'package:rapp/term/get_progress.dart';
import 'package:rapp/term/lease.dart';
import 'package:rapp/term/link_api.dart';
import 'package:rapp/term/open_file.dart';
import 'package:rapp/term/term_files.dart';
import 'package:rapp/term/term_select.dart';
import 'package:rapp/ui/controls.dart' show RappButton;
import 'package:rapp/view/doc_actions.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/viewer_page.dart';
import 'package:rapp/view/web_page.dart';

import '../ui/helpers.dart';

class FakeGet implements FileGet {
  FakeGet([this.onProgress]);
  final _done = Completer<GotFile>();

  /// Who is told how far it is.
  final void Function(int got, int size)? onProgress;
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

class FakePreview implements FilePreviewGet {
  FakePreview(this.addr, this.onMaking, this.onProgress);
  final String addr;
  final _done = Completer<GotPreview?>();

  /// Who is told how far it is made, and how far it comes.
  final void Function(int pct, int ahead)? onMaking;
  final void Function(int got, int size)? onProgress;
  bool stopped = false;

  @override
  Future<GotPreview?> get done => _done.future;

  @override
  void stop() {
    stopped = true;
    if (!_done.isCompleted) fail('broken off');
  }

  void got(GotPreview? p) => _done.complete(p);
  void fail(String why) => _done.completeError(FileError(why));
}

class FakeFiles implements FilesApi {
  final gets = <FakeGet>[];
  final previews = <FakePreview>[];
  final asked = <(String, String)>[];
  final overs = <int?>[];
  final refs = <bool>[];

  /// The addresses to be opened on the device, each answered by the test.
  final theres = <(String, Completer<({String app, String name})>)>[];

  @override
  Future<FileList?> list(String device, String term) async => const FileList([]);

  @override
  FileGet get(String device, String addr, {int? askOver, bool refs = false, void Function(int got, int size)? onProgress}) {
    asked.add((device, addr));
    overs.add(askOver);
    this.refs.add(refs);
    gets.add(FakeGet(onProgress));
    return gets.last;
  }

  @override
  FilePreviewGet preview(String device, String addr,
      {void Function(int pct, int ahead)? onMaking, void Function(int got, int size)? onProgress}) {
    previews.add(FakePreview(addr, onMaking, onProgress));
    return previews.last;
  }

  @override
  Future<({String app, String name})> openThere(String device, String addr) {
    theres.add((addr, Completer()));
    return theres.last.$2.future;
  }

  /// The folders asked for.
  final dirs = <String>[];

  @override
  Future<DirListing> listDir(String device, String addr) async {
    dirs.add(addr);
    throw const FileError('unknown op');
  }

  @override
  FilePut put(String device, String term, String file, {void Function(int sent, int size)? onProgress, bool again = false}) =>
      throw UnimplementedError();
}

/// Never asked: the opener only hands it on.
class _NoLinks implements LinkApi {
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) =>
      throw UnimplementedError();
}

const askOver = 5 * 1024 * 1024;

/// A channel whose pages say nothing.
class _Quiet extends Fake implements MobileChannel {
  @override
  Stream<PageEvent> get pageEvents => const Stream.empty();
}

TermFile file(String name, {int? size = 10}) =>
    TermFile(addr: 'rapp://111/t/w/$name', path: '/w/$name', size: size, seen: [name]);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late FakeFiles api;
  late List<String> opened, shown;

  /// What the app's own page was asked to show.
  late List<ViewFile> viewed;

  /// Whether it can be shown where it was tapped, and what the person is told wherever they are.
  late bool viewable;
  late List<String> told;
  late List<TermFile> confirms;
  late bool yes, opens, listFails;

  /// What the last list said of the device, and what was asked with 「在远端打开」 in it.
  late bool? canThere;
  late List<bool> offered;
  late int over;

  /// The answer to the question; null: as [yes] says.
  BigFile? answer;
  late List<(String, String)> apps;

  /// What the person, who is elsewhere, is told instead of the app being opened here.
  String? away;

  /// What a writing means now, when a tap asks.
  late Future<TermFile?> Function(String written) meant;
  late List<TermFile>? listed;
  Completer<FileList?>? listHeld;
  Completer<bool>? openHeld;
  late int lists;
  late FileOpener o;
  final savedCaps = caps, savedChannel = mobileChannel;

  FileOpener make(
          {String os = 'macos',
          Future<bool> Function(String)? executable,
          bool previews = false,
          String deviceName = '',
          String? term,
          ShareLinkTarget? Function(String source)? linkOf}) =>
      FileOpener(
        api: api,
        device: '111',
        deviceName: deviceName,
        term: term,
        meant: (w) => meant(w),
        list: () async {
          lists++;
          if (listFails) throw StateError('offline');
          final l = listed;
          return listHeld?.future ?? (l == null ? null : FileList(l, opens: true));
        },
        askOver: () => over,
        opens: () => canThere,
        openApp: (app, name) {
          if (away == null) apps.add((app, name));
          return away;
        },
        tell: told.add,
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
        previews: previews,
        linkOf: linkOf,
      );

  setUp(() {
    caps = PlatformCaps.forOs('macos');
    api = FakeFiles();
    opened = [];
    shown = [];
    viewed = [];
    viewable = true;
    told = [];
    confirms = [];
    yes = opens = true;
    listFails = false;
    canThere = false;
    offered = [];
    over = askOver;
    answer = null;
    apps = [];
    away = null;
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

  Future<bool> view(ViewFile f) async {
    viewed.add(f);
    return viewable;
  }

  Future<void> tap(TermFile f) => o.open(FileTarget(f, f.seen.first), view: view, confirm: (f, {required there}) async {
        confirms.add(f);
        offered.add(there);
        return answer ?? (yes ? BigFile.download : BigFile.cancel);
      });

  test('a small file is got and opened, with nothing said', () => fakeAsync((a) {
        tap(file('a.md'));
        a.flushMicrotasks();
        expect(api.asked, [('111', 'rapp://111/t/w/a.md')]);
        api.gets.single.got(const GotFile('/c/a.md'));
        a.elapse(const Duration(seconds: 1));
        expect([for (final f in viewed) f.path], ['/c/a.md'], reason: 'a computer shows it on the app\'s own page too');
        expect(opened, isEmpty);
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
        final answer = Completer<BigFile>();
        o.open(FileTarget(file('a.mov'), 'a.mov'), view: view, confirm: (_, {required there}) => answer.future);
        a.elapse(const Duration(seconds: 1));
        expect(o.note.value, '正在取 a.mov…（点这里取消）');
        api.gets.last.big(askOver + 1);
        a.elapse(const Duration(seconds: 1));
        expect((o.note.value, o.fetching), (null, true));
        answer.complete(BigFile.download);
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
    expect(find.text('在远端打开'), findsNothing);
    await t.tap(find.text('取消'));
    await t.pumpAndSettle();
    expect((api.gets.length, o.fetching), (1, false));
    openTarget(context, f, o);
    await t.pump();
    api.gets.last.big(12 * 1024 * 1024);
    await t.pumpAndSettle();
    await t.tap(find.text('仍然下载'));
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

  testWidgets('a tapped url opens in the browser here', (t) async {
    final (here, view, system0) = (browserHere, webView, systemBrowser);
    addTearDown(() {
      browserHere = here;
      webView = view;
      systemBrowser = system0;
    });
    final system = <String>[];
    systemBrowser = (url) async => system.add(url);
    webView = (params) => const SizedBox.expand();
    mobileChannel = _Quiet();
    o = make(deviceName: 'mac-mini');
    late BuildContext context;
    await t.pumpWidget(wrap(Builder(builder: (c) {
      context = c;
      return const SizedBox();
    })));
    browserHere = true;
    openTarget(context, const UrlTarget('https://e.test'), o);
    await t.pumpAndSettle();
    expect(find.byType(WebPage), findsOneWidget);
    expect(find.text('e.test'), findsOneWidget);
    await t.tap(find.byKey(DocAction.back.key));
    await t.pumpAndSettle();
    openTarget(context, const UrlTarget('http://127.0.0.1:8080'), o);
    await t.pumpAndSettle();
    expect(find.text('这个地址在 mac-mini 上，这里打不开'), findsOneWidget);
    expect(find.byType(WebPage), findsNothing);
    browserHere = false;
    openTarget(context, const UrlTarget('https://e.test/b'), o);
    await t.pumpAndSettle();
    expect(system, ['https://e.test/b']);
    expect(find.byType(WebPage), findsNothing);
  });

  testWidgets('a tapped localhost link leases the port for the session\'s terminal and opens it', (t) async {
    final (here, view) = (browserHere, webView);
    addTearDown(() {
      browserHere = here;
      webView = view;
      linkLeases = null;
      thisDeviceId = () => null;
    });
    final leases = linkLeases = _Leases();
    thisDeviceId = () => 'me';
    final urls = <Object?>[];
    webView = (params) {
      urls.add(params['url']);
      return const SizedBox.expand();
    };
    mobileChannel = _Quiet();
    browserHere = true;
    o = make(deviceName: 'mac-mini', term: 'term:pty:k1');
    late BuildContext context;
    await t.pumpWidget(wrap(Builder(builder: (c) {
      context = c;
      return const SizedBox();
    })));
    openTarget(context, const UrlTarget('http://localhost:53428/?key=abc'), o);
    await t.pumpAndSettle();
    expect(leases.calls, [
      ['111', 53428, 'http', 'term:pty:k1'],
    ]);
    expect(urls, ['http://localhost:28005/?key=abc']);
    expect(find.text('已临时分享 53428 → 28005'), findsOneWidget);
  });

  testWidgets('a folder opens its page, and nothing is got; nobody to ask: nothing', (t) async {
    late BuildContext context;
    await t.pumpWidget(wrap(Builder(builder: (c) {
      context = c;
      return const SizedBox();
    })));
    const out = TermFile(addr: 'rapp://111/t/w/out', path: '/w/out', seen: ['out/'], dir: true);
    openTarget(context, const FileTarget(out, 'out/'), null);
    await t.pumpAndSettle();
    expect(find.byType(FolderPage), findsNothing);
    openTarget(context, const FileTarget(out, 'out/'), o);
    await t.pumpAndSettle();
    expect(find.byType(FolderPage), findsOneWidget);
    expect(api.dirs, ['rapp://111/t/w/out']);
    expect((api.gets.length, api.previews.length, lists), (0, 0, 0));
  });

  test('a relative path in full-width brackets is got by its absolute path (SF-261213-30)', () => fakeAsync((a) {
        const p = 'stat/x.md';
        const f = TermFile(addr: 'rapp://111/t/r/stat/x.md', path: '/r/stat/x.md', size: 10, seen: [p]);
        final t = targetsIn('报告在（$p）', files: [f]).single.target as FileTarget;
        expect(t.written, p);
        o.open(t, view: view, confirm: (_, {required there}) async => BigFile.cancel);
        a.flushMicrotasks();
        expect(api.asked, [('111', 'rapp://111/t/r/stat/x.md')]);
        api.gets.single.got(const GotFile('/c/x.md'));
        a.flushMicrotasks();
      }));

  testWidgets('a relative folder opens one level, by its absolute path (SF-261213-30)', (t) async {
    late BuildContext context;
    await t.pumpWidget(wrap(Builder(builder: (c) {
      context = c;
      return const SizedBox();
    })));
    const stat = TermFile(addr: 'rapp://111/t/r/stat', path: '/r/stat', seen: ['stat/'], dir: true);
    final target = targetsIn('目录（stat/）', files: [stat]).single.target;
    openTarget(context, target, o);
    await t.pumpAndSettle();
    expect(find.byType(FolderPage), findsOneWidget);
    expect(api.dirs, ['rapp://111/t/r/stat']);
    expect((api.gets.length, api.previews.length), (0, 0));
  });

  test('a file from a folder page is not looked for on the screen', () => fakeAsync((a) {
        final asked = <String>[];
        meant = (w) async {
          asked.add(w);
          return file('b.md');
        };
        o.open(FileTarget(file('a.md'), '/w/a.md', inFolder: true), view: view, confirm: (_, {required there}) async => BigFile.cancel);
        a.flushMicrotasks();
        expect(asked, isEmpty);
        expect(api.asked, [('111', 'rapp://111/t/w/a.md')]);
        api.gets.single.got(const GotFile('/c/a.md'));
        a.flushMicrotasks();
      }));

  testWidgets('the question offers to open it there too, on a phone with buttons high enough', (t) async {
    late BuildContext context;
    await t.pumpWidget(wrap(Builder(builder: (c) {
      context = c;
      return const SizedBox();
    })));
    canThere = true;
    final f = FileTarget(file('a.mov'), 'a.mov');
    final entered = <String>[];
    for (final phone in [false, true]) {
      openTarget(context, f, o, phoneEnter: phone ? entered.add : null);
      await t.pump();
      api.gets.last.big(6 * 1024 * 1024);
      await t.pumpAndSettle();
      for (final label in ['在远端打开', '仍然下载', '取消']) {
        final b = find.widgetWithText(RappButton, label);
        expect(b, findsOneWidget);
        if (phone) expect(t.getSize(b).height, greaterThanOrEqualTo(phoneTap));
      }
      await t.tap(find.text('在远端打开'));
      await t.pumpAndSettle();
      api.theres.last.$2.complete((app: 'com.apple.QuickTimePlayerX', name: 'QuickTime Player'));
      await t.pumpAndSettle();
    }
    expect(api.gets, hasLength(2), reason: 'only the two that asked');
    expect(apps, hasLength(2));
    expect(entered, ['111/com.apple.QuickTimePlayerX']);
    // Elsewhere by then: not entered; a phone has no hint line, so it is told there too.
    away = '已在 mini 上用 X 打开';
    openTarget(context, f, o, phoneEnter: entered.add);
    await t.pump();
    api.gets.last.big(6 * 1024 * 1024);
    await t.pumpAndSettle();
    await t.tap(find.text('在远端打开'));
    await t.pumpAndSettle();
    api.theres.last.$2.complete((app: 'com.x', name: 'X'));
    await t.pumpAndSettle();
    expect(find.text('已在 mini 上用 X 打开'), findsOneWidget);
    expect(entered, hasLength(1));
  });

  group('open it there', () {
    /// A big file was tapped and is asked about.
    void big(FakeAsync a, {String name = 'a.mov'}) {
      tap(file(name));
      a.flushMicrotasks();
      api.gets.last.big(askOver + 1);
      a.flushMicrotasks();
    }

    test('is offered as the last list said; without one the list is asked for, not for long', () => fakeAsync((a) {
          yes = false;
          canThere = true;
          big(a);
          canThere = false;
          big(a);
          expect(offered, [true, false]);
          expect(lists, 0);
          canThere = null;
          big(a);
          expect((offered.last, lists), (true, 1));
          listed = null;
          big(a);
          expect((offered.last, lists), (false, 2));
          listFails = true;
          big(a);
          expect((offered.last, lists), (false, 3));
          listFails = false;
          listHeld = Completer();
          big(a);
          expect(offered, hasLength(5));
          a.elapse(const Duration(seconds: 2));
          expect((offered.length, offered.last), (6, false));
        }));

    test('nothing is got; then the app is opened here', () => fakeAsync((a) {
          canThere = true;
          answer = BigFile.there;
          big(a);
          expect((api.theres.single.$1, api.gets.length), ('rapp://111/t/w/a.mov', 1));
          expect((o.note.value, o.fetching), ('正在那台设备上打开…（点这里不等了）', true));
          // Its app can be slow to start.
          a.elapse(const Duration(seconds: 44));
          expect((o.note.value, apps.length), ('正在那台设备上打开…（点这里不等了）', 0));
          api.theres.single.$2.complete((app: 'com.x', name: 'X'));
          a.flushMicrotasks();
          expect((o.note.value, o.fetching, api.gets.length), (null, false, 1));
          expect(apps, [('com.x', 'X')]);
          expect([...opened, ...shown], isEmpty);
        }));

    test('stopped: it is not waited for any more, and the late answer opens nothing', () => fakeAsync((a) {
          canThere = true;
          for (final fails in [false, true]) {
            answer = BigFile.there;
            big(a);
            o.stop();
            a.flushMicrotasks();
            expect((o.note.value, o.fetching), (null, false));
            final late = api.theres.last.$2;
            fails ? late.completeError(const FileError('failed')) : late.complete((app: 'com.x', name: 'X'));
            a.flushMicrotasks();
            expect((apps.length, o.note.value), (0, null));
          }
        }));

    test('what went wrong is said', () => fakeAsync((a) {
          canThere = true;
          answer = BigFile.there;
          const words = {
            'runnable': '这个文件能运行，没有在远端打开',
            'no app': '那台设备上没有能打开它的应用',
            'unknown op': '对方版本太旧',
            'old version': '对方版本太旧',
            'old service': '本机的 rApp 服务太旧，重启 rApp 再试',
            'not supported': '那台设备不能打开文件',
            'failed': '那台设备上的应用没有打开，再试一次',
            'denied': '这个位置的文件不能打开',
            'gone': '文件已经不在了',
            'offline': '连不上对方',
            'no session': '那个终端已经结束',
            'not handed over': '终端里已经找不到这个路径了，取不了',
            'whatever': '没有在远端打开',
          };
          for (final MapEntry(:key, :value) in words.entries) {
            big(a);
            api.theres.last.$2.completeError(FileError(key));
            a.flushMicrotasks();
            expect((o.note.value, o.fetching), (value, false), reason: key);
            a.elapse(const Duration(seconds: 10));
            expect(o.note.value, isNull);
          }
          expect(apps, isEmpty);
        }));
  });

  test('what a document refers to comes with every get', () => fakeAsync((a) {
        listed = [file('a.md')];
        tap(file('a.md'));
        a.flushMicrotasks();
        api.gets.last.fail('not handed over');
        a.flushMicrotasks();
        api.gets.last.big(askOver + 1);
        a.flushMicrotasks();
        expect(api.refs, [true, true, true]);
      }));

  test('how much is too much is asked at each tap', () => fakeAsync((a) {
        for (final mb in [5, 1, 100]) {
          over = mb * 1024 * 1024;
          tap(file('a.mov'));
          a.flushMicrotasks();
          api.gets.last.got(const GotFile('/c/a.mov'));
          a.flushMicrotasks();
          expect(api.overs.last, mb * 1024 * 1024);
        }
      }));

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
        tap(file('a.pdf'));
        a.flushMicrotasks();
        api.gets.last.got(const GotFile('/c/a.pdf'));
        a.flushMicrotasks();
        expect(opened, ['/c/a.pdf']);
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

  test('after 1 s it says that it is getting it', () => fakeAsync((a) {
        tap(file('a.md'));
        a.elapse(const Duration(milliseconds: 999));
        expect((o.note.value, o.fetching), (null, true));
        a.elapse(const Duration(milliseconds: 1));
        expect(o.note.value, '正在取 a.md…（点这里取消）');
        a.elapse(const Duration(minutes: 1));
        expect(o.note.value, '正在取 a.md…（点这里取消）');
        api.gets.single.got(const GotFile('/c/a.md'));
        a.flushMicrotasks();
        expect((o.note.value, o.fetching), (null, false));
      }));

  test('then how far it is, how fast, and how long it still takes', () => fakeAsync((a) {
        const size = 12582912, perSecond = 1153433;
        tap(file('a.png'));
        a.elapse(const Duration(seconds: 1));
        expect(o.note.value, '正在取 a.png…（点这里取消）');
        final g = api.gets.single;
        g.onProgress!(3355443 - 2 * perSecond, size);
        expect(o.note.value, '正在取 a.png 1.0 / 12 MB（点这里取消）');
        a.elapse(const Duration(seconds: 1));
        g.onProgress!(3355443 - perSecond, size);
        a.elapse(const Duration(seconds: 1));
        g.onProgress!(3355443, size);
        expect(o.note.value, '正在取 a.png 3.2 / 12 MB · 1.1 MB/s · 还要 8 秒（点这里取消）');
        g.got(const GotFile('/c/a.png'));
        a.flushMicrotasks();
        expect((o.note.value, o.fetching), (null, false));
        g.onProgress!(size, size);
        expect(o.note.value, isNull, reason: 'it is over');
      }));

  test('a get that stands still no longer says how fast, nor how long it takes', () => fakeAsync((a) {
        const size = 12582912, perSecond = 1153433;
        tap(file('a.png'));
        a.elapse(const Duration(seconds: 1));
        final g = api.gets.single;
        g.onProgress!(3355443 - 2 * perSecond, size);
        a.elapse(const Duration(seconds: 1));
        g.onProgress!(3355443 - perSecond, size);
        a.elapse(const Duration(seconds: 1));
        g.onProgress!(3355443, size);
        expect(o.note.value, '正在取 a.png 3.2 / 12 MB · 1.1 MB/s · 还要 8 秒（点这里取消）');
        // Nothing more is told: the other device tells only when more came.
        a.elapse(const Duration(seconds: 2));
        expect(o.note.value, contains('/s · 还要'), reason: 'still some in the last 3 s');
        a.elapse(const Duration(seconds: 1));
        expect(o.note.value, '正在取 a.png 3.2 / 12 MB（点这里取消）');
        g.onProgress!(3355443 + perSecond, size);
        expect(o.note.value, contains('/s · 还要'));
        g.got(const GotFile('/c/a.png'));
        a.flushMicrotasks();
        a.elapse(const Duration(seconds: 10));
        expect((o.note.value, o.fetching, a.periodicTimerCount), (null, false, 0));
      }));

  test('a get that ends within 1 s says nothing, even when it tells how far it is', () => fakeAsync((a) {
        tap(file('a.png'));
        a.flushMicrotasks();
        api.gets.single.onProgress!(5, 10);
        a.elapse(const Duration(milliseconds: 500));
        api.gets.single.onProgress!(10, 10);
        expect(o.note.value, isNull);
        a.elapse(const Duration(milliseconds: 499));
        expect(o.note.value, isNull);
        api.gets.single.got(const GotFile('/c/a.png'));
        a.elapse(const Duration(seconds: 1));
        expect(o.note.value, isNull);
        expect([for (final f in viewed) f.path], ['/c/a.png']);
      }));

  test('told before the quiet time is up: what it says then is how far it is', () => fakeAsync((a) {
        tap(file('a.png'));
        a.flushMicrotasks();
        api.gets.single.onProgress!(5 * 1024, 10 * 1024);
        a.elapse(const Duration(seconds: 1));
        expect(o.note.value, '正在取 a.png 5.0 / 10 KB（点这里取消）');
      }));

  test('the second get after a size question tells how far it is too', () => fakeAsync((a) {
        tap(file('a.mov'));
        a.flushMicrotasks();
        api.gets.single.big(askOver + 1);
        a.flushMicrotasks();
        expect(api.gets, hasLength(2));
        // The quiet time begins again.
        api.gets.last.onProgress!(1024 * 1024, 10 * 1024 * 1024);
        expect(o.note.value, isNull);
        a.elapse(const Duration(seconds: 1));
        expect(o.note.value, '正在取 a.mov 1.0 / 10 MB（点这里取消）');
        api.gets.last.onProgress!(2 * 1024 * 1024, 10 * 1024 * 1024);
        expect(o.note.value, '正在取 a.mov 2.0 / 10 MB · 1.0 MB/s · 还要 8 秒（点这里取消）');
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
        expect([for (final f in viewed) f.path], ['/c/a.md']);
        // Only once.
        tap(file('a.md'));
        a.flushMicrotasks();
        api.gets.last.fail('not handed over');
        a.flushMicrotasks();
        api.gets.last.fail('not handed over');
        a.flushMicrotasks();
        expect((lists, api.gets.length, o.note.value), (2, 4, '终端里已经找不到这个路径了，取不了'));
        // Not in the list, or no list.
        for (final (l, fails) in [(<TermFile>[], false), (null, false), ([file('a.md')], true)]) {
          listed = l;
          listFails = fails;
          tap(file('a.md'));
          a.flushMicrotasks();
          api.gets.last.fail('not handed over');
          a.flushMicrotasks();
          expect(o.note.value, '终端里已经找不到这个路径了，取不了');
        }
        expect(api.gets, hasLength(7));
      }));

  // SF-261213-35: a tap that cannot get its file is told why, never left without a word.
  test('a file deleted since it was written: the tap says so', () => fakeAsync((a) {
        tap(file('a.md'));
        a.flushMicrotasks();
        api.gets.last.fail('gone');
        a.flushMicrotasks();
        expect((o.note.value, o.fetching), ('文件已经不在了', false));
        expect(opened, isEmpty);
      }));

  test('a copy from before is opened and says when it is from', () => fakeAsync((a) {
        tap(file('a.md'));
        a.flushMicrotasks();
        final at = DateTime(2026, 12, 8, 13, 20).millisecondsSinceEpoch;
        api.gets.last.got(GotFile('/c/a.md', stale: true, why: 'offline', at: at));
        a.flushMicrotasks();
        expect([for (final f in viewed) f.path], ['/c/a.md']);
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
    // Text that may not run is the app's page's.
    for (final (mode, into) in [('644', () => [for (final f in viewed) f.path]), ('755', () => shown)]) {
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
    final f = tap(file('a.pdf'));
    await Future<void>.delayed(Duration.zero);
    api.gets.last.got(const GotFile('/c/a.pdf'));
    await f;
    expect(o.note.value, '这个格式打不开，已在文件夹里显示，可以另存到别处');
    expect(shown, ['/c/a.pdf']);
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

    Future<void> get(String name, {GotFile? got}) async {
      final f = tap(file(name));
      await Future<void>.delayed(Duration.zero);
      api.gets.last.got(got ?? GotFile('/c/$name'));
      await f;
    }

    test('opens with an app, and shares when there is none', () async {
      await get('a.pdf');
      expect(calls, [('openFile', '/c/a.pdf')]);
      calls.clear();
      app = false;
      await get('a.pdf');
      expect(calls, [('openFile', '/c/a.pdf'), ('share', '/c/a.pdf')]);
      expect([...opened, ...viewed], isEmpty);
      expect(o.note.value, isNull);
    });

    test('a web page goes to the app\'s browser with its note, not to the platform', () async {
      for (final name in ['a.html', 'b.HTM']) {
        await get(name);
      }
      expect(o.note.value, isNull);
      final at = DateTime(2026, 12, 8, 13, 20).millisecondsSinceEpoch;
      await get('a.html', got: GotFile('/c/a.html', stale: true, why: 'offline', at: at));
      expect([for (final f in viewed) (f.path, f.staleLine)], [
        ('/c/a.html', null),
        ('/c/b.HTM', null),
        ('/c/a.html', '连不上对方，这是 12月8日 13:20 取的'),
      ]);
      expect([...calls, ...opened], isEmpty);
    });

    test('the page can make a link for the file that was meant, in the opener\'s session', () async {
      final doc = ShareLinkDoc(localDir: () => null);
      ShareLinkTarget target(String source) => ShareLinkTarget(api: _NoLinks(), doc: doc, device: '111', term: 't', path: source);
      o = make(os: 'android', term: 't', linkOf: target);
      meant = (_) async => const TermFile(addr: 'other', path: '/v/a.md');
      await get('a.md');
      final link = viewed.single.link!;
      expect((link.device, link.term, link.path), ('111', 't', '/v/a.md'));
      o = make(os: 'android');
      await get('b.md');
      expect(viewed.last.link, isNull, reason: 'nobody to make one');
    });

    test('Markdown, pictures and text are shown on the app\'s own page', () async {
      meant = (_) async => const TermFile(addr: 'other', path: '/v/a.md');
      await get('a.md');
      final f = viewed.single;
      expect((f.path, f.source, f.device, f.staleLine), ('/c/a.md', '/v/a.md', '111', null));
      meant = (_) async => null;
      await get('a.png');
      await get('Makefile');
      expect([for (final f in viewed.skip(1)) f.path], ['/c/a.png', '/c/Makefile']);
      final at = DateTime(2026, 12, 8, 13, 20).millisecondsSinceEpoch;
      await get('a.md', got: GotFile('/c/a.md', stale: true, why: 'offline', at: at));
      expect(viewed.last.staleLine, '连不上对方，这是 12月8日 13:20 取的');
      expect([...calls, ...opened], isEmpty);
    });

    test('Markdown of more than 2 MB is the system\'s', () async {
      final dir = Directory.systemTemp.createTempSync('open_file_test');
      addTearDown(() => dir.deleteSync(recursive: true));
      final path = '${dir.path}/a.md';
      File(path).writeAsStringSync('x' * (2 * 1024 * 1024 + 1));
      await get('a.md', got: GotFile(path));
      expect(calls, [('openFile', path)]);
      expect(viewed, isEmpty);
    });

    test('text with a NUL at its start is no text: a known kind goes to the system, any other is to be saved', () async {
      final dir = Directory.systemTemp.createTempSync('open_file_test');
      addTearDown(() => dir.deleteSync(recursive: true));
      for (final (name, nul, system) in [('tool', 0, false), ('a.log', 8191, true), ('b.log', 8192, false), ('a.md', 0, false), ('c.log', -1, false)]) {
        calls.clear();
        viewed.clear();
        final path = '${dir.path}/$name';
        final bytes = List.filled(9000, 0x61);
        if (nul >= 0) bytes[nul] = 0;
        File(path).writeAsBytesSync(bytes);
        await get(name, got: GotFile(path));
        expect((calls.length, viewed.length), system ? (1, 0) : (0, 1), reason: name);
      }
    });

    test('it cannot be shown where it was tapped: the person is told that it is here', () async {
      await get('a.md');
      expect(told, isEmpty);
      viewable = false;
      final away = <String>[];
      final f = o.open(FileTarget(file('a.md'), 'a.md'),
          view: view, away: away.add, confirm: (_, {required there}) async => BigFile.cancel);
      await Future<void>.delayed(Duration.zero);
      api.gets.last.got(const GotFile('/c/a.md'));
      await f;
      expect((told.join(), away.join()), ('a.md 取到了，再点一次就打开', 'a.md 取到了，再点一次就打开'));
      expect(o.note.value, isNull);
    });

    testWidgets('where it was tapped is gone: nothing opens', (t) async {
      for (final there in [true, false]) {
        late BuildContext context;
        await t.pumpWidget(wrap(Builder(builder: (c) {
          context = c;
          return const SizedBox();
        })));
        openTarget(context, FileTarget(file('a.md'), 'a.md'), o);
        await t.pump();
        if (!there) await t.pumpWidget(wrap(const Text('elsewhere')));
        api.gets.last.got(const GotFile('/c/a.md'));
        await t.pumpAndSettle();
        expect(find.byType(ViewerPage), there ? findsOneWidget : findsNothing);
        expect(told, there ? isEmpty : ['a.md 取到了，再点一次就打开']);
        await t.pumpWidget(const SizedBox());
      }
      expect(calls, isEmpty);
    });

    test('what can run is shared', () async {
      await get('a.apk');
      expect(calls, [('share', '/c/a.apk')]);
      expect(shown, isEmpty);
    });

    group('previews', () {
      const mb = 1024 * 1024;
      setUp(() {
        o.dispose();
        o = make(os: 'android', previews: true);
      });

      GotPreview preview(String path, {bool stale = false, String? why, int? at, int? orig = 62 * mb ~/ 10}) =>
          GotPreview(path, kind: PreviewKind.image, bytes: 2 * mb, orig: orig, width: 2048, height: 1536, stale: stale, why: why, at: at);

      /// Taps [name] and hands over [p] as its preview; what the app's page was asked to show of it.
      Future<ViewFile?> previewed(String name, GotPreview p) async {
        final f = tap(file(name));
        await Future<void>.delayed(Duration.zero);
        api.previews.last.got(p);
        await f;
        return viewed.lastOrNull;
      }

      test('a_picture_is_previewed_on_a_phone', () async {
        canThere = true;
        final f = tap(file('a.png', size: 50 * mb));
        await Future<void>.delayed(Duration.zero);
        expect((api.previews.single.addr, api.gets.length), ('rapp://111/t/w/a.png', 0));
        api.previews.single.got(preview('/c/previews/a.png.jpg'));
        await f;
        final v = viewed.single;
        expect((v.path, v.source, v.device), ('/c/previews/a.png.jpg', '/w/a.png', '111'));
        final p = v.preview!;
        expect((p.kind, p.bytes, p.orig, p.width, p.height, p.opens), (PreviewKind.image, 2 * mb, 62 * mb ~/ 10, 2048, 1536, true));
        expect((api.gets.length, confirms.length, calls.length, o.note.value, o.fetching), (0, 0, 0, null, false));
      });

      test('while it is made and while it comes, the note says how far', () => fakeAsync((a) {
            tap(file('a.png'));
            a.flushMicrotasks();
            final p = api.previews.single;
            p.onMaking!(0, 1);
            expect(o.note.value, isNull, reason: 'the quiet time');
            a.elapse(const Duration(seconds: 1));
            expect(o.note.value, '排队压缩 a.png（前面还有 1 个）');
            p.onMaking!(40, 0);
            expect(o.note.value, '正在压缩 a.png 40%（点这里取消）');
            p.onProgress!(mb, 2 * mb);
            expect(o.note.value, '正在取 a.png 1.0 / 2.0 MB（点这里取消）');
            a.elapse(const Duration(seconds: 1));
            p.onProgress!(mb + mb ~/ 2, 2 * mb);
            expect(o.note.value, '正在取 a.png 1.5 / 2.0 MB · 512 KB/s · 还要 1 秒（点这里取消）');
            // Nothing told yet: as any get.
            o.stop();
            a.flushMicrotasks();
            tap(file('b.png'));
            a.elapse(const Duration(seconds: 1));
            expect(o.note.value, '正在取 b.png…（点这里取消）');
          }));

      test('the preview of a video goes to the app\'s page too', () async {
        final v = await previewed('a.mov', GotPreview('/c/a.mov.mp4', kind: PreviewKind.video, bytes: 12 * mb, orig: 340 * mb));
        expect((v!.path, v.preview!.kind, calls.length), ('/c/a.mov.mp4', PreviewKind.video, 0));
      });

      test('no_preview_means_the_original_as_before', () async {
        canThere = true;
        yes = false;
        final f = tap(file('a.png'));
        await Future<void>.delayed(Duration.zero);
        api.previews.single.got(null);
        await Future<void>.delayed(Duration.zero);
        expect(api.overs, [askOver]);
        expect(api.refs, [true]);
        api.gets.single.big(askOver + 1);
        await f;
        expect(confirms.single.size, askOver + 1);
        expect(offered, [true]);
        expect(viewed, isEmpty);
      });

      test('a_computer_never_asks_for_a_preview, nor does a gif or a pdf', () async {
        Future<void> get(String name) async {
          final f = tap(file(name));
          await Future<void>.delayed(Duration.zero);
          api.gets.last.got(GotFile('/c/$name'));
          await f;
        }

        await get('a.gif');
        await get('a.pdf');
        o.dispose();
        o = make(os: 'android');
        await get('a.png');
        expect((api.previews.length, api.gets.length), (0, 3));
      });

      test('a_tap_after_cancel_asks_again', () => fakeAsync((a) {
            tap(file('a.mov'));
            a.elapse(const Duration(seconds: 1));
            api.previews.single.onMaking!(40, 0);
            o.stop();
            a.flushMicrotasks();
            expect((api.previews.single.stopped, o.note.value, o.fetching), (true, null, false));
            a.elapse(const Duration(seconds: 10));
            expect(o.note.value, isNull);
            tap(file('a.mov'));
            a.flushMicrotasks();
            expect((api.previews.length, api.gets.length), (2, 0));
          }));

      test('a stale preview says when it is from; a failed one says why', () async {
        final at = DateTime(2026, 12, 8, 13, 20).millisecondsSinceEpoch;
        final v = (await previewed('a.png', preview('/c/a.png.jpg', stale: true, why: 'offline', at: at, orig: null)))!;
        expect((v.staleLine, v.preview!.orig), ('连不上对方，这是 12月8日 13:20 取的', null));
        expect(o.note.value, '连不上对方，这是 12月8日 13:20 取的');
        final f = tap(file('a.png'));
        await Future<void>.delayed(Duration.zero);
        api.previews.last.fail('gone');
        await f;
        expect((o.note.value, viewed.length, api.gets.length), ('文件已经不在了', 1, 0));
      });

      test('one too high for the page is the system\'s, with no 「原图」', () async {
        final dir = Directory.systemTemp.createTempSync('open_file_test');
        addTearDown(() => dir.deleteSync(recursive: true));
        final path = '${dir.path}/tall.png.jpg';
        File(path).writeAsBytesSync(tallPng(16385));
        await previewed('tall.png', preview(path));
        expect(calls, [('openFile', path)]);
        expect(viewed, isEmpty);
      });

      group('the original', () {
        late Original original;
        late List<int> sizes;
        late bool getIt;
        setUp(() async {
          canThere = true;
          original = (await previewed('a.png', preview('/c/a.png.jpg')))!.preview!.original;
          sizes = [];
          getIt = true;
        });

        Future<String?> fetch() => original.fetch(confirm: (size) async {
              sizes.add(size);
              return getIt;
            });

        test('is asked about over the limit, and comes with how far it is', () async {
          getIt = false;
          var f = fetch();
          await Future<void>.delayed(Duration.zero);
          expect(api.overs, [askOver]);
          expect(api.refs, [false]);
          api.gets.last.big(askOver + 1);
          expect(await f, isNull);
          expect(sizes, [askOver + 1]);
          expect((api.gets.length, original.note.value), (1, null));
          getIt = true;
          f = fetch();
          await Future<void>.delayed(Duration.zero);
          api.gets.last.big(askOver + 1);
          await Future<void>.delayed(Duration.zero);
          expect((api.overs.last, api.refs.last, api.gets.length), (null, false, 3));
          api.gets.last.onProgress!(mb, 10 * mb);
          expect(original.note.value, gettingWords('a.png', mb, 10 * mb, null));
          api.gets.last.got(const GotFile('/c/a.png'));
          expect(await f, '/c/a.png');
          expect(original.note.value, isNull);
          // A small one just comes.
          f = fetch();
          await Future<void>.delayed(Duration.zero);
          api.gets.last.got(const GotFile('/c/a.png'));
          expect((await f, sizes.length), ('/c/a.png', 2));
        });

        test('one that stands still no longer says how fast', () => fakeAsync((a) {
              fetch();
              a.flushMicrotasks();
              final g = api.gets.last;
              g.onProgress!(0, 10 * mb);
              a.elapse(const Duration(seconds: 1));
              g.onProgress!(mb, 10 * mb);
              expect(original.note.value, 'a.png 1.0 / 10 MB · 1.0 MB/s · 还要 9 秒');
              a.elapse(const Duration(seconds: 3));
              expect(original.note.value, 'a.png 1.0 / 10 MB');
              g.got(const GotFile('/c/a.png'));
              a.flushMicrotasks();
              expect((original.note.value, a.periodicTimerCount), (null, 0));
            }));

        test('stop breaks it off; what goes wrong is said; one from before says so', () async {
          var f = fetch();
          await Future<void>.delayed(Duration.zero);
          original.stop();
          expect((await f, api.gets.last.stopped, original.note.value), (null, true, null));
          f = fetch();
          await Future<void>.delayed(Duration.zero);
          api.gets.last.fail('gone');
          expect((await f, original.note.value), (null, '文件已经不在了'));
          f = fetch();
          await Future<void>.delayed(Duration.zero);
          final at = DateTime(2026, 12, 8, 13, 20).millisecondsSinceEpoch;
          api.gets.last.got(GotFile('/c/a.png', stale: true, why: 'offline', at: at));
          expect((await f, original.note.value), ('/c/a.png', '连不上对方，这是 12月8日 13:20 取的'));
        });

        test('is opened there', () async {
          var f = original.openThere();
          await Future<void>.delayed(Duration.zero);
          expect(original.note.value, '正在那台设备上打开…');
          api.theres.last.$2.complete((app: 'com.x', name: 'X'));
          expect((await f, original.note.value), (null, null));
          expect(apps, [('com.x', 'X')]);
          away = '已在 mini 上用 X 打开';
          f = original.openThere();
          await Future<void>.delayed(Duration.zero);
          api.theres.last.$2.complete((app: 'com.x', name: 'X'));
          expect(await f, away);
          f = original.openThere();
          await Future<void>.delayed(Duration.zero);
          api.theres.last.$2.completeError(const FileError('no app'));
          expect(await f, '那台设备上没有能打开它的应用');
          f = original.openThere();
          await Future<void>.delayed(Duration.zero);
          original.stop();
          expect((await f, original.note.value), ('', null));
          api.theres.last.$2.complete((app: 'com.y', name: 'Y'));
          await Future<void>.delayed(Duration.zero);
          expect(apps, hasLength(1));
        });
      });
    });
  });
}

/// A black PNG 8 px wide and [height] high, one bit a pixel: the test's canvas makes none that high.
List<int> tallPng(int height) {
  List<int> part(String type, List<int> data) {
    final body = [...type.codeUnits, ...data];
    var crc = 0xFFFFFFFF;
    for (final b in body) {
      crc ^= b;
      for (var i = 0; i < 8; i++) {
        crc = crc.isOdd ? (crc >> 1) ^ 0xEDB88320 : crc >> 1;
      }
    }
    List<int> four(int n) => [n >> 24 & 255, n >> 16 & 255, n >> 8 & 255, n & 255];
    return [...four(data.length), ...body, ...four(crc ^ 0xFFFFFFFF)];
  }

  return [
    0x89, ...'PNG\r\n\x1a\n'.codeUnits,
    ...part('IHDR', [0, 0, 0, 8, 0, 0, height >> 8, height & 255, 1, 0, 0, 0, 0]),
    ...part('IDAT', zlib.encode(List.filled(2 * height, 0))),
    ...part('IEND', []), //
  ];
}

/// Records what it is asked and answers 28005.
class _Leases implements LeaseApi {
  final calls = <List<Object?>>[];

  @override
  Future<({int local, bool temp})> lease(String device, int port, String proto, {String? term}) async {
    calls.add([device, port, proto, term]);
    return (local: 28005, temp: true);
  }
}
