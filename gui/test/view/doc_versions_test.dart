// The versions of a document (live documents step 2 spec §8): who made each, one of them as it was, what changed since, and the
// way back.
import 'dart:convert';

import 'package:clock/clock.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/phone/phone_now.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/view/doc_versions.dart';
import 'package:rapp/view/live_doc.dart';

import 'fake_desk.dart';

class _Channel extends Fake implements MobileChannel {
  final updates = <(String, Map<String, Object?>)>[];
  @override
  Future<void> readerUpdate(String id, String doc, String words) async => updates.add((id, jsonDecode(doc) as Map<String, Object?>));
}

void main() {
  late FakeDesk desk;
  late _Channel ch;
  late List<(String, String)> shown;
  setUp(() {
    desk = FakeDesk();
    ch = _Channel();
    shown = [];
  });

  int ms(int h, int m, {int day = 21}) => DateTime(2026, 12, day, h, m).millisecondsSinceEpoch;
  Map<String, dynamic> row(int n, String how, String? by, {int? at}) => {'n': n, 'rev': 'r$n', 'at': at ?? ms(10, n), 'how': how, 'by': by, 'bytes': 9};

  Future<List<Object?>> open(WidgetTester t, List<Map<String, dynamic>> rows, {bool write = true}) {
    desk.answers['log'] = {'rows': rows};
    final work = workOf(desk, more: DocMore(write: write));
    return openPage(
        t,
        (_) => DocVersionsPage(work,
            channel: ch,
            docOf: (text) => jsonEncode({'text': text}),
            read: (path) => 'text at $path',
            now: () => 'text now',
            view: (_, id, text, created) {
              shown.add((id, text));
              WidgetsBinding.instance.addPostFrameCallback((_) => created());
              return const SizedBox.expand(key: Key('web'));
            }));
  }

  test('who made it', () {
    String who(String how, String? by) =>
        DocVersion.fromJson({'n': 1, 'rev': 'r', 'at': 0, 'how': how, 'by': by})!.who(phoneWordsNow, 'My phone');
    expect(who('app', 'My phone'), '你');
    expect(who('app', 'iPad'), 'iPad');
    expect(who('cli', 'claude'), 'claude');
    expect(who('disk', null), '在电脑上改的');
    expect(who('restore', 'My phone'), '你 · 退回旧版本');
  });

  testWidgets('the newest first, with when and who', (t) async {
    await withClock(Clock.fixed(DateTime(2026, 12, 21, 12)), () => open(t, [
          row(3, 'app', 'My phone'), row(2, 'cli', 'claude'), row(1, 'disk', null, at: ms(18, 40, day: 18)), //
        ]));
    expect(find.text('10:03'), findsOneWidget);
    expect(find.text('12-18 18:40'), findsOneWidget);
    expect(find.text('claude'), findsOneWidget);
    expect(find.text('现在这一版'), findsOneWidget);
    // Beside its time, so that the line of who and what has the whole width.
    expect(t.getTopLeft(find.text('现在这一版')).dy, t.getTopLeft(find.text('10:03')).dy);
    await t.tap(find.byKey(const Key('doc-version-3')), warnIfMissed: false);
    await t.pumpAndSettle();
    expect(shown, isEmpty, reason: 'it is the one that is shown already');
  });

  testWidgets('one as it was, and then what changed since', (t) => withClock(Clock.fixed(DateTime(2026, 12, 21, 12)), () async {
    desk.answers['version'] = {'path': '/v/2'};
    await open(t, [row(3, 'app', null), row(2, 'cli', 'claude')]);
    await t.tap(find.byKey(const Key('doc-version-2')));
    await t.pumpAndSettle();
    expect(desk.reads, contains('version r2'));
    expect(shown.single.$2, 'text at /v/2');
    expect(ch.updates, isEmpty);
    await t.tap(find.byKey(const Key('doc-version-compare')));
    await t.pumpAndSettle();
    expect(ch.updates.single.$1, shown.single.$1);
    expect(ch.updates.single.$2, {'text': 'text now'});
    expect(shown, hasLength(1), reason: 'the view is not made again');
    expect(find.text('10:02 以来的改动'), findsOneWidget);
    expect(find.text('退回到 10:02 那一版'), findsOneWidget);
  }));

  testWidgets('going back takes two taps, and leaves the list', (t) async {
    desk.answers['version'] = {'path': '/v/2'};
    final gave = await open(t, [row(3, 'app', null), row(2, 'cli', 'claude')]);
    await t.tap(find.byKey(const Key('doc-version-2')));
    await t.pumpAndSettle();
    final back = find.byKey(const Key('doc-version-restore'));
    await t.tap(back);
    await t.pump();
    expect(desk.sent, isEmpty);
    await t.tap(back);
    await t.pumpAndSettle();
    expect(desk.act, {'kind': 'restore', 'rev': 'r2'});
    expect(desk.sent.single.$2, 'r9');
    expect(gave, [true]);
  });

  testWidgets('where nothing can be written there is no way back', (t) async {
    desk.answers['version'] = {'path': '/v/2'};
    await open(t, [row(3, 'app', null), row(2, 'cli', 'claude')], write: false);
    await t.tap(find.byKey(const Key('doc-version-2')));
    await t.pumpAndSettle();
    expect(find.byKey(const Key('doc-version-restore')), findsNothing);
    expect(find.byKey(const Key('doc-version-compare')), findsOneWidget);
  });

  testWidgets('one that is not kept any more says so', (t) async {
    await open(t, [row(3, 'app', null), row(2, 'cli', 'claude')]);
    await t.tap(find.byKey(const Key('doc-version-2')));
    await t.pumpAndSettle();
    expect(find.text('没能从 Mac mini 取到'), findsOneWidget);
    expect(shown, isEmpty);
  });

  testWidgets('only the one that is shown', (t) async {
    await open(t, [row(1, 'disk', null)]);
    expect(find.text('还没有旧版本'), findsOneWidget);
  });

  group('step 3', () {
    late List<(String, Map<String, Object?>)> compared;
    setUp(() => compared = []);

    Future<List<Object?>> openWith(WidgetTester t, List<Map<String, dynamic>> rows) {
      desk.answers['log'] = {'rows': rows};
      final work = workOf(desk, more: const DocMore(write: true));
      return openPage(
          t,
          (_) => DocVersionsPage(work,
              channel: ch,
              docOf: (text) => jsonEncode({'text': text}),
              read: (path) => 'text at $path',
              now: () => 'text now',
              view: (_, id, text, created) {
                shown.add((id, text));
                WidgetsBinding.instance.addPostFrameCallback((_) => created());
                return const SizedBox.expand(key: Key('web'));
              },
              compareView: (_, id, compare, created) {
                compared.add((id, jsonDecode(compare) as Map<String, Object?>));
                WidgetsBinding.instance.addPostFrameCallback((_) => created());
                return const SizedBox.expand(key: Key('compare'));
              }));
    }

    Map<String, dynamic> parts(List<String> headings, {int more = 0}) => {
          'parts': [for (final h in headings) {'heading': h, 'do': 'changed'}],
          if (more > 0) 'more': more,
        };

    test('who changed what', () {
      String line(Map<String, dynamic> v) =>
          DocVersion.fromJson({'n': 1, 'rev': 'r', 'at': 0, ...v})!.line(phoneWordsNow, 'My phone');
      expect(line({'how': 'cli', 'by': 'claude', 'term': 'rapp-3', 'from': 'MacBook Air', ...parts(['2. 上线步骤', '3. 收尾'], more: 1)}),
          'Claude Code（rapp-3 · MacBook Air）改了「2. 上线步骤」等 2 处');
      expect(line({'how': 'cli', 'by': 'codex', 'term': 'rapp-1', ...parts(['2. 上线步骤'])}), 'Codex（rapp-1）改了「2. 上线步骤」');
      expect(line({'how': 'app', 'by': 'My phone', ...parts(['', '3. 收尾'])}), '你改了「开头」等 1 处');
      expect(line({'how': 'app', 'by': 'iPad', ...parts(['3. 收尾'])}), 'iPad 改了「3. 收尾」');
      expect(line({'how': 'external', 'by': '', ...parts(['3. 收尾'], more: 6)}), '在电脑上改了「3. 收尾」等 6 处');
      expect(line({'how': 'external', ...parts(['3. 收尾'])}), '在电脑上改了「3. 收尾」');
      expect(line({'how': 'merge', 'by': 'rApp', ...parts(['3. 收尾'])}), '自动补回了「3. 收尾」');
      expect(line({'how': 'merge', 'by': 'rApp'}), '自动补回');
      expect(line({'how': 'restore', 'by': 'My phone', ...parts(['3. 收尾'])}), '你 · 退回旧版本');
      expect(line({'how': 'cli', 'by': 'claude'}), 'claude', reason: 'as in step 2 when nothing more is known');
    });

    testWidgets('each row says what changed', (t) async {
      await openWith(t, [
        {...row(3, 'cli', 'claude'), 'term': 'rapp-3', 'from': 'MacBook Air', ...parts(['2. 上线步骤'], more: 2)},
        row(2, 'app', 'iPad'),
      ]);
      expect(find.text('Claude Code（rapp-3 · MacBook Air）改了「2. 上线步骤」等 2 处'), findsOneWidget);
      expect(find.text('iPad'), findsOneWidget);
    });

    Map<String, dynamic> answer() => {
          'what': 'compare', 'a': 'r2', 'b': '',
          'parts': [
            {'do': 'same', 'b': 'x'},
            {'do': 'changed', 'heading': '2. 上线步骤', 'a': '先换缓存。', 'b': '先换缓存，观察一天。', 'bits': [{'do': 'same', 't': '先换缓存'}]},
            {'do': 'added', 'heading': '3. 收尾', 'b': '写总结。'},
          ],
          'sum': {'changed': 1, 'added': 1, 'removed': 0},
          'who': [
            {'part': 1, 'n': 43, 'by': 'claude', 'term': 'rapp-3', 'from': 'MacBook Air', 'how': 'cli', 'at': 1},
            {'part': 2, 'n': 44, 'by': 'My phone', 'how': 'app', 'at': 2},
            {'n': 9}, // of no part
          ],
        };

    testWidgets('a version compared with now', (t) async {
      desk.answers['version'] = {'path': '/v/2'};
      desk.answers['compare'] = answer();
      await openWith(t, [row(3, 'app', null), row(2, 'cli', 'claude')]);
      await t.tap(find.byKey(const Key('doc-version-2')));
      await t.pumpAndSettle();
      expect(find.byKey(const Key('doc-version-compare')), findsOneWidget, reason: 'what was there stays');
      await t.tap(find.byKey(const Key('doc-version-compare-now')));
      await t.pumpAndSettle();
      expect(desk.reads, contains('compare r2 '));
      final c = compared.single.$2;
      expect(c['parts'], answer()['parts']);
      expect(c['who'], [
        {'part': 1, 'label': '第 43 版 · Claude Code（rapp-3 · MacBook Air）'},
        {'part': 2, 'label': '第 44 版 · 你'},
      ]);
      expect(c['words'], {'unchanged': '没变的 {n} 段'});
      expect(find.text('第 2 版和现在'), findsOneWidget);
      expect(find.text('改了 1 处 · 加了 1 处'), findsOneWidget);
      expect(compared.single.$1, isNot(shown.single.$1), reason: 'a page of its own');
    });

    testWidgets('one, and then another held down: those two', (t) async {
      desk.answers['version'] = {'path': '/v/2'};
      desk.answers['compare'] = {...answer(), 'sum': {'changed': 0, 'added': 0, 'removed': 0}};
      await openWith(t, [row(5, 'app', null), row(4, 'app', null), row(2, 'cli', 'claude')]);
      await t.longPress(find.byKey(const Key('doc-version-5')));
      await t.pumpAndSettle();
      expect(find.byKey(const Key('doc-version-compare-this')), findsNothing, reason: 'none was looked at yet');
      await t.tap(find.byKey(const Key('doc-version-4')));
      await t.pumpAndSettle();
      await t.pageBack();
      await t.pumpAndSettle();
      await t.longPress(find.byKey(const Key('doc-version-2')));
      await t.pumpAndSettle();
      expect(find.text('和这一版比'), findsOneWidget);
      expect(find.text('和现在比'), findsOneWidget);
      await t.tap(find.byKey(const Key('doc-version-compare-this')));
      await t.pumpAndSettle();
      expect(desk.reads.last, 'compare r2 r4', reason: 'the older one first');
      expect(find.text('第 2 版和第 4 版'), findsOneWidget);
      expect(find.text('两版一样'), findsOneWidget);
      await t.pageBack();
      await t.pumpAndSettle();
      await t.longPress(find.byKey(const Key('doc-version-5')));
      await t.pumpAndSettle();
      expect(find.byKey(const Key('doc-version-compare-now')), findsNothing, reason: 'it is now');
      await t.tap(find.byKey(const Key('doc-version-compare-this')));
      await t.pumpAndSettle();
      expect(desk.reads.last, 'compare r4 r5');
    });

    testWidgets('two that cannot be compared are said so', (t) async {
      desk.answers['version'] = {'path': '/v/2'};
      await openWith(t, [row(3, 'app', null), row(2, 'cli', 'claude')]);
      await t.tap(find.byKey(const Key('doc-version-2')));
      await t.pumpAndSettle();
      await t.tap(find.byKey(const Key('doc-version-compare-now')));
      await t.pumpAndSettle();
      expect(find.text('没能从 Mac mini 取到'), findsOneWidget);
      expect(compared, isEmpty);
    });

    testWidgets('without a place to compare them there is nothing to compare', (t) async {
      desk.answers['version'] = {'path': '/v/2'};
      await open(t, [row(3, 'app', null), row(2, 'cli', 'claude')]);
      await t.tap(find.byKey(const Key('doc-version-2')));
      await t.pumpAndSettle();
      expect(find.byKey(const Key('doc-version-compare-now')), findsNothing);
    });
  });
}
