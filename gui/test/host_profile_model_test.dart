import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_profile_model.dart';

Map<String, dynamic> tense({num? usd = 41.3, num? drops = 0}) => {
      'days': 1, 'up_pct': 98, 'drops': drops, 'drops_back': 0, 'work_min': 414, 'busy_min': 228, 'sent_pct': 77,
      'usd': usd, 'partial': false, 'fee_usd': 6.5, 'fill': 6.4, 'device_fill': 9.0, //
    };

void main() {
  test('null stays null, 0 stays 0, no total is null', () {
    final p = HostProfile.fromJson({
      'name': 'Taichi Mori', 'named': true, 'since': null, 'day': null, 'version': null, 'avatar': null,
      'avatar_problem': null, 'ledger': true, 'at': 5, 'today': tense(usd: null, drops: 0), 'period': null,
      'total': null, 'recent': [], //
    });
    expect(p.today.usd, isNull);
    expect(p.today.drops, 0);
    expect(p.today.fill, 6.4);
    expect(p.total, isNull);
    expect(p.period, isNull);
    expect(p.since, isNull);
    expect(p.day, isNull);
    expect(p.version, isNull);
    expect(p.avatarTag, isNull);
  });

  test('cells read as the CLI prints them', () {
    final t = HostTense.fromJson(tense())!;
    expect(hostCell('出勤', t, today: true), '在岗 98%');
    expect(hostCell('出勤', t, today: false), '1 天 98%');
    expect(hostCell('掉线', t, today: true), '0');
    expect(hostCell('工时', t, today: true), '6.9h');
    expect(hostCell('工作量', t, today: true), '≈\$41.3');
    expect(hostCell('工资', t, today: true), '\$6.5');
    expect(hostCell('用满率', t, today: true), '6.4 倍');
    expect(hostCell('整台设备', t, today: true), '9.0 倍');
    final none = HostTense.fromJson(tense(usd: null))!;
    expect(hostCell('工作量', none, today: true), '—');
    final drops = HostTense.fromJson({...tense(), 'drops': 3, 'drops_back': 1})!;
    expect(hostCell('掉线', drops, today: false), '3（自己回来 1）');
    expect(hostMoney(182.0), '182');
    expect(hostMoney(25.84), '25.8');
  });

  test('soul: the day it changed, the last change, the weeks around it', () {
    final p = HostProfile.fromJson({
      'name': 'H', 'ledger': true, 'at': 5, 'today': tense(),
      'recent': [{'date': '2026-12-06', 'soul': '话少 2→4'}, {'date': '2026-12-05'}],
      'soul_last': {'date': '2026-12-06', 'words': '话少 3→4'},
      'soul_compare': {'date': '2026-12-06', 'missing': 4, 'before': {'days': 5, 'work_h': 1.0, 'fill': 5.0, 'asks': 2}, 'after': {'days': 0, 'work_h': null, 'fill': null, 'asks': 0}},
    });
    expect([for (final d in p.recent) d.soul], ['话少 2→4', null]);
    expect((p.soulLast?.date, p.soulLast?.words), ('2026-12-06', '话少 3→4'));
    final c = p.soulCompare!;
    expect((c.date, c.missing, c.before.workH, c.before.asks, c.after.workH, c.after.days), ('2026-12-06', 4, 1.0, 2, null, 0));
    final none = HostProfile.fromJson({'name': 'H'});
    expect((none.soulLast, none.soulCompare), (null, null));
  });

  test('errors in words', () {
    expect(hostProfileProblem('component_off'), '这台设备的 Host 没打开');
    expect(hostProfileProblem('old version'), '那台设备的 rApp 版本太旧，升级后才看得到档案');
    expect(hostProfileProblem('offline'), '那台设备不在线');
  });

  test('the avatar comes once; asked again within 10 minutes only by load', () async {
    final asked = <String?>[];
    var now = DateTime(2026, 12, 10, 10);
    final profiles = HostProfiles((id, tag) async {
      asked.add(tag);
      return {
        'name': 'T', 'ledger': false, 'at': 1, 'today': tense(),
        'avatar': {'tag': 'a1', 'mime': 'image/png', if (tag != 'a1') 'data': 'AQID'},
      };
    }, clock: () => now);
    profiles.touch('d');
    await pumpEventQueue();
    expect(profiles.avatarOf('d'), [1, 2, 3]);
    profiles.touch('d');
    await pumpEventQueue();
    expect(asked, [null]);
    now = now.add(const Duration(minutes: 11));
    profiles.touch('d');
    await pumpEventQueue();
    expect(asked, [null, 'a1']);
    expect(profiles.avatarOf('d'), [1, 2, 3]);
    await profiles.load('d');
    expect(asked.length, 3);
  });

  test('the call: none unwritten, any loaded profile that has one', () async {
    final calls = {'a': null, 'b': '', 'c': '峻哥'};
    final profiles = HostProfiles((id, tag) async => {'name': 'Host', 'call': ?calls[id]});
    expect(profiles.anyCall, isNull);
    await profiles.load('a');
    await profiles.load('b');
    expect(profiles.profileOf('a')!.call, isNull);
    expect(profiles.anyCall, isNull);
    await profiles.load('c');
    expect(profiles.anyCall, '峻哥');
  });

  test('a failed ask keeps its words', () async {
    final profiles = HostProfiles((id, tag) async => throw Exception('x'));
    await profiles.load('d');
    expect(profiles.problemOf('d'), isNotNull);
    expect(profiles.profileOf('d'), isNull);
  });
}
