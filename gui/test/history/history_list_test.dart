import 'dart:convert';
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/history/history_list.dart';
import 'package:rapp/history/input_history.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/scope.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../ui/helpers.dart';
import '../ui/platform_helpers.dart';
import 'input_history_test.dart' show rec;

void main() {
  late Directory tmp;
  late DataDir data;
  final now = DateTime(2026, 11, 15, 15, 0);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('history_list_test');
    data = DataDir(tmp.path);
    Directory(data.localDir).createSync(recursive: true);
    File('${data.localDir}/service.json').writeAsStringSync('{"id":"dev1"}');
  });

  tearDown(() => tmp.deleteSync(recursive: true));

  void day(String dev, String d, List<Object> lines) {
    final f = File('${data.inputsDir(dev)}/$d.jsonl');
    f.parent.createSync(recursive: true);
    f.writeAsStringSync(lines.map((l) => '${jsonEncode(l)}\n').join());
  }

  Future<InputHistory> load(WidgetTester tester) async {
    final h = InputHistory(data: () => data);
    await tester.runAsync(h.refresh);
    addTearDown(h.dispose);
    return h;
  }

  Future<void> show(WidgetTester tester, InputHistory h,
      {String? session,
      String? host,
      void Function(String)? onPut,
      void Function(String)? onAddPhrase,
      bool Function(InputEntry)? inScope,
      Object resetToken = 0,
      double width = 600}) async {
    // Opening the list refreshes, which is real IO: let it run in real time.
    await tester.runAsync(() => tester.pumpWidget(wrap(SizedBox(
          width: width,
          height: 1600,
          child: SingleChildScrollView(
            child: InputHistoryList(
                history: h,
                session: session,
                host: host,
                onPut: onPut,
                onAddPhrase: onAddPhrase,
                inScope: inScope,
                resetToken: resetToken,
                clock: () => now),
          ),
        ))));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
    await tester.pump();
  }

  Future<void> menu(WidgetTester tester, String id) async {
    await tester.tap(find.byKey(Key('more-$id')));
    await tester.pumpAndSettle();
  }

  for (final platform in [TargetPlatform.macOS, TargetPlatform.linux]) {
    testWidgets('search field is 40 tall on $platform, like the log search', (tester) async {
      await onPlatform(platform, () async {
        final h = await load(tester);
        await show(tester, h);
        expect(
            tester.getSize(find.descendant(of: find.byKey(const Key('history-search')), matching: find.byType(InputDecorator))).height,
            40);
      });
    });
  }

  testWidgets('search finds a three-day-old entry and puts it into the editor', (tester) async {
    day('dev1', '2026-11-12', [rec('01A', '2026-11-12T10:30:00+09:00', '跑一下部署脚本\n第二行')]);
    day('dev1', '2026-11-15', [rec('01B', '2026-11-15T09:05:00+09:00', '别的')]);
    final h = await load(tester);
    String? put;
    await show(tester, h, onPut: (t) => put = t);
    await tester.enterText(find.byKey(const Key('history-search')), '部署');
    await tester.pump();
    expect(find.byKey(const Key('history-01A')), findsOneWidget);
    expect(find.byKey(const Key('history-01B')), findsNothing);
    expect(find.text('跑一下部署脚本'), findsOneWidget); // first line only
    expect(find.text('+1 行'), findsOneWidget);
    expect(find.text('mac · 终端 · agent — zsh'), findsOneWidget);
    // The actions wait in the ⋮ menu.
    expect(find.text('放进输入框'), findsNothing);
    await menu(tester, '01A');
    expect(find.text('从记录里去掉'), findsOneWidget);
    expect(find.text('git 历史里还在'), findsOneWidget);
    await tester.tap(find.byKey(const Key('put-01A')));
    await tester.pumpAndSettle();
    expect(put, '跑一下部署脚本\n第二行');
  });

  for (final platform in [TargetPlatform.macOS, TargetPlatform.linux]) {
    testWidgets('one row per entry, 40 tall on $platform; a click on the row puts it into the editor', (tester) async {
      await onPlatform(platform, () async {
        day('dev1', '2026-11-15', [
          rec('01A', '2026-11-15T09:00:00+09:00', 'a very long line ' * 20),
          rec('01B', '2026-11-15T09:01:00+09:00', 'short'),
        ]);
        final h = await load(tester);
        String? put;
        await show(tester, h, onPut: (t) => put = t);
        expect(tester.getSize(find.byKey(const Key('history-01A'))).height, 40);
        expect(tester.getSize(find.byKey(const Key('history-01B'))).height, 40);
        await tester.tap(find.text('short'));
        expect(put, 'short');
      });
    });
  }

  testWidgets('a right-click on the row opens the same menu', (tester) async {
    day('dev1', '2026-11-15', [rec('01A', '2026-11-15T09:00:00+09:00', 'mine')]);
    final h = await load(tester);
    await show(tester, h, onPut: (_) {});
    await tester.tap(find.text('mine'), buttons: kSecondaryButton);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('put-01A')), findsOneWidget);
    expect(find.byKey(const Key('copy-01A')), findsOneWidget);
    expect(find.byKey(const Key('remove-01A')), findsOneWidget);
  }, variant: const TargetPlatformVariant({TargetPlatform.macOS, TargetPlatform.linux}));

  testWidgets('with nowhere to put it, 放进输入框 is grey and a click on the row does nothing', (tester) async {
    day('dev1', '2026-11-15', [rec('01A', '2026-11-15T09:00:00+09:00', 'mine')]);
    final h = await load(tester);
    await show(tester, h);
    await tester.tap(find.text('mine')); // no crash, no menu
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('put-01A')), findsNothing);
    await menu(tester, '01A');
    expect(tester.widget<PopupMenuItem<String>>(find.byKey(const Key('put-01A'))).enabled, isFalse);
  });

  testWidgets('the source shows in 这台主机 and 全部, not in 这个会话', (tester) async {
    day('dev1', '2026-11-15', [rec('01A', '2026-11-15T09:00:00+09:00', 'in session')]);
    final h = await load(tester);
    await show(tester, h, session: 'h1/com.apple.Terminal', host: 'h1');
    expect(find.text('mac · 终端 · agent — zsh'), findsNothing);
    await tester.tap(find.byKey(const Key('scope-host')));
    await tester.pump();
    expect(find.text('mac · 终端 · agent — zsh'), findsOneWidget);
  });

  testWidgets('in a narrow panel the source gives way to the text', (tester) async {
    day('dev1', '2026-11-15', [rec('01A', '2026-11-15T09:00:00+09:00', 'the text')]);
    final h = await load(tester);
    await show(tester, h, width: 320);
    expect(find.text('mac · 终端 · agent — zsh'), findsNothing);
    expect(tester.getSize(find.text('the text')).width, greaterThan(60));
    expect(tester.takeException(), isNull);
  });

  for (final platform in [TargetPlatform.macOS, TargetPlatform.linux]) {
    testWidgets('a pause on the row shows the whole text on $platform', (tester) async {
      await onPlatform(platform, () async {
        day('dev1', '2026-11-15', [rec('01A', '2026-11-15T09:00:00+09:00', '第一行\n第二行')]);
        final h = await load(tester);
        await show(tester, h);
        expect(find.byTooltip('第一行\n第二行'), findsOneWidget);
      });
    });
  }

  testWidgets('desktop menu actions preserve the whole text without activating the row', (tester) async {
    const text = '第一行\n第二行';
    day('dev1', '2026-11-15', [rec('01A', '2026-11-15T09:00:00+09:00', text, kind: 'draft')]);
    final h = await load(tester);
    final puts = <String>[], copies = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copies.add((call.arguments as Map)['text'] as String);
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await show(tester, h, width: 320, onPut: puts.add);
    expect(tester.takeException(), isNull);
    expect(find.text('+1 行'), findsOneWidget);
    expect(find.text('没发出'), findsOneWidget);
    await menu(tester, '01A');
    expect(puts, isEmpty);
    await tester.tap(find.byKey(const Key('copy-01A')));
    await tester.pumpAndSettle();
    expect(copies, [text]);
    expect(puts, isEmpty);
    await tester.tap(find.text('第一行'), buttons: kSecondaryButton);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('put-01A')));
    await tester.pumpAndSettle();
    expect(puts, [text]);
  }, variant: const TargetPlatformVariant({TargetPlatform.macOS, TargetPlatform.linux}));

  testWidgets('time is HH:mm today and M月d日 HH:mm on other days', (tester) async {
    final today = DateTime(2026, 11, 15, 9, 5).toIso8601String();
    final old = DateTime(2026, 11, 12, 23, 40).toIso8601String();
    day('dev1', '2026-11-15', [rec('01B', today, 'a')]);
    day('dev1', '2026-11-12', [rec('01A', old, 'b')]);
    final h = await load(tester);
    await show(tester, h);
    expect(find.text('09:05'), findsOneWidget);
    expect(find.text('11月12日 23:40'), findsOneWidget);
  });

  testWidgets('scopes narrow to this session and this host', (tester) async {
    day('dev1', '2026-11-15', [
      rec('01A', '2026-11-15T09:00:00+09:00', 'in session'),
      rec('01B', '2026-11-15T09:01:00+09:00', 'same host', session: 'h1/other'),
      rec('01C', '2026-11-15T09:02:00+09:00', 'elsewhere', session: 'h2/x'),
    ]);
    final h = await load(tester);
    await show(tester, h, session: 'h1/com.apple.Terminal', host: 'h1');
    expect(find.byKey(const Key('history-01A')), findsOneWidget); // default: the narrowest
    expect(find.byKey(const Key('history-01B')), findsNothing);
    await tester.tap(find.byKey(const Key('scope-host')));
    await tester.pump();
    expect(find.byKey(const Key('history-01B')), findsOneWidget);
    expect(find.byKey(const Key('history-01C')), findsNothing);
    await tester.tap(find.byKey(const Key('scope-all')));
    await tester.pump();
    expect(find.byKey(const Key('history-01C')), findsOneWidget);

    // Without a session the scope cannot be picked and the default is the host.
    await tester.pumpWidget(const SizedBox());
    await show(tester, h, host: 'h1');
    expect(find.byKey(const Key('history-01B')), findsOneWidget);
    expect(find.byKey(const Key('history-01C')), findsNothing);
    await tester.tap(find.byKey(const Key('scope-session')), warnIfMissed: false);
    await tester.pump();
    expect(find.byKey(const Key('history-01C')), findsNothing);
    expect(find.byKey(const Key('history-01B')), findsOneWidget);
  });

  testWidgets('records from another device show but cannot be removed', (tester) async {
    day('dev2', '2026-11-15', [rec('01A', '2026-11-15T09:00:00+09:00', 'theirs', from: 'dev2')]);
    day('dev1', '2026-11-15', [rec('01B', '2026-11-15T09:01:00+09:00', 'mine')]);
    final h = await load(tester);
    await show(tester, h);
    expect(find.byKey(const Key('history-01A')), findsOneWidget);
    await menu(tester, '01B');
    expect(find.byKey(const Key('remove-01B')), findsOneWidget);
    expect(find.text('git 历史里还在'), findsOneWidget);
    await tester.tapAt(Offset.zero); // close it
    await tester.pumpAndSettle();
    await menu(tester, '01A');
    expect(find.byKey(const Key('remove-01A')), findsNothing);
    expect(find.text('git 历史里还在'), findsNothing);
    final copied = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
      if (c.method == 'Clipboard.setData') copied.add((c.arguments as Map)['text'] as String);
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await tester.tap(find.byKey(const Key('copy-01A')));
    await tester.pumpAndSettle();
    expect(copied, ['theirs']);
  });

  testWidgets('removing takes the entry out of the list and the file', (tester) async {
    day('dev1', '2026-11-15', [
      rec('01A', '2026-11-15T09:00:00+09:00', 'keep'),
      rec('01B', '2026-11-15T09:01:00+09:00', 'drop'),
    ]);
    final h = await load(tester);
    await show(tester, h);
    await menu(tester, '01B');
    await tester.tap(find.byKey(const Key('remove-01B')));
    for (var i = 0; i < 20; i++) {
      // The fake clock holds the awaits of the file IO back; each round lets one more through.
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
    expect(find.byKey(const Key('history-01B')), findsNothing);
    expect(find.byKey(const Key('history-01A')), findsOneWidget);
    expect(File('${data.inputsDir('dev1')}/2026-11-15.jsonl').readAsStringSync(), isNot(contains('01B')));
  });

  Map<String, Object?> aiRec(String id, String text, String original) => {
        ...rec(id, '2026-11-15T09:00:00+09:00', text),
        'source': 'voice',
        'ai': {'app': 'dictation', 'original': original, 'result': text},
      };

  testWidgets('an AI row shows the AI badge', (tester) async {
    day('dev1', '2026-11-15', [aiRec('01A', '我们明天开会。', '嗯我门明天开会'), rec('01B', '2026-11-15T09:01:00+09:00', 'plain')]);
    final h = await load(tester);
    await show(tester, h);
    expect(find.descendant(of: find.byKey(const Key('ai-01A')), matching: find.text('AI')), findsOneWidget);
    expect(find.byKey(const Key('ai-01B')), findsNothing);
  });

  testWidgets('the menu puts and copies the original', (tester) async {
    day('dev1', '2026-11-15', [aiRec('01A', '我们明天开会。', '嗯我门明天开会'), rec('01B', '2026-11-15T09:01:00+09:00', 'plain')]);
    final h = await load(tester);
    final puts = <String>[], copies = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copies.add((call.arguments as Map)['text'] as String);
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await show(tester, h, onPut: puts.add);
    await menu(tester, '01A');
    expect(find.text('原话放进输入框'), findsOneWidget);
    await tester.tap(find.byKey(const Key('put-original-01A')));
    await tester.pumpAndSettle();
    expect(puts, ['嗯我门明天开会']);
    await menu(tester, '01A');
    await tester.tap(find.byKey(const Key('copy-original-01A')));
    await tester.pumpAndSettle();
    expect(copies, ['嗯我门明天开会']);
    await menu(tester, '01B');
    expect(find.byKey(const Key('put-original-01B')), findsNothing);
    expect(find.byKey(const Key('copy-original-01B')), findsNothing);
  });

  testWidgets('drafts are marked 没发出', (tester) async {
    day('dev1', '2026-11-15', [
      rec('01A', '2026-11-15T09:00:00+09:00', 'half', kind: 'draft'),
      rec('01B', '2026-11-15T09:01:00+09:00', 'full'),
    ]);
    final h = await load(tester);
    await show(tester, h);
    expect(find.text('没发出'), findsOneWidget);
    expect(find.byKey(const Key('draft-01A')), findsOneWidget);
  });

  testWidgets('shows 200 at a time with 再显示 200 条', (tester) async {
    day('dev1', '2026-11-15', [
      for (var i = 0; i < 250; i++)
        rec('id${i.toString().padLeft(3, '0')}', '2026-11-15T09:00:${(i % 60).toString().padLeft(2, '0')}+09:00', 'x$i'),
    ]);
    final h = await load(tester);
    await show(tester, h);
    expect(find.textContaining(RegExp(r'^x\d+$')), findsNWidgets(200));
    await tester.ensureVisible(find.byKey(const Key('history-more')));
    await tester.tap(find.byKey(const Key('history-more')));
    await tester.pump();
    expect(find.textContaining(RegExp(r'^x\d+$')), findsNWidgets(250));
    expect(find.byKey(const Key('history-more')), findsNothing);
  });

  testWidgets('opening the list reads the record', (tester) async {
    final h = InputHistory(data: () => data);
    addTearDown(h.dispose);
    day('dev1', '2026-11-15', [rec('01A', '2026-11-15T09:00:00+09:00', 'late')]);
    await show(tester, h);
    expect(find.byKey(const Key('history-01A')), findsOneWidget);
  });

  testWidgets('加到常用语 in the ⋮ menu only when given; a 常用语 send is tagged', (tester) async {
    day('dev1', '2026-11-15', [
      rec('01A', '2026-11-15T09:00:00+09:00', '跑一下测试'),
      {...rec('01B', '2026-11-15T09:01:00+09:00', '继续'), 'source': 'phrase'},
    ]);
    final h = await load(tester);
    await show(tester, h);
    expect(find.byKey(const Key('phrase-01B')), findsOneWidget);
    expect(find.byKey(const Key('phrase-01A')), findsNothing);
    await menu(tester, '01A');
    expect(find.byKey(const Key('add-phrase-01A')), findsNothing);
    await tester.tapAt(Offset.zero);
    await tester.pumpAndSettle();

    final added = <String>[];
    await show(tester, h, onAddPhrase: added.add);
    await menu(tester, '01A');
    await tester.tap(find.byKey(const Key('add-phrase-01A')));
    await tester.pumpAndSettle();
    expect(added, ['跑一下测试']);
  });

  // Scope spec §10 item 5: a line typed into Claude in A is in A, and only in 「其他」 in B.
  testWidgets('outside the scope a record goes into 其他; an old one follows its session now', (tester) async {
    const claude = AppRef('h1', 'com.claude', 'Claude');
    const t1 = AppRef('h1', 't1', 'zsh');
    final projects = [
      Project('a', 'A', [Member(claude), Member(t1)]),
      Project('b', 'B', [Member(claude)]),
    ];
    day('dev1', '2026-11-15', [
      {...rec('01A', '2026-11-15T09:00:00+09:00', '在 A 里打的', session: 'h1/com.claude'), 'project': {'id': 'a', 'name': 'A'}},
      rec('01B', '2026-11-15T09:01:00+09:00', '旧的', session: 'h1/t1'),
      {...rec('01C', '2026-11-15T09:02:00+09:00', '在 B 里打的', session: 'h1/com.claude'), 'project': {'id': 'b', 'name': 'B'}},
    ]);
    final h = await load(tester);
    bool Function(InputEntry) scoped(Scope s) =>
        (e) => inScope(s, recordTags(projects, project: e.projectId, sessionKey: e.session), projects);
    final put = <String>[];

    await show(tester, h, inScope: scoped(const Scope.project('a')), onPut: put.add);
    expect(find.byKey(const Key('history-01A')), findsOneWidget);
    expect(find.byKey(const Key('history-01B')), findsOneWidget);
    expect(find.byKey(const Key('history-01C')), findsNothing);
    expect(find.text('其他 1'), findsOneWidget);

    await show(tester, h, inScope: scoped(const Scope.project('b')), onPut: put.add, resetToken: 1);
    expect(find.byKey(const Key('history-01C')), findsOneWidget);
    expect(find.byKey(const Key('history-01A')), findsNothing);
    expect(find.byKey(const Key('history-01B')), findsNothing);
    expect(find.text('其他 2'), findsOneWidget);
    await tester.tap(find.byKey(const Key('other-history')));
    await tester.pump();
    expect(find.byKey(const Key('history-01A')), findsOneWidget);
    expect(find.byKey(const Key('history-01B')), findsOneWidget);
    // Inside 其他 a click still puts the text in; nothing else happens.
    await tester.tap(find.text('在 A 里打的'));
    await tester.pump();
    expect(put, ['在 A 里打的']);
    // Another scope folds it again.
    await show(tester, h, inScope: scoped(const Scope.project('b')), onPut: put.add, resetToken: 2);
    expect(find.byKey(const Key('history-01A')), findsNothing);
    expect(find.text('其他 2'), findsOneWidget);

    // Without a scope (全部): everything, no 其他.
    await show(tester, h, onPut: put.add);
    for (final id in ['01A', '01B', '01C']) {
      expect(find.byKey(Key('history-$id')), findsOneWidget);
    }
    expect(find.byKey(const Key('other-history')), findsNothing);
  });

  testWidgets('with every record outside the scope, no 还没有输入记录 above 其他', (tester) async {
    day('dev1', '2026-11-15', [rec('01A', '2026-11-15T09:00:00+09:00', '外面的')]);
    final h = await load(tester);
    await show(tester, h, inScope: (_) => false);
    expect(find.text('其他 1'), findsOneWidget);
    expect(find.text('还没有输入记录'), findsNothing);
    await tester.enterText(find.byKey(const Key('history-search')), '没有这个');
    await tester.pump();
    expect(find.text('没有匹配的记录'), findsOneWidget, reason: 'both sides empty: it still says so');
    expect(find.byKey(const Key('other-history')), findsNothing);
  });

  testWidgets('再显示 is for the records on show; 其他 has its own inside the fold', (tester) async {
    day('dev1', '2026-11-15', [
      for (var i = 0; i < 250; i++)
        rec('id${i.toString().padLeft(3, '0')}', '2026-11-15T09:00:${(i % 60).toString().padLeft(2, '0')}+09:00', 'x$i'),
    ]);
    final h = await load(tester);
    await show(tester, h, inScope: (_) => false);
    expect(find.text('其他 250'), findsOneWidget);
    expect(find.byKey(const Key('history-more')), findsNothing, reason: 'nothing over the limit is on show');
    await tester.tap(find.byKey(const Key('other-history')));
    await tester.pump();
    expect(find.textContaining(RegExp(r'^x\d+$')), findsNWidgets(200));
    await tester.ensureVisible(find.byKey(const Key('history-more-other')));
    await tester.tap(find.byKey(const Key('history-more-other')));
    await tester.pump();
    expect(find.textContaining(RegExp(r'^x\d+$')), findsNWidgets(250));
    expect(find.byKey(const Key('history-more-other')), findsNothing);
  });

  testWidgets('a record whose project is gone sits in the free zone', (tester) async {
    final projects = [Project('b', 'B', [])];
    day('dev1', '2026-11-15', [
      {...rec('01A', '2026-11-15T09:00:00+09:00', '删掉的项目', session: 'h1/x'), 'project': {'id': 'gone', 'name': 'G'}},
    ]);
    final h = await load(tester);
    await show(tester, h,
        inScope: (e) => inScope(
            const Scope.freeZone(), recordTags(projects, project: e.projectId, sessionKey: e.session), projects));
    expect(find.byKey(const Key('history-01A')), findsOneWidget);
    expect(find.byKey(const Key('other-history')), findsNothing);
  });
}
