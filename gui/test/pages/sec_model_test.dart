import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pages/sec_model.dart';

import 'sec_fixture.dart';

void main() {
  test('a sec_ls reply reads into findings, the allow list and the status', () {
    final l = SecList.fromJson(secLsFixture(both: true));
    expect(l.findings.map((f) => f.id), ['6f04830ce915', 'a1b2c3d4e5f6', '0a0b0c0d0e0f']);
    final f = l.findings.first;
    expect(f.rule, ['L1', 'L2']);
    expect((f.level, f.hint, f.target, f.count, f.state, f.scope, f.segs), ('中', '多半是设置错了', '512345678', 47, '新', '27.38.x.x', 1));
    expect((f.subject.id, f.subject.name, f.subject.fp8, f.subject.mine, f.subject.revokeKey),
        ('938893344', 'iPhoneDuo', '93889334', true, '93889334aabbccdd'));
    expect((f.from!.ip, f.from!.ip2, f.from!.seen), ('27.38.10.20', '27.38.x.x', true));
    expect(f.first, DateTime.utc(2026, 12, 28, 6, 12).toLocal());
    expect(f.first!.isUtc, isFalse, reason: 'shown in local time');
    expect((f.effect!.byIp, f.effect!.waves, f.effect!.maxSecs), (true, 4, 300));
    expect(f.effect!.hit.map((h) => h.name), ['Brece M4', 'PodcastMan']);
    expect(f.evidence.single.n, 47);
    expect(f.actions, ['正常', '30 天别报', '吊销这台']);
    expect(f.open, isTrue);
    expect(l.findings.last.open, isFalse);
    expect(l.findings.last.quietUntil, DateTime.utc(2027, 1, 26).toLocal());

    expect([for (final a in l.allow) (a.rule, a.fp8, a.scope, a.mine)], [('L8', '90b4b70c', '27.38.x.x', false), ('*', 'deadbeef', null, true)]);
    expect(l.allow.first.until, DateTime.fromMillisecondsSinceEpoch(1805776000 * 1000));
    expect(l.allow.last.until, isNull, reason: '是我加的 holds for good');

    final s = l.status;
    expect((s.on, s.me, s.summarizer!.device, s.summarizer!.name, s.elsewhere), (true, true, '123456789', 'Brece M4', false));
    expect(s.both, ['Brece M4', 'PodcastMan']);
    expect(s.last['digest'], '2026-12-30T01:00:00Z');
    expect(s.coverage, ['PodcastMan 没查到（关机了）']);
    expect((s.yesterday!.high, s.yesterday!.medium, s.yesterday!.low), (0, 2, 5));
    expect((s.open!.high, s.open!.total), (1, 2));
    expect(s.learning, isTrue);
  });

  test('the crew on duty and whether this one has a Host (sec_status, third round)', () {
    final old = SecList.fromJson(secLsFixture()).status;
    expect((old.host, old.crew), (null, null), reason: 'an older service says neither');
    final none = SecList.fromJson(secLsFixture(host: true)).status;
    expect((none.host, none.crew), (true, null));
    final s = SecList.fromJson(secLsFixture(
        host: true,
        crew: {'term': 'term:pty:00000000000000aa', 'name': '小安', 'used': 2, 'max': 6, 'missed': 1, 'waiting': true})).status;
    final c = s.crew!;
    expect((c.term, c.name, c.used, c.max, c.missed, c.waiting), ('term:pty:00000000000000aa', '小安', 2, 6, 1, true));
    expect(c.missedTwice, isFalse);
    final odd = SecStatus.fromJson({
      'host': 'yes',
      'crew': {'name': 7, 'used': 'x', 'waiting': 3, 'missed': 2},
    });
    expect(odd.host, isNull, reason: 'not a bool: not said');
    expect((odd.crew!.name, odd.crew!.used, odd.crew!.max, odd.crew!.waiting, odd.crew!.missedTwice), ('', 0, 0, true, true));
    expect(SecStatus.fromJson({'crew': 'x'}).crew, isNull);
  });

  test('missing or odd fields read as empty, never a failure', () {
    final l = SecList.fromJson({
      'findings': [
        {'id': 'x'},
        {'title': 'no id: not a finding'},
        'junk',
        {'id': 'y', 'rule': 'L3', 'count': 'many', 'first': 'yesterday', 'subject': 'who', 'from': {}, 'effect': 3, 'actions': [1, '正常']},
      ],
      'allow': ['junk', {}],
    });
    expect(l.findings.map((f) => f.id), ['x', 'y']);
    final x = l.findings.first;
    expect((x.level, x.title, x.count, x.state, x.first, x.from, x.effect, x.subject.name, x.subject.mine), ('', '', 0, '新', null, null, null, null, false));
    final y = l.findings.last;
    expect((y.count, y.first, y.from, y.effect), (0, null, null, null));
    expect(y.rule, ['L3']);
    expect(y.actions, ['正常']);
    expect(l.allow.single.why, 'ok');
    expect((l.status.on, l.status.summarizer, l.status.yesterday, l.status.learning), (false, null, null, false));
    expect(l.status.both, isEmpty);
    expect(SecList.fromJson(null).findings, isEmpty);
    expect(SecStatus.fromJson({'summarizer': null}).summarizer, isNull);
  });

  test('open ones first, then 高 中 低, then the latest', () {
    SecFinding f(String id, String level, String state, int day) =>
        SecFinding(id: id, level: level, state: state, last: DateTime(2026, 12, day));
    final out = secOrdered([f('a', secLow, secNew, 29), f('b', secHigh, secNormal, 29), f('c', secMedium, secSeen, 28), f('d', secHigh, secNew, 27), f('e', secMedium, secNew, 29)]);
    expect(out.map((x) => x.id), ['d', 'e', 'c', 'a', 'b']);
  });

  test('each button names what it asks', () {
    expect(['正常', '30 天别报', '是我加的', '吊销这台', '稍后再说', '别的'].map(secActOf), ['ok', 'quiet', 'mine', 'revoke', 'seen', null]);
  });

  test('a scan: the report, or why it did not run', () {
    final ran = SecScan.fromJson({'ok': true, 'report': {'findings': secLsFixture()['findings'], 'coverage': ['中继还没升级']}, 'status': secLsFixture()['status']});
    expect((ran.findings.length, ran.status!.me, ran.elsewhere, ran.busy, ran.error), (3, true, null, false, null));
    expect(ran.coverage, ['中继还没升级']);
    final away = SecScan.fromJson({'ok': false, 'error': 'not_summarizer', 'summarizer': {'device': '1', 'name': 'Brece M4'}});
    expect((away.elsewhere!.name, away.error), ('Brece M4', 'not_summarizer'));
    expect(SecScan.fromJson({'ok': false, 'error': 'busy'}).busy, isTrue);
    expect(SecScan.fromJson({'ok': false, 'error': 'relay unreachable'}).error, 'relay unreachable');
  });

  test('switching on: the status, or who holds it', () {
    final held = SecSwitch.fromJson({'ok': false, 'error': 'held', 'summarizer': {'device': '2', 'name': 'PodcastMan'}});
    expect((held.status, held.heldBy!.name), (null, 'PodcastMan'));
    final on = SecSwitch.fromJson({'ok': true, ...(secLsFixture()['status'] as Map<String, dynamic>)});
    expect((on.heldBy, on.status!.on, on.status!.me), (null, true, true));
  });

  test('sec_status says the relay\'s list of revoked devices; sec_revoke\'s answers', () {
    final s = SecStatus.fromJson({'revoked': ['deadbeef00112233', 7, '']});
    expect(s.revoked, ['deadbeef00112233']);
    expect(const SecStatus().revoked, isEmpty, reason: 'an older service says none');
    final ok = SecRevoke.fromJson({'ok': true, 'changed': true, 'fp': 'deadbeef00112233', 'msg': '已吊销'});
    expect((ok.ok, ok.changed, ok.fp, ok.error), (true, true, 'deadbeef00112233', null));
    final no = SecRevoke.fromJson({'ok': false, 'error': 'own_device', 'msg': '这是本机，不能吊销自己'});
    expect((no.ok, no.changed, no.error, no.msg), (false, false, 'own_device', '这是本机，不能吊销自己'));
  });
}
