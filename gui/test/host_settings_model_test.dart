import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/host_settings_model.dart';
import 'package:rapp/host_soul.dart';
import 'package:rapp/ui/components_page.dart';

class _Comps extends ChangeNotifier implements ComponentsSource {
  _Comps({this.fail = false});
  final bool fail;
  final sets = <Map<String, dynamic>>[];
  @override
  String get deviceName => 'd';
  @override
  String? get deviceId => 'd';
  @override
  List<ComponentItem>? get items => null;
  @override
  bool get old => false;
  @override
  bool get offline => false;
  @override
  Future<void> refresh() async {}
  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    sets.add({'component': component, 'config': config, 'rev': rev});
    if (fail) throw Exception('设备不在');
    return ComponentSet(ComponentItem(id: component, name: 'Host', config: config, rev: (rev ?? 0) + 1));
  }
}

HostSettingsDraft draft({Map? host, Map? comp}) => HostSettingsDraft(
    comp ?? {'dir': '/h', 'start': ['claude'], 'name': 'Host', 'patrol': true}, 3,
    host ?? {'every_minutes': 15, 'report': {'bad': true, 'recovered': true, 'status': true, 'decide': true, 'daily': true},
      'watch': ['STATUS.md'], 'profile': {'name': 'H', 'call': '峻哥'}},
    'r1');

