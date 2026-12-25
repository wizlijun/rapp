// Another computer keeps a document from now on, on the phone (live documents step 3 spec §11.3–§11.5, §13.1; C group contract
// §1.7–§1.11): looking, the list, the comparison, asking twice, and what was changed on the first one afterwards.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart' show HubException;
import 'package:rapp/l10n/phone/phone_l10n_zh.dart';
import 'package:rapp/view/doc_switch.dart';
import 'package:rapp/view/doc_work.dart';
import 'package:rapp/view/live_doc.dart';

import 'fake_desk.dart';

class FakeMover implements DocMover {
  /// What [where] and [behind] give; null: the hub cannot say.
  Map<String, dynamic>? there, back;
  final switches = <(String, String)>[];
  String? refuses;
  final moving = StreamController<DocTarget>.broadcast(sync: true);

  /// Until this completes, [where] does not answer.
  Completer<void>? hold;

  @override
  Future<Map<String, dynamic>> where() async {
    await hold?.future;
    return there ?? (throw HubException('offline'));
  }

  @override
  Future<DocTarget> switchTo(String id, String path) async {
    switches.add((id, path));
    if (refuses case final why?) throw HubException(why);
    return (id: id, name: 'MacBook Air', addr: 'rapp://$id/term:pty:none/e/a.md');
  }

  @override
  Future<Map<String, dynamic>> behind() async => back ?? (throw HubException('offline'));

  @override
  Stream<DocTarget> get moves => moving.stream;
}

Map<String, dynamic> found({bool parts = true, int unsent = 2}) => {
      'ok': true,
      'home': {'vault': 'v-1', 'rel': 'plan/a.md'},
      'there': [
        {
          'id': '222', 'name': 'MacBook Air', 'path': '/e/a.md', 'rev': 'r2', 'n': 5, 'at': DateTime(2026, 12, 24, 9, 30).millisecondsSinceEpoch,
          'size': 10,
          if (parts) ...{
            'sum': {'changed': 1, 'added': 2, 'removed': 0},
            'parts': [{'do': 'same', 'b': 'x'}, {'do': 'added', 'b': 'y'}],
          },
        },
      ],
      'unsent': unsent,
    };

