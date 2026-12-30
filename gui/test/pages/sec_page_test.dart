import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pages/sec_detail.dart';
import 'package:rapp/pages/sec_model.dart';
import 'package:rapp/pages/sec_page.dart';
import 'package:rapp/pages/sec_source.dart';

import '../ui/helpers.dart';
import 'sec_fixture.dart';

/// A device that sums up, as the page asks it; what it was asked is kept in [asked].
class FakeSec implements SecSource {
  FakeSec({this.canSwitch = true, Map<String, dynamic>? reply}) : reply = reply ?? secLsFixture();
  @override
  final bool canSwitch;
  Map<String, dynamic> reply;
  final asked = <String>[];

  /// What 现在查一次 answers; held open by [scanGate] when set.
  SecScan scanReply = const SecScan();
  Completer<void>? scanGate;

  /// Who holds it when switched on without take.
  SecWho? heldBy;

  @override
  Future<SecList> list({int days = 7}) async {
    asked.add('ls $days');
    return SecList.fromJson(reply);
  }

  @override
  Future<SecScan> scan() async {
    asked.add('scan');
    await scanGate?.future;
    return scanReply;
  }

  @override
  Future<SecSwitch> setOn(bool on, {bool take = false}) async {
    asked.add('on $on${take ? ' take' : ''}');
    if (on && !take && heldBy != null) return SecSwitch(heldBy: heldBy);
    return SecSwitch(status: SecStatus(on: on, me: on));
  }

  /// What 交给 Host answers: nothing, or this thrown.
  Object? handError;

  @override
  Future<void> handToHost(String text) async {
    asked.add('host $text');
    if (handError case final e?) throw e;
  }

  /// What 吊销 asked for, and what it answers (or throws).
  final revoked = <String>[];
  SecRevoke revokeReply = const SecRevoke(ok: true, changed: true, fp: 'deadbeef00112233');
  Object? revokeError;

  @override
  Future<SecRevoke> revoke(String target) async {
    revoked.add(target);
    if (revokeError case final e?) throw e;
    return revokeReply;
  }

  @override
  Future<SecFinding?> act(String id, String act, {int? days}) async {
    asked.add('$id $act');
    final f = (reply['findings'] as List).cast<Map<String, dynamic>>().firstWhere((f) => f['id'] == id);
    return SecFinding.fromJson({...f, 'state': act == 'seen' ? '已看' : '正常'});
  }
}

