// The desktop 「需要你」 row answers a terminal's question in place, with the phone's buttons and keys
// (answer-in-place spec §2).
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/reply_model.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/ui/prefs.dart';

import 'fakes.dart';
import 'ui/helpers.dart';

class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null);
}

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

  const target = 'term:pty:a';
  Map<String, dynamic> termsEv(Map<String, dynamic> row) => {
        'event': 'terms', 'id': 'm1', 'hosts': [],
        'terms': [
          {'id': target, 'name': 'a', 'command': 'zsh', 'activity': 1, ...row},
        ],
      };

  /// Device m1 lists [row] (term:pty:a) blocked, when there is one; [reply]: m1 says it answers without a view.
  /// [local]: m1 is this machine (its service says so), with no probe of its own. The hub takes every reply.
  Future<void> setUp(WidgetTester tester, Map<String, dynamic>? row,
      {bool reply = true, bool local = false, StateSync? sync}) async {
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
    final mon = local ? (_Mon()..status = const ServiceStatus(id: 'm1', name: 'mini')) : null;
    s = MainState(
        hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync, monitor: mon, clock: () => DateTime(2026, 12, 10, 12));
    addTearDown(s.dispose);
    t.onSend = (m) {
      sent.add(Map<String, dynamic>.from(m));
      if (m['req'] is! int) return;
      if (m['cmd'] == 'reply_term') {
        t.emit({'event': 'term_replied', 'req': m['req']});
      } else {
        t.emit({'event': 'error', 'req': m['req'], 'error': 'test: ${m['cmd']}'});
      }
    };
    if (reply) {
      s.probes['m1'] = DeviceProbe(Lamp.active, '在线', apps: const AppList('m1', 'lan', [], capabilities: {'reply': true}));
    }
    await tester.pumpWidget(wrap(SizedBox(
      width: 1000,
      height: 1400,
      child: Align(alignment: Alignment.topRight, child: SizedBox(height: 48, child: NeedsYouAnchor(state: s))),
    )));
    if (row != null) await emit(tester, termsEv(row));
    s.toggleCorner(Corner.needs);
    await tester.pump();
  }

  Finder inRow(Finder f) => find.descendant(of: find.byKey(const Key('need-row-$target')), matching: f);
  List<Map<String, dynamic>> replies() => [for (final m in sent) if (m['cmd'] == 'reply_term') m];
  TermRow listed() => s.hub!.termLists['m1']!.terms.single;
  RappButton button(WidgetTester tester, String label) =>
      tester.widget<RappButton>(find.ancestor(of: inRow(find.text(label)), matching: find.byType(RappButton)).first);

  Future<void> tap(WidgetTester tester, String label) async {
    await tester.tap(inRow(find.text(label)));
    await tester.runAsync(flush);
    await tester.pump();
  }

  Map<String, dynamic> rapp(int seq, {String? never}) => {
        'reply': true,
        'card': {'by': 'zsh-11', if (never != null) 'never': 'delete', 'never_label': ?never},
        'ps': {
          'state': 'blocked', 'app': 'rapp', 'kind': 'permission', 'msg': 'zsh-11 要在 a 里运行', 'seq': seq,
          'ask': {'kind': 'command', 'text': 'ls', 'whole': true},
        },
      };
  Map<String, dynamic> plainRapp(int seq) => {
        'reply': true,
        'card': {'by': 'zsh-11', 'host': true, 'plain': true, 'note': '清理磁盘', 'cwd': '/w', 'kinds': ['rm']},
        'ps': {
          'state': 'blocked', 'app': 'rapp', 'kind': 'permission', 'msg': 'Host 要在 a 里删文件', 'seq': seq,
          'ask': {'kind': 'command', 'text': 'rm -rf /tmp/x', 'whole': true},
        },
      };
  Map<String, dynamic> cc(String msg, {int seq = 7}) => {
        'reply': true,
        'ps': {'state': 'blocked', 'app': 'claude-code', 'kind': 'permission', 'msg': msg, 'seq': seq},
      };
  Map<String, dynamic> tool(String app, Map<String, dynamic> ask) => {
        'reply': true,
        'ps': {'state': 'blocked', 'app': app, 'kind': 'permission', 'seq': 3, 'ask': ask},
      };

  testWidgets('an ask card of rapp: the allow button says the card\'s word, and sends rapp\'s keys', (tester) async {
    await setUp(tester, {
      ...plainRapp(9),
      'card': {'by': 'zsh-11', 'host': true, 'plain': true, 'allow': '允许使用'},
    });
    expect(inRow(find.text('允许使用')), findsOneWidget);
    expect(inRow(find.text('允许这一次')), findsNothing);
    await tap(tester, '允许使用');
    expect(replies().single, containsPair('keys', ['Rapp-Allow-Once']));
  });

  testWidgets('a card of rapp: says what it wants to run, 允许这一次 and 拒绝 send rapp\'s keys, 打开 stays', (tester) async {
    await setUp(tester, rapp(9));
    expect(inRow(find.text('zsh-11 想在 a 运行 ls · 要你允许')), findsOneWidget);
    expect(inRow(find.text('允许这一次')), findsOneWidget);
    expect(inRow(find.text('拒绝')), findsOneWidget);
    expect(inRow(find.text('打开')), findsOneWidget);
    await tap(tester, '允许这一次');
    expect(replies().single, containsPair('keys', ['Rapp-Allow-Once']));
    expect(replies().single, containsPair('seq', 9));
    expect((replies().single['id'], replies().single['term']), ('m1', target));
    // Sent: the word, and no buttons until the next question.
    expect(inRow(find.text('已允许')), findsOneWidget);
    expect(inRow(find.text('拒绝')), findsNothing);
    await emit(tester, termsEv(rapp(10)));
    await tap(tester, '拒绝');
    expect(replies().last, containsPair('keys', ['Rapp-Deny']));
    expect(replies().last, containsPair('seq', 10));
  });

  testWidgets('a question the device may let through beyond once: both tiers beside 允许, with their keys (approve-tier §3.9)', (tester) async {
    await setUp(tester, {...cc('approve Bash: cargo test', seq: 7), 'tier': {'project': 'rapp'}});
    expect(inRow(find.text('这个会话都允许')), findsOneWidget);
    expect(inRow(find.text('在 rapp 里都允许')), findsOneWidget);
    await tap(tester, '在 rapp 里都允许');
    expect(replies().single, containsPair('keys', ['Rapp-Allow-Project']));
    expect(replies().single, containsPair('seq', 7));
    expect(inRow(find.text('在 rapp 里都允许')), findsNothing, reason: 'sent: the word stands in for the buttons');
  });

  testWidgets('no tier from an old device', (tester) async {
    await setUp(tester, cc('approve Bash: cargo test'));
    expect(inRow(find.text('这个会话都允许')), findsNothing);
  });

  testWidgets('a double tap sends once', (tester) async {
    await setUp(tester, rapp(9));
    await tester.tap(inRow(find.text('允许这一次')));
    await tester.tap(inRow(find.text('允许这一次')));
    await tester.runAsync(flush);
    await tester.pump();
    expect(replies(), hasLength(1));
  });

  testWidgets('a new question after the row was drawn: the tap does not answer it', (tester) async {
    await setUp(tester, rapp(9));
    // The list moves on, the row is not drawn again yet.
    t.emit(termsEv(rapp(10)));
    await tester.runAsync(flush);
    await tester.tap(inRow(find.text('允许这一次')));
    await tester.runAsync(flush);
    await tester.pump();
    expect(replies(), isEmpty);
    expect(inRow(find.text('它已经不在等这一问了')), findsOneWidget);
    await tester.pump(const Duration(seconds: 4));
    expect(inRow(find.text('允许这一次')), findsOneWidget);
  });

  testWidgets('a plain card of rapp: the headline, Host says, the command behind 看命令', (tester) async {
    await setUp(tester, plainRapp(9));
    expect(inRow(find.text('Host 要在 a 里删文件')), findsOneWidget);
    expect(inRow(find.text('Host 说：「清理磁盘」')), findsOneWidget);
    expect(inRow(find.text('rm -rf /tmp/x')), findsNothing);
    await tap(tester, '看命令 ▾');
    expect(inRow(find.text('rm -rf /tmp/x')), findsOneWidget);
    expect(inRow(find.text('目录：/w')), findsOneWidget);
  });

  testWidgets('a risky yes needs a second press, and the row says why', (tester) async {
    await setUp(tester, rapp(9, never: '删东西'));
    expect(inRow(find.text('永远要问：删东西')), findsOneWidget);
    await tap(tester, '允许这一次');
    expect(replies(), isEmpty);
    await tap(tester, '再点一次确认');
    expect(replies().single, containsPair('keys', ['Rapp-Allow-Once']));
  });

  testWidgets('a press armed for one risky question does not allow the next one', (tester) async {
    await setUp(tester, rapp(9, never: '删东西'));
    await tap(tester, '允许这一次');
    expect(inRow(find.text('再点一次确认')), findsOneWidget);
    await emit(tester, termsEv(rapp(10, never: '删东西')));
    expect(inRow(find.text('再点一次确认')), findsNothing);
    await tap(tester, '允许这一次');
    expect(replies(), isEmpty);
  });

  testWidgets('the plain words show with the command, as on the phone', (tester) async {
    await setUp(tester, cc('approve Bash: cargo test'));
    final phone = replyOfRow(const ReplyTarget('m1', target), listed(), deviceReply: true);
    expect(phone.plain, isNotNull);
    expect(inRow(find.text(phone.plain!)), findsOneWidget);
    expect(inRow(find.text('cargo test')), findsOneWidget);
  });

  testWidgets('Claude Code\'s own box: the phone\'s keys, the command on the row; 撤不回 needs a second press', (tester) async {
    await setUp(tester, cc('approve Bash: git push origin main'));
    final phone = replyOfRow(const ReplyTarget('m1', target), listed(), deviceReply: true);
    expect(phone.allow, isNotNull);
    expect(inRow(find.text('git push origin main')), findsOneWidget);
    expect(inRow(find.text('撤不回：推上去收不回来')), findsOneWidget);
    expect(inRow(find.text('打开')), findsOneWidget);
    await tap(tester, '允许这一次');
    expect(replies(), isEmpty);
    await tap(tester, '再点一次确认');
    expect(replies().single, containsPair('keys', phone.allow));
    expect(replies().single, containsPair('seq', 7));
  });

  testWidgets('Claude Code\'s 拒绝 sends the phone\'s keys', (tester) async {
    await setUp(tester, cc('approve Bash: cargo test'));
    final phone = replyOfRow(const ReplyTarget('m1', target), listed(), deviceReply: true);
    await tap(tester, '拒绝');
    expect(replies().single, containsPair('keys', phone.deny));
  });

  testWidgets('「信任这个目录吗」: 允许 (it lasts), not 允许这一次; the row says what it means', (tester) async {
    await setUp(tester, cc('trust this folder', seq: 1));
    expect(inRow(find.text('允许这一次')), findsNothing);
    expect(inRow(find.text('信任这个目录吗？信任后 Claude Code 能读、改、运行这里的文件')), findsOneWidget);
    expect(inRow(find.text('拒绝的话 Claude Code 会退出')), findsOneWidget);
    await tap(tester, '允许');
    expect(replies().single, containsPair('keys', ['Down', 'Enter']));
  });

  testWidgets('a Codex command that was not read whole: only 拒绝 and 打开, the command and why on the row', (tester) async {
    await setUp(tester, tool('codex', {'kind': 'command', 'text': 'cargo test\n--all'}));
    expect(inRow(find.text('允许这一次')), findsNothing);
    expect(inRow(find.text('拒绝')), findsOneWidget);
    expect(inRow(find.text('打开')), findsOneWidget);
    expect(inRow(find.text('cargo test\n--all')), findsOneWidget);
    expect(inRow(find.text('命令可能没显示全，进去看过再答')), findsOneWidget);
    await tap(tester, '拒绝');
    expect(replies().single, containsPair('keys', ['Esc']));
  });

  testWidgets('OpenCode: allow once and reject, with the phone\'s keys', (tester) async {
    await setUp(tester, tool('opencode', {'kind': 'command', 'text': 'ls', 'whole': true, 'buttons': ['Allow once', 'Always allow', 'Reject']}));
    expect(inRow(find.text('总是允许')), findsNothing);
    await tap(tester, '允许这一次');
    expect(replies().single, containsPair('keys', ['Opencode-Allow-Once']));
  });

  testWidgets('OpenCode: a command not read whole gets only 拒绝', (tester) async {
    await setUp(tester, tool('opencode', {'kind': 'command', 'text': 'cargo test\n--all'}));
    expect(inRow(find.text('允许这一次')), findsNothing);
    await tap(tester, '拒绝');
    expect(replies().single, containsPair('keys', ['Opencode-Reject']));
  });

  testWidgets('with the hub down the answers are there but do nothing', (tester) async {
    await setUp(tester, rapp(9));
    s.hub!.alive = false;
    s.toggleCorner(Corner.needs);
    s.toggleCorner(Corner.needs);
    await tester.pump();
    expect(button(tester, '允许这一次').onPressed, isNull);
    expect(button(tester, '拒绝').onPressed, isNull);
  });

  testWidgets('this machine\'s own terminals answer with no probe of the device', (tester) async {
    await setUp(tester, rapp(9), reply: false, local: true);
    await tap(tester, '允许这一次');
    expect(replies().single, containsPair('keys', ['Rapp-Allow-Once']));
  });

  testWidgets('a device that cannot answer without a view: only 打开, as before', (tester) async {
    await setUp(tester, cc('approve Bash: cargo test'), reply: false);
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

  group('小弟', () {
    Map<String, dynamic> ev({bool hostDead = false, Map<String, dynamic>? ps, String? by = 'term:pty:h'}) => {
          'event': 'terms', 'id': 'm1', 'hosts': [],
          'terms': [
            {'id': 'term:pty:h', 'name': 'h', 'command': 'zsh', 'activity': 1, 'host_agent': true, 'dead': hostDead,
             'ps': {'state': 'blocked', 'msg': 'host asks', 'seq': 1}},
            {'id': 'term:pty:w', 'name': 'w', 'command': 'zsh', 'activity': 1,
             if (by != null) 'by': {'dev': 'm1', 'term': by, 'name': 'h'},
             'ps': ps ?? {'state': 'blocked', 'msg': 'stuck', 'seq': 2}},
          ],
        };
    Future<Set<String>> targets(WidgetTester tester, Map<String, dynamic> e) async {
      await setUp(tester, null);
      await emit(tester, e);
      return {for (final n in s.needs) if (n.kind == NeedKind.terminal) n.target};
    }

    testWidgets('a 小弟 blocked without a question is not a need; the Host is', (tester) async {
      expect(await targets(tester, ev()), {'term:pty:h'});
    });
    testWidgets('a 小弟 with a permission is still a need', (tester) async {
      final r = await targets(tester, ev(ps: {'state': 'blocked', 'kind': 'permission', 'msg': 'rm?', 'seq': 2}));
      expect(r, {'term:pty:h', 'term:pty:w'});
    });
    testWidgets('with the Host dead, a 小弟 blocked is a need', (tester) async {
      expect(await targets(tester, ev(hostDead: true)), {'term:pty:w'});
    });
    testWidgets('one the owner opened is a need', (tester) async {
      expect(await targets(tester, ev(by: null)), {'term:pty:h', 'term:pty:w'});
    });
  });
}
