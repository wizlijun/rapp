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
}