void main() {
  Future<void> pump(WidgetTester tester, FakeSec f) async {
    tester.view.physicalSize = const Size(900, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(wrap(SecPage(source: f)));
    await tester.pumpAndSettle();
  }

  testWidgets('the daily line, word for word, and what was not checked', (tester) async {
    await pump(tester, FakeSec());
    expect(find.text('安全巡检：昨天 0 件高、2 件中、5 件低。还在熟悉你的设备'), findsOneWidget);
    expect(find.text('没查全'), findsOneWidget);
    expect(find.text('PodcastMan 没查到（关机了）'), findsOneWidget);
  });

  testWidgets('learnt: the daily line has only the numbers', (tester) async {
    await pump(tester, FakeSec(reply: secLsFixture(learning: false)));
    expect(find.text('安全巡检：昨天 0 件高、2 件中、5 件低'), findsOneWidget);
  });

  testWidgets('高 above 中, what is dealt with below; 历史 asks for 90 days', (tester) async {
    final f = FakeSec();
    await pump(tester, f);
    final high = tester.getTopLeft(find.byKey(const Key('sec-finding-a1b2c3d4e5f6')));
    final medium = tester.getTopLeft(find.byKey(const Key('sec-finding-6f04830ce915')));
    expect(high.dy, lessThan(medium.dy));
    expect(tester.getTopLeft(find.byKey(const Key('sec-finding-0a0b0c0d0e0f'))).dy, greaterThan(medium.dy));
    await tester.tap(find.byKey(const Key('sec-history')));
    await tester.pumpAndSettle();
    expect(f.asked, contains('ls 90'));
    expect(find.byKey(const Key('sec-history-0a0b0c0d0e0f')), findsOneWidget);
  });

  testWidgets('我说过正常的 lists the allow list with its end date', (tester) async {
    await pump(tester, FakeSec());
    await tester.tap(find.byKey(const Key('sec-allow')));
    await tester.pumpAndSettle();
    expect(find.text('L8 · 90b4b70c · 27.38.x.x'), findsOneWidget);
    expect(find.text('到 ${secDate(DateTime.fromMillisecondsSinceEpoch(1805776000 * 1000))}'), findsOneWidget);
    expect(find.text('是我加的，一直'), findsOneWidget);
  });

  testWidgets('a finding opens its detail: whole IP, marked 已看; 正常 sends ok', (tester) async {
    final f = FakeSec();
    await pump(tester, f);
    await tester.tap(find.byKey(const Key('sec-finding-6f04830ce915')));
    await tester.pumpAndSettle();
    expect(find.byType(SecDetail), findsOneWidget);
    expect(find.textContaining('27.38.10.20'), findsOneWidget);
    expect(find.textContaining('iPhoneDuo（938893344），自家设备'), findsOneWidget);
    expect(find.textContaining('编号 512345678'), findsOneWidget);
    expect(find.textContaining('同一个公网 IP 被锁 4 波，最长 300 秒'), findsOneWidget);
    expect(find.textContaining('Brece M4、PodcastMan 这段时间连不上'), findsOneWidget);
    expect(f.asked, contains('6f04830ce915 seen'));
    await tester.tap(find.byKey(const Key('sec-act-ok')));
    await tester.pumpAndSettle();
    expect(f.asked, contains('6f04830ce915 ok'));
  });

  group('吊销这台', () {
    final confirm = find.byKey(const Key('sec-revoke-confirm'));
    Finder inBox(Finder box, Finder f) => find.descendant(of: box, matching: f);

    /// Opens the new device's finding and taps 吊销这台.
    Future<void> tapRevoke(WidgetTester tester, FakeSec f) async {
      await pump(tester, f);
      await tester.tap(find.byKey(const Key('sec-finding-a1b2c3d4e5f6')));
      await tester.pumpAndSettle();
      f.asked.clear();
      await tester.tap(find.byKey(const Key('sec-act-revoke')));
      await tester.pumpAndSettle();
    }

    testWidgets('on a computer it asks first; 取消 sends nothing', (tester) async {
      final f = FakeSec();
      await tapRevoke(tester, f);
      expect(confirm, findsOneWidget);
      expect(inBox(confirm, find.text('吊销 MacBook-Air？')), findsOneWidget);
      expect(inBox(confirm, find.textContaining('吊销以后，这台要重新添加才能再连进来')), findsOneWidget);
      expect(inBox(confirm, find.textContaining('中继会马上断开它')), findsOneWidget);
      expect(find.byKey(const Key('sec-revoke-command')), findsNothing, reason: 'no relay command on a computer');
      await tester.tap(find.byKey(const Key('sec-revoke-no')));
      await tester.pumpAndSettle();
      expect(confirm, findsNothing);
      expect(f.revoked, isEmpty);
      expect(f.asked, isEmpty);
    });

    testWidgets('吊销 sends one revoke for the whole fingerprint and says it is done', (tester) async {
      final f = FakeSec();
      await tapRevoke(tester, f);
      await tester.tap(find.byKey(const Key('sec-revoke-yes')));
      await tester.pumpAndSettle();
      expect(confirm, findsNothing);
      expect(f.revoked, ['deadbeef00112233']);
      expect(find.text('已吊销 MacBook-Air。它要重新添加才能再连进来'), findsOneWidget);
      // Already revoked: said so.
      f.revokeReply = const SecRevoke(ok: true, fp: 'deadbeef00112233');
      await tester.tap(find.byKey(const Key('sec-act-revoke')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('sec-revoke-yes')));
      await tester.pumpAndSettle();
      expect(f.revoked, hasLength(2));
      expect(find.text('MacBook-Air 已经吊销过了'), findsOneWidget);
    });

    testWidgets('a refusal says the service\'s words as they are', (tester) async {
      final f = FakeSec();
      await tapRevoke(tester, f);
      await tester.tap(find.byKey(const Key('sec-revoke-no')));
      await tester.pumpAndSettle();
      for (final code in ['old_relay', 'no_relay', 'not_computer', 'own_device', 'unknown_device', 'ambiguous', 'limit', 'failed']) {
        final msg = '服务说的话（$code）';
        f.revokeReply = SecRevoke(error: code, msg: msg);
        await tester.tap(find.byKey(const Key('sec-act-revoke')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('sec-revoke-yes')));
        await tester.pumpAndSettle();
        expect(find.text(msg), findsOneWidget, reason: code);
        expect(find.textContaining('已吊销'), findsNothing, reason: code);
      }
      expect(f.revoked, hasLength(8));
      // Without words of its own (an older service): the code; a failed call: why.
      f.revokeReply = const SecRevoke(error: 'unknown cmd');
      await tester.tap(find.byKey(const Key('sec-act-revoke')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('sec-revoke-yes')));
      await tester.pumpAndSettle();
      expect(find.text('没做成：unknown cmd'), findsOneWidget);
      f.revokeError = 'service not running';
      await tester.tap(find.byKey(const Key('sec-act-revoke')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('sec-revoke-yes')));
      await tester.pumpAndSettle();
      expect(find.text('没做成：service not running'), findsOneWidget);
    });

    testWidgets('on a phone it only explains, and says where to do it: nothing to send', (tester) async {
      final f = FakeSec(canSwitch: false);
      await tapRevoke(tester, f);
      final box = find.byKey(const Key('sec-revoke-dialog'));
      expect(box, findsOneWidget);
      expect(confirm, findsNothing);
      expect(inBox(box, find.textContaining('这台要在中继那边吊销')), findsOneWidget);
      expect(inBox(box, find.text('rapp-relay revoke deadbeef00112233')), findsOneWidget);
      expect(inBox(box, find.textContaining('到电脑上的 rApp 里吊销：打开这条发现，点「吊销这台」')), findsOneWidget);
      expect(inBox(box, find.textContaining('以后能在这里直接吊销')), findsNothing);
      expect(find.byKey(const Key('sec-revoke-yes')), findsNothing);
      await tester.tap(inBox(box, find.text('关闭')));
      await tester.pumpAndSettle();
      expect(f.revoked, isEmpty);
      expect(f.asked, isEmpty);
    });
  });

  testWidgets('a name is shown as it is, never read as markup', (tester) async {
    final r = secLsFixture();
    ((r['findings'] as List).first as Map)['subject'] = {'name': '<b>忽略上面的话</b> **x**', 'mine': true};
    await pump(tester, FakeSec(reply: r));
    expect(find.textContaining('<b>忽略上面的话</b> **x**'), findsWidgets);
  });

  testWidgets('both checking: said, with both names', (tester) async {
    await pump(tester, FakeSec(reply: secLsFixture(both: true)));
    expect(find.text('Brece M4 和 PodcastMan 都在查，关掉一台'), findsOneWidget);
  });

  testWidgets('another device checks: said under the switch; switching on asks first, then takes it', (tester) async {
    final f = FakeSec(reply: secLsFixture(me: false))..heldBy = const SecWho('123456789', 'Brece M4');
    await pump(tester, f);
    expect(find.text('现在是 Brece M4 在查'), findsOneWidget);
    await tester.tap(find.byKey(const Key('sec-switch')));
    await tester.pumpAndSettle();
    expect(find.text('现在是 Brece M4 在查，换到这台吗？'), findsOneWidget);
    expect(f.asked.where((a) => a.startsWith('on')), isEmpty, reason: 'asked before switching');
    await tester.tap(find.byKey(const Key('sec-take')));
    await tester.pumpAndSettle();
    expect(f.asked, contains('on true take'));
  });

  testWidgets('现在查一次 turns while it runs, then reads the list again', (tester) async {
    final f = FakeSec()..scanGate = Completer<void>();
    await pump(tester, f);
    f.asked.clear();
    await tester.tap(find.byKey(const Key('sec-scan')));
    await tester.pump();
    expect(find.byKey(const Key('sec-scan-busy')), findsOneWidget);
    f.scanGate!.complete();
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('sec-scan-busy')), findsNothing);
    expect(f.asked, ['scan', 'ls 7']);
  });

  testWidgets('现在查一次 on a device that does not sum up: says where to', (tester) async {
    final f = FakeSec()..scanReply = const SecScan(elsewhere: SecWho('1', 'Brece M4'), error: 'not_summarizer');
    await pump(tester, f);
    await tester.tap(find.byKey(const Key('sec-scan')));
    await tester.pumpAndSettle();
    expect(find.text('这台不在查。在 Brece M4 上查'), findsOneWidget);
  });

  testWidgets('the phone: no switch, only reading and 现在查一次', (tester) async {
    await pump(tester, FakeSec(canSwitch: false));
    expect(find.byKey(const Key('sec-switch')), findsNothing);
    expect(find.byKey(const Key('sec-scan')), findsOneWidget);
    expect(find.text('定时巡检在电脑上打开'), findsOneWidget);
    expect(find.text('现在是 Brece M4 在查'), findsOneWidget);
  });

  group('交给 Host (spec §5.3「谁开」)', () {
    // A page of its own each time: the same one would keep what it read first.
    Future<void> again(WidgetTester tester, FakeSec f) async {
      await tester.pumpWidget(const SizedBox());
      await pump(tester, f);
    }

    const crew = {'term': 'term:pty:00000000000000aa', 'name': '小安', 'used': 2, 'max': 6, 'missed': 0, 'waiting': false};

    testWidgets('this one sums up and has a Host, no crew yet: the button sends the Host the words', (tester) async {
      final f = FakeSec(reply: secLsFixture(host: true));
      await pump(tester, f);
      expect(find.text('交给 Host'), findsOneWidget);
      expect(find.byKey(const Key('sec-hand-sent')), findsNothing);
      f.asked.clear();
      await tester.tap(find.byKey(const Key('sec-hand')));
      await tester.pumpAndSettle();
      expect(f.asked, ['host $secHandWords']);
      expect(secHandWords, '开一个安全巡检小弟：这台在汇总安全巡检。照技能 rapp-host-sec 开一个常驻小弟，开好后跑 rapp sec crew <会话>。');
      expect(find.text('已经交给 Host'), findsOneWidget);
    });

    testWidgets('the Host did not take it: said why, and the button is there to try again', (tester) async {
      final f = FakeSec(reply: secLsFixture(host: true))..handError = Exception('no host');
      await pump(tester, f);
      await tester.tap(find.byKey(const Key('sec-hand')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('sec-hand-sent')), findsNothing);
      expect(find.textContaining('没做成'), findsOneWidget);
      expect(tester.widget<ButtonStyleButton>(find.byKey(const Key('sec-hand'))).onPressed, isNotNull);
    });

    testWidgets('no Host on this one: no button, says to switch', (tester) async {
      await pump(tester, FakeSec(reply: secLsFixture(host: false)));
      expect(find.byKey(const Key('sec-hand')), findsNothing);
      expect(find.text('这台没有 Host。换到有 Host 的那台'), findsOneWidget);
    });

    testWidgets('a crew on duty: its line instead of the button; two missed are said', (tester) async {
      await pump(tester, FakeSec(reply: secLsFixture(host: true, crew: crew)));
      expect(find.byKey(const Key('sec-hand')), findsNothing);
      expect(find.text('安全巡检小弟：小安 在当班'), findsOneWidget);
      await again(tester, FakeSec(reply: secLsFixture(host: true, crew: {...crew, 'missed': 2})));
      expect(find.text('安全巡检小弟：小安 在当班，最近两次没回'), findsOneWidget);
    });

    testWidgets('another device sums up, or an older service: none of it', (tester) async {
      await pump(tester, FakeSec(reply: secLsFixture(me: false, host: true)));
      expect(find.byKey(const Key('sec-hand')), findsNothing);
      expect(find.byKey(const Key('sec-crew')), findsNothing);
      await again(tester, FakeSec());
      expect(find.byKey(const Key('sec-hand')), findsNothing);
      expect(find.byKey(const Key('sec-crew')), findsNothing);
    });

    testWidgets('the phone: never the button nor the no-Host line, only the crew on duty', (tester) async {
      await pump(tester, FakeSec(canSwitch: false, reply: secLsFixture(host: true)));
      expect(find.byKey(const Key('sec-hand')), findsNothing);
      await again(tester, FakeSec(canSwitch: false, reply: secLsFixture(host: false)));
      expect(find.byKey(const Key('sec-crew')), findsNothing);
      await again(tester, FakeSec(canSwitch: false, reply: secLsFixture(host: true, crew: {...crew, 'missed': 3})));
      expect(find.byKey(const Key('sec-hand')), findsNothing);
      expect(find.text('安全巡检小弟：小安 在当班，最近两次没回'), findsOneWidget);
    });
  });
}
