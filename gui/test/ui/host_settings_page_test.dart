import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/components_page.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/step_slider.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

/// The Host component of device dev1, as its list says it.
class FakeComps extends ChangeNotifier implements ComponentsSource {
  FakeComps({this.on = true});
  final bool on;
  @override
  String get deviceName => 'mini';
  @override
  String? get deviceId => 'dev1';
  @override
  List<ComponentItem>? get items => [
        ComponentItem(
          id: 'host',
          name: 'Host',
          on: on,
          status: on ? 'running' : 'off',
          configVersion: 1,
          rev: 3,
          config: {
            'dir': '/Users/x/rapp/agent/dev1',
            'start': ['claude'],
            'name': 'host',
            'patrol': true,
            'say': {'every_minutes': 30, 'text': '看看进度'},
          },
        ),
      ];
  @override
  bool get old => false;
  @override
  bool get offline => false;
  final sets = <Map<String, dynamic>?>[];
  @override
  Future<void> refresh() async {}
  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    sets.add(config);
    return ComponentSet(ComponentItem(id: component, name: 'Host', on: true, rev: 4, config: config));
  }
}

/// rapp-host.json as a fresh Host has it.
Map<String, dynamic> hostConfig() => {
      'version': 1,
      'every_minutes': 15,
      'blocked_rounds': 0,
      'report': {'bad': true, 'recovered': true, 'status': true, 'decide': true, 'daily': true},
      'watch': ['PATROL.md', 'MISSION.md', 'CORE.md', 'SOUL.md', 'CLAUDE.md', 'AGENTS.md', '.claude/settings.json', '.claude/skills', 'rapp-host.json'],
      'profile': {'name': 'Taichi Mori', 'since': '2026-12-04', 'call': '峻哥'},
    };

class FakeLink implements HostSettingsLink {
  FakeLink({FakeComps? comps}) : comps = comps ?? FakeComps();
  final FakeComps comps;
  Map<String, dynamic>? config = hostConfig();
  Object? getError;
  final hostSets = <Map>[];
  final inits = <Map>[];
  final calls = <String>[];

  /// The Host's directory as the component sets it now.
  String get dir => '${comps.sets.lastOrNull?['dir'] ?? '/Users/x/rapp/agent/dev1'}';

  @override
  ComponentsSource? componentsOf(String deviceId) => comps;
  @override
  String deviceName(String deviceId) => 'mini';
  @override
  Future<Map<String, dynamic>> hostGet(String deviceId) async {
    if (getError != null) throw getError!;
    // Another directory has a rapp-host.json once it was put to work.
    final c = dir == '/Users/x/rapp/agent/dev1' ? config : (inits.isEmpty ? null : {'version': 1, 'profile': inits.last});
    return {'ok': true, 'dir': dir, 'config': c, 'rev': c == null ? null : 'r1', 'harnesses': ['claude', 'codex']};
  }

  @override
  Future<Map<String, dynamic>> hostSet(String deviceId, Map body) async {
    hostSets.add(body);
    return {'ok': true, 'rev': 'r2'};
  }

  @override
  Future<Map<String, dynamic>> hostInit(String deviceId, Map body) async {
    inits.add(body);
    return {'ok': true, 'steps': []};
  }

  @override
  void callEveryHost(String call, {String? except}) => calls.add(call);
}

Map<String, dynamic> profile() => {
      'name': 'Taichi Mori',
      'named': true,
      'since': '2026-12-04',
      'day': 7,
      'version': {'n': 2, 'since': '2026-12-07', 'note': null},
      'ledger': true,
      'at': 1,
      'today': {'up_pct': 98, 'work_min': 414, 'fill': 0.64},
      'period': {'work_min': 1890, 'fee_usd': 25.8},
      'total': {'work_min': 2640},
      'recent': [
        for (var d = 14; d >= 1; d--) {'date': '2026-12-${d.toString().padLeft(2, '0')}', 'up_pct': 80 + d, 'work_min': 60},
      ],
    };

Future<void> show(WidgetTester tester, FakeLink link, {Size size = const Size(1194, 834), Widget? home}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final profiles = HostProfiles((id, tag) async => profile());
  await tester.pumpWidget(MaterialApp(
    theme: themeDataFor(RappTheme.avatar, textSize: 15, platform: TargetPlatform.iOS),
    builder: (_, child) => HostProfilesScope(profiles: profiles, child: HostSettingsScope(link: link, child: child!)),
    home: home ?? const HostSettingsPage('dev1'),
  ));
  await tester.pump();
  await tester.pump();
  await tester.pump();
}

Finder tab(String name) => find.byKey(Key('host-tab-$name'));

FilledButton writeButton(WidgetTester tester) => tester.widget<FilledButton>(find.byKey(const Key('host-write')));

