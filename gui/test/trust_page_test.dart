import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pages/trust_page.dart';
import 'package:rapp/trust_model.dart';

import 'ui/helpers.dart';

class _Fake implements TrustSource, ApproveRevoker {
  _Fake(this.view);
  @override
  Future<TrustView> revokeApprove(String id) async {
    asked.add('revoke $id');
    view = TrustView(approve: [for (final r in view.approve) if (r.id != id) r]);
    return view;
  }

  TrustView view;
  final asked = <String>[];
  @override
  String get deviceName => 'mac';
  @override
  Future<TrustView> load() async => view;
  @override
  Future<TrustView> set(String kind, {required bool open, String? text}) async {
    asked.add('$kind $open ${text ?? ''}'.trim());
    view = TrustView(open: open ? [...view.open, TrustOpen(kind, text: text)] : [for (final o in view.open) if (o.kind != kind) o], recent: view.recent);
    return view;
  }

  bool failRegret = false;
  @override
  Future<TrustView> decline(String kind, {String? text}) async {
    asked.add('decline $kind');
    return view;
  }

  @override
  Future<TrustView> regret(AuditLine line) async {
    asked.add('regret ${line.ts}');
    if (failRegret) {
      view = TrustView(open: const [], seen: view.seen);
      throw StateError('断了');
    }
    return view;
  }
}

/// A device that never answers.
class _Silent extends _Fake {
  _Silent() : super(const TrustView());
  @override
  Future<TrustView> load() => Completer<TrustView>().future;
}

List<AuditLine> _allowed(String kind, int n, {String? text}) => [
      for (var i = 0; i < n; i++) AuditLine(100 + i, 'send', 'person', 'allowed_once', kinds: [kind], text: text, host: true),
    ];

