// What the person settles (live documents step 2 spec §7.4, §7.5, §11): a paragraph that both changed, a change written over,
// one that cannot be sent.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/phone/phone_now.dart';
import 'package:rapp/view/doc_asks.dart';
import 'package:rapp/view/doc_work.dart';
import 'package:rapp/view/live_doc.dart';

import 'fake_desk.dart';

void main() {
  late FakeDesk desk;
  setUp(() => desk = FakeDesk());
  Future<DocWork> asks(WidgetTester t, {List<Object?> conflicts = const [], List<Object?> covered = const [], List<Object?>? redone}) async {
    desk.answers['asks'] = {'conflicts': conflicts, 'covered': covered, 'redone': ?redone};
    final work = workOf(desk, more: DocMore(write: true, conflicts: conflicts.length, covered: covered.length, redone: redone?.length ?? 0));
    await openPage(t, (_) => DocAsksPage(work));
    return work;
  }

  const one = {'id': 'c_1', 'mid': 'm', 'heading': '2. 上线步骤', 'was': 'w', 'mine': '我的', 'now': '现在', 'state': 'open'};

  for (final take in ['mine', 'now', 'both', 'file']) {
    testWidgets('$take: sent, and its row goes', (t) async {
      await asks(t, conflicts: [one, {...one, 'id': 'c_2', 'heading': 'other'}]);
      expect(find.text('2. 上线步骤'), findsOneWidget);
      expect(find.text('我的'), findsNWidgets(2));
      await t.tap(find.byKey(Key('doc-take-$take-c_1')));
      await t.pumpAndSettle();
      expect(desk.act, {'kind': 'pick', 'conflict': 'c_1', 'take': take});
      expect(find.byKey(const Key('doc-conflict-c_1')), findsNothing);
      expect(find.byKey(const Key('doc-conflict-c_2')), findsOneWidget);
    });
  }

  testWidgets('a choice that is not kept can be made again', (t) async {
    await asks(t, conflicts: [one]);
    desk.refuses = 'queue_full';
    await t.tap(find.byKey(const Key('doc-take-mine-c_1')));
    await t.pumpAndSettle();
    expect(find.byKey(const Key('doc-conflict-c_1')), findsOneWidget);
    expect(find.text('没送出去的太多了，先连上网'), findsOneWidget);
  });

  testWidgets('a paragraph that is gone is said to be', (t) async {
    await asks(t, conflicts: [{...one, 'now': ''}]);
    expect(find.text('这一段已经没了'), findsOneWidget);
  });

  testWidgets('one whose paragraph changed once more comes back with it', (t) async {
    await asks(t, conflicts: [one]);
    await t.tap(find.byKey(const Key('doc-take-mine-c_1')));
    await t.pumpAndSettle();
    desk.answers['asks'] = {'conflicts': [{...one, 'id': 'c_3', 'now': '又变了'}], 'covered': <Object?>[]};
    desk.bus.add(const DocMore(write: true, conflicts: 2));
    await t.pumpAndSettle();
    expect(find.text('又变了'), findsOneWidget);
  });

  testWidgets('one that the device asks again, under the same number, is there again', (t) async {
    final work = await asks(t, conflicts: [one]);
    await t.tap(find.byKey(const Key('doc-take-mine-c_1')));
    await t.pumpAndSettle();
    desk.bus.add(const DocMore(write: true, conflicts: 1, waiting: 1));
    desk.answers['asks'] = {'conflicts': [{...one, 'now': '又变了'}], 'covered': <Object?>[]};
    desk.bus.add(const DocMore(write: true, conflicts: 1));
    await t.pumpAndSettle();
    expect(find.text('又变了'), findsOneWidget);
    expect(find.text('都处理好了'), findsNothing);
    expect(work.lines(phoneWordsNow).map((l) => l.id), ['conflicts'], reason: 'the choice was not taken: nothing was saved');
  });

  testWidgets('of a paragraph that is gone there are not two to keep', (t) async {
    await asks(t, conflicts: [{...one, 'now': ''}]);
    expect(find.byKey(const Key('doc-take-both-c_1')), findsNothing);
    await t.tap(find.text('就这样，不加回来'));
    await t.pumpAndSettle();
    expect(desk.act, {'kind': 'pick', 'conflict': 'c_1', 'take': 'now'});
  });

  testWidgets('a change written over: put back, or let be', (t) async {
    const c = {'mid': 'm1', 'at': 1, 'n': 4, 'heading': '3. 回滚', 'old': '旧的', 'new': '新的'};
    await asks(t, covered: [c, {...c, 'mid': 'm2'}]);
    expect(find.text('新的'), findsNWidgets(2));
    expect(find.text('3. 回滚'), findsNWidgets(2));
    await t.tap(find.byKey(const Key('doc-redo-m1')));
    await t.pumpAndSettle();
    expect(desk.act, {'kind': 'redo', 'of': 'm1'});
    await t.tap(find.byKey(const Key('doc-skip-m2')));
    await t.pumpAndSettle();
    expect(desk.act, {'kind': 'skip', 'of': 'm2'});
    expect(find.text('都处理好了'), findsOneWidget);
  });

  testWidgets('why each did not go, in words', (t) async {
    const words = {
      ('waiting', 'busy'): '等文件没人动了就写进去',
      ('waiting', 'full'): 'Mac mini 上的旧版本占满了，先不收新的修改',
      ('waiting', 'login'): '先登录 Mac mini',
      ('stuck', 'place'): '这篇不能在这里改',
      ('stuck', 'readonly'): '这篇设成了只读，不能改',
      ('stuck', 'gone'): '文件不见了',
      ('stuck', 'no session'): '那个终端结束了，改不了了',
      ('stuck', 'overlap'): '这句已经有批注了',
      ('stuck', 'no_place'): '这里的字批注不了，选旁边的一句',
      ('stuck', 'no_note'): '这条批注已经不在了',
      ('stuck', 'no version'): '那一版已经清掉了',
      ('stuck', 'too big'): '这篇不能在这里改',
      ('stuck', 'bad_args'): 'Mac mini 没有收下这处修改',
      ('stuck', 'fence'): '批注文件里有一段代码没收尾，要到电脑上处理',
      ('stuck', 'git'): '批注文件有 Git 冲突，要到电脑上处理',
    };
    for (final MapEntry(key: (state, why), value: said) in words.entries) {
      desk.items = [{'mid': why, 'path': '/w/a.md', 'kind': 'note', 'state': state, 'why': why, 'text': 'x'}];
      final work = workOf(desk);
      await t.pumpWidget(const SizedBox());
      await openPage(t, (_) => DocOutPage(work));
      expect(find.text(said), findsOneWidget, reason: why);
    }
  });

  testWidgets('a version with the marks of Git is not said to be the document', (t) async {
    desk.items = [{'mid': 'm', 'path': '/w/a.md', 'kind': 'restore', 'state': 'stuck', 'why': 'git_version', 'text': ''}];
    final work = workOf(desk);
    await openPage(t, (_) => DocOutPage(work));
    expect(find.text('那一版里有 Git 冲突记号，不能退回'), findsOneWidget);
  });

  testWidgets('what cannot be sent: why, a copy of it, and giving it up takes two taps', (t) async {
    final copied = <String>[];
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
      if (c.method == 'Clipboard.setData') copied.add((c.arguments as Map)['text'] as String);
      return null;
    });
    addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    Map<String, dynamic> item(String mid, String state, String? why) =>
        {'mid': mid, 'id': 'd', 'path': '/w/$mid.md', 'at': 1, 'kind': 'edit', 'state': state, 'why': why, 'text': 'text-$mid'};
    desk.items = [item('a', 'stuck', 'vault'), item('b', 'waiting', 'off'), item('c', 'waiting', 'old'), item('d', 'waiting', 'offline')];
    final work = workOf(desk, more: const DocMore(write: true, waiting: 3, stuck: 1));
    await openPage(t, (_) => DocOutPage(work));
    expect(find.text('这篇是原始资料，只能看'), findsOneWidget);
    expect(find.text('Mac mini 关了修改。你写的都留在手机上'), findsOneWidget);
    expect(find.text('Mac mini 的 rApp 要升级'), findsOneWidget);
    expect(find.text('a.md · 改这一段'), findsOneWidget);
    await t.tap(find.byKey(const Key('doc-out-copy-a')));
    await t.pump();
    expect(copied, ['text-a']);
    final drop = find.byKey(const Key('doc-out-drop-a'));
    await t.tap(drop);
    await t.pump();
    expect(desk.drops, isEmpty);
    await t.tap(drop);
    await t.pumpAndSettle();
    expect(desk.drops, ['a']);
    expect(find.text('text-a'), findsNothing);
  });

  testWidgets('one that was given up is not said to be saved', (t) async {
    desk.items = [{'mid': 'a', 'path': '/w/a.md', 'state': 'waiting', 'why': 'offline', 'text': 'x'}];
    final work = workOf(desk, more: const DocMore(write: true, waiting: 1));
    await openPage(t, (_) => DocOutPage(work));
    final drop = find.byKey(const Key('doc-out-drop-a'));
    await t.tap(drop);
    await t.pump();
    await t.tap(drop);
    await t.pumpAndSettle();
    desk.bus.add(const DocMore(write: true));
    expect(work.lines(phoneWordsNow), isEmpty);
    desk.bus.add(const DocMore(write: true, waiting: 1));
    desk.bus.add(const DocMore(write: true));
    expect(work.lines(phoneWordsNow).single.id, 'saved');
    await t.pump(const Duration(seconds: 5));
  });

  group('step 3', () {
    final sentence = <String, Object>{
      ...one, 'mine': '我的一句。', 'now': '现在的一句。',
      'para': {'was': '开头。原来的一句。结尾。', 'mine': '开头。我的一句。结尾。', 'now': '开头。现在的一句。结尾。'},
    };

    for (final take in ['mine', 'now', 'both', 'file']) {
      testWidgets('one sentence: its paragraph around it, the two side by side ($take)', (t) async {
        await asks(t, conflicts: [sentence]);
        expect(find.text('这一句两边都改了'), findsOneWidget);
        expect(find.text('开头。'), findsOneWidget);
        expect(find.text('结尾。'), findsOneWidget);
        final sides = find.byKey(const Key('doc-sides-c_1'));
        expect(find.descendant(of: sides, matching: find.text('我的一句。')), findsOneWidget);
        expect(find.descendant(of: sides, matching: find.text('现在的一句。')), findsOneWidget);
        expect(t.getTopLeft(find.text('我的一句。')).dy, t.getTopLeft(find.text('现在的一句。')).dy, reason: 'side by side');
        expect(find.text('两句都留'), findsOneWidget);
        expect(find.text('两段都留'), findsNothing);
        await t.tap(find.byKey(Key('doc-take-$take-c_1')));
        await t.pumpAndSettle();
        expect(desk.act, {'kind': 'pick', 'conflict': 'c_1', 'take': take});
        expect(find.byKey(const Key('doc-conflict-c_1')), findsNothing);
      });
    }

    testWidgets('one whose sentence is not in its paragraph is shown as in step 2', (t) async {
      await asks(t, conflicts: [{...sentence, 'para': {'was': 'a', 'mine': 'b', 'now': 'c'}}]);
      expect(find.text('这一句两边都改了'), findsNothing);
      expect(find.text('两段都留'), findsOneWidget);
    });

    // What the computer put back by itself, as it lists it (step 3 spec §7): `redone`, of the change `of`.
    const putBack = {'mid': 'redo-m1', 'of': 'm1', 'at': 1, 'n': 4, 'heading': '3. 回滚', 'old': '旧的', 'new': '新的', 'auto': 1700};

    testWidgets('one that was put back by itself: undone, what was there goes in again, and the put-back is let be', (t) async {
      await asks(t, redone: [putBack, {...putBack, 'mid': 'redo-m2', 'of': 'm2', 'old': '别的'}]);
      expect(find.text('你改的那句被盖掉了，已经补回去了'), findsNWidgets(2));
      expect(find.byKey(const Key('doc-redo-redo-m1')), findsNothing, reason: 'it is back already');
      await t.tap(find.byKey(const Key('doc-undo-redo-m1')));
      await t.pumpAndSettle();
      expect([for (final s in desk.sent) s.$1], [
        {'kind': 'edit', 'edit': {'heading': '3. 回滚', 'old': '新的', 'new': '旧的', 'before': '', 'after': ''}},
        {'kind': 'skip', 'of': 'redo-m1'},
      ]);
      expect(find.byKey(const Key('doc-covered-redo-m1')), findsNothing);
      await t.tap(find.byKey(const Key('doc-undo-redo-m2')));
      await t.pumpAndSettle();
      expect(desk.sent[2].$1, {'kind': 'edit', 'edit': {'heading': '3. 回滚', 'old': '新的', 'new': '别的', 'before': '', 'after': ''}});
      expect(find.text('都处理好了'), findsOneWidget);
    });

    testWidgets('one that was put back can be let be', (t) async {
      await asks(t, redone: [putBack]);
      await t.tap(find.byKey(const Key('doc-keep-redo-m1')));
      await t.pumpAndSettle();
      expect(desk.act, {'kind': 'skip', 'of': 'redo-m1'});
      expect(desk.sent, hasLength(1));
    });

    testWidgets('an undo that is not kept can be made again', (t) async {
      await asks(t, redone: [putBack]);
      desk.refuses = 'queue_full';
      await t.tap(find.byKey(const Key('doc-undo-redo-m1')));
      await t.pumpAndSettle();
      expect(find.byKey(const Key('doc-covered-redo-m1')), findsOneWidget);
      expect(find.text('没送出去的太多了，先连上网'), findsOneWidget);
    });

    testWidgets('a change that was written over and one that was put back are each shown once', (t) async {
      const covered = {'mid': 'm3', 'at': 2, 'n': 5, 'heading': '3. 回滚', 'old': '盖的', 'new': '我的'};
      await asks(t, covered: [covered], redone: [putBack]);
      expect(find.text('你改的那句被盖掉了'), findsOneWidget);
      expect(find.text('你改的那句被盖掉了，已经补回去了'), findsOneWidget);
      expect(find.byKey(const Key('doc-redo-m3')), findsOneWidget);
    });
  });
}
