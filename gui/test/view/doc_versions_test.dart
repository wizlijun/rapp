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
}