/// No overflow, nothing to scroll.
void expectFits(WidgetTester tester, String what) {
  expect(tester.takeException(), isNull, reason: what);
  for (final s in tester.stateList<ScrollableState>(find.byType(Scrollable))) {
    expect(s.position.maxScrollExtent, 0, reason: what);
  }
}

Widget opener() => Builder(
      builder: (context) => Scaffold(
        body: TextButton(onPressed: () => openHostSettings(context, 'dev1'), child: const Text('open')),
      ),
    );

void main() {
  testWidgets('landscape_fits_without_scroll', (tester) async {
    await show(tester, FakeLink());
    expect(tab('档案'), findsNothing);
    // Lands on 巡检.
    expect(find.text('巡检频率'), findsOneWidget);
    expectFits(tester, '巡检');
    await tester.tap(tab('岗位'));
    await tester.pump();
    expect(find.text('Host 目录'), findsOneWidget);
    expectFits(tester, '岗位');
  });

  testWidgets('portrait_fits_without_scroll', (tester) async {
    await show(tester, FakeLink(), size: const Size(834, 1194));
    // Lands on 档案.
    expect(find.text('这一期工时'), findsOneWidget);
    expectFits(tester, '档案');
    for (final name in ['巡检', '岗位']) {
      await tester.tap(tab(name));
      await tester.pump();
      expectFits(tester, name);
    }
    expect(find.text('盯着的文件'), findsOneWidget);
  });

  testWidgets('the band: name, version, chips and numbers', (tester) async {
    await show(tester, FakeLink());
    expect(find.text('Taichi Mori'), findsOneWidget);
    expect(find.text('第 2 版 · mini'), findsOneWidget);
    expect(find.text('● 在岗'), findsOneWidget);
    expect(find.text('叫你 峻哥'), findsOneWidget);
    expect(find.text('7'), findsOneWidget);
    expect(find.text('6.9'), findsOneWidget);
    expect(find.text('64'), findsOneWidget);
    expect(find.text('14 天在岗 · 平均 88%'), findsOneWidget);
  });

  testWidgets('write_disabled_until_change', (tester) async {
    await show(tester, FakeLink());
    expect(writeButton(tester).onPressed, isNull);
    expect(find.byKey(const Key('host-changes')), findsNothing);
    await tester.tap(find.byKey(const Key('host-report-daily')));
    await tester.pump();
    expect(writeButton(tester).onPressed, isNotNull);
    expect(find.text('改了 1 处'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-revert')));
    await tester.pump();
    expect(writeButton(tester).onPressed, isNull);
  });

  testWidgets('change_shows_count_and_writes_two_parts', (tester) async {
    final link = FakeLink();
    await show(tester, link);
    final track = find.descendant(of: find.widgetWithText(StepSlider, '巡检频率'), matching: find.byKey(const Key('step-track')));
    await tester.drag(track, Offset(-tester.getSize(track).width / 4, 0));
    await tester.pump();
    expect(find.text('30 分钟一轮'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-report-daily')));
    await tester.pump();
    expect(find.text('改了 2 处'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect(link.hostSets, hasLength(1));
    final body = link.hostSets.single;
    expect(body['rev'], 'r1');
    expect((body['set'] as Map).keys.toSet(), {'every_minutes', 'report'});
    expect(body['set']['every_minutes'], 30);
    expect(body['set']['report']['daily'], false);
    expect(body.containsKey('install'), isFalse);
    expect(link.comps.sets, isEmpty);
    expect(find.byKey(const Key('host-changes')), findsNothing);
    expect(writeButton(tester).onPressed, isNull);
  });

  testWidgets('a component field writes the component part only', (tester) async {
    final link = FakeLink();
    await show(tester, link);
    await tester.tap(find.byKey(const Key('host-patrol')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect(link.comps.sets.single?['patrol'], false);
    expect(link.comps.sets.single?['dir'], '/Users/x/rapp/agent/dev1');
    expect(link.hostSets, isEmpty);
  });

  testWidgets('leave_with_changes_asks', (tester) async {
    await show(tester, FakeLink(), home: opener());
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-report-daily')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-back')));
    await tester.pumpAndSettle();
    expect(find.text('有 1 处没写入，丢掉吗？'), findsOneWidget);
    await tester.tap(find.text('留下'));
    await tester.pumpAndSettle();
    expect(find.byType(HostSettingsPage), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-back')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('丢掉'));
    await tester.pumpAndSettle();
    expect(find.byType(HostSettingsPage), findsNothing);
    expect(find.text('open'), findsOneWidget);
  });

  testWidgets('no changes: back leaves at once', (tester) async {
    await show(tester, FakeLink(), home: opener());
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-back')));
    await tester.pumpAndSettle();
    expect(find.byType(HostSettingsPage), findsNothing);
  });

  testWidgets('old_service_greys_host_fields', (tester) async {
    final link = FakeLink()..getError = ServiceException('old version');
    await show(tester, link);
    expect(find.text(hostOldText), findsOneWidget);
    expect(find.byType(StepSlider), findsNWidgets(2));
    for (final s in tester.widgetList<StepSlider>(find.byType(StepSlider))) {
      expect(s.onChanged, isNull, reason: s.label);
    }
    expect(tester.widget<Switch>(find.byKey(const Key('host-report-daily'))).onChanged, isNull);
    // The component's own settings are still there to change.
    expect(tester.widget<Switch>(find.byKey(const Key('host-patrol'))).onChanged, isNotNull);
    expectFits(tester, 'old 巡检');
    await tester.tap(tab('岗位'));
    await tester.pump();
    expectFits(tester, 'old 岗位');
  });

  testWidgets('no config and the component off: no Host yet, 上岗 greyed', (tester) async {
    final link = FakeLink(comps: FakeComps(on: false))..config = null;
    await show(tester, link);
    expect(find.text(hostNoneText), findsOneWidget);
    expect(tester.widget<FilledButton>(find.byKey(const Key('host-onboard'))).onPressed, isNull);
  });

  testWidgets('它叫你 for every Host: the call goes in this Host part and to the others', (tester) async {
    final link = FakeLink();
    await show(tester, link, size: const Size(834, 1194));
    await tester.tap(find.byKey(const Key('host-row-call')));
    await tester.pumpAndSettle();
    expect(tester.widget<Checkbox>(find.byKey(const Key('host-call-all'))).value, isTrue);
    await tester.enterText(find.byKey(const Key('host-call-field')), '老板');
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(find.text('改了 1 处'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect(link.hostSets.single['set']['profile']['call'], '老板');
    expect(link.calls, ['老板']);
  });

  testWidgets('switching the AI tool changes a plain start command and installs', (tester) async {
    final link = FakeLink();
    await show(tester, link);
    await tester.tap(tab('岗位'));
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-row-tool')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Codex').last);
    await tester.pumpAndSettle();
    expect(find.text('codex'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect(link.comps.sets.single?['start'], ['codex']);
    expect(link.hostSets.single['install'], 'codex');
  });

  testWidgets('a new directory without rapp-host.json is put to work there, with the profile as it is', (tester) async {
    final link = FakeLink();
    await show(tester, link);
    await tester.tap(tab('岗位'));
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-row-dir')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('host-ask-field')), '/Users/x/rapp/agent/new/');
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(find.text('改了 1 处'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    await tester.pump();
    expect(link.comps.sets.single?['dir'], '/Users/x/rapp/agent/new/');
    expect(link.inits.single, {'dir': '/Users/x/rapp/agent/new/', 'harness': 'claude', 'name': 'Taichi Mori', 'since': '2026-12-04', 'call': '峻哥'});
    expect(link.hostSets, isEmpty);
    expect(find.byKey(const Key('host-changes')), findsNothing);
  });

  testWidgets('它叫你 for every Host: a Host not told now is owed, and told when its device is back', (tester) async {
    // A phone or tablet: every device is asked through the hub.
    final prev = caps;
    caps = PlatformCaps.forOs('ios');
    addTearDown(() => caps = prev);
    final tmp = Directory.systemTemp.createTempSync('host_settings_test');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final t = FakeTransport();
    final hub = HubClient(t);
    final asked = <Map<String, dynamic>>[];
    var fail = true;
    t.onSend = (c) {
      if (c['req'] is! int) return;
      if (c['cmd'] == 'host_set') asked.add(c);
      t.emit(fail || c['cmd'] != 'host_set'
          ? {'event': 'error', 'req': c['req'], 'error': 'offline'}
          : {'event': 'host_set', 'req': c['req'], 'ok': true, 'rev': 'r9'});
    };
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'mini'},
        {'id': 'm2', 'name': 'air'},
      ],
    });
    t.emit({'event': 'components', 'id': 'm1', 'components': [{'id': 'host', 'name': 'Host', 'on': true, 'status': 'running'}]});
    t.emit({'event': 'components', 'id': 'm2', 'components': [{'id': 'host', 'name': 'Host', 'on': false, 'status': 'off'}]});
    Future<void> flush() => Future<void>.delayed(const Duration(milliseconds: 20));
    await tester.runAsync(flush);
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    addTearDown(s.dispose);
    expect(s.hostDevices(), ['m1']);
    s.callEveryHost('老板', except: 'dev1');
    await tester.runAsync(flush);
    expect(asked.map((c) => c['call']), ['老板']);
    expect(s.owedCalls, {'m1': '老板'});
    // Back online: told again, and no longer owed.
    fail = false;
    t.emit({'event': 'presence', 'id': 'm1', 'online': true});
    await tester.runAsync(flush);
    expect(asked, hasLength(2));
    expect(s.owedCalls, isEmpty);
  });
}