void main() {
  testWidgets('approve_section: the rules, each with 撤掉 (approve-tier spec §3.8)', (tester) async {
    final f = _Fake(const TrustView(approve: [
      ApproveRule('p:/w/rapp:cargo test', 'project', 'cargo test', project: '/w/rapp', since: 1767000000, text: 'approve Bash: cargo test'),
      ApproveRule('s:t:1:claude-code:write-in-dir', 'session', 'write-in-dir', project: '/w/rapp', term: 't', termName: '工作', since: 1767000000),
    ], recent: [
      AuditLine(9, 'answer', 'rule', 'allowed_by_rule', kinds: ['cargo test'], text: 'approve Bash: cargo test'),
    ]));
    tester.view.physicalSize = const Size(1000, 3000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(wrap(TrustPage(source: f)));
    await tester.pumpAndSettle();
    expect(find.text('审批放行'), findsOneWidget);
    expect(find.textContaining('这个项目 · rapp'), findsOneWidget);
    expect(find.textContaining('这个会话 · 工作'), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('trust-approve-s:t:1:claude-code:write-in-dir')), matching: find.text('在任务目录里写')),
        findsOneWidget,
        reason: 'a class in its words');
    expect(find.textContaining('审批放行  按审批放行自动允许'), findsOneWidget, reason: 'the record says who and what');
    await tester.tap(find.byKey(const Key('trust-approve-revoke-p:/w/rapp:cargo test')));
    await tester.pumpAndSettle();
    expect(f.asked, ['revoke p:/w/rapp:cargo test']);
    expect(find.textContaining('这个项目 · rapp'), findsNothing);
    // None: no section.
    await tester.pumpWidget(wrap(TrustPage(key: const Key('none'), source: _Fake(const TrustView()))));
    await tester.pumpAndSettle();
    expect(find.text('审批放行'), findsNothing);
  });

  test('this machine: approve.json read, a rule taken away with a line', () async {
    final d = Directory.systemTemp.createTempSync('approve_local');
    addTearDown(() => d.deleteSync(recursive: true));
    final rule = {'id': 'p:/w/a:ls', 'scope': 'project', 'kind': 'ls', 'project': '/w/a', 'since': 5, 'device': 'phone'};
    final other = {'id': 'p:/w/a:pwd', 'scope': 'project', 'kind': 'pwd', 'project': '/w/a', 'since': 6};
    File('${d.path}/approve.json').writeAsStringSync(jsonEncode({'version': 1, 'rules': [rule, other]}));
    final s = LocalTrustSource(d.path, deviceName: '本机', deviceId: 'mac', now: () => DateTime(2026, 12, 27, 9));
    final v = await s.load();
    expect([for (final r in v.approve) r.id], ['p:/w/a:ls', 'p:/w/a:pwd']);
    expect(v.approve.first.projectName, 'a');
    final after = await revokeApprove(s, 'p:/w/a:ls');
    expect([for (final r in after.approve) r.id], ['p:/w/a:pwd']);
    final lines = File('${d.path}/audit/2026-12-27.jsonl').readAsLinesSync().map((l) => jsonDecode(l) as Map).toList();
    expect(lines.single['via'], 'approve');
    expect((lines.single['decision'], lines.single['device']), ('closed', 'mac'));
    expect(lines.single['by'], ['p:/w/a:ls']);
    expect(after.recent.single.decision, 'closed');
    // Not there: nothing written.
    await revokeApprove(s, 'nope');
    expect(File('${d.path}/audit/2026-12-27.jsonl').readAsLinesSync(), hasLength(1));
    // A file that cannot be read says so.
    File('${d.path}/approve.json').writeAsStringSync('[]');
    expect((await s.load()).approveWhy, isNotNull);
  });

  testWidgets('proposals_section', (tester) async {
    final f = _Fake(TrustView(seen: [..._allowed('touch', 5), ..._allowed('lit:0123456789abcdef', 5, text: 'make test')]));
    await tester.pumpWidget(wrap(TrustPage(source: f)));
    await tester.pumpAndSettle();
    expect(find.text('可以交给 Host 的'), findsOneWidget);
    expect(find.text('你放行过 5 次，没拒绝过'), findsNWidgets(2));
    expect(find.text('这一条命令：make test'), findsOneWidget);
    await tester.tap(find.byKey(const Key('trust-proposal-no-touch')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('trust-proposal-give-lit:0123456789abcdef')));
    await tester.pumpAndSettle();
    expect(f.asked, ['decline touch', 'lit:0123456789abcdef true make test']);
    // Nothing proposed: no section.
    final g = _Fake(TrustView(seen: _allowed('touch', 4)));
    await tester.pumpWidget(wrap(TrustPage(source: g)));
    await tester.pumpAndSettle();
    expect(find.text('可以交给 Host 的'), findsNothing);
  });

  testWidgets('regret_button', (tester) async {
    final f = _Fake(const TrustView(seen: [], recent: [
      AuditLine(5, 'send', 'term', 'denied', kinds: ['touch']),
      AuditLine(4, 'send', 'person', 'allowed_once', kinds: ['touch'], host: true),
      AuditLine(3, 'send', 'term', 'open', kinds: ['read-only'], by: ['read-only']),
      AuditLine(2, 'send', 'term', 'open', kinds: ['touch'], by: ['touch']),
      AuditLine(1, 'send', 'term', 'open', kinds: ['ls'], by: ['ls']),
    ], open: [], hostName: null));
    final g = _Fake(TrustView(
        seen: const [AuditLine(9, 'trust', 'person', 'regretted', kinds: ['ls'], of: 1)],
        recent: f.view.recent,
        open: const [TrustOpen('read-only'), TrustOpen('touch')]));
    await tester.pumpWidget(wrap(TrustPage(source: g)));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.byKey(const Key('trust-line-4')), 100);
    expect(find.byKey(const Key('trust-regret-0')), findsNothing, reason: 'denied');
    expect(find.byKey(const Key('trust-regret-1')), findsOneWidget);
    expect(find.byKey(const Key('trust-regret-4')), findsNothing);
    expect(find.byKey(const Key('trust-regretted-4')), findsOneWidget);
    expect(find.text('已标不该放'), findsOneWidget);
    await tester.tap(find.byKey(const Key('trust-regret-2')));
    await tester.pumpAndSettle();
    expect(find.text('会关掉 只看不改的命令，里面的命令都回到要你点'), findsOneWidget);
    await tester.tap(find.byKey(const Key('trust-regret-confirm')));
    await tester.pumpAndSettle();
    expect(g.asked, ['regret 3']);
    await tester.tap(find.byKey(const Key('trust-regret-3')));
    await tester.pumpAndSettle();
    expect(find.text('收回 touch，次数清零？'), findsOneWidget);
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();
    expect(g.asked, ['regret 3']);
    // A regret that stops half way: the page is read again and says so.
    g.failRegret = true;
    await tester.tap(find.byKey(const Key('trust-regret-1')));
    await tester.pumpAndSettle();
    expect(find.text('这一次放过去的不会收回，只是把这类命令的次数清零。'), findsOneWidget);
    await tester.tap(find.byKey(const Key('trust-regret-confirm')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('trust-note')), findsOneWidget);
    expect(find.text('最近 7 天没有记录'), findsOneWidget, reason: 'the page as read again, not as it was');
    expect(tester.takeException(), isNull);
  });

  testWidgets('the regret confirm names what will be closed, of what is open', (tester) async {
    final f = _Fake(const TrustView(seen: [], open: [TrustOpen('read-only'), TrustOpen('touch')], recent: [
      AuditLine(5, 'answer', 'term', 'allowed_once', kinds: ['ls'], by: ['read-only'], host: true),
      AuditLine(4, 'send', 'term', 'open', kinds: ['ls', 'touch'], by: ['read-only', 'touch']),
      AuditLine(3, 'send', 'term', 'open', kinds: ['mkdir'], by: ['mkdir']),
      AuditLine(2, 'send', 'term', 'open', kinds: ['touch', 'pwd']),
      AuditLine(1, 'answer', 'term', 'allowed_once', kinds: ['pwd'], host: true),
    ]));
    await tester.pumpWidget(wrap(TrustPage(source: f)));
    await tester.pumpAndSettle();
    Future<void> says(int i, String text) async {
      await tester.scrollUntilVisible(find.byKey(Key('trust-regret-$i')), 100);
      await tester.tap(find.byKey(Key('trust-regret-$i')));
      await tester.pumpAndSettle();
      expect(find.text(text), findsOneWidget, reason: 'line $i');
      await tester.tap(find.text('取消'));
      await tester.pumpAndSettle();
    }

    await says(0, '会关掉 只看不改的命令，里面的命令都回到要你点');
    await says(1, '会关掉 只看不改的命令，里面的命令都回到要你点；还收回 touch');
    await says(2, '这一次放过去的不会收回，只是把这类命令的次数清零。');
    await says(3, '收回 touch，次数清零？');
    await says(4, '这一次放过去的不会收回，只是把这类命令的次数清零。');
    expect(f.asked, isEmpty);
  });

  testWidgets('old_device_shows_no_marks', (tester) async {
    final f = _Fake(TrustView(recent: const [
      AuditLine(2, 'send', 'person', 'allowed_once', kinds: ['touch'], host: true),
      AuditLine(1, 'send', 'term', 'open', kinds: ['ls'], by: ['ls']),
      AuditLine(3, 'send', 'term', 'denied', kinds: ['rm']),
    ]));
    await tester.pumpWidget(wrap(TrustPage(source: f)));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.byKey(const Key('trust-line-2')), 100);
    expect(find.text('可以交给 Host 的'), findsNothing);
    expect(find.text('不用'), findsNothing);
    expect(find.text('这次不该放'), findsNothing);
    expect(find.text('放开这一类'), findsWidgets);
  });

  testWidgets('settings row counts proposals of every reachable device', (tester) async {
    final a = _Fake(TrustView(seen: [..._allowed('touch', 5), ..._allowed('mkdir', 5)]));
    final b = _Fake(TrustView(seen: _allowed('touch', 5)));
    final down = _Fake(const TrustView(failed: 'offline'));
    final old = _Fake(TrustView(recent: _allowed('touch', 9)));
    expect(await trustProposalCount([a, b, down, old]), 3);
    expect(await trustProposalCount([down]), 0);
    await tester.pumpWidget(wrap(TrustSettingsRow(sources: [a, b, down], onTap: () {})));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('trust-settings-count')), findsOneWidget);
    expect(find.text('3'), findsOneWidget);
    await tester.pumpWidget(wrap(TrustSettingsRow(key: const Key('second'), sources: [down], onTap: () {})));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('trust-settings-count')), findsNothing);
  });

  test('this machine: open, close, the audit lines, and what may be opened', () async {
    final dir = Directory.systemTemp.createTempSync('trust');
    var tick = 0;
    final s = LocalTrustSource(dir.path, deviceName: '本机', deviceId: '250068177', now: () => DateTime(2026, 12, 9, 10, 0, tick++));
    expect((await s.load()).open, isEmpty);
    Directory('${dir.path}/audit').createSync();
    File('${dir.path}/audit/2026-12-09.jsonl').writeAsStringSync([
      jsonEncode({'ts': 1, 'via': 'send', 'who': 'term', 'kind': ['cargo test'], 'text': 'cargo test', 'decision': 'denied'}),
      jsonEncode({'ts': 2, 'via': 'send', 'who': 'term', 'never': 'delete', 'text': 'rm -rf /', 'decision': 'denied'}),
      'not json',
    ].map((l) => '$l\n').join());
    var v = await s.load();
    expect(v.recent.map((l) => l.text), ['rm -rf /', 'cargo test'], reason: 'newest first');
    await expectLater(s.set('ls', open: true), throwsStateError);
    v = await s.set('cargo test', open: true);
    v = await s.set('read-only', open: true);
    expect(v.open.map((o) => o.kind), ['cargo test', 'read-only']);
    final saved = jsonDecode(File('${dir.path}/trust.json').readAsStringSync()) as Map;
    expect((saved['version'], (saved['open'] as List).first['device']), (1, '250068177'));
    if (!Platform.isWindows) {
      expect(File('${dir.path}/trust.json').statSync().modeString(), 'rw-------');
    }
    v = await s.set('cargo test', open: false);
    expect(v.open.map((o) => o.kind), ['read-only']);
    final decided = v.recent.where((l) => l.via == 'trust').map((l) => '${l.decision} ${l.kinds.join()} ${l.who}').toList();
    expect(decided, ['closed cargo test person', 'opened read-only person', 'opened cargo test person']);
    dir.deleteSync(recursive: true);
  });

  test('a literal kind needs its own line', () {
    const l = AuditLine(1, 'send', 'term', 'denied', kinds: ['lit:0123456789abcdef'], text: 'echo \$(date)');
    expect(mayOpen('lit:0123456789abcdef', [l], text: 'echo \$(date)'), isTrue);
    expect(mayOpen('lit:0123456789abcdef', [l]), isFalse);
    expect(mayOpen('read-file', const []), isTrue);
    // A question that said nothing of itself (Codex 0.172.0): its literal kind is every such question.
    const none = AuditLine(2, 'answer', 'term', 'refused', kinds: ['lit:e3b0c44298fc1c14'], text: '');
    expect(mayOpen('lit:e3b0c44298fc1c14', [none], text: ''), isFalse);
  });

  testWidgets('a device that does not answer counts 0 after 5 s', (tester) async {
    final a = _Fake(TrustView(seen: _allowed('touch', 5)));
    await tester.pumpWidget(wrap(TrustSettingsRow(sources: [a, _Silent()], onTap: () {})));
    await tester.pump(const Duration(seconds: 4));
    expect(find.byKey(const Key('trust-settings-count')), findsNothing);
    await tester.pump(const Duration(seconds: 2));
    expect(find.text('1'), findsOneWidget);
  });

  testWidgets('an app let through reads as Host using that app on that device; 收回 closes it', (tester) async {
    final f = _Fake(const TrustView(open: [
      TrustOpen('app:m1/claude-desktop'),
      TrustOpen('app:m1/antigravity-app'),
      TrustOpen('app:m1/grok-bot'),
      TrustOpen('app:m1/some-app'),
      TrustOpen('app:zz9/claude-desktop'),
    ]));
    await tester.pumpWidget(wrap(TrustPage(source: f, deviceNameOf: (id) => id == 'm1' ? 'mini' : null)));
    await tester.pumpAndSettle();
    expect(find.text('让 Host 用 mini 上的 Claude'), findsOneWidget);
    expect(find.text('让 Host 用 mini 上的 Antigravity'), findsOneWidget);
    expect(find.text('让 Host 用 mini 上的 Grok Bot'), findsOneWidget);
    expect(find.text('让 Host 用 mini 上的 some-app'), findsOneWidget, reason: 'an app not known here: its id');
    expect(find.text('让 Host 用 zz9 上的 Claude'), findsOneWidget, reason: 'a device not known here: its id');
    await tester.tap(find.descendant(of: find.byKey(const Key('trust-open-app:m1/grok-bot')), matching: find.text('收回')));
    await tester.pumpAndSettle();
    expect(f.asked, ['app:m1/grok-bot false']);
    expect(find.text('让 Host 用 mini 上的 Grok Bot'), findsNothing);
    // No names at all: ids.
    await tester.pumpWidget(wrap(TrustPage(key: const Key('second'), source: _Fake(const TrustView(open: [TrustOpen('app:m1/grok-bot')])))));
    await tester.pumpAndSettle();
    expect(find.text('让 Host 用 m1 上的 Grok Bot'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('a line that says nothing of what was asked has no 放开', (tester) async {
    final f = _Fake(const TrustView(open: [], recent: [AuditLine(1, 'answer', 'term', 'refused', kinds: ['lit:e3b0c44298fc1c14'], caller: 'host', target: 'cx')]));
    await tester.pumpWidget(wrap(TrustPage(source: f)));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.byKey(const Key('trust-line-0')), 100);
    expect(find.descendant(of: find.byKey(const Key('trust-line-0')), matching: find.byType(TextButton)), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('the page: the 4 classes switch, what is open closes, a line opens its kind, never has no button', (tester) async {
    final f = _Fake(const TrustView(open: [TrustOpen('cargo test')], recent: [
      AuditLine(3, 'send', 'term', 'denied', kinds: ['lit:0123456789abcdef'], text: 'echo \$(date)', caller: 'host', target: 'sh'),
      AuditLine(2, 'send', 'term', 'denied', never: 'delete', text: 'rm -rf /', caller: 'host'),
      AuditLine(1, 'send', 'term', 'allowed_once', kinds: ['touch'], text: 'touch x', caller: 'host', said: null),
    ]));
    await tester.pumpWidget(wrap(TrustPage(source: f)));
    await tester.pumpAndSettle();
    expect(find.text('放行 · mac'), findsOneWidget);
    await tester.tap(find.byKey(const Key('trust-builtin-read-only')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('收回'));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.byKey(const Key('trust-open-from-0-lit:0123456789abcdef')), 100);
    await tester.tap(find.byKey(const Key('trust-open-from-0-lit:0123456789abcdef')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('trust-line-1')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('trust-line-1')), matching: find.byType(TextButton)), findsNothing, reason: 'always asked');
    expect(f.asked, ['read-only true', 'cargo test false', 'lit:0123456789abcdef true echo \$(date)']);
    expect(tester.takeException(), isNull);
  });
}
