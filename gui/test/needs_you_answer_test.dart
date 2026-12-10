// The desktop 「需要你」 row answers a terminal's question in place, with the phone's buttons and keys
// (answer-in-place spec §2).
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/reply_model.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/ui/prefs.dart';

import 'fakes.dart';
import 'ui/helpers.dart';

void main() {
  late Directory tmp;
  late FakeTransport t;
  late MainState s;
  late List<Map<String, dynamic>> sent;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  Future<void> emit(WidgetTester tester, Map<String, dynamic> m) async {
    t.emit(m);
    await tester.runAsync(flush);
    await tester.pump();
  }

  /// Device m1 lists [row] (term:pty:a) blocked, when there is one; [reply]: m1 says it answers without a view.
  Future<void> setUp(WidgetTester tester, Map<String, dynamic>? row, {bool reply = true, StateSync? sync}) async {
    tester.view.physicalSize = const Size(1000, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    tmp = Directory.systemTemp.createTempSync('needs_you_answer_test');
    addTearDown(() => tmp.deleteSync(recursive: true));
    t = FakeTransport();
    final hub = HubClient(t);
    sent = [];
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'mini'},
      ],
    });
    await tester.runAsync(flush);
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync, clock: () => DateTime(2026, 12, 10, 12));
    addTearDown(s.dispose);
    t.onSend = (m) {
      sent.add(Map<String, dynamic>.from(m));
      if (m['req'] is int) t.emit({'event': 'error', 'req': m['req'], 'error': 'test: ${m['cmd']}'});
    };
    if (reply) {
      s.probes['m1'] = DeviceProbe(Lamp.active, '在线', apps: const AppList('m1', 'lan', [], capabilities: {'reply': true}));
    }
    await tester.pumpWidget(wrap(SizedBox(
      width: 1000,
      height: 1400,
      child: Align(alignment: Alignment.topRight, child: SizedBox(height: 48, child: NeedsYouAnchor(state: s))),
    )));
    if (row != null) {
      await emit(tester, {
      'event': 'terms', 'id': 'm1', 'hosts': [],
      'terms': [
        {'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'activity': 1, ...row},
      ],
    });
    }
    s.toggleCorner(Corner.needs);
    await tester.pump();
  }

  const target = 'term:pty:a';
  Finder inRow(Finder f) => find.descendant(of: find.byKey(const Key('need-row-$target')), matching: f);
  List<Map<String, dynamic>> replies() => [for (final m in sent) if (m['cmd'] == 'reply_term') m];
  TermRow listed() => s.hub!.termLists['m1']!.terms.single;

  Future<void> tap(WidgetTester tester, String label) async {
    await tester.tap(inRow(find.text(label)));
    await tester.runAsync(flush);
    await tester.pump();
  }

  testWidgets('a card of rapp: says what it wants to run, 允许这一次 and 拒绝 send rapp\'s keys, 打开 stays', (tester) async {
    await setUp(tester, {
      'reply': true,
      'card': {'by': 'zsh-11'},
      'ps': {
        'state': 'blocked', 'app': 'rapp', 'kind': 'permission', 'msg': 'zsh-11 要在 a 里运行', 'seq': 9,
        'ask': {'kind': 'command', 'text': 'ls', 'whole': true},
      },
    });
    expect(inRow(find.text('zsh-11 想在 a 运行 ls · 要你允许')), findsOneWidget);
    expect(inRow(find.text('允许这一次')), findsOneWidget);
    expect(inRow(find.text('拒绝')), findsOneWidget);
    expect(inRow(find.text('打开')), findsOneWidget);
    await tap(tester, '允许这一次');
    expect(replies().single, containsPair('keys', ['Rapp-Allow-Once']));
    expect(replies().single, containsPair('seq', 9));
    expect((replies().single['id'], replies().single['term']), ('m1', target));
    await tap(tester, '拒绝');
    expect(replies().last, containsPair('keys', ['Rapp-Deny']));
    expect(replies().last, containsPair('seq', 9));
  });

  testWidgets('Claude Code\'s own box: the keys are the phone\'s', (tester) async {
    await setUp(tester, {
      'reply': true,
      'ps': {'state': 'blocked', 'app': 'claude-code', 'kind': 'permission', 'msg': 'approve Bash: cargo test', 'seq': 7},
    });
    final phone = replyOfRow(const ReplyTarget('m1', target), listed(), deviceReply: true);
    expect(phone.allow, isNotNull);
    expect(inRow(find.text('打开')), findsOneWidget);
    await tap(tester, '允许这一次');
    expect(replies().single, containsPair('keys', phone.allow));
    expect(replies().single, containsPair('seq', 7));
    await tap(tester, '拒绝');
    expect(replies().last, containsPair('keys', phone.deny));
  });

  testWidgets('a Codex command that was not read whole: only 拒绝 and 打开', (tester) async {
    await setUp(tester, {
      'reply': true,
      'ps': {
        'state': 'blocked', 'app': 'codex', 'kind': 'permission', 'seq': 3,
        'ask': {'kind': 'command', 'text': 'cargo test\n--all'},
      },
    });
    expect(inRow(find.text('允许这一次')), findsNothing);
    expect(inRow(find.text('拒绝')), findsOneWidget);
    expect(inRow(find.text('打开')), findsOneWidget);
    await tap(tester, '拒绝');
    expect(replies().single, containsPair('keys', ['Esc']));
  });

  testWidgets('a device that cannot answer without a view: only 打开, as before', (tester) async {
    await setUp(tester, {
      'reply': true,
      'ps': {'state': 'blocked', 'app': 'claude-code', 'kind': 'permission', 'msg': 'approve Bash: cargo test', 'seq': 7},
    }, reply: false);
    expect(inRow(find.text('允许这一次')), findsNothing);
    expect(inRow(find.text('拒绝')), findsNothing);
    expect(inRow(find.text('打开')), findsOneWidget);
  });

  testWidgets('a need from the service, with no row of a device list: only 打开, as before', (tester) async {
    final dir = Directory.systemTemp.createTempSync('needs_answer_sync');
    addTearDown(() => dir.deleteSync(recursive: true));
    final sync = FakeStateSync(dir.path)..ids['F'] = 'm1';
    await setUp(tester, null, sync: sync);
    sync
      ..status = StateStatus.connected
      ..needs = [
        {'fp': 'F', 'id': 'm1', 'session': target, 'kind': 'permission', 'app': 'claude-code', 'msg': 'approve Bash: ls', 'seq': 7, 'since': 5},
      ]
      ..push();
    await tester.pump();
    expect(find.byKey(const Key('need-row-$target')), findsOneWidget);
    expect(inRow(find.text('允许这一次')), findsNothing);
    expect(inRow(find.text('拒绝')), findsNothing);
    expect(inRow(find.text('打开')), findsOneWidget);
  });
}