void main() {
  group('定时任务', () {
    test('a schedule in words', () {
      expect(cronWhen({'kind': 'cron', 'expr': '0 9 * * *'}), '每天 09:00');
      expect(cronWhen({'kind': 'cron', 'expr': '30 18 * * 1-5'}), '工作日 18:30');
      expect(cronWhen({'kind': 'cron', 'expr': '0 10 * * sat,sun'}), '周末 10:00');
      expect(cronWhen({'kind': 'cron', 'expr': '0 9,21 * * 1'}), '每周一 09:00、21:00');
      expect(cronWhen({'kind': 'cron', 'expr': '0 9 * * 7'}), '每周日 09:00');
      expect(cronWhen({'kind': 'cron', 'expr': '0 9 * * *', 'tz': '+09:00'}), '每天 09:00（UTC+9）');
      expect(cronWhen({'kind': 'cron', 'expr': '*/5 * * * *'}), 'cron */5 * * * *');
      expect(cronWhen({'kind': 'cron', 'expr': '0 9 1 * *'}), 'cron 0 9 1 * *');
      expect(cronWhen({'kind': 'every', 'every': '30m'}), '每 30 分钟');
      expect(cronWhen({'kind': 'every', 'every': '120m'}), '每 2 小时');
      expect(cronWhen({'kind': 'every', 'every': '1d'}), '每天一次');
      expect(cronWhen({'kind': 'at', 'at': '2026-12-12T15:00'}), '12 月 12 日 15:00 一次');
      expect(cronWhen({'kind': 'zq'}), '—');
    });

    test('a job: what it does, who added it, how it went, what put sends', () {
      final j = CronJob({
        'id': 'b',
        'schedule': {'kind': 'every', 'every': '1h'},
        'payload': {'kind': 'command', 'argv': ['make', 'backup']},
        'createdBy': 'host',
        'approval': 'pending',
        'sig': 's1',
        'when': '每 1 小时',
        'state': {'lastRunStatus': 'error'},
      });
      expect((j.what, j.note, j.pending, j.sig), ('跑 make backup', 'Host 加的 · 上次出错了', true, 's1'));
      expect(j.definition.keys.toSet(), {'id', 'schedule', 'payload', 'createdBy', 'approval'});
      final line = CronJob({'id': 's', 'enabled': false, 'schedule': {}, 'payload': {'kind': 'agentTurn', 'message': '看看'}});
      expect((line.what, line.note, line.approval, line.enabled), ('送话：看看', '你加的 · 还没跑过', null, false));
      // Odd types never throw.
      expect(CronJob({'id': 3, 'payload': 'x', 'schedule': 1, 'state': []}).what, '送话：');
    });

    test('an older service says nothing of jobs: none to change', () {
      final d = HostSettingsDraft({}, 1, null, null);
      expect(d.hasCron, isFalse);
      expect(d.cronJobs, isEmpty);
      expect(d.pending().cron, isNull);
      final bad = HostSettingsDraft({}, 1, null, null, cron: {'error': 'cron.json 第 3 行不对'});
      expect((bad.hasCron, bad.cronProblem), (false, 'cron.json 第 3 行不对'));
    });

    Map<String, dynamic> cron() => {
          'rev': 'c1',
          'jobs': [
            {'id': 'say', 'enabled': true, 'schedule': {'kind': 'every', 'every': '30m'}, 'payload': {'kind': 'agentTurn', 'message': '看看'}, 'state': {'lastRunStatus': 'ok'}},
          ],
        };

    test('edits count as changes, and undoing one is none', () {
      final d = HostSettingsDraft({}, 1, null, null, cron: cron());
      d.setCronEnabled('say', false);
      expect(d.changes, 1);
      d.setCronEnabled('say', true);
      expect(d.changes, 0);
      d.putCronJob({'id': 'x', 'schedule': {'kind': 'every', 'every': '1d'}, 'payload': {'kind': 'agentTurn', 'message': 'a'}});
      d.removeCronJob('say');
      expect(d.changes, 2);
      final p = d.pending().cron!;
      expect((p['act'], p['rev']), ('put', 'c1'));
      expect([for (final j in p['jobs'] as List) j['id']], ['x']);
      d.revert();
      expect(d.changes, 0);
      expect(d.cronJobs.map((j) => j.id), ['say']);
    });

    test('写入 puts the list; stale keeps the edit on the newest list', () async {
      final d = HostSettingsDraft({}, 1, null, null, cron: cron());
      d.setCronEnabled('say', false);
      final asked = <Map>[];
      final r = await writeDraft(d, comps: _Comps(), hostSet: (_) async => {}, hostCron: (b) async {
        asked.add(b);
        return {'ok': false, 'error': 'stale', 'rev': 'c2', 'jobs': [...cron()['jobs'] as List, {'id': 'new', 'schedule': {}, 'payload': {}}]};
      });
      expect(r, isNotNull);
      expect(asked.single['rev'], 'c1');
      expect(d.cronJobs.map((j) => j.id), ['say'], reason: 'the page still has its own list');
      expect(d.pending().cron!['rev'], 'c2');
      final ok = await writeDraft(d, comps: _Comps(), hostSet: (_) async => {}, hostCron: (b) async => {'ok': true, 'rev': 'c3', 'jobs': b['jobs']});
      expect(ok, isNull);
      expect(d.changes, 0);
      expect(d.pending().cron, isNull);
      d.setCronEnabled('say', true);
      expect(await writeDraft(d, comps: _Comps(), hostSet: (_) async => {}, hostCron: (_) async => {'ok': false, 'error': 'bad job'}),
          contains('定时任务没写成：bad job'));
      expect(d.changes, 1, reason: 'kept to try again');
    });
  });

  test('stops_place', () {
    expect(frequencyStops.place(15), (index: 2, custom: false));
    expect(frequencyStops.place(20), (index: 2, custom: true));
    expect(promptStops.place(4), (index: 0, custom: true));
    expect(promptStops.place(0).index, 4);
  });

  test('off_stop_value_survives_untouched', () {
    final d = draft(host: {'every_minutes': 20, 'report': {'daily': true}});
    expect(d.frequencyIndex, 2);
    expect(d.frequencyCustom, isTrue);
    d.report = (bad: true, recovered: true, status: true, decide: true, daily: false);
    final set = d.pending().hostSet!['set'] as Map;
    expect(set.keys, ['report']);
    expect(d.pending().component, isNull);
  });

  test('changes_counts_fields', () {
    final d = draft();
    d.frequencyIndex = 1;
    final r = d.report;
    d.report = (bad: r.bad, recovered: r.recovered, status: r.status, decide: r.decide, daily: !r.daily);
    expect(d.changes, 2);
    d.revert();
    expect(d.changes, 0);
    expect(d.pending().hostSet, isNull);
  });

  test('tool_of_and_switch', () {
    expect(toolOf(['claude', '--model', 'x']), 'claude');
    expect(toolOf(['/opt/bin/agy']), 'agy');
    expect(toolOf([r'C:\x\codex.exe']), 'codex');
    expect(toolOf([r'C:\x\Claude.EXE']), 'claude', reason: 'Windows names a program in any case');
    expect(toolOf(const []), '');
    expect(toolOf(['bash']), 'bash');
    expect(startFor('codex', ['claude']), ['codex']);
    expect(startFor('agy', ['claude']), ['agy', '--settings', agyDefaultSettings]);
    expect(startFor('claude', ['agy', '--settings', agyDefaultSettings]), ['claude']);
    expect(startFor('claude', ['agy', '--settings', '{"toolPermission":"strict"}']), isNull);
    expect(startFor('gemini', ['agy']), ['gemini']);
    expect(startFor('codex', ['claude', '--model', 'x']), isNull);
    expect(startFor('codex', ['/opt/bin/claude']), isNull, reason: 'a path the user wrote');
    for (final ok in ['gemini', 'qwen-code', 'kimi_2', 'cli.js', 'A1']) {
      expect(hostProgramOk(ok), isTrue, reason: ok);
    }
    for (final bad in ['', '-x', 'a b', 'x;y', r'$(x)', '/usr/bin/claude', '..', '.x', '名字', 'a' * 65]) {
      expect(hostProgramOk(bad), isFalse, reason: bad);
    }
  });

  test("the device's table of AI tools", () {
    final got = {
      'harnesses': ['claude', 'agy', 'gemini'],
      'tools': [
        {'program': 'claude', 'name': 'Claude Code', 'skills': '.claude/skills', 'found': true},
        {'program': 'codex', 'name': 'Codex', 'skills': 'AGENTS.md', 'found': false},
        {'program': 'opencode', 'name': 'OpenCode', 'skills': 'AGENTS.md', 'found': false},
        {'program': 'agy', 'name': 'Antigravity', 'skills': '.agents/skills', 'found': true},
      ],
    };
    expect([for (final t in hostToolChoices(got)) t.program], ['claude', 'agy', 'gemini']);
    expect([for (final t in hostToolChoices(got)) t.name], ['Claude Code', 'Antigravity', 'gemini']);
    expect(hostToolName('opencode', got), 'OpenCode');
    expect(hostToolName('kimi', got), 'kimi');
    expect(hostToolName('', got), '—');
    expect([for (final p in ['claude', 'codex', 'agy', 'kimi', '']) hostToolOwn(p, got)], [false, false, false, true, false]);
    // A service from before the table: its programs as they are, nothing said of AGENTS.md; odd entries left out.
    final old = {'harnesses': ['claude', 'codex', 7, 'a b']};
    expect([for (final t in hostToolChoices(old)) t.name], ['claude', 'codex']);
    expect(hostToolOwn('kimi', old), isFalse);
    expect(hostToolChoices(null), isEmpty);
    // What the device can install: any program with the table; before it, only what it lists.
    expect(hostInstallable(got), isNull);
    expect(hostInstallable(old), {'claude', 'codex'});
    expect(hostInstallable(null), isEmpty);
    expect(hostToolChoices({'tools': 'x', 'harnesses': 'y'}), isEmpty, reason: 'odd types never throw');
  });

  test('stale_rebases_draft', () async {
    final d = draft(host: {'every_minutes': 15, 'watch': ['a']});
    d.frequencyIndex = 1;
    final r = await writeDraft(d, comps: _Comps(), hostSet: (_) async => {
          'error': 'stale', 'rev': 'r2', 'config': {'every_minutes': 15, 'watch': ['b']}
        });
    expect(r, '已被别处改过，已换成最新的，你的改动还在，再点一次写入');
    expect(d.watch, ['b']);
    expect(d.hostRev, 'r2');
    expect(d.everyMinutes, 30);
    expect(d.pending().hostSet!['set'], {'every_minutes': 30});
  });

  test('one_part_fails', () async {
    final d = draft();
    d.dir = '/new';
    d.frequencyIndex = 4;
    var calls = 0;
    final r = await writeDraft(d, comps: _Comps(fail: true), hostSet: (_) async {
      calls++;
      return {'ok': true, 'rev': 'r9'};
    });
    expect(r, startsWith('组件设置没写成'));
    expect(calls, 1);
    expect(d.everyMinutes, 5);
    expect(d.changes, 1);
    expect(d.dir, '/new');
    expect(d.hostRev, 'r9');
  });

  test('avatar_is_a_change_and_goes_with_host_set', () async {
    final d = draft();
    final png = Uint8List.fromList([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2]);
    d.avatar = png;
    expect(d.changes, 1);
    var h = d.pending().hostSet!;
    expect(h, {'rev': 'r1', 'avatar': base64Encode(png)});
    d.revert();
    expect((d.avatar, d.changes, d.pending().hostSet), (null, 0, null));
    d.avatar = png;
    d.name = 'N';
    // Stale: the picture stays for the next 写入, at the new revision.
    expect(await writeDraft(d, comps: _Comps(), hostSet: (_) async => {'error': 'stale', 'rev': 'r2', 'config': {'profile': {'name': 'H'}}}),
        isNotNull);
    h = d.pending().hostSet!;
    expect((h['rev'], h['avatar'], d.changes), ('r2', base64Encode(png), 2));
    expect(await writeDraft(d, comps: _Comps(), hostSet: (_) async => {'ok': true, 'rev': 'r3'}), isNull);
    expect((d.avatar, d.changes), (null, 0));
    // The file names the picture now: a later profile edit keeps it.
    d.call = '老板';
    expect(d.pending().hostSet!['set']['profile'], {'name': 'N', 'avatar': 'avatar.png', 'call': '老板'});
  });

  test('an install read back: the watch it added is in the draft (review R4)', () async {
    final d = draft();
    d.start = ['agy'];
    final bodies = <Map>[];
    var gets = 0;
    final why = await writeDraft(d, comps: _Comps(), hostSet: (b) async {
      bodies.add(b);
      return {'ok': true, 'rev': 'r2'};
    }, hostGet: () async {
      gets++;
      return {'config': {'every_minutes': 15, 'watch': ['STATUS.md', '.agents/skills'], 'profile': {'name': 'H', 'call': '峻哥'}}, 'rev': 'r3'};
    });
    expect(why, isNull);
    expect(bodies.single['install'], 'agy');
    expect(gets, 1);
    expect(d.watch, ['STATUS.md', '.agents/skills']);
    expect((d.hostRev, d.changes), ('r3', 0));
    // No install, nothing read again.
    d.everyMinutes = 30;
    await writeDraft(d, comps: _Comps(), hostSet: (b) async => {'ok': true, 'rev': 'r4'}, hostGet: () async {
      gets++;
      return {};
    });
    expect(gets, 1);
  });

  test('what an install could not add is said (review I1)', () async {
    final d = draft();
    d.start = ['claude'];
    d.start = ['opencode'];
    final why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => {'ok': true, 'rev': 'r2', 'warnings': ['opencode.json 读不懂，没改']});
    // Written: no failure; the reminder on its own (review N2).
    expect(why, isNull);
    expect(d.notes, ['opencode.json 读不懂，没改']);
    expect(appliedText(const HostActResult(ok: true), d.notes), '已生效。提醒：opencode.json 读不懂，没改');
    expect(appliedText(const HostActResult(ok: true), const []), '已生效');
    expect(d.changes, 0);
    // The next write starts with none.
    d.everyMinutes = 30;
    await writeDraft(d, comps: _Comps(), hostSet: (b) async => {'ok': true, 'rev': 'r3'});
    expect(d.notes, isEmpty);
  });

  group('a write past its time (review: may be written behind)', () {
    test('read again: written', () async {
      final d = draft();
      d.everyMinutes = 30;
      final why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => {'ok': false, 'error': hostWriteSlow},
          hostGet: () async => {'config': {'every_minutes': 30, 'watch': ['STATUS.md'], 'profile': {'name': 'H', 'call': '峻哥'}}, 'rev': 'r5'});
      expect(why, isNull);
      expect((d.changes, d.hostRev), (0, 'r5'));
    });

    test('read again: not yet, and it says it may still be', () async {
      final d = draft();
      d.everyMinutes = 30;
      // Through the hub a refusal comes as an exception; an older service says it in its own words.
      final why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => throw Exception('读 Host 目录太慢，过一会儿再试'),
          hostGet: () async => {'config': {'every_minutes': 15, 'watch': ['STATUS.md'], 'profile': {'name': 'H', 'call': '峻哥'}}, 'rev': 'r1'});
      expect(why, contains('可能还在写'));
      expect(why, isNot(contains('没写成')));
      expect((d.changes, d.everyMinutes), (1, 30));
    });

    test('the soul, read again', () async {
      final soul = {'file': 'SOUL.md', 'rev': 's1', 'levels': {for (final t in soulTraits) t.key: null}};
      final d = HostSettingsDraft({'dir': '/h', 'start': ['claude']}, 3, {'every_minutes': 15}, 'r1', soul: soul);
      d.setSoul('humor', 4);
      final why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => {'ok': false, 'error': hostWriteSlow},
          hostGet: () async => {'soul': {...soul, 'rev': 's2', 'levels': {...soul['levels'] as Map, 'humor': 4}}});
      expect(why, isNull);
      expect((d.changes, d.soulRev), (0, 's2'));
    });

    test('read again fails: it says it may be written', () async {
      final d = draft();
      d.everyMinutes = 30;
      final why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => {'ok': false, 'error': hostWriteSlow},
          hostGet: () async => throw Exception('设备不在'));
      expect(why, contains('可能已经写进去了'));
      expect(d.changes, 1);
    });
  });

  test('all_written_clears_edits', () async {
    final d = draft();
    d.dir = '/new';
    d.name = 'N';
    final c = _Comps();
    expect(await writeDraft(d, comps: c, hostSet: (_) async => {'ok': true, 'rev': 'r2'}), isNull);
    expect(d.changes, 0);
    expect(c.sets.single['rev'], 3);
    expect(d.componentRev, 4);
  });

  test('a Host component with no stored settings: the service defaults, and the AI tool can be switched', () {
    final d = HostSettingsDraft(const {}, 0, {'every_minutes': 15}, 'r1');
    expect(d.start, ['claude']);
    expect((d.termName, d.tool), ('host', 'claude'));
    expect(startFor('codex', const []), ['codex']);
    expect(startFor('codex', d.start), ['codex']);
    d.start = ['codex'];
    expect(d.pending().component, {'config': {'start': ['codex']}, 'rev': 0});
    expect(d.installTool, 'codex');
    // One the user named is installed too (its skills go into AGENTS.md); a word that is no program's is not.
    d.start = ['gemini', '--yolo'];
    expect(d.installTool, 'gemini');
    d.start = ['a;b'];
    expect(d.installTool, isNull);
    // A device from before the table installs only what it lists: nothing is sent it would refuse.
    d.installable = {'claude', 'codex'};
    d.start = ['gemini'];
    expect(d.installTool, isNull);
    expect(d.pending().hostSet, isNull);
    d.start = ['codex'];
    expect(d.installTool, 'codex');
    d.installable = null;
    // Back to the default: nothing to write.
    d.start = ['claude'];
    expect(d.changes, 0);
    expect(d.installTool, isNull);
  });

  test('hand-edited rapp-host.json: wrong types never throw', () {
    final d = draft(host: {
      'every_minutes': 30.0,
      'blocked_rounds': '2',
      'watch': 'STATUS.md',
      'report': 'yes',
      'profile': {'versions': 'v1', 'name': 7},
    });
    expect((d.everyMinutes, d.frequencyCustom), (30, false));
    expect((d.blockedRounds, d.promptCustom), (2, false));
    expect(d.watch, isEmpty);
    expect(d.versions, isEmpty);
    expect(d.name, '7');
    expect(d.report.daily, isTrue);
    final bad = draft(host: {'every_minutes': 'often', 'blocked_rounds': null, 'watch': null});
    expect((bad.everyMinutes, bad.blockedRounds), (15, 0));
    bad.watch = ['A.md'];
    expect((bad.pending().hostSet!['set'] as Map)['watch'], ['A.md']);
  });

  test('callChanged only when 它叫你 differs from the file', () {
    final d = draft();
    d.call = '峻哥';
    expect(d.callChanged, isFalse);
    d.call = '老板';
    expect(d.callChanged, isTrue);
    d.call = '峻哥';
    expect(d.callChanged, isFalse);
  });

  test('profile: the file\'s whole, the edits on top', () {
    final d = draft(host: {
      'profile': {'name': 'H', 'since': '2026-12-04', 'avatar': 'avatar.png', 'versions': [{'since': '2026-12-04', 'note': ''}], 'x': 1},
    });
    d.name = 'N';
    expect(d.profile, {'name': 'N', 'since': '2026-12-04', 'avatar': 'avatar.png', 'versions': [{'since': '2026-12-04', 'note': ''}], 'x': 1});
  });

  group('soul', () {
    Map<String, dynamic> soulOf(Map<String, int?> l, {String rev = 's1'}) =>
        {'file': 'SOUL.md', 'rev': rev, 'levels': {for (final t in soulTraits) t.key: l[t.key]}};
    HostSettingsDraft withSoul(Map? soul) => HostSettingsDraft(
        {'dir': '/h', 'start': ['claude']}, 3, {'every_minutes': 15}, 'r1', soul: soul);

    test('levels_changes_and_pending', () {
      final d = withSoul(soulOf({'brevity': 2}));
      expect(d.hasSoul, isTrue);
      expect((d.soulLevel('brevity'), d.soulLevel('humor')), (2, null));
      d.setSoul('brevity', 4);
      d.setSoul('humor', 3);
      expect(d.changes, 2);
      d.setSoul('brevity', 2);
      expect(d.changes, 1, reason: 'back where it was is no change');
      expect(d.pending().soul, {'rev': 's1', 'levels': {'humor': 3}});
      expect(d.pending().hostSet, isNull);
      expect(d.soulLevels['humor'], 3);
      d.revert();
      expect((d.changes, d.pending().soul), (0, null));
    });

    test('odd_levels_read_as_unset_and_old_service_has_none', () {
      final d = withSoul({'rev': 's1', 'levels': {'humor': 9, 'brevity': '2', 'depth': 4}});
      expect([d.soulLevel('humor'), d.soulLevel('brevity'), d.soulLevel('depth')], [null, null, 4]);
      final old = withSoul(null);
      expect((old.hasSoul, old.soulProblem), (false, null));
      final broken = withSoul({'error': 'SOUL.md 读不了'});
      expect((broken.hasSoul, broken.soulProblem), (false, 'SOUL.md 读不了'));
    });

    test('averages_by_group', () {
      expect(soulAverages({'autonomy': 2, 'judgment': 4, 'brevity': 5}), [3.0, null, null, 5.0]);
    });

    test('written_alone_then_rebased', () async {
      final d = withSoul(soulOf({'brevity': 2}));
      d.setSoul('brevity', 4);
      d.everyMinutes = 30;
      final bodies = <Map>[];
      final why = await writeDraft(d, comps: _Comps(), hostSet: (b) async {
        bodies.add(b);
        return b['soul'] != null ? {'ok': true, 'soul': soulOf({'brevity': 4}, rev: 's2')} : {'ok': true, 'rev': 'r2'};
      });
      expect(why, isNull);
      expect(bodies.length, 2);
      expect(bodies.first.containsKey('soul'), isFalse);
      expect(bodies.last, {'soul': {'rev': 's1', 'levels': {'brevity': 4}}});
      expect((d.changes, d.soulRev, d.soulLevel('brevity')), (0, 's2', 4));
    });

    test('an ok without the soul back is no write: an old service on the way dropped it', () async {
      final d = withSoul(soulOf({'brevity': 2}));
      d.setSoul('humor', 5);
      final why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => {'ok': true, 'rev': 'r2'}, oldWho: '「mini」');
      expect(why, '灵魂矩阵没写成：「mini」的 rApp 版本太旧，升级后再写入');
      // Who that is: this computer's own service, the device, or either.
      expect(hostOldWho(ownService: true, local: true, name: 'mac'), '这台电脑');
      expect(hostOldWho(ownService: true, local: false, name: 'mini'), '这台电脑或「mini」');
      expect(hostOldWho(ownService: false, local: false, name: 'mini'), '「mini」');
      expect((d.changes, d.soulRev, d.soulLevel('humor')), (1, 's1', 5));
    });

    test('stale_keeps_the_edit_and_failure_says_so', () async {
      final d = withSoul(soulOf({'brevity': 2}));
      d.setSoul('humor', 5);
      var why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => {'ok': false, 'error': 'stale', 'soul': soulOf({'brevity': 3}, rev: 's9')});
      expect(why, contains('已被别处改过'));
      expect((d.changes, d.soulRev, d.soulLevel('brevity'), d.soulLevel('humor')), (1, 's9', 3, 5));
      why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => throw Exception('设备不在'));
      expect(why, '灵魂矩阵没写成：设备不在');
      expect(d.changes, 1);
    });
  });

  group('scope', () {
    Map<String, dynamic> scopeOf(String text, {String rev = 'c1'}) => {'file': 'CORE.md', 'rev': rev, 'text': text};
    HostSettingsDraft withScope(Map? scope) => HostSettingsDraft(
        {'dir': '/h', 'start': ['claude']}, 3, {'every_minutes': 15}, 'r1', scope: scope);

    test('text_changes_and_pending', () {
      final d = withScope(scopeOf('公司电脑'));
      expect((d.hasScope, d.scopeText, d.scopeRev, d.scopeProblem), (true, '公司电脑', 'c1', null));
      d.scopeText = '个人电脑';
      expect(d.changes, 1);
      expect(d.pending().scope, {'rev': 'c1', 'text': '个人电脑'});
      expect(d.pending().hostSet, isNull);
      // Spaces at either end are no change: the device trims them too.
      d.scopeText = ' 公司电脑 ';
      expect((d.changes, d.pending().scope), (0, null));
    });

    test('old_service_has_none_and_a_problem_is_said', () {
      final old = withScope(null);
      expect((old.hasScope, old.scopeProblem), (false, null));
      final broken = withScope({'error': 'CORE.md 读不了'});
      expect((broken.hasScope, broken.scopeProblem), (false, 'CORE.md 读不了'));
    });

    test('written_alone_then_rebased', () async {
      final d = withScope(scopeOf(''));
      d.scopeText = '公司电脑';
      d.everyMinutes = 30;
      final bodies = <Map>[];
      final why = await writeDraft(d, comps: _Comps(), hostSet: (b) async {
        bodies.add(b);
        return b['scope'] != null ? {'ok': true, 'scope': scopeOf('公司电脑', rev: 'c2')} : {'ok': true, 'rev': 'r2'};
      });
      expect(why, isNull);
      expect(bodies.length, 2);
      expect(bodies.first.containsKey('scope'), isFalse);
      expect(bodies.last, {'scope': {'rev': 'c1', 'text': '公司电脑'}});
      expect((d.changes, d.scopeRev, d.scopeText), (0, 'c2', '公司电脑'));
    });

    test('stale_keeps_the_edit_and_an_old_service_says_so', () async {
      final d = withScope(scopeOf(''));
      d.scopeText = '公司电脑';
      var why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => {'ok': false, 'error': 'stale', 'scope': scopeOf('个人电脑', rev: 'c9')});
      expect(why, hostStaleText);
      expect((d.changes, d.scopeRev, d.scopeText), (1, 'c9', '公司电脑'));
      // An ok with no scope back: a service on the way dropped it, nothing was written.
      why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => {'ok': true, 'rev': 'r2'}, oldWho: '「mini」');
      expect(why, '范围没写成：「mini」的 rApp 版本太旧，升级后再写入');
      expect(d.changes, 1);
      why = await writeDraft(d, comps: _Comps(), hostSet: (b) async => throw Exception('设备不在'));
      expect(why, '范围没写成：设备不在');
    });
  });

  group('迷宫 (host roles and maze spec §11)', () {
    const nap = {'on': true, 'idle_minutes': 20, 'max_minutes': 15};
    const dream = {'start': '22:00', 'end': '10:00', 'adapt': true};

    test('maze defaults when the file has none', () {
      final d = draft();
      expect(mazeStops.values, [0, 5, 10, 20, 30]);
      expect(d.mazeShareIndex, 4);
      expect(d.napOn, isTrue);
      expect(d.dream, (start: '22:00', end: '10:00', adapt: true));
      expect(d.changes, 0);
      expect(d.pending().hostSet, isNull);
    });

    test('the file says the maze', () {
      final d = draft(host: {
        'maze': {'share': 10, 'nap': {'on': false}, 'dream': {'start': '23:30', 'end': '07:00', 'adapt': false}},
      });
      expect(d.mazeShareIndex, 2);
      expect(d.napOn, isFalse);
      expect(d.dream, (start: '23:30', end: '07:00', adapt: false));
    });

    test('changing share writes the whole maze block', () {
      final d = draft();
      d.mazeShareIndex = 2;
      expect(d.changes, 1);
      expect(d.pending().hostSet!['set'], {'maze': {'share': 10, 'nap': nap, 'dream': dream}});
      expect(d.pending().hostSet!['rev'], 'r1');
      // Back on the stop it was: no change.
      d.mazeShareIndex = 4;
      expect(d.changes, 0);
      expect(d.pending().hostSet, isNull);
    });

    test('nap and dream go in the same block, the rest from the file', () {
      final d = draft(host: {'maze': {'share': 20, 'nap': {'idle_minutes': 30}}});
      d.napOn = false;
      d.dream = (start: '23:00', end: '08:00', adapt: false);
      expect(d.changes, 2, reason: 'the nap switch, and the dream window once');
      expect(d.pending().hostSet!['set'], {
        'maze': {
          'share': 20,
          'nap': {'on': false, 'idle_minutes': 30, 'max_minutes': 15},
          'dream': {'start': '23:00', 'end': '08:00', 'adapt': false},
        },
      });
    });

    test('one dream window change is one change', () {
      final d = draft();
      d.dream = (start: '23:00', end: '08:00', adapt: false);
      expect(d.changes, 1);
      d.dream = (start: '22:00', end: '10:00', adapt: true);
      expect(d.changes, 0);
    });

    test('revert drops maze edits', () {
      final d = draft();
      d.mazeShareIndex = 0;
      d.napOn = false;
      d.revert();
      expect(d.changes, 0);
      expect(d.mazeShareIndex, 4);
      expect(d.napOn, isTrue);
      expect(d.pending().hostSet, isNull);
    });

    test('the quota stops say off and the share of the daily budget', () {
      expect(mazeStops.words, ['关', '日预算 5%', '日预算 10%', '日预算 20%', '日预算 30%']);
    });
  });
}