void main() {
  late FakeMover mover;
  final compares = <Map<String, dynamic>>[];

  setUp(() {
    mover = FakeMover();
    compares.clear();
  });

  Widget compareView(BuildContext context, String id, String compare, VoidCallback created) {
    compares.add(jsonDecode(compare) as Map<String, dynamic>);
    return const SizedBox(key: Key('compare-view'));
  }

  Future<List<Object?>> openSwitch(WidgetTester t) =>
      openPage(t, (_) => DocSwitchPage(mover: mover, device: 'mini', compareView: compareView, me: 'My phone'));

  testWidgets('it looks, lists who has it, and switches after asking twice', (t) async {
    mover.there = found();
    mover.hold = Completer();
    final gave = await openSwitch(t);
    expect(find.text('正在你别的电脑上找这一篇…'), findsOneWidget);
    mover.hold!.complete();
    await t.pumpAndSettle();
    expect(find.textContaining('MacBook Air：'), findsOneWidget);
    expect(find.textContaining('的版本，和手机上的差 3 处'), findsOneWidget);
    expect(find.text('手机上还有 2 处没送出去，换了以后送到 MacBook Air'), findsOneWidget);
    // Tapped, it is compared: this phone's on the left, that one's on the right.
    await t.tap(find.byKey(const Key('doc-there-222')));
    await t.pumpAndSettle();
    expect(find.byKey(const Key('compare-view')), findsOneWidget);
    expect(compares.single['parts'], [{'do': 'same', 'b': 'x'}, {'do': 'added', 'b': 'y'}]);
    expect(find.text('改了 1 处 · 加了 2 处'), findsOneWidget);
    await t.pageBack();
    await t.pumpAndSettle();
    // Asked again, and no is no.
    await t.tap(find.byKey(const Key('doc-make-main-222')));
    await t.pumpAndSettle();
    expect(find.text('mini 上线后，它那里新改的不会自动过来，要等它同步。换吗？'), findsOneWidget);
    await t.tap(find.byKey(const Key('doc-switch-no')));
    await t.pumpAndSettle();
    expect(mover.switches, isEmpty);
    await t.tap(find.byKey(const Key('doc-make-main-222')));
    await t.pumpAndSettle();
    await t.tap(find.byKey(const Key('doc-switch-yes')));
    await t.pumpAndSettle();
    expect(mover.switches, [('222', '/e/a.md')]);
    expect(gave, [(id: '222', name: 'MacBook Air', addr: 'rapp://222/term:pty:none/e/a.md')]);
  });

  testWidgets('without its text, how much it differs is not said', (t) async {
    mover.there = found(parts: false, unsent: 0);
    await openSwitch(t);
    expect(find.textContaining('MacBook Air：'), findsOneWidget);
    expect(find.textContaining('差'), findsNothing);
    expect(find.textContaining('没送出去'), findsNothing);
    await t.tap(find.byKey(const Key('doc-there-222')));
    await t.pumpAndSettle();
    expect(compares, isEmpty, reason: 'nothing to compare');
  });

  testWidgets('nowhere, no home, and a hub that cannot say', (t) async {
    mover.there = {'ok': true, 'home': {'git': 'github.com/x/y', 'rel': 'a.md'}, 'there': [], 'unsent': 0};
    await openSwitch(t);
    expect(find.text('你别的电脑上都没有这一篇'), findsOneWidget);
    mover.there = {'ok': true, 'home': null, 'there': [], 'unsent': 0};
    await t.pumpWidget(const SizedBox());
    await openSwitch(t);
    expect(find.text('这篇不在 Vault 或 Git 仓库里，别的电脑上找不到同一篇'), findsOneWidget);
    mover.there = null;
    await t.pumpWidget(const SizedBox());
    await openSwitch(t);
    expect(find.text('没能去别的电脑上找，过一会再试'), findsOneWidget);
  });

  testWidgets('a switch that does not go through is said, and the page stays', (t) async {
    mover.there = found();
    mover.refuses = 'offline';
    final gave = await openSwitch(t);
    await t.tap(find.byKey(const Key('doc-make-main-222')));
    await t.pumpAndSettle();
    await t.tap(find.byKey(const Key('doc-switch-yes')));
    await t.pumpAndSettle();
    expect(find.text('没换成，过一会再试'), findsOneWidget);
    expect(find.byKey(const Key('doc-make-main-222')), findsOneWidget);
    expect(gave, isEmpty);
  });

  group('what the first one changed afterwards', () {
    const switched = (id: '111', name: 'mini', addr: 'rapp://111/term:pty:k/d/a.md', at: 1, behind: 2);

    testWidgets('with nothing changed there afterwards, it only says it can be switched back', (t) async {
      final work = workOf(FakeDesk(), more: const DocMore(write: true, merge: true, switched: switched));
      mover.back = {'ok': true, 'name': 'mini', 'sum': {'changed': 0, 'added': 0, 'removed': 0}, 'parts': [{'do': 'same', 'b': 'x'}]};
      await openPage(t, (_) => DocBehindPage(work, mover: mover, from: (id: switched.id, name: switched.name, addr: switched.addr, at: switched.at, behind: 0)));
      expect(find.textContaining('0 处'), findsNothing);
      expect(find.text('换回 ${switched.name}'), findsWidgets);
    });

    testWidgets('each change is brought over by itself, and it can be switched back', (t) async {
      final desk = FakeDesk();
      final work = workOf(desk, more: const DocMore(write: true, merge: true, switched: switched));
      mover.back = {
        'ok': true, 'name': 'mini', 'sum': {'changed': 1, 'added': 1, 'removed': 0},
        'parts': [
          {'do': 'same', 'b': 'x'},
          {'do': 'changed', 'heading': 'Plan', 'a': 'second step', 'b': 'second step, by the agent', 'bits': []},
          {'do': 'added', 'heading': 'Plan', 'b': 'fourth step'},
        ],
      };
      final gave = await openPage(t, (_) => DocBehindPage(work, mover: mover, from: switched));
      // The device in the title bar; the whole sentence, which would not fit there, first on the page.
      expect(find.descendant(of: find.byType(AppBar), matching: find.text('mini')), findsOneWidget);
      expect((t.widget<Text>(find.byKey(const Key('doc-behind-title')))).data, 'mini 上还有 2 处是换走以后改的');
      expect(find.text('second step, by the agent'), findsOneWidget);
      expect(find.text('fourth step'), findsOneWidget);
      expect(find.byKey(const Key('doc-bring-1')), findsOneWidget);
      expect(find.byKey(const Key('doc-bring-2')), findsNothing, reason: 'only a change has a place here to go');
      await t.tap(find.byKey(const Key('doc-bring-1')));
      await t.pumpAndSettle();
      expect(desk.act, {'kind': 'edit', 'edit': {'heading': 'Plan', 'old': 'second step', 'new': 'second step, by the agent', 'before': '', 'after': ''}});
      expect(desk.sent.single.$2, 'r9', reason: 'on the version shown');
      // Once.
      await t.tap(find.byKey(const Key('doc-bring-1')), warnIfMissed: false);
      await t.pumpAndSettle();
      expect(desk.sent, hasLength(1));
      await t.tap(find.byKey(const Key('doc-switch-back')));
      await t.pumpAndSettle();
      expect(find.text('Mac mini 上线后，它那里新改的不会自动过来，要等它同步。换吗？'), findsOneWidget);
      await t.tap(find.byKey(const Key('doc-switch-yes')));
      await t.pumpAndSettle();
      expect(mover.switches, [('111', '')]);
      expect(gave.single, isA<DocTarget>());
    });

    testWidgets('one that cannot be asked says so', (t) async {
      final work = workOf(FakeDesk(), more: const DocMore(write: true, merge: true, switched: switched));
      await openPage(t, (_) => DocBehindPage(work, mover: mover, from: switched));
      expect(find.text('没能去别的电脑上找，过一会再试'), findsOneWidget);
    });
  });

  group('the lines over the document', () {
    List<DocLine> linesOf(DocMore more) {
      final work = workOf(FakeDesk(), more: more);
      return work.lines(PhoneL10nZh());
    }

    test('kept here since a switch, and what is new there', () {
      final at = DateTime(2026, 12, 24, 9, 30).millisecondsSinceEpoch;
      var lines = linesOf(DocMore(write: true, merge: true, switched: (id: '111', name: 'mini', addr: 'a', at: at, behind: null)));
      expect(lines.map((l) => l.id), ['switched']);
      expect(lines.single.text, startsWith('现在以 Mac mini 为主（'));
      expect(lines.single.to, DocLineTo.none, reason: 'the first one cannot be asked yet');
      lines = linesOf(DocMore(write: true, merge: true, switched: (id: '111', name: 'mini', addr: 'a', at: at, behind: 0)));
      expect(lines.single.to, DocLineTo.behind);
      lines = linesOf(DocMore(write: true, merge: true, switched: (id: '111', name: 'mini', addr: 'a', at: at, behind: 3)));
      expect([for (final l in lines) (l.id, l.to)], [('switched', DocLineTo.behind), ('behind', DocLineTo.behind)]);
      expect(lines[1].text, 'mini 上还有 3 处是换走以后改的');
      expect(lines[1].calm, isFalse);
    });

    test('on the first one, where it is kept now', () {
      final lines = linesOf(const DocMore(write: true, merge: true, moved: (device: '222', name: 'MacBook Air', at: 1)));
      expect([for (final l in lines) (l.id, l.text, l.calm)], [('moved', '这篇现在以 MacBook Air 为主', true)]);
    });

    test('after conflicts and those writing, as §13.2 has it', () {
      final lines = linesOf(DocMore(
          write: true, merge: true, conflicts: 1, held: [(heading: 'Plan', by: 'iPad', until: DateTime(2100).millisecondsSinceEpoch)],
          switched: (id: '111', name: 'mini', addr: 'a', at: 1, behind: null)));
      expect(lines.map((l) => l.id), ['conflicts', 'held-0', 'switched']);
    });
  });
}
