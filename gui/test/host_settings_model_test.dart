import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/host_settings_model.dart';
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
    expect(toolOf(['claude', '--model', 'x']), HostTool.claude);
    expect(startFor(HostTool.codex, ['claude']), ['codex']);
    expect(startFor(HostTool.codex, ['claude', '--model', 'x']), isNull);
    expect(toolOf(['bash']), HostTool.custom);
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
    expect((d.termName, d.tool), ('host', HostTool.claude));
    expect(startFor(HostTool.codex, const []), ['codex']);
    expect(startFor(HostTool.codex, d.start), ['codex']);
    d.start = ['codex'];
    expect(d.pending().component, {'config': {'start': ['codex']}, 'rev': 0});
    expect(d.installTool, 'codex');
    // Back to the default: nothing to write.
    d.start = ['claude'];
    expect(d.changes, 0);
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
}
