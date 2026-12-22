// The list of notes (live documents step 2 spec §12.3, §9.5, §9.6): in which part each is, what can be done about it, and
// telling the session.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/phone/phone_now.dart';
import 'package:rapp/view/beside.dart';
import 'package:rapp/view/doc_notes.dart';
import 'package:rapp/view/doc_work.dart';
import 'package:rapp/view/live_doc.dart';

import 'fake_desk.dart';

class _Hands implements NoteHands {
  String? why;
  final told = <int>[];
  @override
  String? whyNotHand(int n) => why;
  @override
  Future<void> handNotes(int n) async => told.add(n);
  @override
  String? handWords(int n) => 'words for $n';
}

Map<String, dynamic> note(String key, {String kind = 'question', String state = 'ok', String? status, Map<String, Object?>? answer, List<Object?> asks = const [], bool done = false, bool folded = false, String? text}) => {
      'key': key, 'kind': kind, 'quote': 'q-$key', 'heading': '', 'line': 3, 'state': state, 'text': text ?? 't-$key', //
      'status': status ?? (kind == 'question' ? 'open' : null), 'at': 1, 'answer': ?answer, 'asks': asks, 'done': done, 'folded': folded,
    };

void main() {
  late FakeDesk desk;
  setUp(() => desk = FakeDesk());

  Future<List<Object?>> open(WidgetTester t, List<Map<String, dynamic>> notes, {DocMore more = const DocMore(write: true, noteRev: 'n1'), NoteHands? hand}) async {
    desk.answers['notes'] = {'items': notes};
    final work = workOf(desk, more: more);
    return openPage(t, (_) => DocNotesPage(work, hand: hand, onLine: (_) {}));
  }

  double top(WidgetTester t, String key) => t.getTopLeft(find.byKey(Key(key))).dy;
  final say = find.byKey(const Key('doc-write-text')), save = find.byKey(const Key('doc-write-save'));

  testWidgets('three parts: whose words are gone, what is open, what is settled', (t) async {
    await open(t, [
      note('done', status: 'answered', answer: {'text': 'yes', 'by': 'claude', 'at': 2}),
      note('open'),
      note('hung', state: 'dangling'),
      note('shut', status: 'closed'),
      note('said', kind: 'note'),
      note('seen', kind: 'note', done: true),
      note('again', status: 'answered', answer: {'text': 'x'}, asks: [{'key': 'a1', 'text': 'and?', 'status': 'open'}]),
    ]);
    final parts = [top(t, 'doc-notes-dangling'), top(t, 'doc-notes-open'), top(t, 'doc-notes-done')];
    expect(parts, [...parts]..sort());
    expect(find.text('原文已经变了'), findsOneWidget);
    int partOf(String key) => parts.lastIndexWhere((p) => p < top(t, 'doc-note-$key'));
    expect({for (final k in ['hung', 'open', 'said', 'again', 'done']) k: partOf(k)}, {'hung': 0, 'open': 1, 'said': 1, 'again': 1, 'done': 2});
    expect(find.text('claude 回答了'), findsOneWidget);
  });

  testWidgets('a highlight is not something to do', (t) async {
    final hand = _Hands();
    await open(t, [note('a'), {...note('m', kind: 'mark', text: ''), 'status': null}, {...note('g', kind: 'mark', text: '', state: 'dangling')}], hand: hand);
    expect(find.byKey(const Key('doc-note-text-m')), findsNothing);
    expect(find.byKey(const Key('doc-note-close-m')), findsNothing);
    expect(find.byKey(const Key('doc-note-hang-g')), findsOneWidget);
    await t.tap(find.byKey(const Key('doc-hand')));
    await t.pumpAndSettle();
    expect(hand.told, [1]);
  });

  testWidgets('one that cannot be written says why', (t) async {
    await open(t, [{...note('k', state: 'waiting'), 'why': 'link'}, {...note('f', state: 'waiting'), 'why': 'fence'}]);
    expect(find.text('这篇不能在这里改'), findsOneWidget);
    expect(find.text('批注文件里有一段代码没收尾，要到电脑上处理'), findsOneWidget);
    expect(find.text('等文件没人动了就写进去'), findsNothing);
  });

  testWidgets('asking again, changing and closing each send what is meant', (t) async {
    await open(t, [note('k')]);
    await t.tap(find.byKey(const Key('doc-note-ask-k')));
    await t.pumpAndSettle();
    await t.enterText(say, 'and then?');
    await t.pump();
    await t.tap(save);
    await t.pumpAndSettle();
    expect(desk.act, {'kind': 'note', 'act': {'do': 'ask', 'key': 'k', 'text': 'and then?'}});
    expect(desk.sent.last.$2, 'r9', reason: 'on the version that is shown');
    await t.tap(find.byKey(const Key('doc-note-text-k')));
    await t.pumpAndSettle();
    expect(t.widget<TextField>(say).controller!.text, 't-k');
    await t.enterText(say, 'other');
    await t.pump();
    await t.tap(save);
    await t.pumpAndSettle();
    expect(desk.act, {'kind': 'note', 'act': {'do': 'text', 'key': 'k', 'text': 'other'}});
    await t.tap(find.byKey(const Key('doc-note-close-k')));
    await t.pumpAndSettle();
    expect(desk.act, {'kind': 'note', 'act': {'do': 'close', 'key': 'k'}});
  });

  testWidgets('a closed one can be opened again, and nothing else', (t) async {
    await open(t, [note('k', status: 'closed')]);
    expect(find.byKey(const Key('doc-note-text-k')), findsNothing);
    await t.tap(find.byKey(const Key('doc-note-open-k')));
    await t.pumpAndSettle();
    expect(desk.act, {'kind': 'note', 'act': {'do': 'open', 'key': 'k'}});
  });

  testWidgets('one that is not written yet says so, and is left alone', (t) async {
    await open(t, [note('k', state: 'waiting')]);
    expect(find.text('等文件没人动了就写进去'), findsOneWidget);
    expect(find.byKey(const Key('doc-note-close-k')), findsNothing);
  });

  testWidgets('a tap goes to its place', (t) async {
    final gave = await open(t, [note('k'), note('h', state: 'dangling')]);
    await t.tap(find.text('t-h'));
    await t.pumpAndSettle();
    expect(gave, isEmpty, reason: 'it is nowhere');
    await t.tap(find.byKey(const Key('doc-note-go-k')));
    await t.pumpAndSettle();
    expect(gave, [(key: 'k', hang: false)]);
  });

  testWidgets('one whose words are gone has them chosen again', (t) async {
    final gave = await open(t, [note('h', state: 'dangling')]);
    await t.tap(find.byKey(const Key('doc-note-hang-h')));
    await t.pumpAndSettle();
    expect(gave, [(key: 'h', hang: true)]);
  });

  testWidgets('where nothing can be written they are only read', (t) async {
    await open(t, [note('k')], more: const DocMore(why: 'off', noteRev: 'n'));
    expect(find.text('t-k'), findsOneWidget);
    expect(find.byKey(const Key('doc-note-close-k')), findsNothing);
    expect(find.byKey(const Key('doc-note-ask-k')), findsNothing);
  });

  testWidgets('none yet', (t) async {
    await open(t, []);
    expect(find.text('还没有批注。选中一句话就能加'), findsOneWidget);
  });

  testWidgets('none to be had', (t) async {
    final work = workOf(desk);
    await openPage(t, (_) => DocNotesPage(work, hand: null, onLine: (_) {}));
    expect(find.text('没能从 Mac mini 取到'), findsOneWidget);
  });

  testWidgets('the list follows what its device says', (t) async {
    await open(t, [note('k')]);
    desk.answers['notes'] = {'items': [note('k', status: 'answered', answer: {'text': 'because'})]};
    desk.bus.add(const DocMore(write: true, noteRev: 'n2'));
    await t.pumpAndSettle();
    expect(find.text('because'), findsOneWidget);
    expect(find.text('已回答'), findsOneWidget);
  });

  testWidgets('handing it to the agent: how many are open', (t) async {
    final hand = _Hands();
    await open(t, [note('a'), note('b', kind: 'note'), note('c', status: 'answered', answer: {'text': 'x'})], hand: hand);
    await t.tap(find.byKey(const Key('doc-hand')));
    await t.pumpAndSettle();
    expect(hand.told, [2]);
    expect(find.text('已经告诉 Agent 了'), findsOneWidget);
  });

  testWidgets('one that cannot be told: why, and the sentence to pass on', (t) async {
    final copied = <String>[];
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
      if (c.method == 'Clipboard.setData') copied.add((c.arguments as Map)['text'] as String);
      return null;
    });
    addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    final hand = _Hands()..why = '那个会话已经结束';
    await open(t, [note('a')], hand: hand);
    await t.tap(find.byKey(const Key('doc-hand')));
    await t.pumpAndSettle();
    expect(hand.told, isEmpty);
    expect(find.text('那个会话已经结束'), findsOneWidget);
    await t.tap(find.text('复制这句话'));
    await t.pumpAndSettle();
    expect(copied, ['words for 1']);
  });

  test('what the page draws of a note has what was asked later in it', () {
    final n = DocNote.fromJson(note('k', status: 'answered', answer: {'text': 'yes'}, asks: [{'key': 'a', 'text': 'sure?', 'status': 'answered', 'answer': {'text': 'yes!'}}]))!;
    expect(n.item(phoneWordsNow), {
      'key': 'k', 'quote': 'q-k', 'text': 't-k', 'state': 'ok', 'answer': 'yes\n\n› sure?\n\nyes!', 'line': 3, 'says': '已回答', //
    });
    Map<String, Object?> page(Map<String, dynamic> m) => DocNote.fromJson(m)!.item(phoneWordsNow);
    expect(page(note('k', asks: [{'key': 'a', 'text': 'sure?', 'status': 'open'}]))['says'], '等回答');
    final more = page(note('k', status: 'answered', answer: {'text': 'yes'}, asks: [{'key': 'a', 'text': 'sure?', 'status': 'open'}]));
    expect((more['says'], more['answer']), ('已回答', 'yes\n\n› sure?\n\n等回答'), reason: 'only what was asked later waits');
    expect(page(note('k', status: 'closed'))['says'], '已关掉');
    expect(page(note('k', state: 'waiting'))['says'], '等文件没人动了就写进去');
    expect(page(note('k', kind: 'mark', text: ''))['mark'], true);
    expect(DocNote.fromJson({'kind': 'note'}), isNull);
  });
}
