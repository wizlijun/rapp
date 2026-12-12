import 'dart:io';

// ignore: depend_on_referenced_packages
import 'package:collection/collection.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/view/viewer_page.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/files_api.dart' show FilesApi;
import 'package:rapp/term/link_api.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/history/history_list.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/resources_tab.dart';
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';
import 'helpers.dart';

/// Makes links and remembers whom it was asked for what; nothing else is asked of it here.
class _Links extends Fake implements FilesApi, LinkApi {
  final calls = <(String, String?, String)>[];
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    calls.add((device, term, path));
    return const Linked('https://s.example/x');
  }
}

void main() {
  late FakeTransport t;
  late FakeSessionPort port;
  late MainState s;
  late Directory tmp;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  Future<void> boot(WidgetTester tester, {FilesApi? files}) async {
    tmp = Directory.systemTemp.createTempSync('resources_tab_test');
    t = FakeTransport();
    port = FakeSessionPort();
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await tester.runAsync(flush);
    s = MainState(
      hub: HubClient(t),
      data: DataDir(tmp.path),
      prefs: UiPrefs(),
      port: port,
      clock: () => DateTime(2026, 11, 12, 9, 5),
      files: files,
    );
    t.onSend = (m) {
      if (m['cmd'] == 'open') {
        t.emit({
          'event': 'opened', 'sid': 1, 'id': m['id'], 'app': m['app'], 'path': 'lan',
          if (m['embed'] == true) ...{'port': 5001, 'token': 'tk'},
          'req': m['req'],
        });
      }
    };
    s.openOrSwitch('111', 'calc', 'Calculator');
    await tester.runAsync(flush);
    tester.view.physicalSize = const Size(1200, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
  }

  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> show(WidgetTester tester) async {
    await tester.pumpWidget(wrap(SizedBox(width: 720, height: 2000, child: ResourcesTab(state: s))));
  }

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(flush);
    await tester.pump();
  }

  bool called(String name, Map<String, Object?> args) =>
      port.calls.any((c) => c.$1 == name && const DeepCollectionEquality().equals(c.$2, args));

  Finder inside(String key, Finder f) => find.descendant(of: find.byKey(Key(key)), matching: f);

  testWidgets('resources tab lists clips with kind, source and time', (tester) async {
    await boot(tester);
    port.emit(const ClipsEvent(1, [ClipRow(2, 'pic', true, ClipKind.image), ClipRow(1, 'hi', true, ClipKind.text)]));
    await show(tester);
    await settle(tester);
    expect(find.byKey(const Key('clip-1')), findsOneWidget);
    expect(find.byKey(const Key('clip-2')), findsOneWidget);
    expect(find.text('Calculator @ mini · 09:05'), findsNWidgets(2));
    expect(find.text('文字'), findsOneWidget);
    expect(find.text('图片'), findsOneWidget);
  });

  testWidgets('the resources tab shows the history after files', (tester) async {
    await boot(tester);
    s.history.add({
      'id': '01A',
      'ts': '2026-11-12T09:00:00+09:00',
      'kind': 'sent',
      'from': {'id': 'dev1', 'name': 'x'},
      'host': {'id': '111', 'name': 'mini'},
      'app': {'id': 'calc', 'name': 'Calculator'},
      'session': '111/calc',
      'text': '算一下',
    });
    await show(tester);
    await settle(tester);
    expect(find.text('输入历史'), findsOneWidget);
    expect(find.byKey(const Key('history-01A')), findsOneWidget);
    double y(String s) => tester.getTopLeft(find.text(s)).dy;
    expect(y('剪贴板'), lessThan(y('文件')));
    expect(y('文件'), lessThan(y('输入历史')));
    expect(find.byType(InputHistoryList), findsOneWidget);
  });

  // Scope spec §6.2, §10 item 6b: what came from a session in A folds into 其他 elsewhere; pinned and restored stay.
  testWidgets('clips and transfers from A fold into 其他 in B; pinned and restored show everywhere', (tester) async {
    await boot(tester);
    final a = s.createProject('A')!;
    final b = s.createProject('B')!;
    s.addMember(a.id, const AppRef('111', 'calc', 'Calculator'));
    s.addMember(b.id, const AppRef('111', 'other', 'Other'));
    s.switchProject(a.id);
    port.emit(const ClipsEvent(1, [ClipRow(2, 'two', true), ClipRow(1, 'one', true)]));
    port.emit(const TransferProgressEvent(1, 3, true, 'a.log', 10, 20, TransferState.running, null, null));
    port.emit(const TransferProgressEvent(1, 4, true, 'b.log', 20, 20, TransferState.done, '/tmp/b.log', null));
    await tester.runAsync(flush);
    expect(s.resources.clips.map((e) => e.project), [a.id, a.id]);
    expect(s.resources.running.single.project, a.id);
    expect(s.resources.ended.single.project, a.id);
    s.resources.pinned(1, 7); // clip 1 ('one') pinned
    s.resources.addRestored(path: '/tmp/r', copy: 9, kind: ClipKind.text, title: '恢复的', at: DateTime(2026, 11, 1));

    s.switchProject(b.id);
    await show(tester);
    await settle(tester);
    expect(find.byKey(const Key('clip-1')), findsOneWidget, reason: 'pinned: everywhere');
    expect(find.byKey(const Key('clip-3')), findsOneWidget, reason: 'restored: everywhere');
    expect(find.byKey(const Key('clip-2')), findsNothing);
    expect(inside('other-clips', find.text('其他 1')), findsOneWidget);
    expect(find.byKey(const Key('run-1')), findsNothing);
    expect(find.byKey(const Key('ended-2')), findsNothing);
    expect(inside('other-files', find.text('其他 2')), findsOneWidget);
    expect(find.text('没有进行中的传输'), findsNothing, reason: 'one is running, outside');
    expect(find.text('这次启动还没有传过文件'), findsNothing, reason: 'one ended, outside');
    await tester.tap(find.byKey(const Key('other-files')));
    await tester.pump();
    expect(find.byKey(const Key('run-1')), findsOneWidget);
    expect(find.byKey(const Key('ended-2')), findsOneWidget);
    await tester.tap(find.byKey(const Key('other-clips')));
    await tester.pump();
    expect(find.byKey(const Key('clip-2')), findsOneWidget);

    s.switchFreeZone();
    await settle(tester);
    expect(find.byKey(const Key('clip-2')), findsNothing, reason: 'a scope switch folds 其他 again');
    expect(find.byKey(const Key('run-1')), findsNothing);
    expect(find.byKey(const Key('clip-1')), findsOneWidget);
    expect(find.byKey(const Key('clip-3')), findsOneWidget);

    s.switchProject(a.id);
    await settle(tester);
    for (final k in ['clip-1', 'clip-2', 'clip-3', 'run-1', 'ended-2']) {
      expect(find.byKey(Key(k)), findsOneWidget, reason: k);
    }
    expect(find.byKey(const Key('other-clips')), findsNothing);
    expect(find.byKey(const Key('other-files')), findsNothing);

    s.leaveProject();
    await settle(tester);
    for (final k in ['clip-1', 'clip-2', 'clip-3', 'run-1', 'ended-2']) {
      expect(find.byKey(Key(k)), findsOneWidget, reason: k);
    }
    expect(find.byKey(const Key('other-clips')), findsNothing);
    expect(find.byKey(const Key('other-files')), findsNothing);
  });

  testWidgets('a clip with no project follows its session now', (tester) async {
    await boot(tester);
    port.emit(const ClipsEvent(1, [ClipRow(1, 'one', true)])); // in 全部: no project
    await tester.runAsync(flush);
    expect(s.resources.clips.single.project, isNull);
    final a = s.createProject('A')!;
    final b = s.createProject('B')!;
    s.addMember(b.id, const AppRef('111', 'other', 'Other'));
    s.switchProject(b.id);
    await show(tester);
    await settle(tester);
    expect(find.byKey(const Key('clip-1')), findsNothing);
    expect(inside('other-clips', find.text('其他 1')), findsOneWidget);
    expect(find.text('还没有剪贴板条目'), findsNothing, reason: 'there is one, in 其他');
    s.addMember(a.id, const AppRef('111', 'calc', 'Calculator'));
    s.switchProject(a.id);
    await settle(tester);
    expect(find.byKey(const Key('clip-1')), findsOneWidget);
  });

  testWidgets('input history folds by scope; a pick from 其他 stays in the scope', (tester) async {
    await boot(tester);
    final a = s.createProject('A')!;
    final b = s.createProject('B')!;
    s.addMember(a.id, const AppRef('111', 'calc', 'Calculator'));
    s.addMember(b.id, const AppRef('111', 'calc', 'Calculator'));
    Map<String, Object?> line(String id, String text, String project) => {
          'id': id,
          'ts': '2026-11-12T09:00:00+09:00',
          'kind': 'sent',
          'from': {'id': 'dev1', 'name': 'x'},
          'host': {'id': '111', 'name': 'mini'},
          'app': {'id': 'calc', 'name': 'Calculator'},
          'session': '111/calc',
          'project': {'id': project, 'name': project},
          'text': text,
        };
    s.history.add(line('01A', '在 A 里', a.id));
    s.history.add(line('01B', '在 B 里', b.id));
    s.switchProject(b.id);
    await show(tester);
    await settle(tester);
    expect(find.byKey(const Key('history-01B')), findsOneWidget);
    expect(find.byKey(const Key('history-01A')), findsNothing);
    expect(inside('other-history', find.text('其他 1')), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('other-history')));
    await tester.tap(find.byKey(const Key('other-history')));
    await tester.pump();
    await tester.ensureVisible(find.text('在 A 里'));
    await tester.tap(find.text('在 A 里'));
    await settle(tester);
    expect(s.scope, Scope.project(b.id));
    expect(s.currentRemote!.composer.draft, '在 A 里');
  });

  testWidgets('kind tags use the design language borders', (tester) async {
    await boot(tester);
    await tester.pumpWidget(wrap(const Column(mainAxisSize: MainAxisSize.min, children: [
      KindTag(ClipKind.text, key: Key('k-text')),
      KindTag(ClipKind.image, key: Key('k-image')),
      KindTag(ClipKind.files, key: Key('k-files')),
    ])));
    int borders(String key) => find
        .descendant(of: find.byKey(Key(key)), matching: find.byType(DecoratedBox))
        .evaluate()
        .where((e) => ((e.widget as DecoratedBox).decoration as BoxDecoration).border != null)
        .length;
    bool dashed(String key) => find
        .descendant(of: find.byKey(Key(key)), matching: find.byType(CustomPaint))
        .evaluate()
        .any((e) => (e.widget as CustomPaint).painter is DashedOutline);
    expect(borders('k-text'), 1);
    expect(dashed('k-text'), isFalse);
    expect(dashed('k-image'), isTrue);
    expect(borders('k-image'), 0);
    expect(borders('k-files'), 2);
  });

  testWidgets('copy button greys with the reason', (tester) async {
    await boot(tester);
    port.emit(const ClipsEvent(1, [ClipRow(2, 'dir', false), ClipRow(1, 'hi', true)]));
    await show(tester);
    await settle(tester);
    // Entry seqs: 1 = clip 1 ('hi'), 2 = clip 2 ('dir').
    expect(inside('copy-2', find.text('不支持')), findsOneWidget);
    expect(inside('copy-1', find.text('复制到本机')), findsOneWidget);
    await tester.tap(find.byKey(const Key('copy-1')));
    await settle(tester);
    expect(called('clip_pick', {'sid': 1, 'clip': 1, 'insert': false}), isTrue);

    port.emit(const DisconnectedEvent(1, 'link lost'));
    await settle(tester);
    expect(inside('copy-1', find.text('远端已断开，复制不到')), findsOneWidget);
    final before = port.calls.length;
    await tester.tap(find.byKey(const Key('copy-1')), warnIfMissed: false);
    await settle(tester);
    expect(port.calls.length, before);
  });

  testWidgets('pin toggles the label', (tester) async {
    await boot(tester);
    port.emit(const ClipsEvent(1, [ClipRow(1, 'hi', true)]));
    await show(tester);
    await settle(tester);
    expect(inside('pin-1', find.text('固定')), findsOneWidget);
    await tester.tap(find.byKey(const Key('pin-1')));
    await settle(tester);
    expect(port.calls.any((c) => c.$1 == 'fetch_clip'), isTrue);
    expect(inside('pin-1', find.text('取消固定')), findsOneWidget);
  });

  testWidgets('running transfers show direction, percent and cancel', (tester) async {
    await boot(tester);
    port.emit(const TransferProgressEvent(1, 3, true, 'a.log', 10, 20, TransferState.running, null, null));
    await show(tester);
    await settle(tester);
    expect(find.text('↓ 从远端'), findsOneWidget);
    expect(find.text('50%'), findsOneWidget);
    expect(find.text('a.log'), findsOneWidget);
    await tester.tap(find.byKey(const Key('cancel-1')));
    await settle(tester);
    expect(called('cancel_transfer', {'sid': 1, 'id': 3}), isTrue);
  });

  testWidgets('ended rows reveal downloads and show upload paths as text', (tester) async {
    await boot(tester);
    port.emit(const TransferProgressEvent(1, 3, true, 'a.log', 20, 20, TransferState.done, '/tmp/rapp-x/a.log', null));
    port.emit(const TransferProgressEvent(1, 4, false, 'b.txt', 5, 5, TransferState.done, null, null, kind: ClipKind.files));
    port.emit(const TransferProgressEvent(1, 5, true, 'c.bin', 1, 5, TransferState.failed, null, 'x'));
    await show(tester);
    await settle(tester);
    await tester.tap(find.byKey(const Key('reveal-1')));
    await settle(tester);
    expect(called('reveal', {'path': '/tmp/rapp-x/a.log'}), isTrue);
    expect(find.text('A：~/rapp/files/transfers/b.txt'), findsOneWidget);
    expect(find.byKey(const Key('ended-2')), findsOneWidget);
    expect(find.byKey(const Key('reveal-2')), findsNothing);
    expect(find.byKey(const Key('reveal-3')), findsNothing);
    expect(find.text('没传完'), findsOneWidget);
  });

  testWidgets('upload rows name the file, and only a file upload says where it went on A', (tester) async {
    await boot(tester);
    // As the runner sends them (Transfers.swift): the file name, or empty with the kind.
    TransferProgressEvent up(int id, String name, String kind) => parseSessionEvent('transfer', {
          'sid': 1, 'id': id, 'dir': 'up', 'name': name, 'kind': kind, 'done': 5, 'total': 5, 'state': 'done',
        }) as TransferProgressEvent;
    port.emit(up(4, 'report.pdf', 'files'));
    port.emit(up(5, '', 'image'));
    port.emit(up(6, '', 'text'));
    await show(tester);
    await settle(tester);
    expect(find.text('report.pdf'), findsOneWidget);
    expect(find.text('A：~/rapp/files/transfers/report.pdf'), findsOneWidget);
    expect(find.textContaining('A：'), findsOneWidget);
    expect(find.text('图片'), findsOneWidget);
    expect(find.text('文字'), findsOneWidget);
  });

  testWidgets('the same sid and id after a hub restart make two rows, not a key clash', (tester) async {
    await boot(tester);
    port.emit(const TransferProgressEvent(1, 3, true, 'a.log', 20, 20, TransferState.done, '/tmp/rapp-x/a.log', null));
    s.endCurrent();
    port.emit(const ClosedEvent(1, 'rapp-client: quit'));
    s.openOrSwitch('111', 'calc', 'Calculator'); // the restarted hub hands out sid 1 again
    await tester.runAsync(flush);
    port.emit(const TransferProgressEvent(1, 3, true, 'b.log', 20, 20, TransferState.done, '/tmp/rapp-x/b.log', null));
    await show(tester);
    await settle(tester);
    expect(find.byKey(const Key('ended-1')), findsOneWidget);
    expect(find.byKey(const Key('ended-2')), findsOneWidget);
    await tester.tap(find.byKey(const Key('reveal-2')));
    await settle(tester);
    expect(called('reveal', {'path': '/tmp/rapp-x/b.log'}), isTrue);
  });

  testWidgets('empty sections say so', (tester) async {
    await boot(tester);
    await show(tester);
    expect(find.text('还没有剪贴板条目'), findsOneWidget);
    expect(find.text('没有进行中的传输'), findsOneWidget);
    expect(find.text('这次启动还没有传过文件'), findsOneWidget);
  });

  testWidgets('all controls are at least 48 tall', (tester) async {
    await boot(tester);
    port.emit(const ClipsEvent(1, [ClipRow(1, 'hi', true)]));
    port.emit(const TransferProgressEvent(1, 3, true, 'a.log', 10, 20, TransferState.running, null, null));
    port.emit(const TransferProgressEvent(1, 4, true, 'd.log', 20, 20, TransferState.done, '/tmp/d.log', null));
    await show(tester);
    await settle(tester);
    final buttons = find.byType(RappButton);
    expect(buttons.evaluate().length, greaterThanOrEqualTo(4));
    for (final e in buttons.evaluate()) {
      expect(tester.getSize(find.byWidget(e.widget)).height, greaterThanOrEqualTo(48));
    }
    for (final e in find.byType(InkWell).evaluate()) {
      expect(tester.getSize(find.byWidget(e.widget)).height, greaterThanOrEqualTo(48));
    }
  });

  /// android caps and an AndroidChannel on 'test/android' that records calls; [reply] answers them.
  List<List<Object?>> androidRows(WidgetTester tester, {Object? Function(MethodCall c)? reply}) {
    final savedCaps = caps, savedChannel = mobileChannel;
    const ch = MethodChannel('test/android');
    final got = <List<Object?>>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(ch, (c) async {
      got.add([c.method, c.arguments]);
      return reply?.call(c);
    });
    caps = PlatformCaps.forOs('android');
    mobileChannel = AndroidChannel(ch);
    addTearDown(() {
      caps = savedCaps;
      mobileChannel = savedChannel;
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(ch, null);
    });
    return got;
  }

  testWidgets('a received file has 打开 and 分享 where caps has file actions', (tester) async {
    final got = androidRows(tester);
    await boot(tester);
    final f = File('${tmp.path}/a.log')..writeAsStringSync('x');
    port.emit(TransferProgressEvent(1, 3, true, 'a.log', 20, 20, TransferState.done, f.path, null));
    await show(tester);
    await settle(tester);
    expect(find.byKey(const Key('reveal-1')), findsOneWidget);
    await tester.tap(find.byKey(const Key('open-1')));
    await settle(tester);
    await tester.tap(find.byKey(const Key('share-1')));
    await settle(tester);
    expect(got, [
      ['openFile', {'path': f.path}],
      ['share', {'path': f.path}],
    ]);
  });

  testWidgets('打开: what nothing shows is offered to be saved, text of an unknown name is read here', (tester) async {
    final got = androidRows(tester);
    await boot(tester);
    final bin = File('${tmp.path}/a.xyz')..writeAsBytesSync([1, 0, 2]);
    final text = File('${tmp.path}/notes')..writeAsStringSync('中文');
    port.emit(TransferProgressEvent(1, 3, true, 'a.xyz', 3, 3, TransferState.done, bin.path, null));
    port.emit(TransferProgressEvent(1, 4, true, 'notes', 6, 6, TransferState.done, text.path, null));
    await show(tester);
    await settle(tester);
    for (final (key, words) in [('open-1', '这个格式打不开'), ('open-2', '中文')]) {
      await tester.tap(find.byKey(Key(key)));
      for (var i = 0; i < 10; i++) {
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
        await tester.pump(const Duration(milliseconds: 50));
      }
      expect(find.byType(ViewerPage), findsOneWidget, reason: key);
      expect(find.textContaining(words, findRichText: true), findsWidgets, reason: key);
      Navigator.of(tester.element(find.byType(ViewerPage))).pop();
      await tester.pumpAndSettle();
    }
    expect(got, isEmpty, reason: 'nothing goes to the platform');
  });

  testWidgets('打开 that fails in another way says so', (tester) async {
    androidRows(tester, reply: (c) => c.method == 'openFile' ? throw PlatformException(code: 'boom') : null);
    await boot(tester);
    final f = File('${tmp.path}/a.log')..writeAsStringSync('x');
    port.emit(TransferProgressEvent(1, 3, true, 'a.log', 20, 20, TransferState.done, f.path, null));
    await show(tester);
    await settle(tester);
    await tester.tap(find.byKey(const Key('open-1')));
    await settle(tester);
    expect(s.hint, '没有打开');
  });

  testWidgets('打开 says when no app opens it; both say when the file is gone', (tester) async {
    final got = androidRows(tester, reply: (c) => c.method == 'openFile' ? throw PlatformException(code: 'no_app') : null);
    await boot(tester);
    final f = File('${tmp.path}/a.log')..writeAsStringSync('x');
    port.emit(TransferProgressEvent(1, 3, true, 'a.log', 20, 20, TransferState.done, f.path, null));
    await show(tester);
    await settle(tester);
    await tester.tap(find.byKey(const Key('open-1')));
    await settle(tester);
    expect(s.hint, '没有能打开它的应用');
    f.deleteSync();
    await tester.tap(find.byKey(const Key('share-1')));
    await settle(tester);
    expect(s.hint, '文件不在了：a.log');
    expect(got.map((c) => c[0]), ['openFile'], reason: 'share never ran for a missing file');
  });

  group('分享外链 of an arrived file', () {
    late _Links links;
    Future<void> arrived(WidgetTester tester, List<String> names) async {
      links = _Links();
      await boot(tester, files: links);
      Directory('${tmp.path}/local').createSync();
      File('${tmp.path}/local/service.json').writeAsStringSync('{"id":"dev1"}');
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async => null);
      addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
      s.shareLinkDoc.set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.d30);
      for (final (i, name) in names.indexed) {
        final f = File('${tmp.path}/$name')..writeAsStringSync('x');
        port.emit(TransferProgressEvent(1, 3 + i, true, name, 1, 1, TransferState.done, f.path, null));
      }
      await show(tester);
      await settle(tester);
    }

    testWidgets('a computer makes it, for the file where it landed; 显示位置 is the first item', (tester) async {
      final saved = caps;
      caps = PlatformCaps.forOs('macos');
      addTearDown(() => caps = saved);
      await arrived(tester, ['a.md', 'b.log']);
      expect(find.byKey(const Key('reveal-1')), findsNothing);
      expect(find.byKey(const Key('reveal-2')), findsOneWidget, reason: 'no link is made of a log');
      expect(find.byKey(const Key('share-2')), findsNothing);
      await tester.tap(find.byKey(const Key('share-1')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('share-file')));
      await settle(tester);
      expect(called('reveal', {'path': '${tmp.path}/a.md'}), isTrue);
      await tester.tap(find.byKey(const Key('share-1')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('share-link')));
      await tester.pumpAndSettle();
      expect(links.calls, [('dev1', null, '${tmp.path}/a.md')]);
      expect(find.text('链接已复制，30 天后失效'), findsOneWidget);
    });

    testWidgets('a phone or tablet only shares it', (tester) async {
      final got = androidRows(tester);
      await arrived(tester, ['a.md']);
      await tester.tap(find.byKey(const Key('share-1')));
      await settle(tester);
      expect(find.byKey(const Key('share-link')), findsNothing);
      expect(got.map((c) => c[0]), ['share']);
      expect(links.calls, isEmpty);
    });
  });

  testWidgets('desktop rows have 显示位置 only', (tester) async {
    final saved = caps;
    caps = PlatformCaps.forOs('macos');
    addTearDown(() => caps = saved);
    await boot(tester);
    port.emit(const TransferProgressEvent(1, 3, true, 'a.log', 20, 20, TransferState.done, '/tmp/rapp-x/a.log', null));
    await show(tester);
    await settle(tester);
    expect(find.byKey(const Key('reveal-1')), findsOneWidget);
    expect(find.byKey(const Key('open-1')), findsNothing);
    expect(find.byKey(const Key('share-1')), findsNothing);
  });
}
