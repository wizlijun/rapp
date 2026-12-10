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
}
